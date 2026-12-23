//! Closing a pane that has wired panes. The core ends a terminal's children (and theirs)
//! when it ends, unless they were started with `--outlive-parent`, and Canopy cannot detach
//! them afterwards (docs/canopy/harness-notes/hc.md, "Parent lifetime"). So before a close
//! ends or strands anything wired, one dialog lists every wired pane: drawn wires can be cut
//! and their panes left open; children that end with the parent can only be closed with it.
//! "Close all" asks once more. docs/wiki/Wiring.md describes it for people.
use super::*;

/// How far a `canvas.close` of terminals has got through the wired dialogs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum WiredClose {
    /// Not asked yet: ask if anything is wired.
    Ask,
    /// The person chose to close only these and cut their drawn wires.
    Cut,
    /// The person chose "Close all": ask the last time.
    All,
    /// The last dialog was accepted: close the listed terminals and panes.
    Confirmed,
}

impl WiredClose {
    /// Reads the `wired` argument of `canvas.close`.
    pub(super) fn parse(v: &Value) -> Result<Self, String> {
        match v {
            Value::Null => Ok(Self::Ask),
            Value::String(s) if s == "cut" => Ok(Self::Cut),
            Value::String(s) if s == "all" => Ok(Self::All),
            Value::String(s) if s == "confirmed" => Ok(Self::Confirmed),
            other => Err(format!("canvas.close wired is \"cut\", \"all\" or \"confirmed\", not {other}")),
        }
    }
}

/// Live terminals the core ends when `closing` end: their children and theirs, all the way
/// down, except those whose record says `die_with_parent: false` (started with
/// `--outlive-parent`). A record without the field counts as ending, the safe reading.
pub(super) fn dying_children(live: &HashMap<String, Value>, closing: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    let mut parents: Vec<String> = closing.to_vec();
    while i < parents.len() {
        let parent = parents[i].clone();
        let mut children: Vec<_> = live.iter()
            .filter(|(addr, rec)| rec["parent"].as_str() == Some(parent.as_str()) && rec["die_with_parent"] != false
                && !parents.contains(*addr))
            .map(|(addr, _)| addr.clone()).collect();
        children.sort();
        out.extend(children.iter().cloned());
        parents.extend(children);
        i += 1;
    }
    out
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl AppWindow {
    /// Panes joined to `closing` by a drawn wire, other than `skip`: what "Close all" also closes.
    /// Sub-agent cells are left out: they belong to their parent's process.
    fn drawn_neighbors(&self, closing: &[String], skip: &[String]) -> Vec<String> {
        let doc = &self.canvas_state.doc;
        let mut out: Vec<String> = vec![];
        for key in closing {
            for n in crate::wire::neighbors(&doc.wires, key) {
                let pane = doc.panes.iter().any(|p| p.id == n && !matches!(p.kind, canvas::Kind::Sub { .. }));
                if pane && !closing.contains(&n) && !skip.contains(&n) && !out.contains(&n) { out.push(n); }
            }
        }
        out
    }

    /// One row of a close dialog: a terminal by its pill name and program icon, any other pane
    /// by its file name, address or mod label.
    pub(super) fn pane_row(&self, id: &str) -> Value {
        if let Some(rec) = self.live.get(id) {
            let (icon, tint) = program_icon(rec);
            return json!({"name":self.pill_name(id),"icon":icon,"tint":tint});
        }
        let Some(p) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else {
            return json!({"name":id,"icon":"icons/x.svg","tint":true});
        };
        let hint = p.mod_name().and_then(|n| self.folders.get(n)).and_then(|f| f.hint.pane.as_ref());
        let file = p.file().map(|f| Path::new(f).file_name().map_or(f.to_owned(), |n| n.to_string_lossy().into_owned()));
        let (name, icon) = match (&p.kind, hint) {
            (canvas::Kind::Chat, _) => ("Orchestrator".to_owned(), "icons/chat.svg"),
            (canvas::Kind::Browser { .. }, _) => (p.url().unwrap_or("browser").to_owned(), "icons/globe.svg"),
            (canvas::Kind::Image { .. }, _) => (file.unwrap_or_else(|| "image".into()), "icons/image.svg"),
            (_, Some(h)) => (h.label.clone(), h.icon.as_str()),
            _ => (file.unwrap_or_else(|| p.kind_name().to_owned()), "icons/file-text.svg"),
        };
        json!({"name":name,"icon":icon,"tint":true})
    }

    /// Before terminals close: when anything is wired to them, opens the wired dialog and
    /// returns true (the caller stops). `cut` means the person already chose to cut drawn
    /// wires, so only children that would end with them (new since then) ask again.
    pub(super) fn ask_wired(&mut self, closing: &[String], cut: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let dying = dying_children(&self.live, closing);
        let drawn = if cut { vec![] } else { self.drawn_neighbors(closing, &dying) };
        if dying.is_empty() && drawn.is_empty() { return false; }
        let rows: Vec<_> = dying.iter().chain(&drawn).map(|id| self.pane_row(id)).collect();
        let name = if closing.len() == 1 { self.pill_name(&closing[0]) } else { count(closing.len(), "pane") };
        let all = json!({"name":"canvas.close","args":{"terminals":closing,"wired":"all"}});
        // Stopping an agent is always shown as destructive, as its own close dialog is.
        let agent = closing.iter().any(|k| self.live.get(k).is_some_and(canvas_agent));
        let props = if dying.is_empty() {
            json!({"title":format!("Close {name}?"),
                "detail":format!("{name} is wired to {}. Close only {name} and cut the wires, or close them all.", count(drawn.len(), "pane")),
                "panes":rows,"accept":"Close, cut wires","destructive":agent,
                "command":{"name":"canvas.close","args":{"terminals":closing,"wired":"cut"}},
                "alternate":{"label":"Close all…","command":all,"destructive":true}})
        } else {
            json!({"title":format!("Close {name}?"),
                "detail":format!("{} end with {name}: the core stops a helper when its parent stops, and their sessions may not be recoverable. Wires to them cannot be cut.", count(dying.len(), "wired pane")),
                "panes":rows,"accept":"Close all…","destructive":true,"command":all})
        };
        self.open_overlay(mods::new_overlay_id(), json!({"mod":"confirm","kind":"dialog","width":440,"props":props}), window, cx);
        true
    }

    /// "Close all": the last dialog, naming exactly what goes. The lists are worked out again
    /// now, so a helper started since the first dialog is in them.
    pub(super) fn confirm_close_all(&mut self, closing: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let dying = dying_children(&self.live, closing);
        let drawn = self.drawn_neighbors(closing, &dying);
        let (boxed, terms): (Vec<_>, Vec<_>) = drawn.into_iter().partition(|id| self.canvas_state.doc.panes.iter().any(|p| &p.id == id && p.boxed()));
        if self.refuse_to_close_drafts(&boxed) { return; }
        let terminals: Vec<String> = closing.iter().cloned().chain(dying).chain(terms).collect();
        let notes = self.canvas_state.doc.panes.iter().filter(|p| boxed.contains(&p.id) && p.text().is_some()).count();
        let mut detail = format!("This ends {}", count(terminals.len(), "terminal"));
        if !boxed.is_empty() { detail += &format!(" and closes {}", count(boxed.len(), "pane")); }
        detail += ". Ended sessions may not be recoverable.";
        if notes > 0 { detail += &format!(" {} lose their text.", count(notes, "note")); }
        let rows: Vec<_> = terminals.iter().chain(&boxed).map(|id| self.pane_row(id)).collect();
        self.open_overlay(mods::new_overlay_id(), json!({"mod":"confirm","kind":"dialog","width":440,
            "props":{"title":format!("Close all {}?", count(terminals.len() + boxed.len(), "pane")),"detail":detail,"panes":rows,
            "destructive":true,"accept":"Close all",
            "command":{"name":"canvas.close","args":{"terminals":terminals,"panes":boxed,"wired":"confirmed"}}}}), window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{dying_children, WiredClose};
    use serde_json::{json, Value};
    use std::collections::HashMap;

    #[test]
    fn children_end_with_their_parent_unless_they_outlive_it() {
        let live: HashMap<String, Value> = HashMap::from([
            ("t1".into(), json!({})),
            ("t2".into(), json!({"parent":"t1","die_with_parent":true})),
            ("t3".into(), json!({"parent":"t2"})),
            ("t4".into(), json!({"parent":"t1","die_with_parent":false})),
            ("t5".into(), json!({"parent":"t4"})),
            ("t6".into(), json!({"parent":"t6"})),
        ]);
        assert_eq!(dying_children(&live, &["t1".into()]), ["t2", "t3"]);
        assert!(dying_children(&live, &["t6".into()]).is_empty(), "a self-parent record must not loop or list itself");
        assert!(dying_children(&live, &["t3".into()]).is_empty());
    }

    #[test]
    fn wired_argument_is_parsed_once() {
        assert_eq!(WiredClose::parse(&Value::Null), Ok(WiredClose::Ask));
        assert_eq!(WiredClose::parse(&json!("cut")), Ok(WiredClose::Cut));
        assert!(WiredClose::parse(&json!("keep")).is_err());
    }
}
