//! Where a new pane lands: one rule for every way a pane opens.
//! docs/site/content/canvas.md explains it.
use super::*;
use crate::settings::{CanvasPush, NewPaneAt, Person, Side};

/// What asked for a new pane, which decides where it lands.
pub(in crate::window) enum Spawn {
    /// The spot nearest a top left the caller chose, such as a click on the canvas.
    At(canophy::Point),
    /// A command's `point`, taken as given: the pane lands there and the others make room.
    Exact(canophy::Point),
    /// Beside a pane: a helper's parent, or the agent a pane is wired to.
    Beside(String, Side),
    /// Nobody said. `cursor` is the world point under the mouse, for a person with it on the canvas.
    User { cursor: Option<canophy::Point> },
}

/// The top left for the new pane `id` of `size` in the place `space`. `focus` is the pane in use.
/// With `canvas.push = off` panes may overlap, so the pane lands where asked; else on the nearest
/// spot clear of every other pane, so nothing has to move.
#[allow(clippy::too_many_arguments)]
fn spot(doc: &Document, view: &canophy::Viewport, person: &Person, spawn: &Spawn, id: &str, size: canophy::Point, space: Option<&str>, focus: Option<&str>) -> canophy::Point {
    let gap = person.canvas_gap;
    let find = |other: &str| doc.panes.iter().find(|p| p.id == other && other != id
        && p.space.as_deref() == space && p.pinned.is_none() && !doc.docked(other));
    let beside = |other: &str, side: Side| find(other).map(|pane| {
        // A grid is one block: the new pane goes beside all of it.
        let [x, y, w, _] = doc.grid_of(other).map_or_else(|| pane.footprint(), |grid| grid.area);
        match side { Side::Right => [x + w + gap, y], Side::Left => [x - gap - size[0], y] }
    });
    let centred = |[x, y]: canophy::Point| [x - size[0] / 2., y - size[1] / 2.];
    let [ox, oy, ow, oh] = view.open;
    let middle = || centred(doc.camera.to_world([ox + ow / 2., oy + oh / 2.]));
    // A pane in use that is off screen is not where the person is looking.
    let in_view = |other: &&str| find(other).is_some_and(|pane| canophy::units::intersects(doc.camera.rect_to_screen(pane.footprint()), view.open));
    // Another place's cursor and camera mean nothing here.
    let here = doc.room.as_deref() == space;
    let want = match spawn {
        Spawn::Exact(point) => return *point,
        Spawn::At(point) => *point,
        Spawn::Beside(other, side) => beside(other, *side).unwrap_or_else(middle),
        Spawn::User { cursor } => match (person.canvas_new_pane_at, cursor.filter(|_| here)) {
            (NewPaneAt::Cursor, Some(cursor)) => centred(cursor),
            (NewPaneAt::ViewCenter, _) => middle(),
            (NewPaneAt::Cursor | NewPaneAt::Focus, _) => focus.filter(in_view).and_then(|other| beside(other, Side::Right)).unwrap_or_else(middle),
        },
    };
    match person.canvas_push {
        CanvasPush::Off => want,
        CanvasPush::Live | CanvasPush::Drop => doc.clear_spot(want, size, space, gap, |other| other == id),
    }
}

impl State {
    /// [`spot`] on this canvas. A fitted row is a passing view, so a pane opened over one is
    /// placed among the panes' own places.
    pub(super) fn spawn_spot(&self, person: &Person, spawn: &Spawn, id: &str, size: canophy::Point, space: Option<&str>) -> canophy::Point {
        let focus = self.selected.iter().rev().find(|other| *other != id).map(String::as_str);
        let Some(fitted) = self.fit.as_ref().map(|fit| fit.id.clone()) else {
            return spot(&self.doc, &self.viewport, person, spawn, id, size, space, focus);
        };
        let mut doc = self.doc.clone();
        self.without_fit(&mut doc);
        let beside = matches!(spawn, Spawn::User { .. }).then_some(Spawn::Beside(fitted, Side::Right));
        spot(&doc, &self.viewport, person, beside.as_ref().unwrap_or(spawn), id, size, space, focus)
    }
}

impl AppWindow {
    /// What a pane the person or an agent opens with no place in mind is placed by. Only a
    /// person's mouse counts, resting on open canvas in the window in front.
    pub(super) fn user_spawn(&self, person: bool, window: &Window) -> Spawn {
        let mouse = window.mouse_position();
        let cursor = self.canvas_bounds()
            .filter(|bounds| person && window.is_window_hovered() && !self.canvas_behind()
                && bounds.contains(&mouse) && !self.canvas_chrome_at(mouse))
            .map(|bounds| {
                let p = mouse - bounds.origin;
                self.canvas_state.doc.camera.to_world([p.x.into(), p.y.into()])
            });
        Spawn::User { cursor }
    }

    /// Moves the pane `id`, just opened, to its spot.
    pub(super) fn seat_new(&mut self, id: &str, spawn: &Spawn) {
        let state = &mut self.canvas_state;
        let Some(pane) = state.doc.panes.iter().find(|p| p.id == id) else { return };
        let [_, _, w, h] = pane.footprint();
        let (rect, space) = (pane.rect, pane.space.clone());
        let [x, y] = state.spawn_spot(&self.person, spawn, id, [w, h], space.as_deref());
        state.step(canophy::Intent::Place(vec![(id.to_owned(), canophy::WorldRect { x, y, ..rect })]));
    }
}
