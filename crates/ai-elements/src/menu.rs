//! shadcn's `DropdownMenuContent` and `DropdownMenuItem`: the look and the keyboard of Radix's menu,
//! with `DropdownMenuSub` one level deep. The menu draws only its panel; whoever opens it places it
//! as an absolute child of the pane, over an occluding layer (Radix's menu is modal: a press outside
//! only closes it). A submenu opens beside the panel on the side with room inside the pane, and in
//! the panel's place, under a back row, when neither side has it: a pane can be 240 px wide.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ContentMask, Context, Element, ElementId, EventEmitter, FocusHandle, Focusable, GlobalElementId, InspectorElementId,
    IntoElement, KeyDownEvent, LayoutId, MouseDownEvent, Pixels, Render, Role, ScrollHandle, SharedString, Style, Window, canvas, div, point,
    prelude::*, relative, size,
};

use crate::theme::{RADIUS_LG, RADIUS_MD, RADIUS_SM};
use crate::{Icon, Tokens, shadow_md, u};

/// What a row is. Only an item can be highlighted or picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Row { #[default] Item, Separator, Text }

/// A small pill after a row's label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuBadge {
    pub text: SharedString,
    pub icon: Option<SharedString>,
    /// In the warning color.
    pub warning: bool,
}

/// One entry: what to report when picked, and how to draw it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuItem {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<SharedString>,
    pub disabled: bool,
    /// `DropdownMenuCheckboxItem`: a column before the label holds the check.
    pub checked: Option<bool>,
    /// A check at the right: the one in use of its list.
    pub selected: bool,
    /// Picks the row while the menu shows it, and is drawn at the right unless it is selected.
    pub digit: Option<u8>,
    /// Muted text at the right.
    pub value: Option<SharedString>,
    /// Muted text after the label, such as why the row cannot be used.
    pub detail: Option<SharedString>,
    /// Where the row comes from: muted after the label while the row is highlighted, and in its
    /// accessible label. Its room is always taken, so nothing moves.
    pub source: Option<SharedString>,
    /// Shows the source without a highlight, for rows that look alike.
    pub source_always: bool,
    /// This row and those after it stay below the rows that scroll.
    pub pinned: bool,
    pub badge: Option<MenuBadge>,
    /// Rows of the submenu this one opens; none for a plain row. One level only.
    pub submenu: Vec<MenuItem>,
    row: Row,
}

impl MenuItem {
    /// The id of [`MenuItem::add_attachments`].
    pub const ATTACH: &'static str = "attach";

    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self { Self { id: id.into(), label: label.into(), ..Self::default() } }
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self { self.icon = Some(icon.into()); self }
    pub fn disabled(mut self, disabled: bool) -> Self { self.disabled = disabled; self }
    pub fn checked(mut self, checked: bool) -> Self { self.checked = Some(checked); self }
    pub fn selected(mut self, selected: bool) -> Self { self.selected = selected; self }
    pub fn digit(mut self, digit: u8) -> Self { self.digit = Some(digit); self }
    pub fn value(mut self, value: impl Into<SharedString>) -> Self { self.value = Some(value.into()); self }
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self { self.detail = Some(detail.into()); self }
    pub fn source(mut self, source: impl Into<SharedString>, always: bool) -> Self { (self.source, self.source_always) = (Some(source.into()), always); self }
    pub fn pinned(mut self) -> Self { self.pinned = true; self }
    pub fn badge(mut self, badge: Option<MenuBadge>) -> Self { self.badge = badge; self }
    /// The row opens `rows` as a submenu.
    pub fn submenu(mut self, rows: Vec<MenuItem>) -> Self { self.submenu = rows; self }
    /// `DropdownMenuSeparator`.
    pub fn separator() -> Self { Self { row: Row::Separator, disabled: true, ..Self::default() } }
    /// A muted sentence that wraps.
    pub fn text(text: impl Into<SharedString>) -> Self { Self { row: Row::Text, disabled: true, label: text.into(), ..Self::default() } }
    /// `PromptInputActionAddAttachments`.
    pub fn add_attachments() -> Self { Self::new(Self::ATTACH, "Add photos or files").icon("image") }

    /// The height in CSS px of a menu with `items` plain entries: border, padding and 32 per row.
    pub fn menu_height(items: usize) -> f32 { 10. + 32. * items as f32 }
}

/// What the person did with an open [`Menu`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    Select(SharedString),
    /// Close without picking: Escape or a press outside.
    Dismiss,
}

/// The open submenu.
#[derive(Clone, Copy)]
struct Sub {
    parent: usize,
    highlighted: Option<usize>,
    /// The keyboard is in it, not only the pointer on its parent.
    entered: bool,
}

/// Where the open submenu is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Place { Left, Right, Instead }

/// Where things were drawn last.
#[derive(Clone, Copy, Default)]
struct Geometry {
    panel: Bounds<Pixels>,
    /// The pane's clip, which plays the page's viewport.
    pane: Bounds<Pixels>,
    /// The row the submenu hangs on.
    row: Bounds<Pixels>,
    /// The submenu beside the panel; empty without one.
    sub: Bounds<Pixels>,
}

/// An open menu. It holds the highlight and takes the keyboard while it has focus.
pub struct Menu {
    items: Vec<MenuItem>,
    highlighted: Option<usize>,
    sub: Option<Sub>,
    /// CSS px; without one the panel is as wide as its rows.
    width: Option<f32>,
    focus: FocusHandle,
    scroll: [ScrollHandle; 2],
    geometry: Rc<Cell<Geometry>>,
}

impl EventEmitter<MenuEvent> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() }
}

/// The rows the keyboard stops on.
fn stops(items: &[MenuItem]) -> impl DoubleEndedIterator<Item = usize> + '_ {
    items.iter().enumerate().filter(|(_, item)| item.row == Row::Item && !item.disabled).map(|(ix, _)| ix)
}

/// Where the keyboard starts: the row in use, else the first.
fn start(items: &[MenuItem]) -> Option<usize> { stops(items).find(|&ix| items[ix].selected).or_else(|| stops(items).next()) }

/// Room around the submenu and a menu as wide as its pane, CSS px.
const EDGE: f32 = 8.;
/// The narrowest a submenu beside the panel gets before it takes the panel's place, CSS px.
const BESIDE: f32 = 220.;
/// Between the panel and the submenu beside it, and between that and the pane's edge, CSS px.
const GAP: f32 = 4.;

impl Menu {
    /// `highlight_first` when the keyboard opened it, as Radix does.
    pub fn new(items: Vec<MenuItem>, highlight_first: bool, cx: &mut Context<Self>) -> Self {
        let highlighted = if highlight_first { start(&items) } else { None };
        Self { items, highlighted, sub: None, width: None, focus: cx.focus_handle(), scroll: Default::default(), geometry: Rc::default() }
    }

    /// A panel of this many CSS px, less in a narrower pane. Submenus take it too.
    pub fn width(mut self, width: f32) -> Self { self.width = Some(width); self }

    /// The row the keyboard or pointer is on.
    pub fn highlighted(&self) -> Option<usize> { self.highlighted }

    /// The open submenu's parent row and highlighted row.
    pub fn open_submenu(&self) -> Option<(usize, Option<usize>)> { self.sub.map(|s| (s.parent, s.highlighted)) }

    fn open(&mut self, parent: usize, entered: bool, keyboard: bool) {
        let highlighted = if keyboard { self.items.get(parent).and_then(|item| start(&item.submenu)) } else { None };
        self.highlighted = Some(parent);
        self.sub = Some(Sub { parent, highlighted, entered });
        self.scroll[1] = ScrollHandle::new();
    }

    fn back(&mut self) {
        if let Some(sub) = self.sub.take() { self.highlighted = Some(sub.parent); }
    }

    /// Picks row `ix` of the root, or of the open submenu when `sub`. A row with a submenu opens it.
    fn pick(&mut self, sub: bool, ix: usize, keyboard: bool, cx: &mut Context<Self>) {
        let rows = match (sub, self.sub) { (true, Some(s)) => &self.items[s.parent].submenu, _ => &self.items };
        let Some(item) = rows.get(ix).filter(|item| item.row == Row::Item && !item.disabled) else { return };
        if !item.submenu.is_empty() { self.open(ix, true, keyboard); cx.notify(); return; }
        cx.emit(MenuEvent::Select(item.id.clone()));
    }

    fn hover(&mut self, sub: bool, ix: usize, over: bool, place: Place, cx: &mut Context<Self>) {
        match (sub, &mut self.sub) {
            (true, Some(s)) => {
                if over { s.highlighted = Some(ix); s.entered = true; } else if s.highlighted == Some(ix) { s.highlighted = None; }
            }
            (true, None) => {}
            (false, open) if over => {
                let parent = !self.items[ix].submenu.is_empty();
                if open.is_some_and(|s| s.parent != ix) { *open = None; }
                if let Some(s) = open { s.entered = false; s.highlighted = None; }
                self.highlighted = Some(ix);
                // In the panel's place a hover would swap the rows under the pointer: a press does that.
                if parent && self.sub.is_none() && place != Place::Instead { self.open(ix, false, false); }
            }
            (false, open) => if self.highlighted == Some(ix) && open.is_none_or(|s| s.parent != ix) { self.highlighted = None; },
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let inside = self.sub.filter(|s| s.entered);
        let (rows, at) = match inside { Some(s) => (&self.items[s.parent].submenu, s.highlighted), None => (&self.items, self.highlighted) };
        let parent = at.filter(|&ix| inside.is_none() && !rows[ix].submenu.is_empty());
        let key = event.keystroke.key.as_str();
        let to = match key {
            // No wrapping, as Radix's `loop={false}`.
            "down" => stops(rows).find(|&ix| at.is_none_or(|at| ix > at)).or(at),
            "up" => stops(rows).rev().find(|&ix| at.is_none_or(|at| ix < at)).or(at),
            "home" | "pageup" => stops(rows).next(),
            "end" | "pagedown" => stops(rows).next_back(),
            _ => None,
        };
        match key {
            "down" | "up" | "home" | "pageup" | "end" | "pagedown" => {
                // The back row of a submenu in the panel's place is a child too.
                let back = usize::from(inside.is_some() && self.place(window) == Place::Instead);
                // Pinned rows do not scroll.
                if let Some(ix) = to.filter(|&ix| !rows[ix].pinned) { self.scroll[usize::from(inside.is_some())].scroll_to_item(ix + back); }
                match (&mut self.sub, inside) {
                    (Some(s), Some(_)) => s.highlighted = to,
                    _ => { self.sub = None; self.highlighted = to; }
                }
            }
            "right" => match parent { Some(ix) => self.open(ix, true, true), None => return },
            "left" => if self.sub.is_some() { self.back() } else { return },
            "enter" | "space" => if let Some(ix) = at { self.pick(inside.is_some(), ix, true, cx) },
            "escape" => if self.sub.is_some() { self.back() } else { cx.emit(MenuEvent::Dismiss) },
            // Focus stays in the menu.
            "tab" => {}
            _ => {
                let digit = key.parse::<u8>().ok().filter(|_| inside.is_none() && !event.keystroke.modifiers.modified());
                let Some(ix) = digit.and_then(|d| rows.iter().position(|item| item.digit == Some(d))) else { return };
                self.pick(false, ix, true, cx);
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The panel's width in this pane, once it is measured.
    fn panel_width(&self, window: &Window) -> Option<Pixels> {
        let pane = self.geometry.get().pane.size.width;
        let width = u(self.width?).to_pixels(window.rem_size());
        Some(if pane > Pixels::ZERO { width.min(pane - u(EDGE * 2.).to_pixels(window.rem_size())) } else { width })
    }

    /// The widest a submenu beside the panel can be, on the side with more room.
    fn room(&self, window: &Window) -> (Pixels, Place) {
        let g = self.geometry.get();
        let (left, right) = (g.panel.left() - g.pane.left(), g.pane.right() - g.panel.right());
        let (room, place) = if left >= right { (left, Place::Left) } else { (right, Place::Right) };
        (room - u(GAP * 2.).to_pixels(window.rem_size()), place)
    }

    /// Where a submenu goes now, open or not: a hover needs to know before it opens one.
    fn place(&self, window: &Window) -> Place {
        // The panel in the submenu's place is as wide as the root's, so the room does not change.
        let (room, side) = self.room(window);
        let need = u(BESIDE).to_pixels(window.rem_size()).min(self.geometry.get().panel.size.width);
        if need <= Pixels::ZERO || room < need { Place::Instead } else { side }
    }

    fn row(&self, sub: bool, ix: usize, item: &MenuItem, on: bool, place: Place, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let small = |d: gpui::Div| d.text_size(u(12.)).line_height(u(16.)).text_color(t.muted_foreground);
        match item.row {
            Row::Separator => return div().flex_none().h(gpui::px(1.)).mx(u(8.)).my(u(4.)).bg(t.border).into_any_element(),
            Row::Text => return div().flex_none().px(u(8.)).py(u(6.)).whitespace_normal().text_size(u(13.)).line_height(u(18.))
                .text_color(t.muted_foreground).child(item.label.clone()).into_any_element(),
            Row::Item => {}
        }
        let badge = item.badge.as_ref().map(|badge| {
            let (color, bg) = if badge.warning { (t.warning, t.warning.opacity(0.14)) } else { (t.muted_foreground, t.accent) };
            small(div().flex().min_w_0().items_center().gap(u(4.)).px(u(6.)).py(u(1.)).rounded_full()).bg(bg).text_color(color)
                .children(badge.icon.clone().map(|icon| Icon::new(icon).size(12.)))
                .child(div().min_w_0().truncate().child(badge.text.clone()))
        });
        let opens = !item.submenu.is_empty();
        let name = [Some(&item.label), item.detail.as_ref(), item.source.as_ref(), item.badge.as_ref().map(|b| &b.text), item.value.as_ref()]
            .into_iter().flatten().map(|s| s.as_ref()).collect::<Vec<_>>().join(", ");
        let source = item.source.as_ref().map(|source| {
            let tag = format!("source-{}", item.id);
            div().min_w_0().truncate().when(!on && !item.source_always, |d| d.invisible())
                .when(on || item.source_always, |d| d.debug_selector(move || tag))
                .text_size(u(12.)).text_color(t.muted_foreground).child(source.clone())
        });
        let id = SharedString::from(format!("menu-item-{}", if opens { &item.label } else { &item.id }));
        let geometry = self.geometry.clone();
        let anchor = (!sub && self.sub.is_some_and(|s| s.parent == ix)).then(|| canvas(move |bounds, _, _| {
            let mut g = geometry.get();
            g.row = bounds;
            geometry.set(g);
        }, |_, _, _, _| {}).absolute().inset_0());
        div().id(id).role(Role::MenuItem).aria_label(SharedString::from(name)).debug_selector({
                let label = item.label.clone();
                move || format!("menu-{label}")
            })
            .relative().flex().flex_none().items_center().gap(u(8.)).px(u(8.)).py(u(6.)).rounded(u(RADIUS_SM)).min_w_0()
            .text_size(u(14.)).line_height(u(20.))
            .when(on, |d| d.bg(t.accent).text_color(t.accent_foreground))
            .when(item.disabled, |d| d.opacity(0.5))
            .children(anchor)
            .when_some(item.checked, |d, checked| d.child(div().flex_none().size(u(16.)).when(checked, |d| d.child(Icon::new("check-lucide").color(t.muted_foreground)))))
            .when_some(item.icon.clone(), |d, icon| d.child(div().flex_none().mr(u(8.)).child(Icon::new(icon).color(t.muted_foreground))))
            // The badge drops under the label when both do not fit.
            .child(div().flex().flex_auto().flex_wrap().items_center().gap_x(u(8.)).gap_y(u(2.)).min_w_0()
                .child(div().flex().items_center().gap(u(6.)).max_w_full().min_w_0()
                    .child(div().flex_none().max_w_full().truncate().child(item.label.clone()))
                    .children(item.detail.clone().map(|detail| div().min_w_0().truncate().text_size(u(12.)).text_color(t.muted_foreground).child(detail)))
                    .children(source))
                .children(badge))
            .children(item.value.clone().map(|value| div().flex_none().text_color(t.muted_foreground).child(value)))
            .when(item.selected, |d| d.child(Icon::new("check-lucide").color(t.info)))
            .children(item.digit.filter(|_| !item.selected).map(|n| div().flex_none().w(u(16.)).flex().justify_center()
                .text_color(t.muted_foreground).child(n.to_string())))
            .when(opens, |d| d.child(Icon::new("chevron-right").color(t.muted_foreground)))
            .when(!item.disabled, |d| d
                .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                    if *over { window.focus(&this.focus, cx); }
                    this.hover(sub, ix, *over, place, cx);
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.pick(sub, ix, false, cx))))
            .into_any_element()
    }

    /// The rows of the root, or of the open submenu.
    fn panel(&self, sub: Option<Sub>, place: Place, window: &Window, t: &Tokens, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let (rows, at) = match sub { Some(s) => (&self.items[s.parent].submenu, s.highlighted), None => (&self.items, self.highlighted) };
        let back = sub.filter(|_| place == Place::Instead).map(|s| {
            div().id("menu-back").role(Role::MenuItem).aria_label("Back").debug_selector(|| "menu-back".into())
                .flex().flex_none().items_center().gap(u(8.)).px(u(8.)).py(u(6.)).rounded(u(RADIUS_SM)).text_size(u(14.)).line_height(u(20.))
                .hover(|d| d.bg(t.accent))
                .child(Icon::new("chevron-left").color(t.muted_foreground))
                .child(div().min_w_0().truncate().child(self.items[s.parent].label.clone()))
                .on_click(cx.listener(|this, _, _, cx| { this.back(); cx.notify(); }))
        });
        let split = rows.iter().position(|item| item.pinned).unwrap_or(rows.len());
        let mut rows: Vec<_> = rows.iter().enumerate().map(|(ix, item)| self.row(sub.is_some(), ix, item, at == Some(ix), place, t, cx)).collect();
        let pinned = rows.split_off(split);
        let scroll = &self.scroll[usize::from(sub.is_some())];
        let list = div().id("menu-list").track_scroll(scroll).flex().flex_col().min_h_0().overflow_y_scroll()
            // A few rows stay in view; in a pane too short for them and the pinned ones, the panel scrolls.
            .when(rows.len() > 3 && !pinned.is_empty(), |d| d.min_h(u(96.)))
            .debug_selector(|| "menu-list".into())
            .children(back)
            .children(rows);
        div().id(if sub.is_some() { "submenu" } else { "menu" }).role(Role::Menu).occlude()
            .flex().flex_col().min_h_0().min_w(u(128.)).max_w_full().p(u(4.)).overflow_y_scroll()
            .when_some(self.panel_width(window), |d, width| {
                let beside = sub.is_some() && place != Place::Instead;
                d.w(if beside { width.min(self.room(window).0) } else { width })
            })
            .rounded(u(if self.width.is_some() { RADIUS_LG } else { RADIUS_MD })).border_1().border_color(t.border)
            .bg(t.popover).text_color(t.popover_foreground).font_family(t.font_sans.clone())
            .shadow(shadow_md(window.rem_size())).whitespace_nowrap().font_weight(gpui::FontWeight::NORMAL)
            .child(list)
            .children(pinned)
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        let place = self.place(window);
        let instead = self.sub.filter(|_| place == Place::Instead);
        let beside = self.sub.filter(|_| place != Place::Instead);
        let root = self.panel(instead, place, window, &t, cx).track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                // The submenu beside the panel is outside it, but part of the menu.
                if !this.geometry.get().sub.contains(&event.position) { cx.emit(MenuEvent::Dismiss); }
            }));
        let float = beside.map(|sub| {
            let g = self.geometry.get();
            let max = g.pane.size.height - u(EDGE * 2.).to_pixels(window.rem_size());
            let panel = self.panel(Some(sub), place, window, &t, cx).debug_selector(|| "submenu".into())
                .when(max > Pixels::ZERO, |d| d.max_h(max));
            div().absolute().inset_0().child(Beside { panel: Some(panel.into_any_element()), left: place == Place::Left, geometry: self.geometry.clone() })
        });
        if float.is_none() {
            let mut g = self.geometry.get();
            g.sub = Bounds::default();
            self.geometry.set(g);
        }
        let geometry = self.geometry.clone();
        div().relative().flex().flex_col().min_h_0().max_w_full().max_h_full()
            // Measured before the submenu, which reads it in the same frame.
            .child(canvas(move |bounds, window, _| {
                let mut g = geometry.get();
                (g.panel, g.pane) = (bounds, window.content_mask().bounds);
                geometry.set(g);
            }, |_, _, _, _| {}).absolute().inset_0())
            .child(root.debug_selector(|| "menu".into()))
            .children(float)
    }
}

/// Draws `panel` beside the menu, its bottom at its parent row's, and keeps it inside the pane.
struct Beside { panel: Option<AnyElement>, left: bool, geometry: Rc<Cell<Geometry>> }

impl IntoElement for Beside {
    type Element = Self;
    fn into_element(self) -> Self { self }
}

impl Element for Beside {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size = size(relative(1.).into(), relative(1.).into());
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        let Some(mut panel) = self.panel.take() else { return };
        let mask: ContentMask<Pixels> = window.content_mask();
        let mut g = self.geometry.get();
        let taken = panel.layout_as_root(size(mask.bounds.size.width.into(), gpui::AvailableSpace::MinContent), window, cx);
        let (gap, edge) = (u(GAP).to_pixels(window.rem_size()), u(EDGE).to_pixels(window.rem_size()));
        let x = if self.left { g.panel.left() - gap - taken.width } else { g.panel.right() + gap };
        // Its bottom sits on the parent row, moved down when that would leave the pane above.
        let y = (g.row.bottom() + gap - taken.height).min(mask.bounds.bottom() - edge - taken.height).max(mask.bounds.top() + edge);
        g.sub = Bounds::new(point(x, y), taken);
        self.geometry.set(g);
        window.defer_draw(panel, point(x, y), 1, Some(mask));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), _: &mut Window, _: &mut App) {}
}
