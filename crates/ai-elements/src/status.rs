//! The number of a pane and the state of an agent.

use std::time::Duration;

use gpui::{Animation, AnimationExt as _, App, IntoElement, RenderOnce, Transformation, Window, div, percentage, prelude::*, svg};

use crate::{Tokens, u};

/// The number a pane is reached by. It fills in while its pane is selected.
#[derive(IntoElement)]
pub struct NumberBadge { number: usize, selected: bool }

impl NumberBadge {
    pub fn new(number: usize) -> Self { Self { number, selected: false } }
    pub fn selected(mut self, selected: bool) -> Self { self.selected = selected; self }
}

impl RenderOnce for NumberBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        div().flex().flex_none().items_center().justify_center().min_w(u(20.)).h(u(20.)).px(u(5.)).rounded(u(6.)).text_size(u(12.)).line_height(u(16.))
            .map(|d| if self.selected { d.bg(t.primary).text_color(t.primary_foreground) } else {
                d.bg(t.foreground.alpha(0.08)).text_color(t.muted_foreground).hover(|d| d.bg(t.foreground.alpha(0.16)))
            })
            .child(self.number.to_string())
    }
}

/// What an agent or terminal is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status { #[default] Idle, Working, NeedsUser }

/// A quarter of a ring, drawn over the whole one.
pub(crate) const ARC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 11 11" fill="none" stroke="#000" stroke-width="1.5"><path d="M2.14 2.14a4.75 4.75 0 0 1 6.72 0"/></svg>"##;

/// The dot beside a name. `Working` turns, so it asks for a frame each frame while it shows: on a
/// surface that is costly to draw, put it in a view of its own.
#[derive(IntoElement)]
pub struct StatusDot { status: Status }

impl StatusDot {
    pub fn new(status: Status) -> Self { Self { status } }
}

impl RenderOnce for StatusDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let rest = t.foreground.alpha(0.25);
        match self.status {
            Status::Idle => div().flex_none().size(u(8.)).rounded_full().bg(rest).into_any_element(),
            Status::NeedsUser => div().flex_none().size(u(8.)).rounded_full().bg(t.warning).into_any_element(),
            Status::Working => {
                let arc = svg().data(ARC).size(u(11.)).text_color(t.foreground);
                let arc = if cx.reduce_motion() { arc.into_any_element() } else {
                    arc.with_animation("status-turn", Animation::new(Duration::from_millis(900)).repeat(),
                        |arc, t| arc.with_transformation(Transformation::rotate(percentage(t)))).into_any_element()
                };
                // The border takes whole px, so the ring is drawn like the arc.
                div().relative().flex_none().size(u(11.)).child(svg().data(RING).absolute().size(u(11.)).text_color(rest)).child(arc).into_any_element()
            }
        }
    }
}

pub(crate) const RING: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 11 11" fill="none" stroke="#000" stroke-width="1.5"><circle cx="5.5" cy="5.5" r="4.75"/></svg>"##;
