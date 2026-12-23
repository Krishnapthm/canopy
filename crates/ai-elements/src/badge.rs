//! shadcn's `Badge`: a small rounded-full label.

use gpui::{AnyElement, App, FontWeight, Hsla, IntoElement, RenderOnce, StyleRefinement, Window, div, prelude::*, white};

use crate::{Tokens, Variant, u};

/// A pill with a label and often a 12 px icon. It never shrinks or wraps, as the original.
#[derive(IntoElement)]
pub struct Badge {
    variant: Variant,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Badge {
    pub fn new() -> Self { Self { variant: Variant::Default, style: StyleRefinement::default(), children: vec![] } }
    pub fn variant(mut self, variant: Variant) -> Self { self.variant = variant; self }
}

impl Default for Badge { fn default() -> Self { Self::new() } }

impl ParentElement for Badge {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

impl Styled for Badge {
    fn style(&mut self) -> &mut StyleRefinement { &mut self.style }
}

/// Background, text and border.
fn colors(variant: Variant, t: &Tokens) -> (Option<Hsla>, Hsla, Option<Hsla>) {
    match variant {
        Variant::Default => (Some(t.primary), t.primary_foreground, None),
        Variant::Secondary => (Some(t.secondary), t.secondary_foreground, None),
        Variant::Destructive => (Some(if t.dark { t.destructive.opacity(0.6) } else { t.destructive }), white(), None),
        Variant::Outline => (None, t.foreground, Some(t.border)),
        Variant::Ghost => (None, t.foreground, None),
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (bg, text, border) = colors(self.variant, &Tokens::of(cx));
        let mut badge = div().flex().flex_none().items_center().justify_center().gap(u(4.)).px(u(8.)).py(u(2.)).rounded_full()
            .border_1().border_color(border.unwrap_or(gpui::transparent_black())).when_some(bg, |d, bg| d.bg(bg))
            .text_color(text).text_size(u(12.)).line_height(u(16.)).font_weight(FontWeight::MEDIUM).whitespace_nowrap().overflow_hidden();
        badge.style().refine(&self.style);
        badge.children(self.children)
    }
}
