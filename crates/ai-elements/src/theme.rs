//! Colors, lengths and shadows shared by every component.

use std::{sync::Arc, time::Duration};

use gpui::{App, BoxShadow, FontFeatures, Global, Hsla, Pixels, Rems, SharedString, point, px, rems, rgb, rgba};
use gpui_base::{Easing, Transition};

use crate::surface::Surfaces;

/// The UI font size the app sets the rem to at 100% zoom.
pub const REM: f32 = 13.;

/// `n` CSS px at 100% (see the crate docs).
pub fn u(n: f32) -> Rems { rems(n / REM) }

/// Corner radii, for [`u`]: small parts inside a control, controls, blocks.
pub const RADIUS_SM: f32 = 6.;
pub const RADIUS_MD: f32 = 8.;
pub const RADIUS_LG: f32 = 12.;

/// How much room a component has. Tailwind's breakpoints ask the window; a pane can be any width
/// on the canvas, in the dock or in a tile, so these ask the pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Width {
    /// Under 400: labels fold into icons and secondary text goes.
    Compact,
    /// 400 to 768: the originals' layout.
    Regular,
    /// 768 and up: the conversation and input keep a 768 column in the middle.
    Wide,
}

impl Width {
    /// The class of a pane `width` laid out at `rem` (`Window::rem_size`), so zoom does not change it.
    pub fn of(width: Pixels, rem: Pixels) -> Self {
        let css = width / rem * REM;
        if css < 400. { Self::Compact } else if css < 768. { Self::Regular } else { Self::Wide }
    }
}

/// shadcn's CSS variables. The app fills them from its theme with [`Tokens::set`].
#[derive(Clone, Debug, PartialEq)]
pub struct Tokens {
    pub dark: bool,
    pub background: Hsla,
    pub foreground: Hsla,
    pub popover: Hsla,
    pub popover_foreground: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub secondary: Hsla,
    pub secondary_foreground: Hsla,
    pub muted: Hsla,
    pub muted_foreground: Hsla,
    pub accent: Hsla,
    pub accent_foreground: Hsla,
    /// The one fill of whatever is selected.
    pub selected: Hsla,
    /// Counts, hints and other text behind the muted one.
    pub faint: Hsla,
    pub destructive: Hsla,
    /// Marks what needs the user or costs more than usual.
    pub warning: Hsla,
    /// Marks the choice in use.
    pub info: Hsla,
    pub border: Hsla,
    pub input: Hsla,
    pub ring: Hsla,
    /// The text selection.
    pub selection: Hsla,
    pub font_sans: SharedString,
    pub font_mono: SharedString,
    /// The layout's surfaces.
    pub surfaces: Surfaces,
}

impl Global for Tokens {}

impl Tokens {
    pub fn set(self, cx: &mut App) {
        if cx.try_global::<Self>() != Some(&self) { cx.set_global(self); }
    }

    /// The current tokens; shadcn's own light theme until the app sets some.
    pub fn of(cx: &App) -> Self { cx.try_global::<Self>().cloned().unwrap_or_else(Self::light) }

    /// shadcn's neutral light theme, exactly.
    pub fn light() -> Self {
        let (white, ink, soft) = (rgb(0xffffff).into(), rgb(0x0a0a0a).into(), rgb(0xf5f5f5).into());
        let strong = rgb(0x171717).into();
        let line = rgb(0xe5e5e5).into();
        Self {
            surfaces: Surfaces::flat(rgb(0xfbfbfb).into(), white, white, line), selected: rgba(0x00000012).into(), faint: rgba(0x00000091).into(),
            dark: false, background: white, foreground: ink, popover: white, popover_foreground: ink,
            primary: strong, primary_foreground: rgb(0xfafafa).into(), secondary: soft, secondary_foreground: strong,
            muted: soft, muted_foreground: rgb(0x737373).into(), accent: soft, accent_foreground: strong,
            destructive: rgb(0xe7000b).into(), warning: rgb(0xb45309).into(), info: rgb(0x2563eb).into(), border: rgb(0xe5e5e5).into(), input: rgb(0xe5e5e5).into(), ring: rgb(0xa1a1a1).into(),
            selection: rgba(0x3390ff55).into(), font_sans: "Geist".into(), font_mono: "Geist Mono".into(),
        }
    }

    /// shadcn's neutral dark theme, exactly.
    pub fn dark() -> Self {
        let (ink, card, soft, text) = (rgb(0x0a0a0a).into(), rgb(0x171717).into(), rgb(0x262626).into(), rgb(0xfafafa).into());
        Self {
            surfaces: Surfaces::flat(rgb(0x1b1b1b).into(), rgb(0x121212).into(), rgb(0x252525).into(), rgba(0xffffff1a).into()), selected: rgba(0xffffff1a).into(), faint: rgba(0xffffff80).into(),
            dark: true, background: ink, foreground: text, popover: card, popover_foreground: text,
            primary: rgb(0xe5e5e5).into(), primary_foreground: card, secondary: soft, secondary_foreground: text,
            muted: soft, muted_foreground: rgb(0xa1a1a1).into(), accent: soft, accent_foreground: text,
            destructive: rgb(0xff6467).into(), warning: rgb(0xfbbf24).into(), info: rgb(0x60a5fa).into(), border: rgba(0xffffff1a).into(), input: rgba(0xffffff26).into(), ring: rgb(0x737373).into(),
            selection: rgba(0x3390ff55).into(), font_sans: "Geist".into(), font_mono: "Geist Mono".into(),
        }
    }
}

/// Off for code, which reads as typed: Geist Mono joins `--`, drawn outside its chip and over the
/// space before it.
pub(crate) fn no_ligatures() -> FontFeatures {
    FontFeatures(Arc::new(["calt", "liga"].map(|tag| (tag.to_owned(), 0)).into()))
}

/// A hover change: 120 ms, cubic-bezier(0.4, 0, 0.2, 1).
pub fn color_transition() -> Transition { css_transition(120) }

/// `ms` on the same curve.
pub fn css_transition(ms: u64) -> Transition {
    let easing = Easing::cubic_bezier(0.4, 0., 0.2, 1.).unwrap_or(Easing::Linear);
    Transition::new(Duration::from_millis(ms)).easing(easing)
}

fn shadow(y: f32, blur: f32, spread: f32, alpha: f32, rem: Pixels) -> BoxShadow {
    let z = |n: f32| px(n / REM * f32::from(rem));
    BoxShadow { color: gpui::black().opacity(alpha), offset: point(px(0.), z(y)), blur_radius: z(blur), spread_radius: z(spread), inset: false }
}

/// The focus ring `ring-[3px]`, drawn outside the box. Shadows take px, so they need the rem.
pub fn ring(color: Hsla, rem: Pixels) -> BoxShadow {
    BoxShadow { color, ..shadow(0., 0., 3., 1., rem) }
}
pub fn shadow_xs(rem: Pixels) -> BoxShadow { shadow(1., 2., 0., 0.05, rem) }
pub fn shadow_md(rem: Pixels) -> Vec<BoxShadow> { vec![shadow(4., 6., -1., 0.1, rem), shadow(2., 4., -2., 0.1, rem)] }
pub fn shadow_lg(rem: Pixels) -> Vec<BoxShadow> { vec![shadow(10., 15., -3., 0.1, rem), shadow(4., 6., -4., 0.1, rem)] }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_classes_follow_the_pane_not_its_zoom() {
        assert_eq!(Width::of(px(399.), px(13.)), Width::Compact);
        assert_eq!(Width::of(px(400.), px(13.)), Width::Regular);
        assert_eq!(Width::of(px(800.), px(13.)), Width::Wide);
        // The same pane drawn at half the scale keeps its layout.
        assert_eq!(Width::of(px(400.), px(6.5)), Width::Wide);
    }
}
