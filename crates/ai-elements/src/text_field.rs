//! A text field that reads as a label until it is pointed at or edited: a space's name, a file's.

use gpui::{Context, Entity, EventEmitter, FontWeight, IntoElement, KeyDownEvent, Render, Role, SharedString, Subscription, Window, div, prelude::*};
use gpui_base::input::{InputEvent, InputState};

use crate::{Label, Tokens, u};

/// The name the user typed and kept with Enter or by leaving the field. Escape keeps the old one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamed(pub SharedString);

/// Holds the name shown; the owner sets it again with [`set`](Self::set) when it changes.
pub struct NameField { value: SharedString, label: SharedString, editing: Option<(Entity<InputState>, Subscription)>, hovered: bool }

impl EventEmitter<Renamed> for NameField {}

impl NameField {
    /// `label` names the field for assistive tech: "Space name".
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { value: value.into(), label: label.into(), editing: None, hovered: false }
    }

    /// Shows another name. An edit under way keeps what the user typed.
    pub fn set(&mut self, value: impl Into<SharedString>, cx: &mut Context<Self>) {
        let value = value.into();
        if self.value != value { self.value = value; cx.notify(); }
    }

    /// Opens the editor with the whole name selected.
    pub fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() { return; }
        let value = self.value.clone();
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_value(value, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
            input
        });
        let sub = cx.subscribe_in(&input, window, |this, input, event, _, cx| {
            // The box is as wide as what is typed.
            if matches!(event, InputEvent::Change) { cx.notify(); }
            if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) || this.editing.take().is_none() { return; }
            let typed: SharedString = input.read(cx).value().to_string().into();
            if typed != this.value { cx.emit(Renamed(typed)); }
            cx.notify();
        });
        self.editing = Some((input, sub));
        cx.notify();
    }
}

impl Render for NameField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        let bar = t.surfaces.bar.background;
        let field = div().id("name-field").debug_selector(|| "name-field".into()).role(Role::TextInput).aria_label(self.label.clone())
            .flex().items_center().h(u(28.)).min_w(u(40.)).max_w_full().rounded(u(7.)).px(u(8.))
            .text_size(u(13.)).line_height(u(18.)).font_weight(FontWeight::MEDIUM);
        let hovered = self.hovered;
        match &self.editing {
            Some((input, _)) => field.relative().bg(t.selected).text_color(t.foreground)
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| if e.keystroke.key == "escape" {
                    this.editing = None;
                    cx.stop_propagation();
                    cx.notify();
                }))
                // Unseen, the text gives the box its width, with room for the caret at its end.
                .child(div().invisible().whitespace_nowrap().pr(u(2.)).child(input.read(cx).value()))
                .child(div().absolute().inset_0().px(u(8.)).flex().items_center().child(gpui_base::Input::new(input))),
            None => field.tab_index(0).text_color(if hovered { t.foreground } else { t.muted_foreground }).when(hovered, |d| d.bg(t.accent))
                .focus_visible(|d| d.bg(t.accent))
                .on_hover(cx.listener(|this, over: &bool, _, cx| if this.hovered != *over { this.hovered = *over; cx.notify(); }))
                .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx)))
                .child(Label::new("name", self.value.clone(), if hovered { bar.blend(t.accent) } else { bar }).running(hovered)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{draw, press};
    use gpui::{Modifiers, TestAppContext};
    use std::{cell::RefCell, rc::Rc};

    #[gpui::test]
    fn enter_keeps_the_new_name_and_escape_the_old_one(cx: &mut TestAppContext) {
        cx.update(|cx| { gpui_base::init(cx); cx.set_reduce_motion(true); });
        let (field, cx) = cx.add_window_view(|_, _| NameField::new("canopy", "Space name"));
        let names = Rc::new(RefCell::new(vec![]));
        let seen = names.clone();
        cx.update(|_, cx| cx.subscribe(&field, move |_, Renamed(name), _| seen.borrow_mut().push(name.to_string())).detach());
        for (key, expected) in [("escape", vec![]), ("enter", vec!["herdr".to_owned()])] {
            draw(cx);
            let at = cx.debug_bounds("name-field").unwrap().center();
            cx.simulate_click(at, Modifiers::default());
            draw(cx);
            // The old name is selected, so typing replaces it.
            cx.simulate_input("herdr");
            press(cx, key);
            assert_eq!(*names.borrow(), expected, "{key}");
            assert!(field.read_with(cx, |f, _| f.editing.is_none()));
        }
    }
}
