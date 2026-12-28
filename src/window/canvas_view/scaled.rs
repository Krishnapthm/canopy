//! `ScaledPane`: draws one pane subtree at its scale, so the whole pane (header, pills, text)
//! zooms with the canvas as one picture. GPUI has no subtree transform; like Zed's
//! `WithRemSize`, this re-renders the subtree at a different rem size instead.
//!
//! Inside a pane the rem is the UI font size times the pane's scale (`canophy::Layout`), and
//! chrome is written in `wpx(n)`: `n` px at 100%, `n * scale` px in a pane. Outside a pane the
//! window rem is the UI font size, so `wpx(n)` is exactly `n` px there and shared components can
//! use it too. Lengths written in px stay screen-fixed: overlay chrome (frame, resize grips).
use gpui::{AnyElement, App, Bounds, ContentMask, Context, Element, ElementId, EntityId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, ParentElement, PaintIndex, Pixels, PrepaintStateIndex, Rems, Render, SharedString, Styled, Transformation, Window, div, percentage, px, rems, svg};
use std::time::Duration;

/// `n` world px of pane chrome (see the module docs).
pub(in crate::window) fn wpx(n: f32) -> Rems { rems(n / crate::settings::ui_font_size()) }

pub(in crate::window) struct ScaledPane {
    rem: Pixels,
    child: AnyElement,
    replay: Option<Replay>,
}

/// What lets a pane replay last frame's prepaint and paint (GPUI's `reuse_prepaint` and
/// `reuse_paint`, the same mechanism a cached view uses) instead of drawing again.
pub(in crate::window) struct Replay {
    /// The pane's id: names its saved frame.
    pub id: SharedString,
    /// Counts the window's own changes (`AppWindow::pane_rev`): while it holds, the pane's
    /// elements are what they were. A terminal changing does not touch it.
    pub rev: u64,
    /// The views inside the pane (its terminal, its working spinner): when one changed, the
    /// pane draws again.
    pub watch: Vec<EntityId>,
}

/// A pane's last drawn frame and what it was drawn from.
#[derive(Default)]
struct Saved {
    rev: Option<u64>,
    /// `Window::frames_drawn` when the ranges were recorded: they replay in the next frame only.
    frame: u64,
    bounds: Bounds<Pixels>,
    mask: Option<ContentMask<Pixels>>,
    rem: Pixels,
    prepaint: std::ops::Range<PrepaintStateIndex>,
    paint: std::ops::Range<PaintIndex>,
    /// This frame's prepaint replayed, so its paint replays too.
    replayed: bool,
}

impl ScaledPane {
    /// `child` drawn at `scale` (the pane's `canophy::Layout::scale`).
    pub(in crate::window) fn new(scale: f32, child: impl IntoElement) -> Self {
        Self { rem: px(crate::settings::ui_font_size() * scale), child: child.into_any_element(), replay: None }
    }

    /// Replays the pane's last frame while nothing it shows changed (see [`Replay`]).
    pub(in crate::window) fn replay(mut self, replay: Option<Replay>) -> Self {
        self.replay = replay;
        self
    }
}

impl IntoElement for ScaledPane {
    type Element = Self;
    fn into_element(self) -> Self { self }
}

impl Element for ScaledPane {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { self.replay.as_ref().map(|r| ElementId::Name(r.id.clone())) }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (window.with_rem_size(Some(self.rem), |window| self.child.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        let (Some(replay), Some(id)) = (&self.replay, id) else {
            window.with_rem_size(Some(self.rem), |window| { self.child.prepaint(window, cx); });
            return;
        };
        let (rem, mask) = (self.rem, window.content_mask());
        let child = &mut self.child;
        window.with_element_state::<Saved, _>(id, |saved, window| {
            let mut saved = saved.unwrap_or_default();
            saved.replayed = saved.rev == Some(replay.rev) && saved.frame + 1 == window.frames_drawn() && saved.bounds == bounds && saved.mask.as_ref() == Some(&mask) && saved.rem == rem
                && !window.is_refreshing() && !replay.watch.iter().any(|view| window.view_is_dirty(*view));
            let start = window.prepaint_index();
            if saved.replayed {
                window.reuse_prepaint(saved.prepaint.clone());
            } else {
                window.with_rem_size(Some(rem), |window| { child.prepaint(window, cx); });
            }
            saved.prepaint = start..window.prepaint_index();
            (saved.rev, saved.frame, saved.bounds, saved.mask, saved.rem) = (Some(replay.rev), window.frames_drawn(), bounds, Some(mask), rem);
            ((), saved)
        });
    }

    fn paint(&mut self, id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        let Some(id) = id.filter(|_| self.replay.is_some()) else {
            crate::bench::PANE_PAINTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            window.with_rem_size(Some(self.rem), |window| self.child.paint(window, cx));
            return;
        };
        let (rem, child) = (self.rem, &mut self.child);
        window.with_element_state::<Saved, _>(id, |saved, window| {
            let mut saved = saved.unwrap();
            let start = window.paint_index();
            if saved.replayed {
                window.reuse_paint(saved.paint.clone());
            } else {
                crate::bench::PANE_PAINTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                window.with_rem_size(Some(rem), |window| child.paint(window, cx));
            }
            saved.paint = start..window.paint_index();
            ((), saved)
        });
    }
}

/// The spinner in a working agent's header: one view that every such header shows, so a step
/// redraws those headers alone, all in one frame. Animated in the window's own view, each step
/// would count as a change of the window and paint every pane.
#[derive(Default)]
pub(in crate::window) struct Spinner { step: u8, waiting: bool }

impl Spinner {
    /// Steps in a turn, 100 ms each like the mods' spinners.
    const TURN: u8 = 9;
}

impl Render for Spinner {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The timer runs only while a header draws the spinner.
        if !self.waiting && !cx.reduce_motion() {
            self.waiting = true;
            cx.spawn(async move |this, cx| {
                let tick = gpui_shell::until_tick(cx.background_executor().now(), Duration::from_millis(100));
                cx.background_executor().timer(tick).await;
                let _ = this.update(cx, |this, cx| {
                    (this.step, this.waiting) = ((this.step + 1) % Self::TURN, false);
                    cx.notify();
                });
            }).detach();
        }
        svg().path("mods/workspace-chrome/spinner.svg").size(wpx(12.)).text_color(window.text_style().color)
            .with_transformation(Transformation::rotate(percentage(f32::from(self.step) / f32::from(Self::TURN))))
    }
}

/// The line under a working pane's number in the floating list: it breathes between a quarter and
/// all of its strength, 1.6 s each way. Its steps land on the spinner's, so the two share frames.
#[derive(Default)]
pub(in crate::window) struct Pulse { step: u8, waiting: bool }

impl Pulse {
    /// Steps each way, 100 ms each.
    const HALF: u8 = 16;
}

impl Render for Pulse {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let still = cx.reduce_motion();
        // The timer runs only while the list draws the line.
        if !self.waiting && !still {
            self.waiting = true;
            cx.spawn(async move |this, cx| {
                let tick = gpui_shell::until_tick(cx.background_executor().now(), Duration::from_millis(100));
                cx.background_executor().timer(tick).await;
                let _ = this.update(cx, |this, cx| {
                    (this.step, this.waiting) = ((this.step + 1) % (2 * Self::HALF), false);
                    cx.notify();
                });
            }).detach();
        }
        let t = f32::from(self.step.min(2 * Self::HALF - self.step)) / f32::from(Self::HALF);
        let strength = if still { 1. } else { 0.25 + 0.75 * t * t * (3. - 2. * t) };
        div().w(ai_elements::u(10.)).h(ai_elements::u(2.)).rounded_full().bg(ai_elements::Tokens::of(cx).foreground.opacity(strength))
    }
}

/// A canvas layer drawn as a picture: `child` (positioned like any pane on the canvas) laid
/// out as usual, then scaled by `scale` about the canvas's top-left and moved by `shift`
/// screen px as it draws (law 8, see `canophy::picture` and `Window::with_picture`). Panes
/// stay in this scope at rest too, so a cached terminal recorded at rest replays under the
/// picture of a later frame.
pub(in crate::window) struct Picture {
    scale: f32,
    shift: gpui::Point<Pixels>,
    layer: AnyElement,
}

impl Picture {
    pub(in crate::window) fn new(scale: f32, [x, y]: [f32; 2], child: impl IntoElement) -> Self {
        // The full-canvas layer gives the picture its origin; it has no handlers, so no hitbox.
        Self { scale, shift: gpui::point(px(x), px(y)), layer: div().absolute().inset_0().child(child).into_any_element() }
    }
}

impl IntoElement for Picture {
    type Element = Self;
    fn into_element(self) -> Self { self }
}

impl Element for Picture {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.layer.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        window.with_picture(bounds.origin, self.scale, self.shift, |window| { self.layer.prepaint(window, cx); });
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        window.with_picture(bounds.origin, self.scale, self.shift, |window| self.layer.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::{ScaledPane, wpx};
    use gpui::{Bounds, Context, Pixels, Render, TestAppContext, Window, div, prelude::*, px};

    /// A pane header built from the real chrome helpers, placed at `scale` like the canvas does.
    struct Pane(f32);
    impl Render for Pane {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let s = self.0;
            let (fg, bg) = (gpui::black(), gpui::white());
            let header = div().debug_selector(|| "header".into()).flex().items_center().w_full().h(wpx(crate::canvas::HEADER)).px(wpx(8.)).gap(wpx(6.))
                .child(div().debug_selector(|| "tab".into()).w(wpx(120.)).h_full().rounded(wpx(8.)).bg(bg))
                .child(super::super::panel_button("close", "icons/x.svg", fg, bg).debug_selector(|| "button".into()))
                .child(div().debug_selector(|| "title".into()).text_size(wpx(13.)).child("Terminal"));
            div().size_full().child(div().absolute().left(px(40. * s)).top(px(40. * s)).w(px(400. * s)).h(px(300. * s)).child(ScaledPane::new(s, header)))
        }
    }

    fn bounds(cx: &mut TestAppContext, scale: f32) -> Vec<Bounds<Pixels>> {
        let (_, cx) = cx.add_window_view(|_, _| Pane(scale));
        cx.run_until_parked();
        ["header", "tab", "button", "title"].map(|s| cx.debug_bounds(s).unwrap_or_else(|| panic!("{s} not drawn"))).to_vec()
    }

    /// Law 1, zoom is a picture: every part of a pane at 50% is its 100% bounds halved.
    #[gpui::test]
    fn pane_chrome_at_half_zoom_is_the_full_size_picture_halved(cx: &mut TestAppContext) {
        let (full, half) = (bounds(cx, 1.), bounds(cx, 0.5));
        for (f, h) in full.iter().zip(&half) {
            let want = [f.origin.x * 0.5, f.origin.y * 0.5, f.size.width * 0.5, f.size.height * 0.5];
            let got = [h.origin.x, h.origin.y, h.size.width, h.size.height];
            for (w, g) in want.iter().zip(got) {
                assert!((f32::from(*w) - f32::from(g)).abs() <= 1., "full {f:?} half {h:?}");
            }
        }
    }
}

/// GPUI's view cache (vendored patch): what a fading parent holds is drawn again as it fades. A card
/// that opened under the pointer stayed empty, because its content was replayed from the clear frame.
#[cfg(test)]
mod fade_tests {
    use gpui::{AnyView, AppContext, Context, Entity, Render, StyleRefinement, TestAppContext, Window, div, prelude::*, px};

    struct Content;
    impl Render for Content {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement { div().size_full().bg(gpui::red()) }
    }
    struct Card(f32, Entity<Content>);
    impl Render for Card {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size(px(100.)).opacity(self.0).child(AnyView::from(self.1.clone()).cached(StyleRefinement::default().size_full()))
        }
    }

    #[gpui::test]
    fn cached_content_fades_in_with_its_parent(cx: &mut TestAppContext) {
        let (card, cx) = cx.add_window_view(|_, cx| Card(0., cx.new(|_| Content)));
        cx.run_until_parked();
        card.update(cx, |card, cx| { card.0 = 1.; cx.notify(); });
        cx.run_until_parked();
        let shown = cx.update(|window, _| window.painted_quads().iter().any(|quad| quad.background == gpui::red().into()));
        assert!(shown, "still as clear as when it was first drawn");
    }
}

/// GPUI's picture map (`Scene::picture`, vendored patch): a replayed cached view draws under
/// the picture current at replay, so an idle terminal follows a zoom it was not redrawn for.
#[cfg(test)]
mod picture_tests {
    use gpui::{Bounds, ContentMask, Picture, Quad, Scene, ScaledPixels, Size, point};

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<ScaledPixels> {
        Bounds { origin: point(ScaledPixels(x), ScaledPixels(y)), size: Size { width: ScaledPixels(w), height: ScaledPixels(h) } }
    }

    #[test]
    fn a_replay_draws_under_the_current_picture() {
        let quad = Quad { bounds: rect(100., 100., 40., 20.), content_mask: ContentMask { bounds: rect(0., 0., 1000., 1000.) }, ..Default::default() };
        let mut first = Scene::default();
        first.picture = Some(Picture { scale: 0.5, offset: point(ScaledPixels(10.), ScaledPixels(0.)) });
        first.insert_primitive(quad);
        assert_eq!(first.quads[0].bounds, rect(60., 50., 20., 10.));

        let mut next = Scene::default();
        next.picture = Some(Picture { scale: 2., offset: point(ScaledPixels(0.), ScaledPixels(0.)) });
        next.replay(0..first.len(), &first);
        assert_eq!(next.quads[0].bounds, rect(200., 200., 80., 40.));
    }

    #[test]
    fn nested_pictures_compose() {
        let inner = Picture { scale: 2., offset: point(ScaledPixels(5.), ScaledPixels(0.)) };
        let outer = Picture { scale: 0.5, offset: point(ScaledPixels(0.), ScaledPixels(10.)) };
        let p = point(ScaledPixels(3.), ScaledPixels(4.));
        assert_eq!(inner.then(outer).point(p), outer.point(inner.point(p)));
    }
}
