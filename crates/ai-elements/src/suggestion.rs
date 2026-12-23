//! AI Elements' `Suggestions`: a row of prompt pills that scrolls sideways without a scrollbar.

use std::rc::Rc;

use gpui::{App, ElementId, FocusHandle, IntoElement, RenderOnce, Role, ScrollHandle, SharedString, Window, div, prelude::*};

use crate::{Button, ButtonSize, Variant, u};

type OnPick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// One pill: an outline `sm` button that hands its text back.
pub struct Suggestion { id: ElementId, text: SharedString, on_click: Option<OnPick> }

impl Suggestion {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self { Self { id: id.into(), text: text.into(), on_click: None } }
    /// Receives the suggestion's text.
    pub fn on_click(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self { self.on_click = Some(Rc::new(f)); self }

    fn button(self, wrapped: bool) -> Button {
        let (text, on_click) = (self.text, self.on_click);
        // `px-4` over the small button's 12.
        let label = div().px(u(4.)).child(text.clone());
        let button = Button::new(self.id).variant(Variant::Outline).size(ButtonSize::Sm).round().label(text.clone())
            .child(if wrapped { label.min_w_0().truncate() } else { label })
            .when(wrapped, Button::shrink);
        match on_click {
            Some(f) => button.on_click(move |_, window, cx| f(&text, window, cx)),
            None => button,
        }
    }
}

/// The row. [`Suggestions::wrap`] stacks into lines instead, for a narrow pane.
#[derive(IntoElement)]
pub struct Suggestions { id: ElementId, wrap: bool, items: Vec<Suggestion> }

impl Suggestions {
    pub fn new(id: impl Into<ElementId>) -> Self { Self { id: id.into(), wrap: false, items: vec![] } }
    pub fn wrap(mut self) -> Self { self.wrap = true; self }
    pub fn child(mut self, suggestion: Suggestion) -> Self { self.items.push(suggestion); self }
    pub fn children(mut self, suggestions: impl IntoIterator<Item = Suggestion>) -> Self { self.items.extend(suggestions); self }
}

impl RenderOnce for Suggestions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let group = div().id(self.id.clone()).role(Role::Group).aria_label("Suggestions").flex().items_center().gap(u(8.)).min_w_0();
        if self.wrap {
            return group.flex_wrap().children(self.items.into_iter().map(|s| div().flex().min_w_0().max_w_full().child(s.button(true))));
        }
        let scroll: ScrollHandle = window.use_keyed_state((self.id.clone(), "scroll"), cx, |_, _| ScrollHandle::new()).read(cx).clone();
        let last = window.use_keyed_state((self.id.clone(), "focused"), cx, |_, _| None::<usize>);
        let mut focused = None;
        let items: Vec<_> = self.items.into_iter().enumerate().map(|(i, s)| {
            let handle: FocusHandle = window.use_keyed_state((s.id.clone(), "within"), cx, |_, cx| cx.focus_handle()).read(cx).clone();
            if handle.contains_focused(window, cx) { focused = Some(i); }
            div().flex().flex_none().track_focus(&handle).child(s.button(false))
        }).collect();
        // Tabbing to a pill out of view brings it in, as a browser does.
        if focused != *last.read(cx) {
            last.update(cx, |l, _| *l = focused);
            if let Some(i) = focused { scroll.scroll_to_item(i); }
        }
        // Padding, undone by the margin, leaves room for the shadow and focus ring inside the clip.
        let mut row = group.overflow_x_scroll().track_scroll(&scroll).p(u(3.)).m(u(-3.)).children(items);
        // A vertical wheel over the pills keeps scrolling the conversation.
        row.style().restrict_scroll_to_axis = Some(true);
        row
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::{Modifiers, TestAppContext, point, px};

    use super::*;
    use crate::testing::{draw, open, press, tab};

    #[gpui::test]
    fn a_pill_hands_back_its_text_by_mouse_and_keys(cx: &mut TestAppContext) {
        let log = Rc::new(RefCell::new(Vec::<SharedString>::new()));
        let l = log.clone();
        let cx = open(cx, move |_, _| {
            let l = l.clone();
            div().p(px(20.)).child(Suggestions::new("s")
                .child(Suggestion::new("a", "Run the tests").on_click(move |t, _, _| l.borrow_mut().push(t.clone()))))
        });
        cx.simulate_click(point(px(40.), px(36.)), Modifiers::default());
        draw(cx);
        assert_eq!(*log.borrow(), ["Run the tests"], "mouse");
        cx.update(|window, cx| window.blur(cx));
        tab(cx);
        press(cx, "enter");
        assert_eq!(*log.borrow(), ["Run the tests", "Run the tests"]);
    }
}
