//! A one-line label that fades out where it is cut off and slides on hover to show the rest.

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt as _, App, ElementId, Hsla, IntoElement, Pixels, RenderOnce, SharedString, StyleRefinement, Window, canvas, div,
    fill, linear_color_stop, linear_gradient, prelude::*, px, relative,
};

use crate::u;

/// How wide the fade is, and the space that keeps the last letter out of it.
const FADE: f32 = 14.;
const TAIL: f32 = 10.;
/// Overflow the fade alone makes clear; sliding for less only looks like a twitch.
const SLIDE_FROM: f32 = 16.;

/// The fade is painted in `background`: pass the opaque color the label stands on, selected or
/// hover fill included (`surface.background.blend(t.selected)`).
#[derive(IntoElement)]
pub struct Label { id: ElementId, text: SharedString, background: Hsla, running: Option<bool>, style: StyleRefinement }

impl Label {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>, background: Hsla) -> Self {
        Self { id: id.into(), text: text.into(), background, running: None, style: StyleRefinement::default() }
    }
    /// Whether it slides: for a row that slides its label while the pointer is anywhere on the row.
    /// Unset, it slides under the pointer.
    pub fn running(mut self, running: bool) -> Self { self.running = Some(running); self }
}

impl Styled for Label {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// Where the slide is, 0 to 1, `t` of the way through one trip there and back. It rests at both
/// ends for 12% of a trip.
fn slide(t: f32) -> f32 {
    let trip = if t < 0.5 { t * 2. } else { 2. - t * 2. };
    ((trip - 0.12) / 0.76).clamp(0., 1.)
}

impl RenderOnce for Label {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut root = div();
        root.style().refine(&self.style);
        let text_style = window.text_style().refined(root.style().text.clone());
        let rem = window.rem_size();
        let size = text_style.font_size.to_pixels(rem);
        let natural = window.text_system().shape_line(self.text.clone(), size, &[text_style.to_run(self.text.len())], None).width;
        // Only a hover reads the width, so the first frame does not need it.
        let room = window.use_keyed_state((self.id.clone(), "room"), cx, |_, _| Rc::new(Cell::new(Pixels::MAX))).read(cx).clone();
        let hovered = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false);
        let css = move |n: f32| u(n).to_pixels(rem);
        let hidden = natural + css(TAIL) - room.get();
        let slides = self.running.unwrap_or(*hovered.read(cx)) && hidden > css(SLIDE_FROM) && !cx.reduce_motion();
        let background = self.background;
        // Where the text is drawn, for tests.
        let text = div().flex_none().debug_selector({ let text = self.text.clone(); move || format!("text:{text}") }).child(self.text);
        root.id(self.id.clone()).relative().flex().min_w_0().overflow_hidden().whitespace_nowrap()
            .when(self.running.is_none(), |d| d.on_hover(move |over, _, cx| hovered.update(cx, |h, cx| if *h != *over { *h = *over; cx.notify(); })))
            .map(|d| if slides {
                let trip = Duration::from_secs_f32((f32::from(hidden) / f32::from(css(38.))).max(1.6));
                let animation = Animation::new(trip * 2).repeat();
                // A test drives the clock: only a synced animation reads it, and only a capped one
                // lets the test's executor park between frames.
                #[cfg(test)]
                let animation = animation.repeat_synced().with_max_fps(10.);
                // Offset where it is drawn, never where it is laid out: a margin would narrow a tab sized by its
                // name, which hides more of the name and slides it further.
                d.child(text.relative().with_animation((self.id, "slide"), animation, move |text, t| text.left(-hidden * slide(t))))
            } else { d.child(text) })
            .child(canvas(move |bounds, _, _| room.set(bounds.size.width), move |mut bounds, _, window, _| {
                if natural <= bounds.size.width { return; }
                let fade = css(FADE).min(bounds.size.width);
                bounds.origin.x = bounds.right() - fade;
                bounds.size.width = fade;
                let gradient = linear_gradient(90., linear_color_stop(background.opacity(0.), 0.), linear_color_stop(background, 1.));
                window.paint_quad(fill(bounds, gradient));
            }).absolute().top_0().left_0().w(relative(1.)).h(relative(1.)))
            .min_h(px(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::slide;

    #[test]
    fn a_slide_rests_at_both_ends_and_comes_back() {
        assert_eq!([0., 0.05, 0.5, 0.45, 1.].map(slide), [0., 0., 1., 1., 0.]);
        assert!((slide(0.25) - slide(0.75)).abs() < 1e-6 && (slide(0.25) - 0.5).abs() < 1e-6);
    }
}
