//! The segmented control (Files, Changes, Comments) and the tab strip.

use std::rc::Rc;

use gpui::{AnyElement, AnyView, App, ElementId, IntoElement, MouseButton, Pixels, Point, RenderOnce, Role, SharedString, StyleRefinement, Window, div, prelude::*};

use crate::{Icon, Label, Tokens, u};

type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type OnAction = Rc<dyn Fn(&mut Window, &mut App)>;
type OnMenu = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;
type Tip = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

/// A few choices, one of them on.
#[derive(IntoElement)]
pub struct Segments { id: SharedString, items: Vec<(SharedString, Option<usize>)>, selected: usize, on_pick: Option<OnPick>, style: StyleRefinement }

impl Segments {
    pub fn new(id: impl Into<SharedString>, selected: usize) -> Self {
        Self { id: id.into(), items: vec![], selected, on_pick: None, style: StyleRefinement::default() }
    }
    pub fn item(mut self, label: impl Into<SharedString>) -> Self { self.items.push((label.into(), None)); self }
    /// An item with a count after its label.
    pub fn counted(mut self, label: impl Into<SharedString>, count: usize) -> Self { self.items.push((label.into(), Some(count))); self }
    pub fn on_pick(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self { self.on_pick = Some(Rc::new(f)); self }
}

impl Styled for Segments {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl RenderOnce for Segments {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        // An item's side padding. In a narrow bar it goes first, and only then a name is cut.
        let side = || div().w(u(9.)).min_w_0().flex_shrink(1000.);
        let mut root = div().flex().gap(u(2.)).p(u(2.)).rounded(u(9.)).bg(t.foreground.alpha(0.05)).text_size(u(13.)).line_height(u(18.));
        root.style().refine(&self.style);
        root.id(self.id.clone()).role(Role::TabList).children(self.items.into_iter().enumerate().map(|(i, (label, count))| {
            let (on, pick) = (i == self.selected, self.on_pick.clone());
            let id = self.id.clone();
            div().id((self.id.clone(), i)).debug_selector(move || format!("{id}-{i}")).role(Role::Tab).aria_selected(on).aria_label(label.clone()).tab_index(0)
                .flex().flex_auto().items_center().justify_center().min_w_0().h(u(26.)).rounded(u(7.)).whitespace_nowrap().cursor_pointer()
                .text_color(if on { t.foreground } else { t.muted_foreground })
                .map(|d| if on { d.bg(t.selected) } else { d.hover(|d| d.text_color(t.foreground)) })
                .focus_visible(|d| d.bg(t.selected))
                .child(side())
                .child(div().min_w_0().truncate().child(label))
                .children(count.map(|n| div().flex_none().ml(u(5.)).text_color(t.faint).child(n.to_string())))
                .child(side())
                .when_some(pick, |d, pick| d.on_click(move |_, window, cx| pick(i, window, cx)))
        }))
    }
}

/// One tab of a [`TabStrip`].
pub struct Tab {
    id: SharedString,
    icon: Option<SharedString>,
    label: SharedString,
    dirty: bool,
    tooltip: Option<Tip>,
    on_click: Option<OnAction>,
    on_close: Option<OnAction>,
    on_menu: Option<OnMenu>,
}

impl Tab {
    /// `id` is unique in its strip and names the tab for tests (`debug_selector`).
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), icon: None, label: label.into(), dirty: false, tooltip: None, on_click: None, on_close: None, on_menu: None }
    }
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self { self.icon = Some(icon.into()); self }
    /// Unsaved: a dot stands where the close button is until the pointer comes.
    pub fn dirty(mut self, dirty: bool) -> Self { self.dirty = dirty; self }
    pub fn tooltip(mut self, f: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self { self.tooltip = Some(Rc::new(f)); self }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self { self.on_click = Some(Rc::new(f)); self }
    /// Gives the tab a close button.
    pub fn on_close(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self { self.on_close = Some(Rc::new(f)); self }
    /// A right click, with where it was.
    pub fn on_menu(mut self, f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> Self { self.on_menu = Some(Rc::new(f)); self }
}

/// A row of tabs. The open one shows its whole name (up to 220); the others shrink together and
/// fade. The first never shrinks: it is the one that is always there.
#[derive(IntoElement)]
pub struct TabStrip { id: SharedString, height: f32, selected: usize, tabs: Vec<Tab>, trailing: Option<AnyElement>, style: StyleRefinement }

impl TabStrip {
    /// `height` of a tab, CSS px.
    pub fn new(id: impl Into<SharedString>, height: f32, selected: usize) -> Self {
        Self { id: id.into(), height, selected, tabs: vec![], trailing: None, style: StyleRefinement::default() }
    }
    pub fn tabs(mut self, tabs: impl IntoIterator<Item = Tab>) -> Self { self.tabs.extend(tabs); self }
    /// What follows the last tab (a new tab button). It keeps its size while the tabs shrink.
    pub fn trailing(mut self, element: impl IntoElement) -> Self { self.trailing = Some(element.into_any_element()); self }
}

impl Styled for TabStrip {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl RenderOnce for TabStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let over = window.use_keyed_state((ElementId::from(self.id.clone()), "over"), cx, |_, _| None::<usize>);
        let hovered = *over.read(cx);
        let mut root = div().flex().items_center().min_w_0().overflow_hidden().text_size(u(13.)).line_height(u(18.));
        root.style().refine(&self.style);
        // A line stands between two tabs only while neither has a fill.
        let filled = |i: usize| i == self.selected || hovered == Some(i);
        let trailing = self.trailing.map(|element| div().flex_none().ml(u(6.)).child(element));
        root.id(self.id.clone()).role(Role::TabList).children(self.tabs.into_iter().enumerate().map(|(i, tab)| {
            let (on, hot, over) = (i == self.selected, hovered == Some(i), over.clone());
            let fill = if on { Some(t.selected) } else if hot { Some(t.accent) } else { None };
            let behind = fill.map_or(t.surfaces.bar.background, |fill| t.surfaces.bar.background.blend(fill));
            let (id, selector) = (ElementId::from(tab.id.clone()), tab.id.clone());
            let close = tab.on_close.clone();
            div().id(id.clone()).debug_selector(move || selector.to_string()).role(Role::Tab).aria_selected(on).aria_label(tab.label.clone()).tab_index(0)
                .relative().flex().items_center().h(u(self.height)).pr(u(4.)).rounded(u(8.)).cursor_pointer()
                .when(i > 0, |d| d.ml(u(7.)))
                .map(|d| if on { d.flex_none().max_w(u(220.)) } else if i == 0 { d.flex_none() } else { d.flex_shrink(1.).flex_grow_0().flex_basis(u(168.)).min_w_0() })
                .text_color(if fill.is_some() { t.foreground } else { t.muted_foreground })
                .when_some(fill, |d, fill| d.bg(fill))
                .focus_visible(|d| d.bg(t.selected))
                .when(i > 0 && !filled(i) && !filled(i - 1), |d| d.child(
                    div().absolute().left(u(-4.)).top(u(7.)).bottom(u(7.)).w(gpui::px(1.)).bg(t.border)))
                .child(div().flex().flex_auto().min_w_0().items_center().gap(u(7.)).pl(u(9.)).pr(u(4.))
                    .children(tab.icon.map(Icon::new))
                    .child(Label::new((id.clone(), "label"), tab.label, behind).running(hot)))
                .children(close.map(|close| {
                    let shown = on || hot;
                    div().relative().flex().flex_none().items_center().justify_center().size(u(20.))
                        .when(tab.dirty && !hot, |d| d.child(div().size(u(6.)).rounded_full().bg(t.foreground)))
                        .when(shown && !(tab.dirty && !hot), |d| d.child(
                            div().id((id.clone(), "close")).role(Role::Button).aria_label("Close tab").flex().items_center().justify_center()
                                .size(u(20.)).rounded(u(6.)).text_color(t.muted_foreground).hover(|d| d.bg(t.selected)).child(Icon::new("x").size(13.))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(move |_, window, cx| { cx.stop_propagation(); close(window, cx) })))
                }))
                .on_hover(move |inside, _, cx| over.update(cx, |over, cx| {
                    let next = if *inside { Some(i) } else if *over == Some(i) { None } else { *over };
                    if *over != next { *over = next; cx.notify(); }
                }))
                // The strip drags the window; a tab does not.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when_some(tab.tooltip, |d, tip| d.tooltip(move |window, cx| tip(window, cx)))
                .when_some(tab.on_click, |d, f| d.on_click(move |_, window, cx| f(window, cx)))
                .when_some(tab.on_menu, |d, f| d.on_mouse_down(MouseButton::Right, move |e, window, cx| { cx.stop_propagation(); f(e.position, window, cx) }))
        })).children(trailing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{draw, open};
    use gpui::{Modifiers, TestAppContext, px};
    use std::cell::RefCell;

    #[gpui::test]
    fn the_open_tab_keeps_its_name_the_others_shrink_and_a_close_is_not_a_click(cx: &mut TestAppContext) {
        let log = Rc::new(RefCell::new(vec![]));
        let seen = log.clone();
        let cx = open(cx, move |_, _| {
            let tab = |i: usize, label: &'static str| {
                let (click, close) = (log.clone(), log.clone());
                Tab::new(format!("tab-{i}"), label).on_click(move |_, _| click.borrow_mut().push(("click", i))).on_close(move |_, _| close.borrow_mut().push(("close", i)))
            };
            div().w(px(420.)).child(TabStrip::new("strip", 30., 1).tabs([
                Tab::new("tab-0", "Canvas"), tab(1, "camera.rs"), tab(2, "a_file_with_quite_a_long_name.rs"), tab(3, "another_long_name.rs")]))
        });
        let width = |cx: &mut gpui::VisualTestContext, id| f32::from(cx.debug_bounds(id).unwrap().size.width);
        let (open, shut) = (width(cx, "tab-1"), width(cx, "tab-2"));
        assert!(open > 60. && shut < 168. && (shut - width(cx, "tab-3")).abs() < 0.5, "open {open}, shut {shut}");
        assert!(cx.debug_bounds("tab-3").unwrap().right() <= px(420.5));
        let at = cx.debug_bounds("tab-1").unwrap();
        cx.simulate_click(gpui::point(at.right() - px(12.), at.center().y), Modifiers::default());
        draw(cx);
        let other = cx.debug_bounds("tab-2").unwrap().center();
        cx.simulate_click(other, Modifiers::default());
        assert_eq!(*seen.borrow(), [("close", 1), ("click", 2)]);
    }

    #[gpui::test]
    fn segments_stay_inside_a_bar_too_narrow_for_their_names(cx: &mut TestAppContext) {
        let cx = open(cx, |_, _| div().flex().flex_col().children([400., 150., 60.].map(|width| {
            div().w(px(width)).flex().flex_col().child(Segments::new(format!("s{width}"), 0).item("Files").counted("Changes", 1053).counted("Comments", 12))
        })));
        draw(cx);
        for width in [400., 150., 60.] {
            let last = cx.debug_bounds(&*Box::leak(format!("s{width}-2").into_boxed_str())).unwrap();
            assert!(last.right() <= px(width), "{width}: the last one ends at {}", last.right());
        }
    }

    #[gpui::test]
    fn hovering_a_tab_moves_its_name_and_nothing_else(cx: &mut TestAppContext) {
        const LONG: &str = "a_file_with_quite_a_long_name_that_runs_past_the_cap_of_the_open_tab.rs";
        const SHORT: &str = "camera.rs";
        let cx = open(cx, |_, _| div().w(px(420.)).child(TabStrip::new("strip", 30., 1).tabs([
            Tab::new("tab-0", "Canvas"), Tab::new("tab-1", LONG).on_close(|_, _| {}), Tab::new("tab-2", SHORT).on_close(|_, _| {})])));
        cx.update(|_, cx| cx.set_reduce_motion(false));
        draw(cx);
        let widths = |cx: &mut gpui::VisualTestContext| ["tab-1", "tab-2"].map(|id| cx.debug_bounds(id).unwrap().size.width);
        let name = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("text:a_file_with_quite_a_long_name_that_runs_past_the_cap_of_the_open_tab.rs").unwrap();
        let (still, rest) = (widths(cx), name(cx));
        // Near the tab's left end, which stays under the pointer even if the tab were to shrink.
        let open_tab = cx.debug_bounds("tab-1").unwrap();
        let (on, off) = (gpui::point(open_tab.left() + px(12.), open_tab.center().y), gpui::point(px(5.), px(200.)));
        let mut furthest = px(0.);
        // Long stays, then quick ones on and off.
        for (at, frames) in [(on, 80), (off, 2), (on, 1), (off, 1), (on, 3), (off, 1), (on, 40), (off, 2)] {
            cx.simulate_mouse_move(at, None, Modifiers::default());
            for _ in 0..frames {
                cx.executor().advance_clock(std::time::Duration::from_millis(100));
                draw(cx);
                assert_eq!(widths(cx), still, "hover changes no width");
                furthest = furthest.max(rest.left() - name(cx).left());
            }
        }
        assert!(furthest > px(20.), "the name slid: {furthest}");
        assert_eq!(name(cx), rest, "and ends where it began");
    }
}
