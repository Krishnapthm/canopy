//! `Shimmer`: muted text with a band of the background color sweeping across it.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ContentMask, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, Pixels,
    SharedString, Style, TextAlign, TextRun, TruncateFrom, Window, point, px, relative, size,
};

use crate::Tokens;

/// Text that shimmers while something is under way, in the text style around it. It asks for frames
/// only while painted, and holds still under reduce motion.
pub struct Shimmer { id: ElementId, text: SharedString, duration: Duration }

impl Shimmer {
    pub fn new(text: impl Into<SharedString>) -> Self {
        let text = text.into();
        Self { id: ElementId::Name(text.clone()), text, duration: Duration::from_secs(2) }
    }
    /// Tells apart two shimmers with the same text.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self { self.id = id.into(); self }
    /// Seconds per sweep; 2 unless set.
    pub fn duration(mut self, seconds: f32) -> Self { self.duration = Duration::from_secs_f32(seconds.max(0.1)); self }
}

/// The band's center, in text widths, `t` of the way through a sweep: the original slides a 250%
/// wide gradient from `100%` to `0%`, which carries its middle from a quarter width before the text
/// to a quarter after it.
fn center(t: f32) -> f32 { -0.25 + 1.5 * t }

/// How much of the highlight shows `distance` from the center, fading out over `spread`.
fn strength(distance: f32, spread: f32) -> f32 { (1. - distance.abs() / spread.max(f32::EPSILON)).max(0.) }

impl IntoElement for Shimmer {
    type Element = Self;
    fn into_element(self) -> Self { self }
}

impl Element for Shimmer {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { Some(self.id.clone()) }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let style = window.text_style();
        let size_px = style.font_size.to_pixels(window.rem_size());
        let run = style.to_run(self.text.len());
        let width = window.text_system().shape_line(self.text.clone(), size_px, &[run], None).width;
        let layout = Style {
            size: size(width.ceil().into(), style.line_height_in_pixels(window.rem_size()).into()),
            max_size: size(relative(1.).into(), gpui::Length::Auto),
            min_size: size(px(0.).into(), gpui::Length::Auto),
            ..Style::default()
        };
        (window.request_layout(layout, None, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut Window, _: &mut App) {}

    fn paint(&mut self, global_id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>,
        _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        let t = Tokens::of(cx);
        let style = window.text_style();
        let size_px = style.font_size.to_pixels(window.rem_size());
        let line_height = style.line_height_in_pixels(window.rem_size());
        let run = style.to_run(self.text.len());
        let (text, runs) = window.text_system().line_wrapper(run.font.clone(), size_px)
            .truncate_line(self.text.clone(), bounds.size.width, "…", std::slice::from_ref(&run), TruncateFrom::End);
        let len = text.len();
        let draw = |color: Hsla, window: &mut Window, cx: &mut App| {
            let run = TextRun { len, color, ..runs[0].clone() };
            let line = window.text_system().shape_line(text.clone(), size_px, &[run], None);
            // A glyph that cannot be painted leaves the rest of the text readable.
            line.paint(bounds.origin, line_height, TextAlign::Left, None, window, cx).ok();
            line.width
        };
        let width = draw(t.muted_foreground, window, cx);
        if cx.reduce_motion() { return; }

        let now = cx.background_executor().now();
        let start = window.with_element_state(global_id.expect("Shimmer has an id"), |start: Option<Instant>, _| {
            let start = start.unwrap_or(now);
            (start, start)
        });
        if !bounds.intersects(&window.content_mask().bounds) { return; }
        let phase = (now.duration_since(start).as_secs_f32() / self.duration.as_secs_f32()).fract();
        // Half width of the band: two CSS px a character.
        let spread = window.rem_size() / 13. * (self.text.chars().count() as f32 * 2.);
        let middle = width * center(phase);
        // GPUI cannot clip a gradient to glyphs, so the band is the text drawn again in slices.
        const SLICES: i32 = 12;
        let step = spread * 2. / SLICES as f32;
        for i in 0..SLICES {
            let left = middle - spread + step * i as f32;
            let mask = Bounds::new(point(bounds.left() + left, bounds.top()), size(step, line_height));
            if mask.right() <= bounds.left() || mask.left() >= bounds.right() { continue; }
            let mix = strength(f32::from(left + step / 2. - middle), f32::from(spread));
            let color = t.muted_foreground.blend(t.background.opacity(mix));
            window.with_content_mask(Some(ContentMask { bounds: mask }), |window| draw(color, window, cx));
        }
        window.request_animation_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_sweeps_from_before_the_text_to_after_it() {
        assert_eq!((center(0.), center(0.5), center(1.)), (-0.25, 0.5, 1.25));
        assert_eq!((strength(0., 18.), strength(9., 18.), strength(-18., 18.), strength(40., 18.)), (1., 0.5, 0., 0.));
    }
}
