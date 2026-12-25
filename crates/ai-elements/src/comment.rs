//! The card of one comment, under the line it is about, in a file and in a diff alike; and the
//! small bar that highlighting text offers.

use gpui::{AnyElement, App, ElementId, IntoElement, RenderOnce, Window, div, prelude::*};

use crate::surface::OnSurface;
use crate::{Tokens, u};

/// A comment: what it says (text, or the field it is written in), a quiet note at the foot and the
/// buttons beside it.
#[derive(IntoElement)]
pub struct CommentCard {
    id: ElementId,
    body: AnyElement,
    note: AnyElement,
    actions: Vec<AnyElement>,
}

impl CommentCard {
    pub fn new(id: impl Into<ElementId>, body: impl IntoElement) -> Self {
        Self { id: id.into(), body: body.into_any_element(), note: div().into_any_element(), actions: vec![] }
    }
    pub fn note(mut self, note: impl IntoElement) -> Self { self.note = note.into_any_element(); self }
    pub fn action(mut self, action: impl IntoElement) -> Self { self.actions.push(action.into_any_element()); self }
}

/// The card's widest, and the room around it under a line: the code's gutter on the left.
pub const COMMENT_WIDTH: f32 = 560.;

impl RenderOnce for CommentCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        div().id(self.id).w_full().max_w(u(COMMENT_WIDTH)).p(u(12.)).flex().flex_col()
            // Part of the page it is in, so a line and no shadow.
            .bg(t.surfaces.raised.background).border_1().border_color(t.border).rounded(u(12.))
            .text_size(u(13.)).line_height(u(19.5)).text_color(t.foreground)
            .child(div().min_w_0().pb(u(4.)).child(self.body))
            .child(div().mt(u(8.)).flex().flex_wrap().items_center().gap(u(6.))
                .child(div().flex_1().min_w_0().truncate().text_color(t.faint).child(self.note))
                .children(self.actions))
    }
}

/// The bar over highlighted text: its buttons side by side on a small card.
#[derive(IntoElement, Default)]
pub struct SelectionBar(Vec<AnyElement>);

impl SelectionBar {
    pub fn new() -> Self { Self::default() }
}

impl ParentElement for SelectionBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.0.extend(elements); }
}

impl RenderOnce for SelectionBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        // Floats over the text, so it casts a shadow.
        div().flex().gap(u(2.)).p(u(3.)).surface(&t.surfaces.raised, window.rem_size())
            .border_1().border_color(t.border).rounded(u(12.)).occlude().children(self.0)
    }
}
