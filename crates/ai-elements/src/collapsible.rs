//! shadcn's `Collapsible` as the chat uses it: who owns the open state, the content's enter and
//! exit motion, and the chevron that turns. Every foldable element here shares it.

use std::{rc::Rc, time::Duration};

use gpui::{AnyElement, App, ElementId, FontWeight, Hsla, IntoElement, SharedString, Transformation, Window, div, percentage, prelude::*, svg};
use gpui_base::{Easing, Transition, transition};

use crate::{Tokens, color_transition, ring, theme::RADIUS_SM, u};

/// Flips or sets the open state; callers pass the state they ask for.
pub(crate) type SetOpen = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The person's own `on_toggle`.
pub(crate) type OnToggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Whether the region is open, and how to ask for a change. With `open` given the owner holds the
/// state and only hears `on_toggle`; without it the state is kept under `id`, starting at `default`.
pub(crate) fn disclosure(id: &ElementId, open: Option<bool>, default: bool, on_toggle: Option<OnToggle>, window: &mut Window, cx: &mut App) -> (bool, SetOpen) {
    let own = window.use_keyed_state((id.clone(), "open"), cx, |_, _| default);
    let current = open.unwrap_or_else(|| *own.read(cx));
    let set: SetOpen = Rc::new(move |next, window, cx| {
        if open.is_none() { own.update(cx, |o, cx| { *o = next; cx.notify(); }); }
        if let Some(f) = &on_toggle { f(next, window, cx); }
    });
    (current, set)
}

/// tw-animate-css's `animate-in`/`animate-out`: 150 ms with CSS `ease`.
pub(crate) fn enter_exit() -> Transition {
    let ease = Easing::cubic_bezier(0.25, 0.1, 0.25, 1.).unwrap_or(Easing::Linear);
    Transition::new(Duration::from_millis(150)).easing(ease)
}

/// The content, while open or still leaving. As the originals' CSS: it takes its height at once,
/// slides in from 8 px above, and on the way out slides back while fading.
pub(crate) fn reveal(id: &ElementId, open: bool, content: impl IntoElement, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let p = transition((id.clone(), "reveal"), if open { 1f32 } else { 0. }, enter_exit(), window, cx);
    (open || p > 0.).then(|| {
        div().relative().w_full().min_w_0().top(u(-8. * (1. - p))).when(!open, |d| d.opacity(p)).child(content).into_any_element()
    })
}

/// The 16 px `chevron-down`, turned half around while open.
pub(crate) fn chevron(id: &ElementId, open: bool, color: Hsla, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let p = transition((id.clone(), "chevron"), if open { 0.5f32 } else { 0. }, color_transition(), window, cx);
    svg().path("icons/chevron-down.svg").size(u(16.)).flex_none().text_color(color).with_transformation(Transformation::rotate(percentage(p)))
}

/// The muted "icon, label, chevron" line that opens `Reasoning` and `Task`; it darkens on hover.
#[allow(clippy::too_many_arguments)]
pub(crate) fn line_trigger(id: &ElementId, icon: &'static str, label: AnyElement, accessible: SharedString, open: bool, set: SetOpen, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = Tokens::of(cx);
    let hovered = window.use_keyed_state((id.clone(), "trigger-hover"), cx, |_, _| false);
    let target = if *hovered.read(cx) { t.foreground } else { t.muted_foreground };
    let color = transition((id.clone(), "trigger-color"), target, color_transition(), window, cx);
    let focus = ring(t.ring.opacity(0.5), window.rem_size());
    gpui_base::Button::new((id.clone(), "trigger"))
        .accessibility_label(accessible).aria_expanded(open)
        .w_full().justify_start().gap(u(8.)).rounded(u(RADIUS_SM)).cursor_pointer()
        .h(u(24.)).text_size(u(13.)).line_height(u(19.)).font_weight(FontWeight::NORMAL).text_color(color)
        .focus_visible(move |s| s.shadow(vec![focus]).bg(t.background))
        .on_hover(move |over, _, cx| hovered.update(cx, |h, cx| if *h != *over { *h = *over; cx.notify(); }))
        .on_click(move |_, window, cx| set(!open, window, cx))
        .child(svg().path(SharedString::from(format!("icons/{icon}.svg"))).size(u(16.)).flex_none().text_color(color))
        .child(div().min_w_0().child(label))
        .child(chevron(id, open, color, window, cx))
}
