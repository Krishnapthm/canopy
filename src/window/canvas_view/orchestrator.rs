//! The control API an orchestrator stands on: the pane list, groups, the orchestrator role,
//! `config.get`/`config.set`, `agent.stop` and the tier check every agent request passes. The
//! rules themselves (who may do what) are pure and live in `crate::tier`; this file gathers the
//! facts from the window and carries out the commands. See docs/wiki/Orchestrator.md.
use super::*;
use crate::runtime::Runtime;
use crate::brain::tools::CHAT_CALLER;
use crate::tier::{self, Facts};

/// The core label holding the orchestrator role.
pub(crate) const ROLE: &str = "canopy.role";
/// The core label holding a terminal's group.
pub(crate) const GROUP: &str = "canopy.group";
/// The value of [`ROLE`] for the orchestrator.
pub(crate) const ORCHESTRATOR: &str = "orchestrator";

/// What a pane is called in the list, for kinds that have no terminal name.
fn pane_title(pane: &canvas::Pane) -> String {
    let file = |path: &str| std::path::Path::new(path).file_name().map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
    match &pane.kind {
        canvas::Kind::File { path, .. } | canvas::Kind::Image { path } | canvas::Kind::Pdf { path, .. } => file(path),
        canvas::Kind::Browser { tabs, active, home, .. } => tabs.get(*active).map(|t| if t.title.is_empty() { t.url.clone() } else { t.title.clone() }).unwrap_or_else(|| home.clone()),
        // The visual's name, not the version file it happens to show.
        canvas::Kind::Visual { path, .. } => crate::visual::Visual::parse(std::path::Path::new(path)).map_or_else(|| file(path), |v| v.name.as_str().to_owned()),
        canvas::Kind::Mod { kind, .. } => kind.clone(),
        canvas::Kind::Chat => "Orchestrator".into(),
        canvas::Kind::Sim { udid } => if udid.is_empty() { "simulator".into() } else { format!("simulator {udid}") },
        canvas::Kind::Sub { sub, .. } => format!("sub-agent {sub}"),
        canvas::Kind::Terminal { .. } => pane.id.clone(),
    }
}

impl AppWindow {
    pub(super) fn label_of(&self, addr: &str, key: &str) -> Option<&str> {
        self.live.get(addr)?["labels"][key].as_str().filter(|v| !v.is_empty())
    }

    /// The terminal holding the orchestrator role: the lowest address if a bad edit gave two.
    pub(super) fn orchestrator(&self) -> Option<String> {
        self.live.iter().filter(|(_, r)| r["labels"][ROLE] == ORCHESTRATOR).map(|(a, _)| a.clone()).min()
    }

    /// Whether `addr` is `ancestor` or started by it, through the core's `parent`.
    fn descends(&self, addr: &str, ancestor: &str) -> bool {
        let mut at = addr;
        for _ in 0..64 {
            if at == ancestor { return true; }
            match self.live.get(at).and_then(|r| r["parent"].as_str()) { Some(p) => at = p, None => return false }
        }
        false
    }

    fn facts_for(&self, caller: &str, target: Option<&str>) -> Facts {
        let edges = || crate::wire::all(&self.canvas_state.doc, |k| self.live.get(k).and_then(|r| r["parent"].as_str()).map(str::to_owned));
        Facts {
            caller_is_orchestrator: caller == CHAT_CALLER || self.orchestrator().as_deref() == Some(caller),
            target_is_own: target.is_some_and(|t| self.descends(t, caller)),
            target_is_wired: target.is_some_and(|t| crate::wire::neighbors(&edges(), caller).iter().any(|n| n == t)),
        }
    }

    /// How a request's caller is named in toasts and dialogs.
    fn caller_name(&self, caller: &str) -> String {
        if caller == CHAT_CALLER { "The chat orchestrator".into() } else { self.pill_name(caller) }
    }

    /// Checks a request that names a caller. `None`: run it. `Some(reply)`: it was refused (the
    /// reply says which rule) or the person was asked first.
    pub(in crate::window) fn gate(&mut self, caller: &str, name: &str, args: &Value, window: &mut Window, cx: &mut Context<Self>) -> Option<Value> {
        // The chat's own API orchestrator has no terminal to fall back on: its tiers always apply.
        if !self.person.orchestrator_enabled && caller != CHAT_CALLER { return None; }
        // A plain shell in Canopy also has $HC_TERMINAL_ID: what you type there is you, not an agent.
        if caller != CHAT_CALLER && !self.live.get(caller).is_some_and(is_agent) { return None; }
        let command = crate::commands::find(name.split_once(':').map_or(name, |(n, _)| n))?;
        let targets = tier::targets(args);
        let tier = targets.iter().map(|t| tier::tier(Some(self.facts_for(caller, Some(t)))))
            .max().unwrap_or_else(|| tier::tier(Some(self.facts_for(caller, None))));
        let target = targets.first().map(String::as_str);
        if let Err(error) = tier::decide(command.name, command.authority, tier, Some(caller), target) {
            let who = self.caller_name(caller);
            self.toast(Toast { title: format!("{who} was refused {}", command.name), body: Some(error.clone()), level: Level::Warning,
                action: Some(if caller == CHAT_CALLER { ("canvas.pane_new".into(), json!({"kind": "chat"})) } else { ("agent.focus".into(), json!({"terminal": caller})) }) }, window, cx);
            return Some(json!({"error": error}));
        }
        if tier::needs_confirm(self.person.orchestrator_confirm, tier, command.effect) {
            let who = self.caller_name(caller);
            let what = if targets.is_empty() { command.name.to_owned() } else { format!("{} on {}", command.name, targets.join(", ")) };
            self.open_overlay(mods::new_overlay_id(), json!({"mod":"confirm","kind":"dialog","width":400,"props":{
                "title": format!("Let {who} run {}?", command.name),
                "detail": format!("The orchestrator asks to run {what}. Allow it once, or choose Always allow to stop asking (orchestrator.confirm = never)."),
                "destructive": command.effect == tier::Effect::Destroys, "accept": "Allow", "dontAsk": true, "dontAskLabel": "Always allow",
                "command": {"name": "orchestrator.run", "args": {"command": name, "args": args}}}}), window, cx);
            return Some(json!({"asked": "the person was asked to confirm; the command has not run. Wait for them, then check the result"}));
        }
        None
    }

    /// Runs one of the commands this file owns and answers the caller (unless it holds the reply).
    pub(in crate::window) fn orchestrator_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let r = match name {
            "canvas.pane_list" => match self.pane_list(a, cx) { Some(r) => r, None => return },
            "group.set" => self.group_set(a, cx),
            "group.tile" => self.group_tile(a, window, cx),
            "orchestrator.set" => self.orchestrator_set(a.get("terminal").and_then(Value::as_str), cx),
            "orchestrator.clear" => self.orchestrator_set(None, cx),
            "orchestrator.run" => self.orchestrator_run(a, window, cx),
            "config.get" => Self::config_get(a),
            "config.set" => self.config_set(a),
            "agent.stop" => self.agent_stop(a, cx),
            "agent.check" => Ok(json!({"ok": true})),
            other => Err(format!("{other} is not an orchestrator command")),
        };
        self.answer(r);
    }

    // ---- pane list ----------------------------------------------------------------------

    /// Every pane on the canvas. Terminals' recent lines come from the core off the UI thread:
    /// with a held reply the answer is sent when they are read (`None`), else it is read here.
    fn pane_list(&mut self, a: &Value, cx: &mut Context<Self>) -> Option<Result<Value, String>> {
        let lines = match &a["lines"] {
            Value::Null => self.person.orchestrator_recent_lines,
            v => match v.as_u64().filter(|n| *n <= 200) { Some(n) => n as u32, None => return Some(Err("lines is a whole number up to 200".into())) },
        };
        let only = a["group"].as_str().filter(|g| !g.is_empty());
        let doc = &self.canvas_state.doc;
        let edges = crate::wire::all(doc, |k| self.live.get(k).and_then(|r| r["parent"].as_str()).map(str::to_owned));
        let mut rows = vec![];
        let mut reads = vec![];
        for pane in &doc.panes {
            let terminal = matches!(pane.kind, canvas::Kind::Terminal { .. });
            let group = if terminal { self.label_of(&pane.id, GROUP) } else { doc.groups.get(&pane.id).map(String::as_str) };
            if only.is_some_and(|g| group != Some(g)) { continue; }
            let name = if terminal { self.pill_name(&pane.id) } else { pane_title(pane) };
            let project = pane.space.as_deref().and_then(|s| self.model.space(s)).map(|s| self.model.space_name(s, &home()));
            let parent = match &pane.kind {
                canvas::Kind::Sub { parent, .. } => Some(parent.clone()),
                _ => self.live.get(&pane.id).and_then(|r| r["parent"].as_str()).map(str::to_owned),
            };
            if terminal && lines > 0 { reads.push(pane.id.clone()); }
            rows.push(json!({
                "pane": pane.id, "kind": pane.kind_name(), "name": name, "project": project, "group": group,
                "status": if terminal { self.model.status(&pane.id) } else { None },
                "role": if terminal { self.label_of(&pane.id, ROLE) } else { None },
                "parent": parent, "peers": crate::wire::neighbors(&edges, &pane.id),
                "lease": self.leases.holder(&pane.id),
            }));
        }
        let core = self.core.clone();
        let finish = move |mut rows: Vec<Value>| {
            for row in &mut rows {
                let id = row["pane"].as_str().unwrap_or_default().to_owned();
                if reads.contains(&id) {
                    let text = core.read(&id, lines).unwrap_or_else(|e| format!("(cannot read: {e})"));
                    row["recent"] = json!(canvas::envelope(&id, "terminal", &[], &text));
                }
            }
            json!({"panes": rows})
        };
        match self.held_reply.take() {
            Some(tx) => {
                cx.background_executor().spawn(async move { let _ = tx.send(finish(rows)); }).detach();
                None
            }
            None => Some(Ok(finish(rows))),
        }
    }

    // ---- groups -------------------------------------------------------------------------

    fn group_set(&mut self, a: &Value, cx: &mut Context<Self>) -> Result<Value, String> {
        let id = a["pane"].as_str().ok_or("group.set needs pane")?;
        let name = a["name"].as_str().unwrap_or("").trim().to_owned();
        tier::valid_group(&name)?;
        let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        if matches!(pane.kind, canvas::Kind::Terminal { .. }) {
            self.set_label(id, GROUP, &name, cx)?;
        } else if name.is_empty() {
            self.canvas_state.doc.groups.remove(id);
            self.canvas_changed(cx);
        } else {
            self.canvas_state.doc.groups.insert(id.to_owned(), name.clone());
            self.canvas_changed(cx);
        }
        Ok(json!({"pane": id, "group": if name.is_empty() { Value::Null } else { json!(name) }}))
    }

    /// Writes one label through the runtime and shows it at once; the core's event repeats it.
    fn set_label(&mut self, terminal: &str, key: &str, value: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let rec = self.live.get_mut(terminal).ok_or_else(|| format!("no running terminal {terminal:?}"))?;
        if !rec["labels"].is_object() { rec["labels"] = json!({}); }
        if value.is_empty() { rec["labels"].as_object_mut().map(|m| m.remove(key)); } else { rec["labels"][key] = json!(value); }
        let (core, terminal, labels) = (self.core.clone(), terminal.to_owned(), json!({ key: value }));
        cx.background_executor().spawn(async move {
            if let Err(e) = core.label(&terminal, labels) { tracing::warn!("label {terminal}: {e}"); }
        }).detach();
        Ok(())
    }

    fn group_tile(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let name = a["name"].as_str().unwrap_or_default().trim();
        let doc = &self.canvas_state.doc;
        let members: Vec<String> = doc.panes.iter().filter(|p| matches!(p.kind, canvas::Kind::Terminal { .. }) && self.label_of(&p.id, GROUP) == Some(name)).map(|p| p.id.clone()).collect();
        if members.is_empty() { return Err(format!("no terminal is in group {name:?}: put one there with group.set")); }
        if members.len() < 2 { return Err(format!("group {name:?} has one terminal: tile view needs two or more")); }
        // Tile view tiles the selection when two or more are selected, so leave it, select, enter.
        if self.canvas_state.locked() { self.tile_canvas(true, window, cx); }
        self.canvas_state.selected = members.clone();
        self.tile_canvas(true, window, cx);
        Ok(json!({"group": name, "panes": members}))
    }

    // ---- the role -----------------------------------------------------------------------

    /// Gives the role to `terminal`, or to nobody. The previous holder loses it.
    fn orchestrator_set(&mut self, terminal: Option<&str>, cx: &mut Context<Self>) -> Result<Value, String> {
        if !self.person.orchestrator_enabled { return Err("the orchestrator is off: set orchestrator.enabled = true in config.toml".into()); }
        if let Some(t) = terminal {
            let rec = self.live.get(t).ok_or_else(|| format!("no running terminal {t:?}"))?;
            if !canvas_agent(rec) { return Err(format!("{t} is not an agent: only an agent can be the orchestrator")); }
        }
        let holders: Vec<String> = self.live.iter().filter(|(a, r)| r["labels"][ROLE] == ORCHESTRATOR && Some(a.as_str()) != terminal).map(|(a, _)| a.clone()).collect();
        for old in &holders { self.set_label(old, ROLE, "", cx)?; }
        if let Some(t) = terminal { self.set_label(t, ROLE, ORCHESTRATOR, cx)?; }
        cx.notify();
        Ok(json!({"orchestrator": terminal}))
    }

    /// What the confirm dialog runs: the command an orchestrator asked for, as the person.
    fn orchestrator_run(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let name = a["command"].as_str().ok_or("orchestrator.run needs command")?.to_owned();
        if a["dont_ask"] == true {
            settings::set_setting("orchestrator.confirm", &json!("never"))?;
            self.person.orchestrator_confirm = tier::Confirm::Never;
        }
        let reply = self.run_as(&name, a["args"].clone(), true, window, cx);
        match reply["error"].as_str() { Some(e) => Err(e.to_owned()), None => Ok(reply) }
    }

    // ---- config and stop ----------------------------------------------------------------

    fn config_get(a: &Value) -> Result<Value, String> {
        let key = a["key"].as_str().ok_or("config.get needs key")?;
        Ok(json!({"key": key, "value": settings::get_setting(key)?}))
    }

    fn config_set(&mut self, a: &Value) -> Result<Value, String> {
        let key = a["key"].as_str().ok_or("config.set needs key")?;
        settings::set_setting(key, &a["value"])?;
        // The file watcher applies it like a hand edit; the reply says what is stored now.
        Ok(json!({"key": key, "value": settings::get_setting(key)?}))
    }

    fn agent_stop(&mut self, a: &Value, cx: &mut Context<Self>) -> Result<Value, String> {
        let t = a["terminal"].as_str().ok_or("agent.stop needs terminal")?;
        if !self.live.contains_key(t) { return Err(format!("no running terminal {t:?}")); }
        self.kill(&[t.to_owned()], cx);
        Ok(json!({"stopped": t}))
    }
}
