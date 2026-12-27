//! `Message`, `MessageContent`, `MessageResponse` and `MessageAction`.

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, ElementId, Entity, IntoElement, RenderOnce, SharedString, TextRun, Window, div, font,
    prelude::*, relative,
};
use gpui_base::{Text, TextView, TextViewState, TextViewStyle};

use crate::code_block::Highlighter;
use crate::markdown::{Blocks, Ctx};
use crate::rich_text::RichText;
use crate::{Button, ButtonSize, Icon, Tokens, Variant, u};

/// Who wrote a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role { User, Assistant }

/// One entry of the thread; a person's sits on the right.
#[derive(IntoElement)]
pub struct Message { id: ElementId, role: Role, action: Option<MessageAction>, children: Vec<AnyElement> }

impl Message {
    pub fn new(id: impl Into<ElementId>, role: Role) -> Self { Self { id: id.into(), role, action: None, children: vec![] } }
    /// A button that shows while the pointer is over the message and takes no room of its own:
    /// left of a person's bubble, and in the gap under an answer's end.
    pub fn action(mut self, action: MessageAction) -> Self { self.action = Some(action); self }
}

impl ParentElement for Message {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

impl RenderOnce for Message {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let group = SharedString::from(self.id.to_string());
        let action = self.action.map(|action| {
            let selector = group.clone();
            div().flex_none().debug_selector(move || format!("{selector}-copy")).child(action.reveal(group.clone()))
        });
        let mut children = self.children;
        let row = div().id(self.id).w_full().min_w_0().flex().flex_col().gap(u(6.));
        match self.role {
            Role::User => {
                // The bubble is the last child; anything before it is what came with it.
                let last = action.and_then(|action| children.pop().map(|bubble| div().group(group).w_full().flex().justify_end()
                    .items_end().gap(u(6.)).child(action).child(bubble)));
                row.items_end().children(children).children(last)
            }
            // The button hangs 19 under the text, inside the group so the pointer reaches it.
            Role::Assistant => match action {
                Some(action) => row.group(group).relative().pb(u(19.)).mb(u(-19.)).children(children)
                    .child(div().absolute().right_0().bottom_0().child(action)),
                None => row.children(children),
            },
        }
    }
}

/// A message's body: a person's words in a filled bubble, the agent's on the page.
#[derive(IntoElement)]
pub struct MessageContent { role: Role, children: Vec<AnyElement> }

impl MessageContent {
    pub fn new(role: Role) -> Self { Self { role, children: vec![] } }
}

impl ParentElement for MessageContent {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

impl RenderOnce for MessageContent {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        div().min_w_0().flex().flex_col().gap(u(8.)).overflow_hidden().text_size(u(13.)).line_height(u(19.))
            .text_color(t.foreground).font_family(t.font_sans.clone())
            .map(|d| match self.role {
                Role::User => d.max_w(relative(0.85)).rounded(u(14.)).bg(t.selected).px(u(13.)).py(u(9.)),
                Role::Assistant => d.w_full(),
            })
            .children(self.children)
    }
}

/// The state [`MessageResponse`] draws: markdown that streams with `push_str`.
pub fn markdown(text: &str, cx: &mut App) -> Entity<TextViewState> { cx.new(|cx| TextViewState::markdown(text, cx)) }

/// An agent's (or person's) markdown, styled as streamdown draws it. The text is inert: links call
/// the host, images are never fetched, HTML is shown as written. Selecting and copying need
/// gpui-base's `TextSelectionLayer` in the window.
#[derive(IntoElement)]
pub struct MessageResponse { state: Entity<TextViewState>, plain: bool, ctx: Ctx }

impl MessageResponse {
    pub fn new(state: &Entity<TextViewState>) -> Self { Self { state: state.clone(), plain: false, ctx: Ctx::default() } }
    /// The text verbatim, no markdown.
    pub fn plain(mut self) -> Self { self.plain = true; self }
    /// A link was clicked; nothing opens unless the host does it.
    pub fn on_link(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self { self.ctx.on_link = Some(Rc::new(f)); self }
    /// Which inline code and link targets are files, and their full path for the hover. A click
    /// hands the text as written to [`MessageResponse::on_link`], which must check it again.
    pub fn files(mut self, file: impl Fn(&str) -> Option<SharedString> + 'static) -> Self { self.ctx.file = Some(Rc::new(file)); self }
    pub fn highlight(mut self, highlight: Highlighter) -> Self { self.ctx.highlight = Some(highlight); self }
    /// Shows the download buttons of tables and code; the host saves `(file name, text)`.
    pub fn on_download(mut self, f: impl Fn(&str, &str, &mut Window, &mut App) + 'static) -> Self { self.ctx.download = Some(Rc::new(f)); self }
    /// Shows a table's full screen button; the host shows the markdown table.
    pub fn on_expand_table(mut self, f: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self { self.ctx.expand = Some(Rc::new(f)); self }
}

impl RenderOnce for MessageResponse {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let id = self.state.entity_id();
        self.ctx.source = Text::from(TextView::new(&self.state)).get_text(cx);
        let base = div().min_w_0().max_w_full().text_size(u(13.)).line_height(u(19.)).text_color(t.foreground);
        if self.plain {
            let text = self.ctx.source;
            let run = TextRun { len: text.len(), font: font(t.font_sans.clone()), color: t.foreground, background_color: None, underline: None, strikethrough: None };
            return base.child(RichText::new(("plain", id), text, vec![run]));
        }
        let ctx = window.use_keyed_state(("markdown", id), cx, |_, _| Ctx::default());
        ctx.update(cx, |c, _| *c = self.ctx);
        let style = TextViewStyle::default().with_foreground(t.foreground).with_selection(t.selection).with_dark(t.dark)
            .with_paragraph_gap(gpui::rems(0.));
        base.child(TextView::new(&self.state).style(style).selectable(false).plugin(Blocks(ctx)))
    }
}

/// A small ghost icon button with a tooltip; `label` names it for assistive tech, else the tooltip does.
#[derive(IntoElement)]
pub struct MessageAction {
    id: ElementId,
    icon: SharedString,
    tooltip: Option<SharedString>,
    label: Option<SharedString>,
    reveal: Option<SharedString>,
    on_click: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
}

impl MessageAction {
    pub fn new(id: impl Into<ElementId>, icon: impl Into<SharedString>) -> Self {
        Self { id: id.into(), icon: icon.into(), tooltip: None, label: None, reveal: None, on_click: None }
    }
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self { self.tooltip = Some(text.into()); self }
    pub fn label(mut self, text: impl Into<SharedString>) -> Self { self.label = Some(text.into()); self }
    /// Invisible until the pointer is over the element of the group `name`, or the keyboard is on
    /// the button. It keeps its room either way.
    pub fn reveal(mut self, name: impl Into<SharedString>) -> Self { self.reveal = Some(name.into()); self }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self { self.on_click = Some(Box::new(f)); self }
}

impl RenderOnce for MessageAction {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut button = Button::new(self.id).variant(Variant::Ghost).size(ButtonSize::IconXs).child(Icon::new(self.icon));
        if let Some(group) = self.reveal { button = button.reveal(group); }
        if let Some(label) = self.label.or_else(|| self.tooltip.clone()) { button = button.label(label); }
        if let Some(tooltip) = self.tooltip { button = button.tooltip(tooltip); }
        if let Some(on_click) = self.on_click { button = button.on_click(on_click); }
        button
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, time::Duration};

    use gpui::{ClipboardItem, Context, Modifiers, MouseButton, Render, TestAppContext, VisualTestContext, point, px};
    use gpui_base::{TextSelection, TextSelectionLayer};

    use super::*;

    struct View { state: Entity<TextViewState>, opened: Rc<RefCell<Vec<String>>> }

    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let opened = self.opened.clone();
            div().size_full().child(TextSelectionLayer)
                .child(div().w(px(300.)).child(MessageResponse::new(&self.state).on_link(move |url, _, _| opened.borrow_mut().push(url.into()))))
        }
    }

    fn view<'a>(cx: &'a mut TestAppContext, text: &str) -> (Entity<View>, &'a mut VisualTestContext) {
        cx.update(gpui_base::init);
        let (view, cx) = cx.add_window_view(|window, cx| {
            window.set_rem_size(px(13.));
            View { state: markdown(text, cx), opened: Rc::default() }
        });
        draw(cx);
        (view, cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| { window.refresh(); window.draw(cx).clear(cx) });
        }
    }

    fn drag(cx: &mut VisualTestContext, from: (f32, f32), to: (f32, f32)) -> String {
        let at = |(x, y): (f32, f32)| point(px(x), px(y));
        cx.simulate_mouse_down(at(from), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(to), Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::default());
        draw(cx);
        cx.update(TextSelection::selected_text)
    }

    #[gpui::test]
    fn a_link_click_reaches_the_host_and_a_drag_does_not(cx: &mut TestAppContext) {
        let (view, cx) = view(cx, "[the project wiki][w] and text\n\n[w]: https://example.com/wiki");
        cx.simulate_click(point(px(20.), px(10.)), Modifiers::default());
        cx.simulate_click(point(px(200.), px(10.)), Modifiers::default());
        drag(cx, (10., 10.), (80., 10.));
        view.read_with(cx, |v, _| assert_eq!(*v.opened.borrow(), ["https://example.com/wiki"]));
    }

    #[gpui::test]
    fn selected_text_has_none_of_the_chip_padding(cx: &mut TestAppContext) {
        let (_, cx) = view(cx, "a `b` c");
        assert_eq!(drag(cx, (0., 10.), (290., 10.)), "a b c");
    }

    #[gpui::test]
    fn streamed_text_is_drawn_as_it_arrives(cx: &mut TestAppContext) {
        let (view, cx) = view(cx, "one");
        view.update(cx, |v, cx| v.state.update(cx, |s, cx| s.push_str(" two", cx)));
        draw(cx);
        assert_eq!(drag(cx, (0., 10.), (290., 10.)), "one two");
    }

    #[gpui::test]
    fn the_copy_button_copies_once_until_its_check_goes(cx: &mut TestAppContext) {
        let (_, cx) = view(cx, "```rust\nfn x() {}\n```");
        // The framed block's copy button, top right.
        let button = point(px(300. - 28.), px(26.));
        let read = |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|c| c.text());
        cx.simulate_click(button, Modifiers::default());
        assert_eq!(read(cx).as_deref(), Some("fn x() {}"));
        cx.write_to_clipboard(ClipboardItem::new_string("other".into()));
        draw(cx);
        cx.simulate_click(button, Modifiers::default());
        assert_eq!(read(cx).as_deref(), Some("other"));
        cx.executor().advance_clock(Duration::from_secs(2));
        draw(cx);
        cx.simulate_click(button, Modifiers::default());
        assert_eq!(read(cx).as_deref(), Some("fn x() {}"));
    }

    #[gpui::test]
    fn the_table_menu_copies_and_its_button_closes_it(cx: &mut TestAppContext) {
        let (_, cx) = view(cx, "| Agent | Task |\n| --- | --- |\n| Opus | Fix, then test |");
        // The copy button ends the toolbar; its menu hangs 4 px under it, 36 px a row.
        let button = point(px(300. - 20.), px(21.));
        let csv = point(px(300. - 70.), px(36. + 36. + 18.));
        let read = |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|c| c.text());
        let click = |cx: &mut VisualTestContext, at| {
            cx.simulate_click(at, Modifiers::default());
            draw(cx);
        };
        click(cx, button);
        click(cx, csv);
        assert_eq!(read(cx).as_deref(), Some("Agent,Task\nOpus,\"Fix, then test\""));
        cx.write_to_clipboard(ClipboardItem::new_string("other".into()));
        click(cx, button);
        click(cx, button);
        click(cx, csv);
        assert_eq!(read(cx).as_deref(), Some("other"), "the second press closed the menu");
    }
}
