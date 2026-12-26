// Modified for Canopy.
//! A pane showing one core terminal: bytes in from the core, frames drawn
//! with GPUI, keys and mouse encoded by libghostty-vt and sent back.

use crate::hc::{Core, Stream};
use crate::vt::{self, CursorShape, Rgb, Select, Vt};
use ghostty_sys::*;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_base::input::{InputEvent, InputState};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use std::collections::HashMap;
use std::future::Future;
use std::task::Poll;
use crate::links;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

const OUTPUT_TIME_PER_TURN: Duration = Duration::from_millis(6);

fn output_turn(
    first: Stream,
    rx: &async_channel::Receiver<Stream>,
    budget: Duration,
) -> impl Iterator<Item = Stream> + '_ {
    let deadline = Instant::now() + budget;
    let mut first = Some(first);
    let mut ended = false;
    std::iter::from_fn(move || {
        let item = if let Some(first) = first.take() {
            first
        } else {
            // Released cores send frames of at most 16 KiB; a turn can overshoot by one frame.
            if ended || Instant::now() >= deadline { return None; }
            rx.try_recv().ok()?
        };
        ended = !matches!(item, Stream::Data(_));
        Some(item)
    })
}

/// Whether the core record's foreground program (or its argv, before one is reported) is a plain shell.
fn is_plain_shell(record: &serde_json::Value) -> bool {
    let name = record["foreground"]["name"].as_str().or_else(|| record["argv"][0].as_str()).unwrap_or_default();
    crate::programs::is_shell(name)
}

thread_local! {
    /// How much the terminal being drawn is scaled (the canvas zoom of an expanded cell), 1 elsewhere.
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
}

/// Draws and measures terminals at `scale` times their size (font, cell, padding) until dropped.
pub struct Scaled(f32);
impl Scaled {
    pub fn new(scale: f32) -> Self {
        Self(SCALE.replace(scale))
    }
}
impl Drop for Scaled {
    fn drop(&mut self) {
        SCALE.set(self.0);
    }
}

/// The terminal font size in px, at the app zoom and the scale being drawn.
fn font_px() -> f32 {
    crate::settings::font_size() * SCALE.get()
}

fn pad() -> (f32, f32) {
    let p = crate::settings::get().terminal_padding;
    let zoom = crate::settings::zoom() * SCALE.get();
    (p[0] * zoom, p[1] * zoom)
}

/// The columns and rows that fill a canvas body `rest` world px big, with the text at `font`
/// (the terminal's own text zoom). Measured at scale 1, so the grid never depends on the
/// canvas zoom; the drawn grid is fitted to the body at each zoom instead.
fn grid_at(rest: Size<Pixels>, font: f32, window: &Window) -> (u16, u16) {
    let _drawn = Scaled::new(font);
    grid_size(rest, cell_size(window))
}

/// The pane size that holds `cols` x `rows` at scale 1.
pub fn size_of_grid(cols: u16, rows: u16, window: &Window) -> Size<Pixels> {
    size_of_grid_at(cols, rows, 1.0, window)
}

/// The pane size that holds `cols` x `rows` drawn at `scale`.
fn size_of_grid_at(cols: u16, rows: u16, scale: f32, window: &Window) -> Size<Pixels> {
    let _rest = Scaled::new(scale);
    let (cell, (px_, py_)) = (cell_size(window), pad());
    size(cell.width * cols as f32 + px(2.0 * px_), cell.height * rows as f32 + px(2.0 * py_))
}

pub(crate) fn grid_size(bounds: Size<Pixels>, cell: Size<Pixels>) -> (u16, u16) {
    let (px_, py_) = pad();
    let cols = ((f32::from(bounds.width) - 2.0 * px_) / f32::from(cell.width)).floor().max(2.0) as u16;
    let rows = ((f32::from(bounds.height) - 2.0 * py_) / f32::from(cell.height)).floor().max(1.0) as u16;
    (cols, rows)
}

pub fn hsla(c: Rgb) -> Hsla {
    Rgba { r: c.0 as f32 / 255.0, g: c.1 as f32 / 255.0, b: c.2 as f32 / 255.0, a: 1.0 }.into()
}

#[derive(Clone, Debug, PartialEq)]
enum LinkTarget {
    External(links::Target),
    Terminal(String),
}

pub enum TerminalEvent {
    Peek(String),
    Preview(std::path::PathBuf),
    OpenUrl(String),
    TitleChanged,
    /// The program ended.
    Ended,
    /// Right-click where the program doesn't take the mouse: the pane menu.
    ContextMenu(Point<Pixels>),
}

/// What the canvas closures need, shared outside the entity so prepaint can resize.
struct Grid {
    vt: Vt,
    core: Arc<Core>,
    channel: Option<u32>,
    last_input: Option<Instant>,
    attach_ready: bool,
    fit_ready: Option<async_channel::Sender<()>>,
    cell: Size<Pixels>,
    /// The window's scale factor, from the last prepaint. Programs see cells,
    /// images and pixel mouse reports in device pixels, as in Ghostty.
    scale: f32,
    /// The cell in device pixels the local screen was sized with.
    vt_cell: (u32, u32),
    /// The colors and device-pixel cell size the core was last told.
    told_display: Option<DisplayFacts>,
    /// Top-left of the cell grid in window coordinates, from the last paint.
    origin: Point<Pixels>,
    buttons_down: Vec<MouseButton>,
    /// Kitty images uploaded for drawing, by (image, generation, source rect).
    images: HashMap<(u32, u64, [u32; 4]), Arc<RenderImage>>,
    /// Where the pointer is over the pane.
    hover: Option<Point<Pixels>>,
    /// The link under the pointer to underline: (row, first column, last column).
    link_spans: vt::Spans,
    /// Text an input method is still composing ("nihao" before "\u{4f60}\u{597d}"),
    /// drawn at the cursor; the program sees only the finished text.
    marked: Option<String>,
    /// The cursor's cell in window coordinates, from the last paint: where the
    /// input method puts its candidate window.
    cursor_at: Option<Bounds<Pixels>>,
    /// The scroll thumb's grabbable lane from the last paint, in window
    /// coordinates (wider than the few px drawn).
    thumb: Option<Bounds<Pixels>>,
    track: Option<Bounds<Pixels>>,
    /// Each row's drawing by position, kept while the row is the same (`Rc`).
    painted: Vec<(Rc<Vec<vt::Cell>>, Vec<RowOp>, Option<usize>)>,
    /// Font size, cell size, font, loaded fonts and ligature setting used to draw.
    painted_with: (u32, Size<Pixels>, String, u64, bool),
}

/// What a canvas terminal's grid does with the body it is drawn in.
#[derive(Clone, Copy, Debug)]
pub enum Reflow {
    /// Refit to it.
    Now,
    /// Keep the grid and stretch it over the body, while the camera or a side moves.
    Hold,
    /// Keep the grid of a body this large: a neighbour in a fitted row.
    Keep(Size<Pixels>),
}

pub struct TerminalView {
    pub address: String,
    pub title: String,
    pub ended: Option<String>,
    /// The core connection dropped; waiting to reattach.
    pub lost: bool,
    /// A left-button selection drag is in progress.
    selecting: bool,
    /// A scroll thumb drag is: the px into the thumb it was grabbed at.
    scrollbar_grab: Option<f32>,
    selection_pointer: Point<Pixels>,
    selection_scroll: Option<Task<()>>,
    /// The terminal's folder, for links to relative paths.
    pub cwd: Option<PathBuf>,
    /// The link under the pointer while the link modifier is held.
    link: Option<LinkTarget>,
    grid: Rc<RefCell<Grid>>,
    /// The canvas scale this terminal is drawn at (see `Scaled`).
    scale: f32,
    /// On the canvas: the pane body now, in world px. None (a tab pane) fits the PTY to what
    /// is drawn.
    body: Option<Size<Pixels>>,
    /// On the canvas: the body (world px) the PTY grid was last fitted to. It follows `body`
    /// only when the canvas says the pane settled, so zoom never changes the grid.
    rest: Option<Size<Pixels>>,
    /// The grid is `rest`'s and is drawn as large as it is there, never stretched over `body`.
    keeps: bool,
    /// On the canvas: the radius (world px) of the pane frame's inner bottom left and right
    /// corners, which the background rounds to so it stays inside the frame. 0 elsewhere.
    corner: [f32; 2],
    /// The background in place of the theme's while the pane around it is raised.
    fill: Option<Hsla>,
    /// In-memory text zoom of this terminal (1 = the app's font size); the grid refits to it.
    font_zoom: f32,
    /// While tiled: the tile view's shared text zoom, drawn in place of `font_zoom` so every tile
    /// reads at one size. Cleared when tile view ends, which brings `font_zoom` back untouched.
    tile_zoom: Option<f32>,
    /// The wheel only scrolls this terminal while it has the keyboard (the canvas pans otherwise).
    pub wheel_needs_focus: bool,
    focus: FocusHandle,
    was_focused: bool,
    /// The window frame this terminal was last put on screen in (`FRAME`).
    shown_in: Cell<u64>,
    /// A standalone window stays visible independently of the main window frame.
    pub standalone: bool,
    /// When the person last typed here: output right after is shown at once.
    typed_at: Cell<Option<Instant>>,
    redraw_queued: bool,
    /// A `rest_soon` is waiting or packing.
    resting: bool,
    /// Scrolled this gesture, in lines, toward the next whole one.
    scrolled: Point<f32>,
    /// Search UI and query belong to this terminal view, not the window. Each
    /// terminal in a tab therefore keeps its own query and match position.
    search_open: bool,
    /// Restore the last keyboard target when returning to this pane.
    search_keys: bool,
    search_query: String,
    search_input: Option<Entity<InputState>>,
    pending_search_nav: Option<bool>,
    /// Set after attaching to a plain shell: its first replay is cleared and the shell redraws (see `restore_clean`).
    restore_clean: bool,
    search_task: Option<Task<()>>,
    attach_deadline: Instant,
    _render_hold: Option<(Instant, Task<()>)>,
    _reader: Option<Task<()>>,
}

thread_local! {
    /// Sync input (like tmux synchronize-panes): the synced terminals, by address. Typing into one
    /// also writes the same bytes to the others. The canvas sets it from what it shows.
    static SYNCED: RefCell<Vec<(String, SyncHandle)>> = const { RefCell::new(Vec::new()) };
}

/// A synced terminal's input side, held weakly so a closed terminal drops out.
pub(crate) struct SyncHandle(std::rc::Weak<RefCell<Grid>>);

/// Replaces the synced set; an empty list turns sync input off.
pub(crate) fn set_synced(list: Vec<(String, SyncHandle)>) {
    SYNCED.with_borrow_mut(|s| *s = list);
}

thread_local! {
    /// Terminals with output waiting for the next tick of the output clock.
    static OUTPUT_CLOCK: RefCell<Vec<WeakEntity<TerminalView>>> = const { RefCell::new(Vec::new()) };
}

/// How long a terminal stays as it is before it gives memory back (`TerminalView::rest_soon`).
const REST: Duration = Duration::from_secs(2);

/// The window's frame number, counted where the window renders.
static FRAME: AtomicU64 = AtomicU64::new(0);

pub fn next_frame() {
    FRAME.fetch_add(1, Ordering::Relaxed);
}

impl EventEmitter<TerminalEvent> for TerminalView {}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DisplayFacts {
    fg: Rgb,
    bg: Rgb,
    cursor: Rgb,
    /// In device pixels, what the core reports to programs (CSI 14t, 16t).
    cell: (u32, u32),
}

/// Only send changed facts; a theme switch need not change the cell size.
fn display_update(told: &mut Option<DisplayFacts>, theme: &vt::Theme, cell: (u32, u32)) -> Option<serde_json::Value> {
    let facts = DisplayFacts { fg: theme.fg, bg: theme.bg, cursor: theme.cursor, cell };
    if *told == Some(facts) {
        return None;
    }
    *told = Some(facts);
    let hex = |c: Rgb| format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
    Some(json!({"fg": hex(facts.fg), "bg": hex(facts.bg), "cursor": hex(facts.cursor), "cell": [cell.0, cell.1]}))
}

pub fn initial_display(window: &Window) -> serde_json::Value {
    display_update(&mut None, &vt::theme(), device_cell(cell_size(window), window.scale_factor())).unwrap()
}

impl Grid {
    fn type_bytes(&mut self, bytes: &[u8]) -> bool {
        let Some(channel) = self.channel.filter(|_| !bytes.is_empty()) else { return false };
        self.vt.scroll_to_bottom();
        if !self.core.try_input(channel, bytes) { return false; }
        self.last_input = Some(Instant::now());
        true
    }

    fn ready_to_attach(&mut self) {
        self.attach_ready = true;
        if let Some(ready) = self.fit_ready.take() {
            let _ = ready.try_send(());
        }
    }

    fn refresh_theme(&mut self, theme: &vt::Theme, cell: (u32, u32)) {
        self.vt.set_theme(theme.clone());
        if let Some(chan) = self.channel {
            if let Some(facts) = display_update(&mut self.told_display, theme, cell) {
                self.core.facts(chan, &facts);
            }
            let replies = self.vt.take_replies();
            self.core.automatic_input(chan, &replies);
        }
    }

    /// Sizes the screen to `cols` x `rows` of `cell` at `scale`; the program hears of a change.
    fn fit(&mut self, cols: u16, rows: u16, cell: Size<Pixels>, scale: f32) {
        self.cell = cell;
        self.scale = scale;
        let dev = device_cell(cell, scale);
        // Before the size, so a program woken by it asks for the new cell.
        self.refresh_theme(&vt::theme(), dev);
        self.ready_to_attach();
        if (cols, rows) == (self.vt.cols, self.vt.rows) && dev == self.vt_cell {
            return;
        }
        let size_changed = (cols, rows) != (self.vt.cols, self.vt.rows);
        self.vt.resize(cols, rows, dev.0, dev.1);
        self.vt_cell = dev;
        if let Some(chan) = self.channel {
            if size_changed { self.core.resize_latest(chan, cols, rows); }
            // Mode 2048 programs wait for this report, not SIGWINCH.
            let replies = self.vt.take_replies();
            self.core.automatic_input(chan, &replies);
        }
    }
}

/// A cell in device pixels.
fn device_cell(cell: Size<Pixels>, scale: f32) -> (u32, u32) {
    let px = |v: Pixels| (f32::from(v) * scale).round().max(1.0) as u32;
    (px(cell.width), px(cell.height))
}

// Held-button events belong to the pane that received the press.
fn track_mouse_button(buttons: &mut Vec<MouseButton>, action: GhosttyMouseAction, button: Option<MouseButton>) -> bool {
    if let Some(button) = button {
        if action == GHOSTTY_MOUSE_ACTION_PRESS {
            if !buttons.contains(&button) {
                buttons.push(button);
            }
        } else if !buttons.contains(&button) {
            return false;
        } else if action == GHOSTTY_MOUSE_ACTION_RELEASE {
            buttons.retain(|b| *b != button);
        }
    }
    true
}

impl TerminalView {
    /// Waits for pane layout before replay, bounded so an unpainted view still attaches.
    pub fn attach(core: Arc<Core>, address: String, size_hint: (u16, u16), cx: &mut Context<Self>) -> Self {
        cx.on_release(|this: &mut Self, cx| {
            let images = std::mem::take(&mut this.grid.borrow_mut().images);
            cx.defer(move |cx| for image in images.into_values() { cx.drop_image(image, None); });
        }).detach();
        let attach_deadline = cx.background_executor().now() + Duration::from_millis(100);
        let mut view = TerminalView {
            address: address.clone(),
            title: address.clone(),
            ended: None,
            lost: false,
            selecting: false,
            scrollbar_grab: None,
            selection_pointer: Point::default(),
            selection_scroll: None,
            cwd: None,
            link: None,
            grid: Rc::new(RefCell::new(Grid {
                vt: Vt::new(size_hint.0.max(2), size_hint.1.max(1)),
                core: core.clone(),
                channel: None,
                last_input: None,
                attach_ready: false,
                fit_ready: None,
                cell: size(px(9.0), px(18.0)),
                scale: 1.0,
                vt_cell: (9, 18),
                told_display: None,
                origin: Point::default(),
                buttons_down: Vec::new(),
                images: HashMap::new(),
                hover: None,
                link_spans: Vec::new(),
                marked: None,
                cursor_at: None,
                thumb: None,
                track: None,
                painted: Vec::new(),
                painted_with: (0, Size::default(), String::new(), 0, false),
            })),
            scale: 1.0,
            body: None,
            rest: None,
            keeps: false,
            corner: [0.0; 2],
            fill: None,
            font_zoom: 1.0,
            tile_zoom: None,

            wheel_needs_focus: false,
            focus: cx.focus_handle(),
            was_focused: false,
            shown_in: Cell::new(0),
            standalone: false,
            typed_at: Cell::new(None),
            redraw_queued: false,
            resting: false,
            scrolled: point(0.0, 0.0),
            search_open: false,
            search_keys: false,
            search_query: String::new(),
            search_input: None,
            pending_search_nav: None,
            restore_clean: false,
            search_task: None,
            attach_deadline,
            _render_hold: None,
            _reader: None,
        };
        view.connect(core, cx);
        view
    }

    /// Attaches to the same terminal on a (new) core connection.
    pub fn reattach(&mut self, core: Arc<Core>, cx: &mut Context<Self>) {
        if matches!(self.ended.as_deref(), Some("exited" | "killed" | "finished")) {
            return;
        }
        self.ended = None;
        self.lost = false;
        self.connect(core, cx);
        cx.notify();
    }

    /// A kept terminal can restart without its core connection changing.
    pub fn reattach_if_needed(&mut self, core: Arc<Core>, cx: &mut Context<Self>) {
        if self.lost || self.ended.is_some() { self.reattach(core, cx); }
    }

    /// Attaches off the UI thread: a terminal on a machine still dialing can
    /// take seconds, and the window must keep drawing meanwhile.
    fn connect(&mut self, core: Arc<Core>, cx: &mut Context<Self>) {
        self._render_hold = None;
        let fit_ready = {
            let mut g = self.grid.borrow_mut();
            let (cols, rows) = (g.vt.cols, g.vt.rows);
            // The core repaints the whole screen (and history) on attach.
            let cell = device_cell(g.cell, g.scale);
            g.vt = Vt::new(cols, rows);
            g.vt.resize(cols, rows, cell.0, cell.1);
            if self.search_open {
                g.vt.start_search(&self.search_query);
            }
            g.vt_cell = cell;
            g.told_display = None;
            g.core = core.clone();
            g.channel = None;
            if g.attach_ready {
                None
            } else {
                let (ready, wait) = async_channel::bounded(1);
                g.fit_ready = Some(ready);
                Some(wait)
            }
        };
        let address = self.address.clone();
        let deadline = cx.background_executor().timer(self.attach_deadline.saturating_duration_since(cx.background_executor().now()));
        // Replacing the task drops an attach still in flight for an older connection.
        self._reader = Some(cx.spawn(async move |this, cx| {
            if let Some(ready) = fit_ready {
                let mut ready = std::pin::pin!(ready.recv());
                let mut deadline = std::pin::pin!(deadline);
                std::future::poll_fn(|cx| {
                    if ready.as_mut().poll(cx).is_ready() || deadline.as_mut().poll(cx).is_ready() {
                        Poll::Ready(())
                    } else {
                        Poll::Pending
                    }
                }).await;
            }
            let Ok((cols, rows, facts)) = this.update(cx, |this, _| {
                let mut g = this.grid.borrow_mut();
                g.ready_to_attach();
                let cell = device_cell(g.cell, g.scale);
                let facts = display_update(&mut g.told_display, &vt::theme(), cell).unwrap();
                (g.vt.cols, g.vt.rows, facts)
            }) else { return };
            let attached = cx.background_executor().spawn(async move { core.attach(&address, cols, rows, facts) }).await;
            let Ok(Some(rx)) = this.update(cx, |this, cx| this.attached(attached, (cols, rows), cx)) else {
                return;
            };
            // Keep the first history paint together; live output gets the shorter budget.
            let mut budget = Duration::from_millis(250);
            while let Ok(first) = rx.recv().await {
                let alive = this.update(cx, |this, cx| this.ingest(output_turn(first, &rx, budget), cx));
                budget = OUTPUT_TIME_PER_TURN;
                if !matches!(alive, Ok(true)) {
                    break;
                }
                if !rx.is_empty() {
                    // A ready receiver does not yield to input and painting.
                    let mut yielded = false;
                    std::future::poll_fn(|cx| {
                        if std::mem::replace(&mut yielded, true) {
                            Poll::Ready(())
                        } else {
                            cx.waker().wake_by_ref();
                            Poll::Pending
                        }
                    }).await;
                }
            }
        }));
    }

    fn attached(
        &mut self,
        attached: anyhow::Result<crate::hc::Attached>,
        attached_size: (u16, u16),
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<Stream>> {
        cx.notify();
        match attached {
            Ok(attached) => {
                self.lost = false;
                let mut g = self.grid.borrow_mut();
                // Replay uses the size requested by attach, not a newer pane layout.
                if (g.vt.cols, g.vt.rows) != attached_size {
                    g.core.detach(attached.channel);
                    let core = g.core.clone();
                    drop(g);
                    self.connect(core, cx);
                    return None;
                }
                g.channel = Some(attached.channel);
                // The theme or cell may have changed while the attach was in flight.
                let cell = device_cell(g.cell, g.scale);
                g.refresh_theme(&vt::theme(), cell);
                drop(g);
                self.restore_clean = is_plain_shell(&attached.terminal);
                if let Some(t) = attached.terminal.get("title").and_then(|t| t.as_str()).filter(|t| !t.is_empty()) {
                    self.set_title(t, cx);
                }
                Some(attached.stream)
            }
            // Gone for good (removed, finished, unknown) versus a connection problem.
            Err(e) if crate::hc::error_kind(&e) == Some("unavailable") || format!("{e:#}").contains("lost the core") || format!("{e:#}").contains("no reply") => {
                self.lost = true;
                None
            }
            // It ended between being listed and being attached: its pane goes,
            // like one whose program exits while shown.
            Err(e) if crate::hc::error_kind(&e) == Some("finished") => {
                self.ended = Some("finished".into());
                cx.emit(TerminalEvent::Ended);
                None
            }
            Err(e) => {
                // A failed lookup or reconnect is not evidence the program exited.
                self.ended = Some(format!("{e:#}"));
                None
            }
        }
    }

    /// Attached tabs follow the window's theme even when they are not drawn.
    pub fn refresh_theme(&self) {
        let mut g = self.grid.borrow_mut();
        let cell = device_cell(g.cell, g.scale);
        g.refresh_theme(&vt::theme(), cell);
    }

    /// Its title as shown (see `shown_title`); news only when that changed.
    fn set_title(&mut self, title: &str, cx: &mut Context<Self>) {
        let shown = shown_title(title);
        if shown != self.title {
            self.title = shown.into_owned();
            cx.emit(TerminalEvent::TitleChanged);
        }
    }

    #[cfg(test)]
    pub(crate) fn dimensions(&self) -> (u16, u16) {
        let grid = self.grid.borrow();
        (grid.vt.cols, grid.vt.rows)
    }

    /// Whether it is laid out as a canvas cell, not to fill a tab's pane.
    #[cfg(test)]
    pub(crate) fn on_canvas_test(&self) -> bool {
        self.body.is_some() || self.rest.is_some() || self.wheel_needs_focus
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// A canvas terminal: draws at `scale` in a pane whose body is `body` world px. `reflow` says
    /// what the grid does with it; it refits at scale 1, so never to the zoom.
    /// `corner` is the frame's inner bottom radii in world px and `fill` its own background,
    /// where it has one (see the fields).
    pub fn set_scale(&mut self, scale: f32, body: Size<Pixels>, reflow: Reflow, corner: [f32; 2], fill: Option<Hsla>, cx: &mut Context<Self>) {
        let (rest, keeps) = match reflow {
            Reflow::Now => (Some(body), false),
            Reflow::Hold => (self.rest.or(Some(body)), false),
            Reflow::Keep(own) => (Some(own), true),
        };
        if self.scale != scale || self.body != Some(body) || self.rest != rest || self.keeps != keeps || self.corner != corner || self.fill != fill {
            (self.scale, self.body, self.rest, self.keeps, self.corner, self.fill) = (scale, Some(body), rest, keeps, corner, fill);
            cx.notify();
        }
    }

    /// Fills whatever it is drawn in, as in a tab; the canvas sets its own layout before it draws it.
    pub fn leave_canvas(&mut self, cx: &mut Context<Self>) {
        (self.scale, self.body, self.rest, self.keeps, self.corner, self.fill) = (1.0, None, None, false, [0.0; 2], None);
        (self.tile_zoom, self.wheel_needs_focus) = (None, false);
        cx.notify();
    }

    /// The text zoom this terminal draws at: the tile view's while tiled, else its own.
    #[cfg(test)]
    pub fn text_zoom(&self) -> f32 {
        self.tile_zoom.unwrap_or(self.font_zoom)
    }

    /// Draws this terminal at the tile view's shared text zoom, or at its own again with None.
    pub fn set_tile_zoom(&mut self, zoom: Option<f32>, cx: &mut Context<Self>) {
        if self.tile_zoom != zoom {
            self.tile_zoom = zoom;
            cx.notify();
        }
    }

    /// Multiplies this terminal's text size by `factor` (clamped 0.5..4), or resets it with None.
    pub fn zoom_text(&mut self, factor: Option<f32>, cx: &mut Context<Self>) {
        self.font_zoom = factor.map_or(1.0, |f| (self.font_zoom * f).clamp(0.5, 4.0));
        cx.notify();
    }

    /// The focused terminal remains the action target while its local find
    /// input owns keyboard focus (notably for search, copy and paste commands).
    pub fn owns_keyboard_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus.is_focused(window) || self.find_field_focused(window, cx)
    }

    pub fn focus_target(&self, cx: &App) -> FocusHandle {
        if self.search_open && self.search_keys
            && let Some(input) = &self.search_input
        {
            return input.read(cx).focus_handle(cx);
        }
        self.focus.clone()
    }

    fn find_field_focused(&self, window: &Window, cx: &App) -> bool {
        self.search_open
            && self.search_input.as_ref().is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    pub fn detach(&self) {
        let g = self.grid.borrow();
        if let Some(ch) = g.channel {
            g.core.detach(ch);
        }
    }

    /// Feeds relayed bytes in; returns false once the stream is over.
    fn ingest(&mut self, batch: impl IntoIterator<Item = Stream>, cx: &mut Context<Self>) -> bool {
        let mut open = true;
        let title = {
            let mut g = self.grid.borrow_mut();
            for item in batch {
                match item {
                    Stream::Data(bytes) => {
                        g.vt.allow_clipboard_write(crate::settings::get().clipboard_write);
                        g.vt.write(&bytes);
                        let [clipboard, primary] = g.vt.take_clipboard();
                        if let Some(text) = clipboard {
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }
                        #[cfg(target_os = "linux")]
                        if let Some(text) = primary {
                            cx.write_to_primary(ClipboardItem::new_string(text));
                        }
                        #[cfg(not(target_os = "linux"))]
                        let _ = primary;
                        if let Some(ch) = g.channel {
                            g.core.credit(ch, bytes.len());
                            // What the core leaves to viewers (e.g. kitty graphics replies).
                            let replies = g.vt.take_replies();
                            g.core.automatic_input(ch, &replies);
                        }
                    }
                    Stream::Closed(why) => {
                        open = false;
                        g.channel = None;
                        self.ended = Some(why.get("reason").and_then(|r| r.as_str()).unwrap_or("ended").to_owned());
                    }
                    Stream::Lost => {
                        g.channel = None;
                        self.lost = true;
                        cx.notify();
                        return false;
                    }
                }
            }
            if std::mem::take(&mut self.restore_clean) {
                // The replay was drawn at a size the shell had not yet adopted, so it can hold a stray
                // prompt-marker row. Drop it and make the shell redraw its prompt with a resize
                // wiggle, never keystrokes. shortcut: assumes the replay fits the first batch.
                g.vt.clear_for_restore();
                if let (Some(ch), (cols, rows)) = (g.channel, (g.vt.cols, g.vt.rows)) && rows > 1 {
                    g.core.resize(ch, cols, rows - 1);
                    g.core.resize(ch, cols, rows);
                }
            }
            g.vt.take_title()
        };
        if let Some(title) = title {
            let title = if title.is_empty() { self.address.clone() } else { title };
            self.set_title(&title, cx);
        }
        if !open {
            cx.emit(TerminalEvent::Ended);
        }
        // GPUI can retain this pane's drawing while other panes paint.
        // Wake it at the sync deadline even if the program sends no more bytes.
        let deadline = self.grid.borrow().vt.render_hold_deadline();
        if self._render_hold.as_ref().map(|(deadline, _)| *deadline) != deadline {
            self._render_hold = deadline.map(|deadline| (deadline, cx.spawn(async move |this, cx| {
                cx.background_executor().timer(deadline.saturating_duration_since(Instant::now())).await;
                let _ = this.update(cx, |this, cx| {
                    if this.on_screen_this_frame() {
                        cx.notify();
                    }
                });
            })));
        }
        // Output in a terminal nobody sees doesn't redraw the window; it's
        // drawn fresh when shown again. Nor does output that changed nothing
        // on screen (an agent spinning its title).
        if self.on_screen_this_frame() && self.grid.borrow_mut().vt.shows_change() {
            self.redraw_soon(cx);
        }
        self.rest_soon(cx);
        open
    }

    /// Gives back memory nothing is using: history out of view is packed, and a terminal off
    /// screen lets go of its drawing. Waits `REST` first, so a burst of output, a scroll or a
    /// quick look elsewhere costs nothing, then works a millisecond at a time between frames.
    /// Asks for no timer when there is nothing to give back.
    pub fn rest_soon(&mut self, cx: &mut Context<Self>) {
        if self.resting || !self.can_rest() { return; }
        self.resting = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            while let Ok(true) = this.update(cx, |this, _| {
                if !this.on_screen_this_frame() {
                    let mut g = this.grid.borrow_mut();
                    if g.vt.holds_drawing() { g.vt.forget_drawing(); }
                    g.painted = Vec::new();
                }
                this.resting = this.grid.borrow_mut().vt.pack_some();
                this.resting
            }) {
                cx.background_executor().timer(Duration::from_millis(8)).await;
            }
        }).detach();
    }

    fn can_rest(&self) -> bool {
        let g = self.grid.borrow();
        g.vt.wants_packing() || (g.vt.holds_drawing() && !self.on_screen_this_frame())
    }

    #[cfg(test)]
    pub(crate) fn ingest_test(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.ingest([Stream::Data(bytes.to_vec())], cx);
    }

    #[cfg(test)]
    pub(crate) fn holds_drawing_test(&self) -> bool { self.grid.borrow().vt.holds_drawing() }

    #[cfg(test)]
    pub(crate) fn first_row_test(&self) -> String {
        self.grid.borrow_mut().vt.frame().rows[0].iter().map(|cell| cell.text.as_str()).collect()
    }

    /// Output is drawn on a shared clock (30 a second, 20 while another app is in front), so panes
    /// printing out of step share window frames, with the spinners' steps too; right after typing,
    /// at once.
    fn redraw_soon(&mut self, cx: &mut Context<Self>) {
        if self.typed_at.get().is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
            if !self.redraw_queued {
                self.redraw_queued = true;
                cx.notify();
            }
            return;
        }
        let me = cx.entity().downgrade();
        let start = OUTPUT_CLOCK.with(|c| {
            let mut c = c.borrow_mut();
            if !c.iter().any(|w| w.entity_id() == me.entity_id()) {
                c.push(me);
            }
            c.len() == 1
        });
        if start {
            cx.spawn(async |_, cx| {
                let frames = if cx.update(|cx| cx.active_window().is_some()) { 3 } else { 2 };
                let tick = gpui_shell::until_tick(cx.background_executor().now(), Duration::from_millis(100) / frames);
                cx.background_executor().timer(tick).await;
                for view in OUTPUT_CLOCK.with(|c| std::mem::take(&mut *c.borrow_mut())) {
                    let _ = view.update(cx, |_, cx| cx.notify());
                }
            })
            .detach();
        }
    }

    /// The window puts this terminal on screen in the frame it's building.
    pub fn mark_shown(&self) {
        self.shown_in.set(FRAME.load(Ordering::Relaxed));
    }

    /// A hidden pane cannot render its focus loss.
    pub fn blur(&mut self) {
        if self.was_focused {
            self.was_focused = false;
            let g = self.grid.borrow();
            if let Some(ch) = g.channel {
                g.core.focus(ch, false);
            }
        }
    }

    /// Sizes a terminal that isn't on screen as its pane would be (`AppWindow::fit_hidden_tabs`).
    pub fn fit(&self, cols: u16, rows: u16, cell: Size<Pixels>, scale: f32) {
        self.grid.borrow_mut().fit(cols, rows, cell, scale);
    }

    pub fn on_screen_this_frame(&self) -> bool {
        self.standalone || self.shown_in.get() == FRAME.load(Ordering::Relaxed)
    }

    fn quote_bytes(&self, text: &str) -> Option<Vec<u8>> {
        let grid = self.grid.borrow();
        (grid.channel.is_some() && grid.vt.mode(crate::vt::BRACKETED_PASTE)).then(|| grid.vt.paste_bytes(text))
    }

    /// An annotation is delivered only to its chosen terminal, even while sync input is on.
    pub(crate) fn paste_own(&self, text: &str) -> bool {
        let Some(bytes) = self.quote_bytes(text) else { return false };
        self.send_own(&bytes)
    }

    /// Paste and submit to this terminal only, even when sync input is on.
    pub(crate) fn submit_line(&self, text: &str) -> bool {
        let mut bytes = self.grid.borrow().vt.paste_bytes(text);
        bytes.push(b'\r');
        self.send_own(&bytes)
    }

    pub(crate) fn press_enter(&self) -> bool {
        self.send_own(b"\r")
    }

    pub(crate) fn annotation_input(&self) -> Option<Instant> {
        let grid = self.grid.borrow();
        if grid.channel.is_none() || !grid.vt.mode(crate::vt::BRACKETED_PASTE) { return None; }
        grid.last_input
    }

    pub(crate) fn screen_text(&self) -> String {
        self.grid.borrow().vt.screen_text()
    }

    fn send_own(&self, bytes: &[u8]) -> bool {
        self.typed_at.set(Some(Instant::now()));
        self.grid.borrow_mut().type_bytes(bytes)
    }

    fn send(&self, bytes: &[u8]) {
        self.send_own(bytes);
        // Sync input: the same bytes go to every other synced terminal (written directly, never re-sent).
        SYNCED.with_borrow(|synced| {
            if bytes.is_empty() || !synced.iter().any(|(a, _)| *a == self.address) { return; }
            for (_, handle) in synced.iter().filter(|(a, _)| *a != self.address) {
                if let Some(grid) = handle.0.upgrade() && let Ok(mut g) = grid.try_borrow_mut() {
                    g.type_bytes(bytes);
                }
            }
        });
    }

    /// This terminal's input side, for `set_synced`.
    pub(crate) fn sync_handle(&self) -> SyncHandle {
        SyncHandle(Rc::downgrade(&self.grid))
    }

    /// Files dropped on the terminal: their paths typed in, quoted, as a paste
    /// (agents read a dropped image that way). A terminal on another machine
    /// gets each file copied there first (`hc put`), and its path there.
    fn dropped(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        if !self.address.contains('/') {
            let paths = stage_temporary_screenshot(&paths).unwrap_or(paths);
            let text = quote_paths(paths.iter().map(|p| p.to_string_lossy().into_owned()));
            let bytes = self.grid.borrow().vt.paste_bytes(&text);
            return self.send(&bytes);
        }
        self.put_there(paths, false, cx);
    }

    /// Copies files to this terminal's machine (`hc put`) and pastes their
    /// paths there; `copies`: the local files were only for sending.
    fn put_there(&self, paths: Vec<std::path::PathBuf>, copies: bool, cx: &mut Context<Self>) {
        let addr = self.address.clone();
        cx.spawn(async move |this, cx| {
            let there = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .iter()
                        .filter_map(|p| {
                            let out = crate::spawn::command(crate::core_bin::path()).args(["put", "--json", &addr]).arg(p).output();
                            if copies {
                                let _ = std::fs::remove_file(p);
                            }
                            let out = out.ok()?;
                            let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
                            v.get("path").and_then(|p| p.as_str()).map(str::to_owned)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            if !there.is_empty() {
                let _ = this.update(cx, |this, _| {
                    let bytes = this.grid.borrow().vt.paste_bytes(&quote_paths(there));
                    this.send(&bytes);
                });
            }
        })
        .detach();
    }

    /// Text as a paste; copied files (Finder, a clipboard manager's image) as
    /// if dropped; an image alone (a screenshot) as Ctrl+V pastes it.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        if let Some(paths) = copied_files(&item) {
            self.dropped(paths, cx);
        } else if let Some(text) = item.text() {
            let bytes = self.grid.borrow().vt.paste_bytes(&text);
            self.send(&bytes);
        } else if item.entries().iter().any(|e| matches!(e, ClipboardEntry::Image(_))) {
            self.paste_image(cx);
        }
    }

    /// Ctrl+V: a remote image, clipboard text on Windows, or the key itself.
    pub fn paste_image(&mut self, cx: &mut Context<Self>) {
        if self.send_image(cx) {
            return;
        }
        let text = if cfg!(windows) { cx.read_from_clipboard().and_then(|c| c.text()) } else { None };
        let bytes = paste_image_fallback(&mut self.grid.borrow_mut().vt, text.as_deref());
        if let Some(bytes) = bytes {
            self.send(&bytes);
        }
    }

    /// An agent on another machine reads that machine's clipboard, so this
    /// one's image goes there as a file, and its path is pasted. A local
    /// program reads the clipboard itself: nothing to do.
    fn send_image(&self, cx: &mut Context<Self>) -> bool {
        if !self.address.contains('/') {
            return false;
        }
        let Some(path) = cx.read_from_clipboard().and_then(|item| image_file(&item)) else { return false };
        self.put_there(vec![path], true, cx);
        true
    }

    /// Copies the selection to the clipboard (and the primary selection on Linux).
    /// Returns whether anything was copied. Does not clear the selection: mouse
    /// copy-on-select uses this and keeps the highlight.
    pub fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.grid.borrow().vt.selection_text(crate::settings::get().terminal_trim_trailing_spaces) else {
            return false;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        #[cfg(target_os = "linux")]
        cx.write_to_primary(ClipboardItem::new_string(text));
        true
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.grid.borrow_mut().vt.select_all();
        cx.notify();
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.grid.borrow_mut().vt.clear_selection();
        cx.notify();
    }

    /// Opens the find bar inside this terminal view. Keeping the input entity
    /// here means its query and selection survive tab switches independently.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reopening = !self.search_open;
        let input = if let Some(input) = self.search_input.clone() {
            input
        } else {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in terminal"));
            cx.subscribe(&input, |this, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    this.search_query = input.read(cx).value().to_string();
                    this.pending_search_nav = None;
                    this.grid.borrow_mut().vt.set_search_needle(&this.search_query);
                    this.ensure_search_task(cx);
                    cx.notify();
                }
                InputEvent::PressEnter { shift, .. } => this.queue_search_navigation(*shift, cx),
                InputEvent::Focus => this.search_keys = true,
                _ => {}
            })
            .detach();
            self.search_input = Some(input.clone());
            input
        };
        // Re-applied on every open, so a theme change while the bar was closed
        // doesn't leave the field with the old colors.
        input.update(cx, |state, _| state.set_editor_style(crate::find::input_style()));

        self.search_open = true;
        self.search_keys = true;
        self.search_query = input.read(cx).value().to_string();
        self.grid.borrow_mut().vt.start_search(&self.search_query);
        self.focus_search_input(window, cx);
        if reopening && !self.search_query.is_empty() {
            if let Some(input) = &self.search_input {
                input.update(cx, |state, cx| state.select_all(window, cx));
            }
        }
        self.ensure_search_task(cx);
        cx.notify();
    }

    fn focus_search_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = &self.search_input {
            input.update(cx, |state, cx| state.focus(window, cx));
        }
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = false;
        self.pending_search_nav = None;
        self.search_task.take();
        self.grid.borrow_mut().vt.clear_search();
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn queue_search_navigation(&mut self, previous: bool, cx: &mut Context<Self>) {
        if !self.search_open || self.search_query.is_empty() {
            return;
        }
        if self.grid.borrow().vt.search_progress().complete {
            self.pending_search_nav = None;
            if self.grid.borrow_mut().vt.search_navigate(previous) {
                cx.notify();
            }
        } else {
            self.pending_search_nav = Some(previous);
            self.ensure_search_task(cx);
        }
    }

    fn ensure_search_task(&mut self, cx: &mut Context<Self>) {
        if !self.search_open || self.search_query.is_empty() || self.search_task.is_some() {
            return;
        }
        self.search_task = Some(cx.spawn(async move |this, cx| loop {
            let delay = this.update(cx, |this, cx| {
                if !this.search_open {
                    return None;
                }
                if !this.on_screen_this_frame() {
                    return Some(Duration::from_millis(250));
                }
                if this.search_query.is_empty() {
                    return Some(Duration::from_millis(200));
                }

                let mut grid = this.grid.borrow_mut();
                let mut changed = grid.vt.progress_search();
                if grid.vt.search_progress().complete
                    && let Some(previous) = this.pending_search_nav.take()
                {
                    changed |= grid.vt.search_navigate(previous);
                }
                let busy = !grid.vt.search_progress().complete || this.pending_search_nav.is_some();
                drop(grid);
                if changed {
                    cx.notify();
                }
                Some(if busy { Duration::from_millis(33) } else { Duration::from_millis(200) })
            }).unwrap_or(None);
            let Some(delay) = delay else { break };
            cx.background_executor().timer(delay).await;
        }));
    }

    fn key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_field_focused(window, cx) && ev.keystroke.key == "escape" {
            self.close_search(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.find_field_focused(window, cx) {
            // The input entity owns text editing and Enter navigation; never
            // leak its keystrokes into the shell running in this terminal.
            return;
        }
        let k = &ev.keystroke;
        // Typing clears a selection, as in Canopy.
        if !k.key.starts_with("shift") && !k.key.starts_with("control") && !k.key.starts_with("alt") {
            self.grid.borrow_mut().vt.clear_selection();
        }
        let bytes = key_bytes(&mut self.grid.borrow_mut().vt, ev);
        if let Some(bytes) = bytes {
            self.send(&bytes);
            cx.stop_propagation();
        }
    }

    fn scroll(&mut self, ev: &ScrollWheelEvent, w: &mut Window, cx: &mut Context<Self>) {
        // On the canvas an unfocused terminal, or any Cmd/Ctrl wheel (zoom), is the canvas's.
        let zoom = if cfg!(target_os = "macos") { ev.modifiers.platform } else { ev.modifiers.control };
        if self.wheel_needs_focus && (zoom || !self.owns_keyboard_focus(w, cx)) {
            return;
        }
        cx.stop_propagation();
        let mut g = self.grid.borrow_mut();
        let steps = scroll_delta_steps(&mut self.scrolled, ev.delta, ev.touch_phase, g.cell, g.vt.cols, g.vt.rows, crate::settings::get().terminal_scroll_speed);
        let n = steps.y.unsigned_abs() as usize;
        if steps.x == 0 && n == 0 {
            return;
        }
        let up = steps.y > 0;
        if g.vt.mouse_tracking() {
            let ((x, y), size) = mouse_at(&g, ev.position);
            let out = scroll_mouse_bytes(&mut g.vt, steps, ev.modifiers, x, y, size);
            if let Some(ch) = g.channel {
                g.core.input(ch, &out);
            }
        } else if n == 0 {
            return;
        } else if g.vt.alt_screen() {
            let key = if up { GHOSTTY_KEY_ARROW_UP } else { GHOSTTY_KEY_ARROW_DOWN };
            let mut out = Vec::new();
            for _ in 0..n {
                out.extend(g.vt.encode_key(key, 0, 0, None, None));
            }
            if let Some(ch) = g.channel {
                g.core.input(ch, &out);
            }
        } else {
            g.vt.scroll_viewport(if up { -(n as isize) } else { n as isize });
        }
        cx.notify();
    }

    pub fn scroll_history(&mut self, target: ScrollTarget, cx: &mut Context<Self>) {
        let mut g = self.grid.borrow_mut();
        let rows = g.vt.rows;

        match target {
            ScrollTarget::Lines(lines) => g.vt.scroll_viewport(lines),
            ScrollTarget::Pages(pages) => g.vt.scroll_viewport(pages_to_lines(pages, rows)),
            ScrollTarget::Top => g.vt.scroll_to_top(),
            ScrollTarget::Bottom => g.vt.scroll_to_bottom(),
        }
        cx.notify();
    }

    /// Sends mouse events for presses the reporting program owns.
    fn mouse(&mut self, action: GhosttyMouseAction, button: Option<MouseButton>, pos: Point<Pixels>, mods: Modifiers) -> bool {
        let mut g = self.grid.borrow_mut();
        if (!g.vt.mouse_tracking() && action != GHOSTTY_MOUSE_ACTION_RELEASE)
            || !track_mouse_button(&mut g.buttons_down, action, button)
        {
            return false;
        }
        let b = button.map(|b| match b {
            MouseButton::Left => GHOSTTY_MOUSE_BUTTON_LEFT,
            MouseButton::Right => GHOSTTY_MOUSE_BUTTON_RIGHT,
            MouseButton::Middle => GHOSTTY_MOUSE_BUTTON_MIDDLE,
            _ => GHOSTTY_MOUSE_BUTTON_UNKNOWN,
        });
        let ((x, y), size) = mouse_at(&g, pos);
        let any = !g.buttons_down.is_empty();
        let bytes = g.vt.encode_mouse(action, b, mouse_mods(mods), x, y, size, any);
        if let Some(ch) = g.channel {
            g.core.input(ch, &bytes);
        }
        true
    }

    /// The pointer is over the pane: pressing or letting go of the link key redraws it.
    pub fn hovered(&self) -> bool {
        self.grid.borrow().hover.is_some()
    }

    /// The link at a window position, and where it shows.
    fn link_at(&self, pos: Point<Pixels>) -> Option<(LinkTarget, vt::Spans)> {
        let g = self.grid.borrow();
        let (x, y) = local(&g, pos);
        let (col, row) = cell_at((x, y), g.cell);
        let mut target = None;
        let hit = g.vt.link_at(col, row, |text, at, joined| {
            // In lines joined back together only a file that exists proves the join right.
            if let Some(range) = links::find(text, at)
                && let Some(link) = links::resolve(&text[range.clone()], self.cwd.as_deref())
                && (!joined || matches!(link, links::Target::File(_)))
            {
                target = Some(LinkTarget::External(link));
                return Some(range);
            }
            if joined {
                return None;
            }
            let range = links::word(text, at)?;
            let address = crate::mods::terminal_address(&text[range.clone()], &self.address)?;
            target = Some(LinkTarget::Terminal(address));
            Some(range)
        })?;
        // OSC 8 links bypass text detection.
        let target = target.or_else(|| links::resolve(&hit.target, self.cwd.as_deref()).map(LinkTarget::External))?;
        Some((target, hit.spans))
    }

    /// A terminal that owns a text drag keeps it across pane boundaries.
    pub(crate) fn is_selecting(&self) -> bool {
        self.selecting
    }

    fn start_selection(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        self.selecting = true;
        self.selection_pointer = pos;
        self.select(Select::Press, pos, cx);
        self.selection_scroll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let keep = this.update(cx, |this, cx| {
                    if !this.selecting { return false; }
                    if !this.on_screen_this_frame() {
                        this.finish_selection(None, cx);
                        return false;
                    }
                    let mut g = this.grid.borrow_mut();
                    let y = f32::from(this.selection_pointer.y - g.origin.y);
                    let lines = selection_scroll_lines(y, f32::from(g.cell.height), g.vt.rows);
                    if lines != 0 {
                        g.vt.scroll_viewport(lines);
                        drop(g);
                        this.select(Select::Drag, this.selection_pointer, cx);
                    }
                    true
                }).unwrap_or(false);
                if !keep { break; }
            }
        }));
    }

    fn finish_selection(&mut self, pos: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.selecting = false;
        let mut g = self.grid.borrow_mut();
        g.buttons_down.retain(|b| *b != MouseButton::Left);
        if let Some(pos) = pos {
            drop(g);
            self.select(Select::Release, pos, cx);
        } else {
            g.vt.clear_selection();
            cx.notify();
        }
    }

    /// Selecting with the mouse (when the program doesn't take it).
    fn select(&mut self, step: Select, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let mut g = self.grid.borrow_mut();
        let (x, y) = local(&g, pos);
        let (cw, ch) = (f32::from(g.cell.width), f32::from(g.cell.height));
        let (col, row) = ((x / cw) as u16, (y / ch) as u16);
        let height = ch * g.vt.rows as f32;
        g.vt.select(step, col, row, x, y, cw, height);
        drop(g);
        if matches!(step, Select::Release) && crate::settings::get().terminal_copy_on_select {
            self.copy(cx);
        }
        cx.notify();
    }
}

#[derive(Debug, PartialEq)]
pub enum ScrollTarget {
    Lines(isize),
    Pages(f64),
    Top,
    Bottom,
}

pub fn scroll_target(args: &Value) -> Result<ScrollTarget, String> {
    let given: Vec<&str> = ["lines", "pages", "to"].into_iter().filter(|key| is_given(args, key)).collect();
    match given.as_slice() {
        [] => Err("terminal.scroll needs one of lines, pages, to".into()),
        ["lines"] => whole_lines_arg(args).map(ScrollTarget::Lines),
        ["pages"] => pages_arg(args).map(ScrollTarget::Pages),
        ["to"] => edge_arg(args),
        _ => Err(format!("terminal.scroll takes one of lines, pages, to, not {}", given.join(" and "))),
    }
}

fn is_given(args: &Value, key: &str) -> bool {
    args.get(key).is_some_and(|value| !value.is_null())
}

fn whole_lines_arg(args: &Value) -> Result<isize, String> {
    let value = &args["lines"];
    value.as_i64().and_then(|lines| isize::try_from(lines).ok()).ok_or_else(|| format!("terminal.scroll lines is not a whole number: {value}"))
}

fn pages_arg(args: &Value) -> Result<f64, String> {
    let value = &args["pages"];
    value.as_f64().filter(|pages| pages.is_finite()).ok_or_else(|| format!("terminal.scroll pages is not a finite number: {value}"))
}

fn edge_arg(args: &Value) -> Result<ScrollTarget, String> {
    let value = &args["to"];
    match value.as_str() {
        Some("top") => Ok(ScrollTarget::Top),
        Some("bottom") => Ok(ScrollTarget::Bottom),
        _ => Err(format!("terminal.scroll to is \"top\" or \"bottom\", not {value}")),
    }
}

fn pages_to_lines(pages: f64, rows: u16) -> isize {
    (pages * f64::from(rows)).round() as isize
}

fn local_selection(modifier: crate::settings::SelectModifier, keys: Modifiers) -> bool {
    use crate::settings::SelectModifier::*;
    match modifier {
        Shift => keys.shift,
        Alt => keys.alt,
        None => true,
    }
}

fn selection_scroll_lines(y: f32, cell_height: f32, rows: u16) -> isize {
    let height = cell_height * rows as f32;
    let outside = if y < 0.0 { y } else if y >= height { y - height + 1.0 } else { return 0 };
    (outside / cell_height).abs().ceil().clamp(1.0, 5.0) as isize * if outside < 0.0 { -1 } else { 1 }
}

/// A scroll thumb's top and length in px inside a `track` px lane: the
/// scrollable area is `total` rows, the `len`-row viewport sits `offset` rows
/// from its top. None when nothing scrolls; `min` keeps a huge scrollback
/// grabbable. The proportions are Canopy's scrollbar's.
fn scrollbar_thumb(total: u64, offset: u64, len: u64, track: f32, min: f32) -> Option<(f32, f32)> {
    if total <= len || len == 0 || track <= 0.0 {
        return None;
    }
    let thumb = (track * len as f32 / total as f32).clamp(min.min(track), track);
    let travel = track - thumb;
    let top = if travel <= 0.0 { 0.0 } else { offset.min(total - len) as f32 / (total - len) as f32 * travel };
    Some((top, thumb))
}

// Use existing padding when possible, otherwise overlay the last few pixels.
// Scrollback appearing must not resize the terminal or reflow its output.
fn scrollbar_lane(bounds: Bounds<Pixels>, origin: Point<Pixels>, text_width: Pixels, height: Pixels) -> Bounds<Pixels> {
    let edge = bounds.origin.x + bounds.size.width;
    let left = (origin.x + text_width).min(edge - px(8.0)).max(bounds.origin.x);
    Bounds::new(point(left, origin.y), size(edge - left, height))
}

fn scrollbar_grab_at(top: f32, len: f32, y: f32) -> f32 {
    if y >= top && y < top + len { y - top } else { len / 2.0 }
}

/// The scroll position a thumb dragged to `top` px lands on, as a row offset
/// from the scrollback's top (`Vt::scroll_to_row`'s).
fn scrollbar_row_at(total: u64, len: u64, track: f32, min: f32, top: f32) -> usize {
    let Some((_, thumb)) = scrollbar_thumb(total, 0, len, track, min) else { return 0 };
    let travel = track - thumb;
    if travel <= 0.0 {
        return 0;
    }
    (top.clamp(0.0, travel) / travel * (total - len) as f32).round() as usize
}

/// A title as it's shown: an agent's spinner in front of it (`\u{2733} Fix the
/// tests`, braille dots) is no part of it, nor braille dots after a short
/// prefix (`\u{03c0} \u{2839} task`). Canopy draws its own, and a title that
/// spins would redraw every mod that shows titles, 10 times a second.
pub(crate) fn shown_title(title: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    // Frames agents spin, not status icons (\u{2713} build stays): braille dots,
    // Claude Code's stars and its half circles.
    let spinner = |c: char| {
        matches!(c, '\u{2800}'..='\u{28ff}' | '\u{00b7}' | '\u{2722}' | '\u{2733}' | '\u{2736}' | '\u{273b}' | '\u{273d}' | '\u{25d0}'..='\u{25d3}')
    };
    let rest = title.trim_start_matches(|c: char| spinner(c) || c.is_whitespace());
    let led = title.len() - rest.len();
    if !rest.is_empty() && title[..led].chars().any(spinner) && title[..led].ends_with(char::is_whitespace) {
        return Cow::Borrowed(rest);
    }
    let braille = |w: &str| !w.is_empty() && w.chars().all(|c| matches!(c, '\u{2800}'..='\u{28ff}'));
    let mut words = title.splitn(3, ' ');
    match (words.next(), words.next()) {
        (Some(prefix), Some(frame)) if !prefix.is_empty() && prefix.chars().count() <= 3 && !braille(prefix) && braille(frame) => {
            match words.next().map(str::trim_start).filter(|r| !r.is_empty()) {
                Some(rest) => Cow::Owned(format!("{prefix} {rest}")),
                None => Cow::Borrowed(prefix),
            }
        }
        _ => Cow::Borrowed(title),
    }
}

/// Paths as a shell reads them, space-separated with a trailing space: bare
/// when plain, else single-quoted (`'` escaped as the shell wants it).
pub(crate) fn quote_paths(paths: impl IntoIterator<Item = String>) -> String {
    let quote = |p: String| {
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+=,:@%~".contains(c)) {
            return p;
        }
        if cfg!(windows) { format!("'{}'", p.replace('\'', "''")) } else { format!("'{}'", p.replace('\'', "'\\''")) }
    };
    let mut out: String = paths.into_iter().map(quote).collect::<Vec<_>>().join(" ");
    out.push(' ');
    out
}

/// A live macOS screenshot thumbnail, dropped before it saved.
///
/// macOS writes such an image into a private `NSIRD_*` directory under
/// `TemporaryItems` and grants read access to it only to the app that received
/// the drop, and only until the thumbnail saves.
fn is_temporary_screenshot(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    path.ancestors().skip(1).any(|directory| {
        directory
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("NSIRD_"))
            && directory
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "TemporaryItems")
    })
}

/// Whether these bytes are an image the pane can open.
fn is_image_bytes(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(&[0xff, 0xd8, 0xff])
}

/// Copies a live screenshot thumbnail somewhere a pane can read, and pastes
/// that path instead.
///
/// macOS gives read access to the thumbnail's temporary file only to the app
/// that received the drop; a pane's processes are children of the Canopy
/// daemon, not of this app, so they cannot open it, and the file is gone
/// within seconds. This app can read it now, so it copies the bytes into the
/// temp directory and the pane gets a path that stays readable.
fn stage_temporary_screenshot(paths: &[PathBuf]) -> Option<Vec<PathBuf>> {
    let [path] = paths else {
        return None;
    };
    if !is_temporary_screenshot(path) {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if !is_image_bytes(&bytes) {
        return None;
    }
    let directory = std::env::temp_dir().join("herdr-drops");
    std::fs::create_dir_all(&directory).ok()?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    let name = path.file_name()?.to_str()?;
    let staged = directory.join(format!("{stamp}-{name}"));
    std::fs::write(&staged, &bytes).ok()?;
    Some(vec![staged])
}

/// Files on the clipboard: their text is only the bare path, which an agent
/// reads as words, not as an image to attach.
pub(crate) fn copied_files(item: &ClipboardItem) -> Option<Vec<std::path::PathBuf>> {
    item.entries().iter().find_map(|e| match e {
        ClipboardEntry::ExternalPaths(p) if !p.paths().is_empty() => Some(p.paths().to_vec()),
        _ => None,
    })
}

/// The clipboard's image saved to a file of its own, for its path to be pasted.
fn image_file(item: &ClipboardItem) -> Option<std::path::PathBuf> {
    let image = item.entries().iter().find_map(|e| match e {
        ClipboardEntry::Image(i) => Some(i),
        _ => None,
    })?;
    save_image(image)
}

/// A pasted image as a file of its own, in the temporary folder.
pub(crate) fn save_image(image: &gpui::Image) -> Option<std::path::PathBuf> { save_image_in(image, &std::env::temp_dir()) }

/// [`save_image`] in a folder of the caller's.
pub(crate) fn save_image_in(image: &gpui::Image, dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let (format, bytes) = paste_image_bytes(image.format, &image.bytes)?;
    let ext = match format {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Gif => "gif",
        ImageFormat::Webp => "webp",
        ImageFormat::Svg => "svg",
        _ => "png",
    };
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    let path = dir.join(format!("herdr-paste-{stamp}.{ext}"));
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

fn paste_image_bytes(format: ImageFormat, bytes: &[u8]) -> Option<(ImageFormat, std::borrow::Cow<'_, [u8]>)> {
    let source = match format {
        ImageFormat::Tiff => image::ImageFormat::Tiff,
        ImageFormat::Bmp => image::ImageFormat::Bmp,
        _ => return Some((format, std::borrow::Cow::Borrowed(bytes))),
    };
    let image = image::load_from_memory_with_format(bytes, source).ok()?;
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some((ImageFormat::Png, std::borrow::Cow::Owned(png.into_inner())))
}

fn mouse_mods(m: Modifiers) -> GhosttyMods {
    let mut mods = 0;
    if m.shift {
        mods |= GHOSTTY_MODS_SHIFT as GhosttyMods;
    }
    if m.alt {
        mods |= GHOSTTY_MODS_ALT as GhosttyMods;
    }
    if m.control {
        mods |= GHOSTTY_MODS_CTRL as GhosttyMods;
    }
    mods
}

fn link_mods(m: &Modifiers) -> bool {
    let key = if cfg!(target_os = "macos") { m.platform && !m.control } else { m.control && !m.platform };
    key && !m.alt && !m.shift
}

/// The grid cell under a pane-local pixel position, given the cell as drawn (already scaled).
fn cell_at((x, y): (f32, f32), cell: Size<Pixels>) -> (u16, u16) {
    ((x / f32::from(cell.width)) as u16, (y / f32::from(cell.height)) as u16)
}

fn local(g: &Grid, p: Point<Pixels>) -> (f32, f32) {
    (f32::from(p.x - g.origin.x).max(0.0), f32::from(p.y - g.origin.y).max(0.0))
}

fn scroll_delta_steps(scrolled: &mut Point<f32>, delta: ScrollDelta, phase: TouchPhase, cell: Size<Pixels>, cols: u16, rows: u16, speed: f32) -> Point<i32> {
    let lines = match delta {
        // As in Ghostty, a sideways notch moves one column; a vertical one, three lines.
        ScrollDelta::Lines(p) if cfg!(target_os = "macos") => {
            if speed == 1.0 {
                return point(macos_wheel_steps(p.x) / 3, macos_wheel_steps(p.y));
            }
            let y = if p.y == 0.0 { 0.0 } else { p.y.signum() * p.y.abs().max(1.0) * 3.0 * speed };
            return point(macos_wheel_steps(p.x) / 3, scroll_steps(&mut scrolled.y, phase, y, rows as f32));
        },
        ScrollDelta::Lines(p) => p,
        ScrollDelta::Pixels(p) => point(p.x / cell.width, p.y / cell.height),
    };
    point(scroll_steps(&mut scrolled.x, phase, lines.x, cols as f32), scroll_steps(&mut scrolled.y, phase, lines.y * speed, rows as f32))
}

fn scroll_mouse_bytes(vt: &mut Vt, steps: Point<i32>, mods: Modifiers, x: f32, y: f32, size: (u32, u32, f32, f32)) -> Vec<u8> {
    let mut out = Vec::new();
    for (steps, positive, negative) in [
        (steps.y, GHOSTTY_MOUSE_BUTTON_FOUR, GHOSTTY_MOUSE_BUTTON_FIVE),
        (steps.x, GHOSTTY_MOUSE_BUTTON_SIX, GHOSTTY_MOUSE_BUTTON_SEVEN),
    ] {
        let button = if steps > 0 { positive } else { negative };
        for _ in 0..steps.unsigned_abs() {
            out.extend(vt.encode_mouse(GHOSTTY_MOUSE_ACTION_PRESS, Some(button), mouse_mods(mods), x, y, size, false));
        }
    }
    out
}

/// Whole lines to scroll for one scroll event. A touchpad sends many small
/// moves: they add up to a line before one scrolls (as in Zed), and each
/// gesture starts from nothing. Kept under a screen, so turning back is quick.
fn scroll_steps(scrolled: &mut f32, phase: TouchPhase, lines: f32, rows: f32) -> i32 {
    match phase {
        TouchPhase::Started => {
            *scrolled = 0.0;
            0
        }
        TouchPhase::Moved => {
            let before = scrolled.trunc() as i32;
            *scrolled += lines;
            let after = scrolled.trunc() as i32;
            *scrolled %= rows.max(1.0);
            after - before
        }
        _ => 0,
    }
}

/// Lines for a macOS mouse wheel event, as Ghostty scrolls them. macOS reports
/// wheel ticks, a slow notch as a fraction of one (often 0.1), so an event counts
/// as at least one tick, times Ghostty's default wheel multiplier of 3, with the
/// fraction dropped.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn macos_wheel_steps(ticks: f32) -> i32 {
    if ticks == 0.0 {
        return 0;
    }
    (ticks.signum() * ticks.abs().max(1.0) * 3.0).trunc() as i32
}

/// A pointer position and the grid for mouse reports, in device pixels
/// (SGR-pixels mode reports pixels, as in Ghostty).
fn mouse_at(g: &Grid, p: Point<Pixels>) -> ((f32, f32), (u32, u32, f32, f32)) {
    let ((x, y), s) = (local(g, p), g.scale);
    ((x * s, y * s), (g.vt.cols as u32, g.vt.rows as u32, f32::from(g.cell.width) * s, f32::from(g.cell.height) * s))
}

/// An icon's glyph in the bundled symbols font, with its outline's bounds in
/// font units (y up).
struct IconGlyph {
    id: u32,
    units_per_em: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

/// Read from the font file itself, not through text shaping: shaping may
/// take the character from another installed font (old Nerd Fonts put a
/// squirrel where the markdown icon is now).
fn icon_glyph(c: char) -> Option<IconGlyph> {
    thread_local! {
        static FACE: Option<ttf_parser::Face<'static>> = ttf_parser::Face::parse(crate::settings::SYMBOLS_FONT_FILE, 0).ok();
    }
    FACE.with(|face| {
        let face = face.as_ref()?;
        let id = face.glyph_index(c)?;
        let b = face.glyph_bounding_box(id)?;
        Some(IconGlyph { id: id.0 as u32, units_per_em: face.units_per_em() as f32, x0: b.x_min as f32, y0: b.y_min as f32, x1: b.x_max as f32, y1: b.y_max as f32 })
    })
}

/// A Nerd Font icon (Unicode private use areas).
fn is_icon(text: &str) -> bool {
    let mut chars = text.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0x10FFFD))
}

/// Keep the configured font’s icon proportions; only fit bundled fallback glyphs.
fn fallback_icon(text: &str, font: &Font, ts: &gpui::TextSystem) -> Option<IconGlyph> {
    let c = text.chars().next().filter(|_| is_icon(text))?;
    let id = ts.resolve_font(font);
    if ts.advance(id, px(font_px()), c).is_ok() {
        return None;
    }
    icon_glyph(c)
}

fn paste_image_fallback(vt: &mut vt::Vt, text: Option<&str>) -> Option<Vec<u8>> {
    // Windows console programs expect the terminal to paste clipboard text.
    if cfg!(windows) && let Some(text) = text {
        return Some(vt.paste_bytes(text));
    }
    let keystroke = Keystroke::parse("ctrl-v").ok()?;
    key_bytes(vt, &KeyDownEvent { keystroke, is_held: false, prefer_character_input: false })
}

/// What a key press sends to the program: the key described to libghostty,
/// which encodes it once, in the mode the program asked for (as Ghostty does).
fn key_bytes(vt: &mut vt::Vt, ev: &KeyDownEvent) -> Option<Vec<u8>> {
    // GPUI sets this preference on replayed shortcut prefixes too; only
    // Windows' native composition previews defer to the text input handler.
    #[cfg(windows)]
    if ev.prefer_character_input && gpui_windows::is_native_character_input(ev) {
        return None;
    }
    let k = &ev.keystroke;
    let m = k.modifiers;
    // libghostty leaves these aliases to fixterms, but GPUI drops their
    // control text. Legacy needs explicit aliases; negotiated modes keep the chord.
    if !vt.win32.on && vt.kitty_keyboard_flags() == 0 && m.control && !m.alt && !m.platform && !m.function {
        let alias = match k.key.as_str() {
            "[" if !m.shift => Some((GHOSTTY_KEY_BRACKET_LEFT, GHOSTTY_KEY_ESCAPE)),
            "i" if !m.shift => Some((GHOSTTY_KEY_I, GHOSTTY_KEY_TAB)),
            "m" if !m.shift => Some((GHOSTTY_KEY_M, GHOSTTY_KEY_ENTER)),
            _ => None,
        };
        if let Some((key, alias)) = alias {
            let legacy = vt.encode_key(alias, 0, 0, None, None);
            return Some(control_alias_bytes(vt, key, &k.key, false, legacy));
        }
        if matches!(k.key.as_str(), "-" | "_") {
            let shifted = m.shift || k.key == "_";
            let text = if shifted { "_" } else { "-" };
            return Some(control_alias_bytes(vt, GHOSTTY_KEY_MINUS, text, shifted, vec![0x1f]));
        }
    }
    if vt.win32.on && vt.kitty_keyboard_flags() == 0 {
        if k.key == "enter" && (m.shift || m.control || m.alt) {
            return Some(crate::win32_keys::enter(m.shift, m.control, m.alt));
        }
        // ConPTY combines a bare Escape with the next key as an Alt chord.
        if k.key == "escape" {
            return Some(crate::win32_keys::escape(m.shift, m.control, m.alt));
        }
    }
    let Some((key, shifted, unshifted)) = map_key(&k.key) else {
        return k.key_char.as_ref().map(|text| text.as_bytes().to_vec());
    };
    let mut mods: GhosttyMods = 0;
    if m.shift || shifted {
        mods |= GHOSTTY_MODS_SHIFT as GhosttyMods;
    }
    if m.control {
        mods |= GHOSTTY_MODS_CTRL as GhosttyMods;
    }
    if m.alt {
        mods |= GHOSTTY_MODS_ALT as GhosttyMods;
        #[cfg(target_os = "macos")]
        if k.option_side == Some(gpui::OptionSide::Right)
            || (k.option_side == Some(gpui::OptionSide::Both) && gpui_macos::option_as_alt() == gpui_macos::OptionAsAlt::Right)
        {
            mods |= GHOSTTY_MODS_ALT_SIDE as GhosttyMods;
        }
    }
    if m.platform {
        mods |= GHOSTTY_MODS_SUPER as GhosttyMods;
    }
    let text = match k.key.as_str() {
        "space" => Some(" ".to_owned()),
        _ => k.key_char.clone(),
    };
    // macOS translates Option into text unless it is configured as Alt.
    // That text can be ASCII too (Slovenian Shift-Option-2 -> "@").
    // Other platforms keep Alt shortcuts unless they produced non-ASCII text.
    let mut consumed = mods & GHOSTTY_MODS_SHIFT as GhosttyMods;
    let option_as_alt = {
        #[cfg(target_os = "macos")]
        { gpui_macos::option_as_alt().uses_alt(k.option_side) }
        #[cfg(not(target_os = "macos"))]
        { false }
    };
    if m.alt && !option_as_alt && text.as_deref().is_some_and(|t| !t.is_empty() && (cfg!(target_os = "macos") || !t.is_ascii())) {
        consumed |= GHOSTTY_MODS_ALT as GhosttyMods;
    }
    Some(vt.encode_key(key, mods, consumed, text.as_deref(), unshifted))
}

fn control_alias_bytes(vt: &mut vt::Vt, key: GhosttyKey, text: &str, shifted: bool, legacy: Vec<u8>) -> Vec<u8> {
    // libghostty has no mode-2 getter. Probe with printable base text so its
    // encoder can preserve the chord when modifyOtherKeys requests CSI 27.
    let mods = GHOSTTY_MODS_CTRL as GhosttyMods | if shifted { GHOSTTY_MODS_SHIFT as GhosttyMods } else { 0 };
    let encoded = vt.encode_key(key, mods, 0, Some(text), text.chars().next());
    if encoded.starts_with(b"\x1b[27;") { encoded } else { legacy }
}

fn map_key(key: &str) -> Option<(GhosttyKey, bool, Option<char>)> {
    let named = match key {
        "enter" => GHOSTTY_KEY_ENTER,
        "tab" => GHOSTTY_KEY_TAB,
        "escape" => GHOSTTY_KEY_ESCAPE,
        "backspace" => GHOSTTY_KEY_BACKSPACE,
        "space" => return Some((GHOSTTY_KEY_SPACE, false, Some(' '))),
        "delete" => GHOSTTY_KEY_DELETE,
        "insert" => GHOSTTY_KEY_INSERT,
        "home" => GHOSTTY_KEY_HOME,
        "end" => GHOSTTY_KEY_END,
        "pageup" => GHOSTTY_KEY_PAGE_UP,
        "pagedown" => GHOSTTY_KEY_PAGE_DOWN,
        "up" => GHOSTTY_KEY_ARROW_UP,
        "down" => GHOSTTY_KEY_ARROW_DOWN,
        "left" => GHOSTTY_KEY_ARROW_LEFT,
        "right" => GHOSTTY_KEY_ARROW_RIGHT,
        _ => GHOSTTY_KEY_UNIDENTIFIED,
    };
    if named != GHOSTTY_KEY_UNIDENTIFIED {
        return Some((named, false, None));
    }
    // C enums are int on Linux and unsigned on macOS, so offsets take the constants' own type.
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok())
        && (1..=12).contains(&n)
    {
        return Some((GHOSTTY_KEY_F1 + (n - 1) as GhosttyKey, false, None));
    }
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    const SHIFTED: &[(char, char)] = &[
        ('~', '`'), ('!', '1'), ('@', '2'), ('#', '3'), ('$', '4'), ('%', '5'), ('^', '6'), ('&', '7'),
        ('*', '8'), ('(', '9'), (')', '0'), ('_', '-'), ('+', '='), ('{', '['), ('}', ']'), ('|', '\\'),
        (':', ';'), ('"', '\''), ('<', ','), ('>', '.'), ('?', '/'),
    ];
    let (base, shifted) = match SHIFTED.iter().find(|(s, _)| *s == c) {
        Some((_, b)) => (*b, true),
        None => (c, false),
    };
    let code = match base {
        'a'..='z' => GHOSTTY_KEY_A + (base as u8 - b'a') as GhosttyKey,
        '0'..='9' => GHOSTTY_KEY_DIGIT_0 + (base as u8 - b'0') as GhosttyKey,
        '`' => GHOSTTY_KEY_BACKQUOTE,
        '\\' => GHOSTTY_KEY_BACKSLASH,
        '[' => GHOSTTY_KEY_BRACKET_LEFT,
        ']' => GHOSTTY_KEY_BRACKET_RIGHT,
        ',' => GHOSTTY_KEY_COMMA,
        '=' => GHOSTTY_KEY_EQUAL,
        '-' => GHOSTTY_KEY_MINUS,
        '.' => GHOSTTY_KEY_PERIOD,
        '\'' => GHOSTTY_KEY_QUOTE,
        ';' => GHOSTTY_KEY_SEMICOLON,
        '/' => GHOSTTY_KEY_SLASH,
        _ => GHOSTTY_KEY_UNIDENTIFIED,
    };
    Some((code, shifted, Some(base)))
}

fn ligature_features(enabled: bool) -> FontFeatures {
    static FEATURES: std::sync::LazyLock<[FontFeatures; 2]> = std::sync::LazyLock::new(|| {
        [0, 1].map(|value| FontFeatures(Arc::new(vec![("calt".into(), value), ("liga".into(), value), ("dlig".into(), 0)])))
    });
    FEATURES[usize::from(enabled)].clone()
}

fn cell_font(bold: bool, italic: bool) -> Font {
    let mut f = font(crate::settings::terminal_font());
    f.features = ligature_features(false);
    f.weight = if bold { FontWeight::BOLD } else { FontWeight::MEDIUM };
    f.style = if italic { FontStyle::Italic } else { FontStyle::Normal };
    f
}

// JetBrains Mono joins punctuation, so ordinary ASCII output can keep using
// the ligatures-off font even when the setting is enabled.
fn needs_ligatures(text: &str, font: &Font) -> bool {
    font.family.as_ref() != crate::settings::DEFAULT_FONT
        || !text.is_ascii()
        || text.as_bytes().windows(2).any(|pair| pair[0].is_ascii_punctuation() && pair[1].is_ascii_punctuation())
}

#[derive(Clone, Copy, Debug)]
struct CellMetrics {
    size: Size<Pixels>,
    /// How far every glyph moves right in its cell, as Ghostty's `renderGlyph` (`glyph_x`).
    glyph_x: Pixels,
    baseline: Pixels,
    underline: Pixels,
    underline_thickness: Pixels,
    strike: Pixels,
    strike_thickness: Pixels,
}

fn cell_metrics(window: &Window) -> CellMetrics {
    let ts = window.text_system();
    let id = ts.resolve_font(&cell_font(false, false));
    let (fs, scale) = (font_px(), window.scale_factor());
    // Asked for on every frame; changes with the font, size, scale or line height.
    // A few are kept: canvas terminals alternate zoom 1 (their PTY size) with the shown zoom.
    thread_local!(static LAST: RefCell<Vec<((FontId, u32, u32, u32), CellMetrics)>> = const { RefCell::new(Vec::new()) });
    let line_height = crate::settings::get().terminal_line_height;
    let key = (id, fs.to_bits(), scale.to_bits(), line_height.to_bits());
    if let Some((_, metrics)) = LAST.with_borrow(|last| last.iter().find(|(k, _)| *k == key).copied()) {
        return metrics;
    }
    let metrics = font_cell_metrics(ts, id, fs, scale, line_height);
    LAST.with_borrow_mut(|last| {
        last.truncate(3);
        last.insert(0, (key, metrics));
    });
    metrics
}

fn font_cell_metrics(ts: &WindowTextSystem, id: FontId, fs: f32, scale: f32, line_height: f32) -> CellMetrics {
    // FreeType uses integer y_ppem for metrics; CoreText uses the requested size.
    let em = if cfg!(target_os = "macos") { fs * scale } else { (fs * scale).round().max(1.0) };
    let metrics = ts.font_metrics(id);
    let unit = em / metrics.units_per_em.max(1) as f32;
    let hhea_data = ts.font_table(id, *b"hhea");
    let os2_data = ts.font_table(id, *b"OS/2");
    let post_data = ts.font_table(id, *b"post");
    let hhea = hhea_data.as_deref().and_then(ttf_parser::hhea::Table::parse);
    let os2 = os2_data.as_deref().and_then(ttf_parser::os2::Table::parse);
    let post = post_data.as_deref().and_then(ttf_parser::post::Table::parse);
    // Match Ghostty's hhea / USE_TYPO_METRICS / typo / Windows fallback order.
    let (ascent, descent, gap) = if let Some(hhea) = hhea {
        if let Some(os2) = os2 {
            if os2.use_typographic_metrics() {
                (os2.typographic_ascender() as f32, os2.typographic_descender() as f32, os2.typographic_line_gap() as f32)
            } else if hhea.ascender != 0 || hhea.descender != 0 {
                (hhea.ascender as f32, hhea.descender as f32, hhea.line_gap as f32)
            } else if os2.typographic_ascender() != 0 || os2.typographic_descender() != 0 {
                (os2.typographic_ascender() as f32, os2.typographic_descender() as f32, os2.typographic_line_gap() as f32)
            } else {
                (os2.windows_ascender() as f32, -(os2.windows_descender() as f32), 0.0)
            }
        } else {
            (hhea.ascender as f32, hhea.descender as f32, hhea.line_gap as f32)
        }
    } else {
        (metrics.ascent, metrics.descent, metrics.line_gap)
    };
    let face_height = (ascent - descent + gap) * unit;
    let height = face_height.round().max(1.0);
    let baseline_bottom = (gap * unit / 2.0 - descent * unit - (height - face_height) / 2.0).round();
    let baseline = height - baseline_bottom;
    let face_baseline = gap * unit / 2.0 - descent * unit;
    let (height, top) = adjusted_cell_height(height, face_height, baseline_bottom - face_baseline, line_height);
    let baseline = baseline + top;
    let measured_height = |ch| ts.typographic_bounds(id, px(metrics.units_per_em as f32), ch).ok()
        .map(|b| f32::from(b.size.height)).filter(|h| *h > 0.0);
    let ex = os2.and_then(|o| o.x_height()).filter(|h| *h > 0).map(|h| h as f32)
        .or_else(|| measured_height('x')).unwrap_or_else(|| {
            let cap = os2.and_then(|o| o.capital_height()).filter(|h| *h > 0).map(|h| h as f32)
                .or_else(|| measured_height('H')).unwrap_or(ascent * 0.75);
            cap * 0.75
        });
    let ul = post.map(|p| p.underline_metrics);
    let st = os2.map(|o| o.strikeout_metrics());
    let ul_thick = ul.filter(|m| m.thickness > 0).map_or(ex * unit * 0.15, |m| m.thickness as f32 * unit);
    let st_thick = st.filter(|m| m.thickness > 0).map_or(ul_thick, |m| m.thickness as f32 * unit);
    let ul_pos = ul.filter(|m| m.thickness != 0 || m.position != 0).map_or(-ul_thick, |m| m.position as f32 * unit);
    let st_pos = st.filter(|m| m.thickness != 0 || m.position != 0).map_or((ex * unit + st_thick) * 0.5, |m| m.position as f32 * unit);
    let face_width = (' '..='~').filter_map(|c| ts.advance(id, px(fs * scale), c).ok())
        .map(|s| f32::from(s.width)).reduce(f32::max).unwrap_or(fs * scale * 0.6);
    let width = face_width.round().max(1.0);
    CellMetrics {
        size: size(px(width / scale), px(height / scale)),
        glyph_x: px(glyph_x(width, face_width) / scale),
        baseline: px(baseline / scale),
        underline: px((baseline - ul_pos).round() / scale),
        underline_thickness: px(ul_thick.ceil().max(1.0) / scale),
        strike: px((baseline - st_pos).round() / scale),
        strike_thickness: px(st_thick.ceil().max(1.0) / scale),
    }
}

// Ghostty puts an odd extra pixel on the edge that best centres the face.
fn adjusted_cell_height(height: f32, face_height: f32, face_y: f32, multiplier: f32) -> (f32, f32) {
    let adjusted = (height * multiplier).round().max(1.0);
    let half = (adjusted - height) / 2.0;
    let top = if face_y - (height - face_height) / 2.0 > 0.0 { half.ceil() } else { half.floor() };
    (adjusted, top)
}

pub fn cell_size(window: &Window) -> Size<Pixels> {
    cell_metrics(window).size
}

/// Ghostty's re-centring of glyphs in their cells (`renderGlyph`), in device
/// pixels: half the cell's difference from the face's unrounded advance.
/// CoreText (`font/face/coretext.zig`) keeps, when the cell is the narrower,
/// only the part under a whole pixel, so glyphs keep their subpixel phase
/// without sliding a pixel left; FreeType (`font/face/freetype.zig`) moves
/// only into a wider cell, by whole pixels, to keep hinting.
fn glyph_x(cell_width: f32, face_width: f32) -> f32 {
    let dx = (cell_width - face_width) / 2.0;
    if cfg!(target_os = "macos") {
        if dx < 0.0 { dx - dx.trunc() } else { dx }
    } else if dx > 0.0 {
        dx.round()
    } else {
        0.0
    }
}

/// Where a cell's shaped text paints from: its baseline on the cell's, moved across by `glyph_x`.
fn text_origin(line: &ShapedLine, origin: Point<Pixels>, metrics: CellMetrics) -> Point<Pixels> {
    let gpui_baseline = (metrics.size.height - line.ascent - line.descent) / 2.0 + line.ascent;
    origin + point(metrics.glyph_x, metrics.baseline - gpui_baseline)
}

fn paint_cell_text(line: &ShapedLine, origin: Point<Pixels>, metrics: CellMetrics, window: &mut Window, cx: &mut App) {
    let origin = text_origin(line, origin, metrics);
    let _ = line.paint(origin, metrics.size.height, TextAlign::Left, None, window, cx);
}

// Force-width shaping moves glyph origins, but does not resize fallback glyphs.
fn fallback_size(c: &vt::Cell, font: &Font, width: Pixels, ts: &gpui::WindowTextSystem) -> Option<Pixels> {
    if c.wide || c.text.is_ascii() {
        return None;
    }
    let first = c.text.chars().next()?;
    let size = px(font_px());
    let primary = ts.resolve_font(font);
    if ts.advance(primary, size, first).is_ok() {
        return None;
    }
    let run = TextRun { len: c.text.len(), font: font.clone(), ..Default::default() };
    let line = ts.shape_line(c.text.clone().into(), size, &[run], None);
    (line.width() > width).then(|| size * f32::from(width) / f32::from(line.width()))
}

/// One piece of a row's drawing, in cells from the row's start.
enum RowOp {
    Bg { from: usize, to: usize, color: Hsla },
    Sprite { x: usize, text: String, color: Hsla },
    Icon { x: usize, offset: Point<Pixels>, font: FontId, glyph: GlyphId, size: Pixels, color: Hsla },
    Text { x: usize, line: ShapedLine },
    Decoration { from: usize, to: usize, underline: bool, strike: bool, color: Hsla },
}

/// A row's drawing: its backgrounds, merged into runs of one color, then its
/// text in runs of one style (wide characters, sprites and icons on their own).
fn row_ops(row: &[vt::Cell], cell: Size<Pixels>, cursor: Option<usize>, window: &mut Window) -> Vec<RowOp> {
    crate::bench::count(&crate::bench::ROWS);
    let ligatures = crate::settings::get().font_ligatures;
    let mut ops = Vec::new();
    let mut x = 0;
    while x < row.len() {
        let Some(bg) = row[x].bg else {
            x += 1;
            continue;
        };
        let start = x;
        while x < row.len() && row[x].bg == Some(bg) {
            x += 1;
        }
        ops.push(RowOp::Bg { from: start, to: x, color: hsla(bg) });
    }
    let mut x = 0;
    while x < row.len() {
        let start = x;
        let c = &row[start];
        // Consume the first cell before dispatch: every path must make progress,
        // even when a private-use character has no bundled icon glyph.
        x += 1;
        if c.text.is_empty() && !c.underline && !c.strike {
            continue;
        }
        let mut color = hsla(c.fg);
        if c.faint {
            color.a = 0.6;
        }
        if crate::sprites::is_sprite(&c.text) {
            ops.push(RowOp::Sprite { x: start, text: c.text.clone(), color });
            continue;
        }
        let mut text_font = cell_font(c.bold, c.italic);
        if let Some(icon) = fallback_icon(&c.text, &text_font, window.text_system()) {
            // Fit missing icons from the bundled font by their outlines:
            // centered, as tall as fits, two cells wide when a space
            // follows (prompts, statuslines, file trees).
            let room = if row.get(x).is_none_or(|d| d.text.trim().is_empty()) { 2.0 } else { 1.0 };
            let (w, h) = (f32::from(cell.width) * room, f32::from(cell.height));
            let (gw, gh) = ((icon.x1 - icon.x0).max(1.0), (icon.y1 - icon.y0).max(1.0));
            // Up to ~1.5 cells of two, so it doesn't touch the next word.
            let scale = (w * if room > 1.0 { 0.75 } else { 0.9 } / gw).min(h * 0.72 / gh);
            // Centered in its own cell; a wider icon starts at the cell
            // and spills into the space after it.
            let cw = f32::from(cell.width);
            let left = ((cw - gw * scale) / 2.0).max(0.0) - icon.x0 * scale;
            let baseline = (h - gh * scale) / 2.0 + icon.y1 * scale;
            let font = window.text_system().resolve_font(&font(crate::settings::SYMBOLS_FONT));
            let size = px(scale * icon.units_per_em);
            ops.push(RowOp::Icon { x: start, offset: point(px(left), px(baseline)), font, glyph: GlyphId(icon.id), size, color });
            continue;
        }
        let fitted_size = fallback_size(c, &text_font, cell.width, window.text_system());
        let mut text = if c.text.is_empty() { " ".to_owned() } else { c.text.clone() };
        let mut positions = vec![(0, px(0.0))];
        // Shape the cursor cell separately, so its plain glyph doesn't cover a ligature.
        if !c.wide && fitted_size.is_none() && cursor != Some(start) {
            while x < row.len() {
                let d = &row[x];
                let same = !d.wide
                    && (!ligatures || d.bg == c.bg)
                    && d.fg == c.fg
                    && d.bold == c.bold
                    && d.italic == c.italic
                    && d.faint == c.faint
                    && d.underline == c.underline
                    && d.strike == c.strike;
                // Bundled fallback icons are fitted separately from the text run.
                if !same || cursor == Some(x) || (d.text.is_empty() && !d.underline && !d.strike) || crate::sprites::is_sprite(&d.text) || fallback_icon(&d.text, &text_font, window.text_system()).is_some() || fallback_size(d, &text_font, cell.width, window.text_system()).is_some() {
                    break;
                }
                positions.push((text.len(), cell.width * (x - start) as f32));
                text.push_str(if d.text.is_empty() { " " } else { &d.text });
                x += 1;
            }
        }
        if text.trim_matches(' ').is_empty() && !c.underline && !c.strike {
            continue;
        }
        if ligatures && needs_ligatures(&text, &text_font) {
            text_font.features = ligature_features(true);
        }
        let run = TextRun {
            len: text.len(),
            font: text_font,
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let width = cell.width * if c.wide { 2.0 } else { (x - start) as f32 };
        let line = window.text_system().shape_line(text.into(), fitted_size.unwrap_or_else(|| px(font_px())), &[run], None)
            .with_cell_positions(&positions, width);
        ops.push(RowOp::Text { x: start, line });
        if c.underline || c.strike {
            ops.push(RowOp::Decoration { from: start, to: if c.wide { start + 2 } else { x }, underline: c.underline, strike: c.strike, color });
        }
    }
    ops
}

/// `corner` rounds the background's bottom corners to sit inside a rounded pane frame; `behind`
/// replaces the theme's background where the pane around it is raised.
fn paint_grid(bounds: Bounds<Pixels>, grid: &Rc<RefCell<Grid>>, focused: bool, [bottom_left, bottom_right]: [Pixels; 2], behind: Option<Hsla>, window: &mut Window, cx: &mut App) {
    crate::bench::count(&crate::bench::GRID);
    let mut g = grid.borrow_mut();
    let cell = g.cell;
    let metrics = cell_metrics(window);
    let (pad_x, pad_y) = pad();
    let scale = window.scale_factor();
    let snap = |v: Pixels| px((f32::from(v) * scale).round() / scale);
    let origin = bounds.origin + point(px(pad_x), px(pad_y));
    g.origin = origin;
    let frame = g.vt.frame();
    let placements = g.vt.placements();
    let mut images: Vec<(bool, Bounds<Pixels>, Arc<RenderImage>)> = Vec::new();
    let mut keep = std::collections::HashSet::new();
    for p in &placements {
        let key = (p.image, p.generation, p.source);
        keep.insert(key);
        if !g.images.contains_key(&key)
            && let Some((w, h, bgra)) = g.vt.image_bgra(p.image, p.source)
            && let Some(buf) = image::RgbaImage::from_raw(w, h, bgra)
        {
            g.images.insert(key, Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buf)])));
        }
        if let Some(img) = g.images.get(&key) {
            let [x, y, mut width, mut height] = p.pixel_geometry(f32::from(cell.width), f32::from(cell.height));
            if p.cell_pixels.is_none() {
                // Direct placements are in device pixels.
                width /= scale;
                height /= scale;
            }
            let pos = origin + point(px(x), px(y));
            // Placeholder runs contain no text and must cover explicit cell backgrounds.
            let below = p.z < 0 && p.cell_pixels.is_none();
            images.push((below, Bounds::new(pos, size(px(width), px(height))), img.clone()));
        }
    }
    g.images.retain(|k, image| {
        if keep.contains(k) { true } else {
            cx.drop_image(image.clone(), Some(window));
            false
        }
    });
    let link_spans = g.link_spans.clone();
    let marked = g.marked.clone();
    drop(g);

    let bg = fill(bounds, behind.unwrap_or_else(|| hsla(frame.bg)).opacity(crate::settings::get().terminal_opacity));
    window.paint_quad(bg.corner_radii(Corners { bottom_right, bottom_left, ..Corners::default() }));
    let at = |x: usize, y: usize| origin + point(cell.width * x as f32, cell.height * y as f32);
    // Edges round to device pixels, so cells side by side meet without seams.
    let snap_box = |b: Bounds<Pixels>| {
        let (x0, x1) = (snap(b.origin.x), snap(b.origin.x + b.size.width));
        let (y0, y1) = (snap(b.origin.y), snap(b.origin.y + b.size.height));
        Bounds::new(point(x0, y0), size(x1 - x0, y1 - y0))
    };
    let paint_images = |below: bool, window: &mut Window| {
        for (image_below, b, img) in &images {
            if *image_below == below {
                let _ = window.paint_image(*b, *b, Corners::default(), img.clone(), 0, false);
            }
        }
    };
    paint_images(true, window);

    // Each row's drawing is built once and painted again while the row is the
    // same (`Vt::frame` keeps a row libghostty didn't change): an agent's spinner
    // line rebuilds one row, not the whole screen.
    let ligatures = crate::settings::get().font_ligatures;
    let cursor = frame.cursor_cell.filter(|_| ligatures);
    let with = (font_px().to_bits(), cell, crate::settings::terminal_font(), crate::settings::fonts_added(), ligatures);
    // When every row changed (output scrolling), nothing is kept: the next
    // frame would find none of them the same.
    let mut painted = std::mem::take(&mut grid.borrow_mut().painted);
    if grid.borrow().painted_with != with || frame.all {
        painted.clear();
    }
    painted.truncate(frame.rows.len());
    for (y, row) in frame.rows.iter().enumerate() {
        let column = cursor.filter(|(_, cy)| *cy as usize == y).map(|(x, _)| x as usize);
        if frame.all || painted.get(y).is_none_or(|(r, _, c)| !Rc::ptr_eq(r, row) || *c != column) {
            let ops = row_ops(row, cell, column, window);
            if y < painted.len() {
                painted[y] = (row.clone(), ops, column);
            } else {
                painted.push((row.clone(), ops, column));
            }
        }
    }

    // Paint all program backgrounds first, then search overlays, then text.
    // This lets a match highlight sit below glyphs without contaminating
    // cached RowOps or the terminal's own selection/copy state.
    for (y, (_, ops, _)) in painted.iter().enumerate() {
        for op in ops {
            match op {
                RowOp::Bg { from, to, color } => {
                    let b = Bounds::new(at(*from, y), size(cell.width * (to - from) as f32, cell.height));
                    window.paint_quad(fill(snap_box(b), *color));
                }
                _ => {}
            }
        }
    }
    for selected in [false, true] {
        for span in frame.search_spans.iter().filter(|span| span.selected == selected) {
            let y = span.row as usize;
            let Some(row) = frame.rows.get(y) else { continue };
            let start = span.start as usize;
            let end = (span.end as usize + 1).min(row.len());
            if start >= end {
                continue;
            }
            let opacity = if selected { 0.55 } else { 0.28 };
            let highlight = crate::settings::color("accent").opacity(opacity);
            let b = Bounds::new(at(start, y), size(cell.width * (end - start) as f32, cell.height));
            window.paint_quad(fill(snap_box(b), highlight));
        }
    }
    for (y, (_, ops, _)) in painted.iter().enumerate() {
        for op in ops {
            match op {
                RowOp::Bg { .. } => {}
                RowOp::Sprite { x, text, color } => crate::sprites::paint(text, Bounds::new(at(*x, y), cell), *color, window),
                RowOp::Icon { x, offset, font, glyph, size, color } => {
                    let _ = window.paint_glyph(at(*x, y) + *offset, *font, *glyph, *size, *color);
                }
                RowOp::Text { x, line } => {
                    paint_cell_text(line, at(*x, y), metrics, window, cx);
                }
                RowOp::Decoration { from, to, underline, strike, color } => {
                    for (enabled, offset, thickness) in [(*underline, metrics.underline, metrics.underline_thickness), (*strike, metrics.strike, metrics.strike_thickness)] {
                        if enabled {
                            let b = Bounds::new(at(*from, y) + point(px(0.0), offset), size(cell.width * (to - from) as f32, thickness));
                            window.paint_quad(fill(snap_box(b), *color));
                        }
                    }
                }
            }
        }
    }
    {
        let mut g = grid.borrow_mut();
        (g.painted, g.painted_with) = (painted, with);
    }

    for &(y, x0, x1) in &link_spans {
        let Some(row) = frame.rows.get(y as usize) else { continue };
        let color = row.get(x0 as usize).map_or(hsla(vt::theme().fg), |c| hsla(c.fg));
        let (x0, x1) = (x0 as usize, (x1 as usize + 1).min(row.len()));
        let line = Bounds::new(at(x0, y as usize) + point(px(0.0), metrics.underline), size(cell.width * (x1 - x0) as f32, metrics.underline_thickness));
        window.paint_quad(fill(snap_box(line), color));
    }

    paint_images(false, window);

    if let Some(cur) = frame.cursor {
        let (x, y) = (cur.x as usize, cur.y as usize);
        let wide = frame.rows.get(y).and_then(|r| r.get(x)).is_some_and(|c| c.wide);
        let w = cell.width * if wide { 2.0 } else { 1.0 };
        let color = hsla(cur.color);
        let p = at(x, y);
        match (focused, cur.shape) {
            (true, CursorShape::Block) => {
                window.paint_quad(fill(snap_box(Bounds::new(p, size(w, cell.height))), color));
                if let Some(c) = frame.rows.get(y).and_then(|r| r.get(x)).filter(|c| !c.text.is_empty()) {
                    let run = TextRun {
                        len: c.text.len(),
                        font: cell_font(c.bold, c.italic),
                        color: hsla(frame.bg),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let line = window.text_system().shape_line(c.text.clone().into(), px(font_px()), &[run], None);
                    paint_cell_text(&line, p, metrics, window, cx);
                }
            }
            (true, CursorShape::Bar) => window.paint_quad(fill(snap_box(Bounds::new(p, size(px(2.0), cell.height))), color)),
            (true, CursorShape::Underline) => window.paint_quad(fill(
                snap_box(Bounds::new(p + point(px(0.0), cell.height - px(2.0)), size(w, px(2.0)))),
                color,
            )),
            _ => window.paint_quad(outline(snap_box(Bounds::new(p, size(w, cell.height))), color, BorderStyle::Solid)),
        }
    }
    // What an input method is composing, at the cursor (hidden or not):
    // underlined, on the terminal's background so the cells under it don't
    // show through.
    if let (Some((cx_, cy_)), Some(text)) = (frame.cursor_cell, marked.filter(|t| !t.is_empty())) {
        let p = at(cx_ as usize, cy_ as usize);
        let fg = hsla(vt::theme().fg);
        let run = TextRun {
            len: text.len(),
            font: cell_font(false, false),
            color: fg,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(text.into(), px(font_px()), &[run], None);
        window.paint_quad(fill(snap_box(Bounds::new(p, size(line.width, cell.height))), hsla(frame.bg)));
        paint_cell_text(&line, p, metrics, window, cx);
        let underline = Bounds::new(p + point(px(0.0), metrics.underline), size(line.width, metrics.underline_thickness));
        window.paint_quad(fill(snap_box(underline), fg));
    }
    {
        let mut g = grid.borrow_mut();
        g.cursor_at = frame.cursor_cell.map(|(x, y)| Bounds::new(at(x as usize, y as usize), cell));
        // As in Canopy, hide on the alternate screen and below five columns.
        g.thumb = None;
        g.track = None;
        let sb = g.vt.scrollbar();
        let track = f32::from(cell.height) * f32::from(g.vt.rows);
        if crate::settings::get().pane_scrollbars
            && !g.vt.alt_screen()
            && g.vt.cols > 4
            && let Some((top, len)) = scrollbar_thumb(sb.total, sb.offset, sb.len, track, f32::from(cell.height))
        {
            let lane = scrollbar_lane(bounds, origin, cell.width * f32::from(g.vt.cols), px(track));
            let w = px(4.0);
            let x = lane.origin.x + lane.size.width - w - px(2.0);
            let color = crate::settings::color("muted");
            let rail = Bounds::new(point(x + w / 2.0 - px(0.5), origin.y), size(px(1.0), px(track)));
            window.paint_quad(fill(snap_box(rail), color.opacity(0.35)));
            let thumb = Bounds::new(point(x, origin.y + px(top)), size(w, px(len)));
            window.paint_quad(fill(snap_box(thumb), color).corner_radii(w / 2.0));
            g.thumb = Some(Bounds::new(point(lane.origin.x, thumb.origin.y), size(lane.size.width, thumb.size.height)));
            g.track = Some(lane);
        }
    }
}

/// OS text input (AltGr, Pinyin, Japanese, Korean, dead keys) types here.
/// Native composition previews reach this handler; other keys go through
/// `key_bytes`. The program gets the finished text as it is.
impl EntityInputHandler for TerminalView {
    fn text_for_range(&mut self, range: std::ops::Range<usize>, adjusted: &mut Option<std::ops::Range<usize>>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<String> {
        let marked = self.grid.borrow().marked.clone().unwrap_or_default();
        let units: Vec<u16> = marked.encode_utf16().collect();
        let range = range.start.min(units.len())..range.end.min(units.len());
        *adjusted = Some(range.clone());
        Some(String::from_utf16_lossy(&units[range]))
    }

    fn selected_text_range(&mut self, _ignore_disabled: bool, _w: &mut Window, _cx: &mut Context<Self>) -> Option<UTF16Selection> {
        let len = self.grid.borrow().marked.as_ref().map_or(0, |m| m.encode_utf16().count());
        Some(UTF16Selection { range: len..len, reversed: false })
    }

    fn marked_text_range(&self, _w: &mut Window, _cx: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        self.grid.borrow().marked.as_ref().filter(|m| !m.is_empty()).map(|m| 0..m.encode_utf16().count())
    }

    fn unmark_text(&mut self, _w: &mut Window, cx: &mut Context<Self>) {
        self.grid.borrow_mut().marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, _range: Option<std::ops::Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.grid.borrow_mut().marked = None;
        // While the find field holds the keys, the input-method path must not
        // be a way around that (see `key_down`); with the terminal focused,
        // input methods type into the program as usual.
        if !self.find_field_focused(window, cx) {
            self.send(text.as_bytes());
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        text: &str,
        _selected: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Composition previews stay out of the terminal too while the find
        // field holds the keys; with the terminal focused they show as usual.
        if self.find_field_focused(window, cx) {
            return;
        }
        self.grid.borrow_mut().marked = (!text.is_empty()).then(|| text.to_owned());
        cx.notify();
    }

    fn bounds_for_range(&mut self, range: std::ops::Range<usize>, _element: Bounds<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let g = self.grid.borrow();
        let at = g.cursor_at?;
        Some(Bounds::new(at.origin + point(g.cell.width * range.start as f32, px(0.0)), at.size))
    }

    fn character_index_for_point(&mut self, _point: Point<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        None
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.redraw_queued = false;
        self.rest_soon(cx);
        crate::bench::count(&crate::bench::TERMINAL);
        let terminal_focused = self.focus.is_focused(window);
        if terminal_focused {
            self.search_keys = false;
        }
        let search_focused = self.find_field_focused(window, cx);
        // The find input is part of this terminal's interaction, not a loss of
        // attention to the terminal itself. Keep core focus/cursor state, while
        // only installing the terminal's IME handler when its own focus handle
        // owns keyboard input.
        let focused = terminal_focused || search_focused;
        if focused != self.was_focused {
            self.was_focused = focused;
            let g = self.grid.borrow();
            if let Some(ch) = g.channel {
                g.core.focus(ch, focused);
            }
        }
        let (zoom, font_zoom) = (self.scale, self.tile_zoom.unwrap_or(self.font_zoom));
        let corner = self.corner.map(|r| px(r * zoom));
        let behind = self.fill;
        // On the canvas the grid fills the rest body at scale 1, whatever the zoom.
        let kept = self.rest.map(|rest| grid_at(rest, font_zoom, window));
        let scale = zoom * font_zoom;
        let cell = match (self.body, kept) {
            (Some(body), Some((cols, rows))) => {
                let _scaled = Scaled::new(scale);
                let (pad_x, pad_y) = pad();
                let fill = |body: Size<Pixels>| size(px(((f32::from(body.width) * zoom - 2. * pad_x) / f32::from(cols)).max(0.1)),
                                                    px(((f32::from(body.height) * zoom - 2. * pad_y) / f32::from(rows)).max(0.1)));
                match self.rest.filter(|_| self.keeps) {
                    Some(own) => size(fill(own).width.min(fill(body).width), fill(own).height.min(fill(body).height)),
                    None => fill(body),
                }
            }
            _ => { let _scaled = Scaled::new(scale); cell_size(window) }
        };
        let hover = self.grid.borrow().hover;
        let found = hover.filter(|_| link_mods(&window.modifiers())).and_then(|pos| self.link_at(pos));
        let (link, spans) = found.unzip();
        self.link = link;
        self.grid.borrow_mut().link_spans = spans.unwrap_or_default();
        let grid = self.grid.clone();
        let grid_paint = self.grid.clone();
        let selection_view = cx.entity().downgrade();
        let (input_focus, input_view) = (self.focus.clone(), cx.entity());
        let ended = self.ended.clone().or_else(|| self.lost.then(|| "reconnecting to core".to_owned()));
        let search_input = self.search_open.then(|| self.search_input.clone()).flatten();
        let search_progress = self.grid.borrow().vt.search_progress();
        let search_label = if self.search_query.is_empty() {
            String::new()
        } else if !search_progress.complete {
            if search_progress.total == 0 { "Searching".to_owned() } else { format!("{}+", search_progress.total) }
        } else if search_progress.total == 0 {
            "No matches".to_owned()
        } else if let Some(selected) = search_progress.selected {
            format!("{} / {}", selected + 1, search_progress.total)
        } else {
            format!("{} matches", search_progress.total)
        };
        let address = self.address.clone();

        div()
            .id(SharedString::from(format!("term-{}", self.address)))
            .track_focus(&self.focus)
            .key_context("Terminal")
            .size_full()
            .relative()
            // Below 1, the layout's background shows through (cells a program colors stay solid).
            .bg(behind.unwrap_or_else(|| hsla(vt::theme().bg)).opacity(crate::settings::get().terminal_opacity))
            .rounded_bl(corner[0]).rounded_br(corner[1])
            .on_action(cx.listener(|this, a: &gpui_shell::action::ShellAction, window, cx| {
                if this.find_field_focused(window, cx) {
                    let action: Option<Box<dyn gpui::Action>> = match a.id() {
                        "terminal.copy" => Some(Box::new(gpui_base::input::Copy)),
                        "terminal.paste" => Some(Box::new(gpui_base::input::Paste)),
                        _ => None,
                    };
                    if let Some(action) = action {
                        window.dispatch_action(action, cx);
                        cx.stop_propagation();
                        return;
                    }
                }
                // `send:<text>` bindings type into this terminal.
                match a.id().strip_prefix("send:") {
                    Some(_) if this.find_field_focused(window, cx) => cx.stop_propagation(),
                    Some(text) => this.send(text.as_bytes()),
                    None => cx.propagate(),
                }
            }))
            .on_key_down(cx.listener(Self::key_down))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.dropped(paths.paths().to_vec(), cx)))
            .on_scroll_wheel(cx.listener(Self::scroll))
            .when(self.link.is_some(), |d| d.cursor_pointer())
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered {
                    this.grid.borrow_mut().hover = None;
                    if this.link.is_some() {
                        cx.notify();
                    }
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                this.focus.focus(window, cx);
                let g = this.grid.borrow();
                if let Some(ch) = g.channel {
                    g.core.resize(ch, g.vt.cols, g.vt.rows);
                }
                drop(g);
                if link_mods(&ev.modifiers)
                    && let Some((target, _)) = this.link_at(ev.position)
                {
                    match target {
                        LinkTarget::External(links::Target::File(path)) if path.is_file() => cx.emit(TerminalEvent::Preview(path)),
                        LinkTarget::External(links::Target::Url(url))
                            if crate::settings::get().browser_open_links == crate::settings::OpenLinks::BuiltIn
                                && url.split_once("://").is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) =>
                        {
                            cx.emit(TerminalEvent::OpenUrl(url));
                        }
                        LinkTarget::External(target) => links::open(&target),
                        LinkTarget::Terminal(address) => cx.emit(TerminalEvent::Peek(address)),
                    }
                    return;
                }
                let mut g = this.grid.borrow_mut();
                if let (Some(track), Some(thumb)) = (g.track, g.thumb)
                    && track.contains(&ev.position)
                {
                    let grab = scrollbar_grab_at(f32::from(thumb.origin.y), f32::from(thumb.size.height), f32::from(ev.position.y));
                    this.scrollbar_grab = Some(grab);
                    if !thumb.contains(&ev.position) {
                        let sb = g.vt.scrollbar();
                        let top = f32::from(ev.position.y - track.origin.y) - grab;
                        let min = f32::from(g.cell.height);
                        g.vt.scroll_to_row(scrollbar_row_at(sb.total, sb.len, f32::from(track.size.height), min, top));
                    }
                    drop(g);
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                drop(g);
                if !local_selection(crate::settings::get().terminal_select_modifier, ev.modifiers)
                    && this.mouse(GHOSTTY_MOUSE_ACTION_PRESS, Some(ev.button), ev.position, ev.modifiers)
                {
                    // The program took the click: Canopy's old selection ends, so a copy can't repeat it.
                    this.clear_selection(cx);
                } else {
                    this.start_selection(ev.position, cx);
                }
            }))
            // Right-click is always Canopy's menu, even when the program tracks the mouse
            // (agent TUIs do, and then a pane had no menu at all).
            .on_mouse_down(MouseButton::Right, cx.listener(|_, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(TerminalEvent::ContextMenu(ev.position));
            }))
            .on_mouse_down(MouseButton::Middle, cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if local_selection(crate::settings::get().terminal_select_modifier, ev.modifiers) || !this.mouse(GHOSTTY_MOUSE_ACTION_PRESS, Some(ev.button), ev.position, ev.modifiers) {
                    this.paste(cx);
                }
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                this.grid.borrow_mut().hover = Some(ev.position);
                if link_mods(&ev.modifiers) || this.link.is_some() {
                    cx.notify();
                }
                if !this.selecting && !ev.modifiers.shift && ev.pressed_button.is_none() {
                    this.mouse(GHOSTTY_MOUSE_ACTION_MOTION, None, ev.position, ev.modifiers);
                }
            }))
            .child(
                canvas(
                    move |bounds, window, _cx| {
                        let _scaled = Scaled::new(scale);
                        let (cols, rows) = kept.unwrap_or_else(|| grid_size(bounds.size, cell));
                        grid.borrow_mut().fit(cols, rows, cell, window.scale_factor());
                    },
                    move |bounds, _, window, cx| {
                        let _scaled = Scaled::new(scale);
                        paint_grid(bounds, &grid_paint, focused, corner, behind, window, cx);
                        let view = selection_view.clone();
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = view.update(cx, |this, cx| {
                                    if this.scrollbar_grab.is_some() {
                                        if ev.pressed_button != Some(MouseButton::Left) {
                                            this.scrollbar_grab = None;
                                            return;
                                        }
                                        let mut g = this.grid.borrow_mut();
                                        let sb = g.vt.scrollbar();
                                        let (track, min) = (f32::from(g.cell.height) * f32::from(g.vt.rows), f32::from(g.cell.height));
                                        let top = f32::from(ev.position.y - g.origin.y) - this.scrollbar_grab.unwrap_or(0.0);
                                        g.vt.scroll_to_row(scrollbar_row_at(sb.total, sb.len, track, min, top));
                                        drop(g);
                                        cx.notify();
                                        return;
                                    }
                                    if !this.selecting && ev.pressed_button.is_some() && !this.grid.borrow().buttons_down.is_empty() {
                                        this.mouse(GHOSTTY_MOUSE_ACTION_MOTION, ev.pressed_button, ev.position, ev.modifiers);
                                    }
                                    if this.selecting {
                                        this.selection_pointer = ev.position;
                                        if ev.pressed_button == Some(MouseButton::Left) {
                                            this.select(Select::Drag, ev.position, cx);
                                        } else {
                                            this.selection_scroll = None;
                                            this.finish_selection(Some(ev.position), cx);
                                        }
                                    }
                                });
                            }
                        });
                        window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = selection_view.update(cx, |this, cx| {
                                    if this.scrollbar_grab.is_some() {
                                        if ev.button == MouseButton::Left {
                                            this.scrollbar_grab = None;
                                            cx.stop_propagation();
                                        }
                                        return;
                                    }
                                    if (!this.selecting || ev.button != MouseButton::Left) && this.grid.borrow().buttons_down.contains(&ev.button) {
                                        this.mouse(GHOSTTY_MOUSE_ACTION_RELEASE, Some(ev.button), ev.position, ev.modifiers);
                                    }
                                    if this.selecting && ev.button == MouseButton::Left {
                                        this.selection_scroll = None;
                                        this.finish_selection(Some(ev.position), cx);
                                        cx.stop_propagation();
                                    }
                                });
                            }
                        });
                        // While focused, the OS input methods (Pinyin, Japanese,
                        // dead keys) type into this terminal.
                        if terminal_focused {
                            window.handle_input(&input_focus, ElementInputHandler::new(bounds, input_view), cx);
                        }
                    },
                )
                .size_full(),
            )
            .when_some(search_input, |d, input| {
                d.child(crate::find::bar(
                    &address,
                    &input,
                    search_label,
                    cx.listener(|this, _, window, cx| {
                        this.queue_search_navigation(false, cx);
                        this.focus_search_input(window, cx);
                    }),
                    cx.listener(|this, _, window, cx| {
                        this.queue_search_navigation(true, cx);
                        this.focus_search_input(window, cx);
                    }),
                    cx.listener(|this, _, window, cx| this.close_search(window, cx)),
                ))
            })
            .when_some(ended, |d, why| {
                d.child(
                    div()
                        .absolute()
                        .bottom_2()
                        .right_3()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(crate::settings::color("raised"))
                        .text_color(hsla(vt::theme().fg))
                        .text_xs()
                        .child(format!("[{why}]")),
                )
            })
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{ScrollTarget, pages_to_lines, scroll_target};
    use serde_json::{Value, json};

    #[test]
    fn selection_override_uses_the_configured_modifier() {
        use crate::settings::SelectModifier::*;
        use gpui::Modifiers;
        use super::local_selection;
        let shift = Modifiers { shift: true, ..Modifiers::default() };
        let alt = Modifiers { alt: true, ..Modifiers::default() };
        assert!(local_selection(Shift, shift));
        assert!(!local_selection(Shift, alt));
        assert!(local_selection(Alt, alt));
        assert!(!local_selection(Alt, shift));
        assert!(local_selection(None, Modifiers::default()));
    }

    #[gpui::test]
    fn closing_terminal_releases_cached_images(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext;
        let view = cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 5), cx));
        let image = std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(1, 1))]));
        let weak = std::sync::Arc::downgrade(&image);
        view.update(cx, |view, _| { view.grid.borrow_mut().images.insert((1, 0, [0; 4]), image); });
        drop(view);
        cx.update(|_| {});
        cx.run_until_parked();
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn output_turns_preserve_bytes_budget_and_close_order() {
        use crate::hc::Stream;
        use std::time::Duration;

        let (tx, rx) = async_channel::unbounded();
        let payload: Vec<u8> = (0..50_000).map(|n| n as u8).collect();
        for chunk in payload.chunks(997) {
            tx.try_send(Stream::Data(chunk.to_vec())).unwrap();
        }
        tx.try_send(Stream::Closed(json!({"reason": "exited"}))).unwrap();
        drop(tx);
        let first = rx.try_recv().unwrap();
        let mut turn = super::output_turn(first, &rx, Duration::ZERO);
        let Some(Stream::Data(first)) = turn.next() else { panic!("missing first frame") };
        assert!(turn.next().is_none(), "an expired turn must leave queued data for later");
        let mut received = first;
        let mut ended = false;
        while let Ok(first) = rx.try_recv() {
            for item in super::output_turn(first, &rx, Duration::from_secs(1)) {
                match item {
                    Stream::Data(bytes) => {
                        assert!(!ended, "data overtook the close event");
                        received.extend_from_slice(&bytes);
                    }
                    Stream::Closed(why) => {
                        assert_eq!(why["reason"], "exited");
                        assert_eq!(received, payload);
                        ended = true;
                    }
                    Stream::Lost => panic!("unexpected lost connection"),
                }
            }
        }
        assert!(ended);
        assert!(rx.is_closed() && rx.is_empty());
    }

    #[gpui::test]
    fn attach_errors_do_not_announce_a_terminal_exit(cx: &mut gpui::TestAppContext) {
        use gpui::*;
        let view = cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "remote/t1".into(), (40, 5), cx));
        let ends = cx.new(|cx| {
            cx.subscribe(&view, |count: &mut usize, _, event: &super::TerminalEvent, _| {
                if matches!(event, super::TerminalEvent::Ended) {
                    *count += 1;
                }
            }).detach();
            0usize
        });
        cx.run_until_parked();
        for kind in ["not_found", "unavailable", "permission_denied"] {
            view.update(cx, |view, cx| {
                let error = crate::hc::RpcError(json!({ "message": "attach failed", "data": { "kind": kind } }));
                view.attached(Err(error.into()), (40, 5), cx);
            });
            cx.run_until_parked();
            assert_eq!(ends.read_with(cx, |count, _| *count), 0, "{kind}");
        }
        view.update(cx, |view, cx| {
            let error = crate::hc::RpcError(json!({ "message": "program finished", "data": { "kind": "finished" } }));
            view.attached(Err(error.into()), (40, 5), cx);
        });
        cx.run_until_parked();
        assert_eq!(ends.read_with(cx, |count, _| *count), 1);
    }

    #[gpui::test]
    fn typing_burst_notifies_once_per_frame(cx: &mut gpui::TestAppContext) {
        use gpui::*;
        use std::{cell::Cell, rc::Rc};
        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }
        cx.update(gpui_base::init);
        let terminal = cx.new(|cx| {
            let mut terminal = super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 5), cx);
            terminal.standalone = true;
            terminal
        });
        cx.run_until_parked();
        let count = Rc::new(Cell::new(0));
        let observed = count.clone();
        let _subscription = cx.update(|cx| cx.observe(&terminal, move |_, _| observed.set(observed.get() + 1)));
        terminal.update(cx, |terminal, _| terminal.typed_at.set(Some(std::time::Instant::now())));
        for _ in 0..5 {
            terminal.update(cx, |terminal, cx| terminal.ingest_test(b"x", cx));
        }
        assert_eq!(count.get(), 1);
        let (_, cx) = cx.add_window_view(|_, _| Root(terminal.clone()));
        cx.run_until_parked();
        let after_frame = count.get();
        terminal.update(cx, |terminal, cx| terminal.ingest_test(b"x", cx));
        assert_eq!(count.get(), after_frame + 1);
    }

    #[gpui::test]
    fn standalone_terminal_stays_visible_across_main_window_frames(cx: &mut gpui::TestAppContext) {
        use gpui::*;
        let terminal = cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (120, 40), cx));
        terminal.update(cx, |terminal, _| {
            terminal.standalone = true;
            terminal.mark_shown();
            super::next_frame();
            assert!(terminal.on_screen_this_frame());
        });
    }

    #[gpui::test]
    fn terminal_attaches_only_after_its_first_fit(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        let terminal = cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (120, 40), cx));
        cx.run_until_parked();
        terminal.read_with(cx, |terminal, _| assert!(!terminal.lost, "must not contact the core before layout"));
        terminal.update(cx, |terminal, _| terminal.fit(114, 30, size(px(8.), px(18.)), 1.));
        cx.run_until_parked();
        terminal.read_with(cx, |terminal, _| {
            assert!(terminal.lost, "the fitted pane must attempt to attach");
            assert_eq!(terminal.dimensions(), (114, 30));
        });
    }

    #[gpui::test]
    fn an_unpainted_terminal_attaches_at_its_creation_deadline(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        let terminal = cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (120, 40), cx));
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_millis(99));
        cx.run_until_parked();
        terminal.read_with(cx, |terminal, _| assert!(!terminal.lost));
        cx.executor().advance_clock(std::time::Duration::from_millis(1));
        cx.run_until_parked();
        terminal.read_with(cx, |terminal, _| {
            assert!(terminal.lost, "an unpainted view must not wait forever");
            assert_eq!(terminal.dimensions(), (120, 40));
        });
    }

    #[gpui::test]
    fn terminal_discards_replay_for_an_outdated_pane_size(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        let terminal = cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (120, 40), cx));
        let (tx, rx) = async_channel::unbounded();
        terminal.update(cx, |terminal, cx| {
            terminal.fit(114, 30, size(px(8.), px(18.)), 1.);
            let attached = crate::hc::Attached { channel: 7, stream: rx, terminal: json!({"title": "outdated replay"}) };
            assert!(terminal.attached(Ok(attached), (120, 40), cx).is_none());
            assert!(terminal.grid.borrow().channel.is_none());
            assert_ne!(terminal.title, "outdated replay");
            assert!(tx.is_closed(), "the wrong-sized replay must not be consumed");
        });
    }

    #[gpui::test]
    fn canvas_terminal_grid_tracks_world_size_and_has_fixed_insets(cx: &mut gpui::TestAppContext) {
        use gpui::*;
        struct Root { terminal: Entity<super::TerminalView>, width: f32, zoom: f32 }
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(px(self.width * self.zoom)).h(px(300. * self.zoom)).child(self.terminal.clone())
            }
        }
        let (root, cx) = cx.add_window_view(|_, cx| Root {
            terminal: cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 5), cx)),
            width: 400., zoom: 1.,
        });
        let set = |cx: &mut VisualTestContext, width: f32, zoom: f32| {
            root.update(cx, |root, cx| {
                root.width = width; root.zoom = zoom;
                root.terminal.update(cx, |terminal, cx| terminal.set_scale(zoom, size(px(width), px(300.)), super::Reflow::Now, [0.; 2], None, cx));
                cx.notify();
            });
            cx.update(|window, cx| window.simulate_next_frame(cx));
        };
        let geometry = |cx: &mut VisualTestContext| root.read_with(cx, |root, cx| {
            let terminal = root.terminal.read(cx);
            let grid = terminal.grid.borrow();
            (terminal.dimensions(), grid.cell, grid.origin)
        });
        set(cx, 400., 1.);
        let (grid, cell, origin) = geometry(cx);
        let (pad_x, pad_y) = super::pad();
        assert!((400. - f32::from(origin.x) - f32::from(cell.width) * f32::from(grid.0) - pad_x).abs() < 0.01);
        assert!((300. - f32::from(origin.y) - f32::from(cell.height) * f32::from(grid.1) - pad_y).abs() < 0.01);
        set(cx, 405., 1.);
        let (_, _, wider_origin) = geometry(cx);
        assert_eq!(origin, wider_origin, "inset stays fixed as the pane changes size");
        set(cx, 400., 0.73);
        let (zoom_grid, zoom_cell, _) = geometry(cx);
        assert_eq!(zoom_grid, grid, "zoom preserves columns and rows");
        assert!((f32::from(zoom_cell.width) - f32::from(cell.width) * 0.73).abs() < 0.01, "zoom preserves the picture's cell width");
        assert!((f32::from(zoom_cell.height) - f32::from(cell.height) * 0.73).abs() < 0.01, "zoom preserves the picture's cell height");
    }

    #[gpui::test]
    fn terminal_release_ends_window_text_selection(cx: &mut gpui::TestAppContext) {
        use gpui::*;
        use gpui_base::{TextSelectionLayer, TextView, TextViewState};

        struct Root {
            terminal: Entity<super::TerminalView>,
            text: Entity<TextViewState>,
        }
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().flex().flex_col().w(px(400.)).child(TextSelectionLayer)
                    .child(div().w_full().h(px(100.)).child(self.terminal.clone()))
                    // Separate mod roots install layers on both sides of the terminal.
                    .child(TextSelectionLayer)
                    .child(TextView::new(&self.text).scrollable(false).selectable(true))
                    .child(TextSelectionLayer)
            }
        }
        cx.update(gpui_base::init);
        let (root, cx) = cx.add_window_view(|_, cx| Root {
            terminal: cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 5), cx)),
            text: cx.new(|cx| TextViewState::markdown("Move the pointer over this selectable text.", cx)),
        });
        cx.run_until_parked();
        let terminal = point(px(50.), px(50.));
        let (start, end) = root.read_with(cx, |root, cx| {
            let bounds = root.text.read(cx).bounds();
            assert!(bounds.size.height > px(0.));
            (point(bounds.left() + px(2.), bounds.top() + px(10.)),
             point(bounds.left() + px(150.), bounds.top() + px(10.)))
        });
        for _ in 0..2 {
            cx.simulate_mouse_down(terminal, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(terminal, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(start, None, Modifiers::default());
            cx.simulate_mouse_move(end, None, Modifiers::default());
            assert!(root.read_with(cx, |root, cx| root.text.read(cx).selected_text()).is_empty());

            cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
            cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
            assert!(!root.read_with(cx, |root, cx| root.text.read(cx).selected_text()).is_empty());
        }
    }

    #[gpui::test]
    fn each_terminal_keeps_its_find_bar_inside_its_own_pane(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root {
            first: Entity<super::TerminalView>,
            second: Entity<super::TerminalView>,
        }
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().flex().size_full()
                    .child(div().w(px(320.0)).h(px(150.0)).child(self.first.clone()))
                    .child(div().w(px(320.0)).h(px(150.0)).child(self.second.clone()))
            }
        }

        cx.update(gpui_base::init);
        let (root, cx) = cx.add_window_view(|_, cx| Root {
            first: cx.new(|cx| {
                let terminal = super::TerminalView::attach(crate::hc::offline(), "t1".into(), (32, 6), cx);
                terminal.grid.borrow_mut().vt.write(b"alpha result");
                terminal
            }),
            second: cx.new(|cx| {
                let terminal = super::TerminalView::attach(crate::hc::offline(), "t2".into(), (32, 6), cx);
                terminal.grid.borrow_mut().vt.write(b"beta result");
                terminal
            }),
        });
        cx.run_until_parked();

        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.first.update(app, |terminal, cx| terminal.open_search(window, cx));
            });
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("a l p h a");
        cx.run_until_parked();
        assert!(cx.debug_bounds("find-bar").is_some());
        root.read_with(cx, |root, cx| {
            assert!(root.first.read(cx).search_open);
            assert!(!root.second.read(cx).search_open);
            assert_eq!(root.first.read(cx).search_query, "alpha");
        });

        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.second.update(app, |terminal, cx| terminal.open_search(window, cx));
            });
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("b e t a");
        cx.run_until_parked();
        assert!(cx.debug_bounds("find-bar").is_some());
        root.read_with(cx, |root, cx| {
            assert!(root.first.read(cx).search_open);
            assert!(root.second.read(cx).search_open);
            assert_eq!(root.first.read(cx).search_query, "alpha");
            assert_eq!(root.second.read(cx).search_query, "beta");
        });
    }

    #[gpui::test]
    fn find_input_does_not_type_into_terminal_and_escape_closes_it(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }

        cx.update(gpui_base::init);
        let (root, cx) = cx.add_window_view(|_, cx| Root(cx.new(|cx| {
            let terminal = super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 6), cx);
            terminal.grid.borrow_mut().vt.write(b"needle appears here");
            terminal
        })));
        cx.run_until_parked();

        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| terminal.open_search(window, cx));
            });
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("n e e d l e enter");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| {
            let terminal = root.0.read(cx);
            assert_eq!(terminal.search_query, "needle");
            let frame = terminal.grid.borrow_mut().vt.frame();
            let text: String = frame.rows[0].iter().map(|cell| cell.text.as_str()).collect();
            assert!(text.starts_with("needle appears here"), "search input leaked into the shell: {text:?}");
        });

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| assert!(!root.0.read(cx).search_open));
    }

    #[gpui::test]
    fn reconnect_keeps_find_searching_the_new_terminal(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        cx.update(gpui_base::init);
        let terminal = cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 6), cx));
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        cx.update(|window, app| terminal.update(app, |terminal, cx| {
            terminal.open_search(window, cx);
            terminal.search_query = "needle".into();
            terminal.reattach(crate::hc::offline(), cx);
            let mut grid = terminal.grid.borrow_mut();
            grid.vt.write(b"replayed needle\r\n");
            for _ in 0..1000 {
                grid.vt.progress_search();
                if grid.vt.search_progress().complete { break; }
            }
            assert!(grid.vt.search_progress().complete);
            assert_eq!(grid.vt.search_progress().total, 1);
            assert_eq!(grid.vt.frame().search_spans.len(), 1);
            grid.vt.set_search_needle("replayed");
            for _ in 0..1000 {
                grid.vt.progress_search();
                if grid.vt.search_progress().complete { break; }
            }
            assert_eq!(grid.vt.search_progress().total, 1, "query edits must keep working after reconnect");
        }));
    }

    #[gpui::test]
    fn select_all_waits_for_copy_and_typing_clears_it(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        let terminal = cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (20, 3), cx));
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        cx.update(|window, app| {
            app.write_to_clipboard(ClipboardItem::new_string("untouched".into()));
            terminal.update(app, |terminal, cx| {
                terminal.grid.borrow_mut().vt.write(b"history\r\nscreen");
                terminal.select_all(cx);
                assert_eq!(cx.read_from_clipboard().unwrap().text().as_deref(), Some("untouched"));
                assert!(terminal.copy(cx));
                assert_eq!(cx.read_from_clipboard().unwrap().text().as_deref(), Some("history\nscreen"));
                terminal.clear_selection(cx);
                assert!(!terminal.copy(cx));
                terminal.select_all(cx);
                terminal.key_down(&KeyDownEvent {
                    keystroke: Keystroke::parse("x").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                }, window, cx);
                assert_eq!(terminal.grid.borrow().vt.selection_text(true), None);
            });
        });
    }

    #[gpui::test]
    fn shipped_clipboard_aliases_edit_find_without_terminal_input(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div().key_context("Canopy").size_full()
                    .on_action(cx.listener(|this, action: &gpui_shell::action::ShellAction, _, cx| {
                        match action.id() {
                            "terminal.paste" => this.0.update(cx, |terminal, cx| terminal.paste(cx)),
                            "terminal.copy" => { this.0.update(cx, |terminal, cx| terminal.copy(cx)); }
                            _ => cx.propagate(),
                        }
                    }))
                    .child(self.0.clone())
            }
        }

        cx.update(gpui_base::init);
        let bindings = crate::keys::parse(crate::keys::DEFAULTS).expect("shipped keys parse");
        cx.update(|app| crate::keys::install(bindings, app));
        let (root, cx) = cx.add_window_view(|_, cx| {
            Root(cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 6), cx)))
        });
        cx.run_until_parked();
        let aliases: &[(&str, &str)] = if cfg!(target_os = "macos") {
            &[("cmd-v", "cmd-c")]
        } else {
            &[("ctrl-shift-v", "ctrl-shift-c"), ("shift-insert", "ctrl-insert")]
        };
        for &(paste, copy) in aliases {
            cx.update(|window, app| {
                root.update(app, |root, app| {
                    root.0.update(app, |terminal, cx| terminal.open_search(window, cx));
                });
                app.write_to_clipboard(ClipboardItem::new_string("needle".into()));
            });
            cx.run_until_parked();
            cx.simulate_keystrokes(paste);
            cx.run_until_parked();
            root.read_with(cx, |root, cx| {
                let terminal = root.0.read(cx);
                assert_eq!(terminal.search_query, "needle", "{paste}");
                assert!(terminal.typed_at.get().is_none(), "{paste} sent terminal input");
            });
            cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" });
            cx.update(|_, app| app.write_to_clipboard(ClipboardItem::new_string("unchanged".into())));
            cx.simulate_keystrokes(copy);
            cx.run_until_parked();
            cx.update(|_, app| assert_eq!(app.read_from_clipboard().unwrap().text().as_deref(), Some("needle"), "{copy}"));
            root.read_with(cx, |root, cx| assert!(root.0.read(cx).typed_at.get().is_none(), "{copy} sent terminal input"));
        }
    }

    #[gpui::test]
    fn reopening_the_find_bar_selects_the_kept_query(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }

        cx.update(gpui_base::init);
        let (root, cx) = cx.add_window_view(|_, cx| Root(cx.new(|cx| {
            let terminal = super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 6), cx);
            terminal.grid.borrow_mut().vt.write(b"needle appears here");
            terminal
        })));
        cx.run_until_parked();

        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| terminal.open_search(window, cx));
            });
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("n e e d l e");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| assert_eq!(root.0.read(cx).search_query, "needle"));

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| assert!(!root.0.read(cx).search_open));

        // The kept query comes back selected, so typing replaces it instead
        // of appending to the stale needle.
        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| terminal.open_search(window, cx));
            });
        });
        cx.run_until_parked();
        root.read_with(cx, |root, cx| {
            let terminal = root.0.read(cx);
            assert!(terminal.search_open);
            assert_eq!(terminal.search_query, "needle");
            let input = terminal.search_input.as_ref().unwrap().read(cx);
            assert_eq!(input.selected_range(), 0.."needle".len());
        });
        cx.simulate_keystrokes("x y z");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| assert_eq!(root.0.read(cx).search_query, "xyz"));
    }

    #[gpui::test]
    fn find_bar_chevrons_step_older_up_and_newer_down(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }

        cx.update(gpui_base::init);
        let (root, cx) = cx.add_window_view(|_, cx| Root(cx.new(|cx| {
            let terminal = super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 5), cx);
            terminal.grid.borrow_mut().vt.write(b"old alpha\r\nbetween\r\nnew alpha");
            terminal
        })));
        cx.run_until_parked();

        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| terminal.open_search(window, cx));
            });
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("a l p h a");
        cx.run_until_parked();

        let click = |cx: &mut gpui::VisualTestContext, selector: &'static str| {
            let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is laid out")).center();
            cx.simulate_mouse_move(at, None, Modifiers::default());
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            cx.run_until_parked();
        };
        let selected_row = |cx: &mut gpui::VisualTestContext| {
            root.read_with(cx, |root, cx| {
                root.0.read(cx).grid.borrow_mut().vt.frame()
                    .search_spans.iter()
                    .filter(|span| span.selected)
                    .map(|span| span.row)
                    .collect::<Vec<_>>()
            })
        };

        click(cx, "find-up");
        assert_eq!(selected_row(cx), vec![2], "the newest match, at the bottom, is selected first");
        click(cx, "find-up");
        assert_eq!(selected_row(cx), vec![0], "the second press up is the older match");
        click(cx, "find-down");
        assert_eq!(selected_row(cx), vec![2]);
    }

    #[gpui::test]
    fn input_methods_follow_keyboard_focus_while_the_find_bar_is_open(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }

        cx.update(gpui_base::init);
        let (root, cx) = cx.add_window_view(|_, cx| Root(cx.new(|cx| {
            super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 6), cx)
        })));
        cx.run_until_parked();

        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| {
                    terminal.open_search(window, cx);
                    gpui::EntityInputHandler::replace_text_in_range(terminal, None, "leak", window, cx);
                    gpui::EntityInputHandler::replace_and_mark_text_in_range(terminal, None, "leak", None, window, cx);
                });
            });
        });
        root.read_with(cx, |root, cx| {
            let terminal = root.0.read(cx);
            assert!(terminal.typed_at.get().is_none(), "text reached the program while the find field held the keys");
            assert!(terminal.grid.borrow().marked.is_none(), "composition previewed while the find field held the keys");
        });

        // The terminal canvas was clicked: the terminal root (not the find
        // field) owns keyboard focus, so text input methods reach the program
        // while the bar stays open.
        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| {
                    terminal.focus.focus(window, cx);
                    gpui::EntityInputHandler::replace_text_in_range(terminal, None, "typed", window, cx);
                });
            });
        });
        root.read_with(cx, |root, cx| {
            let terminal = root.0.read(cx);
            assert!(terminal.search_open);
            assert!(terminal.typed_at.get().is_some(), "text did not reach the program once the terminal held the keys");
        });
    }

    #[gpui::test]
    fn typing_reaches_the_program_while_the_find_bar_is_open(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }

        cx.update(gpui_base::init);
        let (root, cx) = cx.add_window_view(|_, cx| Root(cx.new(|cx| {
            super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 6), cx)
        })));
        cx.run_until_parked();

        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| terminal.open_search(window, cx));
            });
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("l s");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| {
            let terminal = root.0.read(cx);
            assert_eq!(terminal.search_query, "ls");
            assert!(terminal.typed_at.get().is_none(), "keystrokes reached the program while the find field held the keys");
        });

        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| terminal.focus.focus(window, cx));
            });
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("l s");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| {
            let terminal = root.0.read(cx);
            assert!(terminal.search_open);
            assert!(terminal.typed_at.get().is_some(), "keystrokes did not reach the program once the terminal held the keys");
        });

        cx.update(|_, app| root.update(app, |root, app| {
            root.0.update(app, |terminal, _| terminal.typed_at.set(None));
        }));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| {
            let terminal = root.0.read(cx);
            assert!(terminal.search_open, "terminal Escape must not close Find");
            assert!(terminal.typed_at.get().is_some(), "Escape must reach the program");
        });
    }

    #[gpui::test]
    fn shipped_find_binding_opens_search_but_ctrl_f_reaches_the_program(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .key_context("Canopy")
                    .size_full()
                    .on_action(cx.listener(|this, action: &gpui_shell::action::ShellAction, window, cx| {
                        if action.id() == "terminal.search" {
                            this.0.update(cx, |terminal, cx| terminal.open_search(window, cx));
                        } else {
                            cx.propagate();
                        }
                    }))
                    .child(self.0.clone())
            }
        }

        cx.update(gpui_base::init);
        let bindings = crate::keys::parse(crate::keys::DEFAULTS).expect("shipped keys parse");
        cx.update(|app| crate::keys::install(bindings, app));
        let (root, cx) = cx.add_window_view(|_, cx| {
            Root(cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 6), cx)))
        });
        cx.run_until_parked();
        cx.update(|window, app| {
            root.update(app, |root, app| {
                root.0.update(app, |terminal, cx| terminal.focus.focus(window, cx));
            });
        });

        cx.simulate_keystrokes("ctrl-f");
        cx.run_until_parked();
        root.read_with(cx, |root, cx| {
            let terminal = root.0.read(cx);
            assert!(!terminal.search_open);
            assert!(terminal.typed_at.get().is_some(), "Ctrl+F must reach the program");
        });
        cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-f" } else { "ctrl-shift-f" });
        cx.run_until_parked();
        root.read_with(cx, |root, cx| assert!(root.0.read(cx).search_open));
        assert!(cx.debug_bounds("find-bar").is_some());
    }

    #[test]
    fn mouse_buttons_only_follow_the_pane_that_took_each_press() {
        use super::*;
        let mut buttons = Vec::new();
        let left = Some(MouseButton::Left);
        let right = Some(MouseButton::Right);
        assert!(track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_MOTION, None));
        assert!(!track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_MOTION, left));
        assert!(!track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_RELEASE, left));
        assert!(track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_PRESS, left));
        assert!(track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_MOTION, left));
        assert!(!track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_RELEASE, right));
        assert_eq!(buttons, vec![MouseButton::Left]);
        assert!(track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_PRESS, right));
        assert!(track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_RELEASE, right));
        assert_eq!(buttons, vec![MouseButton::Left]);
        assert!(!track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_MOTION, right));
        assert!(track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_RELEASE, left));
        assert!(buttons.is_empty());
        assert!(!track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_MOTION, left));
        assert!(!track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_RELEASE, left));
        assert!(track_mouse_button(&mut buttons, GHOSTTY_MOUSE_ACTION_MOTION, None));
    }

    #[test]
    fn selection_autoscroll_only_runs_outside_the_grid_and_caps_speed() {
        use super::selection_scroll_lines as lines;
        assert_eq!(lines(0.0, 20.0, 40), 0);
        assert_eq!(lines(799.0, 20.0, 40), 0);
        assert_eq!(lines(-1.0, 20.0, 40), -1);
        assert_eq!(lines(800.0, 20.0, 40), 1);
        assert_eq!(lines(-41.0, 20.0, 40), -3);
        assert_eq!(lines(841.0, 20.0, 40), 3);
        assert_eq!(lines(-10_000.0, 20.0, 40), -5);
        assert_eq!(lines(10_000.0, 20.0, 40), 5);
    }

    // The native macOS text system is private to GPUI; creating MacPlatform here
    // requires the main thread. Exercise real shaping directly on Linux instead.
    #[cfg(target_os = "linux")]
    #[test]
    fn ligatures_change_glyphs_without_moving_terminal_cells() {
        use super::*;
        use std::borrow::Cow;

        let system = Arc::new(TextSystem::new(Arc::new(gpui_wgpu::CosmicTextSystem::new_without_system_fonts(crate::settings::DEFAULT_FONT))));
        system.add_fonts(vec![Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-Variable.ttf"))]).unwrap();
        let text_system = WindowTextSystem::new(system);
        let original = crate::settings::get();
        let mut settings = (*original).clone();
        settings.font_family = crate::settings::DEFAULT_FONT.into();
        for font_size in [px(10.0), px(14.0), px(24.0), px(36.0)] {
            for text in ["a=>b", "a!=b", "a===b", "a->b", "a<=b", "a>=b", "a|>b"] {
                let mut variants = Vec::new();
                for enabled in [false, true] {
                    settings.font_ligatures = enabled;
                    crate::settings::set(settings.clone());
                    let mut font = cell_font(false, false);
                    font.features = ligature_features(enabled);
                    let font_id = text_system.resolve_font(&font);
                    let width = text_system.advance(font_id, font_size, 'M').unwrap().width;
                    let run = TextRun { len: text.len(), font, ..Default::default() };
                    let line = text_system.shape_line(text.into(), font_size, std::slice::from_ref(&run), Some(width));

                    assert!(f32::from(line.width() - width * text.len() as f32).abs() < 0.1, "{text}: width drift");
                    let glyphs: Vec<_> = line.runs.iter().flat_map(|run| &run.glyphs).collect();
                    for glyph in &glyphs {
                        assert!(f32::from(glyph.position.x - width * glyph.index as f32).abs() < 0.1, "{text}: glyph drift");
                    }
                    variants.push(glyphs.iter().map(|glyph| glyph.id).collect::<Vec<_>>());
                    let cell = px(f32::from(width).round());
                    let positions: Vec<_> = (0..text.len()).map(|i| (i, cell * i as f32)).collect();
                    let aligned = text_system.shape_line(text.into(), font_size, &[run], None).with_cell_positions(&positions, cell * text.len() as f32);
                    for glyph in aligned.runs.iter().flat_map(|run| &run.glyphs) {
                        assert!((f32::from(glyph.position.x - cell * glyph.index as f32)).abs() < 0.1, "{text}: rounded grid drift");
                    }
                }
                assert_ne!(variants[0], variants[1], "{text}: ligatures must change the glyphs");
            }
        }
        crate::settings::set((*original).clone());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ghostty_cells_and_clusters_at_fractional_scales() {
        use super::*;
        use std::borrow::Cow;
        let system = Arc::new(TextSystem::new(Arc::new(gpui_wgpu::CosmicTextSystem::new_without_system_fonts(crate::settings::DEFAULT_FONT))));
        system.add_fonts(vec![Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-Variable.ttf"))]).unwrap();
        let ts = WindowTextSystem::new(system);
        let font = font(crate::settings::DEFAULT_FONT);
        let id = ts.resolve_font(&font);
        // Ghostty's font tables at 14/16px; zoom and display scaling use physical cells.
        for (fs, scale, width, height, baseline) in [
            (14., 1., 8., 18., 14.), (16., 1., 10., 21., 16.),
            (14., 1.25, 11., 24., 19.), (14., 1.5, 13., 28., 22.),
            (14., 2., 17., 37., 29.),
            (16., 0.9, 9., 18., 14.), (16., 1.1, 11., 24., 19.),
            (13.5, 1., 8., 18., 14.),
        ] {
            let metrics = font_cell_metrics(&ts, id, fs, scale, 1.0);
            assert_eq!(metrics.size.map(|v| v * scale), size(px(width), px(height)));
            assert_eq!(metrics.baseline * scale, px(baseline));
            for multiplier in [0.8, 1.3, 2.0] {
                let adjusted = font_cell_metrics(&ts, id, fs, scale, multiplier);
                assert_eq!(adjusted.size.width, metrics.size.width);
                assert_eq!(adjusted.size.height * scale, px((height * multiplier).round()));
                let shift = adjusted.baseline - metrics.baseline;
                let half = (f32::from(adjusted.size.height - metrics.size.height) * scale) / 2.0;
                let physical_shift = f32::from(shift) * scale;
                assert!((physical_shift - half.floor()).abs() < 1e-4 || (physical_shift - half.ceil()).abs() < 1e-4);
                assert!((f32::from(adjusted.underline - metrics.underline - shift)).abs() < 1e-4);
                assert!((f32::from(adjusted.strike - metrics.strike - shift)).abs() < 1e-4);
                assert_eq!(adjusted.underline_thickness, metrics.underline_thickness);
            }
            let text = "H".repeat(60);
            let run = TextRun { len: text.len(), font: font.clone(), ..Default::default() };
            let positions: Vec<_> = (0..60).map(|i| (i, metrics.size.width * i as f32)).collect();
            let line = ts.shape_line(text.into(), px(fs), &[run], None).with_cell_positions(&positions, metrics.size.width * 60.);
            for glyph in line.runs.iter().flat_map(|r| &r.glyphs) {
                assert_eq!(glyph.position.x, metrics.size.width * glyph.index as f32);
            }
        }
        // Two code points in one terminal cell retain their shaped relative offset.
        let text = "x\u{301}b";
        let run = TextRun { len: text.len(), font, ..Default::default() };
        let line = ts.shape_line(text.into(), px(14.), &[run], None);
        let original: Vec<_> = line.runs.iter().flat_map(|r| &r.glyphs).map(|g| (g.index, g.position.x)).collect();
        assert!(original.iter().filter(|(index, _)| *index < 3).count() >= 2, "fixture must shape a separate combining mark");
        let aligned = line.with_cell_positions(&[(0, px(0.)), (3, px(8.))], px(16.));
        let glyphs: Vec<_> = aligned.runs.iter().flat_map(|r| &r.glyphs).collect();
        for ((index, x), glyph) in original.iter().zip(&glyphs) {
            if *index < 3 { assert_eq!(glyph.position.x - glyphs[0].position.x, *x - original[0].1); }
            else { assert_eq!(glyph.position.x, px(8.)); }
        }
    }

    /// Ghostty's `renderGlyph` move, in device pixels: half the cell's difference
    /// from the face; CoreText keeps only the part under a whole pixel when the cell
    /// is narrower, FreeType moves only into a wider cell, by whole pixels.
    #[test]
    fn glyph_x_recentres_glyphs_as_ghostty() {
        // (cell, face, CoreText, FreeType), device px
        for (cell, face, core_text, free_type) in [
            (7.0, 7.2, -0.1, 0.0),   // JetBrains Mono 12 pt at 1x
            (14.0, 14.4, -0.2, 0.0), // and at 2x
            (8.0, 8.0, 0.0, 0.0),
            (7.0, 9.6, -0.3, 0.0),   // -1.3: the whole pixel is dropped
            (8.0, 7.6, 0.2, 0.0),    // a wider cell: all the way, or the nearest whole pixel
            (9.0, 7.2, 0.9, 1.0),
        ] {
            let want = if cfg!(target_os = "macos") { core_text } else { free_type };
            let got = super::glyph_x(cell, face);
            assert!((got - want).abs() < 1e-5, "cell {cell}, face {face}: {got}, want {want}");
        }
    }

    /// Text painted on a cell starts `glyph_x` across from it, every glyph of the line
    /// with it (their cell positions come from `with_cell_positions`). gpui places a
    /// glyph on the nearest quarter device pixel, ties toward zero (`Window::paint_glyph`),
    /// so JetBrains Mono 12 pt's -0.1 px CoreText move disappears at 1x and is -0.25
    /// device px at 2x, as in Ghostty.
    #[test]
    fn cell_text_paints_glyph_x_across_from_its_cell() {
        use super::*;
        let quarter = |v: f32| (v.abs() * 4.0 - 0.5).ceil().copysign(v) / 4.0;
        let line = ShapedLine::default();
        for (scale, device) in [(1.0, 0.0), (2.0, -0.25)] {
            let metrics = CellMetrics {
                size: size(px(7.0), px(17.0)),
                glyph_x: px(glyph_x(7.0 * scale, 7.2 * scale) / scale),
                baseline: px(13.0),
                underline: px(15.0),
                underline_thickness: px(1.0),
                strike: px(9.0),
                strike_thickness: px(1.0),
            };
            for column in [0.0, 1.0, 5.0] {
                let cell = point(px(7.0 * column), px(34.0));
                let at = text_origin(&line, cell, metrics);
                assert!(f32::from(at.x - cell.x - metrics.glyph_x).abs() < 1e-4, "column {column} at {scale}x: {:?}", at.x);
                if cfg!(target_os = "macos") {
                    let placed = quarter(f32::from(at.x) * scale) - quarter(f32::from(cell.x) * scale);
                    assert_eq!(placed, device, "column {column} at {scale}x");
                } else {
                    assert_eq!(at.x, cell.x, "FreeType keeps glyphs on a cell narrower than the face");
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn fallback_symbols_fit_their_terminal_cells_pixels() {
        use super::*;
        use std::borrow::Cow;

        struct Symbols;
        impl Render for Symbols {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().bg(rgb(0x000000)).child(canvas(
                    |_, _, _| {},
                    |_, _, window, cx| {
                        let cell = cell_size(window);
                        for (y, text) in ["🕹", "🖥", "🌡", "🕹\u{fe0f}", "🖥\u{fe0f}", "🌡\u{fe0f}", "M"].iter().enumerate() {
                            let wide = text.contains('\u{fe0f}');
                            let mut row = vec![vt::Cell { text: text.to_string(), wide, fg: vt::Rgb(255, 0, 0), ..Default::default() }];
                            if wide { row.push(vt::Cell::default()); }
                            row.push(vt::Cell { text: "a".into(), fg: vt::Rgb(255, 255, 255), ..Default::default() });
                            for op in row_ops(&row, cell, None, window) {
                                if let RowOp::Text { x, line } = op {
                                    line.paint(point(px(4.) + cell.width * x as f32, cell.height * y as f32), cell.height, TextAlign::Left, None, window, cx).unwrap();
                                }
                            }
                        }
                    },
                ).size_full())
            }
        }

        let platform = Arc::new(gpui_wgpu::CosmicTextSystem::new_without_system_fonts(crate::settings::DEFAULT_FONT));
        let system = TextSystem::new(platform.clone());
        system.add_fonts(vec![
            Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-Variable.ttf")),
            Cow::Borrowed(include_bytes!("../vendor/ghostty/src/font/res/NotoEmoji-Regular.ttf")),
        ]).unwrap();
        let mut cx = HeadlessAppContext::with_platform(platform, Arc::new(()), gpui_platform::current_headless_renderer);
        let original = crate::settings::get();
        let mut settings = (*original).clone();
        settings.font_family = crate::settings::DEFAULT_FONT.into();
        settings.font_size = 24.;
        crate::settings::set(settings);
        let window = cx.open_window(size(px(120.), px(280.)), |_, cx| cx.new(|_| Symbols)).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            let _ = window.draw(cx);
            let image = window.render_to_image().unwrap();
            let row: Vec<_> = ["a", "🕹", "a", "🖥", "a", "🌡", "a"].into_iter()
                .map(|text| vt::Cell { text: text.into(), ..Default::default() }).collect();
            let ops = row_ops(&row, cell_size(window), None, window);
            let text: Vec<_> = ops.iter().filter_map(|op| match op {
                RowOp::Text { x, line } => Some((*x, line.font_size)),
                _ => None,
            }).collect();
            assert_eq!(text.len(), 7, "oversized fallback must break a same-style run");
            for (x, size) in text {
                if x % 2 == 0 { assert_eq!(size, px(24.)); }
                else { assert!(size < px(24.)); }
            }
            for text in ["🕹\u{fe0f}", "🖥\u{fe0f}", "🌡\u{fe0f}"] {
                let row = [vt::Cell { text: text.into(), wide: true, ..Default::default() }];
                for op in row_ops(&row, cell_size(window), None, window) {
                    if let RowOp::Text { line, .. } = op { assert_eq!(line.font_size, px(24.)); }
                }
            }
            let scale = window.scale_factor();
            let cell = cell_size(window);
            for (y, slots) in [1, 1, 1, 2, 2, 2, 1].into_iter().enumerate() {
                let mut inside = 0;
                let mut outside = 0;
                for (x, py, pixel) in image.enumerate_pixels() {
                    let logical_y = py as f32 / scale;
                    if logical_y < f32::from(cell.height) * y as f32 || logical_y >= f32::from(cell.height) * (y + 1) as f32 { continue; }
                    if pixel[0] > 80 && pixel[1] < 20 && pixel[2] < 20 {
                        if x as f32 / scale < 4. + f32::from(cell.width) * slots as f32 { inside += 1; } else { outside += 1; }
                    }
                }
                println!("symbol row {y}: inside={inside}, overflow={outside}");
                assert!(inside > 10, "fixture must draw row {y}");
                assert_eq!(outside, 0, "row {y} glyph must fit its {slots} cell(s)");
            }
        }).unwrap();
        crate::settings::set((*original).clone());
    }

    #[test]
    fn ordinary_output_does_not_enable_ligature_shaping() {
        use super::*;
        let font = font(crate::settings::DEFAULT_FONT);
        assert!(!needs_ligatures("hello world 123 www", &font));
        assert!(!needs_ligatures("a=b - c", &font));
        assert!(needs_ligatures("a=>b -> c", &font));
        assert!(needs_ligatures("界=>", &font));
        assert!(needs_ligatures("fi ->", &gpui::font("Fira Code")));
        assert!(needs_ligatures("fi", &gpui::font("Fira Code")));
    }

    #[gpui::test]
    fn unicode_spaces_are_shaped_but_blank_cells_are_skipped(cx: &mut gpui::TestAppContext) {
        use super::*;
        let window = cx.add_window(|_, _| Empty);
        window.update(cx, |_, window, _| {
            for (text, wide) in [("\u{3000}", true), ("\u{a0}", false), ("\u{2003}", false)] {
                let row = [vt::Cell { text: text.into(), wide, ..Default::default() }, vt::Cell::default()];
                let ops = row_ops(&row, size(px(8.), px(16.)), None, window);
                let runs: Vec<_> = ops.iter().filter_map(|op| match op {
                    RowOp::Text { x, line } => Some((*x, line.text.as_ref())),
                    _ => None,
                }).collect();
                assert_eq!(runs, vec![(0, text)]);
            }
            for text in ["", " ", "   "] {
                for (underline, strike) in [(false, false), (true, false), (false, true)] {
                    let row = [vt::Cell { text: text.into(), underline, strike, ..Default::default() }];
                    let ops = row_ops(&row, size(px(8.), px(16.)), None, window);
                    assert_eq!(ops.iter().filter(|op| matches!(op, RowOp::Text { .. })).count(), usize::from(underline || strike));
                }
            }
        }).unwrap();
    }

    #[gpui::test]
    fn ligatures_off_keeps_one_style_run_across_backgrounds(cx: &mut gpui::TestAppContext) {
        use super::*;
        let original = crate::settings::get();
        let mut settings = (*original).clone();
        settings.font_ligatures = false;
        crate::settings::set(settings);
        let mut row: Vec<_> = "a=>b 42".chars().map(|ch| vt::Cell { text: ch.to_string(), ..Default::default() }).collect();
        row[2].bg = Some(vt::Rgb(10, 20, 30));
        let window = cx.add_window(|_, _| Empty);
        window.update(cx, |_, window, _| {
            let ops = row_ops(&row, size(px(8.), px(16.)), None, window);
            let runs: Vec<_> = ops.iter().filter_map(|op| match op {
                RowOp::Text { x, line } => Some((*x, line.text.as_ref())),
                _ => None,
            }).collect();
            assert_eq!(runs, vec![(0, "a=>b 42")]);
        }).unwrap();
        crate::settings::set((*original).clone());
    }

    #[gpui::test]
    fn ligatures_break_at_the_cursor_cell(cx: &mut gpui::TestAppContext) {
        use super::*;
        let original = crate::settings::get();
        let mut settings = (*original).clone();
        settings.font_ligatures = true;
        crate::settings::set(settings);
        let row: Vec<_> = "a=>b".chars().map(|ch| vt::Cell { text: ch.to_string(), ..Default::default() }).collect();
        let window = cx.add_window(|_, _| Empty);

        window.update(cx, |_, window, _| {
            for (cursor, expected) in [
                (None, vec![(0, "a=>b")]),
                (Some(1), vec![(0, "a"), (1, "="), (2, ">b")]),
                (Some(2), vec![(0, "a="), (2, ">"), (3, "b")]),
            ] {
                let ops = row_ops(&row, size(px(8.), px(16.)), cursor, window);
                let runs: Vec<_> = ops.iter().filter_map(|op| match op {
                    RowOp::Text { x, line } => Some((*x, line.text.as_ref())),
                    _ => None,
                }).collect();
                assert_eq!(runs, expected, "cursor: {cursor:?}");
            }
        }).unwrap();
        crate::settings::set((*original).clone());
    }

    #[gpui::test]
    fn a_mouse_reporting_program_allows_modified_copy_then_takes_an_unmodified_click(cx: &mut gpui::TestAppContext) {
        use gpui::*;

        struct Root(Entity<super::TerminalView>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(px(400.)).h(px(100.)).child(self.0.clone())
            }
        }
        cx.update(gpui_base::init);
        let (root, cx) = cx.add_window_view(|_, cx| {
            Root(cx.new(|cx| super::TerminalView::attach(crate::hc::offline(), "t1".into(), (40, 5), cx)))
        });
        cx.run_until_parked();
        let terminal = root.read_with(cx, |root, _| root.0.clone());
        let (start, end) = terminal.update(cx, |t, _| {
            let mut g = t.grid.borrow_mut();
            g.vt.write(b"\x1b[?1000hold text");
            assert!(g.vt.mouse_tracking());
            let start = g.origin + point(g.cell.width * 0.1, g.cell.height * 0.5);
            let end = g.origin + point(g.cell.width * 9.1, g.cell.height * 0.5);
            (start, end)
        });
        let shift = Modifiers { shift: true, ..Modifiers::default() };
        cx.simulate_mouse_down(start, MouseButton::Left, shift);
        // The drag remains a selection even after releasing the override key.
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.update(|_, app| assert_eq!(app.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("old text")));
        cx.simulate_mouse_down(point(px(50.), px(50.)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(point(px(50.), px(50.)), MouseButton::Left, Modifiers::default());
        assert_eq!(terminal.read_with(cx, |t, _| t.grid.borrow().vt.selection_text(true)), None);
    }

    #[gpui::test]
    fn ligatures_break_at_selection_boundaries(cx: &mut gpui::TestAppContext) {
        use super::*;
        let original = crate::settings::get();
        let mut settings = (*original).clone();
        settings.font_ligatures = true;
        crate::settings::set(settings);
        let mut vt = Vt::new(30, 2);
        vt.write(b"a=>b");
        vt.select(Select::Press, 2, 0, 25., 5., 10., 60.);
        vt.select(Select::Drag, 3, 0, 30., 5., 10., 60.);
        vt.select(Select::Release, 3, 0, 30., 5., 10., 60.);
        assert_eq!(vt.selection_text(true).as_deref(), Some(">"));
        let window = cx.add_window(|_, _| Empty);

        window.update(cx, |_, window, _| {
            let ops = row_ops(&vt.frame().rows[0], size(px(8.), px(16.)), None, window);
            let runs: Vec<_> = ops.iter().filter_map(|op| match op {
                RowOp::Text { x, line } => Some((*x, line.text.as_ref())),
                _ => None,
            }).collect();
            assert_eq!(runs, vec![(0, "a="), (2, ">"), (3, "b")]);
        }).unwrap();
        crate::settings::set((*original).clone());
    }

    #[gpui::test]
    fn ligatures_keep_wide_neighbors_in_their_columns(cx: &mut gpui::TestAppContext) {
        use super::*;
        let original = crate::settings::get();
        let window = cx.add_window(|_, _| Empty);
        let mut vt = Vt::new(30, 2);
        vt.write("界->😀=>中!=x".as_bytes());
        window.update(cx, |_, window, _| {
            for (font_size, zoom) in [(10.0, 1.0), (18.0, 1.5), (24.0, 2.0)] {
                let mut settings = (*original).clone();
                settings.font_ligatures = true;
                settings.font_size = font_size;
                settings.zoom = zoom;
                crate::settings::set(settings);
                let ops = row_ops(&vt.frame().rows[0], size(px(8.), px(16.)), None, window);
                let runs: Vec<_> = ops.iter().filter_map(|op| match op {
                    RowOp::Text { x, line } => Some((*x, line.text.as_ref())),
                    _ => None,
                }).collect();
                assert_eq!(runs, vec![(0, "界"), (2, "->"), (4, "😀"), (6, "=>"), (8, "中"), (10, "!=x")]);
            }
        }).unwrap();
        crate::settings::set((*original).clone());
    }

    struct Empty;
    impl gpui::Render for Empty {
        fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
            gpui::div()
        }
    }

    #[gpui::test]
    fn missing_icons_render_as_text_at_every_position(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Empty);
        window.update(cx, |_, window, _| {
            for missing in ['\u{f557}', '\u{f85a}'] {
                assert!(super::icon_glyph(missing).is_none());
                assert!(super::icon_glyph('\u{f10d}').is_some());
                for (underline, strike) in [(false, false), (true, false), (false, true), (true, true)] {
                    for text in [format!("{missing}a\u{f10d}"), format!("\u{f10d}{missing}a"), format!("a\u{f10d}{missing}")] {
                        let row: Vec<_> = text.chars().map(|c| crate::vt::Cell {
                            text: c.to_string(), underline, strike, ..Default::default()
                        }).collect();
                        let ops = super::row_ops(&row, gpui::size(gpui::px(8.0), gpui::px(16.0)), None, window);
                        let rendered: String = ops.iter().filter_map(|op| match op {
                            super::RowOp::Text { line, .. } => Some(line.text.as_ref()),
                            _ => None,
                        }).collect();
                        assert!(rendered.contains(missing), "{text:?}, underline={underline}, strike={strike}");
                        assert!(rendered.contains('\u{f10d}'));
                        assert!(!ops.iter().any(|op| matches!(op, super::RowOp::Icon { .. })));
                        let positions: Vec<_> = ops.iter().filter_map(|op| match op {
                            super::RowOp::Text { x, line } => { assert!(!line.text.is_empty()); Some(*x) }
                            super::RowOp::Icon { x, .. } => Some(*x),
                            _ => None,
                        }).collect();
                        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
                    }
                }
            }
        }).unwrap();
    }

    #[gpui::test]
    fn icons_available_in_the_terminal_font_stay_in_one_text_run(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Empty);
        window.update(cx, |_, window, _| {
            // The test text system supplies every glyph in the requested font.
            for (bold, italic) in [(false, false), (true, false), (false, true)] {
                for text in ["\u{f1c0}\u{f0e7} 99.6%", "\u{f0e4} 54 t/s", "\u{f233} \u{f0e7}"] {
                    let row: Vec<_> = text.chars().map(|c| crate::vt::Cell {
                        text: c.to_string(), bold, italic, ..Default::default()
                    }).collect();
                    let ops = super::row_ops(&row, gpui::size(gpui::px(8.0), gpui::px(16.0)), None, window);
                    assert_eq!(ops.len(), 1, "{text:?}");
                    let super::RowOp::Text { x, line } = &ops[0] else { panic!("configured font was bypassed") };
                    assert_eq!(*x, 0);
                    assert_eq!(line.text.as_ref(), text);
                }
            }
        }).unwrap();
    }

    #[gpui::test]
    fn private_use_rows_always_advance(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Empty);
        window.update(cx, |_, window, _| {
            for code in (0xe000..=0xf8ff).chain(0xf0000..=0xf0fff) {
                let text = char::from_u32(code).unwrap().to_string();
                for decorated in [false, true] {
                    let row = [crate::vt::Cell { text: text.clone(), underline: decorated, strike: decorated, ..Default::default() }];
                    let ops = super::row_ops(&row, gpui::size(gpui::px(8.0), gpui::px(16.0)), None, window);
                    assert_eq!(ops.iter().filter(|op| !matches!(op, super::RowOp::Decoration { .. })).count(), 1, "U+{code:X}");
                    match &ops[0] {
                        super::RowOp::Text { x, line } => { assert_eq!(*x, 0); assert_eq!(line.text.as_ref(), text); }
                        super::RowOp::Icon { x, .. } => assert_eq!(*x, 0),
                        super::RowOp::Sprite { x, text: rendered, .. } => { assert_eq!(*x, 0); assert_eq!(*rendered, text); }
                        _ => panic!("PUA cell was not rendered: U+{code:X}"),
                    }
                }
            }
        }).unwrap();
    }

    #[test]
    fn clipboard_tiff_and_bmp_become_png() {
        use super::{paste_image_bytes, ImageFormat};
        let original = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(2, 3, image::Rgba([12, 34, 56, 255])));
        for (source, format) in [(image::ImageFormat::Tiff, ImageFormat::Tiff), (image::ImageFormat::Bmp, ImageFormat::Bmp)] {
            let mut encoded = std::io::Cursor::new(Vec::new());
            original.write_to(&mut encoded, source).unwrap();
            let (format, bytes) = paste_image_bytes(format, encoded.get_ref()).unwrap();
            assert_eq!(format, ImageFormat::Png);
            assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Png);
            assert_eq!(image::load_from_memory(&bytes).unwrap().to_rgba8(), original.to_rgba8());
        }
        assert!(paste_image_bytes(ImageFormat::Tiff, b"broken").is_none());
        let (_, bytes) = paste_image_bytes(ImageFormat::Jpeg, b"unchanged").unwrap();
        assert!(matches!(bytes, std::borrow::Cow::Borrowed(_)));
        assert_eq!(&*bytes, b"unchanged");
    }

    #[test]
    fn a_titles_spinner_is_not_part_of_it() {
        use super::shown_title;
        assert_eq!(shown_title("\u{2733} Fix the tests"), "Fix the tests", "Claude Code's");
        assert_eq!(shown_title("\u{280b} working"), "working", "braille");
        assert_eq!(shown_title("\u{25d0} \u{2733}  two of them"), "two of them");
        assert_eq!(shown_title("~/Projects/herdr"), "~/Projects/herdr", "a folder keeps its ~");
        assert_eq!(shown_title("\u{03c0} - pi"), "\u{03c0} - pi", "a letter is no spinner");
        assert_eq!(shown_title("\u{2733}"), "\u{2733}", "nothing after it: kept");
        assert_eq!(shown_title("\u{2713} build"), "\u{2713} build", "a status icon stays");
        assert_eq!(shown_title("\u{2717} build"), "\u{2717} build");
    }

    #[test]
    fn a_spinner_after_a_short_prefix_is_not_part_of_it() {
        use super::shown_title;
        assert_eq!(shown_title("\u{03c0} \u{2839} fix the tests"), "\u{03c0} fix the tests", "omp's");
        assert_eq!(shown_title("\u{03c0} \u{2827} fix the tests"), "\u{03c0} fix the tests", "every frame alike");
        assert_eq!(shown_title("\u{03c0} \u{2839}"), "\u{03c0}", "nothing after it");
        assert_eq!(shown_title("\u{2839} fix the tests"), "fix the tests", "codex's, in front");
        assert_eq!(shown_title("\u{2733} Fix the tests"), "Fix the tests", "Claude Code's");
        assert_eq!(shown_title("repo \u{00b7} branch"), "repo \u{00b7} branch", "a middle dot between words stays");
        assert_eq!(shown_title("\u{03c0} \u{00b7} task"), "\u{03c0} \u{00b7} task", "only braille after a prefix");
        assert_eq!(shown_title("herdr \u{2839} task"), "herdr \u{2839} task", "a word is no prefix");
        assert_eq!(shown_title("\u{2839}"), "\u{2839}", "only a spinner: kept");
        assert_eq!(shown_title("\u{2839} \u{2838}"), "\u{2839} \u{2838}");
    }

    use super::key_bytes;
    use crate::vt::Vt;
    use gpui::{KeyDownEvent, Keystroke, Modifiers};

    #[test]
    fn mouse_modifiers_reach_clicks_drags_and_wheels_in_each_encoding() {
        use ghostty_sys::*;
        let size = (80, 24, 10.0, 20.0);
        for mode in [0, 1005, 1006, 1015, 1016] {
            for (mods, bits) in [
                (Modifiers::default(), 0),
                (Modifiers { shift: true, ..Modifiers::default() }, 4),
                (Modifiers { alt: true, ..Modifiers::default() }, 8),
                (Modifiers { control: true, ..Modifiers::default() }, 16),
                (Modifiers { shift: true, alt: true, control: true, ..Modifiers::default() }, 28),
            ] {
                let mut vt = Vt::new(80, 24);
                vt.write(b"\x1b[?1002h");
                if mode != 0 {
                    vt.write(format!("\x1b[?{mode}h").as_bytes());
                }
                let expected = |button: u8, release, x: u8| match mode {
                    1006 => format!("\x1b[<{};{};2{}", button + bits, x / 10 + 1, if release { 'm' } else { 'M' }).into_bytes(),
                    1016 => format!("\x1b[<{};{x};25{}", button + bits, if release { 'm' } else { 'M' }).into_bytes(),
                    1015 => format!("\x1b[{};{};2M", if release { 3 } else { button } + bits + 32, x / 10 + 1).into_bytes(),
                    _ => vec![0x1b, b'[', b'M', if release { 3 } else { button } + bits + 32, x / 10 + 33, 34],
                };
                for (action, button, release, x) in [
                    (GHOSTTY_MOUSE_ACTION_PRESS, 0, false, 15),
                    (GHOSTTY_MOUSE_ACTION_MOTION, 32, false, 25),
                    (GHOSTTY_MOUSE_ACTION_RELEASE, 0, true, 25),
                ] {
                    assert_eq!(
                        vt.encode_mouse(action, Some(GHOSTTY_MOUSE_BUTTON_LEFT), super::mouse_mods(mods), x as f32, 25.0, size, true),
                        expected(button, release, x),
                        "mode {mode}, modifiers {bits}, action {action}",
                    );
                }
                let wheels = super::scroll_mouse_bytes(&mut vt, gpui::point(1, 1), mods, 15.0, 25.0, size);
                assert_eq!(wheels, [expected(64, false, 15), expected(66, false, 15)].concat(), "mode {mode}, modifiers {bits}");
            }
        }
    }

    #[test]
    fn scroll_speed_accumulates_wheel_and_trackpad_remainders_in_mouse_reports() {
        use gpui::{point, px, size, ScrollDelta, TouchPhase};
        let cell = size(px(10.0), px(20.0));
        for (delta, expected) in [
            (ScrollDelta::Lines(point(0.0, 1.0)), if cfg!(target_os = "macos") { vec![1, 2, 1, 2] } else { vec![0, 1, 0, 1] }),
            (ScrollDelta::Pixels(point(px(0.0), px(10.0))), vec![0, 0, 0, 1]),
        ] {
            let mut scrolled = point(0.0, 0.0);
            let mut vt = Vt::new(80, 24);
            vt.write(b"\x1b[?1000h\x1b[?1006h");
            for count in expected {
                let steps = super::scroll_delta_steps(&mut scrolled, delta, TouchPhase::Moved, cell, 80, 24, 0.5);
                assert_eq!(steps, point(0, count));
                assert_eq!(super::scroll_mouse_bytes(&mut vt, steps, Modifiers::default(), 15.0, 25.0, (80, 24, 10.0, 20.0)),
                    b"\x1b[<64;2;2M".repeat(count as usize));
            }
        }
        // Ghostty's multiplier affects the vertical axis only.
        let mut scrolled = point(0.0, 0.0);
        assert_eq!(super::scroll_delta_steps(&mut scrolled, ScrollDelta::Lines(point(1.0, 0.0)), TouchPhase::Moved, cell, 80, 24, 0.5), point(1, 0));
        assert_eq!(super::scroll_delta_steps(&mut scrolled, ScrollDelta::Pixels(point(px(10.0), px(-40.0))), TouchPhase::Moved, cell, 80, 24, 0.5), point(1, -1));
    }

    #[test]
    fn adjusted_rows_split_odd_pixels_like_ghostty() {
        assert_eq!(super::adjusted_cell_height(20.0, 20.0, 0.1, 1.3), (26.0, 3.0));
        assert_eq!(super::adjusted_cell_height(21.0, 21.0, 0.1, 2.0), (42.0, 11.0));
        assert_eq!(super::adjusted_cell_height(21.0, 21.0, -0.1, 2.0), (42.0, 10.0));
        assert_eq!(super::adjusted_cell_height(21.0, 21.0, 0.1, 0.8), (17.0, -2.0));
    }

    #[test]
    fn touchpad_moves_add_up_to_whole_lines() {
        use gpui::TouchPhase::*;
        let mut s = 0.0;
        assert_eq!(super::scroll_steps(&mut s, Started, 0.0, 40.0), 0);
        let total: i32 = (0..12).map(|_| super::scroll_steps(&mut s, Moved, 0.25, 40.0)).sum();
        assert_eq!(total, 3, "twelve quarter lines: not twelve lines");
        assert_eq!(super::scroll_steps(&mut s, Started, 0.0, 40.0), 0);
        assert_eq!(super::scroll_steps(&mut s, Moved, -0.5, 40.0), 0, "a new gesture forgets the last one's leftover");
        assert_eq!(super::scroll_steps(&mut s, Moved, -0.6, 40.0), -1);
    }

    #[test]
    fn horizontal_and_vertical_scroll_report_sgr_wheel_buttons() {
        use gpui::{point, px, size, ScrollDelta, TouchPhase};
        let mut vt = Vt::new(80, 24);
        vt.write(b"\x1b[?1000h\x1b[?1006h");
        let cell = size(px(10.0), px(20.0));
        let mut scrolled = point(0.0, 0.0);
        for (delta, expected) in [
            (point(10.0, 0.0), b"\x1b[<66;2;2M".as_slice()),
            (point(-10.0, 0.0), b"\x1b[<67;2;2M".as_slice()),
            (point(0.0, 20.0), b"\x1b[<64;2;2M".as_slice()),
            (point(0.0, -20.0), b"\x1b[<65;2;2M".as_slice()),
            (point(-10.0, 20.0), b"\x1b[<64;2;2M\x1b[<67;2;2M".as_slice()),
        ] {
            let steps = super::scroll_delta_steps(&mut scrolled, ScrollDelta::Pixels(point(px(delta.x), px(delta.y))), TouchPhase::Moved, cell, 80, 24, 1.0);
            assert_eq!(super::scroll_mouse_bytes(&mut vt, steps, Modifiers::default(), 15.0, 25.0, (80, 24, 10.0, 20.0)), expected);
        }
        let steps = super::scroll_delta_steps(&mut scrolled, ScrollDelta::Lines(point(1.0, -1.0)), TouchPhase::Moved, cell, 80, 24, 1.0);
        let count = if cfg!(target_os = "macos") { 3 } else { 1 };
        assert_eq!(steps, point(1, -count));
        assert_eq!(super::scroll_mouse_bytes(&mut vt, steps, Modifiers::default(), 15.0, 25.0, (80, 24, 10.0, 20.0)), [b"\x1b[<65;2;2M".repeat(count as usize), b"\x1b[<66;2;2M".to_vec()].concat());
    }

    #[test]
    fn scroll_axes_accumulate_independently_and_reset_together() {
        use gpui::{point, px, size, ScrollDelta, TouchPhase::*};
        let mut scrolled = point(0.0, 0.0);
        let mut steps = |phase, x, y| super::scroll_delta_steps(&mut scrolled, ScrollDelta::Pixels(point(px(x), px(y))), phase, size(px(10.0), px(20.0)), 80, 24, 1.0);
        assert_eq!(steps(Moved, 6.0, 8.0), point(0, 0));
        assert_eq!(steps(Moved, 5.0, 8.0), point(1, 0));
        assert_eq!(steps(Moved, 0.0, 8.0), point(0, 1));
        assert_eq!(steps(Started, 0.0, 0.0), point(0, 0));
        assert_eq!(steps(Moved, -9.0, -19.0), point(0, 0));
        assert_eq!(steps(Moved, -2.0, -2.0), point(-1, -1));
        assert_eq!(steps(Ended, 100.0, 100.0), point(0, 0));
    }

    #[test]
    fn macos_wheel_events_scroll_as_in_ghostty() {
        use super::macos_wheel_steps as steps;
        assert_eq!(steps(0.1), 3, "a slow notch");
        assert_eq!(steps(-0.1), -3);
        assert_eq!(steps(1.5), 4, "a fast spin's tick, its half line dropped");
        assert_eq!(steps(0.0), 0);
    }

    #[test]
    fn the_scroll_thumb_maps_the_viewport_into_its_track() {
        use super::scrollbar_thumb as thumb;
        // No scrollback: no thumb.
        assert_eq!(thumb(40, 0, 40, 100.0, 4.0), None);
        // Half the scrollable area visible: a half-height thumb at the top.
        assert_eq!(thumb(80, 0, 40, 100.0, 4.0), Some((0.0, 50.0)));
        // At the bottom it reaches the track's end.
        assert_eq!(thumb(80, 40, 40, 100.0, 4.0), Some((50.0, 50.0)));
        // A huge scrollback still leaves a grabbable thumb.
        assert_eq!(thumb(10_000, 0, 40, 100.0, 4.0), Some((0.0, 4.0)));
    }

    #[test]
    fn scrollbar_lane_survives_zero_and_small_padding_without_resizing() {
        use gpui::{point, px, size, Bounds};
        let bounds = Bounds::new(point(px(20.0), px(30.0)), size(px(400.0), px(200.0)));
        for padding in [0.0, 1.0, 2.0, 14.0] {
            for remainder in [0.0, 0.5, 7.0] {
                let origin = bounds.origin + point(px(padding), px(padding));
                let width = px(400.0 - padding * 2.0 - remainder);
                let lane = super::scrollbar_lane(bounds, origin, width, px(160.0));
                assert!(lane.size.width >= px(8.0));
                assert_eq!(lane.origin.x + lane.size.width, px(420.0));
                assert_eq!(lane.origin.y, origin.y);
                assert_eq!(lane.size.height, px(160.0));
            }
        }
    }

    #[test]
    fn track_click_centers_the_thumb_and_preserves_a_thumb_grab() {
        use super::{scrollbar_grab_at as grab, scrollbar_row_at as row_at, scrollbar_thumb as thumb};
        let (top, len) = thumb(1000, 800, 40, 100.0, 4.0).unwrap();
        assert_eq!(grab(top, len, top + 1.0), 1.0);
        let offset = grab(top, len, 50.0);
        assert_eq!(offset, len / 2.0);
        assert_eq!(row_at(1000, 40, 100.0, 4.0, 50.0 - offset), 480);
        assert_eq!(row_at(1000, 40, 100.0, 4.0, -offset), 0);
        assert_eq!(row_at(1000, 40, 100.0, 4.0, 100.0 - offset), 960);
    }

    #[test]
    fn a_scroll_thumb_drag_round_trips_to_a_row() {
        use super::{scrollbar_row_at as row_at, scrollbar_thumb as thumb};
        let (track, min) = (100.0, 4.0);
        // The track's ends are the scrollback's ends.
        assert_eq!(row_at(80, 40, track, min, 0.0), 0);
        assert_eq!(row_at(80, 40, track, min, track), 40);
        // A thumb's painted top reads back as its own offset.
        let (top, _) = thumb(80, 25, 40, track, min).unwrap();
        assert_eq!(row_at(80, 40, track, min, top), 25);
    }

    #[test]
    #[cfg(not(windows))]
    fn dropped_paths_are_typed_as_the_shell_reads_them() {
        let q = |v: &[&str]| super::quote_paths(v.iter().map(|s| s.to_string()));
        assert_eq!(q(&["/tmp/shot.png"]), "/tmp/shot.png ");
        assert_eq!(q(&["/tmp/my shot.png", "/a/b"]), "'/tmp/my shot.png' /a/b ");
        assert_eq!(q(&["/tmp/it's.png"]), "'/tmp/it'\\''s.png' ");
    }

    #[test]
    #[cfg(not(windows))]
    fn a_screenshot_thumbnail_is_staged_where_a_pane_can_read_it() {
        use super::{is_temporary_screenshot, stage_temporary_screenshot};
        let root = std::env::temp_dir().join(format!("herdr-drop-test-{}", std::process::id()));
        let thumbnail = root.join("T/TemporaryItems/NSIRD_screencaptureui_vKTdfp/Screenshot 2026-10-16 at 2.09.54 PM.png");
        std::fs::create_dir_all(thumbnail.parent().unwrap()).unwrap();
        std::fs::write(&thumbnail, b"\x89PNG\r\n\x1a\nrest").unwrap();
        assert!(is_temporary_screenshot(&thumbnail));
        let staged = stage_temporary_screenshot(std::slice::from_ref(&thumbnail)).expect("staged");
        assert_eq!(staged.len(), 1);
        assert!(staged[0].starts_with(std::env::temp_dir().join("herdr-drops")));
        assert_ne!(staged[0], thumbnail);
        assert_eq!(std::fs::read(&staged[0]).unwrap(), b"\x89PNG\r\n\x1a\nrest");
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_file(&staged[0]).ok();
    }

    #[test]
    #[cfg(not(windows))]
    fn other_drops_are_left_alone() {
        use super::{is_temporary_screenshot, stage_temporary_screenshot};
        // A saved screenshot is readable by the pane's processes.
        assert!(!is_temporary_screenshot(&std::path::PathBuf::from("/Users/me/Desktop/Screenshot.png")));
        // A look-alike directory, the wrong parent, and a relative path.
        assert!(!is_temporary_screenshot(&std::path::PathBuf::from("/T/TemporaryItems/NSIRDx/a.png")));
        assert!(!is_temporary_screenshot(&std::path::PathBuf::from("/T/Items/NSIRD_screencaptureui_x/a.png")));
        assert!(!is_temporary_screenshot(&std::path::PathBuf::from("TemporaryItems/NSIRD_x/a.png")));
        // One file at a time: a multi-file drop keeps its paths.
        let many = vec![std::path::PathBuf::from("/a.png"), std::path::PathBuf::from("/b.png")];
        assert!(stage_temporary_screenshot(&many).is_none());
        // A file that is not an image is not staged either.
        let root = std::env::temp_dir().join(format!("herdr-other-drop-test-{}", std::process::id()));
        let notes = root.join("T/TemporaryItems/NSIRD_x/notes.txt");
        std::fs::create_dir_all(notes.parent().unwrap()).unwrap();
        std::fs::write(&notes, b"hello").unwrap();
        assert!(stage_temporary_screenshot(std::slice::from_ref(&notes)).is_none());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn copied_files_paste_as_files_not_their_bare_path_text() {
        use gpui::{ClipboardEntry, ClipboardItem, ExternalPaths};
        let shot = std::path::PathBuf::from("/Users/me/Library/Application Support/clip/file-1.png");
        let item = ClipboardItem {
            entries: vec![
                ClipboardEntry::ExternalPaths(ExternalPaths(smallvec::smallvec![shot.clone()])),
                ClipboardItem::new_string(shot.to_string_lossy().into_owned()).entries.remove(0),
            ],
        };
        assert_eq!(super::copied_files(&item), Some(vec![shot]));
        assert_eq!(super::copied_files(&ClipboardItem::new_string("hello".into())), None);
    }

    /// A key as the OS hands it over: "shift-;" with what it typed (":"), as
    /// GPUI reports it on Linux and macOS.
    fn press(spec: &str, typed: Option<&str>) -> KeyDownEvent {
        let mut parts: Vec<&str> = spec.split('-').collect();
        let key = parts.pop().unwrap_or_default();
        let key = if key.is_empty() { "-" } else { key };
        let has = |m: &str| parts.contains(&m);
        KeyDownEvent {
            keystroke: Keystroke {
                modifiers: Modifiers { control: has("ctrl"), alt: has("alt"), shift: has("shift"), platform: has("cmd"), function: false },
                key: key.into(),
                key_char: typed.map(str::to_owned),
                #[cfg(target_os = "macos")]
                unshifted_key: None,
                #[cfg(target_os = "macos")]
                option_side: None,
            },
            is_held: false,
            prefer_character_input: false,
        }
    }

    #[test]
    fn ctrl_v_clipboard_text_follows_platform_paste_convention() {
        let mut vt = Vt::new(20, 3);
        assert_eq!(super::paste_image_fallback(&mut vt, None).unwrap(), b"\x16");
        for bracketed in [false, true] {
            vt.write(if bracketed { b"\x1b[?2004h" } else { b"\x1b[?2004l" });
            let bytes = super::paste_image_fallback(&mut vt, Some("paste-probe")).unwrap();
            let expected = if cfg!(windows) { vt.paste_bytes("paste-probe") } else { vec![0x16] };
            assert_eq!(bytes, expected);
        }
    }

    #[cfg(target_os = "macos")]
    static OPTION_AS_ALT_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    #[cfg(target_os = "macos")]
    fn option_as_alt_encodes_legacy_and_kitty_shortcuts() {
        let _guard = OPTION_AS_ALT_TEST_LOCK.lock().unwrap();
        gpui_macos::set_option_as_alt(Some(gpui_macos::OptionAsAlt::Both));
        let mut vt = Vt::new(20, 3);
        for (key, text, bytes) in [("alt-p", "p", b"\x1bp"), ("alt-e", "e", b"\x1be"), ("alt-b", "b", b"\x1bb")] {
            assert_eq!(key_bytes(&mut vt, &press(key, Some(text))).unwrap(), bytes);
        }
        vt.write(b"\x1b[>1u");
        assert_eq!(key_bytes(&mut vt, &press("alt-e", Some("e"))).unwrap(), b"\x1b[101;3u");
        vt.write(b"\x1b[<u");
        gpui_macos::set_option_as_alt(Some(gpui_macos::OptionAsAlt::None));
        assert_eq!(key_bytes(&mut vt, &press("alt-p", Some("π"))).unwrap(), "π".as_bytes());
        for setup in [b"".as_slice(), b"\x1b[>1u"] {
            let mut vt = Vt::new(20, 3);
            vt.write(setup);
            for (key, text) in [
                ("alt-shift-2", "@"), ("alt-l", "@"), ("alt-5", "["),
                ("alt-6", "]"), ("alt-7", "|"), ("alt-8", "{"),
                ("alt-9", "}"), ("alt-shift-7", "\\"), ("alt-n", "~"),
            ] {
                assert_eq!(key_bytes(&mut vt, &press(key, Some(text))).unwrap(), text.as_bytes(), "{key}, mode={setup:?}");
            }
            assert_eq!(key_bytes(&mut vt, &press("alt-left", None)).unwrap(), b"\x1b[1;3D");
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn option_sides_encode_shortcuts_and_native_text() {
        use gpui::OptionSide;
        use gpui_macos::OptionAsAlt;
        let _guard = OPTION_AS_ALT_TEST_LOCK.lock().unwrap();
        for setting in [OptionAsAlt::Left, OptionAsAlt::Right] {
            gpui_macos::set_option_as_alt(Some(setting));
            for side in [OptionSide::Left, OptionSide::Right, OptionSide::Both] {
                let as_alt = side == OptionSide::Both || matches!((setting, side), (OptionAsAlt::Left, OptionSide::Left) | (OptionAsAlt::Right, OptionSide::Right));
                for kitty in [false, true] {
                    let mut vt = Vt::new(20, 3);
                    if kitty { vt.write(b"\x1b[>1u"); }
                    for native in ["π", "@"] {
                        let mut event = press("alt-p", Some(if as_alt { "p" } else { native }));
                        event.keystroke.option_side = Some(side);
                        let expected = if as_alt {
                            if kitty { b"\x1b[112;3u".as_slice() } else { b"\x1bp".as_slice() }
                        } else { native.as_bytes() };
                        assert_eq!(key_bytes(&mut vt, &event).unwrap(), expected);
                        // Shortcut-prefix replay must retain the original Option side.
                        let mut replay = event.clone();
                        replay.prefer_character_input = true;
                        assert_eq!(key_bytes(&mut vt, &replay).unwrap(), expected);
                    }
                    let mut arrow = press("alt-left", None);
                    arrow.keystroke.option_side = Some(side);
                    assert_eq!(key_bytes(&mut vt, &arrow).unwrap(), b"\x1b[1;3D");
                }
            }
        }
        gpui_macos::set_option_as_alt(Some(OptionAsAlt::None));
    }

    #[test]
    fn replayed_shortcut_prefixes_keep_terminal_encoding() {
        let modes: [(&[u8], &[u8], &[u8]); 6] = [
            (b"", b"\x0b", b"a"),
            (b"\x1b[>1u", b"\x1b[107;5u", b"a"),
            (b"\x1b[>9u", b"\x1b[107;5u", b"\x1b[97u"),
            (b"\x1b[?9001h", b"\x0b", b"a"),
            (b"\x1b[?9001h\x1b[>1u", b"\x1b[107;5u", b"a"),
            (b"\x1b[?9001h\x1b[>9u", b"\x1b[107;5u", b"\x1b[97u"),
        ];
        for (setup, control_k, letter_a) in modes {
            let mut vt = Vt::new(20, 3);
            vt.write(setup);
            // replay_pending_input clones the original keystroke and sets
            // prefer_character_input, even for non-character shortcuts.
            for (spec, text, expected) in [
                ("ctrl-k", None, control_k),
                ("ctrl-k", Some("k"), control_k),
                ("a", Some("a"), letter_a),
            ] {
                let mut replay = press(spec, text);
                replay.prefer_character_input = true;
                assert_eq!(key_bytes(&mut vt, &replay).as_deref(), Some(expected), "{spec}");
            }
        }
    }

    /// Every row is what Ghostty sends for that key in that mode. A change in
    /// how we describe keys to libghostty shows up here, not in someone's
    /// editor.
    #[test]
    fn keys_send_what_ghostty_sends() {
        #[cfg(target_os = "macos")]
        let _guard = OPTION_AS_ALT_TEST_LOCK.lock().unwrap();
        #[cfg(target_os = "macos")]
        gpui_macos::set_option_as_alt(Some(gpui_macos::OptionAsAlt::None));
        // Canopy keeps native Option text on macOS (libghostty's default
        // option-as-alt=false); other platforms prefix an unconsumed Alt.
        const ALT_B: &[u8] = if cfg!(target_os = "macos") { b"b" } else { b"\x1bb" };
        const KITTY_ALT_B: &[u8] = if cfg!(target_os = "macos") { b"b" } else { b"\x1b[98;3u" };
        const KEYS: &[(&str, Option<&str>, &[u8], &[u8], &[u8])] = &[
            // key, typed, plain, kitty disambiguate (>1u, Neovim), kitty report-all (>9u)
            ("a", Some("a"), b"a", b"a", b"\x1b[97u"),
            ("shift-a", Some("A"), b"A", b"A", b"\x1b[97;2u"),
            ("shift-;", Some(":"), b":", b":", b"\x1b[59;2u"),
            ("shift-:", Some(":"), b":", b":", b"\x1b[59;2u"),
            ("shift-1", Some("!"), b"!", b"!", b"\x1b[49;2u"),
            ("space", Some(" "), b" ", b" ", b"\x1b[32u"),
            ("ctrl-c", None, b"\x03", b"\x1b[99;5u", b"\x1b[99;5u"),
            ("ctrl-[", None, b"\x1b", b"\x1b[91;5u", b"\x1b[91;5u"),
            // GPUI strips Shift from punctuation; control text is absent.
            ("ctrl-_", None, b"\x1f", b"\x1b[45;6u", b"\x1b[45;6u"),
            ("ctrl--", None, b"\x1f", b"\x1b[45;5u", b"\x1b[45;5u"),
            // Also accept backends that retain the physical minus and Shift.
            ("ctrl-shift--", None, b"\x1f", b"\x1b[45;6u", b"\x1b[45;6u"),
            ("ctrl-/", None, b"\x1f", b"\x1b[47;5u", b"\x1b[47;5u"),
            ("ctrl-i", None, b"\t", b"\x1b[105;5u", b"\x1b[105;5u"),
            ("ctrl-m", None, b"\r", b"\x1b[109;5u", b"\x1b[109;5u"),
            ("ctrl-]", None, b"\x1d", b"\x1b[93;5u", b"\x1b[93;5u"),
            ("ctrl-\\", None, b"\x1c", b"\x1b[92;5u", b"\x1b[92;5u"),
            ("ctrl-space", None, b"\x00", b"\x1b[32;5u", b"\x1b[32;5u"),
            ("alt-b", Some("b"), ALT_B, KITTY_ALT_B, b"\x1b[98;3u"),
            ("alt-b", Some("∫"), "∫".as_bytes(), "∫".as_bytes(), b"\x1b[98;3u"),
            ("alt-s", Some("\u{df}"), "\u{df}".as_bytes(), "\u{df}".as_bytes(), b"\x1b[115;3u"),
            ("escape", None, b"\x1b", b"\x1b[27u", b"\x1b[27u"),
            ("enter", None, b"\r", b"\r", b"\x1b[13u"),
            ("shift-enter", None, b"\x1b[27;2;13~", b"\x1b[13;2u", b"\x1b[13;2u"),
            ("tab", None, b"\t", b"\t", b"\x1b[9u"),
            ("shift-tab", None, b"\x1b[Z", b"\x1b[9;2u", b"\x1b[9;2u"),
            ("backspace", None, b"\x7f", b"\x7f", b"\x1b[127u"),
            ("up", None, b"\x1b[A", b"\x1b[A", b"\x1b[A"),
            ("ctrl-left", None, b"\x1b[1;5D", b"\x1b[1;5D", b"\x1b[1;5D"),
            ("f1", None, b"\x1bOP", b"\x1b[P", b"\x1b[P"),
            ("f5", None, b"\x1b[15~", b"\x1b[15~", b"\x1b[15~"),
        ];
        let modes: [(&str, &[u8]); 3] = [("plain", b""), ("kitty >1u", b"\x1b[>1u"), ("kitty >9u", b"\x1b[>9u")];
        let mut wrong = Vec::new();
        for (m, (name, setup)) in modes.iter().enumerate() {
            for (spec, typed, plain, dis, all) in KEYS {
                let mut vt = Vt::new(20, 3);
                vt.write(setup);
                let want: &[u8] = [*plain, *dis, *all][m];
                let got = key_bytes(&mut vt, &press(spec, *typed)).unwrap_or_default();
                if got != want {
                    wrong.push(format!("{name:10} {spec:12} sent {:?}, Ghostty sends {:?}", String::from_utf8_lossy(&got), String::from_utf8_lossy(want)));
                }
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    #[test]
    fn minus_control_aliases_respect_modify_other_keys() {
        for (spec, typed, modified) in [
            ("ctrl--", None, b"\x1b[27;5;45~".as_slice()),
            ("ctrl--", Some("-"), b"\x1b[27;5;45~"),
            ("ctrl-_", None, b"\x1b[27;6;95~"),
            ("ctrl-_", Some("_"), b"\x1b[27;6;95~"),
            ("ctrl-shift--", None, b"\x1b[27;6;95~"),
            ("ctrl-shift--", Some("_"), b"\x1b[27;6;95~"),
        ] {
            for (setup, expected) in [
                (b"".as_slice(), b"\x1f".as_slice()),
                (b"\x1b[>4;1m", b"\x1f"),
                (b"\x1b[>4;2m", modified),
                (b"\x1b[>4;2m\x1b[>4;0m", b"\x1f"),
            ] {
                let mut vt = Vt::new(20, 3);
                vt.write(setup);
                assert_eq!(key_bytes(&mut vt, &press(spec, typed)).as_deref(), Some(expected), "{spec}, typed={typed:?}, setup={setup:?}");
            }
        }
    }

    #[test]
    fn control_aliases_respect_modify_other_keys() {
        for (setup, expected) in [
            (b"".as_slice(), [b"\x1b".as_slice(), b"\t", b"\r"]),
            (b"\x1b[>4;2m".as_slice(), [b"\x1b[27;5;91~".as_slice(), b"\x1b[27;5;105~", b"\x1b[27;5;109~"]),
            (b"\x1b[>4;2m\x1b[>4;0m".as_slice(), [b"\x1b".as_slice(), b"\t", b"\r"]),
            (b"\x1b[>4;1m".as_slice(), [b"\x1b".as_slice(), b"\t", b"\r"]),
            (b"\x1b[>1u".as_slice(), [b"\x1b[91;5u".as_slice(), b"\x1b[105;5u", b"\x1b[109;5u"]),
            (b"\x1b[>4;2m\x1b[>1u".as_slice(), [b"\x1b[91;5u".as_slice(), b"\x1b[105;5u", b"\x1b[109;5u"]),
        ] {
            let mut vt = Vt::new(20, 3);
            vt.write(setup);
            for (spec, want) in ["ctrl-[", "ctrl-i", "ctrl-m"].into_iter().zip(expected) {
                assert_eq!(key_bytes(&mut vt, &press(spec, None)).as_deref(), Some(want), "{spec}, setup={setup:?}");
            }
        }
    }

    /// Without Kitty, Windows' ConPTY drops Shift+Enter as Ghostty sends it;
    /// a win32-input-mode request (even split across reads) sends modified
    /// Enter as a native key event instead.
    #[test]
    fn enter_with_a_modifier_goes_as_a_windows_key_event_when_the_program_asks() {
        let mut vt = Vt::new(20, 3);
        let send = |vt: &mut Vt, spec| String::from_utf8(key_bytes(vt, &press(spec, None)).unwrap()).unwrap();
        assert_eq!(send(&mut vt, "shift-enter"), "\x1b[27;2;13~");
        vt.write(b"\x1b[?90");
        vt.write(b"01h");
        assert_eq!(send(&mut vt, "shift-enter"), "\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_");
        assert_eq!(send(&mut vt, "ctrl-enter"), "\x1b[13;28;10;1;8;1_\x1b[13;28;10;0;8;1_");
        assert_eq!(send(&mut vt, "enter"), "\r");
        vt.write(b"\x1b[?9001l");
        assert_eq!(send(&mut vt, "shift-enter"), "\x1b[27;2;13~");
    }

    #[test]
    fn escape_keeps_the_next_key_separate_in_each_keyboard_mode() {
        for flags in [0, 1, 9] {
            for win32 in [false, true] {
                let mut vt = Vt::new(20, 3);
                if win32 { vt.write(b"\x1b[?9001h"); }
                vt.write(format!("\x1b[>{flags}u").as_bytes());
                let escape: &[u8] = if flags != 0 {
                    b"\x1b[27u".as_slice()
                } else if win32 {
                    b"\x1b[27;1;27;1;0;1_\x1b[27;1;27;0;0;1_"
                } else {
                    b"\x1b"
                };
                for (next, text, expected) in [
                    ("ctrl-c", None, if flags == 0 { b"\x03".as_slice() } else { b"\x1b[99;5u" }),
                    ("ctrl-c", Some("c"), if flags == 0 { b"\x03".as_slice() } else { b"\x1b[99;5u" }),
                    ("a", Some("a"), if flags & 8 == 0 { b"a".as_slice() } else { b"\x1b[97u" }),
                    ("space", Some(" "), if flags & 8 == 0 { b" ".as_slice() } else { b"\x1b[32u" }),
                    ("escape", None, escape),
                ] {
                    assert_eq!(key_bytes(&mut vt, &press("escape", None)).as_deref(), Some(escape), "flags={flags}, win32={win32}");
                    assert_eq!(key_bytes(&mut vt, &press(next, text)).as_deref(), Some(expected), "flags={flags}, win32={win32}, {next}");
                }
                vt.write(b"\x1b[<u");
                let restored = if win32 { b"\x1b[27;1;27;1;0;1_\x1b[27;1;27;0;0;1_".as_slice() } else { b"\x1b" };
                assert_eq!(key_bytes(&mut vt, &press("escape", None)).as_deref(), Some(restored));
                vt.write(b"\x1b[?9001l");
                assert_eq!(key_bytes(&mut vt, &press("escape", None)).unwrap(), b"\x1b");
            }
        }
        let mut vt = Vt::new(20, 3);
        vt.write(b"\x1b[?9001h");
        for (spec, held) in [("shift-escape", 16), ("ctrl-escape", 8), ("alt-escape", 2)] {
            let expected = format!("\x1b[27;1;27;1;{held};1_\x1b[27;1;27;0;{held};1_");
            assert_eq!(key_bytes(&mut vt, &press(spec, None)).unwrap(), expected.as_bytes());
        }
    }

    #[test]
    fn kitty_input_takes_precedence_over_win32() {
        for flags in 1..=31 {
            for win32_first in [false, true] {
                let mut vt = Vt::new(20, 3);
                if win32_first { vt.write(b"\x1b[?9001h"); }
                vt.write(format!("\x1b[>{flags}u").as_bytes());
                if !win32_first { vt.write(b"\x1b[?9001h"); }
                for (spec, expected) in [
                    ("escape", b"\x1b[27u".as_slice()),
                    ("shift-enter", b"\x1b[13;2u".as_slice()),
                    ("ctrl-enter", b"\x1b[13;5u"),
                    ("alt-enter", b"\x1b[13;3u"),
                ] {
                    assert_eq!(key_bytes(&mut vt, &press(spec, None)).as_deref(), Some(expected), "flags={flags}, win32_first={win32_first}, {spec}");
                }
            }
        }
    }

    #[test]
    fn kitty_input_tracks_terminal_mode_changes() {
        let mut vt = Vt::new(20, 3);
        vt.write(b"\x1b[?9001h");
        let win32 = b"\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_".as_slice();
        let kitty = b"\x1b[13;2u".as_slice();
        for (output, expected) in [
            (b"\x1b[>5u".as_slice(), kitty),
            (b"\x1b[>0u", win32),
            (b"\x1b[<u", kitty),
            (b"\x1b[<u", win32),
            (b"\x1b[=0;1u\x1b[=5;1u\x1b[?9001h", kitty),
            (b"\x1b[?1049h", win32),
            (b"\x1b[?1049l", kitty),
            (b"\x1b[=0;1u", win32),
        ] {
            vt.write(output);
            assert_eq!(key_bytes(&mut vt, &press("shift-enter", None)).as_deref(), Some(expected), "output={output:?}");
        }
    }

    #[test]
    fn scaled_drawing_keeps_the_pty_grid_and_maps_the_pointer_by_the_drawn_cell() {
        let (bounds, cell) = (gpui::size(gpui::px(800.0), gpui::px(480.0)), gpui::size(gpui::px(8.0), gpui::px(16.0)));
        let rest = super::grid_size(bounds, cell);
        for zoom in [0.5, 1.5, 2.0] {
            let _outer = super::Scaled::new(zoom);
            // With a cell that scales exactly, the drawn body holds the same grid as at scale 1.
            let drawn_grid = super::grid_size(gpui::size(bounds.width * zoom, bounds.height * zoom), gpui::size(cell.width * zoom, cell.height * zoom));
            assert_eq!(drawn_grid, rest);
            assert_eq!(super::pad().0, crate::settings::get().terminal_padding[0] * crate::settings::zoom() * zoom);
            // Drawn at `zoom`, the cell is `zoom` times bigger and so is the pixel under the pointer.
            let drawn = gpui::size(cell.width * zoom, cell.height * zoom);
            assert_eq!(super::cell_at((8.0 * zoom * 3.0 + 1.0, 16.0 * zoom * 2.0 + 1.0), drawn), (3, 2));
        }
        assert_eq!(super::pad().0, crate::settings::get().terminal_padding[0] * crate::settings::zoom());
    }

    #[test]
    fn the_grid_is_measured_with_the_cell_as_drawn() {
        // Glyph advances round to whole device pixels per scale: 8.4 px at 1x draws 7.5 px at 0.9x (2x screen).
        let body = gpui::size(gpui::px(1000.0), gpui::px(600.0));
        let (at_one, drawn) = (gpui::size(gpui::px(8.4), gpui::px(17.0)), gpui::size(gpui::px(7.5), gpui::px(15.5)));
        let wide = |cols: u16| 7.5 * cols as f32;
        let drawn_body = gpui::size(body.width * 0.9, body.height * 0.9);
        let _scaled = super::Scaled::new(0.9);
        let pad = 2.0 * super::pad().0;
        // Measured at scale 1, the grid leaves more than a cell empty on screen (the old strip).
        let (old, _) = { let _one = super::Scaled::new(1.0); super::grid_size(body, at_one) };
        assert!(900.0 - pad - wide(old) > 7.5);
        // Measured as drawn, it fills the body to within one cell.
        let (cols, _) = super::grid_size(drawn_body, drawn);
        assert!((0.0..7.5).contains(&(900.0 - pad - wide(cols))));
    }

    #[test]
    fn programs_are_told_the_cell_in_device_pixels() {
        let cell = gpui::size(gpui::px(8.4), gpui::px(21.5));
        assert_eq!(super::device_cell(cell, 1.0), (8, 22));
        assert_eq!(super::device_cell(cell, 2.0), (17, 43));
        assert_eq!(super::device_cell(gpui::size(gpui::px(0.0), gpui::px(0.0)), 2.0), (1, 1));
        assert_eq!(super::display_update(&mut None, &crate::vt::theme(), (17, 43)).unwrap()["cell"], serde_json::json!([17, 43]));
    }

    #[test]
    fn theme_changes_update_core_facts_without_resizing() {
        use crate::vt::{theme, Rgb};
        let mut theme = theme();
        let cell = (9, 18);
        let mut told = None;
        let first = super::display_update(&mut told, &theme, cell).unwrap();
        assert_eq!(first["cell"], serde_json::json!([9, 18]));
        assert!(super::display_update(&mut told, &theme, cell).is_none());

        for background in [Rgb(255, 255, 255), Rgb(23, 25, 29)] {
            theme.bg = background;
            let update = super::display_update(&mut told, &theme, cell)
                .expect("a theme-only change must reach the core");
            assert_eq!(update["bg"], format!("#{:02x}{:02x}{:02x}", background.0, background.1, background.2));
            assert_eq!(update["cell"], first["cell"]);
            assert!(super::display_update(&mut told, &theme, cell).is_none());
        }

        theme.fg = Rgb(1, 2, 3);
        assert_eq!(super::display_update(&mut told, &theme, cell).unwrap()["fg"], "#010203");
        theme.cursor = Rgb(4, 5, 6);
        assert_eq!(super::display_update(&mut told, &theme, cell).unwrap()["cursor"], "#040506");
        assert_eq!(super::display_update(&mut told, &theme, (17, 43)).unwrap()["cell"], serde_json::json!([17, 43]));
        theme.selection_bg = Rgb(7, 8, 9);
        assert!(super::display_update(&mut told, &theme, (17, 43)).is_none(), "local selection colors are not core display facts");
    }

    #[test]
    fn scroll_takes_exactly_one_of_lines_pages_or_to() {
        assert_eq!(scroll_target(&json!({ "lines": -5 })), Ok(ScrollTarget::Lines(-5)));
        assert_eq!(scroll_target(&json!({ "pages": -0.5 })), Ok(ScrollTarget::Pages(-0.5)));
        assert_eq!(scroll_target(&json!({ "to": "top" })), Ok(ScrollTarget::Top));
        assert_eq!(scroll_target(&json!({ "to": "bottom", "terminal": "t1" })), Ok(ScrollTarget::Bottom));
        assert_eq!(scroll_target(&json!({ "lines": null, "to": "top" })), Ok(ScrollTarget::Top), "null is omitted");
    }

    #[test]
    fn scroll_names_missing_and_repeated_targets() {
        let needs_one = "terminal.scroll needs one of lines, pages, to";
        assert_eq!(scroll_target(&json!({})), Err(needs_one.into()));
        assert_eq!(scroll_target(&json!({ "terminal": "t1", "lines": null })), Err(needs_one.into()));
        assert_eq!(scroll_target(&json!({ "lines": 1, "to": "top" })), Err("terminal.scroll takes one of lines, pages, to, not lines and to".into()));
        assert_eq!(scroll_target(&json!({ "lines": 1, "pages": 1, "to": "top" })), Err("terminal.scroll takes one of lines, pages, to, not lines and pages and to".into()));
    }

    #[test]
    fn scroll_rejects_values_the_target_does_not_take() {
        let error = |args: Value| scroll_target(&args).unwrap_err();
        assert_eq!(error(json!({ "lines": 1.5 })), "terminal.scroll lines is not a whole number: 1.5");
        assert_eq!(error(json!({ "lines": "5" })), "terminal.scroll lines is not a whole number: \"5\"");
        assert_eq!(error(json!({ "pages": "half" })), "terminal.scroll pages is not a finite number: \"half\"");
        assert_eq!(error(json!({ "to": "middle" })), "terminal.scroll to is \"top\" or \"bottom\", not \"middle\"");
        assert_eq!(error(json!({ "to": 5 })), "terminal.scroll to is \"top\" or \"bottom\", not 5");
    }

    #[test]
    fn pages_become_whole_lines_of_the_terminals_rows() {
        assert_eq!(pages_to_lines(1.0, 24), 24);
        assert_eq!(pages_to_lines(-1.0, 24), -24);
        assert_eq!(pages_to_lines(-0.5, 24), -12);
        assert_eq!(pages_to_lines(-0.5, 25), -13, "half of an odd row count rounds away from zero");
        assert_eq!(pages_to_lines(0.02, 24), 0);
    }
}
