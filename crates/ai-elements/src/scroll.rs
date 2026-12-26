//! A scroll area that fades out at an edge with more behind it.

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Hsla, IntoElement, Pixels, RenderOnce, ScrollHandle, StyleRefinement, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px, size,
};

use crate::u;

/// The deepest fade; nearer an end it is as deep as what is left to scroll.
pub(crate) const FADE: f32 = 24.;

/// Fades the top `top` and bottom `bottom` px of `bounds` into `background`. A zero height paints
/// nothing. For a scroller that cannot be a [`ScrollFade`], such as a virtual list.
pub(crate) fn paint_fades(window: &mut Window, bounds: Bounds<Pixels>, background: Hsla, [top, bottom]: [Pixels; 2]) {
    let mut fade = |y: Pixels, height: Pixels, angle: f32| if height > px(0.) {
        let at = Bounds::new(point(bounds.left(), y), size(bounds.size.width, height));
        window.paint_quad(fill(at, linear_gradient(angle, linear_color_stop(background.opacity(0.), 0.), linear_color_stop(background, 1.))));
    };
    fade(bounds.top(), top, 0.);
    fade(bounds.bottom() - bottom, bottom, 180.);
}

/// Give it a size (`flex_1().min_h_0()`, a height). `background` is the opaque color behind it.
#[derive(IntoElement)]
pub struct ScrollFade { id: ElementId, background: Hsla, handle: Option<ScrollHandle>, style: StyleRefinement, children: Vec<AnyElement> }

impl ScrollFade {
    pub fn new(id: impl Into<ElementId>, background: Hsla) -> Self {
        Self { id: id.into(), background, handle: None, style: StyleRefinement::default(), children: vec![] }
    }
    /// Scrolls with a handle the caller keeps, to scroll to an item.
    pub fn handle(mut self, handle: &ScrollHandle) -> Self { self.handle = Some(handle.clone()); self }
}

impl ParentElement for ScrollFade {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}
impl Styled for ScrollFade {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// How deep the top and bottom fades are, `scrolled` of `max` px down.
pub(crate) fn fades(scrolled: Pixels, max: Pixels, deepest: Pixels) -> [Pixels; 2] {
    [scrolled, max - scrolled].map(|left| left.clamp(px(0.), deepest))
}

impl RenderOnce for ScrollFade {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = self.handle.unwrap_or_else(|| window.use_keyed_state((self.id.clone(), "scroll"), cx, |_, _| ScrollHandle::new()).read(cx).clone());
        let (background, scrolled) = (self.background, handle.clone());
        let mut root = div().relative().flex().flex_col().overflow_hidden();
        root.style().refine(&self.style);
        let shown = handle.clone();
        root.child(div().id(self.id).flex().flex_col().flex_1().min_h_0().overflow_y_scroll().track_scroll(&handle).children(self.children))
            // Painted after what it scrolls, so what asked to be shown this frame has asked by now.
            .child(canvas(move |_, window, _| {
                let Some(wanted) = window.take_autoscroll() else { return };
                let (view, mut at) = (shown.bounds(), shown.offset());
                let room = u(FADE).to_pixels(window.rem_size());
                if wanted.top() < view.top() + room { at.y += view.top() + room - wanted.top(); }
                else if wanted.bottom() > view.bottom() - room { at.y -= wanted.bottom() - view.bottom() + room; }
                else { return }
                at.y = at.y.clamp(-shown.max_offset().y, px(0.));
                shown.set_offset(at);
                window.on_next_frame(|window, _| window.refresh());
            }, |_, _, _, _| {}).absolute().size_0())
            .child(edge_fades(background, move |_| (-scrolled.offset().y, scrolled.max_offset().y)))
    }
}

/// Wraps a control so the [`ScrollFade`] around it scrolls to it when the keyboard reaches it.
/// It asks once, as focus arrives, so scrolling away afterwards stays put.
pub fn reveal_focus(id: impl Into<ElementId>, child: impl IntoElement, window: &mut Window, cx: &mut App) -> Div {
    let state = window.use_keyed_state(id.into(), cx, |_, cx| (cx.focus_handle(), false));
    let handle = state.read(cx).0.clone();
    div().track_focus(&handle).child(child).child(canvas(move |bounds, window, cx| {
        let focused = handle.contains_focused(window, cx);
        if state.read(cx).1 == focused { return; }
        state.update(cx, |s, _| s.1 = focused);
        if focused && window.last_input_was_keyboard() { window.request_autoscroll(bounds); }
    }, |_, _, _, _| {}).absolute().size_full().top_0().left_0()).relative()
}

/// Fades the edges of something that scrolls itself, laid over it: `at` answers how far down it
/// is scrolled and how far it can be.
pub fn edge_fades(background: Hsla, at: impl FnOnce(&App) -> (Pixels, Pixels) + 'static) -> impl IntoElement {
    canvas(|_, _, _| {}, move |bounds, _, window, cx| {
        let (scrolled, max) = at(cx);
        paint_fades(window, bounds, background, fades(scrolled, max, u(FADE).to_pixels(window.rem_size())));
    }).absolute().inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn tabbing_past_the_edge_scrolls_the_control_into_view(cx: &mut gpui::TestAppContext) {
        let handle = ScrollHandle::new();
        let scrolled = handle.clone();
        let cx = crate::testing::open(cx, move |window, cx| {
            let rows: Vec<_> = (0..20).map(|i| reveal_focus(("row", i as usize), crate::ListRow::new(("item", i as usize), "row"), window, cx)).collect();
            ScrollFade::new("list", gpui::black()).handle(&handle).h(px(120.)).w(px(200.)).children(rows)
        });
        for _ in 0..12 {
            cx.simulate_keystrokes("f19");
            crate::testing::tab(cx);
            crate::testing::draw(cx);
        }
        assert!(scrolled.offset().y < px(-100.), "{:?}", scrolled.offset());
    }

    #[test]
    fn an_edge_fades_only_while_something_is_behind_it() {
        assert_eq!(fades(px(0.), px(0.), px(24.)), [px(0.), px(0.)], "all of it shows");
        assert_eq!(fades(px(0.), px(300.), px(24.)), [px(0.), px(24.)]);
        assert_eq!(fades(px(290.), px(300.), px(24.)), [px(24.), px(10.)]);
        assert_eq!(fades(px(-8.), px(300.), px(24.)), [px(0.), px(24.)], "rubber banding past the top");
    }
}
