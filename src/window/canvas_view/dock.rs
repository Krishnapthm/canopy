//! Panes docked as tabs in front of the canvas (`Traits::tabs` says which open there). docs/site/content/files.md explains them.
//!
//! A pane is docked exactly when a `PanelTab::Pane` names it (`Document::docked`). A docked pane
//! keeps its rect for the trip back to the canvas but is skipped by drawing, layout and wires. The
//! panel draws the same body `pane_card` would, under a header made of the shared helper bar.
use super::*;
use crate::canvas::{PanelTab, SpaceId};

/// One active space for the file column, the tabs and the bottom bar. A space keeps the tab it had
/// open while another one shows; one that had none, or was never shown, opens on its canvas.
#[derive(Default)]
pub(super) struct ActiveDock {
    space: Option<SpaceId>,
    home: Option<SpaceId>,
    remembered: HashMap<Option<SpaceId>, PanelTab>,
    initialized: bool,
}

impl State {
    pub(in crate::window) fn active_dock_space(&self) -> Option<&str> {
        self.active_dock.space.as_ref().map(|id| id.0.as_str())
    }

    pub(super) fn home_dock_space(&self) -> Option<&SpaceId> {
        self.active_dock.home.as_ref()
    }

    pub(in crate::window) fn panel_tabs(&self) -> impl DoubleEndedIterator<Item = &PanelTab> {
        self.doc.panel.tabs.iter().filter(|tab| self.panel_tab_here(tab))
    }

    fn panel_tab_here(&self, tab: &PanelTab) -> bool {
        let active = self.active_dock.space.as_ref();
        if tab.pane_id().is_some() {
            return self.panel_tab_space(tab).as_ref() == active;
        }
        let Some(path) = tab.file() else { return false };
        let home = self.active_dock.home.as_ref();
        self.doc.panel.file_spaces.get(path).map_or(home == active, |owners| {
            owners.iter().any(|owner| owner.as_ref().or(home) == active)
        })
    }

    pub(super) fn panel_tab_space(&self, tab: &PanelTab) -> Option<SpaceId> {
        let id = tab.pane_id()?;
        self.doc.panes.iter().find(|pane| pane.id == *id)?.space.clone().map(SpaceId)
            .or_else(|| self.active_dock.home.clone())
    }

    pub(super) fn add_panel_file_owner(&mut self, path: &str, owner: Option<SpaceId>) {
        let owners = self.doc.panel.file_spaces.entry(path.to_owned()).or_default();
        let home = self.active_dock.home.as_ref();
        if !owners.iter().any(|saved| saved.as_ref().or(home) == owner.as_ref().or(home)) {
            owners.push(owner);
        }
    }

    /// Returns true if the same file tab is still open in another space.
    pub(super) fn remove_active_panel_file_owner(&mut self, path: &str) -> bool {
        let Some(owners) = self.doc.panel.file_spaces.get_mut(path) else { return false };
        let home = self.active_dock.home.as_ref();
        let other = |owner: &Option<SpaceId>| owner.as_ref().or(home) != self.active_dock.space.as_ref();
        if !owners.iter().any(other) { return false; }
        owners.retain(other);
        true
    }

    /// Whether `target` has a comment, counting one being written.
    pub(super) fn has_comments(&self, target: &crate::comments::Target) -> bool {
        self.comment_drafts.contains_key(target) || self.comment_sets.get(target).is_some_and(|set| !set.comments.is_empty())
    }

    pub(super) fn show_dock_tab(&mut self, tab: PanelTab, owner: Option<SpaceId>) {
        if owner == self.active_dock.space { self.file = Some(tab); } else { self.active_dock.remembered.insert(owner, tab); }
    }
}

impl AppWindow {
    /// Moves this space's tab `from` to the place of its tab `to`; other spaces' tabs keep theirs.
    pub(super) fn move_panel_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        let here: Vec<_> = state.panel_tabs().cloned().collect();
        let Some((tab, target)) = here.get(from).zip(here.get(to)).filter(|_| from != to) else { return };
        let tabs = &mut state.doc.panel.tabs;
        tabs.retain(|saved| saved != tab);
        let Some(at) = tabs.iter().position(|saved| saved == target) else { return };
        tabs.insert(at + usize::from(from < to), tab.clone());
        self.canvas_changed(cx);
        cx.notify();
    }

    /// Shows tab `n` of the tab row, from 1: the canvas, then a page expanded from it, then the
    /// open tabs. False when there is no such tab.
    pub(in crate::window) fn show_tab(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &self.canvas_state;
        let first = 2 + usize::from(state.browser_tab.is_some());
        if n == 1 { self.show_canvas(window, cx); return true; }
        if n == 2 && first == 3 {
            if state.file.is_some() { self.canvas_command("panel.close", window, cx); }
            return true;
        }
        let Some(tab) = n.checked_sub(first).and_then(|n| state.panel_tabs().nth(n)).cloned() else { return false };
        self.select_panel_tab(tab, window, cx);
        true
    }

    /// A file tab with unsaved changes that only space `id` owns; closing that space waits for it.
    pub(in crate::window) fn unsaved_only_in(&self, id: &str) -> Option<String> {
        let state = &self.canvas_state;
        let owner = Some(SpaceId(id.to_owned()));
        let home = state.active_dock.home.as_ref();
        state.doc.panel.tabs.iter().filter_map(|tab| tab.file()).find(|path| {
            state.dirty.contains_key(*path) && state.doc.panel.file_spaces.get(*path).is_some_and(|owners|
                !owners.is_empty() && owners.iter().all(|saved| saved.as_ref().or(home) == owner.as_ref()))
        }).cloned()
    }

    /// Removes a closed space's file ownership and closes orphaned tabs.
    pub(in crate::window) fn close_space_files(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        let owner = Some(SpaceId(id.to_owned()));
        state.active_dock.remembered.remove(&owner);
        let home = state.active_dock.home.clone();
        for owners in state.doc.panel.file_spaces.values_mut() {
            owners.retain(|saved| saved.as_ref().or(home.as_ref()) != owner.as_ref());
        }
        let tabs: Vec<_> = state.doc.panel.tabs.iter().filter(|tab| tab.pane_id().is_none())
            .filter(|tab| tab.file().is_some_and(|path| state.doc.panel.file_spaces.get(path).is_some_and(Vec::is_empty)))
            .cloned().collect();
        for tab in tabs { self.close_panel_tab(&tab, window, cx); }
        self.canvas_state.doc.panel.file_spaces.retain(|_, owners| !owners.is_empty());
    }

    /// Applies the model's active space before creating or drawing either surface.
    pub(in crate::window) fn sync_active_dock(&mut self) {
        let state = &mut self.canvas_state;
        state.active_dock.home = self.model.spaces.iter().find(|space| root_space(space)).map(|space| SpaceId(space.id.clone()));
        let space = self.model.active_space().map(|space| SpaceId(space.id.clone()));
        if state.active_dock.initialized && state.active_dock.space == space {
            if state.file.as_ref().is_some_and(|active| !state.panel_tabs().any(|tab| tab == active)) {
                let next = state.panel_tabs().next_back().cloned();
                state.file = next;
            }
            return;
        }
        if let Some(tab) = state.file.take() {
            state.active_dock.remembered.insert(state.active_dock.space.take(), tab);
        }
        state.active_dock.initialized = true;

        // Old ordinary tabs had no owner. Prefer the most specific project folder,
        // then the old tree's space for files opened outside every project folder.
        for path in state.doc.panel.tabs.iter().filter(|tab| space.is_some() && tab.pane_id().is_none()).filter_map(PanelTab::file) {
            if state.doc.panel.file_spaces.contains_key(path) { continue; }
            let owner = self.model.spaces.iter().filter(|project| !root_space(project) && !project.folder.is_empty()
                && Path::new(path).starts_with(&project.folder))
                .max_by_key(|project| (Path::new(&project.folder).components().count(), Some(project.id.as_str()) == space.as_ref().map(|id| id.0.as_str())))
                .map(|project| SpaceId(project.id.clone()))
                .or_else(|| state.doc.panel.space.as_ref().filter(|id| self.model.space(id).is_some()).map(|id| SpaceId(id.clone())))
                .or_else(|| space.clone());
            state.doc.panel.file_spaces.insert(path.clone(), vec![owner]);
        }

        let remembered = state.active_dock.remembered.remove(&space);
        state.active_dock.space = space;
        state.file = remembered.and_then(|tab| state.panel_tabs().find(|saved| **saved == tab).or_else(|| state.panel_tabs().next_back()).cloned());
    }
}

/// Where `canvas.pane_new` puts a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Home {
    Panel,
    Canvas,
    Pinned,
}

impl Home {
    /// Reads `place` (and the older `pinned: true`). A `TabUse::Default` kind opens docked
    /// unless told otherwise, or `tab_first` says it opens on the canvas; every other kind opens
    /// on the canvas unless asked.
    pub(super) fn parse(a: &Value, tabs: canophy::TabUse, tab_first: bool) -> Result<Self, String> {
        let home = match &a["place"] {
            Value::Null if a["pinned"].as_bool() == Some(true) => Home::Pinned,
            Value::Null if tabs == canophy::TabUse::Default && tab_first => Home::Panel,
            Value::Null => Home::Canvas,
            Value::String(place) => match place.as_str() {
                "panel" => Home::Panel,
                "canvas" => Home::Canvas,
                "pinned" => Home::Pinned,
                other => return Err(format!("canvas.pane_new: place must be panel, canvas or pinned, not {other}")),
            },
            _ => return Err("canvas.pane_new: place must be a string".into()),
        };
        if home == Home::Panel && tabs == canophy::TabUse::File {
            return Err("canvas.pane_new: a file opens as a tab with preview.open".into());
        }
        Ok(home)
    }
}

impl AppWindow {
    /// The docked pane's layout in the panel body, with that body's window bounds. None unless
    /// the pane is the panel's active tab and its body has been measured.
    pub(super) fn docked_view(&self, id: &str) -> Option<(canophy::Layout, Bounds<Pixels>)> {
        let body = self.docked_bounds(id)?;
        Some((canophy::Layout::docked([f32::from(body.size.width), f32::from(body.size.height)]), body))
    }

    /// The measured body of the panel's active tab, when it is pane `id` or the file
    /// tab that holds it.
    pub(super) fn docked_bounds(&self, id: &str) -> Option<Bounds<Pixels>> {
        let active = self.canvas_state.file.as_ref().and_then(PanelTab::pane_id);
        if !self.has_canvas() || active.is_none_or(|active| active != id) { return None; }
        self.bounds.borrow().get(&format!("panel-body:{id}")).copied()
            .filter(|b| b.size.width > px(0.) && b.size.height > px(0.))
    }

    /// Docks a pane as a tab and shows it there when the editor has no unsaved changes.
    pub(super) fn dock_pane(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // A live page rests first, so it wakes again at its new place.
        if self.canvas_state.browser_tab.as_deref() == Some(id) {
            self.collapse_browser(window, cx);
        } else {
            self.rest_live_browser(id, cx);
        }
        let state = &mut self.canvas_state;
        state.doc.dock(id);
        let tab = PanelTab::Pane(id.to_owned());
        let owner = state.panel_tab_space(&tab);
        if owner != state.active_dock.space || state.file_path().is_none_or(|path| !state.dirty.contains_key(path)) {
            if owner == state.active_dock.space { state.selected = vec![id.to_owned()]; }
            state.show_dock_tab(tab, owner);
        }
        self.canvas_changed(cx);
        self.sync(window, cx);
        self.enter_tabbed_terminal(window, cx);
        cx.notify();
    }

    /// A terminal's tab is entered as soon as it shows: typing goes to it.
    pub(super) fn enter_tabbed_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        let Some(id) = state.active_panel_pane().filter(|id| state.doc.panes.iter().any(|p| p.id == *id && p.terminal().is_some())).map(str::to_owned) else { return };
        (state.selected, state.mode) = (vec![id], false);
        if let Some(t) = self.focused_cell() { t.focus.focus(window, cx); }
    }

    /// Puts a docked pane back on the canvas at its saved rect (or the view's center), and makes
    /// room for it.
    pub(super) fn undock_pane(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.rest_live_browser(id, cx);
        if let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id)
            && pane.space != self.canvas_state.doc.room {
            self.go_room(pane.space.clone(), window, cx);
        }
        let center = self.view_center(window);
        let state = &mut self.canvas_state;
        let was_active = state.active_panel_pane() == Some(id);
        state.step(canophy::Intent::Undock { id: id.to_owned(), center });
        // The canvas comes forward with it, not another tab.
        if was_active { state.file = None; }
        self.raise_pane(id, window, cx);
        self.solve_layout(Some(id), None, cx);
        self.canvas_changed(cx);
        self.sync(window, cx);
        cx.notify();
    }

    /// Closes a panel tab: a file tab goes away, a pane tab closes its pane.
    pub(in crate::window) fn close_panel_tab(&mut self, tab: &PanelTab, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = tab.file().filter(|_| tab.pane_id().is_none())
            && self.canvas_state.remove_active_panel_file_owner(path)
        {
            self.canvas_changed(cx);
            self.sync(window, cx);
            cx.notify();
            return;
        }
        if let Some((path, generation)) = tab.file().and_then(|path| Some((path, self.canvas_state.dirty.get(path)?))) {
            self.open_overlay(mods::new_overlay_id(), json!({"mod":"confirm","kind":"dialog","width":400,
                "props":{"title":"Discard unsaved changes?","detail":"Your changes to this file will be lost.","destructive":true,
                "accept":"Discard changes","command":{"name":"panel.close_tab","args":{"path":path,"confirmed":true,"generation":generation}}}}), window, cx);
            return;
        }
        // What is being written is saved before the tab goes. A plan's comments go with its tab;
        // a file's stay loaded, for the diff that shows them.
        let (written_on, comment_target) = match tab {
            PanelTab::File { path, role: canvas::FileRole::Plan, .. } => {
                let target = crate::comments::Target::Plan(Path::new(path).to_owned());
                (Some(target.clone()), Some(target))
            }
            PanelTab::File { path, role: canvas::FileRole::Doc, .. } => (Some(crate::comments::Target::File(Path::new(path).to_owned())), None),
            PanelTab::Pane(_) => (None, None),
        };
        if let Some(target) = &written_on
            && !self.finish_text_comment_for(target, window, cx)
        {
            return;
        }
        if let Some(path) = tab.file() {
            self.plan_reviews.remove(path);
            self.plan_editors.remove(path);
        }
        if let PanelTab::File { pane_id: Some(id), .. } = tab {
            self.close_boxed_panes(std::slice::from_ref(id), cx);
            self.sync(window, cx);
            cx.notify();
            return;
        }
        // A terminal's tab ends it as closing its pane does, asking first where that would.
        if let PanelTab::Pane(id) = tab
            && self.canvas_state.doc.panes.iter().any(|p| &p.id == id && p.terminal().is_some())
        {
            return self.close_panes(vec![id.clone()], window, cx);
        }
        // A docked mod pane holding text asks first, as it does on the canvas.
        if let PanelTab::Pane(id) = tab
            && self.canvas_state.doc.panes.iter().any(|p| &p.id == id && p.text().is_some())
        {
            return self.confirm_close_written(vec![id.clone()], window, cx);
        }
        let state = &mut self.canvas_state;
        match tab {
            PanelTab::File { path, .. } => {
                state.doc.panel.file_spaces.remove(path);
                state.modes.remove(&(FileHost::Panel, path.clone()));
                if let Some(preview) = state.previews.get_mut(path) {
                    preview.views.remove(&FileHost::Panel);
                    if preview.views.is_empty() { state.previews.remove(path); }
                }
                let next = canvas::close_panel_tab(&mut state.doc.panel.tabs, state.file.as_ref(), tab);
                state.file = next.filter(|next| state.panel_tab_here(next))
                    .or_else(|| state.panel_tabs().next_back().cloned());
            }
            PanelTab::Pane(id) => self.close_boxed_panes(&[id.clone()], cx),
        }
        if let Some(target) = comment_target {
            self.unload_comment_targets(vec![target], cx);
        }
        self.canvas_changed(cx);
        self.sync(window, cx);
        cx.notify();
    }

    /// The first wired agent, in wire order. Boxed panes have only drawn wires.
    pub(super) fn wired_agent(&self, id: &str) -> Option<String> {
        crate::wire::neighbors(&self.canvas_state.doc.wires, id).into_iter()
            .find(|other| self.live.get(other).is_some_and(canvas_agent))
    }

    /// A pane tab's icon, title and color token for its wired agent's dot.
    pub(super) fn docked_tab(&self, id: &str, cx: &App) -> (SharedString, String, Option<String>) {
        let doc = &self.canvas_state.doc;
        let Some(pane) = doc.panes.iter().find(|p| p.id == id) else { return ("icons/x.svg".into(), id.to_owned(), None) };
        let (icon, title) = match &pane.kind {
            canvas::Kind::Browser { .. } => ("icons/globe.svg".into(), self.browser_title(pane).0),
            canvas::Kind::Sim { .. } => ("icons/smartphone.svg".into(), self.sim_title(pane, cx).0),
            canvas::Kind::Mod { .. } => match self.mod_pane_hint(pane) {
                Some(hint) => (hint.icon.clone().into(), hint.label.clone()),
                None => return ("icons/x.svg".into(), id.to_owned(), None),
            },
            canvas::Kind::Pdf { path, .. } | canvas::Kind::Image { path } =>
                ("icons/file-text.svg".into(), file_name(path)),
            canvas::Kind::Visual { path, .. } => ("icons/layers.svg".into(),
                crate::visual::Visual::parse(Path::new(path)).map_or_else(|| file_name(path), |v| v.name.as_str().to_owned())),
            canvas::Kind::Terminal { .. } => (program_icon(self.live.get(id).unwrap_or(&Value::Null)).0.into(), self.terminal_name(id)),
            canvas::Kind::File { .. } => return ("icons/x.svg".into(), id.to_owned(), None),
        };
        let tint = self.wired_agent(id).map(|agent| {
            doc.effective_color(&agent).map_or_else(|| "foreground".into(), canvas::Hue::tint_token)
        });
        (icon, title, tint)
    }

    /// The `pane` declaration of the installed mod drawing a mod pane.
    pub(super) fn mod_pane_hint(&self, pane: &canvas::Pane) -> Option<&mods::PaneHint> {
        self.folders.get(pane.mod_name()?)?.hint.pane.as_ref()
    }

    /// The row under the tabs that holds a docked page's or device's controls.
    pub(super) fn page_row_height() -> f32 { if crate::settings::get().shell.floats() { 44. } else { 38. } }

    /// The button that puts a docked page or device on the canvas; without its `label`, the icon alone.
    pub(super) fn add_to_canvas(&self, id: &str, label: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = id.to_owned();
        div().id("add-to-canvas").debug_selector(|| "add-to-canvas".into()).role(gpui::Role::Button).aria_label("Add to canvas")
            .flex().flex_none().items_center().gap(px(6.)).h(px(28.)).px(px(10.)).rounded(px(ui::RADIUS)).border_1().border_color(c("border"))
            .text_size(px(13.)).text_color(c("foreground")).cursor_pointer().hover(|d| d.bg(c("hover")))
            .child(svg().path("icons/layout-grid.svg").size(px(16.)).text_color(c("muted-foreground")))
            .map(|d| if label { d.child("Add to canvas") } else { d.tooltip(strip_tooltip("Add to canvas".into(), None)) })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| this.run_key("canvas.pane_dock", json!({"pane": id, "docked": false}), window, cx)))
    }

    /// The docked pane's navigation or helper bar sits above the same body the canvas card draws.
    /// The body's bounds are recorded as `panel-body:<id>`.
    pub(super) fn docked_panel(&self, id: &str, cx: &mut Context<Self>) -> Option<(AnyElement, AnyElement)> {
        let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id)?;
        let measured = self.bounds.borrow().get(&format!("panel-body:{id}")).map_or([400., 500.], |b| [f32::from(b.size.width), f32::from(b.size.height)]);
        let layout = canophy::Layout::docked(measured);
        let mut comments = None;
        // A browser's row under the tabs is its navigation; every other kind has a title row.
        let (chrome, body, title) = match &pane.kind {
            canvas::Kind::Browser { .. } => (Some(self.browser_header(id, browser::Host::Pane, measured[0], None, cx).h(px(Self::page_row_height())).into_any_element()), self.browser_body(pane, layout, cx), String::new()),
            canvas::Kind::Sim { .. } => (None, self.sim_card_body(pane, layout, cx), self.sim_title(pane, cx).0),
            canvas::Kind::Mod { .. } => {
                let label = self.mod_pane_hint(pane)?.label.clone();
                (None, div().size_full().text_size(px(settings::ui_font_size())).child(self.render_slot(&format!("pane:{id}"), cx)).into_any_element(), label)
            }
            canvas::Kind::Pdf { path, .. } => {
                comments = Some(crate::comments::Target::Pdf(Path::new(path).to_owned()));
                (None, self.pdf_body(id, path, cx)?, file_name(path))
            }
            canvas::Kind::Image { path } => (None, self.image_body(pane, path, crate::comments::Target::Image(Path::new(path).to_owned()), cx), file_name(path)),
            canvas::Kind::Visual { path, .. } => {
                comments = visual_pane::target(path);
                (None, self.visual_body(pane, path, layout, cx), file_name(path))
            }
            canvas::Kind::Terminal { .. } => {
                let view = &self.terms.get(&cell_slot(id))?.view;
                (None, shown_terminal(view, cx).into_any_element(), self.terminal_name(id))
            }
            canvas::Kind::File { .. } => return None,
        };
        let wired = self.wired_agent(id);
        let rename = pane.path().filter(|_| matches!(pane.kind, canvas::Kind::Pdf { .. } | canvas::Kind::Image { .. }))
            .filter(|path| self.file_renamable(path)).map(str::to_owned);
        let has_name = rename.is_some();
        let browser = chrome.is_some();
        let device = pane.sim().is_some();
        let mut actions = if browser { vec![] } else { helper_bar::pane_actions(pane, self.mod_pane_hint(pane), true, None) };
        // A device's row ends in Add to canvas, after Refresh, Screenshot and Annotate.
        let mut shown = vec![];
        if device {
            actions.retain(|a| a.command != "canvas.pane_dock");
            let (front, rest): (Vec<_>, Vec<_>) = helper_bar::sim_device_actions(pane).into_iter()
                .partition(|a| matches!(a.command.as_str(), "canvas.sim_refresh" | "canvas.sim_screenshot" | "canvas.sim_annotate"));
            shown = front;
            actions.splice(0..0, rest);
        }
        #[cfg(target_os = "macos")]
        let (actions, shown) = (self.sim_relabel(id, actions, cx), self.sim_relabel(id, shown, cx));
        let label = title;
        let label = wired.as_ref().map_or(label, |agent| format!("Wired to {}", self.terminal_name(agent)));
        let wired_icon = wired.as_ref().map(|agent| program_icon(self.live.get(agent).unwrap_or(&Value::Null)));
        // Below `fold_controls`' room every action is a menu row with its icon.
        let has_actions = !actions.is_empty();
        // A device keeps only its three buttons in the row; the rest are always under More.
        let narrow = device || fold_controls(measured[0], actions.len());
        let controls = if narrow {
            let menu: Vec<_> = actions.into_iter()
                .map(|a| crate::menu::Item::new(a.label.to_string(), &a.command, a.args).icon(a.icon.to_string(), true)).collect();
            let select = id.to_owned();
            panel_button("dock-pane-more", "icons/ellipsis.svg", c("muted-foreground"), c("hover"))
                .aria_label("More").tooltip(strip_tooltip("More".into(), None))
                .on_click(cx.listener(move |this, _, window, cx| {
                    // The rows act on the selected pane, as the buttons do.
                    this.canvas_state.selected = vec![select.clone()];
                    this.open_list_menu(menu.clone(), None, window, cx);
                }))
                .into_any_element()
        } else {
            div().id("dock-pane-controls").min_w_0().overflow_x_scroll()
                .child(self.toolbar(id, actions, wired.is_some(), cx)).into_any_element()
        };
        // One toolbar row, as a file's: title, then the color and the pane's buttons.
        // A device's row is the design's: its icon, name and what it runs.
        let device_name = (device && wired.is_none()).then(|| self.sim_title(pane, cx));
        let toolbar = div().flex().items_center().gap(px(8.)).flex_none().border_b_1().border_color(c("border"))
            .map(|d| if device { d.h(px(Self::page_row_height())).pl(px(18.)).pr(px(10.)) } else { d.h(px(36.)).px(px(12.)) })
            .child(div().flex_1().min_w_0().flex().items_center().gap(px(6.)).overflow_hidden()
                .children(wired_icon.map(|(icon, tint)| icon_element(&icon, tint, px(14.), c("foreground"))))
                .map(|d| if let Some((name, runs)) = device_name {
                    d.text_size(px(13.))
                        .child(svg().path("icons/smartphone.svg").flex_none().size(px(13.)).text_color(c("muted-foreground")))
                        .child(div().flex_none().text_color(c("foreground")).child(name))
                        .child(div().min_w_0().truncate().text_color(c("muted-foreground")).child(runs))
                } else { match rename {
                    // A PDF or image is renamed from its header, like any file: the folder, then the name.
                    Some(path) => d.child(div().flex_none().max_w(px(160.)).truncate().text_size(px(12.)).text_color(c("muted-foreground"))
                            .child(self.parent_crumb(&path)))
                        .child(self.file_name_field(path, cx)),
                    None => d.child(div().min_w_0().truncate().text_size(px(12.)).text_color(c("muted-foreground")).child(label)),
                } }))
            .children(Self::changes_summary(pane))
            .children(self.sim_switch(pane, cx))
            .children((!shown.is_empty()).then(|| self.toolbar(id, shown, false, cx)))
            .child(self.pane_color_swatch(id, cx))
            .child(controls)
            .children(device.then(|| self.add_to_canvas(id, true, cx)));
        // Its buttons' own 8 px padding puts their text on the toolbar's 12 px inset.
        // The send strip shows once there is something to send, as on a file or image.
        let comments = comments.filter(|target| self.canvas_state.has_comments(target))
            .and_then(|target| self.comment_header(&target, cx))
            .map(|strip| div().flex().flex_col().justify_center().px(px(4.)).h(px(36.)).flex_none()
                .border_b_1().border_color(c("border")).child(strip));
        let header = div().flex().flex_col().flex_none().min_w_0().overflow_hidden()
            .children(chrome)
            // The Changes tab draws its own row, with these actions in its More menu.
            .when(!browser && (has_actions || has_name || device) && pane.mod_name() != Some("changes"), |d| d.child(toolbar))
            .children(comments)
            .into_any_element();
        // A terminal's tab wears its pane's header, right-click menu and all: on the pane's own
        // fill with no line under it, so header and terminal read as one surface.
        let header = if pane.terminal().is_some() {
            let (header, _) = self.terminal_pane_header(pane, canvas::header_height(&pane.kind), cx);
            let menu = id.to_owned();
            header.flex_none().bg(Tokens::of(cx).surfaces.pane.background)
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.open_card_menu(&menu, e.position, window, cx);
                    cx.stop_propagation();
                }))
                .into_any_element()
        } else { header };
        let bounds = self.bounds.clone();
        let key = format!("panel-body:{id}");
        let select = id.to_owned();
        let body = div().relative().flex_1().min_h_0().overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                if this.canvas_state.doc.panes.iter().any(|pane| pane.id == select && pane.url().is_some()) {
                    this.select_browser_pane(&select);
                } else {
                    this.canvas_state.selected = vec![select.clone()];
                }
                cx.notify();
            }))
            .child(canvas(move |b, _, _| { bounds.borrow_mut().insert(key, b); }, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            .child(div().size_full().child(body))
            .into_any_element();
        Some((header, body))
    }
}

impl AppWindow {
    /// A docked pane's header actions as menu rows.
    pub(super) fn pane_items(&self, id: &str) -> Vec<crate::menu::Item> {
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return vec![] };
        helper_bar::pane_actions(pane, self.mod_pane_hint(pane), true, None).into_iter()
            .map(|a| crate::menu::Item::new(a.label.to_string(), &a.command, a.args).icon(a.icon.to_string(), true)).collect()
    }
}

/// The least a docked header leaves its title and color swatch before the actions fold into More.
const TITLE_ROOM: f32 = 120.;
/// What one action button takes, with its gap (shortcut: fixed; measure the row if buttons clip).
const BUTTON_ROOM: f32 = 26.;

/// Whether `actions` buttons no longer fit a header `room` px wide beside its title.
fn fold_controls(room: f32, actions: usize) -> bool {
    room < TITLE_ROOM + BUTTON_ROOM * actions as f32
}

pub(super) fn file_name(path: &str) -> String {
    Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::{Home, fold_controls};
    use serde_json::Value;

    #[test]
    fn pdf_toolbar_folds_only_without_room() {
        assert!(!fold_controls(375., 8));
        assert!(fold_controls(300., 8));
        assert!(!fold_controls(300., 0));
    }

    #[test]
    fn dockable_kinds_dock_by_default() {
        let home = |a: &str, default| Home::parse(&serde_json::from_str::<Value>(a).unwrap(), if default { super::canophy::TabUse::Default } else { super::canophy::TabUse::File }, true);
        assert_eq!(home("{}", true), Ok(Home::Panel));
        assert_eq!(home("{}", false), Ok(Home::Canvas));
        assert_eq!(home(r#"{"place":"canvas"}"#, true), Ok(Home::Canvas));
        assert_eq!(home(r#"{"place":"pinned"}"#, true), Ok(Home::Pinned));
        assert_eq!(home(r#"{"pinned":true}"#, true), Ok(Home::Pinned));
        assert_eq!(home(r#"{"place":"canvas","pinned":true}"#, true), Ok(Home::Canvas));
        assert!(home(r#"{"place":"panel"}"#, false).is_err());
        assert!(home(r#"{"place":"dock"}"#, true).is_err());
        assert!(home(r#"{"place":3}"#, true).is_err());
    }
}

#[cfg(test)]
mod owner_tests {
    use super::{Path, canvas, json};
    use super::super::input_tests::panes;
    use crate::window::tests::{in_own_process, running_alone};
    use gpui::TestAppContext;

    const OWNERS: &str = "window::canvas_view::dock::owner_tests::closing_linked_file_keeps_the_other_owner";

    #[test]
    fn closing_a_docked_file_preserves_its_other_owner() { in_own_process(OWNERS); }

    #[gpui::test]
    fn closing_linked_file_keeps_the_other_owner(cx: &mut TestAppContext) {
        if !running_alone(OWNERS) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            let path = Path::new(&crate::window::home()).join("shared.md");
            std::fs::write(&path, "# Shared").unwrap();
            let path = path.to_str().unwrap().to_owned();
            this.model.add_space("other", "Other", &crate::window::home(), crate::model::Tab::new("tab2", "", "pane2", "t2"));
            let pane: canvas::Pane = serde_json::from_value(json!({
                "id":"linked","kind":"file","props":{"path":path,"role":"plan"},"rect":[20,40,560,720],"z":0
            })).unwrap();
            let state = &mut this.canvas_state;
            state.doc.panes.push(pane);
            state.doc.panel.tabs.push(canvas::PanelTab::plan(path.clone(), None, Some("linked".into())));
            state.doc.panel.file_spaces.insert(path.clone(), vec![Some(canvas::SpaceId("root".into())), Some(canvas::SpaceId("other".into()))]);
            this.close_boxed_panes(&["linked".into()], cx);
            assert_eq!(this.canvas_state.doc.panel.file_spaces[&path], [Some(canvas::SpaceId("other".into()))]);
            assert!(!this.canvas_state.doc.panes.iter().any(|pane| pane.id == "linked"));
            this.go_room(Some("other".into()), window, cx);
            assert!(this.canvas_state.panel_tabs().any(|tab| tab.file() == Some(&path) && tab.pane_id().is_none()));
        });
    }
}
