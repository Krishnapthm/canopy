//! AI Elements' `Confirmation`: an approval request on shadcn's `Alert`, then what was decided.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, IntoElement, RenderOnce, Role, SharedString, Window, div, prelude::*};

use crate::theme::RADIUS_LG;
use crate::{Button, ButtonSize, Icon, Tokens, Variant, u};

/// What the person has decided so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfirmationState { #[default] Requested, Accepted, Rejected }

/// The id of the built-in approve button.
pub const APPROVE: &str = "approve";
/// The id of the built-in reject button.
pub const REJECT: &str = "reject";

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
type ActionHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// The alert. While requested it shows `title`, the children and the buttons; afterwards the
/// accepted or rejected line and the children.
#[derive(IntoElement)]
pub struct Confirmation {
    id: ElementId,
    state: ConfirmationState,
    title: Option<AnyElement>,
    accepted: Option<AnyElement>,
    rejected: Option<AnyElement>,
    actions: Vec<(SharedString, SharedString, Variant)>,
    on_approve: Option<Handler>,
    on_reject: Option<Handler>,
    on_action: Option<ActionHandler>,
    children: Vec<AnyElement>,
}

impl Confirmation {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), state: ConfirmationState::default(), title: None, accepted: None, rejected: None, actions: vec![],
            on_approve: None, on_reject: None, on_action: None, children: vec![] }
    }
    pub fn state(mut self, state: ConfirmationState) -> Self { self.state = state; self }
    /// `ConfirmationRequest`: the question.
    pub fn title(mut self, title: impl IntoElement) -> Self { self.title = Some(title.into_any_element()); self }
    /// `ConfirmationAccepted`, instead of the default line.
    pub fn accepted(mut self, content: impl IntoElement) -> Self { self.accepted = Some(content.into_any_element()); self }
    /// `ConfirmationRejected`, instead of the default line.
    pub fn rejected(mut self, content: impl IntoElement) -> Self { self.rejected = Some(content.into_any_element()); self }
    /// One button. With none given there are "Reject" and "Approve"; give [`REJECT`] and
    /// [`APPROVE`] as ids to keep `on_reject` and `on_approve` working under other labels.
    pub fn action(mut self, id: impl Into<SharedString>, label: impl Into<SharedString>, variant: Variant) -> Self {
        self.actions.push((id.into(), label.into(), variant));
        self
    }
    pub fn on_approve(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self { self.on_approve = Some(Rc::new(f)); self }
    pub fn on_reject(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self { self.on_reject = Some(Rc::new(f)); self }
    /// Hears every button with its id.
    pub fn on_action(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self { self.on_action = Some(Rc::new(f)); self }
}

impl ParentElement for Confirmation {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

/// The original's inline icon over its sentence (preflight makes the icon a block).
fn outcome(icon: &'static str, color: gpui::Hsla, text: &'static str) -> AnyElement {
    div().flex().flex_col().items_start().child(Icon::new(icon).color(color)).child(div().max_w_full().child(text)).into_any_element()
}

impl RenderOnce for Confirmation {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let requested = self.state == ConfirmationState::Requested;
        let message = match self.state {
            ConfirmationState::Requested => self.title,
            ConfirmationState::Accepted => Some(self.accepted.unwrap_or_else(|| {
                outcome("check", t.muted_foreground, "You approved this tool execution")
            })),
            ConfirmationState::Rejected => Some(self.rejected.unwrap_or_else(|| outcome("x", t.destructive, "You rejected this tool execution"))),
        };
        let mut actions = self.actions;
        if actions.is_empty() {
            actions = vec![(REJECT.into(), "Reject".into(), Variant::Outline), (APPROVE.into(), "Approve".into(), Variant::Default)];
        }
        let (approve, reject, any, id) = (self.on_approve, self.on_reject, self.on_action, self.id.clone());
        let buttons = requested.then(|| {
            // In the order given; a ghost button stands at the far end. They wrap in a narrow pane.
            div().flex().flex_wrap().w_full().items_center().gap(u(6.)).children(actions.into_iter().map(move |(key, label, variant)| {
                let handler = match &*key { APPROVE => approve.clone(), REJECT => reject.clone(), _ => None };
                let (any, name) = (any.clone(), key.clone());
                let selector = key.clone();
                div().flex_none().when(variant == Variant::Ghost, |d| d.ml_auto()).debug_selector(move || format!("confirm-{selector}")).child(Button::new(ElementId::NamedChild(Box::new(id.clone()).into(), key)).variant(variant).size(ButtonSize::Sm)
                    .on_click(move |_, window, cx| {
                        if let Some(f) = &handler { f(window, cx); }
                        if let Some(f) = &any { f(&name, window, cx); }
                    })
                    .child(label))
            }))
        });
        div().id(self.id).role(Role::Alert).w_full().min_w_0().flex().flex_col().gap(u(8.)).p(u(12.))
            .rounded(u(RADIUS_LG)).border_1().border_color(t.border).bg(t.surfaces.raised.background).text_size(u(13.)).line_height(u(19.))
            // The question, then what it is about, with no space between.
            .child(div().flex().flex_col().min_w_0()
                .children(message.map(|m| div().min_w_0().text_color(t.foreground).child(m)))
                .children(self.children))
            .children(buttons)
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::{Cell, RefCell}, rc::Rc};

    use gpui::TestAppContext;

    use super::*;
    use crate::testing::{draw, open, press, tab};

    #[gpui::test]
    fn every_button_is_reached_by_keys_and_names_itself(cx: &mut TestAppContext) {
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let state = Rc::new(Cell::new(ConfirmationState::Requested));
        let (l, s) = (log.clone(), state.clone());
        let cx = open(cx, move |_, _| {
            let (a, b, c) = (l.clone(), l.clone(), l.clone());
            Confirmation::new("c").state(s.get())
                .action(REJECT, "Deny", Variant::Outline).action("always", "Always allow", Variant::Outline).action(APPROVE, "Allow", Variant::Default)
                .on_approve(move |_, _| a.borrow_mut().push("approved".into()))
                .on_reject(move |_, _| b.borrow_mut().push("rejected".into()))
                .on_action(move |id, _, _| c.borrow_mut().push(id.to_string()))
        });
        for _ in 0..3 {
            tab(cx);
            press(cx, "enter");
        }
        assert_eq!(*log.borrow(), ["rejected", "reject", "always", "approved", "approve"]);
        // Once decided there is nothing left to press.
        state.set(ConfirmationState::Accepted);
        draw(cx);
        log.borrow_mut().clear();
        tab(cx);
        press(cx, "enter");
        assert!(log.borrow().is_empty());
    }
}
