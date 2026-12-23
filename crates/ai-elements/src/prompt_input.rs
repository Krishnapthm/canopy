//! AI Elements' `PromptInput`: an `InputGroup` with attachment chips on top, an auto-growing
//! textarea and a footer of tools and the submit button. [`PromptLayout::Inline`] puts the submit
//! button beside the text and the tools under the box.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, ClipboardEntry, Context, Edges, Entity, EntityInputHandler as _, EventEmitter,
    ExternalPaths, FocusHandle, Focusable, FontWeight, Image, IntoElement, KeyDownEvent, MouseButton, Pixels, Render, Role,
    SharedString, Subscription, Window, canvas, div, prelude::*,
};
use gpui_base::input::{Backspace, Enter, InputEditorStyle, InputEvent, MoveDown, MoveUp, Paste, Textarea, TextareaState};
use gpui_base::motion::Presence;
use gpui_base::transition;

use crate::theme::{RADIUS_LG, RADIUS_MD};
use crate::{Attachment, Attachments, Button, ButtonSize, Icon, Menu, MenuEvent, MenuItem, Spinner, Tokens, Variant, Width, color_transition, css_transition, ring, shadow_xs, u};

/// The AI SDK's `ChatStatus`, which picks the submit button's icon and what it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PromptStatus { #[default] Ready, Submitted, Streaming, Error }

impl PromptStatus {
    /// Whether an answer is on its way, so the button stops it.
    pub fn generating(self) -> bool { matches!(self, Self::Submitted | Self::Streaming) }
}

/// Where the submit button and the tools sit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PromptLayout {
    /// The original's: both in a footer inside the box.
    #[default] Stacked,
    /// A filled box one line high with the button at the right of the text, and the "+" button
    /// and tools in a row under it, at its two ends.
    Inline,
}

/// What the person asked for. The host owns what happens next.
#[derive(Clone, Debug, PartialEq)]
pub enum PromptEvent {
    /// Send this. The input keeps both until the host calls [`PromptInput::clear`], so a failed send loses nothing.
    Submit { text: SharedString, attachments: Vec<Attachment> },
    Stop,
    /// Open the file picker and answer with [`PromptInput::add_attachments`].
    PickFiles,
    /// A menu item other than [`MenuItem::ATTACH`].
    Menu(SharedString),
    /// An image on the clipboard: save it and answer with [`PromptInput::add_attachments`].
    PasteImage(Image),
}

type Tools = Rc<dyn Fn(Width, &mut Window, &mut App) -> Vec<AnyElement>>;

/// Where things were drawn last, which places the menu inside the pane.
#[derive(Clone, Copy, Default)]
struct Geometry {
    root: Bounds<Pixels>,
    trigger: Bounds<Pixels>,
    /// The pane's clip around the composer, which plays the page's viewport.
    pane: Bounds<Pixels>,
}

struct OpenMenu {
    view: Entity<Menu>,
    /// The element focused when it opened, which gets focus back.
    return_focus: Option<FocusHandle>,
    /// Still drawn while it fades out.
    closing: bool,
    _events: Subscription,
}

/// The chat composer. It owns the draft text and attachments; the host owns the conversation.
pub struct PromptInput {
    input: Entity<TextareaState>,
    attachments: Vec<Attachment>,
    /// The messages Up and Down walk, oldest first.
    history: Vec<SharedString>,
    /// The history entry last shown and the draft it covers. It only counts while the text is
    /// still that entry: once edited, the text is the draft.
    recall: Option<(usize, SharedString)>,
    names: bool,
    status: PromptStatus,
    disabled: bool,
    submit_while_streaming: bool,
    width: Width,
    layout: PromptLayout,
    items: Vec<MenuItem>,
    tools: Option<Tools>,
    menu: Option<OpenMenu>,
    geometry: Rc<Cell<Geometry>>,
    _events: Subscription,
}

impl EventEmitter<PromptEvent> for PromptInput {}

impl Focusable for PromptInput {
    fn focus_handle(&self, cx: &App) -> FocusHandle { self.input.focus_handle(cx) }
}

const PLACEHOLDER: &str = "What would you like to know?";

impl PromptInput {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // One to nine rows: nine overflow `max-h-48`, so the box stops at 192 and scrolls.
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 9).submit_on_enter(true).placeholder(PLACEHOLDER));
        let events = cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::PressEnter { shift: false, .. } => this.submit(cx),
            // The submit button and Backspace depend on whether there is text.
            InputEvent::Change => cx.notify(),
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
            InputEvent::PressEnter { shift: true, .. } | InputEvent::PasteWithoutText | InputEvent::GutterQuote { .. } => {}
        });
        Self {
            input, attachments: vec![], history: vec![], recall: None, names: true, status: PromptStatus::Ready, disabled: false, submit_while_streaming: false,
            width: Width::Regular, layout: PromptLayout::default(), items: vec![MenuItem::add_attachments()], tools: None, menu: None, geometry: Rc::default(), _events: events,
        }
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.into();
        self.input.update(cx, |input, cx| input.set_placeholder(text, window, cx));
    }

    pub fn set_status(&mut self, status: PromptStatus, cx: &mut Context<Self>) {
        if self.status != status { self.status = status; cx.notify(); }
    }

    pub fn set_layout(&mut self, layout: PromptLayout, cx: &mut Context<Self>) {
        self.layout = layout;
        cx.notify();
    }

    /// Turns the textarea and every button off.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled { return; }
        self.disabled = disabled;
        if disabled { self.menu = None; }
        self.input.update(cx, |input, cx| input.set_disabled(disabled, cx));
        cx.notify();
    }

    /// Lets Enter send while an answer is generating, for agents that take steering. The button still stops.
    pub fn set_submit_while_streaming(&mut self, on: bool) { self.submit_while_streaming = on; }

    /// The pane's size class, handed to [`PromptInput::tools`].
    pub fn set_width(&mut self, width: Width, cx: &mut Context<Self>) {
        if self.width != width { self.width = width; cx.notify(); }
    }

    /// Whether chips show file names; the chatbot example does not.
    pub fn set_attachment_names(&mut self, names: bool, cx: &mut Context<Self>) { self.names = names; cx.notify(); }

    /// The action menu's entries. With none, the "+" button is not drawn.
    pub fn set_menu(&mut self, items: Vec<MenuItem>, cx: &mut Context<Self>) {
        self.items = items;
        self.menu = None;
        cx.notify();
    }

    /// Extra footer controls after the "+" button. Each should be able to shrink (`min_w_0`).
    pub fn tools(&mut self, tools: impl Fn(Width, &mut Window, &mut App) -> Vec<AnyElement> + 'static, cx: &mut Context<Self>) {
        self.tools = Some(Rc::new(tools));
        cx.notify();
    }

    /// Replaces the draft, with the caret at its end as a browser leaves a textarea.
    pub fn set_text(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text: SharedString = text.into();
        self.input.update(cx, |input, cx| {
            input.set_value(String::new(), window, cx);
            input.insert(text, window, cx);
        });
        cx.notify();
    }

    /// What Up and Down walk, oldest first; empty ones and repeats in a row are left out. A recalled
    /// entry gives way to the draft when the history under it changes.
    pub fn set_history(&mut self, mut history: Vec<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        history.retain(|text| !text.is_empty());
        history.dedup();
        if history == self.history { return; }
        if let Some((_, draft)) = self.recalled(cx) { self.set_text(draft, window, cx); }
        (self.history, self.recall) = (history, None);
    }

    fn recalled(&self, cx: &App) -> Option<(usize, SharedString)> {
        let text = self.text(cx);
        self.recall.clone().filter(|(at, _)| self.history.get(*at) == Some(&text))
    }

    /// Up (`older`) on the first visual line shows the message before, Down on the last the one
    /// after, and past the newest the draft. Anywhere else the arrow stays the textarea's.
    fn walk(&mut self, older: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || self.input.update(cx, |input, cx| input.marked_text_range(window, cx)).is_some() { return; }
        let input = self.input.read(cx);
        if !input.selected_range().is_empty() || !input.caret_on_edge_row(older) { return; }
        let (at, draft) = match (self.recalled(cx), older) {
            (None, true) if !self.history.is_empty() => (self.history.len() - 1, self.text(cx)),
            (Some((at, draft)), true) if at > 0 => (at - 1, draft),
            (Some((at, draft)), false) => (at + 1, draft),
            _ => return,
        };
        let text = self.history.get(at).unwrap_or(&draft).clone();
        self.recall = (at < self.history.len()).then_some((at, draft));
        self.set_text(text, window, cx);
        cx.stop_propagation();
    }

    pub fn text(&self, cx: &App) -> SharedString { self.input.read(cx).value() }

    pub fn attachments(&self) -> &[Attachment] { &self.attachments }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn add_attachments(&mut self, attachments: Vec<Attachment>, cx: &mut Context<Self>) {
        self.attachments.extend(attachments);
        cx.notify();
    }

    fn remove_attachment(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        self.attachments.retain(|a| a.id != *id);
        cx.notify();
    }

    /// Empties the text and the attachments: call it once a [`PromptEvent::Submit`] is accepted.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.attachments.clear();
        self.recall = None;
        self.input.update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    pub fn menu_open(&self) -> bool { self.menu.as_ref().is_some_and(|menu| !menu.closing) }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let steering = self.submit_while_streaming || !self.status.generating();
        if self.disabled || !steering || (text.is_empty() && self.attachments.is_empty()) { return; }
        cx.emit(PromptEvent::Submit { text, attachments: self.attachments.clone() });
    }

    fn click_submit(&mut self, cx: &mut Context<Self>) {
        if self.status.generating() { cx.emit(PromptEvent::Stop) } else { self.submit(cx) }
    }

    fn open_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.items.clone();
        let view = cx.new(|cx| Menu::new(items, keyboard, cx));
        let events = cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
            MenuEvent::Select(id) => {
                this.close_menu(window, cx);
                cx.emit(if id == MenuItem::ATTACH { PromptEvent::PickFiles } else { PromptEvent::Menu(id.clone()) });
            }
            MenuEvent::Dismiss => this.close_menu(window, cx),
        });
        let return_focus = window.focused(cx);
        window.focus(&view.focus_handle(cx), cx);
        self.menu = Some(OpenMenu { view, return_focus, closing: false, _events: events });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.as_mut().filter(|menu| !menu.closing) else { return };
        menu.closing = true;
        if let Some(focus) = &menu.return_focus { window.focus(focus, cx); }
        cx.notify();
    }

    fn toggle_menu(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu_open() { self.close_menu(window, cx) } else { self.open_menu(event.is_keyboard(), window, cx) }
    }

    /// Takes files and images off the clipboard before the textarea pastes text.
    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let Some(clipboard) = cx.read_from_clipboard().filter(|_| !self.disabled) else { return };
        let (mut files, mut images) = (vec![], vec![]);
        for entry in clipboard.entries {
            match entry {
                ClipboardEntry::ExternalPaths(paths) => files.extend(paths.paths().iter().map(Attachment::from_path)),
                ClipboardEntry::Image(image) => images.push(image),
                ClipboardEntry::String(_) => {}
            }
        }
        if files.is_empty() && images.is_empty() { return; }
        cx.stop_propagation();
        // A copied file can carry its picture too; the file is the better attachment.
        if files.is_empty() {
            for image in images { cx.emit(PromptEvent::PasteImage(image)); }
        } else {
            self.add_attachments(files, cx);
        }
    }

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled && self.input.read(cx).text().len() == 0 && self.attachments.pop().is_some() {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Enter that ends an IME composition is the IME's, never a submit.
    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.update(cx, |input, cx| input.marked_text_range(window, cx)).is_some() { cx.stop_propagation(); }
    }

    /// The "+" button, which opens the menu.
    fn trigger(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let geometry = self.geometry.clone();
        div().relative().flex_none()
            .child(canvas(move |bounds, _, _| {
                let mut g = geometry.get();
                g.trigger = bounds;
                geometry.set(g);
            }, |_, _, _, _| {}).absolute().inset_0())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "down" && !this.menu_open() && !this.disabled {
                    this.open_menu(true, window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(Button::new("prompt-menu").variant(Variant::Ghost).size(ButtonSize::IconSm).disabled(self.disabled)
                .label("Add attachment").on_click(cx.listener(Self::toggle_menu)).child(Icon::new("plus")))
    }

    fn submit_button(&self, variant: Variant, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let icon = match self.status {
            PromptStatus::Ready => Icon::new("corner-down-left").into_any_element(),
            PromptStatus::Submitted => Spinner::new().into_any_element(),
            PromptStatus::Streaming => Icon::new("square").into_any_element(),
            PromptStatus::Error => Icon::new("x").into_any_element(),
        };
        Button::new("prompt-submit").variant(variant).size(ButtonSize::IconSm).disabled(self.disabled)
            .label(if self.status.generating() { "Stop" } else { "Submit" })
            .on_click(cx.listener(|this, _, _, cx| this.click_submit(cx))).child(icon)
    }

    /// The menu, placed below the trigger, or above it when the pane has no room below.
    fn menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let presence = Presence::new("prompt-menu-presence", !menu.closing).transition(css_transition(150)).sample(window, cx);
        if !presence.should_render() {
            self.menu = None;
            return None;
        }
        let (view, closing) = (menu.view.clone(), menu.closing);
        let g = self.geometry.get();
        let rem = window.rem_size();
        let gap = u(4.).to_pixels(rem);
        let height = u(MenuItem::menu_height(self.items.len())).to_pixels(rem);
        let (below, above) = (g.pane.bottom() - g.trigger.bottom(), g.trigger.top() - g.pane.top());
        let flip = below < height + gap && above > below;
        // Enter slides from the trigger's side; leaving only fades.
        let slide = u(8.).to_pixels(rem) * (1. - presence.progress) * if closing { 0. } else { 1. };
        // Covers the pane while open, so a press outside closes the menu and does nothing else.
        let layer = (!closing).then(|| div().absolute().occlude()
            .left(g.pane.left() - g.root.left()).top(g.pane.top() - g.root.top()).w(g.pane.size.width).h(g.pane.size.height)
            .on_any_mouse_down(|_, window, _| window.prevent_default()));
        let panel = div().absolute().left(g.trigger.left() - g.root.left()).opacity(presence.progress)
            .map(|d| if flip { d.bottom(g.root.bottom() - g.trigger.top() + gap - slide) } else { d.top(g.trigger.bottom() - g.root.top() + gap - slide) })
            .child(view);
        Some(div().absolute().inset_0().children(layer).child(panel).into_any_element())
    }
}

impl Render for PromptInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        let rem = window.rem_size();
        let pad = u(12.).to_pixels(rem);
        // Stacked, the footer is right under the text.
        let bottom = if self.layout == PromptLayout::Inline { pad } else { u(4.).to_pixels(rem) };
        self.input.update(cx, |input, _| {
            input.set_editor_paddings(Edges { bottom, ..Edges::all(pad) });
            input.set_editor_style(InputEditorStyle {
                foreground: t.foreground, muted_foreground: t.muted_foreground, caret: t.foreground, selection: t.selection,
                ..Default::default()
            });
        });
        let focused = self.input.focus_handle(cx).is_focused(window);
        let border = transition("prompt-border", if focused { t.ring } else { t.input }, color_transition(), window, cx);
        let glow = transition("prompt-ring", t.ring.opacity(if focused { 0.5 } else { 0. }), color_transition(), window, cx);

        let focus_input = cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
            // A button or other focusable target under the pointer keeps its focus.
            if !window.default_prevented() && !this.disabled {
                this.focus(window, cx);
                window.prevent_default();
            }
        });
        let addon = || div().flex().w_full().items_center().px(u(12.)).pt(u(6.)).pb(u(12.)).gap(u(4.)).cursor_text()
            .text_size(u(14.)).line_height(u(20.)).font_weight(FontWeight::MEDIUM).text_color(t.muted_foreground);

        let header = addon().flex_wrap().on_mouse_down(MouseButton::Left, focus_input).when(!self.attachments.is_empty(), |d| {
            let this = cx.entity().downgrade();
            d.child(Attachments::new(self.attachments.clone()).names(self.names).on_remove(move |id, _, cx| {
                this.update(cx, |this, cx| this.remove_attachment(id, cx)).ok();
            }))
        });

        let extra = self.tools.clone().map(|tools| tools(self.width, window, cx)).unwrap_or_default();
        let trigger = (!self.items.is_empty()).then(|| self.trigger(cx).into_any_element());
        let focus_footer = cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
            if !window.default_prevented() && !this.disabled {
                this.focus(window, cx);
                window.prevent_default();
            }
        });
        let inline = self.layout == PromptLayout::Inline;
        // Quiet until there is something to send or stop.
        let variant = if inline && !self.status.generating() && self.text(cx).is_empty() && self.attachments.is_empty() { Variant::Ghost } else { Variant::Default };
        let submit = div().flex_none().debug_selector(|| "prompt-submit".into()).child(self.submit_button(variant, cx));
        let textarea = div().flex().flex_col().w_full().max_h(u(192.)).text_size(u(14.)).line_height(u(20.)).text_color(t.foreground);

        let group = div().id("prompt-input-group").role(Role::Group)
            .flex().flex_col().w_full().min_w_0()
            // The footer's hover cards reach above the box, so only the inline box clips.
            .when(inline, |d| d.overflow_hidden())
            .rounded(u(if inline { RADIUS_LG + 2. } else { RADIUS_MD })).border_1().border_color(border)
            // Opaque, as GPUI paints a shadow under the whole box and CSS only outside it.
            .bg(if inline { t.muted } else if t.dark { t.background.blend(t.input.opacity(0.3)) } else { t.background })
            .shadow(vec![ring(glow, rem), shadow_xs(rem)])
            .capture_action(cx.listener(Self::paste))
            .capture_action(cx.listener(Self::backspace))
            .capture_action(cx.listener(Self::enter))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| this.walk(true, window, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| this.walk(false, window, cx)))
            // The textarea reports a sending Enter and lets it through; unclaimed, it would type a newline.
            .on_action(|_: &Enter, _, _| {})
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if !this.disabled { this.add_attachments(paths.paths().iter().map(Attachment::from_path).collect(), cx); }
            }));
        let footer = || addon().justify_between().debug_selector(|| "prompt-footer".into()).on_mouse_down(MouseButton::Left, focus_footer);
        let row = |items: Vec<AnyElement>| div().flex().min_w_0().items_center().gap(u(4.)).children(items);
        let body = if inline {
            let box_ = group.when(!self.attachments.is_empty(), |d| d.child(header.pt(u(12.)).pb(u(0.))))
                .child(div().flex().w_full().items_end()
                    // One line is 44: 12 above and below 20 of text, and the 32 px button centered in it.
                    .child(textarea.min_w_0().flex_1().min_h(u(44.)).child(Textarea::new(&self.input)))
                    .child(submit.mr(u(5.)).mb(u(5.))));
            let under = footer().px(u(0.)).pt(u(4.)).pb(u(0.)).debug_selector(|| "prompt-under".into())
                .child(row(trigger.into_iter().collect()).flex_none())
                .child(row(extra).justify_end());
            div().flex().flex_col().w_full().min_w_0().child(box_).child(under).into_any_element()
        } else {
            group.when(!self.attachments.is_empty(), |d| d.child(header.pb(u(0.))))
                .child(textarea.child(Textarea::new(&self.input)))
                .child(footer().pt(u(4.)).pb(u(8.)).child(row(trigger.into_iter().chain(extra).collect())).child(submit))
                .into_any_element()
        };

        let geometry = self.geometry.clone();
        div().relative().flex().flex_col().w_full().min_w_0().font_family(t.font_sans.clone())
            .child(canvas(move |bounds, window, _| {
                let mut g = geometry.get();
                (g.root, g.pane) = (bounds, window.content_mask().bounds);
                geometry.set(g);
            }, |_, _, _, _| {}).absolute().inset_0())
            .child(body)
            .children(self.menu(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{ClipboardItem, FileDropEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext, point, px, size};

    use super::*;

    /// The composer 16 px into a 560x260 pane at 100% zoom, so CSS positions are window positions.
    struct Pane(Entity<PromptInput>);
    impl Render for Pane {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().p(u(16.)).child(self.0.clone())
        }
    }

    type Events = Rc<RefCell<Vec<PromptEvent>>>;

    fn open(cx: &mut TestAppContext) -> (Entity<PromptInput>, Events, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_base::init(cx);
            cx.set_reduce_motion(true);
        });
        let events = Events::default();
        let (pane, cx) = cx.add_window_view(|window, cx| {
            window.set_rem_size(px(13.));
            Pane(cx.new(|cx| PromptInput::new(window, cx)))
        });
        let input = pane.read_with(cx, |pane, _| pane.0.clone());
        cx.simulate_resize(size(px(560.), px(260.)));
        let seen = events.clone();
        cx.update(|window, cx| {
            cx.subscribe(&input, move |_, event: &PromptEvent, _| seen.borrow_mut().push(event.clone())).detach();
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        cx.run_until_parked();
        (input, events, cx)
    }

    fn submits(events: &Events) -> Vec<String> {
        events.borrow().iter().filter_map(|e| match e { PromptEvent::Submit { text, .. } => Some(text.to_string()), _ => None }).collect()
    }

    fn text(input: &Entity<PromptInput>, cx: &mut VisualTestContext) -> String {
        input.read_with(cx, |input, cx| input.text(cx).to_string())
    }

    fn textarea_focused(input: &Entity<PromptInput>, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| input.focus_handle(cx).is_focused(window))
    }

    fn click(cx: &mut VisualTestContext, x: f32, y: f32) {
        cx.simulate_click(point(px(x), px(y)), Modifiers::default());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn enter_submits_and_shift_enter_breaks_the_line(cx: &mut TestAppContext) {
        let (input, events, cx) = open(cx);
        cx.simulate_keystrokes("enter");
        assert!(events.borrow().is_empty(), "nothing to send");
        cx.simulate_input("one");
        cx.simulate_keystrokes("shift-enter");
        cx.simulate_input("two");
        cx.simulate_keystrokes("enter");
        assert_eq!(submits(&events), ["one\ntwo"]);
        assert_eq!(text(&input, cx), "one\ntwo", "kept until the host accepts it");
        cx.update(|window, cx| input.update(cx, |input, cx| input.clear(window, cx)));
        assert_eq!(text(&input, cx), "");
    }

    #[gpui::test]
    fn enter_is_ignored_while_disabled_or_generating_unless_steering(cx: &mut TestAppContext) {
        let (input, events, cx) = open(cx);
        cx.simulate_input("go");
        for status in [PromptStatus::Submitted, PromptStatus::Streaming] {
            input.update(cx, |input, cx| input.set_status(status, cx));
            cx.simulate_keystrokes("enter");
        }
        assert!(submits(&events).is_empty());
        assert_eq!(text(&input, cx), "go", "no newline either");
        input.update(cx, |input, _| input.set_submit_while_streaming(true));
        cx.simulate_keystrokes("enter");
        assert_eq!(submits(&events), ["go"]);
        input.update(cx, |input, cx| { input.set_status(PromptStatus::Error, cx); input.set_disabled(true, cx) });
        cx.simulate_keystrokes("enter");
        click(cx, 515., 73.);
        assert_eq!(submits(&events).len(), 1);
    }

    #[gpui::test]
    fn the_button_stops_while_generating_and_submits_otherwise(cx: &mut TestAppContext) {
        let (input, events, cx) = open(cx);
        cx.simulate_input("go");
        cx.run_until_parked();
        click(cx, 515., 73.);
        assert_eq!(submits(&events), ["go"]);
        input.update(cx, |input, cx| { input.set_submit_while_streaming(true); input.set_status(PromptStatus::Streaming, cx) });
        cx.run_until_parked();
        click(cx, 515., 73.);
        assert_eq!(events.borrow().last(), Some(&PromptEvent::Stop));
    }

    #[gpui::test]
    fn up_and_down_walk_the_history_and_give_the_draft_back(cx: &mut TestAppContext) {
        let (input, _, cx) = open(cx);
        cx.update(|window, cx| input.update(cx, |input, cx| input.set_history(
            ["one", "two\nlines", "two\nlines", "", "three"].map(Into::into).into(), window, cx)));
        cx.simulate_input("draft");
        for (key, shown) in [("up", "three"), ("up", "two\nlines"),
            // Inside the message the arrow moves the caret, and at its first line it walks on.
            ("up", "two\nlines"), ("up", "one"), ("up", "one"),
            ("down", "two\nlines"), ("down", "three"), ("down", "draft"), ("down", "draft")] {
            cx.simulate_keystrokes(key);
            assert_eq!(text(&input, cx), shown, "{key}");
        }
        // Editing a recalled message makes it the draft.
        cx.simulate_keystrokes("up");
        cx.simulate_input("!");
        cx.simulate_keystrokes("down");
        assert_eq!(text(&input, cx), "three!");
        cx.simulate_keystrokes("up down");
        assert_eq!(text(&input, cx), "three!");
        // A selection, Shift and a composing IME keep their arrows.
        cx.simulate_keystrokes("shift-up");
        assert_eq!(text(&input, cx), "three!", "shift selects");
        cx.simulate_keystrokes("up");
        assert_eq!(text(&input, cx), "three!", "a selection collapses");
        cx.update(|window, cx| input.read(cx).input.clone().update(cx, |textarea, cx| textarea.replace_and_mark_text_in_range(None, "ni", None, window, cx)));
        cx.simulate_keystrokes("up");
        assert_eq!(text(&input, cx), "nithree!", "composing");
    }

    #[gpui::test]
    fn another_thread_gives_the_draft_back(cx: &mut TestAppContext) {
        let (input, _, cx) = open(cx);
        let set = |history: &[&str], cx: &mut VisualTestContext| {
            let history: Vec<SharedString> = history.iter().map(|t| (*t).to_owned().into()).collect();
            cx.update(|window, cx| input.update(cx, |input, cx| input.set_history(history, window, cx)));
        };
        set(&["mine"], cx);
        cx.simulate_input("draft");
        cx.simulate_keystrokes("up");
        set(&["theirs"], cx);
        assert_eq!(text(&input, cx), "draft");
        cx.simulate_keystrokes("up");
        assert_eq!(text(&input, cx), "theirs");
    }

    #[gpui::test]
    fn a_one_line_draft_is_one_line_high(cx: &mut TestAppContext) {
        let (_, _, cx) = open(cx);
        // The border, 12 above and 4 below 20 of text, then 4, the 32 px buttons and 8.
        let height = cx.debug_bounds("prompt-footer").unwrap().bottom() - px(16.) + px(1.);
        assert_eq!(height, px(82.));
    }

    #[gpui::test]
    fn enter_during_ime_composition_never_submits(cx: &mut TestAppContext) {
        let (input, events, cx) = open(cx);
        cx.update(|window, cx| {
            let textarea = input.read(cx).input.clone();
            textarea.update(cx, |textarea, cx| textarea.replace_and_mark_text_in_range(None, "ni", None, window, cx));
        });
        cx.simulate_keystrokes("enter");
        assert!(events.borrow().is_empty());
        assert_eq!(text(&input, cx), "ni");
    }

    #[gpui::test]
    fn backspace_in_an_empty_draft_removes_the_last_attachment(cx: &mut TestAppContext) {
        let (input, _, cx) = open(cx);
        input.update(cx, |input, cx| input.add_attachments(vec![Attachment::from_path("a.txt"), Attachment::from_path("b.txt")], cx));
        cx.simulate_input("x");
        cx.simulate_keystrokes("backspace");
        assert_eq!(input.read_with(cx, |input, _| input.attachments().len()), 2);
        cx.simulate_keystrokes("backspace");
        assert_eq!(input.read_with(cx, |input, _| input.attachments().iter().map(|a| a.name.to_string()).collect::<Vec<_>>()), ["a.txt"]);
    }

    #[gpui::test]
    fn paste_takes_files_and_images_and_leaves_text_to_the_textarea(cx: &mut TestAppContext) {
        let (input, events, cx) = open(cx);
        cx.write_to_clipboard(ClipboardItem::new_string("hello".into()));
        cx.dispatch_action(Paste);
        assert_eq!(text(&input, cx), "hello");
        cx.write_to_clipboard(ClipboardItem { entries: vec![ClipboardEntry::ExternalPaths(ExternalPaths(["/tmp/a.png".into()].into_iter().collect()))] });
        cx.dispatch_action(Paste);
        assert_eq!(text(&input, cx), "hello", "the path is not typed");
        assert_eq!(input.read_with(cx, |input, _| input.attachments()[0].name.to_string()), "a.png");
        let image = Image::from_bytes(gpui::ImageFormat::Png, vec![1, 2, 3]);
        cx.write_to_clipboard(ClipboardItem::new_image(&image));
        cx.dispatch_action(Paste);
        assert_eq!(events.borrow().as_slice(), [PromptEvent::PasteImage(image)]);
    }

    #[gpui::test]
    fn dropped_files_attach(cx: &mut TestAppContext) {
        let (input, _, cx) = open(cx);
        let position = point(px(200.), px(60.));
        let paths = ExternalPaths(["/tmp/a.pdf".into()].into_iter().collect());
        cx.simulate_event(FileDropEvent::Entered { position, paths });
        cx.simulate_event(FileDropEvent::Submit { position });
        cx.run_until_parked();
        assert_eq!(input.read_with(cx, |input, _| input.attachments().len()), 1);
    }

    #[gpui::test]
    fn a_press_on_an_addon_focuses_the_textarea_and_a_button_keeps_its_own(cx: &mut TestAppContext) {
        let (input, _, cx) = open(cx);
        cx.update(|window, cx| window.blur(cx));
        click(cx, 300., 25.);
        assert!(textarea_focused(&input, cx), "header");
        cx.update(|window, cx| window.blur(cx));
        click(cx, 300., 73.);
        assert!(textarea_focused(&input, cx), "footer");
        input.update(cx, |input, cx| input.set_menu(vec![], cx));
        cx.run_until_parked();
        click(cx, 515., 73.);
        assert!(!textarea_focused(&input, cx), "the submit button");
    }

    #[gpui::test]
    fn the_menu_works_from_the_keyboard_and_returns_focus(cx: &mut TestAppContext) {
        let (input, events, cx) = open(cx);
        input.update(cx, |input, cx| input.set_menu(vec![
            MenuItem::add_attachments(), MenuItem::new("off", "Off").disabled(true), MenuItem::new("shot", "Screenshot"),
        ], cx));
        cx.run_until_parked();
        let highlighted = |input: &Entity<PromptInput>, cx: &mut VisualTestContext| {
            input.read_with(cx, |input, cx| input.menu.as_ref().and_then(|menu| menu.view.read(cx).highlighted()))
        };
        click(cx, 45., 73.);
        assert!(input.read_with(cx, |input, _| input.menu_open()));
        assert_eq!(highlighted(&input, cx), None, "opened by pointer");
        cx.simulate_keystrokes("down");
        assert_eq!(highlighted(&input, cx), Some(0));
        cx.simulate_keystrokes("down");
        assert_eq!(highlighted(&input, cx), Some(2), "skips the disabled row");
        cx.simulate_keystrokes("down");
        assert_eq!(highlighted(&input, cx), Some(2), "no wrap");
        cx.simulate_keystrokes("home");
        assert_eq!(highlighted(&input, cx), Some(0));
        cx.simulate_keystrokes("end escape");
        cx.run_until_parked();
        assert!(!input.read_with(cx, |input, _| input.menu_open()));
        // Focus is on the trigger again: ArrowDown reopens it with the first row highlighted.
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
        assert_eq!(highlighted(&input, cx), Some(0));
        cx.simulate_keystrokes("end enter");
        cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
        cx.run_until_parked();
        assert_eq!(events.borrow().as_slice(), [PromptEvent::Menu("shot".into())]);
        assert!(!input.read_with(cx, |input, _| input.menu_open()), "the key up does not click the trigger");
    }

    #[gpui::test]
    fn the_menu_picks_by_pointer_and_a_press_outside_only_closes_it(cx: &mut TestAppContext) {
        let (input, events, cx) = open(cx);
        click(cx, 45., 73.);
        click(cx, 515., 73.);
        assert!(!input.read_with(cx, |input, _| input.menu_open()));
        assert!(events.borrow().is_empty(), "submit under the layer is not pressed");
        click(cx, 45., 73.);
        click(cx, 45., 73.);
        assert!(!input.read_with(cx, |input, _| input.menu_open()), "the trigger closes it");
        click(cx, 45., 73.);
        // Below the trigger: 89 + 4, then border and padding.
        click(cx, 100., 114.);
        assert_eq!(events.borrow().as_slice(), [PromptEvent::PickFiles]);
    }

    #[gpui::test]
    fn the_menu_opens_above_when_the_pane_ends_below_the_trigger(cx: &mut TestAppContext) {
        let (input, events, cx) = open(cx);
        cx.simulate_resize(size(px(560.), px(110.)));
        click(cx, 45., 73.);
        assert!(input.read_with(cx, |input, _| input.menu_open()));
        // Above the trigger: 57 - 4 - 42, then border and padding.
        click(cx, 100., 32.);
        assert_eq!(events.borrow().as_slice(), [PromptEvent::PickFiles]);
    }
}
