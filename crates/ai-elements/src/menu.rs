//! shadcn's `DropdownMenuContent` and `DropdownMenuItem`: the look and the keyboard of Radix's menu.
//! The menu draws only its panel; whoever opens it places it as an absolute child of the pane, over
//! an occluding layer (Radix's menu is modal: a press outside only closes it).

use gpui::{App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, Render, Role, SharedString, Window, div, prelude::*};

use crate::theme::{RADIUS_MD, RADIUS_SM};
use crate::{Icon, Tokens, shadow_md, u};

/// One entry: what to report when picked, and how to draw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<SharedString>,
    pub disabled: bool,
    /// `DropdownMenuCheckboxItem`: a column before the label holds the check.
    pub checked: Option<bool>,
}

impl MenuItem {
    /// The id of [`MenuItem::add_attachments`].
    pub const ATTACH: &'static str = "attach";

    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self { Self { id: id.into(), label: label.into(), icon: None, disabled: false, checked: None } }
    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self { self.icon = Some(icon.into()); self }
    pub fn disabled(mut self, disabled: bool) -> Self { self.disabled = disabled; self }
    pub fn checked(mut self, checked: bool) -> Self { self.checked = Some(checked); self }
    /// `PromptInputActionAddAttachments`.
    pub fn add_attachments() -> Self { Self::new(Self::ATTACH, "Add photos or files").icon("image") }

    /// The height in CSS px of a menu with `items` entries: border, padding and 32 per row.
    pub fn menu_height(items: usize) -> f32 { 10. + 32. * items as f32 }
}

/// What the person did with an open [`Menu`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    Select(SharedString),
    /// Close without picking: Escape or a press outside.
    Dismiss,
}

/// An open menu. It holds the highlight and takes the keyboard while it has focus.
pub struct Menu {
    items: Vec<MenuItem>,
    highlighted: Option<usize>,
    focus: FocusHandle,
}

impl EventEmitter<MenuEvent> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() }
}

impl Menu {
    /// `highlight_first` when the keyboard opened it, as Radix does.
    pub fn new(items: Vec<MenuItem>, highlight_first: bool, cx: &mut Context<Self>) -> Self {
        let mut menu = Self { items, highlighted: None, focus: cx.focus_handle() };
        if highlight_first { menu.highlighted = menu.enabled().first().copied(); }
        menu
    }

    /// The row the keyboard or pointer is on.
    pub fn highlighted(&self) -> Option<usize> { self.highlighted }

    fn enabled(&self) -> Vec<usize> {
        self.items.iter().enumerate().filter(|(_, item)| !item.disabled).map(|(ix, _)| ix).collect()
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(item) = self.items.get(ix).filter(|item| !item.disabled) { cx.emit(MenuEvent::Select(item.id.clone())); }
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (at, rows) = (self.highlighted, self.enabled());
        let mut rows = rows.iter().copied();
        match event.keystroke.key.as_str() {
            // No wrapping, as Radix's `loop={false}`.
            "down" => self.highlighted = rows.find(|&ix| at.is_none_or(|at| ix > at)).or(at),
            "up" => self.highlighted = rows.rev().find(|&ix| at.is_none_or(|at| ix < at)).or(at),
            "home" | "pageup" => self.highlighted = rows.next(),
            "end" | "pagedown" => self.highlighted = rows.next_back(),
            "enter" | "space" => if let Some(ix) = at { self.select(ix, cx) },
            "escape" => cx.emit(MenuEvent::Dismiss),
            // Focus stays in the menu.
            "tab" => {}
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        let items = self.items.iter().enumerate().map(|(ix, item)| {
            let on = self.highlighted == Some(ix);
            div().id(SharedString::from(format!("menu-item-{}", item.id))).role(Role::MenuItem).aria_label(item.label.clone())
                .flex().items_center().gap(u(8.)).px(u(8.)).py(u(6.)).rounded(u(RADIUS_SM)).min_w_0()
                .text_size(u(14.)).line_height(u(20.))
                .when(on, |d| d.bg(t.accent).text_color(t.accent_foreground))
                .when(item.disabled, |d| d.opacity(0.5))
                .when_some(item.checked, |d, checked| d.child(div().flex_none().size(u(16.)).when(checked, |d| d.child(Icon::new("check-lucide").color(t.muted_foreground)))))
                .when_some(item.icon.clone(), |d, icon| d.child(div().flex_none().mr(u(8.)).child(Icon::new(icon).color(t.muted_foreground))))
                .child(div().min_w_0().truncate().child(item.label.clone()))
                .when(!item.disabled, |d| d
                    .on_hover(cx.listener(move |this, over: &bool, window, cx| {
                        if *over { this.highlighted = Some(ix); window.focus(&this.focus, cx); }
                        else if this.highlighted == Some(ix) { this.highlighted = None; }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.select(ix, cx))))
        }).collect::<Vec<_>>();
        div().id("menu").role(Role::Menu).track_focus(&self.focus).occlude()
            .flex().flex_col().min_w(u(128.)).max_w_full().p(u(4.))
            .rounded(u(RADIUS_MD)).border_1().border_color(t.border).bg(t.popover).text_color(t.popover_foreground)
            .shadow(shadow_md(window.rem_size())).overflow_hidden().whitespace_nowrap().font_weight(gpui::FontWeight::NORMAL)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(MenuEvent::Dismiss)))
            .children(items)
    }
}
