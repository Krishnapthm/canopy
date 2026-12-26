//! What every pane on the canvas shares: its light or line, the header and the wire dots. The app
//! owns the frame's box and its listeners; these style and fill it.

use std::time::{Duration, Instant};

use gpui::{AnyElement, App, BoxShadow, Context, Div, ElementId, Hsla, IntoElement, Pixels, Render, SharedString, Stateful, Styled, Window, div,
    linear_color_stop, linear_gradient, point, prelude::*, px, svg, hsla};

use crate::surface::{Elevation, PaneState, Surface, pane_glow};
use crate::{Icon, Tokens, u};

/// How a pane looks right now. `color` is the pane's own (or whatever stands in for it, such as
/// the accent while input is synced); `target` marks the pane a wire would be dropped on.
/// `tint` is how the color shows: without one, a free pane takes its surface's own way (light
/// where panes glow, else a line) and a cell shows no color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneFrame { pub state: PaneState, pub color: Option<Hsla>, pub target: bool, pub cell: Option<Cell>, pub tint: Option<Tint> }

/// A way of showing a pane's color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    /// A solid 1 px line.
    Border,
    /// Light: around a free pane, along the bottom of a cell.
    Haze,
}

/// A pane that is a cell of a grid sheet: square, no light around it, raised while in use.
/// `line` is drawn around it, where one is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell { pub line: Option<Hsla> }

/// How much of a pane's color lights the bottom of its cell under [`Tint::Haze`].
const CELL_GLOW: f32 = 0.12;

/// The line around a pane on a flat surface: its color, and the width of the ring outside the line.
/// A colored pane is 55% at rest and full from selected; entering adds a 1 px ring.
fn pane_line(frame: PaneFrame, surface: &Surface, t: &Tokens) -> (Hsla, f32) {
    let rest = surface.border.unwrap_or(t.border);
    if frame.target { return (frame.color.unwrap_or(t.foreground), 0.); }
    match (frame.color, frame.state) {
        (Some(color), PaneState::Rest) => (color.opacity(0.55), 0.),
        (Some(color), PaneState::Selected) => (color, 0.),
        (Some(color), PaneState::Entered) => (color, 1.),
        (None, PaneState::Rest) => (rest, 0.),
        (None, PaneState::Selected) => (t.foreground.opacity(0.42), 0.),
        (None, PaneState::Entered) => (t.foreground.opacity(0.7), 0.),
    }
}

impl PaneFrame {
    /// Background and a 1 px line, plus what sets the pane apart: a colored line with a ring, or
    /// light in its color (and then never a colored line). Only `tint` and the surface decide
    /// which. `rem` is the pane's own, since shadows take px.
    pub fn paint<E: Styled>(self, el: E, surface: &Surface, t: &Tokens, rem: Pixels) -> E {
        let el = el.bg(self.background(surface, t)).border_1();
        if let Some(cell) = self.cell {
            let line = if self.target { Some(self.color.unwrap_or(t.foreground)) } else { cell.line };
            return el.border_color(line.unwrap_or_else(gpui::transparent_black));
        }
        let z = |n: f32| px(n / crate::REM * f32::from(rem));
        let shadow = |y: f32, blur: f32, color: Hsla, inset: bool| BoxShadow {
            color, offset: point(px(0.), z(y)), blur_radius: z(blur), spread_radius: px(0.), inset,
        };
        let glows = match surface.elevation {
            Elevation::Glow => true,
            Elevation::Flat | Elevation::Raised | Elevation::Island => false,
        };
        // A surface that glows keeps its drop whichever way the color shows.
        let mut shadows = if glows {
            vec![shadow(1., 0., hsla(0., 0., 1., 0.05), true), shadow(2., 6., gpui::black().opacity(0.16), false)]
        } else {
            vec![]
        };
        // The setting is about a pane's color: one without any looks as its surface draws it.
        let tint = self.color.and(self.tint).unwrap_or(if glows { Tint::Haze } else { Tint::Border });
        match tint {
            Tint::Haze => {
                let state = if self.target { PaneState::Entered } else { self.state };
                shadows.extend(pane_glow(self.color, state, t.dark, rem));
                el.border_color(surface.border.unwrap_or(t.border)).shadow(shadows)
            }
            Tint::Border => {
                let (color, ring) = pane_line(self, surface, t);
                if ring > 0. { shadows.push(BoxShadow { spread_radius: z(ring), ..shadow(0., 0., color, false) }); }
                let el = el.border_color(color);
                if shadows.is_empty() { el } else { el.shadow(shadows) }
            }
        }
    }
}

impl PaneFrame {
    /// What the pane stands on: a grid cell in use is raised.
    pub fn background(&self, surface: &Surface, t: &Tokens) -> Hsla {
        if self.cell.is_some() && self.state != PaneState::Rest { t.surfaces.raised.background } else { surface.background }
    }

    /// A colored cell's mark, as `tint` asks. It lies over the content, so it is a child of the
    /// pane, drawn last. `rem` as for [`PaneFrame::paint`].
    ///
    /// The line sits one px in, inside the cell's own clear border, so it never meets the divider
    /// or a neighbour's line. A cell that already has a line (focus, sync) takes no second one.
    pub fn cell_tint(&self, rem: Pixels) -> Option<Div> {
        let (cell, color, tint) = (self.cell?, self.color?, self.tint?);
        match tint {
            Tint::Border => cell.line.is_none().then(|| {
                let color = if self.state == PaneState::Rest { color.opacity(0.55) } else { color };
                div().absolute().inset_0().border_1().border_color(color)
            }),
            Tint::Haze => {
                let z = |n: f32| px(n / crate::REM * f32::from(rem));
                // Out over the pane's clear 1 px border, or it would show as a pale line around the light.
                Some(div().absolute().top(px(-1.)).bottom(px(-1.)).left(px(-1.)).right(px(-1.)).shadow(vec![BoxShadow {
                    color: color.opacity(CELL_GLOW), offset: point(px(0.), z(-40.)), blur_radius: z(60.), spread_radius: z(-50.), inset: true,
                }]))
            }
        }
    }
}

/// The 40 px header: number, icon, name, path, whatever else the pane says and its status. The
/// actions lie over the end of the path, never over the name, so nothing moves when they show.
#[derive(Default)]
pub struct PaneHeader {
    /// A [`NumberBadge`](crate::NumberBadge), with whatever a click on it does.
    pub number: Option<AnyElement>,
    pub icon: Option<AnyElement>,
    pub title: Option<AnyElement>,
    pub detail: SharedString,
    pub trailing: Vec<AnyElement>,
    pub status: Option<AnyElement>,
    pub actions: Vec<AnyElement>,
    /// Lies over the actions while they fade in.
    pub fade: Option<AnyElement>,
}

impl PaneHeader {
    /// A row to add height and listeners to. `background` is the pane's.
    pub fn build(self, background: Hsla, cx: &App) -> Div {
        let t = Tokens::of(cx);
        let actions = (!self.actions.is_empty()).then(|| {
            div().absolute().top_0().bottom_0().right_0().flex().items_center()
                .child(div().w(u(18.)).h(u(28.)).bg(linear_gradient(90., linear_color_stop(background.opacity(0.), 0.), linear_color_stop(background, 0.9))))
                .child(div().relative().flex().items_center().bg(background).children(self.actions).children(self.fade))
        });
        // The path's slot holds the buttons; it keeps room for two on a narrow pane.
        let detail = div().relative().flex().flex_1().min_w(u(56.)).self_stretch().items_center().overflow_hidden()
            .child(div().flex_1().min_w_0().pr(u(10.)).truncate().text_color(t.faint).child(self.detail))
            .children(actions);
        div().flex().flex_none().items_center().pl(u(8.)).pr(u(12.)).gap(u(8.)).overflow_hidden()
            .text_size(u(13.)).line_height(u(18.)).text_color(t.foreground)
            .children(self.number)
            .children(self.icon)
            .children(self.title)
            .child(detail)
            .children(self.trailing)
            .children(self.status)
    }
}

/// One 28 px header button. `icon` is a path; `label` names it and groups its hover.
pub fn pane_action(id: impl Into<ElementId>, group: impl Into<SharedString>, icon: impl Into<SharedString>, label: impl Into<SharedString>, on: bool, cx: &App) -> Stateful<Div> {
    let t = Tokens::of(cx);
    let (group, icon): (SharedString, SharedString) = (group.into(), icon.into());
    let half = t.selected.opacity(t.selected.a * 0.5);
    div().id(id.into()).group(group.clone()).role(gpui::Role::Button).aria_label(label.into())
        .size(u(28.)).flex_none().flex().items_center().justify_center().rounded(u(7.)).cursor_pointer()
        .when(on, |d| d.bg(t.selected)).hover(|d| d.bg(if on { t.selected } else { half }))
        .child(svg().path(icon).size(u(16.)).flex_none().text_color(if on { t.foreground } else { t.muted_foreground })
            .group_hover(group, |s| s.text_color(t.foreground)))
}

/// The box a wire dot is drawn in, and how far outside the pane's edge its middle sits, px.
/// The box only touches the pane, so canvas chrome never overlaps what it serves.
pub const PORT: f32 = 16.;
pub const PORT_OUT: f32 = 8.;

/// A "+" dot to draw a wire from. Overlay chrome: it keeps its screen size at every zoom.
pub fn wire_port(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let t = Tokens::of(cx);
    let group = SharedString::from("wire-port");
    let id = id.into();
    div().id(id).group(group.clone()).relative().size(px(PORT)).flex().items_center().justify_center().rounded_full().cursor_crosshair()
        .child(div().absolute().top(px(1.)).left(px(1.)).size(px(14.)).rounded_full().bg(t.surfaces.raised.background)
            .border_1().border_color(t.foreground.opacity(0.45)).group_hover(group, |s| s.border_color(t.foreground)))
        .child(div().relative().child(Icon::new("plus").size(9.).color(t.foreground)))
}

/// A 120 ms fade-in: a cover in the pane's color that thins to nothing over what it lies on. It is
/// a view so that a step redraws only the pane that watches it, and it asks for frames only while
/// it fades.
pub struct FadeIn { since: Option<Instant>, color: Hsla }

const FADE: Duration = Duration::from_millis(120);

impl FadeIn {
    pub fn new() -> Self { Self { since: None, color: gpui::transparent_black() } }
    pub fn restart(&mut self, color: Hsla, cx: &mut Context<Self>) {
        self.since = (!cx.reduce_motion()).then(|| cx.background_executor().now());
        self.color = color;
    }
}

impl Default for FadeIn { fn default() -> Self { Self::new() } }

impl Render for FadeIn {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let done = self.since.map(|since| cx.background_executor().now().duration_since(since).as_secs_f32() / FADE.as_secs_f32()).filter(|p| *p < 1.);
        match done {
            Some(p) => {
                window.request_animation_frame();
                div().absolute().inset_0().bg(self.color.opacity(1. - p))
            }
            None => { self.since = None; div() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_shows_as_its_tint_asks_and_else_as_its_surface_does() {
        let t = Tokens::light();
        let color = gpui::red();
        let glow = Surface { elevation: Elevation::Glow, ..t.surfaces.pane };
        let flat = Surface { elevation: Elevation::Flat, ..t.surfaces.pane };
        for (color, state, want) in [
            (Some(color), PaneState::Rest, (color.opacity(0.55), 0.)),
            (Some(color), PaneState::Selected, (color, 0.)),
            (Some(color), PaneState::Entered, (color, 1.)),
            (None, PaneState::Selected, (t.foreground.opacity(0.42), 0.)),
            (None, PaneState::Entered, (t.foreground.opacity(0.7), 0.)),
        ] {
            let frame = PaneFrame { state, color, target: false, cell: None, tint: None };
            assert_eq!(pane_line(frame, &flat, &t), want);
        }
        for (surface, tint, lit) in [(flat, None, false), (glow, None, true), (flat, Some(Tint::Haze), true), (glow, Some(Tint::Border), false)] {
            let frame = PaneFrame { state: PaneState::Entered, color: Some(color), target: false, cell: None, tint };
            let mut el = frame.paint(div(), &surface, &t, px(13.));
            let style = el.style().clone();
            assert_eq!(style.border_color == Some(color), !lit, "{tint:?}: a line only without light");
            let shadows = style.box_shadow.unwrap_or_default();
            assert_eq!(shadows.iter().any(|s| s.spread_radius > px(0.)), !lit, "{tint:?}: a ring only with a line");
        }
        // A cell shows its color only when asked, and never a second line beside a focus line.
        let cell = |line, tint| PaneFrame { state: PaneState::Rest, color: Some(color), target: false, cell: Some(Cell { line }), tint };
        assert!(cell(None, None).cell_tint(px(13.)).is_none());
        assert!(cell(None, Some(Tint::Border)).cell_tint(px(13.)).is_some() && cell(None, Some(Tint::Haze)).cell_tint(px(13.)).is_some());
        assert!(cell(Some(color), Some(Tint::Border)).cell_tint(px(13.)).is_none());
    }
}
