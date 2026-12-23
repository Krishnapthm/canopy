//! shadcn's `TooltipContent`: a small filled bubble. GPUI places it by the pointer.

use gpui::{Context, IntoElement, Render, SharedString, Window, div, prelude::*};

use crate::{Tokens, theme::RADIUS_MD, u};

pub(crate) struct Tooltip(pub SharedString);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        div().rounded(u(RADIUS_MD)).bg(t.foreground).text_color(t.background).font_family(t.font_sans)
            .px(u(12.)).py(u(6.)).text_size(u(12.)).line_height(u(16.)).child(self.0.clone())
    }
}
