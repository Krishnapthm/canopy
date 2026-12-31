//! Tile view: the canvas's panes as one sheet of cells parted by 1 px lines, its split commands
//! and divider input, and the toolbar tucked under it. A layout with tabs has its own trees.
use super::*;
use crate::canophy::{Direction, Split};
use crate::layout::{Axis, Edge};
use crate::settings::{CanvasSplit, TileArrows, TileToolbar, TileZoomOut};
use ai_elements::OnSurface as _;

/// What tile view took out of the way when it began, for leaving it to bring back.
#[derive(Default)]
pub(super) struct Dock {
    /// The tab that was in front of the canvas.
    pub tab: Option<canvas::PanelTab>,
    /// The file column was showing.
    pub files: bool,
}

/// What leaving the open grid does with its panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::window) enum Leave {
    /// It stays on the canvas as one block (law 14).
    Keep,
    /// The person takes it apart: its panes stay where the grid was.
    Gather,
    /// The app takes it apart (undo, a plan that was answered, a save): every pane and the view
    /// go back as they were.
    Restore,
}

impl From<TileZoomOut> for Leave {
    fn from(how: TileZoomOut) -> Self {
        match how { TileZoomOut::Keep => Self::Keep, TileZoomOut::Ungroup => Self::Restore }
    }
}

/// Ends the open grid on `doc`; leaving runs it, and so does every save made while tiled. The
/// space cards and (`restore_dock`) the files it hid come back. `how` says what happens to the
/// members; a grid of one pane kept is restored. Returns how far the grid had to step aside for the panes around it.
pub(super) fn put_back(tile: &Tile, doc: &mut Document, viewport: &canophy::Viewport, how: impl Into<Leave>, restore_dock: bool) -> canophy::Point {
    use canophy::Intent;
    let how = how.into();
    if restore_dock && tile.dock.files { doc.panel.tree_hidden = false; }
    for (id, rect) in &tile.cards {
        if let Some(card) = doc.spaces.iter_mut().find(|s| s.space == *id) { card.rect = *rect; }
    }
    let kept = tile.tree.as_ref().filter(|tree| how == Leave::Keep && matches!(tree, Split::Node { .. }));
    let Some(tree) = kept else {
        let cells = tile.tree.as_ref().map(|tree| tree.cells(tile.area, tile.gap, tile.scale)).unwrap_or_default();
        let camera = match how {
            Leave::Gather => {
                doc.gather(&cells, &tile.before);
                let rects: Vec<_> = doc.panes.iter().filter(|p| cells.iter().any(|(id, _)| *id == p.id)).map(canvas::Pane::footprint).collect();
                canophy::keep_in_view(tile.camera, &rects, viewport.open)
            }
            Leave::Keep | Leave::Restore => {
                doc.scatter(&cells, &tile.before, tile.kept);
                tile.camera
            }
        };
        canophy::step(doc, Intent::Camera(camera), viewport);
        return [0., 0.];
    };
    // A pane that left the open grid goes back alone.
    let (before, left): (Vec<_>, Vec<_>) = tile.before.iter().cloned().partition(|s| tree.contains(&s.id));
    doc.scatter(&[], &left, tile.kept);
    let [x, y, w, h] = tile.area;
    // A new block takes a free spot, so no other pane has to move for it.
    let [ax, ay] = if tile.kept { [x, y] } else { doc.clear_spot([x, y], [w, h], doc.room.as_deref(), 24., |id| tree.contains(id)) };
    let area = [ax, ay, w, h];
    doc.grids.push(canvas::Grid { space: doc.room.clone(), tree: tree.clone(), area, gap: tile.gap, scale: tile.scale, text: tile.text, before });
    // Back to the view it was opened from, or, the first time, to the whole block.
    let mut camera = tile.camera;
    if !tile.kept { canophy::focus_fit(&mut camera, &mut None, &[area], viewport.open); }
    canophy::step(doc, Intent::Camera(camera), viewport);
    [ax - x, ay - y]
}

impl Tile {
    pub(super) fn contains(&self, id: &str) -> bool {
        self.tree.as_ref().is_some_and(|tree| tree.contains(id))
    }

    pub(super) fn hides(&self, id: &str) -> bool {
        self.zoomed.as_deref().is_some_and(|zoomed| zoomed != id) && self.contains(id)
    }

    pub(super) fn insert(&mut self, target: Option<&str>, id: String, dir: Direction, ratio: f32) {
        self.divider_drag = None;
        self.zoomed = None;
        let Some(tree) = &mut self.tree else {
            self.tree = Some(Split::Leaf(id));
            return;
        };
        let mut target = target.map(str::to_owned).unwrap_or_else(|| tree.first_leaf().to_owned());
        // A target that left the tree (closed, hidden) must not strand the new pane.
        if !tree.contains(&target) { target = tree.first_leaf().to_owned(); }
        tree.split(&target, id, dir, ratio);
    }

    pub(super) fn rects(&self, gap: f32) -> Vec<(String, canophy::Rect)> {
        let mut rects = self.tree.as_ref().map(|tree| tree.cells(self.area, gap, self.scale)).unwrap_or_default();
        if let Some((_, rect)) = rects.iter_mut().find(|(id, _)| self.zoomed.as_ref() == Some(id)) {
            *rect = self.snap(self.area);
        }
        rects
    }

    fn snap(&self, rect: canophy::Rect) -> canophy::Rect { canophy::split::snap(self.area, self.scale, rect) }
}

/// How far out a pinch has to go before the grid lets go of it, as a zoom.
const LET_GO: f32 = 0.94;

/// How tall the strip at the bottom edge is that brings the tucked toolbar up (docked, floating),
/// how much of it shows while tucked, and the height of what floats down there. px at 100%.
const NEAR: [f32; 2] = [20., 16.];
const PEEK: [f32; 2] = [5., 6.];
const TOOLS: f32 = 42.;

/// Something laid `down` px below where it is at rest, moving there as panels do.
#[derive(IntoElement)]
pub(in crate::window) struct Tuck {
    pub id: &'static str,
    pub down: f32,
    pub place: Box<dyn FnOnce(f32) -> AnyElement>,
}

impl RenderOnce for Tuck {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.place)(gpui_base::transition((self.id, "tuck"), self.down, ai_elements::panel_transition(), window, cx))
    }
}

/// `el` with each corner its own radius, world px: top left, top right, bottom right, bottom left.
pub(super) fn rounded<E: Styled>(el: E, [tl, tr, br, bl]: [f32; 4]) -> E {
    el.rounded_tl(wpx(tl)).rounded_tr(wpx(tr)).rounded_br(wpx(br)).rounded_bl(wpx(bl))
}

impl AppWindow {
    /// Every terminal in a grid, open or kept, draws at the text zoom its grid shares; every other
    /// one at its own. Call when tiles or the
    /// shared zoom change.
    pub(in crate::window) fn sync_tile_text(&self, cx: &mut App) {
        let state = &self.canvas_state;
        for (slot, term) in &self.terms {
            let zoom = slot.strip_prefix("canvas:").and_then(|id| match &state.tile {
                Some(tile) if tile.contains(id) => Some(tile.text),
                _ => state.doc.grid_of(id).map(|grid| grid.text),
            });
            term.view.update(cx, |view, cx| view.set_tile_zoom(zoom, cx));
        }
    }

    /// Whether the toolbar is tucked under the sheet (`tile.toolbar`).
    pub(in crate::window) fn tucks_tools(&self) -> bool {
        // shortcut: a toolbar dragged to another edge stays up, tuck each edge when someone asks.
        self.canvas_state.locked() && self.person.tile_toolbar == TileToolbar::Tucked
            && !self.chrome.walk().iter().flat_map(|n| &n.floating).any(|f| f.id == "toolbar" && f.edge != Edge::Bottom)
    }

    /// Whether the grid is what the center shows, not a tab opened over it.
    pub(in crate::window) fn grid_in_front(&self) -> bool {
        self.canvas_state.locked() && !self.canvas_behind()
    }

    /// How far below its place the tucked toolbar, or the island beside it, is drawn now: `margin`
    /// is what it keeps from the window's edge and `height` its own.
    pub(in crate::window) fn tucked_by(&self, margin: f32, height: f32) -> f32 {
        let state = &self.canvas_state;
        if !self.tucks_tools() || !self.grid_in_front() || state.tools_pointer || state.tools_focused { return 0.; }
        margin + height - PEEK[usize::from(settings::get().shell.floats())] * shell::scale()
    }

    /// The pointer moved: at the bottom edge it brings the tucked toolbar up, and away from it
    /// (once up, past its top) the toolbar goes back. Nothing but this check runs for a move.
    pub(super) fn tools_near(&mut self, e: &MouseMoveEvent, canvas: Bounds<Pixels>, cx: &mut Context<Self>) {
        if !self.tucks_tools() || e.pressed_button.is_some() { return; }
        let shell = &settings::get().shell;
        let [left, _, right, _] = self.shell.free;
        let reach = if self.canvas_state.tools_pointer { 2. * shell.raised.gap + TOOLS } else { NEAR[usize::from(shell.floats())] };
        let at = e.position;
        let near = at.y <= canvas.bottom() && at.y >= canvas.bottom() - px(reach * shell::scale())
            && at.x >= canvas.left() + px(left) && at.x <= canvas.right() - px(right);
        if near != self.canvas_state.tools_pointer {
            self.canvas_state.tools_pointer = near;
            cx.notify();
        }
    }

    /// Leaves the open grid, its panes as `how` says.
    pub(super) fn leave_tile(&mut self, how: impl Into<Leave>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.canvas_state.locked() { return; }
        let how = how.into();
        self.end_canvas_drag(cx);
        let state = &mut self.canvas_state;
        let (before, from) = (state.doc.clone(), state.doc.camera);
        let kept = state.tile.as_ref().filter(|t| t.kept).and_then(|t| t.tree.as_ref()).map(|tree| tree.first_leaf().to_owned());
        let grids = state.doc.grids.len();
        let [x, y] = state.untile(how, self.person.tile_restore_dock, self.person.tile_gap);
        let stands = state.doc.grids.len() > grids;
        // The file column this may bring back changes the canvas, but the view returns as it was.
        self.place_shell(window);
        self.set_viewport(None, window);
        let state = &mut self.canvas_state;
        // Clicking a tile entered it; outside tile view nothing is entered until a double-click.
        state.mode = true;
        // A grid that stays stays on screen too: the camera took the step it took.
        state.shown = Some(if stands { state.doc.clone() } else { before });
        let to = state.doc.camera;
        state.step(canophy::Intent::Camera(canophy::Camera::new(from.origin()[0] + x, from.origin()[1] + y, from.zoom())));
        let from = state.doc.camera;
        state.motion.camera = canophy::Motion::ease(from, to, state.viewport.center(), std::time::Instant::now());
        if stands {
            self.focus.focus(window, cx);
            // It may have grown while it was open: what it now covers makes room.
            if let Some(first) = kept { self.solve_layout(Some(&first), None, cx); }
        }
        self.animate_camera(window, cx);
        self.sync_tile_text(cx);
        self.animate_layout(window, cx);
        self.load_previews(None, window, cx);
        self.sync(window, cx);
        cx.notify();
    }

    /// Zooms out of the open grid and leaves it on the canvas. False when no grid is in front, or
    /// `tile.zoom_out` leaves that to the Grid button.
    pub(super) fn zoom_out_of_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.grid_in_front() || self.person.tile_zoom_out != TileZoomOut::Keep { return false; }
        self.leave_tile(TileZoomOut::Keep, window, cx);
        true
    }

    /// A pinch or a modified wheel over the open grid, by zoom `factor`: zooms out of it once that
    /// is more than a slip of the fingers. True when the canvas is free for the gesture to go on.
    pub(super) fn pull_out_of_grid(&mut self, factor: f32, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(tile) = &mut self.canvas_state.tile else { return true };
        tile.pull = (tile.pull * factor).min(1.);
        tile.pull < LET_GO && self.zoom_out_of_grid(window, cx)
    }

    /// Opens the kept grid pane `id` stands in, with that pane in use. False: it stands in none.
    pub(super) fn open_grid(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.canvas_state.locked() || self.canvas_state.doc.grid_of(id).is_none() { return false; }
        self.canvas_state.selected = vec![id.to_owned()];
        self.tile_canvas(true, window, cx);
        if self.canvas_state.locked() { self.focus_canvas_pane(id.to_owned(), window, cx); }
        true
    }

    /// The kept grid a click ending now opens (`tile.open_on`), by the pane that was pressed.
    pub(super) fn clicked_grid(&self, e: &MouseUpEvent) -> Option<String> {
        let state = &self.canvas_state;
        if self.person.tile_open_on != crate::settings::TileOpenOn::Click || state.drag_live || e.modifiers.modified() { return None; }
        let pressed = match (&state.preview_drag, &state.drag) {
            (Some((id, None, _)), _) | (None, Some((Some(id), _))) => id,
            _ => return None,
        };
        state.doc.grid_of(pressed).map(|_| pressed.clone())
    }

    /// `canvas.ungroup`: takes apart the grid a pane is in, open or kept.
    pub(in crate::window) fn ungroup(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        let Some(id) = Self::arg(args, "pane").map(str::to_owned).or_else(|| state.selected.last().cloned()) else {
            return self.fail("Select a pane of the grid first");
        };
        if state.tile.as_ref().is_some_and(|tile| tile.contains(&id)) { return self.leave_tile(Leave::Gather, window, cx); }
        let Some(at) = state.doc.grids.iter().position(|g| g.tree.contains(&id)) else {
            return self.fail(format!("Pane {id:?} is in no grid"));
        };
        self.end_canvas_drag(cx);
        let state = &mut self.canvas_state;
        state.shown = Some(state.doc.clone());
        // Undo would put panes back into a grid that is gone.
        state.undo = None;
        let grid = state.doc.grids.remove(at);
        state.doc.gather(&grid.cells(), &grid.before);
        self.sync_tile_text(cx);
        self.animate_layout(window, cx);
    }

    /// The free canvas's pane corners. Cells are square but for the sheet's own corners.
    pub(super) fn canvas_corner_radius(&self, cx: &App) -> f32 {
        if self.canvas_state.locked() { 0. }
        else { self.person.canvas_corner_radius.unwrap_or_else(|| ai_elements::Tokens::of(cx).surfaces.pane.radius) }
    }

    /// Pane `id`'s corner radii: a cell takes the sheet's radius where it is in the sheet's corner.
    pub(super) fn pane_radii(&self, id: &str, cx: &App) -> [f32; 4] {
        let state = &self.canvas_state;
        let sheet = match &state.tile {
            Some(tile) if tile.contains(id) => Some((tile.area, ai_elements::Tokens::of(cx).surfaces.panel.radius)),
            // A kept grid has the outline of one pane.
            _ => state.doc.grid_of(id).map(|grid| (grid.area, self.canvas_corner_radius(cx))),
        };
        let Some((([ax, ay, aw, ah], radius), pane)) = sheet.zip(state.doc.panes.iter().find(|p| p.id == id)) else {
            return [self.canvas_corner_radius(cx); 4];
        };
        let [x, y, w, h] = pane.rect.array();
        let at = |a: f32, b: f32| (a - b).abs() < 1.;
        let (left, top, right, bottom) = (at(x, ax), at(y, ay), at(x + w, ax + aw), at(y + h, ay + ah));
        [left && top, right && top, right && bottom, left && bottom].map(|corner| if corner { radius } else { 0. })
    }

    /// What a tiled pane does beyond a free one: dims while another is in use, and takes the
    /// keyboard on hover where `tile.focus_follows_mouse` asks.
    pub(super) fn as_cell(&self, el: gpui::Stateful<Div>, id: &str, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let state = &self.canvas_state;
        if !state.tile.as_ref().is_some_and(|tile| tile.contains(id)) { return el; }
        let id = id.to_owned();
        el.when(!state.selected.contains(&id), |d| d.opacity(self.person.tile_dim_inactive))
            .when(self.person.tile_focus_follows_mouse, |d| {
                d.on_hover(cx.listener(move |this, hovered, window, cx| this.terminal_hover(&id, *hovered, window, cx)))
            })
    }

    /// The sheet on screen, once it has stopped moving, with the surface its outer corners and
    /// line come from: only where panels float is it a thing of its own.
    fn sheet_box(&self, cx: &App) -> Option<(Div, ai_elements::Surface)> {
        let state = &self.canvas_state;
        let tile = state.tile.as_ref().filter(|_| state.layout_motion.is_none() && state.motion.camera.target().is_none())?;
        let surface = ai_elements::Tokens::of(cx).surfaces.panel;
        // With a gap asked for between cells there is no one sheet to frame.
        if surface.gap == 0. || self.person.tile_gap > 0. { return None; }
        let [x, y, w, h] = state.doc.camera.rect_to_screen(tile.area);
        let el = div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).rounded(px(surface.radius * shell::scale()));
        Some((el, surface))
    }

    /// The kept grids in view, each as one free pane looks: what lies under its cells, and the lines
    /// between and around them, with where each is painted among the panes.
    #[allow(clippy::type_complexity)]
    pub(super) fn kept_sheets(&self, doc: &Document, viewport: canophy::Point, cx: &App) -> Vec<(((bool, bool, u64), AnyElement), ((bool, bool, u64), AnyElement))> {
        let tokens = ai_elements::Tokens::of(cx);
        let camera = doc.camera;
        doc.grids.iter().filter(|grid| doc.shows(grid.space.as_ref()) && self.canvas_state.fit.is_none()).filter_map(|grid| {
            let cells: Vec<_> = doc.panes.iter().filter(|p| grid.tree.contains(&p.id)).collect();
            // Where its panes are drawn now: a grid being pushed aside eases with them.
            let area = canophy::union(&cells.iter().map(|p| p.rect.array()).collect::<Vec<_>>())?;
            if !canophy::visible(camera, area, viewport) { return None; }
            let (under, over) = (cells.iter().map(|p| p.z).min()?, cells.iter().map(|p| p.z).max()?);
            let zoom = camera.zoom();
            let [left, top, width, height] = camera.rect_to_screen(area);
            let sheet = || div().absolute().left(px(left)).top(px(top)).w(px(width)).h(px(height));
            let radius = px(self.canvas_corner_radius(cx) * zoom);
            let line = (self.person.tile_divider_width * zoom).max(1. / grid.scale);
            let color = settings::color_or_literal(&self.person.tile_divider_color);
            let lines = grid.tree.dividers(area, grid.gap).into_iter().filter(|_| grid.gap == 0. && self.person.tile_divider_width > 0.).map(|divider| {
                let [x, y, w, h] = camera.rect_to_screen(canophy::split::snap(area, grid.scale, divider.rect));
                div().absolute().left(px(x - left)).top(px(y - top)).bg(color).map(|d| match divider.axis {
                    Axis::Row => d.w(px(line)).h(px(h)),
                    Axis::Column => d.w(px(w)).h(px(line)),
                })
            }).collect::<Vec<_>>();
            let base = sheet().surface(&tokens.surfaces.pane, px(settings::ui_font_size() * zoom)).rounded(radius);
            let edge = sheet().rounded(radius).border_1().border_color(tokens.surfaces.pane.border.unwrap_or(tokens.border)).children(lines);
            Some((((false, false, under), base.into_any_element()), ((false, false, over), edge.into_any_element())))
        }).collect()
    }

    /// Under the cells: the sheet's shadow.
    pub(super) fn tile_sheet(&self, cx: &App) -> Option<Div> {
        let (el, surface) = self.sheet_box(cx)?;
        let pane = ai_elements::Tokens::of(cx).surfaces.pane.background;
        let radius = px(surface.radius * shell::scale());
        Some(el.surface(&surface, px(settings::ui_font_size())).rounded(radius).bg(pane))
    }

    /// Over the cells and the sheet's line: the ring of the selected cell at `screen`. It is drawn
    /// here and not in the cell, which clips its children to square corners.
    pub(super) fn tile_ring(&self, id: &str, [x, y, w, h]: [f32; 4], cx: &App) -> Option<Div> {
        let width = self.tile_ring_width(id)?;
        let [tl, tr, br, bl] = self.pane_radii(id, cx).map(|radius| px(radius * shell::scale()));
        Some(div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h))
            .rounded_tl(tl).rounded_tr(tr).rounded_br(br).rounded_bl(bl)
            .border(px(width)).border_color(settings::color_or_literal(&self.person.tile_focus_border_color)))
    }

    /// How wide the ring of cell `id` is, if it has one: a synced cell has its own line.
    pub(super) fn tile_ring_width(&self, id: &str) -> Option<f32> {
        let state = &self.canvas_state;
        let width = self.person.tile_focus_border_width * shell::scale();
        let used = state.entered() == Some(id) || state.selected.iter().any(|key| key == id);
        (width > 0. && used && state.tile.as_ref().is_some_and(|tile| tile.contains(id)) && !state.synced.borrow().iter().any(|key| key == id)).then_some(width)
    }

    /// Over the cells: the sheet's own line.
    pub(super) fn tile_sheet_edge(&self, cx: &App) -> Option<Div> {
        let (el, surface) = self.sheet_box(cx)?;
        Some(el.border_1().border_color(surface.border?))
    }

    /// `canvas.tile`: Grid on or off. A selection that reaches past one kept grid, to another or to
    /// loose panes, becomes one new grid, split evenly.
    pub(in crate::window) fn group_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.canvas_state.locked() {
            let doc = &self.canvas_state.doc;
            let ids: Vec<String> = doc.with_grids(self.canvas_state.selected.clone()).into_iter()
                .filter(|id| doc.panes.iter().any(|p| p.id == *id && (self.joins_tiles(p) || doc.shown(p) && doc.grid_of(id).is_some()))).collect();
            let apart = ids.iter().filter(|id| doc.grid_of(id).is_none()).count();
            let mut taken = doc.grids.iter().filter(|grid| ids.iter().any(|id| grid.tree.contains(id)));
            if let Some(first) = taken.next().cloned() && taken.count() + apart > 0 {
                let members: Vec<_> = doc.panes.iter().filter(|p| ids.contains(&p.id)).collect();
                let order: Vec<String> = canvas::reading(&members.iter().map(|p| p.rect.array()).collect::<Vec<_>>()).into_iter().map(|i| members[i].id.clone()).collect();
                let loose: Vec<_> = members.iter().filter(|p| doc.grid_of(&p.id).is_none())
                    .map(|p| canvas::Stood { id: p.id.clone(), rect: p.rect.array(), size: p.size(), z: p.z }).collect();
                let most_cols = (first.area[2] / (300. * shell::scale())) as usize;
                if let Some(tree) = canophy::Split::from_order(&order, self.person.tile_arrangement, most_cols) {
                    let doc = &mut self.canvas_state.doc;
                    let old = doc.grids.extract_if(.., |grid| order.iter().any(|id| grid.tree.contains(id))).collect::<Vec<_>>();
                    let before = old.into_iter().flat_map(|grid| grid.before).chain(loose).collect();
                    doc.grids.push(canvas::Grid { tree, before, ..first });
                }
            }
        }
        self.tile_canvas(true, window, cx);
    }

    pub(in crate::window) fn canvas_pane_command(&mut self, name: &str, args: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        let state = &self.canvas_state;
        if name == "pane.resize" && !state.locked() {
            return self.fail(format!("{name} requires tile view"));
        }
        if name == "pane.equalize" {
            if !state.locked() {
                let Some(id) = state.selected.iter().find(|id| state.doc.grid_of(id).is_some()).cloned() else {
                    return self.fail("Select a pane of a grid first");
                };
                let doc = &mut self.canvas_state.doc;
                if let Some(grid) = doc.grids.iter_mut().find(|grid| grid.tree.contains(&id)) { grid.tree.equalize(); }
                doc.seat_grids();
                self.canvas_changed(cx);
                self.sync(window, cx);
                return cx.notify();
            }
            if let Some(tile) = &mut self.canvas_state.tile {
                tile.divider_drag = None;
                if let Some(tree) = &mut tile.tree { tree.equalize(); }
            }
            return self.tile_canvas(false, window, cx);
        }
        let pane = Self::arg(args, "pane").or_else(|| state.selected.last().map(String::as_str));
        let Some(pane) = pane.and_then(|id| state.doc.panes.iter().find(|p| p.id == id && state.doc.shown(p))) else {
            return self.fail(pane.map_or_else(|| "Select a canvas pane first".into(), |id| format!("No canvas pane {id:?} in view")));
        };
        let id = pane.id.clone();
        let tiled = state.tile.as_ref().filter(|t| t.contains(&id));
        let dir = || args["direction"].as_str().and_then(Direction::parse);
        let neighbor = |direction| {
            if let Some(tile) = tiled {
                tile.tree.as_ref()?.neighbor(&id, direction, tile.area, self.person.tile_gap)
            } else if state.locked() {
                None
            } else {
                let mut panes = self.keyboard_cells();
                panes.retain(|(id, _)| !state.doc.spaces.iter().any(|space| space.space == *id));
                canophy::split::neighbor_in(&panes, &id, direction, false)
            }
        };
        // Left and Right go through the carousel, out of an open grid and back into a kept one,
        // and the pane landed on is entered.
        if person && name == "pane.go" && let Some(by @ (Direction::Left | Direction::Right)) = dir() && self.person.tile_arrows == TileArrows::Leave {
            let by = if by == Direction::Left { -1 } else { 1 };
            let kept = !state.locked() && !state.doc.grids.is_empty() && (self.fitted().is_some() || state.doc.grid_of(&id).is_some());
            let outside = |to: &String| tiled.is_some_and(|tile| !tile.contains(to));
            if let Some(to) = self.step_target(by).filter(|to| kept || outside(to)) {
                self.leave_tile(self.person.tile_zoom_out, window, cx);
                return self.enter_pane(&to, person, window, cx);
            }
        }
        match name {
            "pane.split" => {
                let Some(direction @ (Direction::Right | Direction::Down)) = dir() else {
                    return self.fail("pane.split direction must be right or down");
                };
                // A kept grid opens first, so the split lands inside it.
                if person && self.person.canvas_split == CanvasSplit::Grid && !state.locked() && state.doc.grid_of(&id).is_some() {
                    self.open_grid(&id, window, cx);
                    if self.canvas_state.locked() { return self.canvas_pane_command(name, args, person, window, cx); }
                    return;
                }
                if state.locked() && tiled.is_none() { return self.fail("Select a terminal pane in tile view to split it"); }
                if !args["mod"].is_null() || !args["props"].is_null() { return self.fail("Mod splits need a layout with tabs"); }
                let rect = pane.rect;
                let gap = self.person.canvas_gap;
                let point = match direction.axis() {
                    Axis::Row => [rect.x + rect.w + gap, rect.y],
                    Axis::Column => [rect.x, rect.y + rect.h + gap],
                };
                return self.create_canvas_at(json!({"point":point,"argv":args["argv"]}), Some((&id, direction)), person, window, cx);
            }
            "pane.close" => {
                let (boxed, written) = (pane.boxed(), pane.text().is_some());
                if boxed && self.refuse_to_close_drafts(std::slice::from_ref(&id)) { return; }
                if person && written { return self.confirm_close_written(vec![id], window, cx); }
                let target = if boxed { json!({"pane":id}) } else { json!({"terminal":id}) };
                return self.close_canvas_cell(&target, window, cx);
            }
            "pane.zoom" => {
                if !state.locked() { return self.expand_canvas_cell(&json!({"terminal":id}), person, window, cx); }
                let Some(tile) = self.canvas_state.tile.as_mut().filter(|t| t.contains(&id)) else {
                    return self.fail("Select a terminal pane in tile view to zoom it");
                };
                tile.divider_drag = None;
                tile.zoomed = if tile.zoomed.as_ref() == Some(&id) { None } else { Some(id.clone()) };
                self.focus_canvas_pane(id, window, cx);
            }
            "pane.go" => {
                let Some(direction) = dir() else { return self.fail("pane.go direction must be left, right, up or down"); };
                if let Some(to) = neighbor(direction) {
                    self.focus_canvas_pane(to, window, cx);
                }
            }
            "pane.swap" => {
                let to = match super::super::swap_by(args) {
                    Ok(super::super::SwapBy::Target(to)) => to.to_owned(),
                    Ok(super::super::SwapBy::Direction(direction)) => {
                        let Some(to) = neighbor(Direction::parse(direction).unwrap()) else { return };
                        to
                    }
                    Err(error) => return self.fail(error),
                };
                let rect = pane.rect;
                let pinned = pane.pinned.is_some();
                if let Some(tile) = &mut self.canvas_state.tile {
                    if !tile.tree.as_mut().is_some_and(|tree| tree.swap(&id, &to)) {
                        return self.fail("Both panes must be in tile view to swap them");
                    }
                    tile.divider_drag = None;
                    self.tile_canvas(false, window, cx);
                } else {
                    let Some(other) = self.canvas_state.doc.panes.iter().find(|p| p.id == to && self.canvas_state.doc.shown(p)) else {
                        return self.fail(format!("No canvas pane {to:?} in view"));
                    };
                    if id == to { return; }
                    let (other_rect, other_pinned) = (other.rect, other.pinned.is_some());
                    let state = &mut self.canvas_state;
                    for (id, rect, pinned) in [(id, other_rect, pinned), (to, rect, other_pinned)] {
                        if state.doc.panes.iter().any(|p| p.id == id && p.size().is_some()) {
                            state.step(canophy::Intent::TerminalSize { id: id.clone(), size: [rect.w, rect.h] });
                        }
                        if pinned {
                            let screen = state.doc.camera.rect_to_screen(rect.array());
                            state.step(canophy::Intent::Pin { id, screen: Some(screen) });
                        } else {
                            state.step(canophy::Intent::Place(vec![(id, rect)]));
                        }
                    }
                    self.canvas_changed(cx);
                    cx.notify();
                }
            }
            "pane.resize" => {
                let Some(direction) = dir() else { return self.fail("pane.resize direction must be left, right, up or down"); };
                let step = if args["px"].is_null() { self.person.tile_resize_step } else {
                    let Some(px) = args["px"].as_f64().map(|v| v as f32).filter(|v| v.is_finite() && *v > 0.) else {
                        return self.fail("pane.resize px must be a positive number");
                    };
                    px
                };
                let Some(tile) = self.canvas_state.tile.as_mut().filter(|t| t.contains(&id)) else {
                    return self.fail("Select a terminal pane in tile view to resize it");
                };
                tile.divider_drag = None;
                if let Some(tree) = &mut tile.tree {
                    tree.resize_pane(&id, direction, step, tile.area, self.person.tile_gap, self.person.tile_min_pane);
                }
                self.tile_canvas(false, window, cx);
            }
            _ => unreachable!(),
        }
    }

    /// The user's split on the free canvas (`canvas.split`): `source` and the new pane `id` fill
    /// the screen as a grid. False when the setting or either pane keeps them on the canvas.
    pub(super) fn split_into_grid(&mut self, source: &str, id: &str, direction: Direction, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &self.canvas_state;
        let joins = |id: &str| state.doc.panes.iter().any(|p| p.id == id && self.joins_tiles(p));
        if self.person.canvas_split != CanvasSplit::Grid || state.locked() || !joins(source) || !joins(id) { return false; }
        self.canvas_state.selected = vec![source.to_owned(), id.to_owned()];
        self.tile_canvas(true, window, cx);
        let Some(tile) = &mut self.canvas_state.tile else { return false };
        tile.tree = Some(Split::Leaf(source.to_owned()));
        tile.insert(Some(source), id.to_owned(), direction, self.person.tile_split_ratio);
        self.focus_canvas_pane(id.to_owned(), window, cx);
        true
    }

    pub(super) fn focus_canvas_pane(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        if let Some(tile) = &mut state.tile && tile.zoomed.is_some() && tile.contains(&id) {
            tile.zoomed = Some(id.clone());
        }
        state.selected = vec![id.clone()];
        state.wire.selected = None;
        if let Some(pane) = self.model.pane_of(&id) { self.model.focus_pane(&pane); }
        self.tile_canvas(false, window, cx);
        self.sync(window, cx);
        if let Some(term) = self.terms.get(&cell_slot(&id))
            && self.canvas_state.doc.panes.iter().any(|p| p.id == id && p.size().is_some())
        {
            self.canvas_state.mode = false;
            term.focus.focus(window, cx);
        } else {
            self.canvas_state.mode = true;
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn tile_dividers(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = &self.canvas_state;
        if state.layout_motion.is_some() || state.motion.camera.target().is_some() { return vec![]; }
        let Some(tile) = state.tile.as_ref().filter(|t| t.zoomed.is_none()) else { return vec![] };
        let Some(tree) = &tile.tree else { return vec![] };
        let gap = self.person.tile_gap;
        // Whole device pixels wide, on the second cell's edge: one crisp line, never two.
        let line = (self.person.tile_divider_width * tile.scale).round() / tile.scale;
        let color = settings::color_or_literal(&self.person.tile_divider_color);
        tree.dividers(tile.area, gap).into_iter().map(|divider| {
            let [x, y, w, h] = self.canvas_state.doc.camera.rect_to_screen(tile.snap(divider.rect));
            let row = divider.axis == Axis::Row;
            let hit = super::super::HANDLE;
            let (left, top) = if row { (x + (w - hit) / 2., y) } else { (x, y + (h - hit) / 2.) };
            div().absolute().left(px(left)).top(px(top)).occlude()
                .when(row, |d| d.w(px(hit)).h(px(h)).cursor_col_resize())
                .when(!row, |d| d.w(px(w)).h(px(hit)).cursor_row_resize())
                .when(gap == 0. && line > 0., |d| d.child(div().absolute().bg(color)
                    .when(row, |d| d.left(px(x - left)).top_0().bottom_0().w(px(line)))
                    .when(!row, |d| d.top(px(y - top)).left_0().right_0().h(px(line)))))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    if let Some(tile) = &mut this.canvas_state.tile && let Some(tree) = &tile.tree {
                        tile.divider_drag = Some(TileDrag { divider: divider.clone(), start: divider_position(e.position, row), tree: tree.clone() });
                        cx.stop_propagation();
                    }
                })).into_any_element()
        }).collect()
    }

    pub(super) fn tile_drag_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.canvas_state.tile.as_ref().is_some_and(|tile| tile.swap_drag.is_some()) {
            let changed = if event.pressed_button == Some(MouseButton::Left) {
                self.update_drop(event.position)
            } else {
                let tile = self.canvas_state.tile.as_mut().unwrap();
                tile.swap_drag = None;
                tile.drop.take().is_some()
            };
            if changed { cx.notify(); }
            return true;
        }
        self.tile_divider_move(event, window, cx)
    }

    fn tile_divider_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if event.pressed_button != Some(MouseButton::Left) { return self.end_tile_drag(cx); }
        let zoom = self.canvas_state.doc.camera.zoom();
        let Some(tile) = &mut self.canvas_state.tile else { return false };
        let Some(drag) = &tile.divider_drag else { return false };
        let divider = &drag.divider;
        let position = divider_position(event.position, divider.axis == Axis::Row);
        let mut tree = drag.tree.clone();
        tree.resize(&divider.path, divider.index, (position - drag.start) / zoom, tile.area, self.person.tile_gap, self.person.tile_min_pane);
        if tile.tree.as_ref() != Some(&tree) {
            tile.tree = Some(tree);
            self.tile_canvas(false, window, cx);
        }
        true
    }

    /// The tile under a grip drag at `position` and the side of it the drop would land on
    /// (None, the middle, swaps the two).
    fn drop_at(&self, position: Point<Pixels>) -> Option<(String, Option<Direction>)> {
        let tile = self.canvas_state.tile.as_ref().filter(|tile| tile.zoomed.is_none())?;
        let pane = tile.swap_drag.as_ref()?;
        let tree = tile.tree.as_ref().filter(|tree| tree.contains(pane))?;
        if self.canvas_input_covered(position) { return None; }
        let bounds = self.canvas_bounds().filter(|bounds| bounds.contains(&position))?;
        let at = position - bounds.origin;
        self.canvas_state.marquee_cells.borrow().iter().find_map(|(id, &rect)| {
            let area = Bounds::new(point(px(rect[0]), px(rect[1])), size(px(rect[2]), px(rect[3])));
            (id != pane && tree.contains(id) && area.contains(&at))
                .then(|| (id.clone(), canophy::drop_zone(rect, [f32::from(at.x), f32::from(at.y)])))
        })
    }

    /// The tree after dropping `pane` on `target`, or None when that changes nothing.
    fn dropped_tree(&self, pane: &str, target: &str, zone: Option<Direction>) -> Option<Split> {
        let mut tree = self.canvas_state.tile.as_ref()?.tree.clone()?;
        let done = match zone {
            Some(direction) => tree.move_pane(pane, target, direction, self.person.tile_split_ratio),
            None => tree.swap(pane, target),
        };
        done.then_some(tree)
    }

    /// Follows a grip drag: previews where the pane would land, from the tree the drop would
    /// produce, so the blue shape is exactly what the release makes. True when it changed.
    pub(super) fn update_drop(&mut self, position: Point<Pixels>) -> bool {
        let hit = self.drop_at(position);
        let Some(tile) = self.canvas_state.tile.as_ref() else { return false };
        let Some(pane) = tile.swap_drag.clone() else { return false };
        if let (Some(drop), Some((target, zone))) = (&tile.drop, &hit) && drop.target == *target && drop.zone == *zone {
            return false;
        }
        let from = tile.drop.as_ref().map(|drop| drop.rect);
        let next = hit.and_then(|(target, zone)| {
            let tree = self.dropped_tree(&pane, &target, zone)?;
            let rect = tile.snap(tree.rects(tile.area, self.person.tile_gap).into_iter().find(|(id, _)| *id == pane)?.1);
            let rect = self.canvas_state.doc.camera.rect_to_screen(rect);
            Some(DropPreview { target, zone, rect, from: from.unwrap_or(rect) })
        });
        let changed = next.is_some() || from.is_some();
        if let Some(tile) = &mut self.canvas_state.tile { tile.drop = next; }
        changed
    }

    /// The blue shape a grip drag would make, easing from the last one to the next.
    pub(super) fn tile_drop_preview(&self, cx: &App) -> Option<AnyElement> {
        let drop = self.canvas_state.tile.as_ref()?.drop.as_ref()?;
        let color = settings::color_or_literal(&self.person.tile_drop_color);
        let to = drop.rect;
        let from = if self.person.tile_animate_drop { drop.from } else { to };
        let key = SharedString::from(format!("tile-drop-{}-{:?}", drop.target, drop.zone));
        Some(div().absolute()
            .rounded(wpx(self.canvas_corner_radius(cx).max(6.)))
            .border_2().border_color(color.opacity(0.9)).bg(color.opacity(0.2))
            .with_animation(key, Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()), move |d, t| {
                let [x, y, w, h] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
                d.left(px(x)).top(px(y)).w(px(w)).h(px(h))
            })
            .into_any_element())
    }

    /// Release a header grip over a visible tile: the middle swaps the two panes, an edge
    /// puts the dragged pane beside it on that side.
    pub(super) fn end_tile_swap(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pane) = self.canvas_state.tile.as_ref().and_then(|tile| tile.swap_drag.clone()) else { return false };
        let hit = self.drop_at(position);
        let tile = self.canvas_state.tile.as_mut().unwrap();
        tile.swap_drag = None;
        tile.drop = None;
        match hit {
            Some((target, None)) => self.run("pane.swap", json!({"pane":pane,"target":target}), window, cx),
            Some((target, zone)) => {
                if let Some(tree) = self.dropped_tree(&pane, &target, zone) {
                    let tile = self.canvas_state.tile.as_mut().unwrap();
                    tile.tree = Some(tree);
                    tile.divider_drag = None;
                    self.tile_canvas(false, window, cx);
                }
            }
            None => {}
        }
        cx.notify();
        true
    }

    pub(super) fn end_tile_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if self.canvas_state.tile.as_mut().and_then(|t| t.divider_drag.take()).is_none() { return false; }
        self.canvas_changed(cx);
        cx.notify();
        true
    }
}

fn divider_position(point: Point<Pixels>, row: bool) -> f32 {
    f32::from(if row { point.x } else { point.y })
}
