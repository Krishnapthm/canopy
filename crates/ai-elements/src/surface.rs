//! What a layout changes: one set of surface values, filled in by the app from its layout document.
//! A component names the surface it is drawn on ([`Tokens::surfaces`](crate::Tokens)) and never
//! asks which layout shows.

use gpui::{BoxShadow, Hsla, Pixels, Styled, hsla, point, px};

use crate::theme::{REM, u};

/// How far a surface stands off what is behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Elevation {
    /// Flush: told apart by a line, or not at all.
    #[default]
    Flat,
    /// A toolbar, menu or card.
    Raised,
    /// A panel floating over the canvas.
    Island,
    /// A pane on a dark canvas: light in its own color, see [`pane_glow`].
    Glow,
}

/// How much attention a pane has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneState { #[default] Rest, Selected, Entered }

/// The light around a pane whose surface has [`Elevation::Glow`], in the pane's own color if it
/// has one.
pub fn pane_glow(color: Option<Hsla>, state: PaneState, dark: bool, rem: Pixels) -> Vec<BoxShadow> {
    let (color, alpha) = match (color, state) {
        (Some(color), PaneState::Rest) => (color, 0.05),
        (Some(color), PaneState::Selected) => (color, 0.10),
        (Some(color), PaneState::Entered) => (color, 0.16),
        (None, PaneState::Rest) => (gpui::black(), if dark { 0.5 } else { 0.16 }),
        (None, PaneState::Selected) => if dark { (gpui::white(), 0.05) } else { (gpui::black(), 0.24) },
        (None, PaneState::Entered) => if dark { (gpui::white(), 0.08) } else { (gpui::black(), 0.38) },
    };
    let z = |n: f32| px(n / REM * f32::from(rem));
    [(14., 44., -10., alpha), (0., 22., -4., alpha * 0.7)].map(|(y, blur, spread, alpha)| BoxShadow {
        color: color.alpha(alpha), offset: point(px(0.), z(y)), blur_radius: z(blur), spread_radius: z(spread), inset: false,
    }).into()
}

impl Elevation {
    /// Shadows take px, so they need the rem (`Window::rem_size`).
    pub fn shadows(self, rem: Pixels) -> Vec<BoxShadow> {
        let z = |n: f32| px(n / REM * f32::from(rem));
        let drop = |y: f32, blur: f32, spread: f32, alpha: f32| BoxShadow {
            color: gpui::black().opacity(alpha), offset: point(px(0.), z(y)), blur_radius: z(blur), spread_radius: z(spread), inset: false,
        };
        match self {
            // A pane's owner knows its color and state.
            Self::Flat | Self::Glow => vec![],
            Self::Raised => vec![drop(8., 24., -8., 0.35)],
            Self::Island => vec![
                BoxShadow { inset: true, color: hsla(0., 0., 1., 0.05), ..drop(1., 0., 0., 0.) },
                drop(12., 32., -12., 0.5), drop(2., 6., 0., 0.16),
            ],
        }
    }
}

/// One surface's values. Lengths are CSS px at 100%, for [`u`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surface {
    pub background: Hsla,
    pub radius: f32,
    /// A 1 px line around it.
    pub border: Option<Hsla>,
    pub elevation: Elevation,
    /// The space it keeps from the window's edge and from its neighbours.
    pub gap: f32,
}

/// The surface of each part of the app.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surfaces {
    pub canvas: Surface,
    /// The spaces strip with the file column, and the orchestrator.
    pub panel: Surface,
    /// The rows: window buttons, space name, tabs and the bottom bar.
    pub bar: Surface,
    pub pane: Surface,
    /// Toolbars, menus, cards and the composer.
    pub raised: Surface,
}

impl Surfaces {
    /// Panels side by side in one color: what shows until the app sets its layout's.
    pub fn flat(panel: Hsla, pane: Hsla, raised: Hsla, line: Hsla) -> Self {
        let flat = Surface { background: panel, ..Surface::default() };
        Self {
            canvas: flat, panel: flat, bar: flat,
            pane: Surface { background: pane, radius: 12., border: Some(line), ..flat },
            raised: Surface { background: raised, radius: 12., border: Some(line), elevation: Elevation::Raised, gap: 16. },
        }
    }
}

/// `div().surface(&t.surfaces.panel, window.rem_size())`: background, corners, border and shadow at once.
pub trait OnSurface: Styled + Sized {
    fn surface(self, surface: &Surface, rem: Pixels) -> Self {
        let el = self.bg(surface.background).rounded(u(surface.radius));
        let el = match surface.border { Some(line) => el.border_1().border_color(line), None => el };
        let shadows = surface.elevation.shadows(rem);
        if shadows.is_empty() { el } else { el.shadow(shadows) }
    }
}
impl<E: Styled> OnSurface for E {}
