//! The button: shadcn's variants, in this design's sizes and one muted fill.

use gpui::{AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla, IntoElement, RenderOnce, SharedString, Window, prelude::*, white};
use gpui_base::transition;

use crate::theme::{RADIUS_MD, RADIUS_SM};
use crate::{Tokens, color_transition, ring, u};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant { #[default] Default, Destructive, Outline, Secondary, Ghost }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// 30 tall, a row's height.
    #[default] Default,
    /// 28 tall, for bars and cards.
    Sm,
    /// 30 square.
    Icon,
    /// 28 square, for bars.
    IconSm,
    /// 24 square, inside a row or an input.
    IconXs,
    /// 24 tall, for a button inside a line of text.
    Xs,
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button. `has_icon` applies the original's tighter padding next to an icon.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    variant: Variant,
    size: ButtonSize,
    radius: Option<f32>,
    has_icon: bool,
    disabled: bool,
    selected: bool,
    shrink: bool,
    picker: bool,
    label: Option<SharedString>,
    tooltip: Option<SharedString>,
    fill: Option<(Hsla, Hsla)>,
    reveal: Option<SharedString>,
    on_click: Option<OnClick>,
    children: Vec<AnyElement>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), variant: Variant::Default, size: ButtonSize::Default, radius: None, has_icon: false, disabled: false, selected: false,
            shrink: false, picker: false, label: None, tooltip: None, fill: None, reveal: None, on_click: None, children: vec![] }
    }
    /// The plain icon button of every bar: muted, filled while hovered or on. `label` is its name
    /// for assistive tech; `icon` is a name in `icons/` or a path.
    pub fn icon(id: impl Into<ElementId>, icon: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::new(id).variant(Variant::Ghost).size(ButtonSize::IconSm).label(label).child(crate::Icon::new(icon))
    }
    /// The button that names what is in use and opens the list of the others (a space, a model):
    /// tight sides, 7 px corners and half the selected fill under the pointer. Ghost only.
    pub fn picker(mut self) -> Self { self.picker = true; self }
    pub fn variant(mut self, variant: Variant) -> Self { self.variant = variant; self }
    pub fn size(mut self, size: ButtonSize) -> Self { self.size = size; self }
    /// `rounded-full`.
    pub fn round(self) -> Self { self.radius(999.) }
    /// Corners other than the size's own, CSS px.
    pub fn radius(mut self, radius: f32) -> Self { self.radius = Some(radius); self }
    pub fn has_icon(mut self) -> Self { self.has_icon = true; self }
    pub fn disabled(mut self, disabled: bool) -> Self { self.disabled = disabled; self }
    /// Keeps the hover look while the button's menu is open.
    pub fn selected(mut self, selected: bool) -> Self { self.selected = selected; self }
    /// Lets the button give up width, for a truncating label.
    pub fn shrink(mut self) -> Self { self.shrink = true; self }
    /// The name for assistive tech; needed when the button only shows an icon.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self { self.label = Some(label.into()); self }
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self { self.tooltip = Some(text.into()); self }
    /// Replaces the variant's resting and hover backgrounds, for a `className` override.
    pub fn fill(mut self, rest: Hsla, hover: Hsla) -> Self { self.fill = Some((rest, hover)); self }
    /// Invisible until the pointer is over the element of the group `name`, or the keyboard is on it.
    pub fn reveal(mut self, name: impl Into<SharedString>) -> Self { self.reveal = Some(name.into()); self }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self { self.on_click = Some(Box::new(f)); self }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) { self.children.extend(elements); }
}

/// Resting background, hover background, text, hover text, border.
fn colors(variant: Variant, t: &Tokens) -> (Hsla, Hsla, Hsla, Hsla, Option<Hsla>) {
    match variant {
        Variant::Default => (t.primary, t.primary.opacity(0.9), t.primary_foreground, t.primary_foreground, None),
        Variant::Destructive => {
            let rest = if t.dark { t.destructive.opacity(0.6) } else { t.destructive };
            (rest, t.destructive.opacity(0.9), white(), white(), None)
        }
        Variant::Outline => (t.selected.opacity(0.), t.selected, t.foreground, t.foreground, Some(t.border)),
        Variant::Secondary => (t.secondary, t.secondary.opacity(0.8), t.secondary_foreground, t.secondary_foreground, None),
        Variant::Ghost => (t.selected.opacity(0.), t.selected, t.muted_foreground, t.foreground, None),
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let rem = window.rem_size();
        let hovered = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false);
        let on = !self.disabled && (self.selected || *hovered.read(cx));
        let (bg, bg_on, mut text, text_on, border) = colors(self.variant, &t);
        // An outlined button reads like the text around it.
        if self.variant == Variant::Outline { text = window.text_style().color; }
        let (bg, bg_on) = self.fill.unwrap_or(if self.picker { (bg, t.selected.opacity(0.5)) } else { (bg, bg_on) });
        let bg = transition((self.id.clone(), "bg"), if on { bg_on } else { bg }, color_transition(), window, cx);
        // CSS fades a disabled button as one picture; GPUI fades each part over the one below, which
        // washes the icon out. So mix each color with the page instead.
        // With no fill of its own (ghost) there is nothing to wash out, so fade it as one.
        let flat = colors(self.variant, &t).0.a == 0.;
        let fade = |color: Hsla| if self.disabled && !flat { t.background.blend(color.opacity(color.a * 0.5)) } else { color };
        let (bg, border, text, text_on) = (fade(bg), border.map(fade), fade(text), fade(text_on));
        let focus = if self.variant == Variant::Destructive { t.destructive.opacity(if t.dark { 0.4 } else { 0.2 }) } else { t.ring.opacity(0.5) };
        let ring_shadow = vec![ring(focus, rem)];
        let radius = self.radius.unwrap_or(match self.size { ButtonSize::IconXs => RADIUS_SM, ButtonSize::IconSm => 7., _ if self.picker => 7., _ => RADIUS_MD });
        let reveal = self.reveal;
        gpui_base::Button::new(self.id)
            .disabled(self.disabled)
            .when(self.disabled && flat, |b| b.opacity(0.5))
            .when_some(self.label, |b, l| b.accessibility_label(l))
            .rounded(u(radius)).when_some(border, |b, color| b.border_1().border_color(color))
            .bg(bg)
            .text_size(u(13.)).line_height(u(18.)).whitespace_nowrap()
            .font_weight(if matches!(self.variant, Variant::Default | Variant::Destructive) { FontWeight::MEDIUM } else { FontWeight::NORMAL })
            .text_color(if on { text_on } else { text })
            .map(|b| match self.size {
                ButtonSize::Default => b.h(u(30.)).px(u(if self.has_icon { 10. } else { 12. })).gap(u(6.)),
                ButtonSize::Sm => b.h(u(28.)).px(u(if self.has_icon { 8. } else { 10. })).gap(u(6.)),
                ButtonSize::Icon => b.size(u(30.)),
                ButtonSize::IconSm => b.size(u(28.)),
                ButtonSize::IconXs => b.size(u(24.)),
                ButtonSize::Xs => b.h(u(24.)).px(u(10.)).gap(u(6.)),
            })
            .when(self.picker, |b| b.px(u(6.)))
            .map(|b| if self.shrink { b.min_w_0().overflow_hidden() } else { b.flex_none() })
            .map(|b| if self.disabled { b.cursor_default() } else {
                // The ring is a shadow, so a see-through button needs a fill to stay see-through.
                b.cursor_pointer().focus_visible(move |s| s.shadow(ring_shadow).border_color(t.ring).bg(t.background.blend(bg)).opacity(1.))
            })
            .on_hover(move |over, _, cx| hovered.update(cx, |h, cx| if *h != *over { *h = *over; cx.notify(); }))
            .when_some(self.tooltip, |b, text| b.tooltip(move |_, cx| cx.new(|_| crate::tooltip::Tooltip(text.clone())).into()))
            .when_some(self.on_click, |b, f| b.on_click(f))
            .when_some(reveal, |b, group| b.opacity(0.).group_hover(group, |s| s.opacity(1.)))
            .children(self.children)
    }
}
