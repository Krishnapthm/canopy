//! A visual (src/visual.rs) open in a browser pane: its Versions menu, and the commands that
//! show, restore and open its versions. The pane itself is the ordinary HTML file pane.
//! docs/wiki/Visuals.md explains the feature.
use super::*;
use crate::menu::Item;
use crate::visual::{Version, Visual};
use super::browser::Host;

/// The Versions rows for a visual pane: the working copy, the newest snapshots, and what can be
/// done with the one showing.
pub(super) fn version_items(id: &str, visual: &Visual) -> Vec<Item> {
    let now = std::time::SystemTime::now();
    let mut items = vec![
        Item::heading("Versions"),
        Item::new("Latest", "canvas.visual_show", json!({"pane": id, "version": "latest"})).checked(visual.at == Version::Working),
    ];
    let snapshots = crate::visual::snapshots(&visual.dir()).unwrap_or_default();
    // shortcut: the menu lists the 12 newest; older ones are reached with canopy visual ls, add paging if people keep more.
    for (n, at) in snapshots.iter().rev().take(12) {
        let label = format!("v{n} · {}", crate::visual::ago(*at, now));
        items.push(Item::new(label, "canvas.visual_show", json!({"pane": id, "version": n})).checked(visual.at == Version::Snapshot(*n)));
    }
    if let Version::Snapshot(n) = visual.at {
        items.push(Item::new(format!("Restore v{n}"), "canvas.visual_restore", json!({"pane": id})));
        items.push(Item::new(format!("Open v{n} beside"), "canvas.visual_beside", json!({"pane": id})));
    }
    items
}

impl AppWindow {
    /// `canvas.visual_versions|visual_show|visual_restore|visual_beside` on a visual's browser
    /// pane, and `canvas.visual_check` for `canopy visual check`.
    pub(in crate::window) fn visual_command(&mut self, name: &str, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        if name == "canvas.visual_check" { return self.visual_check(a, window, cx); }
        let id = match self.browser_target(a) { Ok(id) => id, Err(e) => return self.fail(e) };
        let Some(visual) = self.shown_visual(&id) else {
            return self.fail(format!("pane {id} does not show a visual (a .canopy/visuals/<name>/ page)"));
        };
        match name {
            "canvas.visual_versions" => {
                let items = version_items(&id, &visual);
                self.show_browser_menu(&id, Host::Pane, items, window, cx);
            }
            "canvas.visual_show" => {
                let at = match &a["version"] {
                    Value::String(s) if s == "latest" => Version::Working,
                    Value::Number(n) => match n.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0) {
                        Some(n) => Version::Snapshot(n),
                        None => return self.fail("version must be \"latest\" or a version number"),
                    },
                    _ => return self.fail("version must be \"latest\" or a version number"),
                };
                let file = visual.file(at);
                if !file.is_file() { return self.fail(format!("{} has no {}", visual.name.as_str(), at.label())); }
                let shown = browser::browser_target_url(&file.to_string_lossy()).and_then(|url| self.load_browser(&id, &url, false, window, cx));
                match shown {
                    Ok(()) => self.answer(Ok(json!({"pane": id, "version": at.label()}))),
                    Err(e) => self.command_error("Version not shown", &e, window, cx),
                }
            }
            "canvas.visual_restore" => {
                let Version::Snapshot(n) = visual.at else { return self.fail("choose an older version to restore first") };
                let restored = crate::visual::restore(&visual.dir(), n, self.person.visuals_keep).map_err(|e| format!("cannot restore v{n}: {e}"))
                    .and_then(|saved| {
                        let url = browser::browser_target_url(&visual.file(Version::Working).to_string_lossy())?;
                        self.load_browser(&id, &url, false, window, cx)?;
                        Ok(saved)
                    });
                match restored {
                    Ok(saved) => self.answer(Ok(json!({"pane": id, "restored": n, "saved": saved}))),
                    Err(e) => self.command_error("Version not restored", &e, window, cx),
                }
            }
            "canvas.visual_beside" => {
                let Version::Snapshot(n) = visual.at else { return self.fail("choose an older version to open beside the latest") };
                let path = visual.file(Version::Snapshot(n));
                self.pane_command("canvas.pane_new", &json!({"kind": "file", "path": path}), person, window, cx);
            }
            _ => self.fail(format!("unknown visual command {name}")),
        }
    }
}
