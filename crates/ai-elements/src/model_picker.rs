//! The composer's model and effort button, and the menu it opens. One component wherever it sits
//! (see [`Placement`](crate::Placement)): it draws the button, opens the menu upward from it,
//! inside the pane, and handles its keys. The host gives the rows and hears which one was picked.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable as _, IntoElement, Pixels, Render, SharedString,
    Subscription, Window, canvas, deferred, div, prelude::*,
};

use crate::{Button, ButtonSize, Icon, Menu, MenuEvent, MenuItem, Tokens, Variant, u};

/// What the person did with a [`ModelPicker`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelPickerEvent {
    /// The id of a row of the menu.
    Picked(SharedString),
    /// Closed without picking.
    Closed,
}

/// The menu's width, less in a narrower pane.
const WIDTH: f32 = 280.;
/// Between the menu and the pane's edges, and between it and the button.
const EDGE: f32 = 8.;
const GAP: f32 = 4.;

/// Where the button and the pane were drawn last.
#[derive(Clone, Copy, Default)]
struct Geometry { trigger: Bounds<Pixels>, pane: Bounds<Pixels> }

struct Open {
    view: Entity<Menu>,
    /// The element focused when it opened, which gets focus back.
    return_focus: Option<FocusHandle>,
    _events: Subscription,
}

pub struct ModelPicker {
    name: SharedString,
    effort: Option<SharedString>,
    label: SharedString,
    tooltip: SharedString,
    /// The rows, taken when the menu opens.
    items: Rc<dyn Fn(&mut App) -> Vec<MenuItem>>,
    open: Option<Open>,
    geometry: Rc<Cell<Geometry>>,
}

impl EventEmitter<ModelPickerEvent> for ModelPicker {}

impl ModelPicker {
    pub fn new(items: impl Fn(&mut App) -> Vec<MenuItem> + 'static) -> Self {
        Self { name: "Select model".into(), effort: None, label: "Model".into(), tooltip: "Model and effort".into(), items: Rc::new(items), open: None, geometry: Rc::default() }
    }

    /// The model in use and its effort, what assistive tech reads and the tooltip says.
    pub fn set_label(&mut self, name: impl Into<SharedString>, effort: Option<SharedString>, label: impl Into<SharedString>, tooltip: impl Into<SharedString>, cx: &mut Context<Self>) {
        (self.name, self.effort, self.label, self.tooltip) = (name.into(), effort, label.into(), tooltip.into());
        cx.notify();
    }

    pub fn is_open(&self) -> bool { self.open.is_some() }

    pub fn toggle(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.close(window, cx) { return; }
        let items = (self.items.clone())(cx);
        if items.is_empty() { return; }
        let view = cx.new(|cx| Menu::new(items, keyboard, cx).width(WIDTH));
        let events = cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            this.close(window, cx);
            cx.emit(match event {
                MenuEvent::Select(id) => ModelPickerEvent::Picked(id.clone()),
                MenuEvent::Dismiss => ModelPickerEvent::Closed,
            });
        });
        let return_focus = window.focused(cx);
        window.focus(&view.focus_handle(cx), cx);
        self.open = Some(Open { view, return_focus, _events: events });
    }

    /// Whether a menu was open.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(open) = self.open.take() else { return false };
        if let Some(focus) = open.return_focus { window.focus(&focus, cx); }
        cx.notify();
        true
    }

    /// The menu over the pane, and a layer that takes a press outside it.
    fn layer(&self, window: &Window) -> Option<impl IntoElement + use<>> {
        let view = self.open.as_ref()?.view.clone();
        let Geometry { trigger, pane } = self.geometry.get();
        let rem = window.rem_size();
        let (edge, gap) = (u(EDGE).to_pixels(rem), u(GAP).to_pixels(rem));
        let width = u(WIDTH).to_pixels(rem).min(pane.size.width - edge - edge);
        // Its right end at the button's, unless that would leave the pane on the left.
        let right = trigger.right().min(pane.right() - edge).max(pane.left() + edge + width);
        let (above, below) = (trigger.top() - pane.top(), pane.bottom() - trigger.bottom());
        let up = above >= below;
        let height = (if up { above } else { below }) - edge - gap;
        let top = if up { pane.top() + edge } else { trigger.bottom() + gap };
        // Drawn over its later neighbours, and clipped to the pane again: the menu reads that clip
        // as the room it has.
        Some(deferred(div().absolute().left(pane.left() - trigger.left()).top(pane.top() - trigger.top()).w(pane.size.width).h(pane.size.height).overflow_hidden()
            .child(div().absolute().inset_0().occlude().on_any_mouse_down(|_, window, _| window.prevent_default()))
            .child(div().absolute().left(right - width - pane.left()).top(top - pane.top()).w(width).h(height)
                .flex().flex_col().items_end().map(|d| if up { d.justify_end() } else { d.justify_start() })
                .child(view))))
    }
}

impl Render for ModelPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Tokens::of(cx);
        let geometry = self.geometry.clone();
        div().relative().flex().min_w_0().debug_selector(|| "model-trigger".into())
            .child(canvas(move |bounds, window, _| geometry.set(Geometry { trigger: bounds, pane: window.content_mask().bounds }), |_, _, _, _| {}).absolute().inset_0())
            .child(Button::new("model-picker").variant(Variant::Ghost).size(ButtonSize::Xs).picker().shrink()
                .label(self.label.clone()).tooltip(self.tooltip.clone()).selected(self.is_open())
                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| this.toggle(event.is_keyboard(), window, cx)))
                .child(div().min_w_0().truncate().child(self.name.clone()))
                .children(self.effort.clone().map(|effort| div().flex_none().text_color(t.faint).child(effort)))
                .child(Icon::new("updown").size(14.)))
            .children(self.layer(window))
    }
}
