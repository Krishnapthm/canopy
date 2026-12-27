//! A tooltip's bubble. GPUI places it by the pointer.

use gpui::{Context, IntoElement, Render, SharedString, Window, prelude::*};

use crate::{OnSurface, Tokens, theme::RADIUS_MD, u};

pub struct Tooltip(pub SharedString);

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        gpui_base::Tooltip::new("tooltip").surface(&t.surfaces.raised, window.rem_size()).rounded(u(RADIUS_MD)).text_color(t.foreground).font_family(t.font_sans)
            .px(u(8.)).py(u(4.)).text_size(u(12.)).line_height(u(16.)).child(self.0.clone())
    }
}
