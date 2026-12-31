//! The shell: where each region of the window goes, and the frame each one is drawn in. Both
//! layouts are the same regions; only the layout document's `shell` values differ, and nothing here
//! or in a region asks for the layout's name. With a gap around its panels (`Shell::floats`) the
//! regions float over a canvas as large as the window, without one they stand side by side.
//!
//! The orchestrator wraps the whole layout tree, so its place is in surface.rs.
//! docs/site/content/layouts-and-mods.md explains it.
use super::*;
use crate::layout::Shell;
use crate::settings::{SpacesTool, ToolsOpen};
use super::scaled::Picture;
use super::surface::Placement;
use super::ui_commands::Column;
use crate::menu::Item;
use gpui_base::{Easing, Transition, transition};
use ai_elements::{Button as IconButton, Label, OnSurface, Resizer, ScrollFade, Side, Status, StatusDot, Tab, TabStrip, Tokens, u};

/// The open spaces strip; closed it is `spaces.width`. All lengths here are px at 100%.
const STRIP_OPEN: f32 = 208.;
/// The open strip's row with its gap, and the strip's foot.
const ROW: f32 = 40.;
const FOOT: f32 = 32.;
/// A meter and a button above the foot.
const METER: f32 = 24.;
const TOOL: f32 = 34.;
/// How long the pointer rests on a tool before its card opens, and how long it may be away from
/// both before the card closes: enough to cross from one to the other.
const CARD_OPENS: Duration = Duration::from_millis(120);
const CARD_CLOSES: Duration = Duration::from_millis(280);

/// The strip's tool the pointer is on, and the card that opened because of it.
#[derive(Default)]
pub(super) struct ToolHover {
    over: Option<&'static str>,
    /// It is on the open card.
    on_card: bool,
    /// An open card that closes when the pointer leaves. A press in it or on its button keeps it.
    passing: Option<&'static str>,
    /// Closed with the pointer still on its button, which has to leave before resting opens it again.
    shut: Option<&'static str>,
    /// The opening or closing about to happen.
    next: Option<Task<()>>,
}

/// Side by side, what stands under the line of the strip's header and of the file column's.
const STRIP_HEAD_GAP: f32 = 10.;
const FILES_HEAD_GAP: f32 = 8.;
/// The file column until the user drags it, and how far they can.
const FILES: f32 = 256.;
const FILES_RANGE: [f32; 2] = [224., 620.];
/// The file column gives way in a window narrower than this, or when it leaves the center less than that.
const MIN_WINDOW: f32 = 820.;
const MIN_CENTER: f32 = 360.;
/// What floats beside the window buttons starts after them.
const LIGHTS: f32 = 76.;
/// Floating, the header of the left card: the window buttons' cell and the space's name. The
/// card's 1 px border is around it.
const HEAD: f32 = 44.;
/// What a toast keeps above the bar and, side by side, from the orchestrator.
const TOAST: [f32; 2] = [12., 16.];
/// The bounds of the strip that moves the window. Native web views end at it, and it is not canvas
/// chrome: the canvas still pans and zooms there.
/// The bare part the tab row always keeps, to hold the window by.
const TABS_GRIP: f32 = 40.;
pub(super) const DRAG_STRIP: &str = "cover:drag-strip";
/// How small a side gets as it shrinks into its icon, and the icon as it grows out of nothing.
const SHUT: [f32; 2] = [0.08, 0.7];

/// A region's edges, from the edges of the canvas node. What is `None` follows from the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::window) struct Place {
    pub left: Option<f32>,
    pub top: Option<f32>,
    pub right: Option<f32>,
    pub bottom: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
}

impl Place {
    fn on(self, el: Div) -> Div {
        el.absolute()
            .when_some(self.left, |d, n| d.left(px(n))).when_some(self.right, |d, n| d.right(px(n)))
            .when_some(self.top, |d, n| d.top(px(n))).when_some(self.bottom, |d, n| d.bottom(px(n)))
            .when_some(self.width, |d, n| d.w(px(n))).when_some(self.height, |d, n| d.h(px(n)))
    }

    #[cfg(test)]
    fn rect(self, [w, h]: [f32; 2]) -> [f32; 4] {
        let axis = |start: Option<f32>, end: Option<f32>, len: Option<f32>, room: f32| match (start, end, len) {
            (Some(a), Some(b), None) => (a, room - a - b),
            (Some(a), None, Some(len)) => (a, len),
            (None, Some(b), Some(len)) => (room - b - len, len),
            other => panic!("not placed: {other:?}"),
        };
        let ((x, w), (y, h)) = (axis(self.left, self.right, self.width, w), axis(self.top, self.bottom, self.height, h));
        [x, y, w, h]
    }
}

/// What the regions follow from. Widths are window px, `scale` is the UI's zoom.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Room {
    pub scale: f32,
    /// The window buttons stand in the corner.
    pub lights: bool,
    /// The spaces strip's width at 100%.
    pub strip: f32,
    /// The file column's width while it shows.
    pub files: Option<f32>,
    /// The orchestrator's width while it shows beside the center.
    pub orchestrator: Option<f32>,
}

/// Where one floating side is between its icon (0) and open (1): `at` for its size and what makes
/// room for it, `alpha` for how much of it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Motion { pub at: f32, pub alpha: f32 }

impl Default for Motion {
    fn default() -> Self { Self { at: 1., alpha: 1. } }
}

impl Motion {
    /// Opening takes 300 ms and closing 260, the fade a little less. A press halfway turns around
    /// from where it is, and Reduce Motion goes straight there.
    fn of(name: &'static str, open: bool, window: &mut Window, cx: &mut App) -> Self {
        let ms = Duration::from_millis;
        let curve = |[a, b, c, d]: [f32; 4]| Easing::cubic_bezier(a, b, c, d).unwrap_or(Easing::Linear);
        let [size, fade, after] = if open { [300, 180, 0] } else { [260, 200, 60] };
        let to = if open { 1.0f32 } else { 0. };
        Self {
            at: transition((name, "at"), to, Transition::new(ms(size)).easing(curve([0.32, 0.72, 0., 1.])), window, cx),
            alpha: transition((name, "alpha"), to, Transition::new(ms(fade)).delay(ms(after)).easing(curve([0.25, 0.1, 0.25, 1.])), window, cx),
        }
    }

    pub(super) fn visible(self) -> bool { self.at > 0. || self.alpha > 0. }

    /// `layer`, as large as its parent, shrunk towards `corner` (from the parent's top left) and
    /// faded. The pointer hits it where it draws.
    pub(super) fn shrink(self, corner: [f32; 2], layer: Div) -> Picture {
        scaled_to(SHUT[0] + (1. - SHUT[0]) * self.at, corner, layer.opacity(self.alpha))
    }
}

/// A toast arriving, as the design's `.toast`: 200 ms from clear and 97% about its own middle,
/// which it has from its second frame on. `drawn`: where it was last laid out.
pub(in crate::window) fn pop(id: &str, drawn: Option<Bounds<Pixels>>, toast: Div, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    if drawn.is_none() {
        window.request_animation_frame();
    }
    let to = if drawn.is_some() || cx.reduce_motion() { 1.0f32 } else { 0. };
    let curve = Easing::cubic_bezier(0.23, 1., 0.32, 1.).unwrap_or(Easing::Linear);
    let at = transition(SharedString::from(format!("toast-pop-{id}")), to, Transition::new(Duration::from_millis(200)).easing(curve), window, cx);
    let center = drawn.map_or([0.; 2], |b| [f32::from(b.center().x), f32::from(b.center().y)]);
    scaled_to(0.97 + 0.03 * at, center, div().opacity(at).child(toast))
}

/// `layer` at `scale` about `center`.
fn scaled_to(scale: f32, center: [f32; 2], layer: Div) -> Picture {
    Picture::new(scale, center.map(|n| n * (1. - scale)), layer.absolute().top_0().left_0().size_full())
}

/// The floating sides as they move: what the window has room for, and where each side is.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::window) struct Sides {
    pub(super) room: Room,
    /// The window's width, px.
    pub(super) width: f32,
    pub(super) left: Motion,
    pub(super) right: Motion,
}

/// Where everything goes. A `None` region is not drawn on its own in this layout or state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::window) struct Regions {
    /// What the window buttons stand on: an island of their own while the left side is shut, else
    /// a cell at the top left of its card.
    pub lights: Option<Place>,
    /// The space's name, apart from the file column it heads.
    pub head: Option<Place>,
    /// The surface that holds the strip and the file column.
    pub left: Option<Place>,
    pub strip: Option<Place>,
    pub files: Option<Place>,
    pub tabs: Place,
    pub canvas: Place,
    /// An open tab's content.
    pub page: Place,
    /// Its width follows its content when it floats.
    pub bar: Place,
    /// The zoom's own island at the right, when the bar floats.
    pub zoom: Option<Place>,
    /// What brings the hidden left side and the hidden orchestrator back.
    pub nubs: [Option<Place>; 2],
    /// What the canvas keeps clear on each side (left, top, right, bottom) for what floats over it.
    pub free: [f32; 4],
    /// The part of its bottom the floating bar takes.
    pub under_bar: f32,
    /// What the orchestrator takes of the window's right edge, its line included. The places above
    /// are in what is left.
    pub beside: f32,
}

impl Regions {
    pub(super) fn new(shell: &Shell, room: Room) -> Self {
        let z = |n: f32| n * room.scale;
        let strip = z(room.strip);
        let (top, bottom) = (z(shell.top), z(shell.bottom));
        if !shell.floats() {
            // One pixel between the file column and the center: the line that resizes it.
            let mid = strip + room.files.map_or(0., |files| files + 1.);
            let canvas = Place { left: Some(mid), top: Some(top), right: Some(0.), bottom: Some(bottom), ..Place::default() };
            return Self {
                strip: Some(Place { left: Some(0.), top: Some(0.), bottom: Some(0.), width: Some(strip), ..Place::default() }),
                files: Some(Place { left: Some(strip), top: Some(0.), bottom: Some(0.), width: room.files, ..Place::default() }),
                tabs: Place { left: Some(mid), top: Some(0.), right: Some(0.), height: Some(top), ..Place::default() },
                bar: Place { left: Some(mid), bottom: Some(0.), right: Some(0.), height: Some(bottom), ..Place::default() },
                canvas, page: canvas,
                beside: room.orchestrator.map_or(0., |width| width + 1.),
                ..Self::default()
            };
        }
        let gap = z(shell.panel.gap);
        let row = Place { top: Some(gap), height: Some(top), ..Place::default() };
        // The window buttons do not zoom, so what holds them never gets narrower than they need.
        let buttons = z(LIGHTS).max(LIGHTS);
        let after_lights = if room.lights { gap + buttons + gap } else { gap };
        let nub = Place { width: Some(top), ..row };
        let left = room.files.map(|files| gap + strip + files);
        let right = room.orchestrator.map_or(gap, |width| gap + width + gap);
        let start = left.map_or(gap, |edge| edge + gap);
        let clear = gap + bottom + gap;
        // Inside the left card's border: its header, then the strip and the files under it.
        let inner = gap + 1.;
        let cell = strip.max(buttons) - 1.;
        let header = Place { top: Some(inner), height: Some(z(HEAD)), ..Place::default() };
        let below = Place { top: Some(inner + z(HEAD)), bottom: Some(inner), ..Place::default() };
        Self {
            lights: room.lights.then_some(match left {
                Some(_) => Place { left: Some(inner), width: Some(cell), ..header },
                None => Place { left: Some(gap), width: Some(buttons), ..row },
            }),
            head: left.map(|edge| {
                let x = if room.lights { inner + cell } else { inner };
                Place { left: Some(x), width: Some(edge - 1. - x), ..header }
            }),
            left: left.map(|edge| Place { left: Some(gap), top: Some(gap), bottom: Some(gap), width: Some(edge - gap), ..Place::default() }),
            strip: left.map(|_| Place { left: Some(gap), width: Some(strip), ..below }),
            files: room.files.map(|files| Place { left: Some(gap + strip), width: Some(files), ..below }),
            tabs: Place {
                left: Some(if left.is_some() { start } else { after_lights + top + gap }),
                right: Some(if room.orchestrator.is_some() { right } else { gap + top + gap }), ..row
            },
            canvas: Place { left: Some(0.), top: Some(0.), right: Some(0.), bottom: Some(0.), ..Place::default() },
            page: Place { left: Some(start), top: Some(gap + top + gap), right: Some(right), bottom: Some(clear), ..Place::default() },
            bar: Place { left: Some(start), bottom: Some(gap), height: Some(bottom), ..Place::default() },
            zoom: Some(Place { right: Some(right), bottom: Some(gap), height: Some(bottom), ..Place::default() }),
            nubs: [left.is_none().then_some(Place { left: Some(after_lights), ..nub }), room.orchestrator.is_none().then_some(Place { right: Some(gap), ..nub })],
            free: [start - gap, gap + top, right - gap, 0.],
            under_bar: gap + bottom,
            beside: 0.,
        }
    }

    /// Where a toast stands, from the window's right and bottom edges: above the bar, and beside
    /// the orchestrator rather than over it. `None` without a shell.
    pub(in crate::window) fn toast(&self, scale: f32) -> Option<[f32; 2]> {
        let [above, side] = TOAST.map(|n| n * scale);
        let bottom = self.bar.bottom.unwrap_or(0.) + self.bar.height? + above;
        Some([self.zoom.and_then(|zoom| zoom.right).unwrap_or(self.beside + side), bottom])
    }

    /// What the sides take of the canvas, gaps included (left, top, right, bottom): a fitted pane
    /// and the switcher are centered in the rest.
    pub(super) fn sides(&self) -> [f32; 4] {
        let inset = |page: Option<f32>, canvas: Option<f32>| page.unwrap_or(0.) - canvas.unwrap_or(0.);
        [inset(self.page.left, self.canvas.left), self.free[1], inset(self.page.right, self.canvas.right), 0.]
    }

    /// The window width the panels take from the canvas: none while they float over it.
    pub(super) fn beside_canvas(&self) -> f32 { self.canvas.left.unwrap_or(0.) + self.beside }

    /// How far the canvas is from each side of the window (left, top, right, bottom).
    fn around_canvas(&self) -> [f32; 4] {
        let Place { left, top, right, bottom, .. } = self.canvas;
        [left, top, right.map(|n| n + self.beside), bottom].map(|n| n.unwrap_or(0.))
    }
}

/// Whether a file column `files` wide leaves enough of a window for the center.
fn fits(window: f32, strip: f32, files: f32, orchestrator: f32, scale: f32) -> bool {
    window >= MIN_WINDOW * scale && window - strip - files - orchestrator >= MIN_CENTER * scale
}

/// The UI's zoom, as the shared parts have it.
pub(in crate::window) fn scale() -> f32 { settings::ui_font_size() / ai_elements::REM }

/// The first two letters of a space's name.
fn monogram(name: &str) -> String {
    let mut letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters.next()).collect()
}

impl AppWindow {
    fn strip_width(&self) -> f32 {
        if self.canvas_state.doc.panel.strip_open { STRIP_OPEN } else { self.person.spaces_width }
    }

    /// A drag of a column's inner edge, and `panel.resize`.
    pub(super) fn resize_column(&mut self, column: Column, width: f32, window: &mut Window, cx: &mut Context<Self>) {
        match column {
            Column::Files => {
                // The center keeps its room: the drag stops instead of closing the column under the pointer.
                let spare = f32::from(window.viewport_size().width) - self.shell.strip.and_then(|s| s.width).unwrap_or(0.)
                    - self.orchestrator_width(window).unwrap_or(0.) - MIN_CENTER * scale();
                let [least, most] = FILES_RANGE.map(|n| n * scale());
                self.canvas_state.doc.panel.tree_width = Some(width.min(spare).min(most).max(least));
            }
            Column::Chat => self.canvas_state.doc.orchestrator.width = Some(width.clamp(super::surface::WIDTH[0], super::surface::WIDTH[1])),
        }
        self.canvas_changed(cx);
        cx.notify();
    }

    fn files_width(&self) -> f32 {
        let [min, max] = FILES_RANGE.map(|n| n * scale());
        self.canvas_state.doc.panel.tree_width.unwrap_or(FILES * scale()).clamp(min, max)
    }

    /// Whether the window has room for the file column now.
    pub(in crate::window) fn files_fit(&self, window: &Window) -> bool {
        let strip = self.strip_width() * scale();
        fits(window.viewport_size().width.into(), strip, self.files_width(), self.orchestrator_width(window).unwrap_or(0.), scale())
    }

    /// Where the regions go in this window now.
    pub(super) fn regions(&self, window: &Window) -> Regions {
        Regions::new(&settings::get().shell, self.room(window))
    }

    fn room(&self, window: &Window) -> Room {
        let open = !self.canvas_state.doc.panel.tree_hidden && self.files_fit(window);
        Room {
            scale: scale(),
            lights: cfg!(target_os = "macos") && !window.is_fullscreen() && self.titlebar() == crate::layout::Titlebar::Layout,
            strip: self.strip_width(),
            files: open.then(|| self.files_width()),
            orchestrator: self.orchestrator_width(window),
        }
    }

    /// Once a frame: how far each floating side has shrunk into its icon.
    pub(in crate::window) fn move_sides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let room = self.room(window);
        let width = window.viewport_size().width.into();
        // Side by side, a panel slides by itself and nothing else moves.
        if !settings::get().shell.floats() {
            self.sides = Sides { room, width, ..Sides::default() };
            return;
        }
        self.sides = Sides {
            room,
            width,
            left: Motion::of("side-left", room.files.is_some(), window, cx),
            right: Motion::of("side-right", room.orchestrator.is_some(), window, cx),
        };
    }

    /// How far from the layout's `traffic_lights` (which center three 14 px buttons, 60 px in all, as
    /// macOS 27 draws them) the window buttons stand: they are centered in
    /// their cell, which widens with the spaces strip, and in an island of their own once the left
    /// side is shut.
    pub(in crate::window) fn lights_shift(&self) -> [f32; 2] {
        if !settings::get().shell.floats() { return [0.; 2]; }
        match self.shell.strip {
            None => [0., -2.5],
            Some(_) => [(self.strip_width() - LIGHTS).max(0.) * scale() / 2., 0.],
        }
    }

    /// Before a frame: what everything in it reads.
    pub(in crate::window) fn place_shell(&mut self, window: &Window) {
        self.place_orchestrator(window);
        let shell = self.regions(window);
        if shell == self.shell || !self.has_canvas() { self.shell = shell; return; }
        // The canvas is measured as it paints. Moved here with the panels, the camera, tiles and
        // the toolbar use its new place in this frame, not in whichever comes next.
        let mut bounds = self.bounds.borrow_mut();
        let [left, top, right, bottom] = match bounds.contains_key("canopy-canvas") {
            true => { let (old, new) = (self.shell.around_canvas(), shell.around_canvas()); std::array::from_fn(|i| new[i] - old[i]) }
            false => shell.around_canvas(),
        }.map(px);
        let canvas = bounds.entry("canopy-canvas".into()).or_insert_with(|| Bounds::new(Point::default(), window.viewport_size()));
        canvas.origin += point(left, top);
        canvas.size = size((canvas.size.width - left - right).max(px(1.)), (canvas.size.height - top - bottom).max(px(1.)));
        drop(bounds);
        self.shell = shell;
    }

    /// Whether the file column shows this frame.
    pub(super) fn files_shown(&self) -> bool {
        self.shell.files.is_some_and(|files| files.width.is_some())
    }

    /// Brings the canvas in front of an open tab, for something the user asked to see on it. A tab
    /// with unsaved text asks first.
    pub(in crate::window) fn show_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.collapse_browser(window, cx);
        if self.canvas_state.file.is_some() { self.canvas_command("panel.close", window, cx); }
    }

    /// Whether an open tab stands in front of the canvas, and so what is on it takes no input.
    pub(super) fn canvas_behind(&self) -> bool {
        !matches!(self.canvas_state.front(), Front::Canvas)
    }

    /// The whole shell around the canvas `area`. `over` draws on the canvas but above an open tab's
    /// veil: the toolbar. The canvas is not built while a tab fills its place.
    pub(super) fn render_shell(&self, area: impl FnOnce(&Self, &mut Context<Self>) -> [AnyElement; 2], over: Vec<AnyElement>, cx: &mut Context<Self>) -> AnyElement {
        let (surfaces, border) = { let t = Tokens::of(cx); (t.surfaces, t.border) };
        let r = self.shell;
        let rem = px(settings::ui_font_size());
        let floats = surfaces.panel.gap > 0.;
        // Behind an open tab a floating canvas stays, dimmed.
        let behind = self.canvas_behind();
        let canvas_color = c(self.person.canvas_color.as_deref().unwrap_or("canvas"));
        let page = if self.canvas_state.file.is_some() { Some(self.file_page(cx)) } else { self.expanded_browser(canvas_color) };
        let behind = behind && page.is_some();
        // Floating, the whole top of the window moves it: this lies over the canvas and under the
        // islands. Scrolling and pinching pass through to the canvas.
        let grab = (floats && self.person.window_drag_strip).then(|| {
            let bounds = self.bounds.clone();
            self.window_drag(div().absolute().top_0().left_0().right_0().h(px(r.page.top.unwrap_or(0.))), cx)
                .debug_selector(|| "drag-strip".into()).block_mouse_except_scroll()
                .child(canvas(move |b, _, _| { bounds.borrow_mut().insert(DRAG_STRIP.into(), b); }, |_, _, _, _| {}).absolute().size_full())
        });
        let mut center = r.canvas.on(div()).flex().overflow_hidden().bg(canvas_color);
        if behind {
            if floats {
                let [area, _] = area(self, cx);
                center = center.child(area).child(div().absolute().inset_0().occlude().bg(canvas_color.opacity(0.6))).children(grab).children(over);
            } else {
                // Not drawn, it still has a size: tiles and the camera follow the window.
                let bounds = self.bounds.clone();
                center = center.child(canvas(move |b, _, _| { bounds.borrow_mut().insert("canopy-canvas".into(), b); }, |_, _, _, _| {}).size_full());
            }
        } else {
            let [area, controls] = area(self, cx);
            center = center.child(area).children(grab).children(over).child(controls);
        }

        let mut root = div().relative().size_full().child(center);
        if let Some(page) = page {
            root = root.child(r.page.on(div()).occlude().overflow_hidden()
                .map(|d| if floats { d.surface(&surfaces.panel, rem) } else { d.bg(c("page")) }).child(page));
        }
        let bar = |el: Div| if floats { el.surface(&surfaces.bar, rem) } else { el.bg(surfaces.bar.background) };

        // The left side. Side by side, its panel slides; its neighbors take their new places at
        // once, so the canvas lays out one time. Floating, it shrinks into its icon.
        let Sides { room, width, left, right } = self.sides;
        // The floating regions with both sides open and with both shut: what moves goes between them.
        let ends = floats.then(|| {
            let shell = &settings::get().shell;
            let files = Some(self.files_width());
            let orchestrator = room.orchestrator.or_else(|| match self.orchestrator_rest(width) {
                Placement::Beside(width) => Some(width),
                Placement::Hidden | Placement::Narrow => None,
            });
            [Regions::new(shell, Room { files, orchestrator, ..room }), Regions::new(shell, Room { files: None, orchestrator: None, ..room })]
        });
        // A side that is on its way out is still drawn as it was.
        let side = match ends { Some([open, _]) if left.visible() => open, _ => r };
        // The window buttons' cell at the top left of the card, which is all lines.
        let cell = side.lights.filter(|_| side.left.is_some())
            .map(|at| self.window_drag(self.region("lights-cell", at.on(div())), cx).border_b_1()
                // Its side is the strip's line, which is under the window buttons when the strip is narrower.
                .when(self.strip_width() >= LIGHTS, |d| d.border_r_1()).border_color(border));
        let strip = side.strip.map(|at| self.region("strip", at.on(div())).flex().flex_col()
            .when(!floats, |d| d.bg(surfaces.panel.background))
            .child(self.spaces_strip(floats, at, cx))
            // Side by side, the window buttons can be wider than the strip: its line starts under them.
            .child(div().absolute().right_0().bottom_0().w(px(1.)).bg(border)
                .top(if !floats && room.lights && self.strip_width() < LIGHTS { u(settings::get().shell.top) } else { u(0.) })));
        let files = side.files.map(|at| {
            let width = at.width.unwrap_or_else(|| self.files_width());
            let column = |cx: &mut Context<Self>| div().id("files-column").debug_selector(|| "panel-tree".into()).track_focus(&self.panel_paste_focus)
                .size_full().flex().flex_col()
                .when(!floats, |d| d.child(self.space_head(cx).h(u(settings::get().shell.top)).pr(u(8.))
                    .pl(u(8. + if room.lights { (LIGHTS - self.strip_width()).max(0.) } else { 0. })).mb(u(FILES_HEAD_GAP)).border_b_1().border_color(border)))
                .when(floats, |d| d.pt(u(8.)))
                .child(self.file_column(cx));
            let shown = Place { width: None, ..at }.on(div());
            if floats { self.region("files", shown.w(px(width)).child(column(cx))) } else {
                self.region("files", shown.child(ai_elements::Panel::new("files-panel", Side::Left, width, at.width.is_some())
                    .child(div().size_full().bg(surfaces.panel.background).child(column(cx)))))
            }
        });
        let resizer = side.files.and_then(|at| at.width.map(|width| {
            let range = FILES_RANGE.map(|n| n * scale());
            let edge = Place { left: Some(at.left.unwrap_or(0.) + width), width: None, ..at };
            edge.on(div()).when(floats, |d| d.pt(u(21.)).pb(u(15.))).child(Resizer::new("files-resize", Side::Left, width, range[0]..=range[1])
                .on_resize(self.act(cx, |this, width: f32, window, cx| this.resize_column(Column::Files, width, window, cx))))
        }));
        let surface = if floats { side.left.map(|at| self.region("left", at.on(div()).surface(&surfaces.panel, rem))) } else { None };
        let head = side.head.map(|at| self.region("head", at.on(div())).border_b_1().border_color(border)
            .child(self.space_head(cx).size_full().pl(u(10.)).pr(u(8.))));
        match ends {
            Some([_, shut]) => {
                // The window buttons' own island, which comes as the card goes.
                let island = shut.lights.filter(|_| left.alpha < 1.)
                    .map(|at| self.window_drag(bar(self.region("lights", at.on(div()))), cx).opacity(1. - left.alpha));
                // The corner the side shrinks into: the middle of its icon.
                let corner = shut.nubs[0].map(|at| [at.left, at.top].map(|n| n.unwrap_or(0.) + at.width.unwrap_or(0.) / 2.));
                let layer = div().children(surface).children(files).children(strip).children(resizer).children(head).children(cell);
                root = root.children(island)
                    .children(corner.filter(|_| left.visible()).map(|corner| left.shrink(corner, layer)));
            }
            None => root = root.children(files).children(strip).children(resizer),
        }
        let tabs = match ends {
            Some([open, shut]) => {
                let between = |shut: Option<f32>, open: Option<f32>, at: f32| shut.zip(open).map(|(a, b)| a + (b - a) * at);
                Place { left: between(shut.tabs.left, open.tabs.left, left.at), right: between(shut.tabs.right, open.tabs.right, right.at), ..r.tabs }
            }
            None => r.tabs,
        };
        root = root.child(bar(self.region("tabs", tabs.on(div()))).when(!floats, |d| d.border_b_1().border_color(border)).child(self.tab_row(floats, cx)));
        // While a wire is drawn one line says what to do, in the pane list's place.
        let hint = self.connect_hint();
        // shortcut: the mod's view has no width of its own, so the island gets one that fits its two lines.
        let list = if hint { Some(div().h_full().when(floats, |d| d.w(u(300.))).child(self.render_slot("canvas-keys", cx)).into_any_element()) }
            else { self.pane_list_view(floats, cx) };
        let zoom = self.zoom_view(floats, cx);
        if let Some([open, shut]) = ends {
            // With both sides shut on the canvas, the two slide out under the window's edge.
            let bare = if self.canvas_behind() { 0. } else { (1. - left.at) * (1. - right.at) };
            let between = |shut: Option<f32>, open: Option<f32>, at: f32| shut.zip(open).map(|(a, b)| a + (b - a) * at);
            // In a grid the two tuck away with the toolbar and come up with it.
            let tuck = |id: &'static str, focus: usize, at: Place, gone: f32, island: Div| {
                let (margin, height) = (at.bottom.unwrap_or(0.), at.height.unwrap_or(0.));
                let island = island.track_focus(&self.tools_focus[focus]);
                let under = gone * (margin + height + 4. * scale());
                Tuck { id, down: self.tucked_by(margin, height), place: Box::new(move |y| island.bottom(px(margin - y - under)).into_any_element()) }
            };
            // The connect line is wider than the list: it sits over the toolbar's row, clear of the tools.
            let lift = if hint { r.bar.height.unwrap_or(0.) + 8. * scale() } else { 0. };
            let bar_at = Place { left: between(shut.bar.left, open.bar.left, left.at), bottom: r.bar.bottom.map(|n| n + lift), ..r.bar };
            let zoom_at = r.zoom.map(|at| Place { right: between(shut.zoom.and_then(|z| z.right), open.zoom.and_then(|z| z.right), right.at), ..at });
            // Two islands: the canvas between them takes the pointer.
            let room = bar_at.left.filter(|_| !hint).and_then(|left| {
                let rise = bar_at.bottom.unwrap_or(0.) + bar_at.height.unwrap_or(0.);
                self.room_beside_toolbar(left, rise, bar_at.bottom.unwrap_or(0.))
            });
            root = root.children(list.filter(|_| hint || bare < 1.).map(|list| tuck("bar", 1, bar_at, if hint { 0. } else { bare },
                    bar(self.region("bar", bar_at.on(div()))).flex().items_center().overflow_hidden().px(u(5.))
                        .when_some(room, |d, room| d.max_w(px(room))).child(list))))
                .children(zoom_at.zip(zoom).filter(|_| bare < 1.).map(|(at, zoom)| tuck("zoom", 2, at, bare,
                    bar(self.region("zoom", at.on(div()))).flex().items_center().px(u(11.)).child(zoom))));
        } else {
            root = root.child(bar(self.region("bar", r.bar.on(div()))).flex().items_center().gap(u(12.)).px(u(8.))
                // Under a grid the sheet's lines already part it from the canvas.
                .when(!self.grid_in_front(), |d| d.border_t_1().border_color(border))
                .child(div().flex().flex_1().min_w_0().items_center().h_full().children(list)).children(zoom));
        }
        // The icons the hidden sides grow back from. Each fades in as its side fades out.
        if let Some([_, shut]) = ends {
            let needs_user = self.model.spaces.iter().any(|s| self.space_status(s) == Status::NeedsUser);
            let nub = |at: Place, name: &'static str, side: Motion, button: IconButton| (side.alpha < 1.).then(|| {
                let center = [at.left.map(|n| n + at.width.unwrap_or(0.) / 2.), at.top.map(|n| n + at.height.unwrap_or(0.) / 2.)];
                let nub = bar(self.region(name, at.on(div()))).flex().items_center().justify_center().child(button);
                (center, 1. - (1. - SHUT[1]) * side.at, 1. - side.alpha, nub)
            });
            let show = self.act(cx, |this, (): (), window, cx| this.run("panel.tree", json!({"on":true}), window, cx));
            if let Some(at) = shut.nubs[0] {
                let button = IconButton::icon("show-left", "mods/files/folder.svg", "Open spaces and files")
                    .tooltip("Open spaces and files").on_click(move |_, window, cx| show((), window, cx));
                if let Some(([Some(x), Some(y)], scale, alpha, nub)) = nub(at, "nub-left", left, button) {
                    let nub = nub.when(needs_user, |d| d.child(need_dot(surfaces.bar.background).top(u(8.)).right(u(8.))));
                    root = root.child(scaled_to(scale, [x, y], div().opacity(alpha).child(nub)));
                }
            }
            let show = self.act(cx, |this, (): (), window, cx| this.run_key("chat.toggle", json!({}), window, cx));
            if let Some(at) = shut.nubs[1] {
                let button = IconButton::icon("show-right", "icons/chat.svg", "Open orchestrator")
                    .tooltip("Open orchestrator").on_click(move |_, window, cx| show((), window, cx));
                if let Some((([_, Some(y)], scale, alpha, nub), from_right)) = nub(at, "nub-right", right, button).zip(at.right) {
                    let x = width - from_right - at.width.unwrap_or(0.) / 2.;
                    root = root.child(scaled_to(scale, [x, y], div().opacity(alpha).child(nub)));
                }
            }
        }
        let root = root.children(self.switcher_view(cx));
        root.on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| {
            this.canvas_state.drag = None;
            this.canvas_state.space_drag = None;
        })).into_any_element()
    }

    /// A callback for a part that takes plain functions.
    pub(super) fn act<E>(&self, cx: &mut Context<Self>, f: impl Fn(&mut Self, E, &mut Window, &mut Context<Self>) + 'static) -> impl Fn(E, &mut Window, &mut App) + 'static {
        let view = cx.weak_entity();
        move |e, window, cx| { let _ = view.update(cx, |this, cx| f(this, e, window, cx)); }
    }

    /// Measures a region over the canvas: it takes the input there, and native web views end at it.
    fn region(&self, name: &'static str, el: Div) -> Div {
        let bounds = self.bounds.clone();
        el.debug_selector(move || format!("region-{name}")).occlude()
            .child(canvas(move |b, window, _| {
                bounds.borrow_mut().insert(format!("cover:canvas-float:region-{name}"), window.drawn_bounds(b));
            }, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
    }

    fn space_status(&self, space: &model::Space) -> Status {
        match self.model.rollup(&space.tabs.iter().flat_map(|t| crate::model::addresses(&t.root)).collect::<Vec<_>>()) {
            Some("blocked") => Status::NeedsUser,
            Some("working") => Status::Working,
            _ => Status::Idle,
        }
    }

    /// The spaces, one below the other, with Home first and New last.
    fn spaces_strip(&self, floats: bool, at: Place, cx: &mut Context<Self>) -> Div {
        let (surfaces, selected, hover, faint, muted) = { let t = Tokens::of(cx); (t.surfaces, t.selected, t.accent, t.faint, t.muted_foreground) };
        let open = self.canvas_state.doc.panel.strip_open;
        let names = self.person.spaces_text_size;
        let panel = surfaces.panel.background;
        let hovered = self.fields.hover.clone();
        let item = |id: SharedString, mark: Option<AnyElement>, name: String, on: bool, needs: bool, active: usize, cx: &mut Context<Self>| {
            let over = hovered.as_ref() == Some(&id);
            let behind = if on { panel.blend(selected) } else if over { panel.blend(hover) } else { panel };
            let selector = id.to_string();
            // New has no fill behind its plus.
            let ghost = id.as_ref() == "canvas-space-new";
            let mono = div().relative().flex().flex_none().items_center().justify_center().size(u(28.)).rounded(u(8.))
                .when(!ghost, |d| d.bg(c("foreground").opacity(0.08))).font_weight(FontWeight::MEDIUM).text_size(u(13.)).children(mark)
                .when(needs, |d| d.child(need_dot(behind).top(u(-2.)).right(u(-2.))));
            let row = id.clone();
            div().id(id.clone()).debug_selector(move || selector).role(gpui::Role::Tab).aria_selected(on).aria_label(name.clone())
                .relative().flex().flex_none().items_center().mx(u(6.)).mb(u(2.)).rounded(u(9.)).cursor_pointer()
                .text_color(if on { c("foreground") } else { muted })
                .map(|d| if on { d.bg(selected) } else { d.hover(|d| d.bg(hover)) })
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over { this.fields.hover = Some(row.clone()); } else if this.fields.hover.as_ref() == Some(&row) { this.fields.hover = None; } else { return; }
                    cx.notify();
                }))
                .map(|d| if open { d.gap(u(10.)).px(u(6.)).py(u(5.)) } else { d.flex_col().gap(u(3.)).px(u(2.)).pt(u(7.)).pb(u(5.)) })
                .child(mono)
                .child(Label::new((ElementId::from(id), "name"), name, behind).running(over)
                    .map(|l| if open { l.flex_1().text_size(u(13.)).line_height(u(18.)) } else { l.max_w_full().px(u(5.)).text_size(u(names)).line_height(u(names * 1.45)) }))
                .when(open && active > 0, |d| d.child(div().flex_none().text_size(u(13.)).text_color(faint).child(format!("{active} active"))))
        };
        let state = &self.canvas_state;
        let icon = |path: &'static str| Some(svg().path(path).size(u(16.)).text_color(c("foreground")).into_any_element());
        let spaces: Vec<_> = self.model.spaces.iter().filter(|s| !root_space(s)).map(|s| (s, self.model.space_name(s, &home()))).collect();
        // Search comes when the open list, Home and New included, is taller than what holds it.
        let tools = self.strip_tools();
        let tools_height = if tools.is_empty() { 0. } else { 13. } + tools.iter().map(|tool| match tool {
            SpacesTool::Usage => self.usage.len() as f32 * METER,
            SpacesTool::QuickCommands => TOOL,
        }).sum::<f32>();
        let head_height = if floats { 7. } else { settings::get().shell.top + STRIP_HEAD_GAP };
        let room = self.fields.window_height - at.top.unwrap_or(0.) - at.bottom.unwrap_or(0.) - (head_height + FOOT + tools_height) * scale();
        let search = self.fields.search.as_ref().map(|input| (&input.0, input.0.read(cx).value().to_lowercase()))
            .filter(|(_, query)| !query.is_empty() || (spaces.len() + 2) as f32 * ROW * scale() > room);
        let query = search.as_ref().map_or("", |(_, query)| query.as_str()).to_owned();
        let search = search.map(|(input, _)| div().flex().flex_none().items_center().gap(u(7.)).h(u(30.)).px(u(8.)).mx(u(8.)).mb(u(8.))
            .rounded(u(8.)).bg(c("foreground").opacity(0.05)).text_size(u(13.)).debug_selector(|| "canvas-spaces-search".into())
            .child(svg().path("icons/search.svg").flex_none().size(u(16.)).text_color(faint))
            .child(div().flex_1().min_w_0().text_color(c("foreground")).child(gpui_base::Input::new(input))));
        let mut list = ScrollFade::new("canvas-spaces", panel).flex_1().min_h_0()
            .child(item("canvas-home".into(), icon("icons/house.svg"), "Home".into(), state.doc.room.is_none(), false, 0, cx)
                .tooltip(strip_tooltip("Home".into(), Some("canvas.home")))
                .on_click(cx.listener(|this, _, window, cx| this.go_room(None, window, cx))));
        for (space, name) in spaces.into_iter().filter(|(_, name)| name.to_lowercase().contains(&query)) {
            let (id, menu) = (space.id.clone(), space.id.clone());
            let active = space.tabs.iter().flat_map(|t| crate::model::addresses(&t.root))
                .filter(|a| matches!(self.model.status(a), Some("working" | "blocked"))).count();
            let on = state.doc.room.as_ref() == Some(&space.id);
            let letters = Some(monogram(&name).into_any_element());
            list = list.child(item(format!("space-tab-{id}").into(), letters, name.clone(), on, self.space_status(space) == Status::NeedsUser, active, cx)
                .tooltip(path_tooltip(name, &space.folder))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.open_menu(MenuTab::CanvasSpace, json!({"id":menu}), Some(e.position), window, cx);
                    cx.stop_propagation();
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.go_room(Some(id.clone()), window, cx))));
        }
        list = list.child(item("canvas-space-new".into(), icon("icons/plus.svg"), "New".into(), false, false, 0, cx)
            .tooltip(strip_tooltip("New space".into(), Some("space.new")))
            .on_click(cx.listener(|this, _, window, cx| this.run_key("space.new", json!({}), window, cx))));
        let expand = self.act(cx, |this, (): (), window, cx| this.run("panel.spaces", json!({}), window, cx));
        let line = Tokens::of(cx).border;
        let head = if floats { div().flex_none().h(u(7.)) } else {
            self.window_drag(div().flex_none().h(u(settings::get().shell.top)).mb(u(STRIP_HEAD_GAP)).border_b_1().border_color(line), cx)
        };
        div().size_full().flex().flex_col().child(head).children(search).child(list)
            .when(!tools.is_empty(), |d| d.child(div().flex_none().h(px(1.)).mx(u(10.)).my(u(6.)).bg(line)))
            .children(tools.into_iter().map(|tool| match tool {
                SpacesTool::Usage => self.usage_meters(open, cx).into_any_element(),
                SpacesTool::QuickCommands => self.quick_button(open, cx).into_any_element(),
            }))
            .child(div().flex().flex_none().items_center().h(u(FOOT)).px(u(8.)).when(!open, |d| d.justify_center())
                .child(IconButton::icon("canvas-spaces-expand", "mods/workspace-chrome/panel-left.svg", "Expand or collapse spaces")
                    .tooltip("Expand or collapse spaces").on_click(move |_, window, cx| expand((), window, cx))))
    }

    /// The tools at the strip's foot now; without the strip they are in the tab row's menu.
    fn strip_tools(&self) -> Vec<SpacesTool> {
        if self.shell.strip.is_none() { return vec![]; }
        self.person.spaces_tools.iter().copied().filter(|tool| match tool {
            SpacesTool::Usage => !self.usage.is_empty(),
            SpacesTool::QuickCommands => self.folders.contains_key("quick-commands"),
        }).collect()
    }

    /// A line per agent: how much of its plan is used, in percent, by the limit nearest to its end.
    fn usage_meters(&self, open: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let (selected, hover, muted) = { let t = Tokens::of(cx); (t.selected, t.accent, t.muted_foreground) };
        let on = self.overlays.iter().any(|overlay| overlay.id == USAGE_POPUP);
        div().id("strip-usage").debug_selector(|| "strip-usage".into()).role(gpui::Role::Button).aria_label("Usage")
            .flex_none().flex().flex_col().mx(u(6.)).rounded(u(8.)).cursor_pointer().text_size(u(11.)).line_height(u(14.)).text_color(muted)
            .map(|d| if on { d.bg(selected) } else { d.hover(|d| d.bg(hover)) })
            .relative().child(self.measured(format!("strip-tool:{USAGE_POPUP}")))
            .on_hover(cx.listener(|this, over: &bool, window, cx| this.hover_tool(USAGE_POPUP, *over, window, cx)))
            .on_click(cx.listener(|this, _, window, cx| this.run("usage.open", json!({}), window, cx)))
            .children(self.usage.iter().map(|reading| {
                let program = crate::programs::of(Some(&reading.agent), &[]);
                let used = reading.most_used();
                div().h(u(METER)).px(u(5.)).flex().items_center().justify_between().gap(u(4.))
                    .child(icon_element(program["icon"].as_str().unwrap_or("icons/agent.svg"), program["tint"].as_bool().unwrap_or(true), u(13.), c("foreground")))
                    .when(open, |d| d.child(div().flex_1().min_w_0().truncate().child(reading.name.clone())))
                    .child(used.map_or("-".into(), |used| format!("{used:.0}%")))
            }))
    }

    /// The quick commands' button, with a dot while one runs or after one failed.
    fn quick_button(&self, open: bool, cx: &mut Context<Self>) -> Div {
        use crate::quick_command::Activity;
        // A failure always shows (red); a running job only when `running_dot` allows it.
        let dot = match crate::quick_command::activity(&self.live.values().cloned().collect::<Vec<_>>()) {
            Activity::Failed => Some("red"),
            Activity::Running if self.person.quick_commands_running_dot.top_bar() => Some("foreground"),
            Activity::Running | Activity::Idle => None,
        };
        let on = self.overlays.iter().any(|overlay| overlay.id == QUICK_POPUP);
        let toggle = self.act(cx, |this, (): (), window, cx| this.run("quick_commands.open", json!({}), window, cx));
        div().flex().flex_none().items_center().h(u(TOOL)).px(u(8.)).when(!open, |d| d.justify_center())
            .child(div().id("strip-quick").relative().debug_selector(|| "strip-quick".into())
                .child(self.measured(format!("strip-tool:{QUICK_POPUP}")))
                .on_hover(cx.listener(|this, over: &bool, window, cx| this.hover_tool(QUICK_POPUP, *over, window, cx)))
                .child(IconButton::icon("strip-quick-commands", "icons/zap.svg", "Quick commands").selected(on)
                    .on_click(move |_, window, cx| toggle((), window, cx)))
                .children(dot.map(|color| div().absolute().top(u(5.)).right(u(5.)).size(u(5.)).rounded_full().bg(c(color)))))
    }

    /// The open tabs, then what opens another one.
    fn tab_row(&self, floats: bool, cx: &mut Context<Self>) -> Div {
        let state = &self.canvas_state;
        let mut tabs = vec![Tab::new("tab-canvas", "Canvas").icon("icons/canvas-tab.svg").on_click({
            let show = self.act(cx, |this, (): (), window, cx| this.show_canvas(window, cx));
            move |window, cx| show((), window, cx)
        })];
        let mut selected = 0;
        if let Some(pane) = state.browser_tab.as_ref().and_then(|id| state.doc.panes.iter().find(|p| &p.id == id)) {
            if state.file.is_none() { selected = tabs.len(); }
            let close = self.act(cx, |this, (): (), window, cx| this.collapse_browser(window, cx));
            tabs.push(Tab::new("browser-tab", self.browser_title(pane).0).icon("icons/globe.svg").on_close(move |window, cx| close((), window, cx)));
        }
        let fixed = tabs.len();
        for tab in state.panel_tabs() {
            if state.file.as_ref() == Some(tab) { selected = tabs.len(); }
            // A file shows its name and folder on hover; a pane without a file, its title.
            let (key, icon, label, path) = match tab {
                canvas::PanelTab::File { path, role, .. } => {
                    let label = Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
                    (path.clone(), file_icon(path).into(), label, (*role != canvas::FileRole::Plan).then(|| path.clone()))
                }
                canvas::PanelTab::Pane(id) => {
                    let (icon, label, _) = self.docked_tab(id, cx);
                    let path = state.doc.panes.iter().find(|pane| pane.id == *id).and_then(|pane| pane.path().map(str::to_owned));
                    (format!("pane:{id}"), icon, label, path)
                }
            };
            let tooltip: Rc<dyn Fn(&mut Window, &mut App) -> AnyView> = match &path {
                Some(path) => Rc::new(top_strip_path_tooltip(label.clone(), path)),
                None => Rc::new(top_strip_tooltip(label.clone(), None)),
            };
            let (open, close) = (tab.clone(), tab.clone());
            let open = self.act(cx, move |this, (): (), window, cx| this.select_panel_tab(open.clone(), window, cx));
            let close = self.act(cx, move |this, (): (), window, cx| {
                let args = match &close {
                    canvas::PanelTab::Pane(id) => json!({"pane": id}),
                    canvas::PanelTab::File { path, .. } => json!({"path": path}),
                };
                this.run("panel.close_tab", args, window, cx);
            });
            tabs.push(Tab::new(format!("panel-tab-{key}"), label).icon(icon)
                .dirty(tab.file().is_some_and(|path| state.dirty.contains_key(path)))
                .tooltip(move |window, cx| tooltip(window, cx))
                .on_click(move |window, cx| open((), window, cx)).on_close(move |window, cx| close((), window, cx)));
        }
        let reorder = self.act(cx, |this, (from, to): (usize, usize), window, cx| this.run("panel.move_tab", json!({"from": from + 1, "to": to + 1}), window, cx));
        let files_hidden = !floats && !self.files_shown();
        let show = self.act(cx, |this, (): (), window, cx| this.run("panel.tree", json!({"on":true}), window, cx));
        let row = self.window_drag(div().size_full().flex().items_center().gap(u(2.)), cx)
            .map(|d| if floats { d.px(u(5.)) } else { d.pl(u(if files_hidden { 16. } else { 8. })).pr(u(8.)) })
            .child(canvas(|bounds, _, cx| {
                if cx.try_global::<StripBottom>().map(|b| b.0) != Some(bounds.bottom()) { cx.set_global(StripBottom(bounds.bottom())); }
            }, |_, _, _, _| {}).absolute().size_full());
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let row = row.child(self.window_controls(true, cx));
        let row = row.when(files_hidden, |d| d.child(div().flex_none().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(IconButton::icon("files-show", "mods/files/folder.svg", "Show files").tooltip("Show files").on_click(move |_, window, cx| show((), window, cx)))))
            .child(TabStrip::new("canvas-tabs", if floats { 28. } else { 30. }, selected).tabs(tabs).on_move(fixed, move |from, to, window, cx| reorder((from, to), window, cx))
                .mark(settings::color_or_literal(&self.person.tile_drop_color), self.person.tile_animate_drop).flex_1().min_w(u(100.))
                .trailing(self.tab_menu_button("tab-new", "plus", "New tab", Self::new_tab_items, false, cx)))
            // However many tabs there are, some of the row is left to hold the window by.
            .child(div().debug_selector(|| "tabs-grip".into()).flex_none().w(u(TABS_GRIP)).h_full())
            .child(self.all_tabs_button(cx));
        // Floating panels have the corner icon for this.
        let show_chat = self.act(cx, |this, (): (), window, cx| this.run_key("chat.toggle", json!({}), window, cx));
        let row = row.when(!floats && !self.orchestrator_edges()[1], |d| d.child(div().flex_none().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(IconButton::icon("orchestrator-show", "icons/chat.svg", "Open orchestrator").tooltip("Open orchestrator").on_click(move |_, window, cx| show_chat((), window, cx)))));
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let row = row.when(!self.orchestrator_edges()[1], |d| d.child(self.window_controls(false, cx)));
        row
    }

    /// A button of the tab row that opens a menu under itself.
    fn tab_menu_button(&self, id: &'static str, icon: &'static str, label: &'static str, items: fn(&Self, &App) -> Vec<Item>, lit: bool, cx: &mut Context<Self>) -> Div {
        let bounds = self.bounds.clone();
        let open = self.act(cx, move |this, (): (), window, cx| {
            let at = this.bounds.borrow().get(id).map(|b| point(b.left(), b.bottom() + px(4.)));
            this.open_list_menu(items(this, cx), at, window, cx);
        });
        div().relative().flex_none().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(canvas(move |b, _, _| { bounds.borrow_mut().insert(id.into(), b); }, |_, _, _, _| {}).absolute().size_full())
            .child(IconButton::icon(id, icon, label).tooltip(label).selected(lit).on_click(move |_, window, cx| open((), window, cx)))
    }

    /// The arrow at the end of the tab row: every tab, then the tools. It is lit while tile view locks the canvas.
    fn all_tabs_button(&self, cx: &mut Context<Self>) -> Div {
        self.tab_menu_button("tab-menu", "chevron-down", "All tabs and tools", Self::all_tabs_items, self.canvas_state.locked(), cx)
            .debug_selector(|| "tab-menu".into())
    }

    /// The + menu: what can be opened as a tab or a pane.
    fn new_tab_items(&self, _: &App) -> Vec<Item> {
        let item = |label: &str, command: &str, args: Value, icon: &str| Item::new(label, command, args).icon(icon, true);
        let pane = |label: &str, kind: &str, icon: &str| item(label, "canvas.pane_new", json!({"kind": kind}), icon);
        let mut items = vec![
            item("Terminal", "canvas.new", json!({}), "icons/square-terminal.svg"),
            item("Agent", "canvas.agents", json!({}), "icons/bot.svg"),
            item("Open file", "preview.open", json!({"place":"canvas"}), "icons/file-plus.svg"),
        ];
        if browser::available() { items.push(pane("Browser", "browser", "icons/globe.svg")); }
        items.push(pane("Simulator", "sim", "icons/smartphone.svg"));
        // Each dockable mod pane kind (`"dock": true` in its mod.json, such as Changes) shows its
        // space's open tab of that kind, or docks a new one. Changes can be turned off on the
        // welcome's panel page (`workspace.panels`).
        let panels = mods::shared("workspace.panels").and_then(|v| v.as_array().cloned());
        let mut dockable: Vec<_> = self.folders.iter().filter_map(|(id, folder)| {
            let pane = folder.hint.pane.as_ref().filter(|pane| pane.shape.is_some_and(|shape| shape.dock))?;
            let shown = id != "changes" || panels.as_ref().is_none_or(|panels| panels.iter().any(|p| p == "changes"));
            shown.then_some((id, pane))
        }).collect();
        dockable.sort_by_key(|(id, _)| *id);
        items.extend(dockable.into_iter().map(|(id, pane)| item(&pane.label, "panel.show", json!({"tab": format!("mod:{id}")}), &pane.icon)));
        items
    }

    /// The arrow's menu: every tab, the open one checked, then the tools.
    fn all_tabs_items(&self, cx: &App) -> Vec<Item> {
        let state = &self.canvas_state;
        let expanded = state.browser_tab.as_ref().filter(|_| state.file.is_none())
            .and_then(|id| state.doc.panes.iter().find(|p| &p.id == id));
        let mut items = vec![Item::new("Canvas", "panel.close", json!({})).icon("icons/canvas-tab.svg", true)
            .checked(state.file.is_none() && expanded.is_none())];
        if let Some(pane) = expanded {
            items.push(Item::new(self.browser_title(pane).0, "canvas.browser_expand", json!({"pane": pane.id})).icon("icons/globe.svg", true).checked(true));
        }
        for tab in state.panel_tabs() {
            let (icon, label) = match tab {
                canvas::PanelTab::File { path, .. } => (file_icon(path).into(), Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned()),
                canvas::PanelTab::Pane(id) => { let (icon, label, _) = self.docked_tab(id, cx); (icon, label) }
            };
            items.push(Item::new(label, "panel.show", json!({"tab": tab})).icon(icon.to_string(), true).checked(state.file.as_ref() == Some(tab)));
        }
        items.push(Item::heading("Tools"));
        let item = |label: &str, command: &str, icon: &str| Item::new(label, command, json!({})).icon(icon, true);
        let strip = self.strip_tools();
        if !strip.contains(&SpacesTool::Usage) && !crate::programs::usage_programs().is_empty() { items.push(item("Usage", "usage.open", "icons/gauge.svg")); }
        if !strip.contains(&SpacesTool::QuickCommands) && self.folders.contains_key("quick-commands") { items.push(item("Quick commands", "quick_commands.open", "icons/zap.svg")); }
        items.push(item("Tile view", "canvas.tile", "icons/layout-grid.svg").checked(state.locked()));
        items.push(item("Orchestrator", "chat.toggle", "icons/chat.svg"));
        items
    }

    /// Opens the Usage or quick commands popup, or closes it. One the pointer only rests on stays.
    pub(in crate::window) fn toggle_tool_popup(&mut self, popup: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.fields.tools.next = None;
        if self.tool_passes(popup) { return self.keep_tool(window, cx); }
        if self.overlays.iter().any(|overlay| overlay.id == popup) { return self.close_overlay(popup, window, cx); }
        self.open_tool(popup, window, cx);
    }

    /// Whether `popup` is open only while the pointer is on it or its button.
    pub(in crate::window) fn tool_passes(&self, popup: &str) -> bool { self.fields.tools.passing == Some(popup) }

    /// The open card stays until it is closed, and takes the keyboard.
    pub(in crate::window) fn keep_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(popup) = self.fields.tools.passing.take() else { return };
        self.fields.tools.next = None;
        if let Some(card) = self.overlays.iter().find(|overlay| overlay.id == popup) { card.focus.focus(window, cx); }
        cx.notify();
    }

    /// The pointer came to a tool's button or left it.
    fn hover_tool(&mut self, popup: &'static str, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        let tools = &mut self.fields.tools;
        if !over {
            // Straight on to the other tool: its button heard first, and its card replaces this one.
            if tools.over != Some(popup) { return; }
            (tools.over, tools.shut, tools.next) = (None, None, None);
            return self.tool_left(window, cx);
        }
        if tools.shut != Some(popup) { tools.shut = None; }
        tools.over = Some(popup);
        if self.tool_passes(popup) { self.fields.tools.next = None; return; }
        let tools = &self.fields.tools;
        // A dialog, a menu or a kept card is not swept away by a pointer passing by.
        let busy = self.overlays.iter().any(|overlay| overlay.kind.modal_keys() && tools.passing != Some(overlay.id.as_str()));
        if tools.shut == Some(popup) || busy || self.person.spaces_tools_open == ToolsOpen::Click { return; }
        self.tool_after(CARD_OPENS, window, cx, move |this, window, cx| {
            if this.fields.tools.over != Some(popup) { return; }
            if let Some(other) = this.fields.tools.passing.take() { this.close_overlay(other, window, cx); }
            this.fields.tools.passing = Some(popup);
            this.open_tool(popup, window, cx);
        });
    }

    /// The pointer came to the open card or left it.
    pub(in crate::window) fn hover_card(&mut self, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.fields.tools.on_card = over;
        if !over { self.tool_left(window, cx); }
    }

    /// Closes a card nobody pressed, unless the pointer is on it or its button by then.
    fn tool_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(popup) = self.fields.tools.passing else { return };
        self.tool_after(CARD_CLOSES, window, cx, move |this, window, cx| {
            let tools = &this.fields.tools;
            if this.tool_passes(popup) && !tools.on_card && tools.over != Some(popup) { this.close_overlay(popup, window, cx); }
        });
    }

    fn tool_after(&mut self, wait: Duration, window: &mut Window, cx: &mut Context<Self>, f: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static) {
        self.fields.tools.next = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, f);
        }));
    }

    /// A tool's card closed, however it did.
    pub(in crate::window) fn tool_closed(&mut self, popup: &str, window: &Window) {
        let popup = if popup == USAGE_POPUP { USAGE_POPUP } else { QUICK_POPUP };
        let on_button = self.bounds.borrow().get(&format!("strip-tool:{popup}")).is_some_and(|b| b.contains(&window.mouse_position()));
        let tools = &mut self.fields.tools;
        if tools.passing == Some(popup) { tools.passing = None; }
        tools.on_card = false;
        tools.shut = on_button.then_some(popup);
    }

    /// Notes where its parent is drawn, as `name`.
    fn measured(&self, name: String) -> gpui::Canvas<()> {
        let bounds = self.bounds.clone();
        canvas(move |b, _, _| { bounds.borrow_mut().insert(name, b); }, |_, _, _, _| {}).absolute().top_0().left_0().size_full()
    }

    /// Opens a tool's popup beside the foot of the spaces strip. Without a strip it hangs from the
    /// menu that lists it.
    fn open_tool(&mut self, popup: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(window, cx);
        if let Some(strip) = self.shell.strip.and_then(|_| self.bounds.borrow().get("cover:canvas-float:region-strip").copied()) {
            let at = point(strip.right() + settings::z(6.), strip.bottom() - settings::z(8.));
            return if popup == USAGE_POPUP { self.open_usage_popup(at, true, window, cx) } else { self.open_quick_popup(at, true, window, cx) };
        }
        let width = if popup == USAGE_POPUP { crate::usage::WIDTH } else { QUICK_WIDTH };
        let at = self.bounds.borrow().get("tab-menu").map(|b| point(b.right() - settings::z(width), b.bottom() + px(4.)))
            .unwrap_or_else(|| window.mouse_position());
        if popup == USAGE_POPUP { self.open_usage_popup(at, false, window, cx); } else { self.open_quick_popup(at, false, window, cx); }
    }
}

/// The file column's icon for a file, by its name. The files mod keeps the same table
/// (`ICONS` in defaults/mods/files/main.js): keep them in step.
fn file_icon(path: &str) -> &'static str {
    let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    if matches!(name.as_str(), "package-lock.json" | "pnpm-lock.yaml" | "go.sum") { return "mods/files/lock.svg"; }
    match name.rsplit_once('.').map_or("", |(_, ext)| ext) {
        "rs" => "mods/files/rs.svg",
        "ts" | "tsx" | "mts" | "cts" => "mods/files/ts.svg",
        "js" | "jsx" | "mjs" | "cjs" => "mods/files/js.svg",
        "json" | "jsonc" | "json5" => "mods/files/json.svg",
        "md" | "mdx" => "mods/files/md.svg",
        "css" | "scss" | "sass" | "less" => "mods/files/css.svg",
        "sh" | "bash" | "zsh" | "fish" | "ps1" => "mods/files/sh.svg",
        "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "env" => "mods/files/toml.svg",
        "html" | "htm" | "xml" | "vue" | "svelte" | "astro" | "c" | "cc" | "cpp" | "cs" | "go" | "h" | "hpp" | "java" | "kt" | "lua" | "php" | "py" | "rb" | "sql" | "swift" | "zig" => "mods/files/html.svg",
        "lock" | "lockb" => "mods/files/lock.svg",
        "gitignore" | "gitattributes" | "gitmodules" | "gitkeep" => "mods/files/git.svg",
        "svg" => "mods/files/svg.svg",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "icns" | "tif" | "tiff" | "avif" => "mods/files/img.svg",
        "pdf" => "mods/files/pdf.svg",
        _ => "mods/files/file.svg",
    }
}

/// The amber dot of something that needs the user, ringed in the color behind it.
fn need_dot(behind: Hsla) -> Div {
    div().absolute().p(u(2.)).m(u(-2.)).rounded_full().bg(behind).child(StatusDot::new(Status::NeedsUser))
}

#[cfg(test)]
mod tests {
    use super::{FILES, Place, Regions, Room, Shell, fits, monogram};
    use crate::window::AppWindow;
    use crate::window::tests::{in_own_process, open_window, running_alone};
    use gpui::{AppContext as _, Entity, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
    use serde_json::json;
    use std::{sync::atomic::Ordering::Relaxed, time::Duration};

    const WINDOW: [f32; 2] = [1440., 900.];
    const ROOM: Room = Room { scale: 1., lights: true, strip: 76., files: Some(FILES), orchestrator: None };

    fn shell(layout: &str) -> Shell { serde_json::from_str::<crate::layout::Node>(layout).unwrap().look.shell.unwrap() }

    /// The numbers are the design's own, measured at 1440 x 900. The orchestrator takes 357 of it.
    #[test]
    fn side_by_side_the_regions_fill_the_window() {
        let shell = shell(include_str!("../../../defaults/layouts/docked.json"));
        let window = [1083., 900.];
        let r = Regions::new(&shell, ROOM);
        assert_eq!(r.strip.unwrap().rect(window), [0., 0., 76., 900.]);
        assert_eq!(r.files.unwrap().rect(window), [76., 0., 256., 900.]);
        assert_eq!(r.tabs.rect(window), [333., 0., 750., 44.]);
        assert_eq!(r.canvas.rect(window), [333., 44., 750., 824.]);
        assert_eq!((r.page, r.beside_canvas()), (r.canvas, 333.));
        assert_eq!(r.bar.rect(window), [333., 868., 750., 32.]);
        assert_eq!(Regions::new(&shell, Room { orchestrator: Some(356.), ..ROOM }).beside_canvas(), 333. + 357.);
        assert_eq!((r.lights, r.head, r.left, r.nubs, r.free, r.under_bar), (None, None, None, [None; 2], [0.; 4], 0.));
        let shut = Regions::new(&shell, Room { files: None, ..ROOM });
        assert_eq!((shut.strip, shut.tabs.rect(WINDOW)), (r.strip, [76., 0., 1364., 44.]), "the strip stays");
        assert_eq!(Regions::new(&shell, Room { strip: super::STRIP_OPEN, ..ROOM }).files.unwrap().rect(window), [208., 0., 256., 900.]);
    }

    #[test]
    fn floating_the_regions_keep_the_gap() {
        let shell = shell(include_str!("../../../defaults/layouts/islands.json"));
        let r = Regions::new(&shell, Room { orchestrator: Some(356.), ..ROOM });
        let rect = |place: Option<Place>| place.unwrap().rect(WINDOW);
        // One card: the window buttons' cell and the space's header on top of the strip and files.
        assert_eq!(rect(r.left), [10., 10., 332., 880.]);
        assert_eq!(rect(r.lights), [11., 11., 75., 44.]);
        assert_eq!(rect(r.head), [86., 11., 255., 44.]);
        assert_eq!(rect(r.strip), [10., 55., 76., 834.]);
        assert_eq!(rect(r.files), [86., 55., 256., 834.]);
        assert_eq!(r.tabs.rect(WINDOW), [352., 10., 712., 40.]);
        assert_eq!(r.canvas.rect(WINDOW), [0., 0., 1440., 900.]);
        assert_eq!(r.page.rect(WINDOW), [352., 60., 712., 778.]);
        assert_eq!((r.bar.left, r.bar.bottom, r.bar.height), (Some(352.), Some(10.), Some(42.)));
        assert_eq!((r.free, r.under_bar, r.nubs, r.beside_canvas()), ([342., 50., 366., 0.], 52., [None; 2], 0.));
        let wide = Regions::new(&shell, Room { strip: super::STRIP_OPEN, orchestrator: Some(356.), ..ROOM });
        assert_eq!((rect(wide.lights)[2], rect(wide.head)[2]), (207., 255.));
        assert_eq!(wide.tabs.rect(WINDOW), [484., 10., 580., 40.]);

        let bare = Regions::new(&shell, Room { files: None, ..ROOM });
        assert_eq!((bare.left, bare.strip, bare.files, bare.head), (None, None, None, None), "the whole side goes");
        assert_eq!(rect(bare.lights), [10., 10., 76., 40.], "the window buttons get an island");
        assert_eq!(bare.nubs.map(rect), [[96., 10., 40., 40.], [1390., 10., 40., 40.]]);
        assert_eq!((bare.tabs.rect(WINDOW), bare.bar.left), ([146., 10., 1234., 40.], Some(10.)));
        assert_eq!(rect(Regions::new(&shell, Room { lights: false, ..ROOM }).head), [11., 11., 330., 44.], "no window buttons to clear");
    }

    #[test]
    fn a_narrow_strip_leaves_the_window_buttons_their_room() {
        let shell = shell(include_str!("../../../defaults/layouts/islands.json"));
        let r = Regions::new(&shell, Room { strip: 60., ..ROOM });
        let rect = |place: Option<Place>| place.unwrap().rect(WINDOW);
        assert_eq!((rect(r.strip)[2], rect(r.lights)[2]), (60., 75.));
        assert_eq!((rect(r.head)[0], rect(r.files)[0]), (86., 70.), "the header clears the buttons, the files do not wait for them");
    }

    const TOOLS: &str = "window::canvas_view::shell::tests::the_tools_open_on_the_foot_of_the_strip_headless";

    #[test]
    fn the_tools_open_on_the_foot_of_the_strip() { in_own_process(TOOLS); }

    #[gpui::test]
    fn the_tools_open_on_the_foot_of_the_strip_headless(cx: &mut TestAppContext) {
        if !running_alone(TOOLS) { return; }
        let (view, cx) = islands(cx, "tools");
        cx.update(|_, cx| cx.set_reduce_motion(true));
        let limit = |used_percent| Some(crate::usage::Limit { used_percent, resets_at: std::time::SystemTime::now() + Duration::from_secs(9000) });
        view.update(cx, |this, _| this.usage = vec![
            crate::usage::Reading { agent: "claude".into(), name: "Claude Code".into(), five_hour: limit(42.), week: limit(61.), as_of: None },
            crate::usage::Reading { agent: "codex".into(), name: "Codex".into(), five_hour: None, week: None, as_of: None },
        ]);
        frame(&view, cx, 50);
        let (usage, quick, strip) = (cx.debug_bounds("strip-usage").unwrap(), cx.debug_bounds("strip-quick").unwrap(), cx.debug_bounds("region-strip").unwrap());
        assert!(usage.bottom() <= quick.top() && quick.bottom() < strip.bottom() && usage.left() >= strip.left() && usage.right() <= strip.right());
        let open = |cx: &mut VisualTestContext, id: &str| {
            for _ in 0..3 { frame(&view, cx, 50); }
            view.read_with(cx, |this, _| (this.overlays.len(), this.bounds.borrow().get(&format!("cover:overlay:{id}")).copied()))
        };
        cx.simulate_click(quick.center(), Default::default());
        let commands = open(cx, "quick-commands").1.expect("the bolt opens the commands");
        // A click on the files under it only closes it, and so does one on its own button.
        cx.simulate_click(quick.center(), Default::default());
        assert_eq!(open(cx, "quick-commands").0, 0);

        // Resting on a button opens its card without taking the keyboard, and leaving closes it.
        let none = gpui::Modifiers::default();
        let away = point(px(900.), px(400.));
        let rest = |cx: &mut VisualTestContext, at| { cx.simulate_mouse_move(at, None, none); for _ in 0..8 { frame(&view, cx, 50); } };
        let typing = view.update_in(cx, |this, window, cx| { this.focus.focus(window, cx); this.focus.clone() });
        rest(cx, away);
        rest(cx, usage.center());
        let card = open(cx, "agent-usage").1.expect("resting on the meters opens the limits");
        assert!(cx.update(|window, _| typing.is_focused(window)), "the keyboard stays where it was");
        rest(cx, quick.center());
        assert!(open(cx, "agent-usage").1.is_none() && open(cx, "quick-commands").1.is_some(), "one card at a time");
        assert!(cx.update(|window, _| typing.is_focused(window)));
        rest(cx, card.center());
        assert_eq!(open(cx, "quick-commands").0, 1, "the pointer may go to the card");
        rest(cx, away);
        assert_eq!(open(cx, "quick-commands").0, 0);
        assert!(cx.update(|window, _| typing.is_focused(window)));
        // A click keeps it; the next one closes it, and it stays closed until the pointer comes back.
        rest(cx, usage.center());
        cx.simulate_click(usage.center(), none);
        rest(cx, away);
        assert_eq!(open(cx, "agent-usage").0, 1, "a kept card does not go with the pointer");
        rest(cx, usage.center());
        cx.simulate_click(usage.center(), none);
        rest(cx, usage.center() + point(px(1.), px(0.)));
        assert_eq!(open(cx, "agent-usage").0, 0);
        rest(cx, away);

        view.update_in(cx, |this, window, cx| this.toggle_tool_popup(super::USAGE_POPUP, window, cx));
        let limits = open(cx, "agent-usage").1.unwrap();
        assert_eq!((limits.bottom(), limits.size.height, limits.left()), (commands.bottom(), commands.size.height, commands.left()));
        assert!(limits.left() > strip.right() && limits.bottom() <= strip.bottom());
    }

    #[test]
    fn a_toast_stands_above_the_bar_and_beside_the_orchestrator() {
        let docked = shell(include_str!("../../../defaults/layouts/docked.json"));
        let islands = shell(include_str!("../../../defaults/layouts/islands.json"));
        let at = |shell: &Shell, orchestrator| Regions::new(shell, Room { orchestrator, ..ROOM }).toast(1.);
        assert_eq!((at(&docked, Some(356.)), at(&docked, None)), (Some([373., 44.]), Some([16., 44.])));
        assert_eq!((at(&islands, Some(356.)), at(&islands, None)), (Some([376., 64.]), Some([10., 64.])));
        assert_eq!(Regions::default().toast(1.), None);
        // The window buttons do not shrink with the UI, so what holds them does not either.
        let width = |files| Regions::new(&islands, Room { scale: 0.8, files, ..ROOM }).lights.unwrap().width;
        assert_eq!((width(None), width(Some(FILES))), (Some(76.), Some(75.)));
    }

    const SIDES: &str = "window::canvas_view::shell::tests::sides_shrink_into_their_icons_headless";
    const PULSE: &str = "window::canvas_view::shell::tests::only_a_working_pane_asks_for_frames_headless";

    const ROOMS: &str = "window::canvas_view::shell::tests::the_pane_list_stops_short_of_the_toolbar_headless";

    #[test]
    fn the_pane_list_stops_short_of_the_toolbar() { in_own_process(ROOMS); }

    #[gpui::test]
    fn the_pane_list_stops_short_of_the_toolbar_headless(cx: &mut TestAppContext) {
        if !running_alone(ROOMS) { return; }
        let (view, cx) = islands(cx, "rooms");
        view.update(cx, |this, _| {
            for i in 2..=30 {
                let pane = json!({"id":format!("t{i}"),"kind":"terminal","props":{"size":[300,200]},"rect":[500,300,300,200],"z":0});
                this.canvas_state.doc.panes.push(serde_json::from_value(pane).unwrap());
                this.live.insert(format!("t{i}"), json!({"status":"idle"}));
            }
        });
        for width in [1440., 1100.] {
            cx.simulate_resize(size(px(width), px(900.)));
            for _ in 0..10 { frame(&view, cx, 50); }
            view.read_with(cx, |this, _| {
                let bounds = this.bounds.borrow();
                let (list, arrow) = (bounds["cover:canvas-float:region-bar"], bounds["cover:canvas-float:toolbar-previous"]);
                assert!(list.right() < arrow.left(), "at {width}: {list:?} {arrow:?}");
                assert!(list.size.width > px(40.), "and it is still there: {list:?}");
            });
        }
    }

    /// Whether a press that moves along the top moves the window, though the pointer never leaves the bar.
    fn held(view: &Entity<AppWindow>, cx: &mut VisualTestContext, at: Point<Pixels>) -> bool {
        let none = gpui::Modifiers::default();
        let before = view.read_with(cx, |this, _| this.moves);
        cx.simulate_mouse_down(at, gpui::MouseButton::Left, none);
        let to = point(if at.x > px(720.) { at.x - px(8.) } else { at.x + px(8.) }, at.y);
        cx.simulate_mouse_move(to, gpui::MouseButton::Left, none);
        cx.simulate_mouse_up(to, gpui::MouseButton::Left, none);
        view.read_with(cx, |this, _| this.moves) - before == 1
    }

    const DOCKED_TOP: &str = "window::canvas_view::shell::tests::the_docked_top_moves_the_window_headless";

    #[test]
    fn the_docked_top_moves_the_window() { in_own_process(DOCKED_TOP); }

    #[gpui::test]
    fn the_docked_top_moves_the_window_headless(cx: &mut TestAppContext) {
        if !running_alone(DOCKED_TOP) { return; }
        let (view, cx) = shell_window(cx, "docked-top", include_str!("../../../defaults/layouts/docked.json"));
        view.update_in(cx, |this, window, cx| {
            let app = cx.weak_entity();
            let chat = cx.new(|cx| crate::window::chat_view::ChatPane::new(app, true, window, cx));
            this.chat_view = Some(crate::window::chat_pane::ChatSlot { view: chat, stale: false });
            this.open_orchestrator(false, window, cx);
            // More tabs than the row has room for.
            this.model.spaces.push(crate::model::Space { id:"here".into(), name:"here".into(), folder:"/w".into(), machine:None, tabs:vec![], active:None, rest:Default::default() });
            this.model.active = Some("here".into());
            this.sync_active_dock();
            let panel = &mut this.canvas_state.doc.panel;
            for path in (0..40).map(|n| format!("/w/{n}.rs")) {
                panel.tabs.push(crate::canvas::PanelTab::doc(&path));
                panel.file_spaces.insert(path, vec![Some(crate::canvas::SpaceId("here".into()))]);
            }
            cx.notify();
        });
        for _ in 0..20 { frame(&view, cx, 50); }
        // The files are not there, and the toasts that say so pile up to the top.
        view.update(cx, |this, _| this.overlays.clear());
        frame(&view, cx, 50);
        let bounds = |cx: &mut VisualTestContext, name: &'static str| cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"));
        let y = px(20.);
        for name in ["region-strip", "region-files", "tabs-grip", "chat-header"] {
            let x = bounds(cx, name).center().x;
            assert!(held(&view, cx, point(x, y)), "{name}");
            // Linux and Windows remember the press and go once the pointer moved: also over a bar.
            let moves = view.update(cx, |this, _| { this.drag_from = Some(point(x, y)); this.moves });
            for (dx, went) in [(2., 0), (6., 1), (9., 1)] {
                cx.simulate_mouse_move(point(x + px(dx), y), gpui::MouseButton::Left, gpui::Modifiers::default());
                assert_eq!(view.read_with(cx, |this, _| this.moves) - moves, went, "{name}, {dx} px");
            }
        }
        for name in ["tab-canvas", "tab-menu"] {
            let at = bounds(cx, name).center();
            assert!(!held(&view, cx, at), "{name} is a control");
        }
    }

    const TOP: &str = "window::canvas_view::shell::tests::the_top_moves_the_window_and_holds_the_tabs_headless";

    #[test]
    fn the_top_moves_the_window_and_holds_the_tabs() { in_own_process(TOP); }

    #[gpui::test]
    fn the_top_moves_the_window_and_holds_the_tabs_headless(cx: &mut TestAppContext) {
        if !running_alone(TOP) { return; }
        let (view, cx) = islands(cx, "top");
        let none = gpui::Modifiers::default();
        let held = |cx: &mut VisualTestContext, x: f32, y: f32| held(&view, cx, point(px(x), px(y)));
        // Above the islands, between two of them and under them, from edge to edge; not below.
        for (x, y) in [(2., 3.), (331., 30.), (700., 5.), (700., 55.), (1437., 58.)] { assert!(held(cx, x, y), "{x}, {y}"); }
        assert!(!held(cx, 700., 70.), "the canvas starts here");
        let camera = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.doc.camera);
        let before = camera(cx);
        cx.simulate_event(gpui::ScrollWheelEvent { position: point(px(700.), px(5.)), delta: gpui::ScrollDelta::Pixels(point(px(0.), px(20.))),
            modifiers: none, touch_phase: gpui::TouchPhase::Moved });
        assert_ne!(camera(cx), before, "scrolling there still pans the canvas");
        view.update(cx, |this, cx| { this.person.window_drag_strip = false; cx.notify(); });
        frame(&view, cx, 50);
        assert!(!held(cx, 700., 5.), "window.drag_strip = false");

        // Tabs of this space move among themselves; a tab of another space keeps its place.
        view.update(cx, |this, cx| {
            this.model.spaces.push(crate::model::Space { id:"here".into(), name:"here".into(), folder:"/w".into(), machine:None, tabs:vec![], active:None, rest:Default::default() });
            this.model.active = Some("here".into());
            this.sync_active_dock();
            let space = Some(crate::canvas::SpaceId("here".into()));
            let panel = &mut this.canvas_state.doc.panel;
            for (path, owner) in [("/w/a.rs", space.clone()), ("/w/far.rs", Some(crate::canvas::SpaceId("far".into()))), ("/w/b.rs", space.clone()), ("/w/c.rs", space)] {
                panel.tabs.push(crate::canvas::PanelTab::doc(path));
                panel.file_spaces.insert(path.into(), vec![owner]);
            }
            cx.notify();
        });
        frame(&view, cx, 50);
        let order = |cx: &mut VisualTestContext| view.read_with(cx, |this, _|
            this.canvas_state.doc.panel.tabs.iter().filter_map(|t| t.file().cloned()).collect::<Vec<_>>());
        let (a, c) = (cx.debug_bounds("panel-tab-/w/a.rs").unwrap().center(), cx.debug_bounds("panel-tab-/w/c.rs").unwrap().center());
        cx.simulate_mouse_down(a, gpui::MouseButton::Left, none);
        frame(&view, cx, 50);
        cx.simulate_mouse_move(c + point(px(2.), px(0.)), gpui::MouseButton::Left, none);
        cx.simulate_mouse_up(c, gpui::MouseButton::Left, none);
        assert_eq!(order(cx), ["/w/far.rs", "/w/b.rs", "/w/c.rs", "/w/a.rs"]);
        let shown = |cx: &mut VisualTestContext, n: usize| view.update_in(cx, |this, window, cx| {
            this.run_key("canvas.tab", json!({"index":n}), window, cx);
            this.canvas_state.file_path().cloned()
        });
        assert_eq!(shown(cx, 2).as_deref(), Some("/w/b.rs"), "tab 1 is the canvas");
        assert_eq!(shown(cx, 4).as_deref(), Some("/w/a.rs"));
        assert_eq!(shown(cx, 5).as_deref(), Some("/w/a.rs"), "a number without a tab does nothing");
        assert_eq!(shown(cx, 1), None);

        // Cmd+W closes the tab in front however it got there, one a press, and then the selected
        // pane. A pane behind a tab is safe.
        let picture = crate::mods::app_dir().join("a.png");
        image::RgbaImage::from_pixel(4, 3, image::Rgba([90, 90, 90, 255])).save(&picture).unwrap();
        view.update_in(cx, |this, window, cx| {
            crate::keys::install(crate::keys::parse(include_str!("../../../defaults/keys.macos.json")).unwrap(), cx);
            let pane = |id: &str, x: f32| serde_json::from_value(json!({"id":id,"kind":"image","props":{"path":picture},"space":"here","rect":[x,0,200,150],"z":1})).unwrap();
            this.canvas_state.doc.panes.extend([pane("p1", 0.), pane("p2", 400.)]);
            this.dock_pane("p1", window, cx);
            this.canvas_state.selected = vec!["p2".into()];
            this.run_key("canvas.tab", json!({"index":2}), window, cx);
        });
        frame(&view, cx, 50);
        cx.simulate_keystrokes("cmd-w");
        frame(&view, cx, 50);
        assert_eq!(order(cx), ["/w/far.rs", "/w/c.rs", "/w/a.rs"]);
        let kept = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.doc.panes.iter().filter(|p| p.boxed()).map(|p| p.id.clone()).collect::<Vec<_>>());
        assert_eq!(kept(cx), ["p1", "p2"]);

        // A picture's tab, now in front, moves onto the canvas, which comes forward with it.
        view.update_in(cx, |this, window, cx| {
            assert_eq!(this.canvas_state.active_panel_pane(), Some("p1"));
            this.run_key("canvas.pane_dock", json!({"pane":"p1","docked":false}), window, cx);
            assert!(!this.canvas_state.doc.docked("p1") && !this.canvas_behind());
            this.canvas_state.selected = vec!["p2".into()];
            this.run_key("canvas.tab", json!({"index":2}), window, cx);
        });
        frame(&view, cx, 50);
        for left in [vec!["/w/far.rs", "/w/a.rs"], vec!["/w/far.rs"]] {
            cx.simulate_keystrokes("cmd-w");
            frame(&view, cx, 50);
            assert_eq!((order(cx), kept(cx)), (left.into_iter().map(String::from).collect(), vec!["p1".into(), "p2".into()]));
        }
        cx.simulate_keystrokes("cmd-w");
        frame(&view, cx, 50);
        assert_eq!(kept(cx), ["p1"], "with no tab in front, the selected pane");
    }

    #[test]
    fn sides_shrink_into_their_icons() { in_own_process(SIDES); }

    #[test]
    fn only_a_working_pane_asks_for_frames() { in_own_process(PULSE); }

    /// An islands window of 1440 x 900 with one terminal pane.
    fn islands<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<AppWindow>, &'a mut VisualTestContext) {
        shell_window(cx, name, include_str!("../../../defaults/layouts/islands.json"))
    }

    fn shell_window<'a>(cx: &'a mut TestAppContext, name: &str, layout: &str) -> (Entity<AppWindow>, &'a mut VisualTestContext) {
        // The files mod reads files and runs git on threads of their own.
        cx.executor().allow_parking();
        let layout = serde_json::from_str(layout).unwrap();
        let (view, cx) = open_window(cx, name, "", layout);
        cx.simulate_resize(size(px(1440.), px(900.)));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[300,200]},"rect":[500,300,300,200],"z":0}
            ])).unwrap();
            this.live.insert("t1".into(), json!({}));
            this.sync(window, cx);
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        for _ in 0..20 { frame(&view, cx, 50); }
        (view, cx)
    }

    /// `ms` later, a frame.
    fn frame(view: &Entity<AppWindow>, cx: &mut VisualTestContext, ms: u64) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn sides_shrink_into_their_icons_headless(cx: &mut TestAppContext) {
        if !running_alone(SIDES) { return; }
        cx.update(|cx| cx.set_reduce_motion(false));
        let (view, cx) = islands(cx, "sides");
        let island = |cx: &mut VisualTestContext, x: f32, y: f32| view.read_with(cx, |this, _| this.canvas_chrome_at(point(px(x), px(y))));
        let at = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.sides.left.at);
        let files = |cx: &mut VisualTestContext, on: bool| {
            view.update_in(cx, |this, window, cx| this.run("panel.tree", json!({"on":on}), window, cx));
            cx.run_until_parked();
        };
        // The file column takes its press; the gap beside it and the canvas do not.
        assert!(island(cx, 200., 600.) && !island(cx, 347., 600.) && !island(cx, 700., 600.));
        // What a frame paints of the panes, moving or not.
        let paints = |cx: &mut VisualTestContext| {
            let before = crate::bench::PANE_PAINTS.load(Relaxed);
            frame(&view, cx, 40);
            crate::bench::PANE_PAINTS.load(Relaxed) - before
        };
        let still = paints(cx);
        files(cx, false);
        frame(&view, cx, 40);
        assert_eq!(paints(cx), still, "a side that moves paints no more of the panes");
        let halfway = at(cx);
        assert!(halfway > 0. && halfway < 1., "{halfway}");
        assert!(!island(cx, 200., 600.), "where the column no longer draws, the canvas has the pointer");
        files(cx, true);
        assert!((at(cx) - halfway).abs() < 0.02, "it turns around from where it is");
        for _ in 0..10 { frame(&view, cx, 50); }
        assert_eq!(at(cx), 1.);
        files(cx, false);
        for _ in 0..10 { frame(&view, cx, 50); }
        assert_eq!(at(cx), 0.);
        assert!(!island(cx, 200., 600.));
        assert!(island(cx, 116., 30.), "its icon");
        // With Reduce Motion a side is at its end in the frame that moves it, both ways.
        cx.update(|_, cx| cx.set_reduce_motion(true));
        files(cx, true);
        assert_eq!(at(cx), 1.);
        files(cx, false);
        assert_eq!(at(cx), 0.);
    }

    #[gpui::test]
    fn only_a_working_pane_asks_for_frames_headless(cx: &mut TestAppContext) {
        if !running_alone(PULSE) { return; }
        cx.update(|cx| cx.set_reduce_motion(false));
        let (view, cx) = islands(cx, "pulse");
        // Frames the window draws by itself in two seconds.
        let frames = |cx: &mut VisualTestContext| {
            let before = view.read_with(cx, |this, _| this.renders);
            for _ in 0..20 {
                cx.executor().advance_clock(Duration::from_millis(100));
                cx.run_until_parked();
            }
            view.read_with(cx, |this, _| this.renders) - before
        };
        let status = |cx: &mut VisualTestContext, status: &str| {
            view.update(cx, |this, cx| { this.live.insert("t1".into(), json!({"status":status})); cx.notify(); });
            cx.run_until_parked();
            for _ in 0..20 { frame(&view, cx, 100); }
        };
        // A mod's own thread may still be finishing under load: idle is reached, not instant.
        let quiet = |cx: &mut VisualTestContext| {
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while frames(cx) > 0 {
                assert!(std::time::Instant::now() < deadline, "nobody works, but frames keep coming");
            }
        };
        quiet(cx);
        status(cx, "working");
        assert!(frames(cx) >= 10, "the line under the number pulses");
        status(cx, "idle");
        quiet(cx);
    }

    #[test]
    fn the_file_column_gives_way_to_the_center() {
        assert!(fits(1440., 76., 256., 357., 1.));
        assert!(!fits(819., 76., 256., 0., 1.));
        assert!(fits(900., 76., 256., 0., 1.) && !fits(900., 76., 256., 320., 1.));
        assert!(!fits(1440., 76., 256., 357., 2.));
    }

    #[test]
    fn a_space_is_known_by_two_letters() {
        assert_eq!(["canopy", "my-app", "x", "-", "éclair"].map(monogram), ["Ca", "My", "X", "", "Éc"]);
    }
}
