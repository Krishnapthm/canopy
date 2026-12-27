//! The fitted pane (canophy law 13): one pane at 100% between the canvas's sides and the others in
//! one row beside it. It is a view of the canvas, not a change to it: the saved document keeps
//! every pane's own place and size, and the camera.
use super::*;

/// How long the sides have to rest before a fitted or tiled terminal takes its new size, so the
/// program inside hears of one resize per drag instead of one per frame.
const SETTLE: Duration = Duration::from_millis(150);

pub(super) struct Fit {
    pub id: String,
    /// The panes of the row as they stood before it, put back when the fit ends.
    row: Vec<Saved>,
    /// Row px (`canophy::fit_row`) to world px. Kept from the first pane fitted, so stepping to
    /// another one only moves the camera.
    shift: canophy::Point,
    /// Where the camera was, for "show all panes".
    camera: canophy::Camera,
    /// The `canvas.fit_padding` it was last placed with.
    pub padding: f32,
    /// Whether entering a pane began it (law 5): leaving the pane then ends it.
    entered: bool,
}

/// One pane's own place and open size.
struct Saved {
    id: String,
    rect: canophy::WorldRect,
    size: Option<canophy::Point>,
}

impl Saved {
    fn put_back(&self, doc: &mut Document) {
        let Some(pane) = doc.panes.iter_mut().find(|p| p.id == self.id) else { return };
        pane.rect = self.rect;
        if let (Some(size), Some(saved)) = (self.size, pane.size_mut()) { *saved = size; }
    }
}

/// The middle of a pane's own box.
fn center(pane: &canvas::Pane) -> canophy::Point {
    let [w, h] = pane.size().unwrap_or([pane.rect.w, pane.rect.h]);
    [pane.rect.x + w / 2., pane.rect.y + h / 2.]
}

impl State {
    /// Whether pane `id` stands in the fitted row.
    pub(super) fn in_row(&self, id: &str) -> bool {
        self.fit.as_ref().is_some_and(|fit| fit.row.iter().any(|saved| saved.id == id))
    }

    /// Whether the canvas leaves `pane` out: the row has the canvas to itself, so a pane that is
    /// in neither the row nor pinned over it waits for the fit to end.
    pub(super) fn off_row(&self, pane: &canvas::Pane) -> bool {
        self.fit.is_some() && pane.pinned.is_none() && !self.in_row(&pane.id)
    }

    /// The own open size of a terminal that is a neighbour in the fitted row.
    pub(super) fn row_size(&self, id: &str) -> Option<canophy::Point> {
        let fit = self.fit.as_ref().filter(|fit| fit.id != id)?;
        fit.row.iter().find(|saved| saved.id == id)?.size
    }

    /// Puts every pane of the row back and hands over the fit.
    fn take_fit(&mut self) -> Option<Fit> {
        let fit = self.fit.take()?;
        for saved in &fit.row { saved.put_back(&mut self.doc); }
        self.shown = None;
        self.layout_motion = None;
        Some(fit)
    }

    /// Ends the fit: every pane gets its own place and size back, and the fitted one stays where
    /// it is on screen. Returns the camera from before the fit.
    pub(super) fn unfit(&mut self) -> Option<canophy::Camera> {
        let id = self.fit.as_ref()?.id.clone();
        let find = |doc: &Document| doc.panes.iter().find(|p| p.id == id).map(center);
        let in_row = find(&self.doc);
        let fit = self.take_fit()?;
        self.settling = None;
        if let (Some(from), Some(to)) = (in_row, find(&self.doc)) {
            let [x, y] = self.doc.camera.origin();
            self.doc.camera = canophy::Camera::new(x + to[0] - from[0], y + to[1] - from[1], self.doc.camera.zoom());
        }
        Some(fit.camera)
    }

    /// The document as it is saved: a fit is not part of it.
    pub(super) fn without_fit(&self, doc: &mut Document) {
        let Some(fit) = &self.fit else { return };
        for saved in &fit.row { saved.put_back(doc); }
        doc.camera = fit.camera;
    }

    /// A fitted pane that closed, moved into a tab or popped out ends the fit.
    pub(super) fn drop_lost_fit(&mut self) {
        let Some(id) = self.fit.as_ref().map(|f| f.id.as_str()) else { return };
        if self.doc.panes.iter().any(|p| p.id == id) && !self.doc.docked(id) && !self.popped.contains_key(id) { return; }
        if let Some(camera) = self.unfit() { self.step(canophy::Intent::Camera(camera)); }
    }
}

impl AppWindow {
    /// The pane that is fitted now.
    pub(in crate::window) fn fitted(&self) -> Option<&str> {
        self.canvas_state.fit.as_ref().map(|fit| fit.id.as_str())
    }

    fn canvas_size(&self, window: &Window) -> canophy::Point {
        let size = self.canvas_bounds().map_or(window.viewport_size(), |b| b.size);
        [size.width.into(), size.height.into()]
    }

    /// Whether a fit stands `pane` in its row: every pane the canvas draws, but not one that
    /// floats on its own (pinned, popped out).
    fn row_holds(&self, pane: &canvas::Pane) -> bool {
        let state = &self.canvas_state;
        state.doc.shown(pane) && pane.pinned.is_none() && !state.popped.contains_key(&pane.id) && !self.browser_popped(&pane.id)
            // A kept grid stands on its own; stepping to it opens it.
            && state.doc.grid_of(&pane.id).is_none()
            && (pane.terminal().is_none() || canvas::view_allows(&state.doc.view,
                self.live.get(&pane.id).is_some_and(canvas_agent) || self.paused_agent(pane).is_some()))
    }

    /// Stands the row up around pane `id`, on a document that holds no fit, and returns the
    /// camera that puts `id` between the sides. Every pane takes the fitted box; only the
    /// fitted terminal's grid follows it (`sync_panes`). `shift` is None for a new row, which
    /// keeps the center of `id`.
    fn lay_row(&mut self, id: &str, canvas: canophy::Point, shift: Option<canophy::Point>, back: canophy::Camera, entered: bool) -> Option<canophy::Camera> {
        let mut panes: Vec<_> = self.canvas_state.doc.panes.iter().filter(|p| self.row_holds(p)).collect();
        panes.sort_by_cached_key(|p| (self.pane_number(&p.id).unwrap_or_default(), p.id.clone()));
        let at = panes.iter().position(|p| p.id == id)?;
        let traits: Vec<_> = panes.iter().map(|p| canophy::traits(&p.kind)).collect();
        let rects = canophy::fit_row(&traits, canvas, self.shell.sides(), self.person.canvas_fit_padding);
        let [x, y, w, h] = rects[at];
        let shift = shift.unwrap_or_else(|| { let c = center(panes[at]); [c[0] - x - w / 2., c[1] - y - h / 2.] });
        let row: Vec<_> = panes.iter().map(|p| Saved { id: p.id.clone(), rect: p.rect, size: p.size() }).collect();
        let places: Vec<_> = panes.iter().zip(&rects).map(|(pane, &[x, y, w, h])| {
            (pane.id.clone(), canophy::WorldRect::new(x + shift[0], y + shift[1], w, h))
        }).collect();
        let state = &mut self.canvas_state;
        for (saved, (_, rect)) in row.iter().zip(&places) {
            if saved.size.is_some() {
                canophy::step(&mut state.doc, canophy::Intent::TerminalSize { id: saved.id.clone(), size: [rect.w, rect.h] }, &state.viewport);
            }
        }
        canophy::step(&mut state.doc, canophy::Intent::Place(places), &state.viewport);
        state.fit = Some(Fit { id: id.to_owned(), row, shift, camera: back, padding: self.person.canvas_fit_padding, entered });
        // Screen is world less the camera. The first slot is centered between the sides, so the
        // camera moves on by how far along the row the fitted one stands.
        let along = x + w / 2. - (rects[0][0] + rects[0][2] / 2.);
        Some(canophy::Camera::new(shift[0] + along, shift[1], 1.))
    }

    /// Selects pane `id` and fits it, or opens the grid it stands in. A pane that floats on its own (pinned, popped out) is only
    /// brought into view.
    pub(super) fn fit_pane(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover_orchestrator(window, cx);
        self.show_canvas(window, cx);
        if self.canvas_behind() { return; }
        self.leave_tile(self.person.tile_zoom_out, window, cx);
        if self.open_grid(id, window, cx) { return; }
        if !self.canvas_state.doc.panes.iter().any(|p| p.id == id && self.canvas_state.doc.shown(p)) { return; }
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return };
        let floats = pane.pinned.is_some() || self.canvas_state.popped.contains_key(id) || self.browser_popped(id);
        self.canvas_state.selected = vec![id.to_owned()];
        self.canvas_state.mode = true;
        self.focus.focus(window, cx);
        if floats {
            self.reveal_pane(id, window, cx);
            return cx.notify();
        }
        if self.fitted() == Some(id) { return cx.notify(); }
        self.stand_fit(id, false, window, cx);
    }

    /// Entering a pane on the canvas fits it (law 5), whatever its kind. A pane that floats on its
    /// own stays where it is, and one in a kept grid opens the grid.
    pub(super) fn enter_fit(&mut self, id: &str, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        if person && self.open_grid(id, window, cx) { self.canvas_state.mode = false; return; }
        if self.canvas_state.popped.contains_key(id) || self.fitted() == Some(id) { return; }
        if self.canvas_state.tile.is_some() || self.canvas_behind() { return; }
        if person && self.person.zoom_on_enter { self.stand_fit(id, true, window, cx); } else { self.canvas_state.unfit(); }
    }

    /// Leaving the pane puts back the view from before entering it. A fit that was there first
    /// stays, and a pan or a zoom has already ended it.
    pub(super) fn leave_entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.fit.as_ref().is_some_and(|fit| fit.entered) { self.leave_fit(window, cx); }
    }

    /// Stands the row up around pane `id` and eases to it. From one fitted pane to the next the
    /// row stays where it is, and so do the camera from before the first and what ends the fit.
    fn stand_fit(&mut self, id: &str, entered: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.canvas_state.doc.panes.iter().any(|p| p.id == id && self.row_holds(p)) {
            self.canvas_state.unfit();
            return;
        }
        // What is on screen now, to ease from.
        let state = &self.canvas_state;
        let (from, shown) = (state.doc.camera, state.doc.clone());
        let held = state.fit.as_ref().map(|fit| (fit.camera, fit.shift, fit.entered));
        let entered = held.map_or(entered, |(.., entered)| entered);
        self.end_canvas_drag(cx);
        self.number_panes();
        let canvas = self.canvas_size(window);
        let state = &mut self.canvas_state;
        state.unfit();
        let back = held.map_or_else(|| state.motion.camera.target().unwrap_or(from), |(back, ..)| back);
        let top = state.doc.panes.iter().map(|p| p.z).max().unwrap_or(0).saturating_add(1);
        if let Some(pane) = state.doc.panes.iter_mut().find(|p| p.id == id && p.z + 1 < top) { pane.z = top; }
        let Some(to) = self.lay_row(id, canvas, held.map(|(_, shift, _)| shift), back, entered) else { return };
        self.ease_fit(shown, from, to, window, cx);
    }

    /// Leaves the fit: the panes go back to their places and the camera to where it was.
    pub(super) fn leave_fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        let (shown, from) = (state.doc.clone(), state.doc.camera);
        let Some(to) = state.unfit() else { return };
        self.ease_fit(shown, from, to, window, cx);
    }

    /// Eases from the document `shown` and the camera `from` to what the document holds and `to`,
    /// with the canvas's own pane and camera motions.
    fn ease_fit(&mut self, shown: Document, from: canophy::Camera, to: canophy::Camera, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        state.shown = Some(shown);
        canophy::step(&mut state.doc, canophy::Intent::Camera(from), &state.viewport);
        state.motion.camera = canophy::Motion::ease(from, to, state.viewport.center(), std::time::Instant::now());
        self.animate_camera(window, cx);
        self.animate_layout(window, cx);
        self.load_previews(None, window, cx);
        self.sync(window, cx);
        cx.notify();
    }

    /// Whether a pane joined or left the row since it was stood up.
    pub(super) fn row_changed(&self) -> bool {
        let Some(fit) = &self.canvas_state.fit else { return false };
        let mut holds = 0;
        for pane in self.canvas_state.doc.panes.iter().filter(|p| self.row_holds(p)) {
            if !self.canvas_state.in_row(&pane.id) { return true; }
            holds += 1;
        }
        holds != fit.row.len()
    }

    /// The sides moved, the window changed or the row did: it follows in this same frame, with
    /// no ease, so the fitted pane's two paddings never differ.
    pub(super) fn refit(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some((id, shift, back, entered)) = self.canvas_state.fit.as_ref().map(|f| (f.id.clone(), f.shift, f.camera, f.entered)) else { return };
        // A fitted pane that is gone is `drop_lost_fit`'s to end.
        if !self.canvas_state.doc.panes.iter().any(|p| p.id == id && self.row_holds(p)) { return; }
        let canvas = self.canvas_size(window);
        let state = &mut self.canvas_state;
        let size = |doc: &Document| doc.panes.iter().find(|p| p.id == id).and_then(|p| p.size());
        let now = size(&state.doc);
        // shortcut: a pane that opened while fitted keeps the place it was given beside the
        // row; the next layout solve after the fit sorts out an overlap.
        state.take_fit();
        state.motion.camera = canophy::Motion::Rested;
        let Some(camera) = self.lay_row(&id, canvas, Some(shift), back, entered) else { return };
        let state = &mut self.canvas_state;
        let resized = size(&state.doc) != now;
        state.step(canophy::Intent::Camera(camera));
        if resized { self.settle_grids(cx); }
    }

    /// The sides are moving: the fitted or tiled terminals keep their grids until they rest.
    pub(super) fn settle_grids(&mut self, cx: &mut Context<Self>) {
        self.canvas_state.settling = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |this, cx| {
                this.canvas_state.settling = None;
                cx.notify();
            });
        }));
    }
}
