//! Canvas mode owns the keyboard until the person leaves it. No timer or key sequences.
use super::*;
use crate::menu::MenuTab;

fn direction(value: &str) -> Option<canophy::Point> {
    match value {
        "left" => Some([-1., 0.]), "right" => Some([1., 0.]),
        "up" => Some([0., -1.]), "down" => Some([0., 1.]), _ => None,
    }
}

impl AppWindow {
    /// Laws 10 and 11: every pane is entered the same way, and `canophy::Enter` says what that
    /// gives. Terminals go through `canvas.enter`.
    pub(super) fn enter_pane(&mut self, id: &str, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id).cloned() else { return };
        self.canvas_state.selected = vec![id.to_owned()];
        self.canvas_state.wire.selected = None;
        if pane.terminal().is_some() { return self.canvas_keyboard("canvas.enter", &json!({}), person, window, cx); }
        self.focus.focus(window, cx);
        match canophy::traits(&pane.kind).enter {
            canophy::Enter::Program | canophy::Enter::Content => {
                self.canvas_state.mode = false;
                self.enter_fit(id, person, window, cx);
                match &pane.kind {
                    // An empty tab waits for an address; a page wakes.
                    canvas::Kind::Browser { .. } => {
                        let woke = match self.browser_url(id) {
                            Ok(url) if url.is_empty() => self.focus_browser_url(id, cx),
                            Ok(_) => self.wake_browser_result(id, window, cx),
                            Err(error) => Err(error),
                        };
                        if let Err(error) = woke { self.toast(Toast { title: "Page not opened".into(), body: Some(error), level: Level::Error, action: None }, window, cx); }
                    }
                    canvas::Kind::Visual { .. } => self.go_live(id, window, cx),
                    canvas::Kind::Sim { .. } => self.focus_sim(id, window, cx),
                    canvas::Kind::Terminal { .. } | canvas::Kind::File { .. }
                    | canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Mod { .. } => {}
                }
            }
        }
        cx.notify();
    }

    /// Whether Escape would leave the pane entered now.
    pub(in crate::window) fn escape_leaves_pane(&self) -> bool {
        self.has_canvas() && self.canvas_state.entered().is_some_and(|id| {
            !self.canvas_state.doc.docked(id) && self.canvas_state.doc.panes.iter().any(|p| p.id == id && canophy::escape_leaves(&canophy::traits(&p.kind)))
        })
    }

    /// Whether marks are being made on a pane, which takes presses then without being entered.
    pub(super) fn annotating(&self, id: &str) -> bool {
        self.canvas_state.annotation_starts.contains_key(id) || self.canvas_state.annotations.get(id).is_some_and(|a| a.annotating())
    }

    /// Intercept mode keys before GPUI actions or terminal input can consume them. Unbound keys
    /// are swallowed unless they carry ctrl, alt or cmd: those go on to the normal keymap (quit,
    /// the reset key), and the canvas holds the focus, so no terminal sees them.
    pub(in crate::window) fn canvas_key(&mut self, key: &gpui::Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.canvas_state.mode || !self.has_canvas() || self.overlays.iter().any(|o| o.kind.modal_keys()) { return false; }
        // Something else on the canvas has the keyboard (a rename, the thread input, the file column).
        if !self.focus.is_focused(window) { return false; }
        if key.key == "escape" && self.wire_cancel(window, cx) { return true; }
        if key.key == "escape" && self.canvas_state.browser_tab.is_some() { self.collapse_browser(window, cx); return true; }
        // A lone modifier tap (GPUI sends releasing Option as an "alt" key) is never swallowed:
        // its release must still reach the modifier listeners.
        if matches!(key.key.as_str(), "shift" | "control" | "alt" | "platform" | "function") { return false; }
        // Space held: drag pans (the key-up clears it).
        if key.key == "space" && !key.modifiers.modified() {
            if !self.canvas_state.space_down { self.canvas_state.space_down = true; cx.notify(); }
            return true;
        }
        if let Some(action) = crate::keys::canvas_action(key, cx) {
            if let Some(a) = action.as_any().downcast_ref::<ShellAction>() {
                self.run_action(a.id(), window, cx);
            } else if let Some(a) = action.as_any().downcast_ref::<crate::keys::CommandBinding>() {
                match a.command() {
                    Ok((name, args)) => self.run_key(&name, args, window, cx),
                    Err(error) => self.command_error("Key binding", &error, window, cx),
                }
            } else { window.dispatch_action(action, cx); }
            return true;
        }
        // The Linux Main Menu has a regular GPUI binding so users can override it.
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        if key.key == "f10" && !key.modifiers.modified() {
            return false;
        }
        let m = key.modifiers;
        !(m.control || m.alt || m.platform)
    }

    /// The room being shown; on Home, the selected space card's space.
    pub(super) fn keyboard_space(&self) -> Option<String> {
        let doc = &self.canvas_state.doc;
        doc.room.clone().or_else(|| self.canvas_state.selected.last().filter(|k| doc.spaces.iter().any(|s| &s.space == *k)).cloned())
    }

    /// What the keyboard can select in the current place: its cells and previews, and on Home the space cards.
    pub(super) fn keyboard_cells(&self) -> Vec<(String, canophy::Rect)> {
        let state = &self.canvas_state;
        let doc = state.shown.as_ref().unwrap_or(&state.doc);
        let camera = state.doc.camera;
        doc.panes.iter().filter(|c| doc.shown(c) && (c.boxed() || canvas::view_allows(&state.doc.view, self.live.get(&c.id).is_some_and(canvas_agent))))
            .map(|c| (c.id.clone(), canophy::layout::screen(camera, c, c.rect.array())))
            .chain(doc.spaces.iter().filter(|_| doc.room.is_none()).map(|s| (s.space.clone(), camera.rect_to_screen(s.rect)))).collect()
    }

    fn keyboard_select(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas_state.selected = vec![key.clone()];
        self.canvas_state.wire.selected = None;
        if let Some(pane) = self.model.pane_of(&key) { self.model.focus_pane(&pane); }
        if let Some(id) = self.keyboard_space() {
            self.model.active = Some(id);
        }
        self.focus.focus(window, cx);
        self.tile_canvas(false, window, cx);
        cx.notify();
    }

    /// Handle the canvas keyboard commands, reusing the existing cell and Wire actions.
    /// `person` is false for agents and scripts on the control socket (see `create_canvas`).
    pub(in crate::window) fn canvas_keyboard(&mut self, name: &str, args: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_canvas() { return self.fail("canvas is not shown"); }
        // `canvas.enter {pane}` enters that pane, wherever the selection is.
        if name == "canvas.enter" && let Some(pane) = args["pane"].as_str() {
            if !self.canvas_state.doc.panes.iter().any(|p| p.id == pane) { return self.fail(format!("no pane {pane}")); }
            self.keyboard_select(pane.to_owned(), window, cx);
        }
        let selected = self.canvas_state.selected.last().cloned();
        match name {
            "canvas.mode" => {
                if self.zoom_out_of_grid(window, cx) { return; }
                // Leaves the entered cell (it stays selected), or gives the canvas the keyboard.
                // A live page left behind would keep taking the pointer, so it rests.
                if let Some(id) = self.canvas_state.entered().map(str::to_owned) { self.rest_live_browser(&id, cx); }
                if !self.canvas_state.mode { self.leave_entered(window, cx); }
                self.canvas_state.mode = true;
                self.canvas_state.space_down = false;
                if selected.is_none() {
                    let cells = self.keyboard_cells();
                    if let Some((key, _)) = cells.first() {
                        self.keyboard_select(key.clone(), window, cx);
                    }
                }
                self.focus.focus(window, cx);
            }
            "canvas.leave" => {
                // With Ctrl held, Escape can be a bound key: it still only closes the switcher.
                if self.end_switch(None, window, cx) { return; }
                let busy = !self.canvas_state.synced.borrow().is_empty() || self.canvas_state.connecting.is_some();
                if !busy && self.zoom_out_of_grid(window, cx) { return; }
                let inside = !self.canvas_state.mode;
                if inside { self.leave_entered(window, cx); }
                // Esc ends sync input first. Then, like Figma: cancel a connection, else clear the selection, else go Home.
                if !self.canvas_state.synced.borrow().is_empty() {
                    self.canvas_state.synced.borrow_mut().clear();
                } else if self.canvas_state.connecting.take().is_none() {
                    if self.fitted().is_some() {
                        // One step at a time: out of the pane, then out of the fit it was in before.
                        if !inside {
                            self.leave_fit(window, cx);
                            self.canvas_state.selected.clear();
                        }
                    } else if !self.canvas_state.selected.is_empty() || self.canvas_state.wire.selected.is_some() {
                        self.canvas_state.selected.clear();
                        self.canvas_state.wire.selected = None;
                    } else if self.canvas_state.doc.room.is_some() {
                        return self.go_room(None, window, cx);
                    }
                }
                self.canvas_state.mode = true;
                self.focus.focus(window, cx);
            }
            "canvas.select_all" => {
                if !self.focus.is_focused(window) { return; }
                let doc = &self.canvas_state.doc;
                self.canvas_state.selected = doc.panes.iter().filter(|c| c.terminal().is_some() && doc.shown(c)).map(|c| c.id.clone()).collect();
            }
            "canvas.enter" => {
                if let Some(from) = self.canvas_state.connecting.clone() {
                    // It would wire whatever the user started from: an agent wires with wire.connect.
                    if !person { return self.fail("only the user can finish a wire started on the canvas; use wire.connect"); }
                    let Some(to) = selected else { return self.fail("select the other pane first"); };
                    let result = self.run_as("wire.connect", json!({"a":from,"b":to}), true, window, cx);
                    if let Some(error) = result["error"].as_str() { return self.fail(error); }
                    self.canvas_state.connecting = None;
                    self.canvas_state.wire.selected = Some((from, to));
                } else if let Some(key) = selected {
                    if self.canvas_state.doc.room.is_none() && self.canvas_state.doc.spaces.iter().any(|s| s.space == key) {
                        // Enter on a space card goes inside it; the keyboard stays on the canvas.
                        self.go_room(Some(key), window, cx);
                        return;
                    }
                    let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == key);
                    let terminal = pane.is_some_and(|p| p.terminal().is_some());
                    let file = pane.and_then(|p| p.file()).map(str::to_owned);
                    if terminal {
                        if !self.live.contains_key(&key) { return self.fail("no running terminal"); }
                        // In a tab: entering it is showing the tab.
                        if self.canvas_state.doc.docked(&key) { return self.select_panel_tab(crate::canvas::PanelTab::Pane(key), window, cx); }
                        if self.canvas_state.popped.contains_key(&key) {
                            self.pop_canvas(key.clone(), true, window, cx);
                        }
                        if let Some(pane) = self.model.pane_of(&key) { self.model.focus_pane(&pane); }
                        if let Some(t) = self.focused_cell() { t.focus.focus(window, cx); }
                        self.canvas_state.mode = false;
                        self.enter_fit(&key, person, window, cx);
                    } else if let Some(path) = file {
                        // The keyboard opens a file as a tab; a double-click works in it on the canvas.
                        self.open_preview(json!({"path":path}), true, window, cx);
                        self.canvas_state.mode = false;
                        self.enter_fit(&key, person, window, cx);
                    } else {
                        self.enter_pane(&key, person, window, cx);
                    }
                } else { self.canvas_state.mode = false; }
            }
            "canvas.switch" => {
                // Only a person holds a key down; the switcher has no use without one.
                if !person { return self.fail("only the person can switch panes; use pane.focus"); }
                let by = match args["direction"].as_str() { Some("next") => 1, Some("prev") => -1, _ => return self.fail("direction is next or prev") };
                self.switch_pane(by, window, cx);
                return;
            }
            "canvas.go" => {
                let Some(d) = args["direction"].as_str().and_then(direction) else { return self.fail("use left, right, up or down"); };
                let cells = self.keyboard_cells();
                let rects: Vec<_> = cells.iter().map(|(_, r)| *r).collect();
                let next = selected.and_then(|key| cells.iter().position(|(k, _)| *k == key))
                    .and_then(|i| canvas::nearest(&rects, rects[i], d)).or_else(|| self.canvas_state.selected.is_empty().then_some(0));
                if let Some((key, _)) = next.and_then(|i| cells.get(i)) { self.keyboard_select(key.clone(), window, cx); }
            }
            "canvas.space" => {
                // In the spaces strip's order: next / prev step, a number goes into that space,
                // recent / oldest walk the spaces by when they were last entered.
                let ids = super::strip_spaces(&self.model);
                let n = ids.len();
                if n == 0 { return self.fail("no spaces yet"); }
                let room = self.canvas_state.doc.room.clone();
                let i = room.as_ref().and_then(|id| ids.iter().position(|s| s == id));
                let id = match args["direction"].as_str() {
                    Some("next") => ids[i.map_or(0, |i| (i + 1) % n)].clone(),
                    Some("prev") => ids[i.map_or(n - 1, |i| (i + n - 1) % n)].clone(),
                    Some(d @ ("recent" | "oldest")) => {
                        let Some(id) = super::recent_space(&self.canvas_state.recent, &ids, room.as_ref(), d == "oldest") else { return };
                        id
                    }
                    Some(k) if ids.iter().any(|s| s == k) => k.to_owned(),
                    Some(k) => match k.parse::<usize>() {
                        Ok(k) if (1..=n).contains(&k) => ids[k - 1].clone(),
                        _ => return self.fail(format!("no space {k}")),
                    },
                    None => return self.fail("use next, prev, recent, oldest or a number"),
                };
                self.go_room(Some(id), window, cx);
                return;
            }
            "canvas.home" => {
                self.go_room(None, window, cx);
                return;
            }
            "canvas.connect" => {
                let Some(key) = selected.filter(|k| self.canvas_state.doc.panes.iter().any(|c| c.id == *k)) else { return self.fail("select a pane first"); };
                if !self.canvas_state.mode { self.leave_entered(window, cx); }
                self.canvas_state.mode = true;
                self.canvas_state.connecting = Some(key);
            }
            "canvas.nudge" => {
                let Some(d) = args["direction"].as_str().and_then(direction) else { return self.fail("use left, right, up or down"); };
                let Some(key) = selected else { return self.fail("select a pane first"); };
                self.end_canvas_drag(cx);
                self.begin_layout();
                // Tile view locks the canvas, so `nudge` moves nothing there.
                if self.canvas_state.nudge(&key, d, self.person.canvas_gap) {
                    self.solve_layout(Some(&key), None, cx);
                    self.canvas_state.end_drag();
                    self.canvas_changed(cx);
                } else { self.canvas_state.end_drag(); }
            }
            "canvas.new" | "canvas.agents" => {
                let space = self.canvas_state.doc.room.clone();
                let mut at = json!({});
                if name == "canvas.new" {
                    // Near the view's top left; `create_canvas` moves it on to a free spot.
                    let [x, y] = self.canvas_state.doc.camera.to_world([0., 0.]);
                    at["point"] = json!([x + NEW_PANE_INSET, y + NEW_PANE_INSET]);
                }
                if let Some(id) = space { at["space"] = json!(id); }
                if name == "canvas.agents" {
                    if let Some(machine) = at["space"].as_str().and_then(|id| self.model.space(id)).and_then(|s| s.machine.as_ref()) {
                        at["machine"] = json!(machine);
                    }
                    self.open_menu(MenuTab::CanvasAgents, at, crate::menu::MenuAt::Above, window, cx);
                } else {
                    // `like`: start what the selected cell runs (in its space, so its folder), else a plain terminal.
                    if args["like"] == true {
                        let rec = selected.as_deref().and_then(|key| self.live.get(key));
                        if let Some(run) = rec.and_then(|rec| super::like_run(rec, &crate::programs::startable())) { at["argv"] = json!(run); }
                    }
                    self.create_canvas(at, person, window, cx);
                }
            }
            _ => unreachable!(),
        }
        self.sync(window, cx);
        if (self.canvas_state.mode || name == "canvas.leave") && !self.overlays.iter().any(|o| o.kind.modal_keys()) { self.focus.focus(window, cx); }
        cx.notify();
    }
}

/// How far each ⌘T pane steps down and right from the last (world px).
const NEW_PANE_INSET: f32 = 32.;

impl State {
    /// Moves one pane a gap in `direction`: world px on the canvas, the same screen px when pinned.
    fn nudge(&mut self, key: &str, direction: canophy::Point, gap: f32) -> bool {
        let d = [direction[0] * gap, direction[1] * gap];
        self.step(canophy::Intent::Move { ids: vec![key.to_owned()], world: d, screen: d }).panes
    }
}
