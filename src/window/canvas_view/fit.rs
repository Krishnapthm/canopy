//! The fitted pane (canophy law 13): one pane at 100% between the canvas's sides. It is a view of
//! the canvas, not a change to it: the saved document keeps the pane's own place, size and camera.
use super::*;

/// How long a fitted pane's sides have to rest before its terminal takes the new size, so the
/// program inside hears of one resize per drag instead of one per frame.
const SETTLE: Duration = Duration::from_millis(150);

pub(super) struct Fit {
    pub id: String,
    /// The pane's own place and open size, put back when the fit ends.
    rect: canophy::WorldRect,
    size: Option<canophy::Point>,
    /// Where the camera was, for "show all panes".
    camera: canophy::Camera,
    /// The `canvas.fit_padding` it was last placed with.
    pub padding: f32,
    /// Set while the sides are still moving: the terminal keeps its grid until this fires.
    pub settling: Option<Task<()>>,
}

impl State {
    /// Where the pane is put and how big, without a step's side effects ending the fit.
    fn fit_to(&mut self, id: &str, rect: canophy::WorldRect, size: Option<canophy::Point>) {
        if let Some(size) = size {
            canophy::step(&mut self.doc, canophy::Intent::TerminalSize { id: id.to_owned(), size }, &self.viewport);
        }
        canophy::step(&mut self.doc, canophy::Intent::Place(vec![(id.to_owned(), rect)]), &self.viewport);
    }

    /// Ends the fit where the camera stands: the pane gets its own place and size back. Returns
    /// the camera from before the fit.
    pub(super) fn unfit(&mut self) -> Option<canophy::Camera> {
        let fit = self.fit.take()?;
        self.fit_to(&fit.id, fit.rect, fit.size);
        self.shown = None;
        self.layout_motion = None;
        Some(fit.camera)
    }

    /// The document as it is saved: a fit is not part of it.
    pub(super) fn without_fit(&self, doc: &mut Document) {
        let Some(fit) = &self.fit else { return };
        if let Some(pane) = doc.panes.iter_mut().find(|p| p.id == fit.id) {
            pane.rect = fit.rect;
            if let (Some(size), Some(saved)) = (fit.size, pane.saved_size_mut()) { *saved = size; }
        }
        doc.camera = fit.camera;
    }

    /// A fitted pane that closed, moved into a tab or popped out ends the fit.
    pub(super) fn drop_lost_fit(&mut self) {
        let Some(id) = self.fit.as_ref().map(|f| f.id.as_str()) else { return };
        if self.doc.panes.iter().any(|p| p.id == id) && !self.doc.docked(id) && !self.popped.contains_key(id) { return; }
        if let Some(camera) = self.unfit() { self.step(canophy::Intent::Camera(camera)); }
    }

    /// Where a fit would put pane `id` now: its rect (its saved center kept) and the camera that
    /// centers it between the sides `free` of a canvas `canvas` px big.
    fn fit_geometry(&self, id: &str, saved: canophy::Rect, canvas: canophy::Point, free: [f32; 4], most_side: f32) -> Option<(canophy::WorldRect, canophy::Camera)> {
        let pane = self.doc.panes.iter().find(|p| p.id == id)?;
        let [x, y, w, h] = canophy::smart_fit(&canophy::traits(&pane.kind), canvas, free, most_side);
        let rect = canophy::WorldRect::new(saved[0] + (saved[2] - w) / 2., saved[1] + (saved[3] - h) / 2., w, h);
        Some((rect, canophy::Camera::new(rect.x - x, rect.y - y, 1.)))
    }
}

/// A pane's own box: an open terminal's is its saved size, not its pill's.
fn own_box(pane: &canvas::Pane) -> canophy::Rect {
    let [w, h] = pane.size().unwrap_or([pane.rect.w, pane.rect.h]);
    [pane.rect.x, pane.rect.y, w, h]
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

    /// Selects pane `id` and fits it. A pill shows its terminal first. A pane that floats on its
    /// own (pinned, popped out, a sub-agent pill) is only brought into view.
    pub(super) fn fit_pane(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover_orchestrator(window, cx);
        self.show_canvas(window, cx);
        if self.canvas_behind() { return; }
        if self.canvas_state.locked() { self.tile_canvas(true, window, cx); }
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id && self.canvas_state.doc.shown(p)) else { return };
        if pane.terminal().is_some() && pane.size().is_none() { self.set_expanded(id, true, window, cx); }
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return };
        let floats = pane.pinned.is_some() || self.canvas_state.popped.contains_key(id) || self.browser_popped(id)
            || (pane.size().is_none() && !pane.boxed());
        self.canvas_state.selected = vec![id.to_owned()];
        self.canvas_state.mode = true;
        self.focus.focus(window, cx);
        if floats {
            self.reveal_pane(id, window, cx);
            return cx.notify();
        }
        if self.fitted() == Some(id) { return cx.notify(); }
        self.end_canvas_drag(cx);
        let canvas = self.canvas_size(window);
        let state = &mut self.canvas_state;
        let from = state.doc.camera;
        let shown = state.doc.clone();
        // Fitting from one pane to the next keeps the camera from before the first.
        let back = state.unfit().unwrap_or_else(|| state.motion.camera.target().unwrap_or(from));
        let Some(pane) = state.doc.panes.iter().find(|p| p.id == id) else { return };
        let (saved, size) = (own_box(pane), pane.size());
        let (rect, to) = state.fit_geometry(id, saved, canvas, self.shell.sides(), self.person.canvas_fit_padding).expect("the pane is there");
        let original = state.doc.panes.iter().find(|p| p.id == id).map(|p| p.rect).expect("the pane is there");
        state.fit = Some(Fit { id: id.to_owned(), rect: original, size, camera: back, padding: self.person.canvas_fit_padding, settling: None });
        let top = state.doc.panes.iter().map(|p| p.z).max().unwrap_or(0).saturating_add(1);
        if let Some(pane) = state.doc.panes.iter_mut().find(|p| p.id == id && p.z + 1 < top) { pane.z = top; }
        state.fit_to(id, rect, size.map(|_| [rect.w, rect.h]));
        self.ease_fit(shown, from, to, window, cx);
    }

    /// Leaves the fit: the pane goes back to its place and the camera to where it was.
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

    /// The sides moved or the window changed: the fitted pane follows in this same frame, with no
    /// ease, so its two paddings never differ.
    pub(super) fn refit(&mut self, window: &Window, cx: &mut Context<Self>) {
        let canvas = self.canvas_size(window);
        let free = self.shell.sides();
        let most_side = self.person.canvas_fit_padding;
        let state = &mut self.canvas_state;
        let Some((id, rect, size)) = state.fit.as_ref().map(|f| (f.id.clone(), f.rect, f.size)) else { return };
        let saved = size.map_or(rect.array(), |[w, h]| [rect.x, rect.y, w, h]);
        let Some((to, camera)) = state.fit_geometry(&id, saved, canvas, free, most_side) else { return };
        let now = state.doc.panes.iter().find(|p| p.id == id).map(own_box);
        let resized = now.is_some_and(|[_, _, w, h]| (w, h) != (to.w, to.h));
        if let Some(fit) = &mut state.fit { fit.padding = most_side; }
        state.shown = None;
        state.layout_motion = None;
        state.motion.camera = canophy::Motion::Rested;
        state.fit_to(&id, to, size.map(|_| [to.w, to.h]));
        state.step(canophy::Intent::Camera(camera));
        if resized && size.is_some() {
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SETTLE).await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(fit) = &mut this.canvas_state.fit { fit.settling = None; }
                    cx.notify();
                });
            });
            if let Some(fit) = &mut self.canvas_state.fit { fit.settling = Some(task); }
        }
    }
}
