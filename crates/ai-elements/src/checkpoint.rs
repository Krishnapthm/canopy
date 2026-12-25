//! AI Elements' `Checkpoint`: an icon, a label and a rule to the edge. Notices and "new thread"
//! markers in a conversation.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, FontWeight, IntoElement, RenderOnce, SharedString, Window, div, prelude::*};

use crate::{Button, ButtonSize, Icon, Tokens, Variant, u};

type OnClick = Rc<dyn Fn(&mut Window, &mut App)>;

/// The marker. With `on_click` the label is `CheckpointTrigger`, a ghost button; without, the
/// same words as plain text.
#[derive(IntoElement)]
pub struct Checkpoint {
    id: ElementId,
    icon: SharedString,
    label: Option<SharedString>,
    tooltip: Option<SharedString>,
    on_click: Option<OnClick>,
    children: Vec<AnyElement>,
}

impl Checkpoint {
    pub fn new(id: impl Into<ElementId>) -> Self { Self { id: id.into(), icon: "bookmark".into(), label: None, tooltip: None, on_click: None, children: vec![] } }
    /// A lucide icon name instead of the bookmark.
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self { self.icon = name.into(); self }
    pub fn label(mut self, label: impl Into<SharedString>) -> Self { self.label = Some(label.into()); self }
    /// The trigger's tooltip.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self { self.tooltip = Some(text.into()); self }
    pub fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self { self.on_click = Some(Rc::new(f)); self }
}

impl ParentElement for Checkpoint {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

impl RenderOnce for Checkpoint {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let tooltip = self.tooltip;
        let label = self.label.map(|label| {
            let text = div().min_w_0().truncate().child(label.clone());
            match self.on_click {
                Some(f) => {
                    let button = Button::new((self.id.clone(), "trigger")).variant(Variant::Ghost).size(ButtonSize::Sm).shrink().label(label)
                        .on_click(move |_, window, cx| f(window, cx))
                        // The original's ghost button inherits the row's muted text until hovered.
                        .child(text.text_color(t.muted_foreground).group_hover("checkpoint", move |s| s.text_color(t.accent_foreground)));
                    let button = match tooltip { Some(tip) => button.tooltip(tip), None => button };
                    div().group("checkpoint").flex().min_w_0().child(button).into_any_element()
                }
                None => div().flex().min_w_0().h(u(32.)).items_center().px(u(12.)).text_size(u(13.)).line_height(u(19.))
                    .font_weight(FontWeight::MEDIUM).child(text).into_any_element(),
            }
        });
        div().id(self.id).w_full().min_w_0().flex().items_center().gap(u(2.)).overflow_hidden().text_color(t.muted_foreground)
            .child(Icon::new(self.icon))
            .children(label)
            .children(self.children)
            .child(div().flex_1().min_w(u(16.)).h(u(1.)).bg(t.border))
    }
}
