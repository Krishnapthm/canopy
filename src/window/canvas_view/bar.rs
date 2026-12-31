//! The bottom of the canvas: the pane list, what the toolbar's middle holds, the previous and next
//! arrows beside it and the zoom.
use super::*;
use super::dock::file_name;
use crate::settings::TileArrows;
use ai_elements::{OnSurface as _, Button, ButtonSize, ChipNames, Icon, Logo, PaneCard, PaneChip, PaneList, PaneSwitcher, Tokens, Variant, u};

/// Where the toolbar's left arrow was last drawn.
const TOOLS_START: &str = "toolbar-start";
/// The center's width under which only the current chip is named (side by side), the zoom goes
/// (floating) and the chips go (floating).
const TIGHT: f32 = 760.;
const SNUG: f32 = 700.;
const TINY: f32 = 500.;
/// The center's width over which the floating list names the current pane.
const ROOMY: f32 = 900.;

/// What the toolbar's middle holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::window) enum BarSituation {
    /// The `toolbar` mod's tools.
    Tools,
    /// Two or more panes are selected.
    Selected(usize),
    /// A pane is fitted: its place among the panes on the canvas, from 1.
    Fitted { index: usize, total: usize },
}

/// A pane of the current place, as the pane list and the switcher show it.
pub(in crate::window) struct Listed {
    pub id: String,
    pub number: usize,
    pub name: SharedString,
    pub icon: String,
    /// Drawn in one color, or in the icon's own.
    pub tint: bool,
    pub status: Status,
    pub current: bool,
}

/// The switcher while it is open: the card it is on, and who had the keyboard.
pub(super) struct Switching {
    at: usize,
    focus: Option<gpui::FocusHandle>,
}

/// The key bound to `action`, as people read it.
fn shortcut(action: &str, cx: &App) -> Option<String> {
    let keys = cx.key_bindings();
    let keys = keys.borrow();
    let wanted = gpui_shell::action::ShellAction::new(action);
    let strokes: Vec<_> = keys.bindings_for_action(&wanted).next_back()?.keystrokes().iter().map(|k| k.inner().unparse()).collect();
    Some(crate::keys::pretty(&strokes.join(" ")))
}

impl AppWindow {
    /// Every pane of the current place, on the canvas or in a tab, by number.
    pub(in crate::window) fn listed_panes(&self, cx: &App) -> Vec<Listed> {
        let state = &self.canvas_state;
        let doc = &state.doc;
        let current = self.fitted().or_else(|| state.file.as_ref().and_then(canvas::PanelTab::pane).map(|p| p.as_str()))
            .or_else(|| match state.selected.as_slice() { [id] => Some(id.as_str()), _ => None });
        let mut panes: Vec<Listed> = doc.panes.iter().filter(|p| doc.shows(p.space.as_ref())).map(|pane| {
            let (name, icon, tint): (String, String, bool) = match &pane.kind {
                canvas::Kind::Terminal { .. } => {
                    let (icon, tint) = program_icon(self.live.get(&pane.id).unwrap_or(&Value::Null));
                    (self.terminal_name(&pane.id), icon, tint)
                }
                canvas::Kind::File { path, .. } => (file_name(path), "icons/file-text.svg".into(), true),
                canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Mod { .. } | canvas::Kind::Browser { .. }
                | canvas::Kind::Sim { .. } | canvas::Kind::Visual { .. } => {
                    let (icon, title, _) = self.docked_tab(&pane.id, cx);
                    (title, icon.to_string(), true)
                }
            };
            let status = match self.model.status(&pane.id) {
                Some("blocked") => Status::NeedsUser,
                Some("working") => Status::Working,
                _ => Status::Idle,
            };
            let number = self.pane_number(&pane.id).unwrap_or_default();
            Listed { id: pane.id.clone(), number, name: name.into(), icon, tint, status, current: current == Some(pane.id.as_str()) }
        }).collect();
        panes.sort_by(|a, b| (a.number, &a.id).cmp(&(b.number, &b.id)));
        panes
    }

    /// The panes on the canvas, by number: what the arrows step through and "1 of 4" counts.
    fn canvas_order(&self) -> Vec<&str> {
        let doc = &self.canvas_state.doc;
        let mut panes: Vec<_> = doc.panes.iter().filter(|p| doc.shown(p))
            .map(|p| (self.pane_number(&p.id).unwrap_or_default(), p.id.as_str())).collect();
        panes.sort_unstable();
        panes.into_iter().map(|(_, id)| id).collect()
    }

    pub(in crate::window) fn bar_situation(&self) -> BarSituation {
        let order = self.canvas_order();
        if let Some(index) = self.fitted().and_then(|id| order.iter().position(|p| *p == id)) {
            return BarSituation::Fitted { index: index + 1, total: order.len() };
        }
        match self.canvas_state.selected.iter().filter(|id| order.contains(&id.as_str())).count() {
            0 | 1 => BarSituation::Tools,
            n => BarSituation::Selected(n),
        }
    }

    /// Brings pane `id` up, wherever it is: its tab, or fitted on the canvas.
    pub(in crate::window) fn pick_pane(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.canvas_state.panel_tabs().find(|t| t.pane_id().is_some_and(|p| p == id)).cloned();
        match tab {
            Some(tab) if self.canvas_state.doc.docked(id) => self.select_panel_tab(tab, window, cx),
            // In a grid a cell is picked where it is.
            _ if self.canvas_state.tile.as_ref().is_some_and(|tile| tile.contains(id)) => {
                self.show_canvas(window, cx);
                self.focus_canvas_pane(id.to_owned(), window, cx);
            }
            _ => self.fit_pane(id, window, cx),
        }
    }

    /// The pane `by` places on from the one in use, around the end. In a grid that is the next
    /// one outside it (`tile.arrows`); else, and with nothing outside, one of its cells.
    pub(super) fn step_target(&self, by: isize) -> Option<String> {
        let mut order = self.canvas_order();
        let current = self.fitted().or_else(|| self.canvas_state.selected.last().map(String::as_str));
        if let Some(tile) = &self.canvas_state.tile {
            let leaves = self.person.tile_arrows == TileArrows::Leave && order.iter().any(|id| !tile.contains(id));
            order.retain(|id| if leaves { !tile.contains(id) || current == Some(*id) } else { tile.contains(id) });
        }
        if order.is_empty() { return None; }
        let next = match current.and_then(|id| order.iter().position(|p| *p == id)) {
            Some(at) => (at as isize + by).rem_euclid(order.len() as isize) as usize,
            None => if by > 0 { 0 } else { order.len() - 1 },
        };
        Some(order[next].to_owned())
    }

    /// Fits the pane `by` places on (`step_target`).
    fn step_pane(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.step_target(by) { self.pick_pane(&id, window, cx); }
    }

    /// Joins the first selected pane to each of the others.
    fn connect_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.canvas_order();
        let chosen: Vec<String> = self.canvas_state.selected.iter().filter(|id| order.contains(&id.as_str())).cloned().collect();
        let Some((first, rest)) = chosen.split_first() else { return };
        for other in rest { self.run_key("wire.connect", json!({"a": first, "b": other}), window, cx); }
    }

    /// The toolbar's content when it is not the tools.
    pub(in crate::window) fn toolbar_content(&self, vertical: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let line = { let t = Tokens::of(cx); t.border };
        let rule = move || if vertical { div().w(u(18.)).h(px(1.)).my(u(5.)).bg(line) } else { div().w(px(1.)).h(u(18.)).mx(u(5.)).bg(line) };
        let row = || div().flex().items_center().gap(u(2.)).when(vertical, |d| d.flex_col());
        let text = |s: String| div().px(u(8.)).text_size(u(13.)).line_height(u(18.)).whitespace_nowrap().child(s);
        let grid = self.act(cx, |this, (): (), window, cx| this.run_key("canvas.tile", json!({}), window, cx));
        let tip = |label: &str, action: &str, cx: &App| match shortcut(action, cx) { Some(key) => format!("{label}  {key}"), None => label.to_owned() };
        let grid_tip = tip("Grid", "canvas.tile", cx);
        let all_tip = tip("Show all panes", "canvas.fit_all", cx);
        match self.bar_situation() {
            BarSituation::Tools => None,
            BarSituation::Selected(n) => {
                let connect = self.act(cx, |this, (): (), window, cx| this.connect_selected(window, cx));
                let clear = self.act(cx, |this, (): (), _, cx| { this.canvas_state.selected.clear(); cx.notify(); });
                Some(row().child(text(format!("{n} selected")))
                    .child(Button::new("bar-grid").size(ButtonSize::Sm).radius(8.).tooltip(grid_tip.clone())
                        .child(Icon::new("layout-grid")).child("Grid").on_click(move |_, window, cx| grid((), window, cx)))
                    .child(div().ml(u(4.)).child(Button::new("bar-connect").variant(Variant::Outline).size(ButtonSize::Sm).radius(8.)
                        .child(Icon::new("link")).child("Connect").on_click(move |_, window, cx| connect((), window, cx))))
                    .child(Button::icon("bar-clear", "x", "Clear selection").tooltip("Clear selection").on_click(move |_, window, cx| clear((), window, cx)))
                    .into_any_element())
            }
            BarSituation::Fitted { index, total } => {
                let all = self.act(cx, |this, (): (), window, cx| this.canvas_command("canvas.fit_all", window, cx));
                Some(row().child(text(format!("{index} of {total}"))).child(rule())
                    .child(Button::icon("bar-all", "show-all", "Show all panes").tooltip(all_tip)
                        .on_click(move |_, window, cx| all((), window, cx)))
                    .child(Button::icon("bar-grid", "layout-grid", "Grid").tooltip(grid_tip.clone())
                        .on_click(move |_, window, cx| grid((), window, cx)))
                    .into_any_element())
            }
        }
    }

    /// The toolbar's frame `bar` between the previous and next arrows, once there are two panes.
    pub(in crate::window) fn with_arrows(&self, bar: AnyElement, vertical: bool, cx: &mut Context<Self>) -> AnyElement {
        if self.canvas_order().len() < 2 { return bar; }
        let (surfaces, border) = { let t = Tokens::of(cx); (t.surfaces, t.border) };
        let width = if surfaces.panel.gap > 0. { 38. } else { 42. };
        let arrow = |by: isize, icon: &'static str, label: &'static str, cx: &mut Context<Self>| {
            let bounds = self.bounds.clone();
            let key = if by < 0 { "cover:canvas-float:toolbar-previous" } else { "cover:canvas-float:toolbar-next" };
            let step = self.act(cx, move |this, (): (), window, cx| this.step_pane(by, window, cx));
            div().relative().flex_none().w(u(width)).h(u(42.)).flex().items_center().justify_center().rounded(u(13.))
                .surface(&surfaces.raised, px(settings::ui_font_size())).border_1().border_color(border).occlude()
                .child(Button::icon(label, icon, label).tooltip(label).on_click(move |_, window, cx| step((), window, cx)))
                .child(canvas(move |b, window, _| {
                    let mut bounds = bounds.borrow_mut();
                    // The pane list gives way to the left arrow, so a move of it draws once more.
                    // Kept under its own key: the canvas drops its covers before it draws.
                    if by < 0 && bounds.insert(TOOLS_START.into(), b) != Some(b) { window.request_animation_frame(); }
                    bounds.insert(key.into(), b);
                }, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
        };
        div().flex().items_center().gap(u(8.)).when(vertical, |d| d.flex_col())
            .child(arrow(-1, "chevron-left", "Previous pane", cx))
            .child(bar)
            .child(arrow(1, "chevron-right", "Next pane", cx))
            .into_any_element()
    }

    /// How wide the island whose left edge is `left` and whose row is the canvas's bottom `rise` px
    /// may be before it meets the toolbar, `gap` kept between them; `None` when they do not share a row.
    pub(super) fn room_beside_toolbar(&self, left: f32, rise: f32, gap: f32) -> Option<f32> {
        // With one pane there are no arrows, and a list of one reaches no toolbar.
        if self.canvas_order().len() < 2 { return None; }
        let bounds = self.bounds.borrow();
        let (tools, canvas) = (bounds.get(TOOLS_START)?, bounds.get("canopy-canvas")?);
        (tools.bottom() > canvas.bottom() - px(rise)).then(|| (f32::from(tools.left()) - gap - left).max(0.))
    }

    /// The center's width, between what stands or floats at its sides.
    fn center_width(&self) -> f32 {
        let canvas = self.canvas_bounds().map_or(0., |b| f32::from(b.size.width));
        (canvas - self.shell.free[0] - self.shell.free[2]) / shell::scale()
    }

    /// The pane list, or `None` when the center has no room or there is nothing to list
    /// (`bar.panes`).
    pub(super) fn pane_list_view(&self, floats: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let width = self.center_width();
        if floats && width < TINY { return None; }
        let mut panes = self.listed_panes(cx);
        if self.person.bar_panes == settings::BarPanes::Agents { panes.retain(|p| self.live.get(&p.id).is_some_and(is_agent)); }
        if panes.is_empty() { return None; }
        let names = match floats {
            true if width > ROOMY => ChipNames::Current,
            true => ChipNames::None,
            false if width < TIGHT => ChipNames::Current,
            false => ChipNames::All,
        };
        let ids: Vec<String> = panes.iter().map(|p| p.id.clone()).collect();
        let pick = self.act(cx, move |this, index: usize, window, cx| {
            if let Some(id) = ids.get(index) { this.run("canvas.pane_go", json!({"pane": id}), window, cx); }
        });
        let chips = panes.into_iter().map(|p| PaneChip { number: p.number, name: p.name, status: p.status, current: p.current }).collect();
        Some(PaneList::new(chips).compact(floats).names(names).working(self.pulse.clone()).on_pick(move |i, window, cx| pick(i, window, cx)).into_any_element())
    }

    /// Where the caret is while a file tab shows its source.
    fn caret_label(&self, cx: &App) -> Option<String> {
        let path = self.canvas_state.file_path()?;
        if self.canvas_state.shown_mode(&FileHost::Panel, path) != FileMode::Source { return None; }
        let at = self.slot_editor(&FileHost::Panel.slot(path), cx)?.read(cx).cursor_position();
        Some(format!("Ln {}, Col {}", at.line + 1, at.character + 1))
    }

    /// The caret of a source tab, else the canvas's zoom; not when it floats over a center too narrow.
    pub(super) fn zoom_view(&self, floats: bool, cx: &App) -> Option<Div> {
        if floats && self.center_width() < SNUG { return None; }
        let label = match self.caret_label(cx) {
            Some(caret) => caret,
            None if self.listed_panes(cx).is_empty() => return None,
            None if self.canvas_state.locked() => "Grid".to_owned(),
            None => format!("{}%", (self.canvas_state.doc.camera.zoom() * 100.).round()),
        };
        Some(div().debug_selector(|| "bar-zoom".into()).flex_none().text_size(u(13.)).line_height(u(18.)).text_color(Tokens::of(cx).faint).child(label))
    }

    /// Opens the switcher, or moves it on. It takes the keyboard, so letting go of the key and
    /// Escape reach the window even from inside a terminal or a web page.
    pub(in crate::window) fn switch_pane(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let panes = self.listed_panes(cx);
        if panes.is_empty() { return; }
        let count = panes.len() as isize;
        let at = match &self.canvas_state.switching {
            Some(switching) => switching.at as isize,
            None => {
                let focus = window.focused(cx);
                self.release_web_keyboard(cx);
                self.focus.focus(window, cx);
                let at = panes.iter().position(|p| p.current).map_or(if by > 0 { -1 } else { 0 }, |at| at as isize);
                self.canvas_state.switching = Some(Switching { at: 0, focus });
                at
            }
        };
        if let Some(switching) = &mut self.canvas_state.switching { switching.at = (at + by).rem_euclid(count) as usize; }
        cx.notify();
    }

    /// Closes the switcher and brings up card `pick`, or with None leaves things as they were.
    pub(in crate::window) fn end_switch(&mut self, pick: Option<usize>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(switching) = self.canvas_state.switching.take() else { return false };
        if let Some(focus) = switching.focus { focus.focus(window, cx); }
        if let Some(id) = pick.and_then(|at| self.listed_panes(cx).into_iter().nth(at)).map(|p| p.id) { self.pick_pane(&id, window, cx); }
        cx.notify();
        true
    }

    /// Letting go of the modifier that holds the switcher open picks the card it is on.
    pub(in crate::window) fn switch_modifiers(&mut self, held: gpui::Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        if held.control || held.alt || held.platform { return; }
        if let Some(at) = self.canvas_state.switching.as_ref().map(|s| s.at) { self.end_switch(Some(at), window, cx); }
    }

    /// The open switcher, centered in the room between the sides, a little above the middle.
    pub(super) fn switcher_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let at = self.canvas_state.switching.as_ref()?.at;
        let cards = self.listed_panes(cx).into_iter().enumerate()
            .map(|(i, p)| PaneCard { number: p.number, name: p.name, icon: Logo::new(p.icon, p.tint), current: i == at }).collect();
        let pick = self.act(cx, |this, index: usize, window, cx| { this.end_switch(Some(index), window, cx); });
        let floats = Tokens::of(cx).surfaces.panel.gap > 0.;
        let [left, _, right, _] = self.shell.sides();
        let center = self.shell.canvas;
        let holder = div().absolute()
            .left(px(center.left.unwrap_or(0.) + left)).right(px(center.right.unwrap_or(0.) + right))
            .top(gpui::relative(0.44)).h(px(0.)).flex().items_center().justify_center();
        Some(holder.child(div().flex().max_w(gpui::relative(if floats { 1. } else { 0.94 }))
            .child(PaneSwitcher::new(cards).radius(if floats { 20. } else { 18. }).on_pick(move |i, window, cx| pick(i, window, cx))))
            .into_any_element())
    }

}
