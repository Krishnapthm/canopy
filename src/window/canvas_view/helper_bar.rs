//! Shared pane helper bars. See docs/site/content/panes.md.
use super::*;
use crate::settings::HeaderButton;

/// One button of a pane's helper bar: an icon running an app command.
pub(super) struct BarAction {
    pub icon: SharedString,
    pub label: SharedString,
    pub command: String,
    pub args: Value,
}

/// The helper bar buttons for a pane, left to right. Expanded terminals split, zoom and
/// close from their header. Sim panes also pin and dock as a tab before Connect.
/// Docked, the bar is the panel header's: it offers Move to canvas, and leaves out Expand and
/// Close (the tab closes the pane).
pub(super) fn pane_actions(pane: &canvas::Pane, hint: Option<&mods::PaneHint>, docked: bool, mode: Option<FileMode>) -> Vec<BarAction> {
    let mut actions = kind_actions(pane, hint);
    match &pane.kind {
        canvas::Kind::File { path, .. } if file_view::can_preview(Path::new(path)) => {
            actions.insert(0, file_view::mode_action(path, file_view::file_host_mode(path, mode.unwrap_or_else(|| FileMode::default_for(Path::new(path)))), Some(&pane.id)));
        }
        canvas::Kind::Browser { source: Some(path), .. } => {
            actions.insert(0, file_view::mode_action(path, FileMode::Preview, Some(&pane.id)));
            if crate::visual::Visual::parse(Path::new(path)).is_some() {
                actions.insert(1, BarAction { icon: "icons/layers.svg".into(), label: "Versions".into(), command: "canvas.visual_versions".into(), args: json!({"pane":pane.id}) });
            }
        }
        _ => {}
    }
    if let Some(path) = pane.path().filter(|path| cfg!(target_os = "macos") && preview_external_path(Path::new(path))) {
        let at = actions.iter().position(|a| a.command == "canvas.connect").unwrap_or(actions.len());
        actions.insert(at, BarAction { icon: "icons/external-link.svg".into(), label: "Open in Preview".into(), command: "preview.external".into(), args: json!({"path":path}) });
    }
    // Panes move between the canvas and a tab from their header.
    let tabs = canophy::traits(&pane.kind).tabs;
    let at = actions.iter().position(|a| a.command == "canvas.connect").unwrap_or(actions.len());
    if matches!(pane.kind, canvas::Kind::Browser { .. } | canvas::Kind::Sim { .. } | canvas::Kind::Mod { .. }) && tabs == canophy::TabUse::Default {
        let extra = if docked { vec![dock_action(false)] } else {
            let (icon, label, pinned) = if pane.pinned.is_some() { ("icons/pin-off.svg", "Unpin", false) } else { ("icons/pin.svg", "Pin to screen", true) };
            vec![BarAction { icon: icon.into(), label: label.into(), command: "canvas.pane_pin".into(), args: json!({"pinned":pinned}) }, dock_action(true)]
        };
        actions.splice(at..at, extra);
        if docked {
            actions.retain(|a| !matches!(a.command.as_str(), "canvas.sim_zoom" | "canvas.close"));
        }
    } else if tabs != canophy::TabUse::File {
        actions.insert(at, dock_action(!docked));
        // A tab closes from its own x, and is already entered.
        actions.retain(|a| !docked || !matches!(a.command.as_str(), "canvas.close" | "canvas.enter"));
    }
    actions
}

/// Moves the pane into a tab (`docked`), or back onto the canvas.
fn dock_action(docked: bool) -> BarAction {
    let (icon, label) = if docked { ("icons/open-tab.svg", "Open as tab") } else { ("icons/layout-grid.svg", "Move to canvas") };
    BarAction { icon: icon.into(), label: label.into(), command: "canvas.pane_dock".into(), args: json!({"docked":docked}) }
}

fn kind_actions(pane: &canvas::Pane, hint: Option<&mods::PaneHint>) -> Vec<BarAction> {
    match &pane.kind {
        canvas::Kind::Terminal { .. } => vec![
            BarAction { icon: "icons/square-terminal.svg".into(), label: "Enter".into(), command: "canvas.enter".into(), args: json!({}) },
            BarAction { icon: "icons/link.svg".into(), label: "Connect".into(), command: "canvas.connect".into(), args: json!({}) },
        ],
        canvas::Kind::File { path, .. } => vec![
            BarAction { icon: "icons/search.svg".into(), label: "Find".into(), command: "file.find".into(), args: json!({"pane":pane.id}) },
            BarAction { icon: "icons/open-tab.svg".into(), label: "Open as tab".into(), command: "preview.open".into(), args: json!({"path":path}) },
            BarAction { icon: "icons/link.svg".into(), label: "Connect".into(), command: "canvas.connect".into(), args: json!({}) },
            BarAction { icon: "icons/x.svg".into(), label: "Close".into(), command: "canvas.close".into(), args: json!({}) },
        ],
        canvas::Kind::Image { .. } => vec![
            BarAction { icon: "icons/message-square-plus.svg".into(), label: "Comment on image".into(), command: "canvas.pane_quote".into(), args: json!({}) },
            BarAction { icon: "icons/link.svg".into(), label: "Connect".into(), command: "canvas.connect".into(), args: json!({}) },
            BarAction { icon: "icons/x.svg".into(), label: "Close".into(), command: "canvas.close".into(), args: json!({}) },
        ],
        canvas::Kind::Pdf { highlights, .. } => {
            let mut actions: Vec<_> = [
                ("icons/zoom-out.svg", "Zoom out", "canvas.pdf_zoom_out"),
                ("icons/scan.svg", "Reset zoom", "canvas.pdf_zoom_reset"),
                ("icons/zoom-in.svg", "Zoom in", "canvas.pdf_zoom_in"),
            ].into_iter().map(|(icon, label, command)| BarAction { icon: icon.into(), label: label.into(), command: command.into(), args: json!({}) }).collect();
            actions.extend([
                BarAction { icon: "icons/search.svg".into(), label: "Find".into(), command: "canvas.pdf_find".into(), args: json!({}) },
                BarAction { icon: "icons/highlighter.svg".into(), label: "Highlight text".into(), command: "canvas.pdf_highlight".into(), args: json!({}) },
                BarAction { icon: "icons/chevron-up.svg".into(), label: "Previous page".into(), command: "canvas.pdf_prev".into(), args: json!({}) },
                BarAction { icon: "icons/chevron-down.svg".into(), label: "Next page".into(), command: "canvas.pdf_next".into(), args: json!({}) },
            ]);
            if !highlights.is_empty() {
                actions.push(BarAction { icon: "icons/eraser.svg".into(), label: "Clear highlights".into(), command: "canvas.pdf_clear".into(), args: json!({}) });
            }
            actions.extend([
                BarAction { icon: "icons/link.svg".into(), label: "Connect".into(), command: "canvas.connect".into(), args: json!({}) },
                BarAction { icon: "icons/x.svg".into(), label: "Close".into(), command: "canvas.close".into(), args: json!({}) },
            ]);
            actions
        }
        canvas::Kind::Mod { .. } => hint.into_iter().flat_map(|h| &h.actions).map(|a| BarAction {
            icon: a.icon.clone().into(), label: a.label.clone().into(), command: a.command.clone(), args: a.args.clone(),
        }).chain([
            BarAction { icon: "icons/link.svg".into(), label: "Connect".into(), command: "canvas.connect".into(), args: json!({}) },
            BarAction { icon: "icons/x.svg".into(), label: "Close".into(), command: "canvas.close".into(), args: json!({}) },
        ]).collect(),
        canvas::Kind::Sim { udid } if udid.is_empty() => vec![
                        BarAction { icon: "icons/link.svg".into(), label: "Connect".into(), command: "canvas.connect".into(), args: json!({}) },
            BarAction { icon: "icons/x.svg".into(), label: "Close".into(), command: "canvas.close".into(), args: json!({"pane":pane.id}) },
        ],
        canvas::Kind::Sim { udid } => [
            ("icons/zoom-out.svg", "Zoom out", "canvas.sim_zoom", json!({"step":"out"})),
            ("icons/scan.svg", "Actual size", "canvas.sim_zoom", json!({"step":"actual"})),
            ("icons/zoom-in.svg", "Zoom in", "canvas.sim_zoom", json!({"step":"in"})),
            ("icons/rotate-cw.svg", "Default size", "canvas.sim_zoom", json!({"step":"default"})),
            ("icons/picture-in-picture-2.svg", "Pop out", "canvas.sim_pop", json!({})),
            ("icons/smartphone.svg", "Choose device", "canvas.sim_device", json!({})),
            ("icons/external-link.svg", "Open in Device Hub", "canvas.sim_hub", json!({})),
            ("icons/link.svg", "Connect", "canvas.connect", json!({})),
            ("icons/x.svg", "Close", "canvas.close", json!({"pane":pane.id})),
        ].into_iter().filter(|a| a.2 != "canvas.sim_hub" || !is_phone(udid)).map(|(icon, label, command, args)| BarAction { icon: icon.into(), label: label.into(), command: command.into(), args }).collect(),
        canvas::Kind::Visual { path, page } => {
            let mut actions = vec![BarAction { icon: "icons/layers.svg".into(), label: "Versions".into(), command: "canvas.visual_versions".into(), args: json!({"pane":pane.id}) }];
            // A drawn picture takes a comment on the whole drawing; a live page annotates like a browser.
            if page.is_none() {
                actions.push(BarAction { icon: "icons/message-square-plus.svg".into(), label: "Comment on visual".into(), command: "canvas.pane_quote".into(), args: json!({}) });
            } else if crate::visual::Format::of(Path::new(path)) == Some(crate::visual::Format::Html) {
                actions.push(BarAction { icon: "icons/pencil.svg".into(), label: "Annotate".into(), command: "canvas.browser_annotate".into(), args: json!({"pane":pane.id}) });
            }
            actions.extend([
                BarAction { icon: "icons/external-link.svg".into(), label: "Open outside Canopy".into(), command: "canvas.visual_open_outside".into(), args: json!({"pane":pane.id}) },
                BarAction { icon: "icons/link.svg".into(), label: "Connect".into(), command: "canvas.connect".into(), args: json!({}) },
                BarAction { icon: "icons/x.svg".into(), label: "Close".into(), command: "canvas.close".into(), args: json!({}) },
            ]);
            actions
        }
        canvas::Kind::Browser { .. } => vec![
            BarAction { icon: "icons/link.svg".into(), label: "Connect".into(), command: "canvas.connect".into(), args: json!({}) },
            BarAction { icon: "icons/x.svg".into(), label: "Close".into(), command: "canvas.close".into(), args: json!({}) },
        ],
    }
}

/// Replaces Connect and Close with Back to commands (park) and Stop (kill).
fn command_actions(mut actions: Vec<BarAction>, terminal: &str) -> Vec<BarAction> {
    actions.retain(|a| a.command != "canvas.connect" && a.command != "canvas.close");
    actions.push(BarAction { icon: "icons/undo-2.svg".into(), label: "Back to commands".into(), command: "terminal.park".into(), args: json!({ "terminal": terminal }) });
    actions.push(BarAction { icon: "icons/square.svg".into(), label: "Stop".into(), command: "terminal.kill".into(), args: json!({ "terminal": terminal }) });
    actions
}

/// Shuts down the device belonging to this bar's pane.
#[cfg(target_os = "macos")]
pub(super) fn sim_shutdown_action(pane: &str) -> BarAction {
    BarAction {
        icon: "icons/square.svg".into(), label: "Shut down".into(),
        command: "canvas.sim_shutdown".into(), args: json!({"pane":pane}),
    }
}

fn is_phone(udid: &str) -> bool { crate::device::Id::parse(udid).platform() == Some(crate::device::Platform::Android) }

/// Device actions shared by the simulator pane, its tab and its pop-out. A phone has the three
/// Android buttons and turns; a simulator has Home.
pub(super) fn sim_device_actions(pane: &canvas::Pane) -> Vec<BarAction> {
    let button = |icon: &'static str, label: &'static str, button: &str| (icon, label, "canvas.sim_press", json!({"button":button}));
    let mut actions = if pane.sim().is_some_and(is_phone) {
        vec![button("icons/arrow-left.svg", "Back", "back"), ("icons/house.svg", "Home", "canvas.sim_home", json!({})),
            button("icons/layers.svg", "Recent apps", "recents"), button("icons/smartphone.svg", "Rotate", "rotate")]
    } else { vec![("icons/house.svg", "Home", "canvas.sim_home", json!({}))] };
    actions.extend([
        ("icons/rotate-cw.svg", "Refresh", "canvas.sim_refresh", json!({})),
        ("icons/camera.svg", "Screenshot", "canvas.sim_screenshot", json!({})),
        ("icons/video.svg", "Record", "canvas.sim_record", json!({})),
        ("icons/pencil.svg", "Annotate", "canvas.sim_annotate", json!({})),
    ]);
    actions.into_iter().map(|(icon, label, command, args)| BarAction { icon: icon.into(), label: label.into(), command: command.into(), args }).collect()
}

/// Whether a pane's Connect button shows as active: its wire follows the pointer, or any edge
/// (drawn or born) touches it.
fn connect_active(id: &str, wiring: Option<&str>, edges: &[canvas::Wire]) -> bool {
    wiring == Some(id) || edges.iter().any(|w| w.a == id || w.b == id)
}

pub(super) fn bar_shell(s: f32) -> Div {
    div().flex().p(px(2. * s)).gap(px(2. * s)).rounded(px(ui::RADIUS))
        .bg(c("popover")).border_1().border_color(c("border")).shadow_md()
}

impl AppWindow {
    /// Keep floating bars out of the way during canvas gestures.
    pub(super) fn bars_hidden(&self) -> bool {
        let state = &self.canvas_state;
        state.drag.is_some() || state.cell_resize.is_some() || state.preview_drag.is_some()
            || state.space_drag.is_some() || state.marquee.is_some() || state.rest.is_some() || (state.wire.drag.is_some() && !state.wire.sticky)
            || state.region.is_some()
    }

    fn helper_actions(&self, pane: &canvas::Pane, cx: &App) -> Vec<BarAction> {
        let hint = pane.mod_name().and_then(|name| self.folders.get(name)).and_then(|f| f.hint.pane.as_ref());
        let docked = self.canvas_state.doc.docked(&pane.id);
        let mut actions = pane_actions(pane, hint, docked, pane.file().map(|path| self.canvas_state.file_mode(&FileHost::Card { pane: pane.id.clone() }, path)));
        if self.paused_agent(pane).is_some() {
            actions.insert(0, BarAction {
                icon: "icons/arrow-right.svg".into(),
                label: "Resume session".into(),
                command: "canvas.resume".into(),
                args: json!({"pane":pane.id}),
            });
        }
        // A running agent can be made the orchestrator; the one that is can give the role up.
        if let Some(addr) = pane.terminal() && self.live.get(addr).is_some_and(canvas_agent) && self.person.orchestrator_enabled {
            let (label, command, args) = if self.orchestrator().as_deref() == Some(addr) {
                ("Clear orchestrator", "orchestrator.clear", json!({}))
            } else {
                ("Make orchestrator", "orchestrator.set", json!({"terminal":addr}))
            };
            let at = actions.iter().position(|a| a.command == "canvas.connect").unwrap_or(actions.len());
            actions.insert(at, BarAction { icon: "icons/crown.svg".into(), label: label.into(), command: command.into(), args });
        }
        // A plan is edited in a tab, which holds the editor and its Done.
        if let canvas::Kind::File { path, role: canvas::FileRole::Plan } = &pane.kind {
            for action in actions.iter_mut().filter(|action| action.command == "file.mode") {
                *action = BarAction { icon: "mods/workspace-chrome/square-pen.svg".into(), label: "Edit plan".into(), command: "file.mode".into(), args: json!({"path":path,"mode":"source"}) };
            }
        }
        // Who holds a simulator or browser, and the way to take it back.
        if let Some(holder) = self.leases.holder(&pane.id) {
            actions.insert(0, BarAction { icon: "icons/lock.svg".into(), label: format!("Held by {}: Release", self.terminal_name(holder)).into(),
                command: "canvas.pane_release".into(), args: json!({"pane": pane.id}) });
        }
        if let canvas::Kind::Pdf { path, highlights } = &pane.kind {
            let target = crate::comments::Target::Pdf(Path::new(path).to_owned());
            if !highlights.is_empty() || self.canvas_state.comment_sets.get(&target).is_some_and(|set| !set.comments.is_empty()) {
                if !actions.iter().any(|action| action.command == "canvas.pdf_clear") {
                    let at = actions.iter().position(|action| action.command == "canvas.connect").unwrap_or(actions.len());
                    actions.insert(at, BarAction {
                        icon: "icons/eraser.svg".into(),
                        label: "Clear highlights".into(),
                        command: "canvas.pdf_clear".into(),
                        args: json!({"pane":pane.id}),
                    });
                }
            }
        }
        #[cfg(target_os = "macos")]
        let actions = self.sim_relabel(&pane.id, actions, cx);
        #[cfg(not(target_os = "macos"))]
        let _ = cx;
        if let Some(addr) = pane.terminal()
            && self.is_quick_command(addr)
        {
            return command_actions(actions, addr);
        }
        actions
    }

    /// The header's buttons, `pane.header.button_list` in order, for boxed panes and terminals. A button shows only where it applies to the pane;
    /// every other action is in the pane's right-click menu.
    pub(super) fn header_buttons(&self, id: &str, cx: &mut Context<Self>) -> Vec<gpui::Stateful<Div>> {
        self.header_buttons_of(id, &self.person.pane_header_button_list, cx)
    }

    pub(super) fn header_buttons_of(&self, id: &str, list: &[HeaderButton], cx: &mut Context<Self>) -> Vec<gpui::Stateful<Div>> {
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return vec![] };
        let actions = self.helper_actions(pane, cx);
        let terminal = pane.terminal().is_some();
        let locked = self.canvas_state.locked();
        let zoomed = self.canvas_state.tile.as_ref().map_or(true, |tile| tile.zoomed.as_deref() == Some(id));
        let found = |wanted: &dyn Fn(&BarAction) -> bool| actions.iter().find(|a| wanted(a))
            .map(|a| (a.icon.clone(), a.label.clone(), a.command.clone(), a.args.clone()));
        let own = |icon: &'static str, label: &'static str, command: &str, args: Value| Some((icon.into(), label.into(), command.to_owned(), args));
        self.tile_grip(id, cx).into_iter().chain(list.iter().enumerate().filter_map(|(index, button)| {
            let action: Option<(SharedString, SharedString, String, Value)> = match button {
                HeaderButton::Color => return Some(self.pane_color_swatch(id, cx)),
                HeaderButton::OpenAsTab => found(&|a| a.command == "preview.open" || a.command == "canvas.pane_dock"),
                HeaderButton::Fit => own("icons/maximize.svg", "Fit pane", "canvas.fit", json!({})).filter(|_| !locked),
                // A terminal is a tab's pane; its close ends that pane.
                HeaderButton::Close if terminal => own("mods/pane/close.svg", "Close", "pane.close", json!({"pane":id})),
                HeaderButton::Close => found(&|a| a.command == "canvas.close"),
                HeaderButton::SplitRight => own("mods/pane/split-right.svg", "Split right", "pane.split", json!({"pane":id,"direction":"right"})).filter(|_| terminal),
                HeaderButton::SplitDown => own("mods/pane/split-down.svg", "Split down", "pane.split", json!({"pane":id,"direction":"down"})).filter(|_| terminal),
                HeaderButton::Zoom => {
                    let (icon, label) = if zoomed { ("mods/pane/unzoom.svg", "Unzoom") } else { ("mods/pane/zoom.svg", "Zoom") };
                    own(icon, label, "pane.zoom", json!({"pane":id})).filter(|_| terminal && locked)
                }
                HeaderButton::Connect => found(&|a| a.command == "canvas.connect"),
                HeaderButton::Orchestrator => found(&|a| a.command.starts_with("orchestrator.")),
                HeaderButton::Source => found(&|a| a.command == "file.mode"),
                HeaderButton::Search => found(&|a| a.command == "file.find" || a.command == "canvas.pdf_find"),
            };
            let (icon, label, command, args) = action?;
            let binding = match button {
                HeaderButton::SplitRight => "pane.split:right".to_owned(),
                HeaderButton::SplitDown => "pane.split:down".to_owned(),
                _ => command.clone(),
            };
            let id = id.to_owned();
            let active = command == "canvas.connect" && self.connect_on(&id);
            let name = format!("header-button-{id}-{index}");
            Some(pane_action(SharedString::from(name.clone()), name, icon, label.clone(), active, cx)
                .tooltip(strip_tooltip(label.to_string(), Some(&binding)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    // Connect draws a wire with the pointer; the keyboard's `c` runs canvas.connect.
                    if command == "canvas.connect" { return this.wire_start(&id, e.position(), window, cx); }
                    // These name their pane, and leave the keyboard where it is.
                    if command.starts_with("pane.") { return this.run(&command, args.clone(), window, cx); }
                    // From a tab, Fit takes the pane back to the canvas first.
                    if command == "canvas.fit" && this.canvas_state.doc.docked(&id) {
                        this.run("canvas.pane_dock", json!({"pane":id,"docked":false}), window, cx);
                        return this.fit_pane(&id, window, cx);
                    }
                    this.focus.focus(window, cx);
                    this.canvas_state.selected = vec![id.clone()];
                    this.run_key(&command, args.clone(), window, cx);
                })))
        })).collect()
    }

    fn connect_on(&self, id: &str) -> bool {
        let state = &self.canvas_state;
        let wiring = state.wire.drag.as_ref().filter(|_| state.wire.sticky).map(|d| d.0.as_str());
        let edges = crate::wire::all(&state.doc, |k| self.live.get(k).and_then(|r| r["parent"].as_str()).map(str::to_owned));
        connect_active(id, wiring, &edges)
    }

    /// Reuse helper actions when the pane is too crowded for a bar.
    pub(super) fn pane_helper_menu_items(&self, id: &str, cx: &App) -> Vec<Item> {
        self.canvas_state.doc.panes.iter().find(|p| p.id == id)
            .map(|p| self.helper_actions(p, cx).into_iter()
                .map(|a| Item::new(a.label.to_string(), &a.command, a.args).icon(a.icon.to_string(), true))
                .chain(self.canvas_state.is_cell(id).then(|| Item::new("Ungroup", "canvas.ungroup", json!({"pane":id})).icon("icons/layout-grid.svg", true)))
                .collect())
            .unwrap_or_default()
    }

    /// One helper bar at scale `s`, positioned by its caller. `connected` highlights Connect.
    pub(super) fn bar(&self, id: &str, actions: Vec<BarAction>, s: f32, connected: bool, cx: &mut Context<Self>) -> Div {
        self.bar_in(bar_shell(s).flex_nowrap(), id, actions, s, connected, cx)
    }

    /// The same buttons flat in a toolbar row (a docked pane's header), with no shell around them.
    pub(super) fn toolbar(&self, id: &str, actions: Vec<BarAction>, connected: bool, cx: &mut Context<Self>) -> Div {
        self.bar_in(div().flex().flex_nowrap().items_center().gap(px(2.)), id, actions, 1., connected, cx)
    }

    fn bar_in(&self, mut bar: Div, id: &str, actions: Vec<BarAction>, s: f32, connected: bool, cx: &mut Context<Self>) -> Div {
        let state = &self.canvas_state;
        for BarAction { icon, label, command, args } in actions {
            let active = connected && command == "canvas.connect";
            let enabled = if command == "canvas.sim_zoom" && args["step"] == "actual" {
                #[cfg(target_os = "macos")]
                { state.sims.get(id).and_then(|v| v.live.as_ref()).is_some_and(|s| s.read(cx).live_points().is_some()) }
                #[cfg(not(target_os = "macos"))]
                { false }
            } else { true };
            let target = id.to_owned();
            let group = SharedString::from(format!("bar-{id}-{command}-{label}"));
            let hint = state.actions.as_ref().and_then(|keys| keys.iter()
                .find(|(section, _, action)| (section == "canvas-mode" || section == "canvas") && action == &command)
                .map(|(_, key, _)| key.clone())).unwrap_or_default();
            bar = bar.child(div().id(group.clone()).group(group.clone()).role(gpui::Role::Button).aria_label(label.clone())
                .flex_none().h(px(24. * s)).min_w(px(24. * s)).when(hint.is_empty(), |d| d.w(px(24. * s)))
                .flex().items_center().justify_center().gap(px(2. * s)).rounded(px(ui::RADIUS_SM))
                .when(enabled, |d| d.cursor_pointer().hover(|d| d.bg(c("hover"))))
                .when(!enabled, |d| d.opacity(0.5).aria_description("Available when the simulator is live"))
                .when(active, |d| d.bg(c("hover")))
                .child(svg().path(icon).size(px(14. * s)).text_color(c(if active { "foreground" } else { "muted-foreground" }))
                    .when(enabled, |d| d.group_hover(group, |d| d.text_color(c("foreground")))))
                .when(!hint.is_empty(), |d| d.child(div().text_size(px(11.)).text_color(c("muted-foreground")).child(hint)))
                .tooltip(strip_tooltip(label.to_string(), Some(if command == "canvas.pdf_copy_selection" { "terminal.copy" } else { &command })))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    if !enabled { return; }
                    // Connect draws a wire with the pointer; the keyboard's `c` runs canvas.connect.
                    if command == "canvas.connect" { return this.wire_start(&target, e.position(), window, cx); }
                    this.focus.focus(window, cx);
                    this.canvas_state.selected = vec![target.clone()];
                    this.run_key(&command, args.clone(), window, cx);
                })));
        }
        bar
    }
}

#[cfg(test)]
mod helper_bar_tests {
    use super::{BarAction, command_actions, connect_active, pane_actions, sim_device_actions};
    use crate::canvas::{self, Wire};
    use serde_json::json;

    #[test]
    fn an_html_visual_offers_the_annotation_its_platform_can() {
        let visual = |path: &str, page: Option<canvas::Tab>| canvas::Pane { id: "p1".into(), kind: canvas::Kind::Visual { path: path.into(), page },
            rect: [0., 0., 300., 200.].into(), z: 1, space: None, color: None, pinned: None };
        let commands = |pane: canvas::Pane| pane_actions(&pane, None, false, None).into_iter().map(|a| a.command).collect::<Vec<_>>();
        let page = canvas::Tab { id: "t1".into(), url: "file:///a/index.html".into(), title: String::new() };
        let live = commands(visual("/a/.canopy/visuals/card/index.html", Some(page)));
        assert!(live.contains(&"canvas.browser_annotate".into()) && !live.contains(&"canvas.pane_quote".into()), "a live page annotates: {live:?}");
        let still = commands(visual("/a/.canopy/visuals/card/index.html", None));
        assert!(still.contains(&"canvas.pane_quote".into()), "a still takes comments like an image: {still:?}");
    }

    #[test]
    fn actions_follow_the_pane_kind() {
        let mut pane = canvas::Pane { id: "t1".into(), kind: canvas::Kind::Terminal { size: canvas::MIGRATED_TERMINAL_SIZE, agent: None }, rect: [0., 0., 800., 500.].into(), z: 1, space: None, color: None, pinned: None };
        let commands = |pane: &canvas::Pane| pane_actions(pane, None, false, None).into_iter().map(|a| a.command).collect::<Vec<_>>();
        assert_eq!(commands(&pane), ["canvas.enter", "canvas.pane_dock", "canvas.connect"]);
        pane.kind = canvas::Kind::File { path: "/tmp/a.md".into(), role: canvas::FileRole::Doc };
        assert_eq!(commands(&pane), ["file.mode", "file.find", "preview.open", "canvas.connect", "canvas.close"]);
        assert_eq!(pane_actions(&pane, None, false, None)[0].args, json!({"path":"/tmp/a.md","mode":"source","pane":pane.id}));
        pane.kind = canvas::Kind::Mod { kind: "mod:note".into(), props: Default::default() };
        let hint = crate::mods::PaneHint { label: "Note".into(), icon: "mods/note/sticky-note.svg".into(), actions: vec![crate::mods::PaneAction { icon: "icons/quote.svg".into(), label: "Clear".into(), command: "canvas.pane_set".into(), args: json!({"props":{"text":""}}) }], ..Default::default() };
        assert_eq!(pane_actions(&pane, Some(&hint), false, None).into_iter().map(|a| a.command).collect::<Vec<_>>(), ["canvas.pane_set", "canvas.pane_dock", "canvas.connect", "canvas.close"]);
        assert_eq!(commands(&pane), ["canvas.pane_dock", "canvas.connect", "canvas.close"]);
        pane.kind = serde_json::from_value(json!({"kind":"browser","props":{"url":"http://localhost:3000","home":"http://localhost:3000"}})).unwrap();
        assert_eq!(commands(&pane), ["canvas.pane_pin", "canvas.pane_dock", "canvas.connect", "canvas.close"]);
        assert_eq!(pane_actions(&pane, None, true, None).into_iter().map(|a| a.command).collect::<Vec<_>>(), ["canvas.pane_dock", "canvas.connect"]);
        pane.kind = canvas::Kind::Sim { udid: String::new() };
        assert_eq!(commands(&pane), ["canvas.pane_pin", "canvas.pane_dock", "canvas.connect", "canvas.close"]);
        // Pinned, the same button unpins it.
        let pin = |pane: &canvas::Pane| pane_actions(pane, None, false, None).into_iter().find(|a| a.command == "canvas.pane_pin").map(|a| (a.label, a.args)).unwrap();
        assert_eq!(pin(&pane), ("Pin to screen".into(), json!({"pinned":true})));
        pane.pinned = Some([0., 0., 340., 700.]);
        assert_eq!(pin(&pane), ("Unpin".into(), json!({"pinned":false})));
        pane.pinned = None;
        // Docked, the bar moves it to the canvas and has no Expand, Pin or Close.
        let docked = pane_actions(&pane, None, true, None).into_iter().map(|a| (a.label.to_string(), a.command)).collect::<Vec<_>>();
        assert!(docked.contains(&("Move to canvas".to_owned(), "canvas.pane_dock".to_owned())));
        assert!(docked.iter().all(|(_, c)| c != "canvas.pane_pin" && c != "canvas.close"));
        pane.kind = canvas::Kind::Sim { udid: "U1".into() };
        assert_eq!(commands(&pane), ["canvas.sim_zoom", "canvas.sim_zoom", "canvas.sim_zoom", "canvas.sim_zoom", "canvas.sim_pop", "canvas.sim_device", "canvas.sim_hub", "canvas.pane_pin", "canvas.pane_dock", "canvas.connect", "canvas.close"]);
        #[cfg(target_os = "macos")]
        assert_eq!(super::sim_shutdown_action(&pane.id).args["pane"], pane.id);
        let device = |pane: &canvas::Pane| sim_device_actions(pane).into_iter().map(|a| a.label.to_string()).collect::<Vec<_>>();
        assert_eq!(device(&pane), ["Home", "Refresh", "Screenshot", "Record", "Annotate"]);
        // A phone has Android's buttons and nothing of Xcode's.
        pane.kind = canvas::Kind::Sim { udid: "android:R5".into() };
        assert_eq!(device(&pane), ["Back", "Home", "Recent apps", "Rotate", "Refresh", "Screenshot", "Record", "Annotate"]);
        assert!(!commands(&pane).contains(&"canvas.sim_hub".to_owned()));
    }
    /// Quick command actions preserve the view controls and target the same terminal.
    #[test]
    fn quick_command_actions_park_and_stop() {
        let actions = ["canvas.enter", "canvas.connect", "canvas.close"]
            .into_iter().map(|command| BarAction {
                icon: "".into(), label: "".into(), command: command.into(), args: json!({}),
            }).collect();
        let actions = command_actions(actions, "t7");
        let commands: Vec<_> = actions.iter().map(|a| a.command.as_str()).collect();
        assert_eq!(commands, ["canvas.enter", "terminal.park", "terminal.kill"]);
        assert_eq!(actions[1].args, json!({"terminal":"t7"}));
        assert_eq!(actions[2].args, json!({"terminal":"t7"}));
    }

    #[test]
    fn viewer_actions_include_clear_only_when_there_are_marks() {
        let mut pane = canvas::Pane { id: "p1".into(), kind: canvas::Kind::Image { path: "/a.png".into() }, rect: [0.; 4].into(), z: 0, space: None, color: None, pinned: None };
        let commands = |pane: &canvas::Pane| pane_actions(pane, None, false, None).into_iter().map(|a| a.command).collect::<Vec<_>>();
        let image = commands(&pane);
        assert_eq!(image[0], "canvas.pane_quote");
        assert_eq!(image.iter().any(|c| c == "preview.external"), cfg!(target_os = "macos"));
        pane.kind = canvas::Kind::Pdf { path: "/a.pdf".into(), highlights: vec![] };
        let pdf = commands(&pane);
        assert_eq!(&pdf[..3], ["canvas.pdf_zoom_out", "canvas.pdf_zoom_reset", "canvas.pdf_zoom_in"]);
        assert_eq!(pdf.iter().any(|c| c == "preview.external"), cfg!(target_os = "macos"));
        assert!(!pdf.iter().any(|c| c == "canvas.pdf_clear"));
        let moves = |docked| pane_actions(&pane, None, docked, None).into_iter().find(|a| a.command == "canvas.pane_dock").map(|a| (a.label, a.args["docked"] == true));
        assert_eq!([moves(true), moves(false)], [Some(("Move to canvas".into(), false)), Some(("Open as tab".into(), true))]);
        if let canvas::Kind::Pdf { highlights, .. } = &mut pane.kind {
            highlights.push(canvas::PdfMark { page: 1, quote: "a".into(), occurrence: 0 });
        }
        assert!(commands(&pane).iter().any(|c| c == "canvas.pdf_clear"));
    }

    #[test]
    fn connect_is_active_while_wiring_or_wired() {
        let edges = [Wire { a: "t1".into(), b: "t2".into(), born: true }];
        assert!(connect_active("t2", None, &edges), "a born edge counts");
        assert!(connect_active("t3", Some("t3"), &edges), "its wire follows the pointer");
        assert!(!connect_active("t3", Some("t1"), &edges));
    }
}
