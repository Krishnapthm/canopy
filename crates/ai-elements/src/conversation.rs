//! `Conversation`: a virtualized thread that sticks to its bottom as `use-stick-to-bottom` does,
//! its scroll button and its empty state.

use std::{rc::Rc, time::Instant};

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, IntoElement, ListAlignment, ListOffset, ListState, MouseButton,
    Hsla, Pixels, RenderOnce, SharedString, Window, canvas, div, list, prelude::*, px,
};
use gpui_base::Scrollbar;

use crate::scroll::{FADE, fades, paint_fades};
use crate::{Button, ButtonSize, Icon, Tokens, Variant, Width, u};

/// Within this many CSS px of the bottom, scrolling down sticks again and no button shows.
const NEAR: f32 = 70.;
/// How many entries before the end a smooth scroll starts, when the end is not yet measured.
const RUN_UP: usize = 8;

/// The scroll state of one thread: which entries there are and whether it follows its bottom.
pub struct ConversationState {
    list: ListState,
    /// Kept here too: the list cannot be asked while it is drawing an entry.
    count: usize,
    /// Follows new and growing content.
    pinned: bool,
    /// The scroll button shows.
    away: bool,
    /// A press on the thread, maybe selecting: nothing moves under it.
    held: bool,
    width: Width,
    velocity: f32,
    ticked: Option<Instant>,
    /// Where the last frame left the list and how far from the bottom that was.
    seen: (usize, Pixels, Option<Pixels>),
}

impl ConversationState {
    pub fn new(_: &mut Context<Self>) -> Self {
        Self { list: ListState::new(0, ListAlignment::Top, px(512.)), count: 0, pinned: true, away: false, held: false,
            width: Width::Regular, velocity: 0., ticked: None, seen: (0, px(0.), None) }
    }

    /// Replaces the thread with `count` entries, opened at the bottom.
    pub fn reset(&mut self, count: usize, cx: &mut Context<Self>) {
        self.count = count;
        self.list.reset(count);
        self.list.scroll_to_end();
        (self.pinned, self.away, self.velocity, self.seen) = (true, false, 0., (0, px(0.), None));
        cx.notify();
    }
    /// Replaces the entries in `range` with `count` new ones; the view does not move under a reader.
    pub fn splice(&mut self, range: std::ops::Range<usize>, count: usize, cx: &mut Context<Self>) {
        self.count = self.count - range.len() + count;
        self.list.splice(range, count);
        let top = self.list.logical_scroll_top();
        self.seen = (top.item_ix, top.offset_in_item, self.seen.2);
        cx.notify();
    }
    /// Appends one entry.
    pub fn push(&mut self, cx: &mut Context<Self>) {
        self.splice(self.count..self.count, 1, cx);
    }
    /// Entry `index` changed height. Entries on screen are measured every frame anyway.
    pub fn remeasure(&mut self, index: usize, cx: &mut Context<Self>) {
        self.list.remeasure_items(index..index + 1);
        cx.notify();
    }
    /// Sticks to the bottom again and scrolls there smoothly.
    pub fn scroll_to_bottom(&mut self, cx: &mut Context<Self>) {
        (self.pinned, self.away, self.velocity, self.ticked) = (true, false, 0., None);
        cx.notify();
    }
    /// Whether the thread is stuck to, or near, its bottom (the scroll button is hidden).
    pub fn is_at_bottom(&self) -> bool { !self.away }
    pub fn count(&self) -> usize { self.count }

    /// Pixels left to scroll, or `None` when the last entry is too far to have been measured.
    fn distance(&self) -> Option<Pixels> {
        let (count, view) = (self.list.item_count(), self.list.viewport_bounds());
        if count == 0 || view.size.height <= px(0.) || self.list.logical_scroll_top().item_ix >= count { return Some(px(0.)); }
        self.list.bounds_for_item(count - 1).map(|last| (last.bottom() - view.bottom()).max(px(0.)))
    }

    /// A wheel step of `dy` pixels, positive toward older entries. Any step up in a thread that
    /// overflows lets go of the bottom.
    fn wheel(&mut self, dy: Pixels) -> bool {
        let top = self.list.logical_scroll_top();
        let overflows = top.item_ix > 0 || top.offset_in_item > px(0.) || self.distance() != Some(px(0.));
        let let_go = dy > px(0.) && overflows && std::mem::take(&mut self.pinned);
        (self.velocity, self.ticked) = (0., None);
        let_go
    }

    /// Runs after the list is laid out. True when another frame is needed.
    fn follow(&mut self, z: f32, now: Instant, reduce_motion: bool) -> bool {
        let top = self.list.logical_scroll_top();
        let distance = self.distance();
        let far = distance.is_none_or(|d| d > px(0.5));
        let near = distance.is_some_and(|d| d <= px(NEAR * z));
        let (item, offset, last) = self.seen;
        let down = (top.item_ix, top.offset_in_item) > (item, offset);
        let shrank = matches!((distance, last), (Some(now), Some(before)) if now < before);
        // Upward scrolling is read from the wheel and the scrollbar: the top also moves up when the
        // pane is resized.
        if self.list.is_scrollbar_dragging() { self.pinned = near; }
        if (down || shrank) && near { self.pinned = true; }

        let mut again = false;
        if self.pinned && !self.held && !self.list.is_scrollbar_dragging() && far {
            again = true;
            if reduce_motion {
                self.list.scroll_to_end();
            } else {
                let count = self.list.item_count();
                if distance.is_none() && top.item_ix + RUN_UP < count {
                    self.list.scroll_to(ListOffset { item_ix: count - RUN_UP, offset_in_item: px(0.) });
                }
                // use-stick-to-bottom's spring: damping 0.7, stiffness 0.05, mass 1.25, per 60 Hz frame.
                let ticks = self.ticked.map_or(1., |then| (now.duration_since(then).as_secs_f32() * 60.).clamp(0., 4.));
                let left = distance.map_or(f32::from(self.list.viewport_bounds().size.height), f32::from);
                self.velocity = (0.7 * self.velocity + 0.05 * left) / 1.25;
                self.list.scroll_by(px((self.velocity * ticks).min(left)));
                self.ticked = Some(now);
            }
        } else {
            (self.velocity, self.ticked) = (0., None);
        }
        let top = self.list.logical_scroll_top();
        self.seen = (top.item_ix, top.offset_in_item, self.distance());

        let away = !self.pinned && !near;
        again |= away != self.away;
        self.away = away;
        again
    }
}

/// Draws entry `index` of a thread whose pane is `width` wide.
type Entry = Rc<dyn Fn(usize, Width, &mut Window, &mut App) -> AnyElement>;

/// The thread itself: fills the space it is given.
#[derive(IntoElement)]
pub struct Conversation {
    id: ElementId,
    state: Entity<ConversationState>,
    entry: Entry,
    empty: Option<AnyElement>,
    fade: Option<Hsla>,
}

impl Conversation {
    pub fn new(id: impl Into<ElementId>, state: &Entity<ConversationState>,
        entry: impl Fn(usize, Width, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self { id: id.into(), state: state.clone(), entry: Rc::new(entry), empty: None, fade: None }
    }
    /// Fades an edge with more behind it into `background`, the opaque color the thread stands on.
    pub fn fade(mut self, background: Hsla) -> Self { self.fade = Some(background); self }
    /// What a thread without entries shows.
    pub fn empty(mut self, element: impl IntoElement) -> Self { self.empty = Some(element.into_any_element()); self }
}

impl RenderOnce for Conversation {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state.read(cx);
        let (count, away, width, scroll) = (state.count(), state.away, state.width, state.list.clone());
        let root = div().id(self.id).role(gpui::Role::Log).relative().flex_1().size_full().min_h_0().min_w_0().overflow_hidden();
        if count == 0 { return root.children(self.empty); }

        let rows = list(scroll.clone(), entry_row(self.entry, count, width)).size_full();
        let (follow, wheel) = (self.state.clone(), self.state.clone());
        let (press, release, release_out) = (self.state.clone(), self.state.clone(), self.state.clone());
        root.on_scroll_wheel(move |event, window, cx| {
                let dy = event.delta.pixel_delta(window.line_height()).y;
                wheel.update(cx, |s, cx| if s.wheel(dy) { cx.notify(); });
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| press.update(cx, |s, _| s.held = true))
            .on_mouse_up(MouseButton::Left, move |_, _, cx| release.update(cx, |s, cx| { s.held = false; cx.notify(); }))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| release_out.update(cx, |s, cx| if std::mem::take(&mut s.held) { cx.notify(); }))
            .child(rows)
            .when_some(self.fade, |d, background| d.child(edges(self.state.clone(), background)))
            // After the list in paint order, so it sees this frame's layout.
            .child(canvas(move |bounds, window, cx| {
                let now = cx.background_executor().now();
                let (rem, reduce) = (window.rem_size(), cx.reduce_motion());
                let again = follow.update(cx, |s, _| {
                    let width = Width::of(bounds.size.width, rem);
                    let changed = std::mem::replace(&mut s.width, width) != width;
                    if changed { s.list.remeasure(); }
                    s.follow(f32::from(rem) / 13., now, reduce) || changed
                });
                if again { window.request_animation_frame(); }
            }, |_, _, _, _| {}).absolute().inset_0())
            .child(Scrollbar::vertical(&scroll))
            .when(away, |d| {
                let state = self.state.clone();
                d.child(div().absolute().bottom(u(16.)).left_0().right_0().flex().justify_center().child(scroll_button(state, cx)))
            })
    }
}

/// The fades over the list, painted after it is laid out and before the scrollbar.
fn edges(state: Entity<ConversationState>, background: Hsla) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, window, cx| {
        let deepest = u(FADE).to_pixels(window.rem_size());
        let state = state.read(cx);
        let top = state.list.logical_scroll_top();
        let above = if top.item_ix > 0 { deepest } else { top.offset_in_item };
        let below = state.distance().unwrap_or(deepest);
        paint_fades(window, bounds, background, fades(above, above + below, deepest));
    }).absolute().inset_0()
}

fn entry_row(entry: Entry, count: usize, width: Width) -> impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static {
    move |index, window, cx| {
        let child = entry(index, width, window, cx);
        // 10 above the thread, 20 under it, 16 at the sides and 14 between entries, inside each row
        // so heights include them.
        let column = div().w_full().min_w_0().when(width == Width::Wide, |d| d.max_w(u(768.)).mx_auto()).child(child);
        div().w_full().px(u(16.)).pt(u(if index == 0 { 10. } else { 14. })).when(index + 1 == count, |d| d.pb(u(20.)))
            .child(column).into_any_element()
    }
}

/// `ConversationScrollButton`: a round outline button, solid on the dark page.
fn scroll_button(state: Entity<ConversationState>, cx: &App) -> Button {
    let t = Tokens::of(cx);
    let button = Button::new("scroll-to-bottom").variant(Variant::Outline).size(ButtonSize::Icon).round().label("Scroll to bottom")
        .on_click(move |_, _, cx| state.update(cx, |s, cx| s.scroll_to_bottom(cx)))
        .child(Icon::new("arrow-down"));
    if t.dark { button.fill(t.background, t.muted) } else { button }
}

/// `ConversationEmptyState`: an icon, a title and a line under it, centered.
#[derive(IntoElement)]
pub struct ConversationEmptyState { title: SharedString, description: Option<SharedString>, icon: Option<SharedString> }

impl ConversationEmptyState {
    pub fn new() -> Self { Self { title: "No messages yet".into(), description: Some("Start a conversation to see messages here".into()), icon: None } }
    pub fn title(mut self, title: impl Into<SharedString>) -> Self { self.title = title.into(); self }
    /// An empty one is left out.
    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.description = (!text.is_empty()).then_some(text);
        self
    }
    /// A 48 px icon by name, above the title.
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self { self.icon = Some(name.into()); self }
}

impl Default for ConversationEmptyState { fn default() -> Self { Self::new() } }

impl RenderOnce for ConversationEmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let line = |text: SharedString| div().w_full().min_w_0().text_center().child(text);
        div().size_full().flex().flex_col().items_center().justify_center().gap(u(12.)).p(u(32.))
            .text_size(u(13.)).line_height(u(19.)).font_family(t.font_sans.clone())
            .children(self.icon.map(|name| Icon::new(name).size(48.).color(t.muted_foreground)))
            .child(div().w_full().flex().flex_col().gap(u(4.))
                .child(line(self.title).font_weight(FontWeight::MEDIUM))
                .children(self.description.map(|d| line(d).text_color(t.muted_foreground))))
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, time::Duration};

    use gpui::{Modifiers, Render, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext, point};

    use super::*;

    /// Entries 100 px high (the last one `last`) in a 400x600 pane, at 13 px a rem so CSS px are px.
    struct Thread { state: Entity<ConversationState>, last: Rc<Cell<f32>>, drawn: Rc<Cell<usize>> }

    impl Render for Thread {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (last, drawn, state) = (self.last.clone(), self.drawn.clone(), self.state.clone());
            div().size_full().flex().flex_col().child(Conversation::new("thread", &self.state, move |ix, _, _, cx| {
                drawn.set(drawn.get() + 1);
                let height = if ix + 1 == state.read(cx).count() { last.get() } else { 100. };
                div().h(u(height)).into_any_element()
            }))
        }
    }

    struct Rig<'a> { state: Entity<ConversationState>, last: Rc<Cell<f32>>, drawn: Rc<Cell<usize>>, cx: &'a mut VisualTestContext }

    fn rig(cx: &mut TestAppContext, count: usize, reduce_motion: bool) -> Rig<'_> {
        cx.update(|cx| { gpui_base::init(cx); cx.set_reduce_motion(reduce_motion); });
        let (last, drawn) = (Rc::new(Cell::new(100.)), Rc::new(Cell::new(0)));
        let (l, d) = (last.clone(), drawn.clone());
        let (view, cx) = cx.add_window_view(move |window, cx| {
            window.set_rem_size(px(13.));
            let state = cx.new(ConversationState::new);
            state.update(cx, |s, cx| s.reset(count, cx));
            Thread { state, last: l, drawn: d }
        });
        cx.simulate_resize(gpui::size(px(400.), px(600.)));
        let state = view.read_with(cx, |v, _| v.state.clone());
        let mut rig = Rig { state, last, drawn, cx };
        rig.settle(3);
        rig
    }

    impl Rig<'_> {
        fn settle(&mut self, frames: usize) {
            for _ in 0..frames {
                self.cx.executor().advance_clock(Duration::from_millis(16));
                self.cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(cx) });
            }
        }
        /// Positive scrolls up, toward older entries.
        fn wheel(&mut self, dy: f32) {
            self.cx.simulate_event(ScrollWheelEvent { position: point(px(200.), px(300.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(dy))), ..Default::default() });
            self.settle(3);
        }
        fn distance(&mut self) -> Option<f32> { self.state.read_with(self.cx, |s, _| s.distance().map(f32::from)) }
        fn top(&mut self) -> (usize, Pixels) {
            self.state.read_with(self.cx, |s, _| (s.list.logical_scroll_top().item_ix, s.list.logical_scroll_top().offset_in_item))
        }
        fn at_bottom(&mut self) -> bool { self.state.read_with(self.cx, |s, _| s.is_at_bottom()) }
        fn push(&mut self) {
            self.state.update(self.cx, |s, cx| s.push(cx));
            self.settle(3);
        }
    }

    #[gpui::test]
    fn opens_at_the_bottom_and_follows_new_and_growing_entries(cx: &mut TestAppContext) {
        let mut rig = rig(cx, 20, true);
        assert_eq!((rig.distance(), rig.at_bottom()), (Some(0.), true));
        rig.push();
        assert_eq!(rig.distance(), Some(0.));
        rig.last.set(400.);
        rig.settle(3);
        assert_eq!((rig.distance(), rig.at_bottom()), (Some(0.), true));
    }

    #[gpui::test]
    fn scrolling_up_unpins_and_growth_leaves_the_reader_alone(cx: &mut TestAppContext) {
        let mut rig = rig(cx, 20, true);
        rig.wheel(200.);
        assert!(!rig.at_bottom());
        let reading = rig.top();
        rig.last.set(500.);
        rig.settle(3);
        rig.push();
        assert_eq!(rig.top(), reading);
        assert!(!rig.at_bottom());
    }

    #[gpui::test]
    fn a_small_scroll_up_shows_no_button_but_still_unpins(cx: &mut TestAppContext) {
        let mut rig = rig(cx, 20, true);
        rig.wheel(40.);
        assert!(rig.at_bottom());
        let reading = rig.top();
        rig.push();
        assert_eq!(rig.top(), reading);
    }

    #[gpui::test]
    fn scrolling_back_near_the_bottom_pins_again(cx: &mut TestAppContext) {
        let mut rig = rig(cx, 20, true);
        rig.wheel(300.);
        rig.wheel(-250.);
        assert!(rig.at_bottom());
        assert_eq!(rig.distance(), Some(0.), "within 70 px the thread sticks again");
        rig.push();
        assert_eq!(rig.distance(), Some(0.));
    }

    #[gpui::test]
    fn the_button_scrolls_down_smoothly(cx: &mut TestAppContext) {
        let mut rig = rig(cx, 20, false);
        rig.settle(80);
        rig.wheel(600.);
        let before = rig.distance().unwrap();
        // The round button: centered, 16 px off the bottom, 36 px.
        rig.cx.simulate_click(point(px(200.), px(600. - 34.)), Modifiers::default());
        rig.settle(3);
        let mid = rig.distance().unwrap();
        assert!(mid > 0. && mid < before, "{mid} of {before}");
        rig.settle(120);
        assert_eq!((rig.distance().map(|d| d < 1.), rig.at_bottom()), (Some(true), true));
    }

    #[gpui::test]
    fn nothing_moves_under_a_pressed_pointer(cx: &mut TestAppContext) {
        let mut rig = rig(cx, 20, true);
        rig.cx.simulate_mouse_down(point(px(200.), px(100.)), MouseButton::Left, Modifiers::default());
        let reading = rig.top();
        rig.push();
        assert_eq!(rig.top(), reading);
        rig.cx.simulate_mouse_up(point(px(200.), px(100.)), MouseButton::Left, Modifiers::default());
        rig.settle(3);
        assert_eq!(rig.distance(), Some(0.));
    }

    #[gpui::test]
    fn a_long_thread_only_draws_what_is_near(cx: &mut TestAppContext) {
        let mut rig = rig(cx, 5000, true);
        rig.drawn.set(0);
        rig.settle(1);
        assert!(rig.drawn.get() < 30, "drew {}", rig.drawn.get());
        rig.wheel(100_000.);
        rig.state.update(rig.cx, |s, cx| s.scroll_to_bottom(cx));
        rig.cx.update(|_, cx| cx.set_reduce_motion(false));
        rig.settle(200);
        assert_eq!(rig.distance().map(|d| d < 1.), Some(true));
    }
}
