//! AI Elements' `ModelSelector`: a trigger that names the model in use and a searchable dialog of
//! models grouped by who runs them.

use std::rc::Rc;

use gpui::{
    App, Context, ElementId, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, Render, RenderOnce, SharedString, Subscription, WeakEntity, Window, div, prelude::*,
};
use gpui_base::transition;

use crate::command::{Command, CommandEvent, CommandGroup, CommandItem, RowContent};
use crate::theme::RADIUS_MD;
use crate::{Icon, Logo, Tokens, Width, color_transition, ring, u};

/// The models one agent or provider offers.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelGroup {
    pub id: SharedString,
    /// The heading, also searchable: typing it lists the group.
    pub label: SharedString,
    /// Drawn before each of the group's models.
    pub logo: Option<Logo>,
    pub models: Vec<Model>,
    /// Shown instead of models when there are none, to say why.
    pub note: Option<GroupNote>,
}

/// One model.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: SharedString,
    pub name: SharedString,
    /// Muted text after the name.
    pub detail: Option<SharedString>,
}

/// The row of a group without models, such as "Not signed in".
#[derive(Clone, Debug, PartialEq)]
pub struct GroupNote {
    pub text: SharedString,
    /// What choosing the row does, such as "Set API key". Without it the row cannot be chosen.
    pub action: Option<SharedString>,
}

/// What the person did with a [`ModelSelector`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelSelectorEvent {
    Select { group: SharedString, model: SharedString },
    /// The group's note row was chosen.
    Note { group: SharedString },
    Closed,
}

/// The item id of a note row. Model ids come from agents and never start with a NUL.
const NOTE: &str = "\0note";

/// Owns the dialog. Add the entity to the pane root and [`trigger`](Self::trigger) to the input.
pub struct ModelSelector {
    command: Entity<Command>,
    groups: Vec<ModelGroup>,
    selected: Option<(SharedString, SharedString)>,
    trigger: FocusHandle,
    this: WeakEntity<Self>,
    _command: Subscription,
}

impl EventEmitter<ModelSelectorEvent> for ModelSelector {}

impl ModelSelector {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let command = cx.new(|cx| Command::new("Model Selector", "Search models...", "No models found.", window, cx));
        let _command = cx.subscribe(&command, |_, _, event: &CommandEvent, cx| {
            cx.emit(match event.clone() {
                CommandEvent::Select { group, item } if item == NOTE => ModelSelectorEvent::Note { group },
                CommandEvent::Select { group, item } => ModelSelectorEvent::Select { group, model: item },
                CommandEvent::Closed => ModelSelectorEvent::Closed,
            });
            cx.notify();
        });
        Self { command, groups: vec![], selected: None, trigger: cx.focus_handle().tab_stop(true), this: cx.weak_entity(), _command }
    }

    /// Replaces the models, also while the dialog is open.
    pub fn set_groups(&mut self, groups: Vec<ModelGroup>, cx: &mut Context<Self>) {
        self.groups = groups;
        self.refresh(cx);
    }

    /// The model in use, as (group id, model id): named by the trigger and checked in the list.
    pub fn set_selected(&mut self, selected: Option<(SharedString, SharedString)>, cx: &mut Context<Self>) {
        self.selected = selected;
        self.refresh(cx);
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.command.update(cx, |command, cx| command.open(window, cx));
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.command.update(cx, |command, cx| command.close(window, cx));
        cx.notify();
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open(cx) { self.close(window, cx) } else { self.open(window, cx) }
    }

    pub fn is_open(&self, cx: &App) -> bool { self.command.read(cx).is_open() }

    /// The button that names the current model and opens the dialog.
    pub fn trigger(&self, width: Width) -> ModelTrigger {
        let current = self.selected.as_ref().and_then(|(group, model)| {
            let group = self.groups.iter().find(|g| g.id == *group)?;
            // A model the group does not list goes by its id, and no model at all by the group.
            let name = match group.models.iter().find(|m| m.id == *model) {
                Some(model) => model.name.clone(),
                None if model.is_empty() => return Some((group.logo.clone(), group.label.clone(), None)),
                None => model.clone(),
            };
            Some((group.logo.clone(), name, Some(group.label.clone())))
        });
        ModelTrigger { selector: self.this.clone(), focus: self.trigger.clone(), current, width }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let groups = self.groups.iter().map(|group| self.command_group(group)).collect();
        self.command.update(cx, |command, cx| command.set_groups(groups, cx));
        cx.notify();
    }

    fn command_group(&self, group: &ModelGroup) -> CommandGroup {
        let mut items: Vec<CommandItem> = group.models.iter().map(|model| {
            let current = self.selected.as_ref().is_some_and(|(g, m)| *g == group.id && *m == model.id);
            let (logo, name, detail) = (group.logo.clone(), model.name.clone(), model.detail.clone());
            let content: RowContent = Rc::new(move |t: &Tokens| {
                let mut row = vec![];
                row.extend(logo.clone().map(IntoElement::into_any_element));
                // `flex-1`, but the detail gives way first when the pane is narrow.
                row.push(div().flex_auto().min_w_0().truncate().child(name.clone()).into_any_element());
                row.extend(detail.clone().map(|detail| {
                    div().min_w_0().flex_shrink(100.).truncate().text_size(u(12.)).line_height(u(16.))
                        .text_color(t.muted_foreground).child(detail).into_any_element()
                }));
                // The slot stays when empty, so names never shift.
                row.push(div().flex_none().size(u(16.))
                    .when(current, |slot| slot.child(Icon::new("check-lucide").color(t.muted_foreground))).into_any_element());
                row
            });
            CommandItem { id: model.id.clone(), value: model.id.clone(), keywords: vec![model.name.clone(), group.label.clone()], disabled: false, content }
        }).collect();
        if let (true, Some(note)) = (group.models.is_empty(), &group.note) {
            let (text, action) = (note.text.clone(), note.action.clone());
            let mut keywords = vec![group.label.clone()];
            keywords.extend(action.clone());
            let content: RowContent = Rc::new(move |t: &Tokens| {
                let mut row = vec![div().flex_1().min_w_0().truncate().text_color(t.muted_foreground).child(text.clone()).into_any_element()];
                row.extend(action.clone().map(|action| div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(action).into_any_element()));
                row
            });
            items.push(CommandItem { id: NOTE.into(), value: note.text.clone(), keywords, disabled: note.action.is_none(), content });
        }
        CommandGroup { id: group.id.clone(), heading: group.label.clone(), items }
    }
}

impl Render for ModelSelector {
    /// Only the overlay and dialog; nothing while closed.
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement { self.command.clone() }
}

/// `ModelSelectorTrigger` as the chatbot example draws it, a ghost `PromptInputButton`, with the
/// group's label added after a dot. It inherits the surrounding text color.
#[derive(IntoElement)]
pub struct ModelTrigger {
    selector: WeakEntity<ModelSelector>,
    focus: FocusHandle,
    /// Logo, model and group.
    current: Option<(Option<Logo>, SharedString, Option<SharedString>)>,
    width: Width,
}

impl RenderOnce for ModelTrigger {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let rem = window.rem_size();
        let hovered = window.use_keyed_state(("model-trigger-hover", self.selector.entity_id()), cx, |_, _| false);
        let on = *hovered.read(cx);
        let hover = if t.dark { t.accent.opacity(0.5) } else { t.accent };
        let bg = transition(ElementId::Name(format!("model-trigger-bg-{}", self.selector.entity_id()).into()), if on { hover } else { hover.opacity(0.) }, color_transition(), window, cx);
        let ring_shadow = vec![ring(t.ring.opacity(0.5), rem)];
        let (selector, focus) = (self.selector.clone(), self.focus.clone());
        gpui_base::Button::new(("model-trigger", self.selector.entity_id()))
            .track_focus(&self.focus)
            .accessibility_label(self.current.as_ref().map_or_else(|| "Select model".into(), |(_, name, group)| SharedString::from(match group { Some(group) => format!("Model: {name}, {group}"), None => format!("Model: {name}") })))
            .debug_selector(|| "model-trigger".into())
            .flex().items_center().gap(u(6.)).h(u(32.)).px(u(10.)).min_w_0().overflow_hidden().rounded(u(RADIUS_MD))
            .border_1().border_color(gpui::transparent_black())
            .text_size(u(14.)).line_height(u(20.)).font_weight(FontWeight::MEDIUM).whitespace_nowrap()
            .bg(bg).when(on, |b| b.text_color(t.accent_foreground))
            .cursor_pointer().focus_visible(move |s| s.shadow(ring_shadow).border_color(t.ring))
            .on_hover(move |over, _, cx| hovered.update(cx, |h, cx| if *h != *over { *h = *over; cx.notify(); }))
            .on_click(move |_, window, cx| {
                // Focus first, so closing comes back here.
                focus.focus(window, cx);
                selector.update(cx, |selector, cx| selector.toggle(window, cx)).ok();
            })
            .map(|b| match self.current {
                None => b.child("Select model"),
                Some((logo, name, group)) => b.children(logo)
                    .child(div().min_w_0().truncate().child(name))
                    .when_some(group.filter(|_| self.width > Width::Compact), |b, group| {
                        b.child(div().flex_none().text_color(t.muted_foreground).child("\u{b7}"))
                            .child(div().min_w_0().truncate().text_color(t.muted_foreground).child(group))
                    }),
            })
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, Focusable as _, KeyUpEvent, Keystroke, Modifiers, Pixels, Point, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext, point, px, size};

    use super::*;

    /// A pane: something focusable, the trigger, and the selector over both.
    struct Pane { selector: Entity<ModelSelector>, field: FocusHandle, wheel: usize, events: Vec<ModelSelectorEvent>, _events: Subscription }

    impl Render for Pane {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let width = Width::of(window.viewport_size().width, window.rem_size());
            div().size_full().relative().track_focus(&self.field)
                .on_scroll_wheel(cx.listener(|this, _, _, _| this.wheel += 1))
                .child(div().flex().child(self.selector.read(cx).trigger(width)))
                .child(self.selector.clone())
        }
    }

    impl gpui::Focusable for Pane {
        fn focus_handle(&self, _: &App) -> FocusHandle { self.field.clone() }
    }

    fn model(id: &str, name: &str) -> Model { Model { id: id.to_owned().into(), name: name.to_owned().into(), detail: None } }

    fn groups() -> Vec<ModelGroup> {
        let group = |id: &str, label: &str, models, note| ModelGroup { id: id.to_owned().into(), label: label.to_owned().into(), logo: None, models, note };
        vec![
            group("claude", "Claude Code", vec![model("fable", "Fable"), model("opus", "Opus"), model("sonnet", "Sonnet")], None),
            group("codex", "Codex", vec![model("gpt-5.5", "GPT-5.5"), model("gpt-5.5-mini", "GPT-5.5 Mini")], None),
            group("api", "Acme API", vec![], Some(GroupNote { text: "No key".into(), action: Some("Set API key".into()) })),
            group("off", "Offline", vec![], Some(GroupNote { text: "Not signed in".into(), action: None })),
        ]
    }

    fn pane(cx: &mut TestAppContext, height: f32) -> (Entity<Pane>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_base::init(cx);
            cx.set_reduce_motion(true);
        });
        let (pane, cx) = cx.add_window_view(|window, cx| {
            window.set_rem_size(px(13.));
            let selector = cx.new(|cx| {
                let mut selector = ModelSelector::new(window, cx);
                selector.set_groups(groups(), cx);
                selector.set_selected(Some(("claude".into(), "opus".into())), cx);
                selector
            });
            let _events = cx.subscribe(&selector, |pane: &mut Pane, _, event: &ModelSelectorEvent, _| pane.events.push(event.clone()));
            Pane { selector, field: cx.focus_handle(), wheel: 0, events: vec![], _events }
        });
        cx.simulate_resize(size(px(560.), px(height)));
        cx.update(|window, cx| {
            window.activate_window();
            pane.read(cx).field.clone().focus(window, cx);
        });
        cx.run_until_parked();
        (pane, cx)
    }

    fn open(pane: &Entity<Pane>, cx: &mut VisualTestContext) {
        let selector = cx.read(|cx| pane.read(cx).selector.clone());
        cx.update(|window, cx| selector.update(cx, |s, cx| s.open(window, cx)));
        cx.run_until_parked();
    }

    fn highlighted(pane: &Entity<Pane>, cx: &mut VisualTestContext) -> String {
        cx.read(|cx| {
            let command = pane.read(cx).selector.read(cx).command.read(cx);
            command.highlighted().map_or_else(String::new, |(_, item)| item.replace('\0', ""))
        })
    }

    fn is_open(pane: &Entity<Pane>, cx: &mut VisualTestContext) -> bool { cx.read(|cx| pane.read(cx).selector.read(cx).is_open(cx)) }

    fn events(pane: &Entity<Pane>, cx: &mut VisualTestContext) -> Vec<ModelSelectorEvent> {
        pane.update(cx, |pane, _| std::mem::take(&mut pane.events))
    }

    fn field_focused(pane: &Entity<Pane>, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| pane.read(cx).focus_handle(cx).is_focused(window))
    }

    fn center(cx: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
        cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} not drawn")).center()
    }

    const CLOSED: ModelSelectorEvent = ModelSelectorEvent::Closed;

    fn chose(group: &str, model: &str) -> ModelSelectorEvent {
        ModelSelectorEvent::Select { group: group.to_owned().into(), model: model.to_owned().into() }
    }

    #[gpui::test]
    fn keys_move_and_choose_like_cmdk(cx: &mut TestAppContext) {
        let (pane, cx) = pane(cx, 520.);
        open(&pane, cx);
        let script = [("", "fable"), ("up", "fable"), ("down", "opus"), ("ctrl-n", "sonnet"), ("ctrl-j", "gpt-5.5"), ("ctrl-p", "sonnet"),
            ("ctrl-k", "opus"), ("end", "note"), ("down", "note"), ("home", "fable"), ("alt-down", "gpt-5.5"), ("alt-down", "note"),
            ("alt-up", "gpt-5.5"), ("alt-up", "fable")];
        for (keys, want) in script {
            if !keys.is_empty() { cx.simulate_keystrokes(keys); }
            assert_eq!(highlighted(&pane, cx), want, "after {keys}");
        }
        cx.simulate_keystrokes("down enter");
        assert!(!is_open(&pane, cx));
        assert_eq!(events(&pane, cx), [chose("claude", "opus"), CLOSED]);
        assert!(field_focused(&pane, cx), "focus returns to where it was");
    }

    #[gpui::test]
    fn typing_filters_ranks_and_reselects(cx: &mut TestAppContext) {
        let (pane, cx) = pane(cx, 520.);
        open(&pane, cx);
        cx.simulate_input("son");
        assert_eq!(highlighted(&pane, cx), "sonnet");
        assert!(cx.debug_bounds("command-item-claude-fable").is_none());
        // The group's label finds its models, best first.
        cx.simulate_keystrokes("secondary-a backspace");
        cx.simulate_input("codex");
        assert_eq!(highlighted(&pane, cx), "gpt-5.5");
        assert!(cx.debug_bounds("command-item-codex-gpt-5.5-mini").is_some());
        assert!(cx.debug_bounds("command-item-claude-opus").is_none());
        cx.simulate_keystrokes("secondary-a backspace");
        cx.simulate_input("zzz");
        assert_eq!(highlighted(&pane, cx), "");
        cx.simulate_keystrokes("enter down");
        assert!(is_open(&pane, cx));
        assert!(events(&pane, cx).is_empty());
        // Reopening starts from an empty search.
        cx.simulate_keystrokes("escape");
        assert_eq!(events(&pane, cx), [CLOSED]);
        open(&pane, cx);
        assert_eq!(highlighted(&pane, cx), "fable");
    }

    #[gpui::test]
    fn note_rows_choose_only_with_an_action(cx: &mut TestAppContext) {
        let (pane, cx) = pane(cx, 520.);
        open(&pane, cx);
        cx.simulate_keystrokes("end enter");
        assert_eq!(events(&pane, cx), [ModelSelectorEvent::Note { group: "api".into() }, CLOSED]);
        open(&pane, cx);
        cx.simulate_input("signed");
        assert_eq!(highlighted(&pane, cx), "", "a note without an action is shown, not chosen");
        cx.simulate_keystrokes("enter");
        assert!(is_open(&pane, cx));
    }

    #[gpui::test]
    fn pointer_selects_on_movement_only_and_click_chooses(cx: &mut TestAppContext) {
        let (pane, cx) = pane(cx, 240.);
        open(&pane, cx);
        let opus = center(cx, "command-item-claude-opus");
        cx.simulate_mouse_move(opus, None, Modifiers::none());
        assert_eq!(highlighted(&pane, cx), "opus");
        // Scrolling under a still pointer keeps the highlight, and the pane sees no wheel.
        cx.simulate_keystrokes("home");
        cx.simulate_event(ScrollWheelEvent { position: opus, delta: ScrollDelta::Pixels(point(px(0.), px(-64.))), ..Default::default() });
        cx.run_until_parked();
        assert_eq!(highlighted(&pane, cx), "fable");
        for outside in [point(px(4.), px(4.)), center(cx, "command-dialog")] {
            cx.simulate_event(ScrollWheelEvent { position: outside, delta: ScrollDelta::Pixels(point(px(0.), px(-900.))), ..Default::default() });
        }
        assert_eq!(cx.read(|cx| pane.read(cx).wheel), 0);
        let last = center(cx, "command-item-api-\0note");
        cx.simulate_click(last, Modifiers::none());
        assert_eq!(events(&pane, cx), [ModelSelectorEvent::Note { group: "api".into() }, CLOSED]);
    }

    #[gpui::test]
    fn small_panes_cap_the_dialog_and_keys_scroll_it(cx: &mut TestAppContext) {
        let (pane, cx) = pane(cx, 240.);
        cx.simulate_resize(size(px(280.), px(240.)));
        open(&pane, cx);
        let dialog = cx.debug_bounds("command-dialog").unwrap();
        assert!(dialog.left() >= px(15.) && dialog.right() <= px(265.), "{dialog:?}");
        assert!(dialog.top() >= px(14.) && dialog.bottom() <= px(226.), "{dialog:?}");
        // The list shows between the search field and the dialog's bottom edge.
        let (top, bottom) = (dialog.top() + px(50.), dialog.bottom() - px(1.));
        for (keys, row) in [("end", "command-item-api-\0note"), ("home", "command-item-claude-fable")] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            let row_bounds = cx.debug_bounds(row).unwrap();
            assert!(row_bounds.top() >= top && row_bounds.bottom() <= bottom, "{keys}: {row_bounds:?} outside {top:?}..{bottom:?}");
        }
    }

    #[gpui::test]
    fn trigger_opens_overlay_closes_and_focus_is_trapped(cx: &mut TestAppContext) {
        let (pane, cx) = pane(cx, 520.);
        let trigger = center(cx, "model-trigger");
        cx.simulate_click(trigger, Modifiers::none());
        assert!(is_open(&pane, cx));
        // Tab goes to the close button and back, never to the pane.
        cx.simulate_keystrokes("tab");
        cx.simulate_keystrokes("down");
        assert_eq!(highlighted(&pane, cx), "fable", "keys belong to the search field");
        cx.simulate_keystrokes("shift-tab down");
        assert_eq!(highlighted(&pane, cx), "opus");
        cx.simulate_click(point(px(4.), px(4.)), Modifiers::none());
        assert!(!is_open(&pane, cx));
        assert_eq!(events(&pane, cx), [CLOSED]);
        let on_trigger = cx.update(|window, cx| pane.read(cx).selector.read(cx).trigger.is_focused(window));
        assert!(on_trigger);
        // Escape from the close button closes too.
        // A keyboard click lands when the key comes up.
        cx.simulate_keystrokes("enter");
        cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
        assert!(is_open(&pane, cx), "Enter on the focused trigger opens");
        cx.simulate_keystrokes("tab escape");
        assert!(!is_open(&pane, cx));
    }

    #[gpui::test]
    fn dialog_zooms_in_and_stays_for_its_exit(cx: &mut TestAppContext) {
        let (pane, cx) = pane(cx, 520.);
        cx.update(|_, cx| cx.set_reduce_motion(false));
        let frame = |cx: &mut VisualTestContext, ms| {
            cx.executor().advance_clock(std::time::Duration::from_millis(ms));
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            cx.debug_bounds("command-dialog").map(|b| f32::from(b.size.width))
        };
        open(&pane, cx);
        let start = frame(cx, 0).unwrap();
        let end = frame(cx, 250).unwrap();
        assert!(start < end - 20., "zoom-95: {start} to {end}");
        assert_eq!(end, 530.);
        cx.simulate_keystrokes("escape");
        assert!(!is_open(&pane, cx));
        assert!(frame(cx, 50).is_some(), "still drawn while it fades out");
        assert!(frame(cx, 250).is_none());
    }
}
