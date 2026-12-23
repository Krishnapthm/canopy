//! AI Elements' `Reasoning`: the model's thinking, open while it streams, folded away a second
//! after, labelled with how long it took.

use std::{rc::Rc, time::{Duration, Instant}};

use gpui::{AnyElement, App, ElementId, IntoElement, RenderOnce, Task, Window, div, prelude::*};

use crate::collapsible::{OnToggle, disclosure, line_trigger, reveal};
use crate::{Tokens, u};

/// `AUTO_CLOSE_DELAY`.
const AUTO_CLOSE: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Timing {
    started: Option<Instant>,
    seconds: Option<u64>,
    has_streamed: bool,
    auto_closed: bool,
    asked_open: bool,
    closing: Option<Task<()>>,
}

/// Give it the thinking's markdown as children (paragraphs 16 px apart) and, for "Thinking...",
/// a shimmer through [`Reasoning::thinking`]. The duration and the open state live as long as the
/// element is drawn every frame; pass `duration` and `open` to keep them longer.
#[derive(IntoElement)]
pub struct Reasoning {
    id: ElementId,
    streaming: bool,
    open: Option<bool>,
    default_open: Option<bool>,
    duration: Option<u64>,
    on_toggle: Option<OnToggle>,
    thinking: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl Reasoning {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), streaming: false, open: None, default_open: None, duration: None, on_toggle: None, thinking: None, children: vec![] }
    }
    pub fn streaming(mut self, streaming: bool) -> Self { self.streaming = streaming; self }
    /// Controlled: the owner holds the state, and `on_toggle` hears the automatic changes too.
    pub fn open(mut self, open: bool) -> Self { self.open = Some(open); self }
    /// How it starts; `false` also keeps streaming from opening it.
    pub fn default_open(mut self, open: bool) -> Self { self.default_open = Some(open); self }
    /// Seconds thought, instead of the time measured here.
    pub fn duration(mut self, seconds: u64) -> Self { self.duration = Some(seconds); self }
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self { self.on_toggle = Some(Rc::new(f)); self }
    /// What says "Thinking..." while it streams.
    pub fn thinking(mut self, element: impl IntoElement) -> Self { self.thinking = Some(element.into_any_element()); self }
}

impl ParentElement for Reasoning {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

impl RenderOnce for Reasoning {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let streaming = self.streaming;
        let (open, set) = disclosure(&self.id, self.open, self.default_open.unwrap_or(streaming), self.on_toggle, window, cx);
        let timing = window.use_keyed_state((self.id.clone(), "timing"), cx, |_, _| Timing::default());
        let now = cx.background_executor().now();
        let opens = streaming && !open && self.default_open != Some(false);
        let closer = set.clone();
        // Ask once per change, so an owner who refuses is not asked again every frame.
        let ask = opens && !timing.read(cx).asked_open;
        timing.update(cx, |s, cx| {
            s.asked_open = opens;
            if streaming {
                s.has_streamed = true;
                s.started.get_or_insert(now);
            } else if let Some(started) = s.started.take() {
                s.seconds = Some(now.duration_since(started).as_millis().div_ceil(1000) as u64);
            }
            // Once, and only after it streamed; closing it by hand first calls the timer off.
            if !(s.has_streamed && !streaming && open && !s.auto_closed) {
                s.closing = None;
            } else if s.closing.is_none() {
                s.closing = Some(cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(AUTO_CLOSE).await;
                    let _ = this.update_in(cx, |s, window, cx| {
                        s.auto_closed = true;
                        s.closing = None;
                        closer(false, window, cx);
                        cx.notify();
                    });
                }));
            }
        });
        if ask {
            // Changing the owner's state has to wait until the frame is drawn.
            let set = set.clone();
            window.defer(cx, move |window, cx| set(true, window, cx));
        }
        let seconds = self.duration.or(timing.read(cx).seconds);
        let (label, name): (AnyElement, String) = if streaming || seconds == Some(0) {
            (self.thinking.unwrap_or_else(|| div().child("Thinking...").into_any_element()), "Thinking".into())
        } else {
            let text = seconds.map_or_else(|| "Thought for a few seconds".to_owned(), |n| format!("Thought for {n} seconds"));
            (div().child(text.clone()).into_any_element(), text)
        };
        let trigger = line_trigger(&self.id, "brain", label, name.into(), open, set, window, cx);
        let content = div().pt(u(16.)).flex().flex_col().gap(u(16.)).text_size(u(14.)).line_height(u(20.))
            .text_color(t.muted_foreground).children(self.children);
        div().id(self.id.clone()).w_full().min_w_0().mb(u(16.)).flex().flex_col().child(trigger).children(reveal(&self.id, open, content, window, cx))
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::{Cell, RefCell}, rc::Rc};

    use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px};

    use super::*;
    use crate::testing::{draw, open};

    type Log = Rc<RefCell<Vec<bool>>>;

    fn harness(cx: &mut TestAppContext, default_open: Option<bool>) -> (&mut VisualTestContext, Rc<Cell<bool>>, Log) {
        let (streaming, log) = (Rc::new(Cell::new(true)), Log::default());
        let (s, l) = (streaming.clone(), log.clone());
        let cx = open(cx, move |_, _| {
            let l = l.clone();
            Reasoning::new("r").streaming(s.get()).on_toggle(move |o, _, _| l.borrow_mut().push(o))
                .when_some(default_open, |r, o| r.default_open(o))
                .child(div().debug_selector(|| "content".into()).h(px(10.)))
        });
        (cx, streaming, log)
    }

    fn later(cx: &mut VisualTestContext, ms: u64) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        draw(cx);
    }

    fn shown(cx: &mut VisualTestContext) -> bool { cx.debug_bounds("content").is_some() }

    #[gpui::test]
    fn open_while_streaming_then_folds_a_second_after(cx: &mut TestAppContext) {
        let (cx, streaming, log) = harness(cx, None);
        assert!(shown(cx));
        later(cx, 3200);
        streaming.set(false);
        draw(cx);
        later(cx, 900);
        assert!(shown(cx));
        later(cx, 200);
        draw(cx);
        assert!(!shown(cx));
        assert_eq!(*log.borrow(), [false]);
        // Only once: opened by hand, it stays.
        cx.simulate_click(point(px(20.), px(8.)), Modifiers::default());
        draw(cx);
        later(cx, 5000);
        assert!(shown(cx));
    }

    #[gpui::test]
    fn closing_by_hand_calls_the_timer_off(cx: &mut TestAppContext) {
        let (cx, streaming, log) = harness(cx, None);
        streaming.set(false);
        draw(cx);
        cx.simulate_click(point(px(20.), px(8.)), Modifiers::default());
        draw(cx);
        later(cx, 2000);
        assert!(!shown(cx));
        assert_eq!(*log.borrow(), [false]);
    }

    #[gpui::test]
    fn default_closed_stays_closed_while_streaming(cx: &mut TestAppContext) {
        let (cx, _, log) = harness(cx, Some(false));
        draw(cx);
        assert!(!shown(cx));
        assert!(log.borrow().is_empty());
    }

    #[gpui::test]
    fn an_owner_who_refuses_is_asked_once(cx: &mut TestAppContext) {
        let log = Log::default();
        let l = log.clone();
        let cx = open(cx, move |_, _| {
            let l = l.clone();
            Reasoning::new("r").streaming(true).open(false).on_toggle(move |o, _, _| l.borrow_mut().push(o))
        });
        for _ in 0..3 { draw(cx); }
        assert_eq!(*log.borrow(), [true]);
    }
}
