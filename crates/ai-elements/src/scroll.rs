//! A scroll area that fades out at an edge with more behind it.

use gpui::{
    AnyElement, App, Bounds, ElementId, Hsla, IntoElement, Pixels, RenderOnce, ScrollHandle, StyleRefinement, Window, canvas, div, fill,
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
        root.child(div().id(self.id).flex().flex_col().flex_1().min_h_0().overflow_y_scroll().track_scroll(&handle).children(self.children))
            .child(edge_fades(background, move |_| (-scrolled.offset().y, scrolled.max_offset().y)))
    }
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
    use super::fades;
    use gpui::px;

    #[test]
    fn an_edge_fades_only_while_something_is_behind_it() {
        assert_eq!(fades(px(0.), px(0.), px(24.)), [px(0.), px(0.)], "all of it shows");
        assert_eq!(fades(px(0.), px(300.), px(24.)), [px(0.), px(24.)]);
        assert_eq!(fades(px(290.), px(300.), px(24.)), [px(24.), px(10.)]);
        assert_eq!(fades(px(-8.), px(300.), px(24.)), [px(0.), px(24.)], "rubber banding past the top");
    }
}
