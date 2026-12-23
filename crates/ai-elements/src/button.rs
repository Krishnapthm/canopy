//! shadcn's `Button`, with `InputGroupButton`'s smaller sizes.

use gpui::{AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla, IntoElement, RenderOnce, SharedString, Window, prelude::*, white};
use gpui_base::transition;

use crate::theme::{RADIUS_MD, RADIUS_SM};
use crate::{Tokens, color_transition, ring, shadow_xs, u};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant { #[default] Default, Destructive, Outline, Secondary, Ghost }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// h-9 px-4
    #[default] Default,
    /// h-8 px-3
    Sm,
    /// size-9
    Icon,
    /// size-8
    IconSm,
    /// size-6, `InputGroupButton`'s icon-xs
    IconXs,
}

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button. `has_icon` applies the original's tighter padding next to an icon.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    variant: Variant,
    size: ButtonSize,
    round: bool,
    has_icon: bool,
    disabled: bool,
    selected: bool,
    shrink: bool,
    label: Option<SharedString>,
    tooltip: Option<SharedString>,
    fill: Option<(Hsla, Hsla)>,
    reveal: Option<SharedString>,
    on_click: Option<OnClick>,
    children: Vec<AnyElement>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), variant: Variant::Default, size: ButtonSize::Default, round: false, has_icon: false, disabled: false, selected: false,
            shrink: false, label: None, tooltip: None, fill: None, reveal: None, on_click: None, children: vec![] }
    }
    pub fn variant(mut self, variant: Variant) -> Self { self.variant = variant; self }
    pub fn size(mut self, size: ButtonSize) -> Self { self.size = size; self }
    /// `rounded-full`.
    pub fn round(mut self) -> Self { self.round = true; self }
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
        Variant::Outline if t.dark => (t.input.opacity(0.3), t.input.opacity(0.5), t.foreground, t.accent_foreground, Some(t.input)),
        Variant::Outline => (t.background, t.accent, t.foreground, t.accent_foreground, Some(t.border)),
        Variant::Secondary => (t.secondary, t.secondary.opacity(0.8), t.secondary_foreground, t.secondary_foreground, None),
        Variant::Ghost => {
            let hover = if t.dark { t.accent.opacity(0.5) } else { t.accent };
            (hover.opacity(0.), hover, t.foreground, t.accent_foreground, None)
        }
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = Tokens::of(cx);
        let rem = window.rem_size();
        let hovered = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false);
        let on = !self.disabled && (self.selected || *hovered.read(cx));
        let (bg, bg_on, mut text, text_on, border) = colors(self.variant, &t);
        // The originals set no resting text color on these, so they take their surroundings'.
        if matches!(self.variant, Variant::Ghost | Variant::Outline) { text = window.text_style().color; }
        let (bg, bg_on) = self.fill.unwrap_or((bg, bg_on));
        let bg = transition((self.id.clone(), "bg"), if on { bg_on } else { bg }, color_transition(), window, cx);
        // CSS fades a disabled button as one picture; GPUI fades each part over the one below, which
        // washes the icon out. So mix each color with the page instead.
        // With no fill of its own (ghost) there is nothing to wash out, so fade it as one.
        let flat = colors(self.variant, &t).0.a == 0.;
        let fade = |color: Hsla| if self.disabled && !flat { t.background.blend(color.opacity(color.a * 0.5)) } else { color };
        let (bg, border, text, text_on) = (fade(bg), border.map(fade), fade(text), fade(text_on));
        let shadow = if self.variant == Variant::Outline { vec![shadow_xs(rem)] } else { vec![] };
        let focus = if self.variant == Variant::Destructive { t.destructive.opacity(if t.dark { 0.4 } else { 0.2 }) } else { t.ring.opacity(0.5) };
        let ring_shadow: Vec<_> = std::iter::once(ring(focus, rem)).chain(shadow.iter().cloned()).collect();
        let radius = match self.size { _ if self.round => 999., ButtonSize::IconXs => RADIUS_SM - 1., _ => RADIUS_MD };
        let reveal = self.reveal;
        gpui_base::Button::new(self.id)
            .disabled(self.disabled)
            .when(self.disabled && flat, |b| b.opacity(0.5))
            .when_some(self.label, |b, l| b.accessibility_label(l))
            .rounded(u(radius)).when_some(border, |b, color| b.border_1().border_color(color))
            .bg(bg).shadow(shadow)
            .text_size(u(14.)).font_weight(FontWeight::MEDIUM).line_height(u(20.)).whitespace_nowrap()
            .text_color(if on { text_on } else { text })
            .map(|b| match self.size {
                ButtonSize::Default => b.h(u(36.)).px(u(if self.has_icon { 12. } else { 16. })).gap(u(8.)),
                ButtonSize::Sm => b.h(u(32.)).px(u(if self.has_icon { 10. } else { 12. })).gap(u(6.)),
                ButtonSize::Icon => b.size(u(36.)),
                ButtonSize::IconSm => b.size(u(32.)),
                ButtonSize::IconXs => b.size(u(24.)),
            })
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
