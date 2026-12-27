//! A side panel that collapses, and the edge that resizes it.

use std::{ops::RangeInclusive, time::Duration};

use gpui::{
    AnyElement, App, CursorStyle, DispatchPhase, ElementId, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, RenderOnce, SharedString, Window,
    canvas, div, prelude::*, px,
};
use gpui_base::{Easing, Transition, transition};

use crate::{Tokens, u};

/// How panels move: 220 ms, cubic-bezier(.32, .72, 0, 1).
pub fn panel_transition() -> Transition {
    Transition::new(Duration::from_millis(220)).easing(Easing::cubic_bezier(0.32, 0.72, 0., 1.).unwrap_or(Easing::Linear))
}

/// The side of its neighbour a panel stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Left, Right }

type OnResize = Box<dyn Fn(f32, &mut Window, &mut App)>;

/// The edge of a panel. Panels that touch share a 1 px line here; panels with a gap show a short
/// handle under the pointer. It fills the height it is given and takes no more width than the line.
#[derive(IntoElement)]
pub struct Resizer { id: SharedString, side: Side, width: f32, range: RangeInclusive<f32>, on_resize: Option<OnResize> }

impl Resizer {
    /// For a panel on `side`, `width` window px wide now.
    pub fn new(id: impl Into<SharedString>, side: Side, width: f32, range: RangeInclusive<f32>) -> Self {
        Self { id: id.into(), side, width, range, on_resize: None }
    }
    /// The width the drag asks for, in window px and inside the range.
    pub fn on_resize(mut self, f: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self { self.on_resize = Some(Box::new(f)); self }
}

fn resized(side: Side, width: f32, moved: f32, range: &RangeInclusive<f32>) -> f32 {
    let width = match side { Side::Left => width + moved, Side::Right => width - moved };
    width.max(*range.start()).min(range.end().max(*range.start()))
}

impl RenderOnce for Resizer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        // Where the press was, and how wide the panel was then.
        let drag = window.use_keyed_state((ElementId::from(self.id.clone()), "drag"), cx, |_, _| None::<(f32, f32)>);
        let held = *drag.read(cx);
        let flush = t.surfaces.panel.gap == 0.;
        let lit = t.foreground.alpha(if flush { 0.3 } else { 0.35 });
        let (group, selector, press) = (self.id.clone(), self.id.clone(), drag.clone());
        let (side, width, range, on_resize) = (self.side, self.width, self.range, self.on_resize);
        div().relative().flex_none().h_full().w(px(if flush { 1. } else { 0. })).when(flush, |d| d.bg(if held.is_some() { lit } else { t.border }))
            .child(div().id(self.id.clone()).group(group.clone()).debug_selector(move || selector.to_string()).absolute().top_0().bottom_0().left(px(-4.)).w(px(9.))
                .occlude().cursor(CursorStyle::ResizeLeftRight).flex().items_center().justify_center()
                .child(div().map(|d| if flush { d.w(px(1.)).h_full() } else { d.w(u(2.)).h(u(48.)).rounded_full() })
                    .when(held.is_some(), |d| d.bg(lit)).group_hover(group, move |d| d.bg(lit)))
                .on_mouse_down(MouseButton::Left, move |e, _, cx| {
                    press.update(cx, |drag, cx| { *drag = Some((e.position.x.into(), width)); cx.notify(); });
                    cx.stop_propagation();
                }))
            // The whole window follows the drag, ahead of whatever the pointer crosses.
            .when_some(held, |d, (from, was)| d.child(canvas(|_, _, _| {}, move |_, _, window, _| {
                window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
                let done = drag.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture { return; }
                    cx.stop_propagation();
                    // Let go outside the window: no button is down, and no mouse-up came.
                    if e.pressed_button != Some(MouseButton::Left) { return drag.update(cx, |drag, cx| { *drag = None; cx.notify(); }); }
                    if let Some(f) = &on_resize { f(resized(side, was, f32::from(e.position.x) - from, &range), window, cx); }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| if phase == DispatchPhase::Capture {
                    cx.stop_propagation();
                    done.update(cx, |drag, cx| { *drag = None; cx.notify(); });
                });
            }).absolute().size_0()))
    }
}

/// A panel `width` window px wide that slides shut toward its side. Its content keeps its width
/// while it moves, so nothing inside wraps again.
#[derive(IntoElement)]
pub struct Panel { id: ElementId, side: Side, width: f32, open: bool, children: Vec<AnyElement> }

impl Panel {
    pub fn new(id: impl Into<ElementId>, side: Side, width: f32, open: bool) -> Self { Self { id: id.into(), side, width, open, children: vec![] } }
}

impl ParentElement for Panel {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

impl RenderOnce for Panel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Only opening and closing move: a drag must stay under the pointer.
        let shown = transition((self.id.clone(), "open"), if self.open { 1.0f32 } else { 0. }, panel_transition(), window, cx);
        let content = div().absolute().top_0().bottom_0().w(px(self.width)).flex().flex_col();
        div().id(self.id).relative().flex_none().h_full().overflow_hidden().w(px(self.width * shown))
            // Shut, its content is not built at all.
            .when(shown > 0., |d| d.child(match self.side { Side::Left => content.right_0(), Side::Right => content.left_0() }.children(self.children)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{draw, open};
    use gpui::{Modifiers, TestAppContext, point};
    use std::{cell::Cell, rc::Rc};

    #[gpui::test]
    fn dragging_the_edge_resizes_within_the_range_and_ends_on_release(cx: &mut TestAppContext) {
        let width = Rc::new(Cell::new(256f32));
        let (shown, now) = (width.clone(), width.clone());
        let cx = open(cx, move |_, _| {
            let set = shown.clone();
            div().size_full().flex().child(Panel::new("files", Side::Left, shown.get(), true).child("files"))
                .child(Resizer::new("edge", Side::Left, shown.get(), 200. ..=620.).on_resize(move |w, window, _| { set.set(w); window.refresh(); }))
        });
        let none = Modifiers::default();
        let edge = cx.debug_bounds("edge").unwrap().center();
        cx.simulate_mouse_down(edge, MouseButton::Left, none);
        for (x, expected) in [(300., 300.), (40., 200.), (900., 620.), (320., 320.)] {
            draw(cx);
            cx.simulate_mouse_move(point(px(x + 0.5), px(40.)), MouseButton::Left, none);
            assert_eq!(now.get().round(), expected);
        }
        cx.simulate_mouse_up(point(px(320.), px(40.)), MouseButton::Left, none);
        draw(cx);
        cx.simulate_mouse_move(point(px(500.), px(40.)), None, none);
        assert_eq!(now.get().round(), 320.);
        assert_eq!(resized(Side::Right, 356., -44., &(320. ..=900.)), 400., "a right panel grows to the left");
    }
}
