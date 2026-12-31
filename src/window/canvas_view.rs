// Modified for Canopy.
use super::*;
use crate::menu::{Item, MenuTab};
use crate::canophy;
use crate::canvas::{self, Document};
use canvas::SpaceId;
use gpui::AnimationExt as _;
use std::path::Path;
use ai_elements::{Cell, PORT, PORT_OUT, PaneFrame, PaneHeader, PaneState, edge_fades, Status, StatusDot, Tokens, pane_action, wire_port};

#[cfg(test)]
mod chat_pictures;
#[cfg(test)]
mod docs_pictures;
mod wire_view;
mod keyboard;
mod placement;
#[cfg(all(test, unix))]
mod placement_tests;
use placement::Spawn;
mod tile;
pub(in crate::window) use tile::Tuck;
use tile::rounded;
mod fit;
mod dots;
mod bar;
mod terminal_header;
mod helper_bar;
mod comments_ui;
mod changes_view;
pub(super) use changes_view::{ChangesView, Column as ChangesColumn};
mod file_column;
mod file_comments;
pub(in crate::window) use file_column::Fields;
mod dictate;
pub(in crate::window) use dictate::{VoiceReady, mic};
mod file_view;
mod viewer;
use file_view::{FileHost, FileMode};
use crate::canvas::{FileKind, file_kind};
mod chrome;
mod dock;
pub(super) mod ui_commands;
pub(super) mod activity;
mod orchestrator;
mod propose;
mod quiet;
pub(super) use quiet::Quiet;
mod run;
pub(in crate::window) use run::Runs;
mod ui_test;
pub(super) use orchestrator::{Ask, STARTER, UNKNOWN_CALLER, pane_title, started_by};
mod shell;
mod surface;
pub(in crate::window) use surface::Surface;
pub(in crate::window) use shell::{Regions, Sides, pop, scale};
pub(in crate::window) use pdf::has_pdf_header;
mod verify;
mod pane_commands;
mod wired_close;
pub(super) mod browser;
mod visual_pane;
#[cfg(all(target_os = "linux", feature = "cef-prototype"))]
mod browser_cef;
mod browser_mask;
#[cfg(target_os = "macos")]
mod browser_navigation;
mod annotate;
mod image_pane;
mod pdf;
mod sim;
mod scaled;
pub(in crate::window) use scaled::{Picture, Pulse, Replay, ScaledPane, Spinner, wpx};
#[cfg(target_os = "macos")]
mod sim_screen;

/// What an inline name edit renames: a space (by id), the tab of a cell (by tab id) or the
/// open tab's file (by path).
#[derive(Clone, PartialEq)]
pub(super) enum Rename {
    Space(String),
    Tab(String),
    File(String),
}

pub(super) enum PanelChange {
    Select(canvas::PanelTab),
    SelectInSpace { space: String, path: String },
    Open(Value),
    Hide,
}

struct DraftPrompt {
    id: String,
    space: Option<String>,
    path: String,
    generation: u64,
    change: PanelChange,
}

/// A press on a pane's number, until its release: the selection from before it, and where it was.
struct NumberPress { id: String, before: Vec<String>, at: gpui::Point<Pixels> }

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum PlanReviewAction {
    Accept,
    /// Approve, with the comments added to the end of the plan the agent gets back.
    AcceptWithComments,
    RequestChanges(Option<crate::comments::CommentId>),
}

pub(super) struct State {
    pub doc: Document,
    paused_remote: Option<canvas::PausedRemote>,
    /// The canvas size and its uncovered part, measured each frame (`sync_viewport`); every
    /// canvas rule reads this one value.
    pub(super) viewport: canophy::Viewport,
    pub(super) mode: bool,
    connecting: Option<String>,
    /// The camera before a focus fit and the camera that fit produced.
    previous_camera: Option<(canophy::Camera, canophy::Camera)>,
    rest: Option<canvas::Rest>,
    pending_layout: Option<(Option<String>, Option<String>)>,
    undo: Option<canvas::Rest>,
    shown: Option<Document>,
    layout_motion: Option<(canvas::Rest, std::time::Instant)>,
    layout_frame: bool,
    /// Latest move event to apply on the next frame or before ending the drag.
    queued_move: Option<Point<Pixels>>,
    /// Last pointer and frame time while a drag is panning at the canvas edge.
    edge_drag: Option<(Point<Pixels>, std::time::Instant)>,
    #[cfg(test)]
    layout_solves: usize,
    pub(super) selected: Vec<String>,
    /// The fitted pane (canophy law 13).
    fit: Option<fit::Fit>,
    /// The pane switcher while its key is held.
    switching: Option<bar::Switching>,
    number_press: Option<NumberPress>,
    /// Rendered Markdown and JSONL files by path.
    previews: HashMap<String, Preview>,
    file_watches: HashMap<String, Task<()>>,
    find: Option<viewer::FileFind>,
    /// The last query, offered again when the bar reopens.
    find_query: String,
    /// Each open plan's text and unseen changes.
    plan_texts: HashMap<String, viewer::PlanText>,
    /// Open paths whose watch failed. They are toasted once and not retried until closed.
    file_watch_failed: HashSet<String>,
    file_images: HashMap<String, Arc<gpui::RenderImage>>,
    /// Each Markdown view's headings, by its host slot, for the outline: (view, rendered
    /// revision, headings). Rebuilt only when the text changes, not on every scroll frame.
    outlines: RefCell<HashMap<String, (EntityId, usize, Rc<[gpui_base::OutlineHeading]>)>>,
    comment_sets: HashMap<crate::comments::Target, crate::comments::CommentSet>,
    comment_ui: HashMap<crate::comments::Target, comments_ui::State>,
    comment_inputs: HashMap<crate::comments::CommentId, Entity<gpui_base::input::TextareaState>>,
    comment_enters: HashMap<crate::comments::CommentId, Subscription>,
    comment_voice: Option<dictate::CommentVoice>,
    /// The dictation shortcut is held.
    voice_hold: Option<dictate::Hold>,
    /// Settings showed its Voice page since it opened, so it is told what changes.
    voice_page: bool,
    text_comment_editor: Option<(crate::comments::Target, crate::comments::CommentId)>,
    comment_drafts: HashMap<crate::comments::Target, (crate::comments::CommentId, crate::comments::Anchor)>,
    comment_points: HashMap<crate::comments::Target, [f32; 2]>,
    comment_sending: HashMap<crate::comments::Target, Rc<()>>,
    sims: HashMap<String, sim::SimView>,
    /// The agents' switch of each device, by its saved id.
    sim_access: HashMap<String, sim::Access>,
    phones: sim::Hub,
    /// A shutdown owns its device across panes until simctl replies.
    shutting_down_sims: HashSet<String>,
    bar_hover: Option<String>,
    chrome: chrome::Placements,
    // The starting size is present for an edge or corner resize.
    preview_drag: Option<(String, Option<canophy::Point>, Point<Pixels>)>,
    /// The panel's active tab (its tabs are `doc.panel.tabs`).
    pub file: Option<canvas::PanelTab>,
    active_dock: dock::ActiveDock,
    /// A chosen mode per editor and file; missing means the file's default.
    modes: HashMap<(FileHost, String), FileMode>,
    /// Canvas file panes (by id) with unsaved text. The panel's draft is `dirty`.
    card_drafts: HashSet<String>,
    /// The text an agent last wrote into each mod pane with `canvas.pane_set`, until someone else
    /// changes it: what an agent may replace.
    agent_text: HashMap<String, String>,
    /// Each pane an agent opened, with that agent's terminal: its own, wired or not.
    // shortcut: forgotten when the window restarts (a wire still counts); save it in canvas.json if that asks too much.
    opened: HashMap<String, String>,
    switching_branches: HashSet<std::path::PathBuf>,
    /// The code block text last copied from a Markdown preview, shown with a check until its
    /// timer clears it.
    copied_code: Option<(SharedString, Task<()>)>,
    /// Panel drafts by path, including editors hidden by a space switch.
    pub(super) dirty: HashMap<String, u64>,
    /// Bumps each time the draft turns dirty, so a discard dialog for older text cannot confirm.
    pub(super) dirty_generation: u64,
    draft_prompt: Option<DraftPrompt>,
    editors: Vec<crate::programs::Editor>,
    /// Space ids, most recently entered first, for ctrl-tab (memory only).
    recent: Vec<String>,
    pub popped: HashMap<String, WindowHandle<PopOut>>,
    /// Devices (udid) the orchestrator booted: it may shut these down unasked.
    // shortcut: one the user shut down and booted again elsewhere still counts until the app restarts.
    pub booted_sims: std::collections::HashSet<String>,
    save: canvas::SaveSchedule,
    pub space_down: bool,
    pub hand: bool,
    /// Set while the sides are still moving (`settle_grids`).
    settling: Option<Task<()>>,
    /// The pointer is at the bottom edge, or the keyboard is in the toolbar: both bring the
    /// tucked toolbar up over the grid (`tools_raised`).
    tools_pointer: bool,
    pub(super) tools_focused: bool,
    writable: bool,
    save_task: Option<Task<()>>,
    write_result: Option<std::sync::mpsc::Receiver<std::io::Result<()>>>,
    pub error: Option<String>,
    pending_points: HashMap<String, canophy::Point>,
    space_drag: Option<(String, bool, Point<Pixels>)>,
    drag: Option<(Option<String>, Point<Pixels>)>,
    /// The current left-button pan moved: its mouse-up is not a click.
    pan_moved: bool,
    motion: Motion,
    /// The name being edited inline: a space label's or a cell header's.
    rename: Option<(Rename, Entity<gpui_base::input::InputState>, Subscription)>,
    /// A finished highlight and what it offers (file_comments.rs).
    selection_offer: Option<file_comments::Offer>,
    /// Comments of targets nothing has open, read from the store once.
    comment_shelved: Option<HashMap<crate::comments::Target, crate::comments::CommentSet>>,
    /// The first and last line each file comment covers.
    comment_lines: HashMap<crate::comments::CommentId, (u32, u32)>,
    /// The agent picked for the Comments list's Send all.
    comment_list_agent: Option<String>,
    /// A line to bring into view once its file's editor is up.
    comment_jump: Option<(crate::comments::Target, u32)>,
    /// What each Source editor's comment blocks were last made from, by slot.
    editor_comments: HashMap<String, u64>,
    /// The terminal pane's corner being dragged, and the pointer where it was last seen.
    cell_resize: Option<(String, Point<Pixels>)>,
    /// Sync input: the synced panes. Pruned while drawing to what is still selected (a Cell
    /// because drawing takes &self); fewer than two ends it.
    pub(super) synced: RefCell<Vec<String>>,
    /// Which edge or corner the pane resize drags (see `canophy::resize_from`).
    resize_zone: (i8, i8),
    gesture_task: Option<Task<()>>,
    /// When a plain wheel last panned the canvas: that gesture keeps panning across cells (`claims_wheel`).
    wheel_pan_at: Option<std::time::Instant>,
    wheel_zoom: Option<WheelZoom>,
    wire: wire_view::WireUi,
    marquee: Option<Marquee>,
    /// Selectable surfaces from the last render, in canvas-local screen pixels.
    marquee_cells: RefCell<HashMap<String, canophy::Rect>>,
    /// The selection a cell drag carries along: the solver keeps them where the drag put them.
    group: Vec<String>,
    /// Held Cmd (Ctrl elsewhere): surface hints use the current bindings.
    pub(super) actions: Option<Vec<(String, String, String)>>,
    /// Pending hold delay, cancelled on release or any key down.
    pub(super) hint_timer: Option<Task<anyhow::Result<()>>>,
    /// Tile view is on (`canvas.tile`): what it fills, and the geometry to put back.
    pub(super) tile: Option<Tile>,
    /// The pressed cell has moved `canvas::DRAG_THRESHOLD` px, so the press is a drag (see `drag_live`).
    drag_live: bool,
    /// Browser panes' web views and snapshots (not saved).
    pub(super) browsers: browser::Browsers,
    /// Most recently used browser pane, for routing terminal links.
    last_browser: Option<String>,
    annotations: HashMap<String, annotate::Annotate>,
    annotation_starts: HashMap<String, Rc<()>>,
    /// The browser pane expanded into a tab, filling the canvas area (not saved).
    pub(super) browser_tab: Option<String>,
    /// An image region drag: pane id, start and current window points.
    region: Option<(String, Point<Pixels>, Point<Pixels>)>,
    /// Pixel sizes of open images, by path.
    image_sizes: HashMap<String, (u32, u32)>,
    /// One viewer per PDF pane, by pane id.
    pdfs: HashMap<String, Entity<gpui_pdf::PdfView>>,
    /// Viewers whose pane closed, released on the next render (release needs a Window).
    pdf_drops: Vec<Entity<gpui_pdf::PdfView>>,
    /// Image paths that failed to load, so each toasts once.
    image_errors: HashSet<String>,
    /// Visuals being redrawn, or whose newest file did not draw, by shown path (visual_pane.rs).
    visual_redraw: HashMap<String, visual_pane::Redraw>,
    /// When each visual folder's working file was last seen changed; visuals changed before
    /// Canopy started (`visuals_since`) are not news.
    visual_seen: HashMap<std::path::PathBuf, std::time::SystemTime>,
    visuals_since: std::time::SystemTime,
    /// Stills of HTML visuals made by an installed browser where there is no embedded web view.
    visual_stills: HashMap<String, Arc<RenderImage>>,
}

/// Tile view of the current place, the open grid (leaving it calls `State::untile`), and where its
/// panes stood before.
pub(super) struct Tile {
    /// Where the camera goes back to.
    camera: canophy::Camera,
    /// The world point at the canvas's top left while the grid is open: where the grid stands.
    origin: canophy::Point,
    /// It was opened from a grid kept on the canvas, so other panes may have moved since it began.
    kept: bool,
    /// How far a pinch has zoomed out over it, as a factor (`pull_out_of_grid`).
    pull: f32,
    /// The text zoom every tiled terminal shares (1 = the app's font size): it starts at the
    /// `tile.text_zoom` and the zoom keys change it.
    pub(super) text: f32,
    /// The canvas size the tiles fill, and the window size it was last measured at. Either one
    /// changing re-tiles: the window resizing, or a panel beside the canvas opening or closing.
    size: canophy::Point,
    window: canophy::Point,
    before: Vec<canvas::Stood>,
    /// The space cards it lined up, and where they were.
    cards: Vec<(String, canophy::Rect)>,
    /// The panes that are no part of it: there when a grid of some panes began, or taken out since.
    /// One the user opens later joins.
    others: HashSet<String>,
    /// Keys of the members in layout order, fixed when tile view starts. A selection of two or
    /// more tiles only those (the others stay put, under them); otherwise `all` is set and cells
    /// opened later join at the end. Closed ones drop out.
    order: Vec<String>,
    all: bool,
    tree: Option<canophy::Split>,
    zoomed: Option<String>,
    area: canophy::Rect,
    screen: canophy::Rect,
    /// The display's scale factor: cells and their lines sit on its device pixels.
    scale: f32,
    dock: tile::Dock,
    /// `tile.restore_dock`, `tile.zoom_out` and `tile.gap` as of the last layout, for a save made
    /// while tiled.
    restore_dock: bool,
    zoom_out: settings::TileZoomOut,
    gap: f32,
    divider_drag: Option<TileDrag>,
    swap_drag: Option<String>,
    /// While a header grip is dragged over another tile: where it would land.
    drop: Option<DropPreview>,
}

/// A grip drag's landing spot: `zone` of `target` (None swaps), drawn at `rect` (canvas px),
/// sliding in from `from`, where the last preview was.
struct DropPreview {
    target: String,
    zone: Option<canophy::Direction>,
    rect: canophy::Rect,
    from: canophy::Rect,
}

struct TileDrag {
    divider: canophy::Divider,
    start: f32,
    tree: canophy::Split,
}

#[derive(Default)]
struct Motion {
    /// The camera's ease or zoom gesture (see `canophy::Motion`); the rest is pan momentum.
    camera: canophy::Motion,
    velocity: [f32; 2],
    sample: Option<std::time::Instant>,
    frame: bool,
}

/// One rendered file. Each host (the panel tab, each pane) draws its own view, so scroll and
/// selection stay with the view. One watcher reloads them all, so a change reads and toasts once.
struct Preview {
    views: HashMap<FileHost, Entity<gpui_base::TextViewState>>,
}

enum FileReload {
    Pdf(pdf::ParsedPdf),
    Image(Arc<gpui::RenderImage>),
    Text(String),
}

/// Zoom anchor and, on inputs without an end event, its pending quiet-period timer.
struct WheelZoom {
    anchor: canophy::Point,
    timeout: Option<Task<()>>,
}
/// An empty-canvas drag and the existing selection it adds to when Shift is held.
struct Marquee {
    start: Point<Pixels>,
    area: canophy::Rect,
    base: Vec<String>,
}

/// What fills the middle of the window: the canvas, or the one tab open over it.
pub(super) enum Front<'a> {
    Canvas,
    /// A web page expanded from the canvas.
    Page,
    Tab(&'a canvas::PanelTab),
}

impl State {
    /// The mode an editor chose for a file, else the file's default.
    fn file_mode(&self, host: &FileHost, path: &str) -> FileMode {
        self.modes.get(&(host.clone(), path.to_owned())).copied().unwrap_or_else(|| FileMode::default_for(Path::new(path)))
    }

    /// The mode the editor actually shows (an HTML file pane is always its source).
    fn shown_mode(&self, host: &FileHost, path: &str) -> FileMode {
        file_view::file_host_mode(path, self.file_mode(host, path))
    }

    /// The file open in the panel, when its active tab is a file.
    pub(super) fn file_path(&self) -> Option<&String> {
        self.file.as_ref().and_then(canvas::PanelTab::file)
    }

    /// What the user is looking at.
    pub(super) fn front(&self) -> Front<'_> {
        match (&self.file, &self.browser_tab) {
            (Some(tab), _) => Front::Tab(tab),
            (None, Some(_)) => Front::Page,
            (None, None) => Front::Canvas,
        }
    }

    pub(super) fn active_panel_pane(&self) -> Option<&str> {
        self.file.as_ref().and_then(canvas::PanelTab::pane).map(String::as_str)
    }

    /// A pane can be visible at its current canvas place or in the open panel tab.
    fn shows_pane(&self, pane: &canvas::Pane) -> bool {
        self.doc.shown(pane) || self.active_panel_pane() == Some(pane.id.as_str())
    }

    pub fn load() -> Self {
        let (doc, error, writable) = match Document::load(&file("canvas.json")) {
            Ok((doc, bad)) => (
                doc,
                bad.then(|| "Corrupt canvas.json preserved as canvas.json.bad".into()),
                true,
            ),
            Err(e) => (
                Document::default(),
                Some(format!("Canvas could not load: {e}")),
                false,
            ),
        };
        let mut doc = doc;
        let paused_remote = (!crate::hc::REMOTE_ENABLED).then(|| canvas::PausedRemote::take(&mut doc));
        let panes: Vec<_> = doc.panes.iter().map(|p| p.id.clone()).collect();
        doc.panel.tabs.retain(|t| t.pane_id().is_none_or(|id| panes.contains(id)));
        // Once the active space is known, the panel can open its own docked panes.
        Self {
            doc,
            paused_remote,
            // The first render measures the real one (`sync_viewport`).
            viewport: canophy::Viewport::whole([1200., 800.]),
            // The canvas has the keyboard until a cell is entered (double-click or Enter).
            mode: true,
            connecting: None,
            previous_camera: None,
            rest: None,
            pending_layout: None,
            undo: None,
            shown: None,
            layout_motion: None,
            layout_frame: false,
            queued_move: None,
            edge_drag: None,
            #[cfg(test)]
            layout_solves: 0,
            selected: vec![],
            fit: None,
            switching: None,
            number_press: None,
            previews: HashMap::new(),
            file_watches: HashMap::new(),
            find: None,
            find_query: String::new(),
            plan_texts: HashMap::new(),
            file_watch_failed: HashSet::new(),
            file_images: HashMap::new(),
            outlines: RefCell::default(),
            comment_sets: HashMap::new(),
            comment_ui: HashMap::new(),
            comment_inputs: HashMap::new(),
            comment_enters: HashMap::new(),
            comment_voice: None,
            voice_hold: None,
            voice_page: false,
            text_comment_editor: None,
            comment_drafts: HashMap::new(),
            comment_points: HashMap::new(),
            comment_sending: HashMap::new(),
            sims: HashMap::new(),
            sim_access: HashMap::new(),
            phones: Default::default(),
            shutting_down_sims: HashSet::new(),
            bar_hover: None,
            chrome: Default::default(),
            preview_drag: None,
            file: None,
            active_dock: Default::default(),
            modes: HashMap::new(),
            card_drafts: HashSet::new(),
            opened: HashMap::new(),
            agent_text: HashMap::new(),
            switching_branches: HashSet::new(),
            copied_code: None,
            dirty: HashMap::new(),
            dirty_generation: 0,
            draft_prompt: None,
            editors: Vec::new(),
            recent: Vec::new(),
            popped: HashMap::new(),
            booted_sims: Default::default(),
            save: canvas::SaveSchedule::default(),
            space_down: false,
            hand: false,
            settling: None,
            tools_pointer: false,
            tools_focused: false,
            writable,
            save_task: None,
            write_result: None,
            error,
            pending_points: HashMap::new(),
            space_drag: None,
            drag: None,
            pan_moved: false,
            motion: Motion::default(),
            rename: None,
            selection_offer: None,
            comment_shelved: None,
            comment_lines: HashMap::new(),
            comment_list_agent: None,
            comment_jump: None,
            editor_comments: HashMap::new(),
            cell_resize: None,
            resize_zone: (1, 1),
            synced: RefCell::new(Vec::new()),
            gesture_task: None,
            wheel_pan_at: None,
            wheel_zoom: None,
            wire: Default::default(),
            marquee: None,
            marquee_cells: RefCell::default(),
            group: vec![],
            actions: None,
            hint_timer: None,
            tile: None,
            drag_live: false,
            browsers: Default::default(),
            last_browser: None,
            annotations: HashMap::new(),
            annotation_starts: HashMap::new(),
            browser_tab: None,
            region: None,
            image_sizes: HashMap::new(),
            pdfs: HashMap::new(),
            pdf_drops: Vec::new(),
            image_errors: HashSet::new(),
            visual_redraw: HashMap::new(),
            visual_seen: HashMap::new(),
            visuals_since: std::time::SystemTime::now(),
            visual_stills: HashMap::new(),
        }
    }
    /// The requested camera before animation finishes, for keyboard integration tests.
    #[cfg(test)]
    pub(super) fn motion_target_for_test(&self) -> canophy::Camera {
        self.motion.camera.target().unwrap()
    }
    /// Put a camera ease where it was going: a test window draws no frames of its own.
    #[cfg(test)]
    pub(super) fn finish_camera_for_test(&mut self) {
        if let Some(to) = self.motion.camera.target() {
            self.doc.camera = to;
            self.motion.camera = canophy::Motion::Rested;
        }
    }
    /// Finish a layout ease at once: test windows draw no frames, so it would never end.
    #[cfg(test)]
    pub(super) fn settle_for_test(&mut self) {
        self.layout_motion = None;
        self.shown = None;
    }

    /// Law 12: tile view locks the canvas. The one answer every input path reads (`step` drops
    /// what the person does by hand; hover cursors and presses ask it too).
    pub(super) fn locked(&self) -> bool { self.tile.is_some() }

    /// What tile view holds (empty: everything); `None`: it is off.
    pub(super) fn tiled(&self) -> Option<Vec<String>> {
        self.tile.as_ref().map(|t| if t.all { vec![] } else { t.order.clone() })
    }

    /// Turns tile view off: the grid stays on the canvas or its panes go back (`tile::put_back`,
    /// whose step aside this returns). Call before leaving a place.
    pub(super) fn untile(&mut self, how: impl Into<tile::Leave>, restore_dock: bool, gap: f32) -> canophy::Point {
        let how = how.into();
        let Some(mut tile) = self.tile.take() else { return [0., 0.] };
        // The layout undo would go back to is from before the grid.
        if tile.kept || how == tile::Leave::Keep { self.undo = None; }
        (self.settling, self.tools_pointer) = (None, false);
        (tile.restore_dock, tile.gap) = (restore_dock, gap);
        // An open tab is the user's later choice: it stays, and so does the hidden tree.
        let restore_dock = restore_dock && self.file.is_none();
        let aside = tile::put_back(&tile, &mut self.doc, &self.viewport, how, restore_dock);
        if restore_dock { self.file = tile.dock.tab.clone().filter(|tab| self.panel_tabs().any(|saved| saved == tab)); }
        self.motion = Motion::default();
        if let Some(shown) = &mut self.shown { canophy::derive_pinned(shown, self.doc.camera, &self.viewport); }
        aside
    }

    /// Whether pane `id` is a cell, of the open grid or of one kept on the canvas.
    pub(super) fn is_cell(&self, id: &str) -> bool {
        self.tile.as_ref().is_some_and(|tile| tile.contains(id)) || self.doc.grid_of(id).is_some()
    }

    /// Whether a shown pane is left out of the canvas: behind the grid's zoomed cell, or off
    /// the fitted row.
    pub(super) fn hides(&self, pane: &canvas::Pane) -> bool {
        self.tile.as_ref().is_some_and(|tile| tile.hides(&pane.id)) || self.off_row(pane)
    }

    /// Runs one change through canophy (see `canophy::step`). The copy drawn mid-animation keeps
    /// its pinned panes under the same camera.
    pub(super) fn step(&mut self, intent: canophy::Intent) -> canophy::Effects {
        if self.locked() && intent.by_hand() { return canophy::Effects::default(); }
        if let Some(fitted) = self.fit.as_ref().map(|f| f.id.clone()) {
            match &intent {
                // The fitted pane is where the rule puts it.
                canophy::Intent::Move { ids, .. } if ids.contains(&fitted) => return canophy::Effects::default(),
                canophy::Intent::Resize { id, .. } if *id == fitted => return canophy::Effects::default(),
                intent if intent.ends_fit(|id| self.in_row(id)) => {
                    let back = self.unfit();
                    // A place is left, and found again, as it was before the fit.
                    if let (canophy::Intent::Go(_), Some(back)) = (intent, back) { self.doc.camera = back; }
                }
                _ => {}
            }
        }
        let effects = canophy::step(&mut self.doc, intent, &self.viewport);
        self.motion.camera.hold(self.doc.camera);
        if let Some(shown) = &mut self.shown { canophy::derive_pinned(shown, self.doc.camera, &self.viewport); }
        effects
    }

    /// Whether a cell or preview press, moved by `d` screen px since the press, is a drag. Smaller
    /// movement is a click and moves nothing.
    pub(super) fn drag_live(&mut self, d: [f32; 2]) -> bool {
        if !self.drag_live {
            if d[0].hypot(d[1]) < canvas::DRAG_THRESHOLD { return false; }
            self.drag_live = true;
        }
        true
    }

    /// The last applied pointer of a pane or space move. Resizes and pans have their own handlers.
    fn move_pointer(&mut self) -> Option<&mut Point<Pixels>> {
        if let Some((_, None, previous)) = &mut self.preview_drag {
            Some(previous)
        } else if let Some((_, _, previous)) = &mut self.space_drag {
            Some(previous)
        } else if let Some((Some(_), previous)) = &mut self.drag {
            Some(previous)
        } else {
            None
        }
    }

    /// A pane or space is pressed to be moved, whether or not it can move.
    fn move_pointer_held(&self) -> bool {
        matches!(self.preview_drag, Some((_, None, _))) || self.space_drag.is_some() || matches!(self.drag, Some((Some(_), _)))
    }

    fn resizing_pane(&self) -> bool {
        self.cell_resize.is_some() || matches!(self.preview_drag, Some((_, Some(_), _)))
    }

    fn entered(&self) -> Option<&str> {
        self.selected.last().filter(|_| !self.mode).map(String::as_str)
    }

    /// End any drag, returning whether geometry was committed.
    pub(super) fn end_drag(&mut self) -> bool {
        self.drag_live = false;
        self.queued_move = None;
        self.edge_drag = None;
        if let Some(tile) = &mut self.tile { tile.swap_drag = None; tile.drop = None; }
        let mut changed = false;
        let resized = self.cell_resize.take();
        if let Some(rest) = self.rest.take() {
            if !rest.matches(&self.doc) {
                // Undo would put neighbours back over a cell that stays big, so a corner drag is not undoable.
                if resized.is_none() { self.undo = Some(rest); }
                self.save.dirty = true;
                changed = true;
            }
            if self.layout_motion.is_none() { self.shown = None; }
        }
        self.preview_drag = None;
        self.drag = None;
        self.group.clear();
        self.space_drag = None;
        changed
    }
    fn document_to_save(&self) -> Document {
        let mut doc = self.doc.clone();
        if let Some(paused) = &self.paused_remote { paused.restore_into(&mut doc); }
        // Quitting or crashing in a grid saves what leaving it would: the app opens on the free canvas.
        if let Some(tile) = &self.tile { tile::put_back(tile, &mut doc, &self.viewport, tile.zoom_out, tile.restore_dock && self.file.is_none()); }
        self.without_fit(&mut doc);
        doc
    }

    pub fn flush(&mut self) {
        self.save_task = None;
        self.save.pending = false;
        if let Some(result) = self.write_result.take() {
            let _ = result.recv();
            self.save.dirty = true;
        }
        if self.save.dirty && self.writable {
            match self.document_to_save().save(&file("canvas.json")) {
                Ok(()) => {
                    self.save.dirty = false;
                }
                Err(e) => {
                    self.error = Some(format!("Canvas could not save: {e}"));
                }
            }
        }
    }
}
pub(super) struct PopOut {
    pub(super) terminal: Entity<TerminalView>,
    _sub: Option<Subscription>,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    frame: (SharedString, WindowHandle<AppWindow>, String),
}
impl Render for PopOut {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = div().size_full().bg(c("surface"))
            .child(shown_terminal(&self.terminal, cx)).into_any_element();
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let tree = {
            let (title, owner, addr) = self.frame.clone();
            super::titlebar::linux::frame(tree, title, true, None, _window, cx, move |window, cx| {
                return_popped_pane(owner, &addr, cx);
                window.remove_window();
            })
        };
        tree
    }
}

/// Restores the canvas pane after its separate window closes.
fn return_popped_pane(owner: WindowHandle<AppWindow>, addr: &str, cx: &mut App) {
    let _ = owner.update(cx, |this, window, cx| {
        this.canvas_state.popped.remove(addr);
        this.sync(window, cx);
        cx.notify();
    });
}
pub(in crate::window) const USAGE_POPUP: &str = "agent-usage";
pub(in crate::window) const QUICK_POPUP: &str = "quick-commands";

/// The quick commands popup's width.
pub(super) const QUICK_WIDTH: f32 = 340.;
/// Both popups' height, whatever is in them.
const TOOL_HEIGHT: f32 = 320.;

/// Whether overlay `id` is a tool of the spaces strip.
pub(in crate::window) fn is_tool(id: &str) -> bool { id == USAGE_POPUP || id == QUICK_POPUP }

/// The New space dialog's overlay id.
pub(super) const SPACE_DIALOG: &str = "space-new";

impl AppWindow {
    /// Open the Usage popup at `at` with fresh readings; `usage.refresh` reopens it in place.
    pub(super) fn open_usage_popup(&mut self, at: Point<Pixels>, above: bool, window: &mut Window, cx: &mut Context<Self>) {
        // A test never looks for installed agents.
        if !cfg!(test) { self.usage = crate::usage::readings(); }
        let updated = crate::usage::updated_text(&self.usage);
        let readings: Vec<_> = self.usage.iter().map(|reading| {
            let limits: Vec<_> = reading.limits().into_iter().map(|limit| json!({
                "title": limit.title, "percent": limit.percent, "value": limit.value, "reset": limit.reset,
            })).collect();
            json!({"agent": reading.agent, "name": reading.name, "hint": reading.hint(), "limits": limits})
        }).collect();
        self.close_overlay(USAGE_POPUP, window, cx);
        self.open_overlay(USAGE_POPUP.into(), json!({
            "mod": "usage", "kind": "popup", "width": crate::usage::WIDTH, "height": TOOL_HEIGHT, "fit": false, "focus": !self.tool_passes(USAGE_POPUP),
            "at": {"x": f32::from(at.x), "y": f32::from(at.y), "above": above},
            "props": {"tab": "usage", "readings": readings, "updated": updated},
        }), window, cx);
    }

    /// Open the quick commands popup at `at`: the global and the shown space's lists, or the editor.
    pub(super) fn open_quick_popup(&mut self, at: Point<Pixels>, above: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(QUICK_POPUP.into(), json!({
            "mod": "quick-commands", "kind": "popup", "width": QUICK_WIDTH, "height": TOOL_HEIGHT, "fit": false, "focus": !self.tool_passes(QUICK_POPUP),
            "at": {"x": f32::from(at.x), "y": f32::from(at.y), "above": above},
            "props": {"list": true, "hovered": self.tool_passes(QUICK_POPUP)},
        }), window, cx);
    }

    /// Reread every agent's limits in the open Usage popup; nothing happens when it is closed.
    pub(super) fn refresh_usage_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((at, above)) = self.overlays.iter().find(|overlay| overlay.id == USAGE_POPUP).map(|overlay| (overlay.at, overlay.above)) else { return };
        // It is the same popup to the user, so it does not open again: `pop` goes by these bounds.
        let cover = format!("cover:overlay:{USAGE_POPUP}");
        let drawn = self.bounds.borrow().get(&cover).copied();
        self.open_usage_popup(at, above, window, cx);
        if let Some(drawn) = drawn { self.bounds.borrow_mut().insert(cover, drawn); }
    }

    /// Reads the plan limits for the strip's meters off the UI thread: once at the start and when an
    /// agent's turn ends, never on a timer.
    pub(super) fn read_usage(&mut self, cx: &mut Context<Self>) {
        // A test never looks for installed agents.
        if cfg!(test) { return; }
        let programs = crate::programs::usage_programs();
        let read = cx.background_executor().spawn(async move { crate::usage::readings_of(programs) });
        cx.spawn(async move |this, cx| {
            let usage = read.await;
            let _ = this.update(cx, |this, cx| { this.usage = usage; cx.notify(); });
        }).detach();
    }

    /// A cell's own menu (`canvas-card` in the menu mod): from its header or terminal.
    pub(super) fn open_card_menu(&mut self, addr: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let selection = &mut self.canvas_state.selected;
        if let Some(index) = selection.iter().position(|id| id == addr) {
            let target = selection.remove(index);
            selection.push(target);
        } else {
            *selection = vec![addr.to_owned()];
        }
        // Close is a row of the menu already.
        let toolbar = self.pane_helper_menu_items(addr, cx).into_iter()
            .filter(|item| !matches!(item.command.as_deref(), Some("canvas.close")))
            .collect::<Vec<_>>();
        let tab = self.model.pane_of(addr).and_then(|p| self.model.tab_of(&p)).map(|t| t.id.clone());
        let target = json!({"terminal":addr,"id":tab,"popped":self.canvas_state.popped.contains_key(addr),"toolbar":toolbar});
        self.open_menu(MenuTab::CanvasCard, target, Some(at), window, cx);
    }

    fn begin_layout(&mut self) {
        if self.canvas_state.locked() { return; }
        self.canvas_state.drag_live = false;
        self.canvas_state.queued_move = None;
        self.canvas_state.edge_drag = None;
        self.canvas_state.motion.camera = canophy::Motion::Rested;
        self.canvas_state.motion.velocity = [0.; 2];
        if self.canvas_state.rest.is_none() {
            self.canvas_state.rest = Some(canvas::Rest::capture(&self.canvas_state.doc));
        }
    }

    fn canvas_members(&self) -> Vec<Option<String>> {
        self.canvas_state.doc.panes.iter().map(|c| {
            let addr = match &c.kind {
                canvas::Kind::File { .. } | canvas::Kind::Mod { .. } => return c.space.clone(),
                canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Sim { .. } | canvas::Kind::Browser { .. } | canvas::Kind::Visual { .. } => return c.space.clone(),
                canvas::Kind::Terminal { .. } => &c.id,
            };
            cell_space(&self.model, &self.live, addr).filter(|s| !root_space(s)).map(|s| s.id.clone())
        }).collect()
    }

    /// Keep pointer handling cheap even when several move events arrive between frames.
    fn queue_canvas_move(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = &mut self.canvas_state;
        let Some(&mut previous) = state.move_pointer() else { return false };
        // Law 12: a locked canvas moves nothing; the press stays held.
        if state.locked() { return true; }
        let delta = [f32::from(position.x - previous.x), f32::from(position.y - previous.y)];
        if state.space_drag.is_none() && !state.drag_live(delta) { return true; }
        if state.queued_move.unwrap_or(previous) == position { return true; }
        state.pan_moved |= delta != [0., 0.];
        state.queued_move = Some(position);
        self.layout_frame(window, cx);
        true
    }

    /// How fast to pan during a drag: a moved pane or space pans once it touches a canvas edge,
    /// a resize when the pointer nears one.
    fn edge_speed(&self, pointer: Point<Pixels>, bounds: Bounds<Pixels>) -> canophy::Point {
        let state = &self.canvas_state;
        let pane = match (&state.preview_drag, &state.drag) {
            (Some((id, None, _)), _) | (None, Some((Some(id), _))) => state.doc.panes.iter().find(|p| &p.id == id && p.pinned.is_none()).map(|p| p.rect.array()),
            _ => None,
        };
        let space = state.space_drag.as_ref().and_then(|(id, _, _)| state.doc.spaces.iter().find(|s| &s.space == id)).map(|s| s.rect);
        match pane.or(space) {
            Some([x, y, w, h]) if !state.resizing_pane() && bounds.contains(&pointer) => {
                let camera = state.doc.camera;
                let [sx, sy, sw, sh] = camera.rect_to_screen([x, y, w, h]);
                edge_push(Bounds::new(bounds.origin + point(px(sx), px(sy)), size(px(sw), px(sh))), bounds, pointer)
            }
            _ => edge_pan(pointer, bounds),
        }
    }

    /// Move the carried panes directly. Only neighbours need to ease to their new positions.
    fn apply_canvas_move(&mut self, pan: canophy::Point, cx: &mut Context<Self>) -> bool {
        let state = &mut self.canvas_state;
        let position = state.queued_move.take();
        let Some(previous) = state.move_pointer() else { return false };
        let position = position.unwrap_or(*previous);
        let delta = [f32::from(position.x - previous.x), f32::from(position.y - previous.y)];
        *previous = position;
        if delta == [0., 0.] && pan == [0., 0.] { return false; }

        let pane = state.preview_drag.as_ref().map(|(id, _, _)| id)
            .or_else(|| state.drag.as_ref().and_then(|(id, _)| id.as_ref())).cloned();
        let space = state.space_drag.as_ref().map(|(id, _, _)| id.clone());
        let world = state.doc.camera.size_to_world([delta[0] - pan[0], delta[1] - pan[1]]);
        state.shown.get_or_insert_with(|| state.doc.clone());
        if let Some(id) = &pane {
            state.group = if state.preview_drag.is_none() && state.selected.contains(id) {
                state.selected.iter().filter(|id| !state.doc.docked(id)).cloned().collect()
            } else {
                vec![id.clone()]
            };
            // Law 14: a grid moves whole.
            state.group = state.doc.with_grids(std::mem::take(&mut state.group));
            let ids = state.group.clone();
            state.step(canophy::Intent::Move { ids, world, screen: delta });
        } else if let Some(card) = state.doc.spaces.iter_mut().find(|s| Some(&s.space) == space.as_ref()) {
            state.group.clear();
            card.rect[0] += world[0];
            card.rect[1] += world[1];
        }
        self.solve_layout(pane.as_deref(), space.as_deref(), cx);
        let state = &mut self.canvas_state;
        let shown = state.shown.as_mut().unwrap();
        for card in state.doc.panes.iter().filter(|card| state.group.contains(&card.id)) {
            if let Some(drawn) = shown.panes.iter_mut().find(|p| p.id == card.id) {
                drawn.rect = card.rect;
                drawn.pinned = card.pinned;
            }
        }
        if let Some(card) = state.doc.spaces.iter().find(|s| Some(&s.space) == space.as_ref())
            && let Some(drawn) = shown.spaces.iter_mut().find(|s| s.space == card.space)
        {
            drawn.rect = card.rect;
        }
        self.retarget_layout();
        self.canvas_changed(cx);
        true
    }

    /// Follow the pointer across pane hitboxes using the geometry of the last frame.
    fn update_marquee(&mut self, position: Point<Pixels>, bounds: Bounds<Pixels>, scale: f32, released: bool) -> bool {
        let state = &mut self.canvas_state;
        let Some(marquee) = &mut state.marquee else { return false };
        let snap = |offset: Pixels, limit: Pixels| {
            let v = f32::from(offset).clamp(0., f32::from(limit));
            (v * scale).round() / scale
        };
        let local = |p: Point<Pixels>| [
            snap(p.x - bounds.origin.x, bounds.size.width),
            snap(p.y - bounds.origin.y, bounds.size.height),
        ];
        let area = canophy::units::rect_between(local(marquee.start), local(position));
        state.pan_moved |= area[2] > 0. || area[3] > 0.;
        if !state.pan_moved || (area == marquee.area && !released) { return false; }

        marquee.area = area;
        state.selected.clone_from(&marquee.base);
        if area[2] > 0. && area[3] > 0. {
            let cells = state.marquee_cells.borrow();
            let keys = state.doc.panes.iter().map(|p| &p.id).chain(state.doc.spaces.iter().map(|s| &s.space));
            for key in keys {
                if cells.get(key).is_some_and(|rect| canophy::intersects(area, *rect))
                    && !state.selected.contains(key)
                {
                    state.selected.push(key.clone());
                }
            }
        }
        true
    }

    fn end_canvas_drag(&mut self, cx: &mut Context<Self>) {
        self.apply_canvas_move([0., 0.], cx);
        let resize = self.canvas_state.preview_drag.as_ref().and_then(|(id, before, _)| {
            let before = (*before)?;
            let pane = self.canvas_state.doc.panes.iter().find(|p| &p.id == id)?;
            let [_, _, w, h] = pane.pinned.unwrap_or(pane.rect.array());
            (before != [w, h]).then(|| id.clone())
        });
        #[cfg(target_os = "macos")]
        if let Some(id) = &resize { self.snap_sim_size(id, cx); }
        if let Some((pin, space)) = self.canvas_state.pending_layout.take() {
            self.solve_layout_now(pin.as_deref(), space.as_deref());
        }
        self.canvas_state.end_drag();
        if let Some(id) = resize { self.resize_resting_browser(&id, cx); }
    }

    fn canvas_overlay_at(&self, position: Point<Pixels>) -> bool {
        !self.overlays.is_empty() && self.bounds.borrow().iter().any(|(id, bounds)| {
            id.starts_with("cover:overlay:") && bounds.contains(&position)
        })
    }

    /// Whether something drawn over the canvas takes input at `position`: an overlay, canvas
    /// chrome, or an open tab (its text scrolls and pinches as itself).
    fn canvas_input_covered(&self, position: Point<Pixels>) -> bool {
        self.canvas_overlay_at(position)
            || self.orchestrator_at(position)
            || self.canvas_chrome_at(position)
            || self.files_panel_at(position)
            || self.layout_overlay_bounds.borrow().iter().any(|b| b.contains(&position))
    }

    fn files_panel_at(&self, position: Point<Pixels>) -> bool {
        self.canvas_state.file.is_some() && self.bounds.borrow().get("canopy-canvas").is_some_and(|b| b.contains(&position))
    }

    /// The current host of a pane. Browser pop-outs keep their own window handles.
    fn placement(&self, id: &str) -> canophy::Placement {
        let state = &self.canvas_state;
        if state.popped.contains_key(id) || self.browser_popped(id) {
            canophy::Placement::Popped
        } else if state.doc.docked(id) {
            canophy::Placement::Docked
        } else if state.entered() == Some(id) {
            canophy::Placement::Canvas { entered: true }
        } else if state.tile.as_ref().is_some_and(|t| t.order.iter().any(|k| k == id)) {
            canophy::Placement::Tiled
        } else {
            canophy::Placement::Canvas { entered: false }
        }
    }

    /// The topmost pane drawn under a window position on the canvas.
    fn canvas_pane_at(&self, position: Point<Pixels>) -> Option<&canvas::Pane> {
        let state = &self.canvas_state;
        let doc = state.shown.as_ref().unwrap_or(&state.doc);
        let [x, y] = self.wire_local(position);
        doc.panes.iter().filter(|p| doc.shown(p) && !state.tile.as_ref().is_some_and(|tile| tile.hides(&p.id))).filter(|p| {
            let [left, top, width, height] = canophy::layout(state.doc.camera, p).screen;
            x >= left && x < left + width && y >= top && y < top + height
        }).max_by_key(|p| canvas_paint_order(state, p))
    }

    fn content_owns_pinch(&self, position: Point<Pixels>) -> bool {
        if self.canvas_state.entered().is_none() { return false; }
        self.canvas_pane_at(position).is_some_and(|p| {
            !self.browser_popped(&p.id)
                && canophy::pinch_owner(&canophy::traits(&p.kind), self.placement(&p.id)) == canophy::Owner::Content
        })
    }

    /// Resize the held edge in world pixels, or in screen pixels for a pinned pane.
    fn apply_resize(&mut self, position: Point<Pixels>, pan: canophy::Point, _window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        let (id, previous) = if let Some((id, previous)) = &mut state.cell_resize {
            (id, previous)
        } else if let Some((id, Some(_), previous)) = &mut state.preview_drag {
            (id, previous)
        } else {
            return;
        };
        let screen = [f32::from(position.x - previous.x), f32::from(position.y - previous.y)];
        *previous = position;
        if screen == [0., 0.] && pan == [0., 0.] { return; }

        let id = id.clone();
        let world = state.doc.camera.size_to_world([screen[0] - pan[0], screen[1] - pan[1]]);
        if !state.doc.panes.iter().any(|p| p.id == id) { return }
        state.shown = None;
        state.layout_motion = None;
        let zone = state.resize_zone;
        state.step(canophy::Intent::Resize { id: id.clone(), zone, world, screen });
        self.solve_layout(Some(&id), None, cx);
        self.canvas_changed(cx);
        cx.notify();
    }

    /// Resolve cell and space spacing, deferring neighbours until release in drop mode.
    pub(super) fn solve_layout(&mut self, pin: Option<&str>, space_pin: Option<&str>, _cx: &App) {
        // A pinned pane floats over the canvas: it neither pushes nor gets pushed.
        if pin.is_some_and(|id| self.canvas_state.doc.panes.iter().any(|p| p.id == id && p.pinned.is_some())) { return; }
        if self.person.canvas_push == settings::CanvasPush::Drop
            && (self.canvas_state.drag.is_some() || self.canvas_state.cell_resize.is_some()
                || self.canvas_state.preview_drag.is_some() || self.canvas_state.space_drag.is_some()) {
            self.canvas_state.pending_layout = Some((pin.map(str::to_owned), space_pin.map(str::to_owned)));
            return;
        }
        self.canvas_state.pending_layout = None;
        self.solve_layout_now(pin, space_pin);
    }

    fn solve_layout_now(&mut self, pin: Option<&str>, space_pin: Option<&str>) {
        // shortcut: nothing is pushed away from a fitted pane's borrowed size; the next solve after
        // the fit ends sorts out what opened meanwhile.
        if self.canvas_state.fit.is_some() { return; }
        #[cfg(test)]
        { self.canvas_state.layout_solves += 1; }
        self.canvas_state.doc.seat_grids();
        let members = self.canvas_members();
        // Law 14: a kept grid is one body, held by its first pane.
        let bodies = self.canvas_state.doc.bodies();
        let sizes: Vec<_> = bodies.iter().zip(&self.canvas_state.doc.panes).map(|(body, pane)| body.unwrap_or(pane.rect.array())).collect();
        let state = &mut self.canvas_state;
        let pin = pin.map(|id| state.doc.grid_of(id).map_or(id, |grid| grid.tree.first_leaf()).to_owned());
        let pinned = pin.as_ref().and_then(|id| state.doc.panes.iter().position(|p| p.id == *id
            && p.pinned.is_none() && !state.doc.docked(id)));
        let current: Vec<_> = state
            .doc
            .panes
            .iter()
            .map(|c| c.rect.array())
            .collect();
        if let Some(rest) = &state.rest {
            rest.restore(&mut state.doc);
        }
        let doc = &mut state.doc;
        let mut cells: Vec<_> = doc
            .panes
            .iter()
            .zip(&sizes)
            .map(|(c, r)| [c.rect.x, c.rect.y, r[2], r[3]])
            .collect();
        // The pinned cell, and the rest of a dragged selection, stay where they were put.
        let carried = |i: usize| state.group.contains(&doc.panes[i].id);
        // A docked pane keeps its saved rect and takes no part in the solve, nor does the rest of a grid.
        let docked = |i: usize| bodies[i].is_none() || doc.docked(&doc.panes[i].id);
        for i in (0..cells.len()).filter(|i| Some(*i) == pinned || carried(*i) || docked(*i)) {
            cells[i] = current[i];
            cells[i][2] = sizes[i][2];
            cells[i][3] = sizes[i][3];
        }
        // Push off lets cells overlap; spaces and root cells on Home still separate below.
        if let (Some(i), false) = (pinned, self.person.canvas_push == settings::CanvasPush::Off) {
            let indices: Vec<_> = (0..cells.len())
                .filter(|j| members[*j] == members[i] && doc.panes[*j].pinned.is_none() && !docked(*j))
                .collect();
            let rects: Vec<_> = indices.iter().map(|j| cells[*j]).collect();
            let solved = canophy::solve(
                &rects,
                indices.iter().position(|j| *j == i).unwrap(),
                cells[i],
                self.person.canvas_gap,
                |j| carried(indices[j]),
            );
            for (j, r) in indices.into_iter().zip(solved) {
                cells[j] = r;
            }
        }
        let active = space_pin.or_else(|| pinned.and_then(|i| members[i].as_deref()));
        // On Home, root cells and space cards share one level, so neither covers the other.
        let roots: Vec<_> = (0..cells.len()).filter(|i|members[*i].is_none() && doc.panes[*i].pinned.is_none() && !docked(*i)).collect();
        let rects: Vec<_> = doc.spaces.iter().map(|s|s.rect).chain(roots.iter().map(|i|cells[*i])).collect();
        let top_pin = doc.spaces.iter().position(|s|Some(s.space.as_str())==active)
            .or_else(||pinned.and_then(|i|roots.iter().position(|j|*j==i)).map(|i|doc.spaces.len()+i));
        if let Some(i) = top_pin {
            let space_count = doc.spaces.len();
            let solved = canophy::solve(&rects, i, rects[i], self.person.canvas_gap, |j| {
                j.checked_sub(space_count).is_some_and(|j| carried(roots[j]))
            });
            for (space,r) in doc.spaces.iter_mut().zip(&solved) { space.rect = *r; }
            for (i,r) in roots.iter().zip(&solved[doc.spaces.len()..]) { cells[*i] = *r; }
        }
        let places = doc.panes.iter().map(|c| c.id.clone()).zip(cells.into_iter().map(canophy::WorldRect::from)).collect();
        state.step(canophy::Intent::Place(places));
    }

    fn animate_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.retarget_layout() {
            self.layout_frame(window, cx);
        } else {
            self.canvas_changed(cx);
        }
        cx.notify();
    }

    fn retarget_layout(&mut self) -> bool {
        let animate = self.person.canvas_animate_layout;
        let state = &mut self.canvas_state;
        let from = state.shown.as_ref().map(canvas::Rest::capture);
        state.layout_motion = from.filter(|from| animate && !from.matches(&state.doc))
            .map(|from| (from, std::time::Instant::now()));
        if state.layout_motion.is_none() { state.shown = None; }
        state.layout_motion.is_some()
    }

    fn layout_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.layout_frame {
            return;
        }
        self.canvas_state.layout_frame = true;
        let entity = cx.entity().downgrade();
        window.on_next_frame(move |window, cx| {
            let _ = entity.update(cx, |this, cx| {
                this.canvas_state.layout_frame = false;
                let mut pan = [0., 0.];
                if let Some((position, last)) = this.canvas_state.edge_drag.take() {
                    let bounds = this.bounds.borrow().get("canopy-canvas").copied();
                    let speed = bounds.map_or([0., 0.], |bounds| this.edge_speed(position, bounds));
                    if speed != [0., 0.] {
                        let now = std::time::Instant::now();
                        pan = speed.map(|v| v * now.duration_since(last).as_secs_f32().min(0.05));
                        this.canvas_state.step(canophy::Intent::Pan(pan));
                        this.canvas_state.edge_drag = Some((position, now));
                        this.apply_resize(position, pan, window, cx);
                        this.layout_frame(window, cx);
                    }
                }
                let moved = this.apply_canvas_move(pan, cx);
                let state = &mut this.canvas_state;
                let Some((from, start)) = &state.layout_motion else {
                    if moved || pan != [0., 0.] { cx.notify(); }
                    return;
                };
                let t = start.elapsed().as_secs_f32() / 0.12;
                let a = canophy::motion::ease_out(t);
                let mut shown = state.doc.clone();
                from.restore(&mut shown);
                let ease = |r: &mut canophy::Rect, to: canophy::Rect| for k in 0..4 { r[k] += (to[k] - r[k]) * a; };
                for (c, to) in shown.panes.iter_mut().zip(&state.doc.panes) {
                    let mut r = c.rect.array();
                    ease(&mut r, to.rect.array());
                    c.rect = r.into();
                }
                for (s, to) in shown.spaces.iter_mut().zip(&state.doc.spaces) { ease(&mut s.rect, to.rect); }
                if let Some((Some(id), _)) = &state.drag
                    && let (Some(c), Some(target)) = (
                        shown.panes.iter_mut().find(|c| &c.id == id),
                        state.doc.panes.iter().find(|c| &c.id == id),
                    ) {
                    c.rect = target.rect;
                }
                // The corner follows the pointer; the cells it pushes ease away.
                if let Some((id, _)) = &state.cell_resize
                    && let (Some(c), Some(target)) = (
                        shown.panes.iter_mut().find(|c| &c.id == id),
                        state.doc.panes.iter().find(|c| &c.id == id),
                    ) {
                    c.rect = target.rect;
                }
                if let Some((id, _, _)) = &state.preview_drag
                    && let (Some(p), Some(target)) = (
                        shown.panes.iter_mut().find(|p| &p.id == id),
                        state.doc.panes.iter().find(|p| &p.id == id),
                    ) {
                    p.rect = target.rect;
                }
                if let Some((id, _, _)) = &state.space_drag {
                    if let (Some(s), Some(target)) = (
                        shown.spaces.iter_mut().find(|s| &s.space == id),
                        state.doc.spaces.iter().find(|s| &s.space == id),
                    ) {
                        s.rect = target.rect;
                    }
                }
                state.shown = Some(shown);
                if t < 1. {
                    this.layout_frame(window, cx);
                } else {
                    state.layout_motion = None;
                    state.shown = None;
                    if state.rest.is_none() {
                        this.canvas_changed(cx);
                    }
                }
                cx.notify();
            });
        });
    }

    /// Arrange selected cells or the current space, remembering the layout choice.
    pub(super) fn arrange_canvas(
        &mut self,
        args: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if args["picker"] == true {
            self.open_menu(
                MenuTab::CanvasArrange,
                json!({"space":args["space"]}),
                None,
                window,
                cx,
            );
            return;
        }
        let layout = args["layout"]
            .as_str()
            .unwrap_or(if self.canvas_state.doc.arrange_layout.is_empty() {
                "tidy"
            } else {
                &self.canvas_state.doc.arrange_layout
            })
            .to_owned();
        if !["tidy", "row", "column", "wires"].contains(&layout.as_str()) {
            self.command_error("Arrange", "Use tidy, row, column or wires", window, cx);
            return;
        }
        self.end_canvas_drag(cx);
        let members = self.canvas_members();
        let doc = &self.canvas_state.doc;
        let ids: Vec<_> = doc
            .panes
            .iter()
            .map(|c| c.id.clone())
            .collect();
        // A kept grid is arranged as one body, by its first pane.
        let all = doc.bodies();
        let head = |id: &str| doc.grid_of(id).map_or(id, |grid| grid.tree.first_leaf()).to_owned();
        let selected: Vec<String> = self.canvas_state.selected.iter().map(|id| head(id)).collect();
        // The named space, else the room being shown (None arranges Home's own cells).
        let space = args["space"].as_str().map(str::to_owned).or_else(|| doc.room.clone());
        let picked = selected.last().and_then(|id| ids.iter().position(|k| k == id));
        let indices: Vec<_> = (0..ids.len())
            .filter(|i| all[*i].is_some())
            .filter(|i| {
                if args["space"].as_str().is_none() && let Some(last) = picked {
                    // A selection never spans spaces: each cell stays in its own.
                    selected.contains(&ids[*i]) && members[*i] == members[last]
                } else {
                    members[*i] == space
                }
            })
            .collect();
        if indices.is_empty() {
            return;
        }
        let rects: Vec<_> = indices.iter().filter_map(|i| all[*i]).collect();
        let parents: Vec<_> = indices
            .iter()
            .map(|i| {
                doc.panes.get(*i)
                    .and_then(|c| match &c.kind { canvas::Kind::Terminal { .. } => self.live.get(&c.id)?["parent"].as_str(), canvas::Kind::File { .. } | canvas::Kind::Mod { .. } | canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Sim { .. } | canvas::Kind::Browser { .. } | canvas::Kind::Visual { .. } => None })
                    .and_then(|p| indices.iter().position(|j| ids[*j] == p))
            })
            .collect();
        // Drawn wires and born parents both keep cells together.
        let at = |key: &str| { let key = head(key); indices.iter().position(|j| ids[*j] == key) };
        let links: Vec<_> = doc.wires.iter().filter_map(|w| Some((at(&w.a)?, at(&w.b)?)))
            .chain(parents.iter().enumerate().filter_map(|(i, p)| Some((i, (*p)?))))
            .collect();
        let arranged = canophy::arrange(&rects, &parents, &links, &layout, self.person.canvas_gap);
        let before = self.canvas_state.doc.clone();
        self.canvas_state.undo = Some(canvas::Rest::capture(&before));
        let places = indices.iter().zip(arranged).map(|(i, r)| (ids[*i].clone(), r.into())).collect();
        self.canvas_state.step(canophy::Intent::Place(places));
        self.solve_layout(Some(&ids[indices[0]]), None, cx);
        self.canvas_state.doc.arrange_layout = layout;
        self.canvas_state.shown = Some(before);
        self.animate_layout(window, cx);
    }

    /// Restore the one geometry snapshot without changing terminal state.
    pub(super) fn undo_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_canvas_drag(cx);
        if let Some(rest) = self.canvas_state.undo.take() {
            let before = self.canvas_state.doc.clone();
            self.canvas_state.step(canophy::Intent::Restore(rest));
            self.canvas_state.shown = Some(before);
            self.animate_layout(window, cx);
        }
    }
    pub(super) fn tile_geometry_changed(&self, window: &Window) -> bool {
        self.canvas_state.tile.as_ref().is_some_and(|tile| {
            tile.window != self.tile_window(window) || tile.screen != self.tile_screen(tile.size, window)
        })
    }

    /// Whether tile view would hold this pane now: everything on the canvas but what is pinned
    /// or popped out. The canvas's view filter applies to terminals only, as it does when drawn.
    pub(super) fn joins_tiles(&self, c: &canvas::Pane) -> bool {
        let doc = &self.canvas_state.doc;
        doc.shown(c) && c.pinned.is_none() && !self.canvas_state.popped.contains_key(&c.id) && !self.browser_popped(&c.id)
            && (c.boxed() || canvas::view_allows(&doc.view, self.live.get(&c.id).is_some_and(canvas_agent) || self.paused_agent(c).is_some()))
    }

    /// The window less what the sides take beside the canvas: tiles keep to this size.
    fn tile_window(&self, window: &Window) -> canophy::Point {
        let [w, h] = window_size(window);
        [w - self.regions(window).beside_canvas(), h]
    }

    /// Canvas-local screen area the splits share before reserving space for space cards.
    fn tile_screen(&self, size: canophy::Point, window: &Window) -> canophy::Rect {
        let regions = self.regions(window);
        // The sheet keeps the panels' own gap from what floats around it; side by side it has none.
        let gap = settings::get().shell.panel.gap * shell::scale();
        let [left, top, right, _] = regions.free;
        let (mut x, mut y) = (left + gap, top + gap);
        let (mut end, mut bottom) = (size[0] - right - gap, size[1] - gap);
        // A toolbar that stays up takes its own room; a tucked one lies over the sheet.
        if !self.tucks_tools() {
            let [ox, oy, w, h] = self.open_canvas(window);
            let measured = self.canvas_bounds().map_or(size, |b| [f32::from(b.size.width), f32::from(b.size.height)]);
            let (w, h) = (w + size[0] - measured[0], h + size[1] - measured[1]);
            if ox > left { x = x.max(ox + gap); }
            if oy > top { y = y.max(oy + gap); }
            if ox + w < size[0] - right { end = end.min(ox + w - gap); }
            if oy + h < size[1] { bottom = bottom.min(oy + h - gap); }
            bottom = bottom.min(size[1] - regions.under_bar - gap);
        }
        bottom = bottom.min(size[1] - f32::from(super::bottom_overlay(&self.chrome)));
        let scale = window.scale_factor();
        let snap = |v: f32| (v * scale).round() / scale;
        let (x, y) = (snap(x), snap(y));
        [x, y, (snap(end) - x).max(1.), (snap(bottom) - y).max(1.)]
    }

    /// `canvas.tile` (`toggle`): turns tile view on, fitting the selected cells (two or more) or else
    /// the current place's expanded terminals and agents into the visible canvas at zoom 1, or off,
    /// putting everything back. A selected pane of a kept grid opens that grid, and the rest of the
    /// selection joins it. With
    /// `toggle` false it reconciles the split tree with the panes still shown in that place.
    pub(super) fn tile_canvas(&mut self, toggle: bool, window: &mut Window, cx: &mut Context<Self>) {
        if toggle && self.canvas_state.locked() { return self.leave_tile(tile::Leave::Gather, window, cx); }
        let started = !self.canvas_state.locked();
        if !toggle && started { return; }
        if started {
            self.end_canvas_drag(cx);
            self.collapse_browser(window, cx);
            self.canvas_state.unfit();
        }
        let mut dock = tile::Dock::default();
        if started {
            // The tiles are on the canvas, so its tab comes forward.
            dock.tab = self.canvas_state.file.clone();
            self.show_canvas(window, cx);
            if self.canvas_state.file.is_some() { return; }
            if self.person.tile_close_dock && self.files_shown() {
                dock.files = true;
                self.canvas_state.doc.panel.tree_hidden = true;
            }
        }
        let was = self.shell;
        self.place_shell(window);
        let win = self.tile_window(window);
        let state = &mut self.canvas_state;
        if let Some(t) = &mut state.tile {
            t.size = [t.size[0] + win[0] - t.window[0], t.size[1] + win[1] - t.window[1]];
            t.window = win;
        }
        let state = &self.canvas_state;
        if state.drag.is_some() || state.cell_resize.is_some() || state.preview_drag.is_some() || state.space_drag.is_some() { return; }
        // The canvas was measured beside the file column this may just have hidden.
        let visible = state.tile.as_ref().map_or_else(|| {
            let [w, h] = state.viewport.size;
            [w + was.beside_canvas() - self.shell.beside_canvas(), h]
        }, |t| t.size);
        // The kept grids this opens: the selection's, or one that is all there is to open.
        let taken: Vec<canvas::Grid> = if started {
            let doc = &self.canvas_state.doc;
            let free = doc.panes.iter().any(|p| self.joins_tiles(p) && doc.grid_of(&p.id).is_none());
            let chosen = self.canvas_state.selected.iter().any(|id| doc.grid_of(id).is_some());
            let mut first = !free && !chosen;
            let doc = &mut self.canvas_state.doc;
            let selected = &self.canvas_state.selected;
            doc.grids.extract_if(.., |g| g.space == doc.room
                && (std::mem::take(&mut first) || selected.iter().any(|id| g.tree.contains(id)))).collect()
        } else { vec![] };
        // All of an opened grid shows, whatever the canvas is filtered to.
        if taken.iter().flat_map(|g| g.tree.leaves()).any(|id| self.canvas_state.doc.panes.iter().any(|p| p.id == id && !self.joins_tiles(p))) {
            self.canvas_state.doc.view = canvas::View::All;
        }
        let screen = self.tile_screen(visible, window);
        let doc = &self.canvas_state.doc;
        let camera = self.canvas_state.motion.camera.target().unwrap_or(doc.camera);
        let origin = match (&self.canvas_state.tile, taken.first()) {
            (Some(tile), _) => tile.origin,
            (None, Some(grid)) => [grid.area[0] - screen[0], grid.area[1] - screen[1]],
            (None, None) => camera.origin(),
        };
        // Members tile; space cards on Home line up below them. Another kept grid stays as it is.
        let tiled: Vec<usize> = (0..doc.panes.len()).filter(|i| self.joins_tiles(&doc.panes[*i]) && doc.grid_of(&doc.panes[*i].id).is_none()).collect();
        let spaces: Vec<usize> = (0..doc.spaces.len()).filter(|i| doc.room.is_none()
            && !self.model.spaces.iter().any(|s| s.id == doc.spaces[*i].space && root_space(s))).collect();
        let count = doc.panes.len();
        // (id, rect, index): an index below `count` is a pane, above it a space.
        let mut tiles: Vec<(String, canophy::Rect, usize)> = tiled.iter().map(|i| (doc.panes[*i].id.clone(), doc.panes[*i].rect.array(), *i)).collect();
        let mut lined_up: Vec<(String, canophy::Rect, usize)> = spaces.iter().map(|i| (doc.spaces[*i].space.clone(), doc.spaces[*i].rect, count + i)).collect();
        // Who is tiled and in what order is fixed when tile view starts (a selection of two or more,
        // else everything, in reading order); later layouts keep it, so a click or a jitter never swaps tiles.
        let (mut order, all) = match &self.canvas_state.tile {
            Some(t) => (t.order.clone(), t.all),
            None if !taken.is_empty() => {
                let mut order: Vec<String> = taken.iter().flat_map(|g| g.tree.leaves()).map(str::to_owned).collect();
                order.extend(self.canvas_state.selected.iter().filter(|id| !order.contains(id) && tiles.iter().any(|x| x.0 == **id)).cloned().collect::<Vec<_>>());
                (order, false)
            }
            None => {
                let every: Vec<_> = tiles.iter().chain(&lined_up).collect();
                let chosen: Vec<&String> = self.canvas_state.selected.iter().filter(|k| every.iter().any(|x| &x.0 == *k)).collect();
                let all = chosen.len() < 2;
                let members: Vec<_> = every.iter().filter(|x| all || chosen.contains(&&x.0)).collect();
                let rects: Vec<_> = members.iter().map(|x| x.1).collect();
                (canvas::reading(&rects).into_iter().map(|i| members[i].0.clone()).collect(), all)
            }
        };
        order.retain(|k| tiles.iter().chain(&lined_up).any(|x| &x.0 == k));
        // Opened cells join a tile view that started with everything.
        if all { for x in tiles.iter().chain(&lined_up) {
            let left = self.canvas_state.tile.as_ref().is_some_and(|t| t.others.contains(&x.0));
            if !left && !order.contains(&x.0) { order.push(x.0.clone()); }
        } }
        let rank = |k: &String| order.iter().position(|o| o == k);
        tiles.retain(|x| rank(&x.0).is_some());
        tiles.sort_by_key(|x| rank(&x.0));
        lined_up.retain(|x| rank(&x.0).is_some());
        lined_up.sort_by_key(|x| rank(&x.0));
        let cards: Vec<_> = lined_up.iter().map(|x| x.1).collect();
        let ids: Vec<_> = tiles.iter().map(|x| x.0.clone()).collect();
        let selected = self.canvas_state.selected.last().cloned();
        let [x, y, w, h] = screen;
        // A grid's cells stay 300 px wide or more.
        let most_cols = (w / (300. * shell::scale())) as usize;
        let scale = window.scale_factor();
        let moved = self.canvas_state.tile.as_ref().is_some_and(|t| t.screen != screen);
        let (area, lined) = canophy::tile_cards([origin[0] + x, origin[1] + y, w, h], !ids.is_empty(), &cards, self.person.tile_gap);
        let state = &mut self.canvas_state;
        if started {
            let doc = &mut state.doc;
            // A pane of an opened grid goes back where it stood before that grid, not to its cell.
            let before = doc.panes.iter().filter(|c| order.contains(&c.id) && !taken.iter().any(|g| g.tree.contains(&c.id)))
                .map(|c| canvas::Stood { id: c.id.clone(), rect: c.rect.array(), size: c.size(), z: c.z })
                .chain(taken.iter().flat_map(|g| g.before.iter().cloned())).collect();
            let cards = doc.spaces.iter().filter(|s| order.contains(&s.space)).map(|s| (s.space.clone(), s.rect)).collect();
            let others = doc.panes.iter().filter(|c| !all && !order.contains(&c.id)).map(|c| c.id.clone()).collect();
            // Members draw above the panes that stay put.
            let top = doc.panes.iter().map(|c| c.z).max().unwrap_or(0).saturating_add(1);
            for c in &mut doc.panes { if let Some(r) = rank(&c.id) { c.z = top + r as u64; } }
            let arrangement = self.person.tile_arrangement;
            let mut tree = match taken.first() {
                Some(grid) => Some(grid.tree.clone()),
                None => canophy::Split::from_order(&ids, arrangement, most_cols),
            };
            if taken.is_empty() && arrangement == canophy::Arrangement::Grid && self.person.tile_focus_grows
                && let (Some(tree), Some(id)) = (&mut tree, &selected)
            { tree.grow_grid_focus(id); }
            if state.selected.is_empty() && let Some(tree) = &tree {
                state.selected.push(tree.first_leaf().to_owned());
            }
            let text = taken.first().map_or_else(|| self.person.tile_text_zoom, |grid| grid.text);
            state.tile = Some(Tile { camera, origin, kept: !taken.is_empty(), pull: 1., text, size: visible, window: win, before, cards, others, order: order.clone(), all, tree, zoomed: None, area, screen, scale, dock, restore_dock: self.person.tile_restore_dock, zoom_out: self.person.tile_zoom_out, gap: self.person.tile_gap, divider_drag: None, swap_drag: None, drop: None });
        }
        // A new grid is laid out already; an open or reopened one takes in what changed.
        if let Some(t) = state.tile.as_mut().filter(|_| !started || !taken.is_empty()) {
            t.order = order;
            if t.area != area { t.divider_drag = None; }
            t.area = area;
            t.screen = screen;
            t.scale = scale;
            (t.restore_dock, t.zoom_out, t.gap) = (self.person.tile_restore_dock, self.person.tile_zoom_out, self.person.tile_gap);
            let mut lost_leaf = false;
            if let Some(tree) = &t.tree {
                let removed: Vec<_> = tree.rects(area, self.person.tile_gap).into_iter().map(|(id, _)| id)
                    .filter(|id| !ids.contains(id)).collect();
                lost_leaf = !removed.is_empty();
                if lost_leaf { t.divider_drag = None; }
                for id in removed {
                    if !t.tree.as_mut().is_some_and(|tree| tree.remove(&id)) { t.tree = None; }
                    if t.zoomed.as_ref() == Some(&id) { t.zoomed = None; }
                }
            }
            for id in &ids {
                if !t.contains(id) {
                    let target = selected.as_deref().filter(|id| t.contains(id));
                    t.insert(target, id.clone(), canophy::Direction::Right, self.person.tile_split_ratio);
                }
            }
            if lost_leaf && state.selected.is_empty() && let Some(tree) = &t.tree {
                state.selected.push(tree.first_leaf().to_owned());
            }
        }
        // A side that opened, closed or is being dragged moved the sheet.
        if moved { self.settle_grids(cx); }
        let state = &mut self.canvas_state;
        let tile = state.tile.as_ref().unwrap();
        let placed = tile.rects(self.person.tile_gap);
        let unchanged = tiles.iter().all(|(id, r, _)| placed.iter().any(|(key, rect)| key == id && rect == r))
            && lined_up.iter().zip(&lined).all(|(a, b)| a.1[..2] == b[..2]);
        if !started && unchanged { return; }
        if started && state.shown.is_none() { state.shown = Some(state.doc.clone()); }
        if !started { state.layout_motion = None; state.shown = None; }
        let mut places = vec![];
        for (id, r) in placed {
            state.step(canophy::Intent::TerminalSize { id: id.clone(), size: [r[2], r[3]] });
            places.push((id, r.into()));
        }
        for ((id, _, i), r) in lined_up.iter().zip(lined) {
            debug_assert_eq!(&state.doc.spaces[*i - count].space, id);
            state.doc.spaces[*i - count].rect[..2].copy_from_slice(&r[..2]);
        }
        state.step(canophy::Intent::Place(places));
        let to = canophy::Camera::new(origin[0], origin[1], 1.);
        if camera != to {
            state.motion.camera = canophy::Motion::ease(state.doc.camera, to, state.viewport.center(), std::time::Instant::now());
            self.animate_camera(window, cx);
        }
        if started { self.animate_layout(window, cx); } else if self.canvas_state.tile.as_ref().is_some_and(|t| t.divider_drag.is_none()) { self.canvas_changed(cx); }
        self.sync_tile_text(cx);
        cx.notify();
    }

    /// The panes an action applies to.
    fn targets(&self, window: &Window) -> Vec<String> {
        let doc = &self.canvas_state.doc;
        let here = |key: &str| doc.panes.iter().any(|c| !c.boxed() && c.id == key && doc.shows(c.space.as_ref()));
        let selected: Vec<_> = self.canvas_state.selected.iter().filter(|k| here(k)).cloned().collect();
        if !selected.is_empty() { return selected; }
        self.terms.values().find(|t| t.focus.is_focused(window) && here(&t.address))
            .map(|t| t.address.clone())
            .or_else(|| self.canvas_state.selected.last().filter(|k| here(k)).cloned())
            .into_iter().collect()
    }

    /// Removes file and mod panes, their selection and previews no longer in use.
    pub(super) fn close_boxed_panes(&mut self, ids: &[String], cx: &mut Context<Self>) {
        if self.refuse_to_close_drafts(ids) { return; }
        let comment_targets = self.comment_targets_for_panes(ids);
        for tab in &self.canvas_state.doc.panel.tabs {
            if let canvas::PanelTab::File { path, role: canvas::FileRole::Plan, pane_id: Some(id), .. } = tab
                && ids.contains(id)
            {
                self.plan_reviews.remove(path);
                self.plan_editors.remove(path);
            }
        }
        for pane in self.canvas_state.doc.panes.iter().filter(|pane| ids.contains(&pane.id)) {
            if let canvas::Kind::File { path, role: canvas::FileRole::Plan } = &pane.kind { self.plan_reviews.remove(path); }
        }
        self.forget_annotations(ids, cx);
        let state = &mut self.canvas_state;
        let paths: Vec<_> = state.doc.panes.iter().filter(|p| ids.contains(&p.id)).filter_map(|p| match &p.kind {
            canvas::Kind::Browser { source: Some(path), .. } => Some(path.clone()),
            _ => p.file().map(str::to_owned),
        }).collect();
        let home = state.home_dock_space().cloned();
        state.doc.panel.tabs.retain_mut(|tab| {
            let Some(id) = tab.pane_id().filter(|id| ids.contains(id)) else { return true };
            let Some(pane) = state.doc.panes.iter().find(|pane| &pane.id == id) else { return false };
            let canvas::PanelTab::File { path, pane_id, .. } = tab else { return false };
            let owner = pane.space.as_deref().or_else(|| home.as_ref().map(|space| space.0.as_str()));
            let Some(owners) = state.doc.panel.file_spaces.get_mut(path) else { return false };
            owners.retain(|saved| saved.as_ref().or(home.as_ref()).map(|space| space.0.as_str()) != owner);
            if owners.is_empty() {
                state.doc.panel.file_spaces.remove(path);
                return false;
            }
            // The remaining spaces still own the file, so keep it as an unlinked tab.
            *pane_id = None;
            true
        });
        state.doc.panes.retain(|p| !ids.contains(&p.id));
        if state.file.as_ref().and_then(canvas::PanelTab::pane_id).is_some_and(|id| ids.contains(id)) {
            let next = state.panel_tabs().next_back().cloned();
            state.file = next;
        }
        state.selected.retain(|id| !ids.contains(id));
        self.forget_sims(ids, cx);
        let state = &mut self.canvas_state;
        state.modes.retain(|(host, _), _| !matches!(host, FileHost::Card { pane } if ids.contains(pane)));
        for preview in state.previews.values_mut() {
            preview.views.retain(|host, _| !matches!(host, FileHost::Card { pane } if ids.contains(pane)));
        }
        for path in paths {
            if state.file_path() != Some(&path) && !state.doc.panes.iter().any(|p| p.file() == Some(path.as_str())) {
                state.previews.remove(&path);
            }
        }
        self.unload_comment_targets(comment_targets, cx);
        self.sync_browsers(cx);
        self.prune_images(ids);
        self.prune_pdf_views();
        self.canvas_changed(cx);
        cx.notify();
    }

    /// Closing a pane or deleting its space must leave its unsaved editor alive.
    pub(super) fn refuse_to_close_drafts(&mut self, ids: &[String]) -> bool {
        let state = &self.canvas_state;
        let Some(id) = ids.iter().find(|id| state.card_drafts.contains(*id)
            || state.doc.panel.tabs.iter().any(|tab| tab.pane_id() == Some(id)
                && tab.file().is_some_and(|path| state.dirty.contains_key(path))))
        else { return false };
        self.fail(format!("Save or undo the changes in file pane {id} before closing it"));
        true
    }

    /// Cmd+W: closes the tab in front, as its close button does; on the canvas, the one selected pane.
    pub(super) fn close_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Typing in the orchestrator, Cmd+W closes it, never a pane behind it.
        if self.surface.has_focus(window, cx) { return self.close_orchestrator(window, cx); }
        if let Some(id) = self.popped_pane(window) { return self.run("canvas.close", json!({"pane":id}), window, cx); }
        match self.canvas_state.front() {
            Front::Tab(tab) => { let tab = tab.clone(); return self.close_panel_tab(&tab, window, cx); }
            Front::Page => return self.collapse_browser(window, cx),
            Front::Canvas => {}
        }
        let [id] = self.canvas_state.selected.as_slice() else { return };
        let id = id.clone();
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id && self.canvas_state.doc.shown(p)) else { return };
        if pane.text().is_some() { return self.confirm_close_written(vec![id], window, cx); }
        if pane.boxed() { return self.close_boxed_panes(&[id], cx); }
        self.close_canvas_cell(&json!({"terminal":id}), window, cx);
    }

    /// The first of the panes `list` names that holds text, which closing would delete.
    pub(super) fn written_pane(&self, list: &Value) -> Option<String> {
        list.as_array()?.iter().filter_map(Value::as_str)
            .find(|id| self.canvas_state.doc.panes.iter().any(|p| p.id == *id && p.text().is_some())).map(str::to_owned)
    }

    /// Closes the selected cell with confirmation appropriate to its current kind.
    pub(super) fn close_canvas_cell(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = a["pane"].as_str() {
            let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return self.fail(format!("no pane {id}")) };
            if !pane.boxed() { return self.fail(format!("pane {id} is a {}: close it with canvas.close {{terminal}}", pane.kind_name())); }
            // Its text lives only in canvas.json: an agent must not delete what the person wrote.
            if pane.text().is_some() { return self.fail(format!("pane {id} holds text the person wrote: only they can close it")); }
            if self.browser_popped(id) && let Err(error) = self.pop_browser(id, window, cx) {
                return self.fail(error);
            }
            return self.close_boxed_panes(&[id.to_owned()], cx);
        }
        // The confirmed dialog hands back the panes whose text closing deletes.
        if let Some(list) = a["panes"].as_array() {
            let ids: Vec<String> = list.iter().filter_map(Value::as_str).map(str::to_owned).collect();
            return self.close_boxed_panes(&ids, cx);
        }
        let wired = match wired_close::WiredClose::parse(&a["wired"]) { Ok(w) => w, Err(e) => return self.fail(e) };
        let strings = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect() };
        if wired == wired_close::WiredClose::All { return self.confirm_close_all(&strings(&a["terminals"]), window, cx); }
        if wired == wired_close::WiredClose::Confirmed {
            let panes = strings(&a["panes"]);
            if self.refuse_to_close_drafts(&panes) { return; }
            if !panes.is_empty() { self.close_boxed_panes(&panes, cx); }
            // A child the core already ended with its parent is no longer live.
            let live: Vec<String> = strings(&a["terminals"]).into_iter().filter(|k| self.live.contains_key(k)).collect();
            for key in &live { self.dispatch("terminal.kill", &json!({"terminal":key}), true, window, cx); }
            return;
        }
        if a["terminal"].is_null() && self.wire_delete_selected(window, cx) { return; }
        // The confirmed dialog hands back the whole list; terminate it as is, once nothing wired is left to ask about.
        if a["terminals"].is_array() {
            let list = strings(&a["terminals"]);
            if self.ask_wired(&list, wired == wired_close::WiredClose::Cut, window, cx) { return; }
            for key in &list { self.dispatch("terminal.kill", &json!({"terminal":key}), true, window, cx); }
            return;
        }
        let key = match a["terminal"].as_str() {
            Some(key) => key.to_owned(),
            None => {
                if !self.focus.is_focused(window) { return; }
                let state = &self.canvas_state;
                let (written, files): (Vec<_>, Vec<_>) = state.doc.panes.iter().filter(|p| state.selected.contains(&p.id) && state.doc.shown(p) && p.boxed()).partition(|p| p.text().is_some());
                let written: Vec<_> = written.into_iter().map(|p| p.id.clone()).collect();
                let files: Vec<_> = files.into_iter().map(|p| p.id.clone()).collect();
                if self.refuse_to_close_drafts(&files) { return; }
                if !files.is_empty() {
                    self.close_boxed_panes(&files, cx);
                }
                if !written.is_empty() { return self.confirm_close_written(written, window, cx); }
                if !files.is_empty() && self.targets(window).is_empty() { return; }
                // Every target pane closes behind one dialog; only spaces take the single path.
                let panes: Vec<_> = self.targets(window).into_iter()
                    .filter(|k| self.canvas_state.doc.panes.iter().any(|c| &c.id == k && c.terminal().is_some())).collect();
                if !panes.is_empty() { return self.close_panes(panes, window, cx); }
                let Some(key) = self.canvas_state.selected.last().cloned() else { return };
                key
            }
        };
        // A quick command's pane closes without ending the command (see close_panes).
        if self.is_quick_command(&key) { return self.close_panes(vec![key], window, cx); }
        // A space card on Home: delete the space, with its usual confirmation.
        if self.canvas_state.doc.spaces.iter().any(|s| s.space == key) {
            return self.run_key("space.close", json!({"id":key}), window, cx);
        }
        if self.ask_wired(std::slice::from_ref(&key), wired == wired_close::WiredClose::Cut, window, cx) { return; }
        if !self.canvas_state.doc.panes.iter().any(|c| c.id == key) { return; }
        let agent = self.live.get(&key).is_some_and(canvas_agent);
        match canvas::close_choice(agent, self.person.confirm_close_terminal) {
            canvas::CloseChoice::ConfirmAgent | canvas::CloseChoice::ConfirmTerminal if a["confirmed"] != if agent { "agent" } else { "terminal" } => {
                let (title, detail) = if agent {
                    ("Terminate agent?", format!("{} stops and its cell closes.", self.terminal_name(&key)))
                } else {
                    ("Close this terminal?", "This ends the terminal and its running programs.".into())
                };
                self.open_overlay(mods::new_overlay_id(), json!({"mod":"confirm","kind":"dialog","width":400,
                    "props":{"title":title,"detail":detail,"destructive":true,
                    "accept":if agent {"Terminate"} else {"Close"},"dontAsk":!agent,
                    "command":{"name":"canvas.close","args":{"terminal":key,"confirmed":if agent {"agent"} else {"terminal"}}}}}), window, cx);
            }
            _ => {
                if !agent && a["dont_ask"] == true {
                    if let Err(error) = settings::skip_terminal_confirmation(&settings::path()) { return self.fail(error); }
                    self.person.confirm_close_terminal = false;
                }
                self.dispatch("terminal.kill", &json!({"terminal":key}), true, window, cx);
            }
        }
    }

    /// `canvas.sync`: turns sync input on for the target panes (two or more), or off.
    pub(super) fn toggle_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut panes = vec![];
        if self.canvas_state.synced.borrow().is_empty() {
            panes = self.targets(window).into_iter().filter(|k| self.live.contains_key(k)).collect();
            if panes.len() < 2 { return self.fail("select two or more terminal panes to sync their input"); }
        }
        self.set_sync(panes, cx);
    }

    /// Sync input across `panes` (empty: off). The panes must be selected, or drawing ends it.
    pub(super) fn set_sync(&mut self, panes: Vec<String>, cx: &mut Context<Self>) {
        *self.canvas_state.synced.borrow_mut() = panes;
        cx.notify();
    }

    /// `canvas.equalize`: every target pane opens at the standard size; tile view re-tiles.
    pub(super) fn equalize_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let size = self.default_pane_size(window);
        let targets = self.targets(window);
        let mut changed = false;
        let ids: Vec<_> = self.canvas_state.doc.panes.iter().filter(|c| c.terminal().is_some() && targets.contains(&c.id)).map(|c| c.id.clone()).collect();
        for id in ids {
            changed |= self.canvas_state.step(canophy::Intent::TerminalSize { id, size }).panes;
        }
        if self.canvas_state.tile.is_some() { return self.tile_canvas(false, window, cx); }
        if changed {
            if let Some(first) = targets.first() { self.solve_layout(Some(first), None, cx); }
            self.canvas_changed(cx);
            cx.notify();
        }
    }

    /// `canvas.front` / `canvas.back`: moves the target panes above or below every other pane.
    /// A `terminal` outside the selection (a right-clicked pane) moves alone.
    pub(super) fn stack_panes(&mut self, front: bool, terminal: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let targets = match terminal {
            Some(t) if !self.canvas_state.selected.iter().any(|s| s == t) => vec![t.to_owned()],
            _ => self.targets(window),
        };
        if self.canvas_state.doc.stack(&targets, front) { self.canvas_changed(cx); cx.notify(); }
    }

    /// A press on pane `id` leaves the one the user is in. In a fitted row it steps instead
    /// (`raise_pane`), so the row does not fall apart under the pointer.
    fn leave_for(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.canvas_state.mode && !self.canvas_state.in_row(id) { self.leave_entered(window, cx); }
    }

    /// The second press of a double-click on a neighbor in the fitted row. The first one stepped
    /// to it and slid the row, so another pane may be under the pointer now: this still enters
    /// the one that was pressed.
    fn enter_stepped(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if e.click_count != 2 { return false; }
        let Some(id) = self.fitted().map(str::to_owned) else { return false };
        if !self.canvas_pane_at(e.position).is_some_and(|pane| pane.id != id && self.canvas_state.in_row(&pane.id)) { return false; }
        self.enter_pane(&id, true, window, cx);
        true
    }

    /// A click on a pane raises it; saves only when the order changed.
    fn raise_pane(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.fitted().is_some_and(|id| id != key) {
            // A neighbour in the row is stepped to, once its press is handled: the fit ends the
            // drag that press may have begun.
            if self.canvas_state.in_row(key) {
                let key = key.to_owned();
                return cx.defer_in(window, move |this, window, cx| this.fit_pane(&key, window, cx));
            }
            // Working on any other pane ends a fit, before a drag snapshots where everything is.
            self.canvas_state.unfit();
        }
        let keys = self.canvas_state.doc.with_grids(vec![key.to_owned()]);
        if self.canvas_state.doc.stack(&keys, true) { self.canvas_changed(cx); }
    }

    /// Terminates every pane behind one dialog listing them; without agents and with the
    /// terminal prompt switched off it just closes them.
    /// Asks before closing mod panes whose text exists only in canvas.json (notes).
    fn confirm_close_written(&mut self, panes: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let rows: Vec<_> = panes.iter().filter_map(|id| self.canvas_state.doc.panes.iter().find(|p| &p.id == id)).map(|p| {
            let hint = p.mod_name().and_then(|n| self.folders.get(n)).and_then(|f| f.hint.pane.as_ref());
            json!({"name":hint.map_or(p.kind_name(), |h| h.label.as_str()),"icon":hint.map_or("icons/x.svg", |h| h.icon.as_str()),"tint":true})
        }).collect();
        let title = if panes.len() == 1 { "Close this pane?".to_owned() } else { format!("Close {} panes?", panes.len()) };
        self.open_overlay(mods::new_overlay_id(), json!({"mod":"confirm","kind":"dialog","width":400,
            "props":{"title":title,"detail":"Their text is deleted. This cannot be undone.","panes":rows,"destructive":true,
            "accept":"Close and delete text",
            "command":{"name":"canvas.close","args":{"panes":panes}}}}), window, cx);
    }

    fn close_panes(&mut self, panes: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        // Closing a quick command's pane only takes the pane away; only its Stop button ends the command.
        let (commands, panes): (Vec<_>, Vec<_>) = panes.into_iter().partition(|k| self.is_quick_command(k));
        for key in &commands { self.dispatch("terminal.park", &json!({"terminal":key}), true, window, cx); }
        if panes.is_empty() { return; }
        if self.ask_wired(&panes, false, window, cx) { return; }
        let agents = panes.iter().any(|k| self.live.get(k).is_some_and(canvas_agent));
        if !agents && !self.person.confirm_close_terminal {
            for key in &panes { self.dispatch("terminal.kill", &json!({"terminal":key}), true, window, cx); }
            return;
        }
        let rows: Vec<_> = panes.iter().map(|k| self.pane_row(k)).collect();
        let title = if panes.len() == 1 { "Terminate this pane?".to_owned() } else { format!("Terminate {} panes?", panes.len()) };
        self.open_overlay(mods::new_overlay_id(), json!({"mod":"confirm","kind":"dialog","width":400,
            "props":{"title":title,"detail":"Their programs stop and the panes close.","panes":rows,"destructive":true,
            "accept":"Terminate and close all",
            "command":{"name":"canvas.close","args":{"terminals":panes,"wired":"cut"}}}}), window, cx);
    }

    pub(super) fn check_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editors = crate::programs::editors();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { crate::programs::installed_editors(editors) }).await;
            let _ = this.update_in(cx, |this, _, cx| {
                match result {
                    Ok(editors) => this.canvas_state.editors = editors,
                    Err(e) => this.canvas_state.error = Some(e),
                }
                cx.notify();
            });
        }).detach();
    }

    /// Moves the panel's open file tab onto the canvas as a pane, keeping its role and opener.
    pub(super) fn panel_to_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.canvas_state.file.clone() else { return self.fail("Open a file in a tab first") };
        let Some(path) = tab.file().cloned() else { return self.fail("Open a file in a tab first") };
        let mut args = json!({"path":path,"place":"canvas"});
        if let canvas::PanelTab::File { role, opener, pane_id, .. } = tab {
            args["role"] = json!(role);
            args["opener"] = json!(opener);
            args["pane_id"] = json!(pane_id);
        }
        self.open_preview(args, true, window, cx);
    }

    fn panel_editors(&self) -> Vec<crate::programs::Editor> {
        if self.panel_space().is_some_and(|s| s.machine.is_some()) {
            vec![]
        } else { self.canvas_state.editors.clone() }
    }

    /// A tab change may replace the editor. Keep the current draft until Discard is clicked.
    pub(super) fn change_panel(&mut self, change: PanelChange, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        if let Some((path, generation)) = state.file_path().and_then(|path| Some((path.clone(), *state.dirty.get(path)?))) {
            let space = state.active_dock_space().map(str::to_owned);
            if let Some(old) = state.draft_prompt.take() {
                self.close_overlay(&old.id, window, cx);
            }
            let id = mods::new_overlay_id();
            self.canvas_state.draft_prompt = Some(DraftPrompt { id: id.clone(), space, path, generation, change });
            self.open_overlay(id.clone(), json!({"mod":"confirm","kind":"dialog","width":400,
                "props":{"title":"Discard unsaved changes?","detail":"Your changes to this file will be lost.",
                "cancel":"Keep editing","alternate":{"label":"Discard","destructive":true,
                "command":{"name":"panel.discard_draft","args":{"id":id}}}}}), window, cx);
            return;
        }
        match change {
            PanelChange::Select(tab) => self.select_panel_tab(tab, window, cx),
            PanelChange::SelectInSpace { space, path } => {
                self.go_room(Some(space), window, cx);
                let tab = self.canvas_state.panel_tabs().find(|tab| tab.file() == Some(&path)).cloned();
                if let Some(tab) = tab { self.select_panel_tab(tab, window, cx); }
            }
            PanelChange::Open(args) => self.open_preview(args, true, window, cx),
            PanelChange::Hide => self.canvas_command("panel.close", window, cx),
        }
    }

    pub(super) fn discard_panel_draft(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        if state.draft_prompt.as_ref().is_none_or(|prompt| prompt.id != id) { return; }
        let DraftPrompt { path, generation, space, change, .. } = state.draft_prompt.take().unwrap();
        if state.active_dock_space() != space.as_deref() || state.file_path() != Some(&path)
            || state.dirty.get(&path) != Some(&generation)
            || matches!(&change, PanelChange::Select(tab) if !state.panel_tabs().any(|saved| saved == tab))
        { return; }
        if !self.finish_open_text_comment(window, cx) { return; }
        let state = &mut self.canvas_state;
        state.dirty.remove(&path);
        state.modes.remove(&(FileHost::Panel, path));
        self.change_panel(change, window, cx);
    }

    /// Selects a Files tab, keeping the active editor until the person discards its draft.
    pub(super) fn select_panel_tab(&mut self, tab: canvas::PanelTab, window: &mut Window, cx: &mut Context<Self>) {
        let state = &self.canvas_state;
        if state.file.as_ref() == Some(&tab) || !state.panel_tabs().any(|saved| *saved == tab) { return; }
        if state.file_path().is_some_and(|path| state.dirty.contains_key(path)) {
            self.change_panel(PanelChange::Select(tab), window, cx);
            return;
        }
        if !self.finish_open_text_comment(window, cx) { return; }
        if let Some(path) = tab.file()
            && file_kind(Path::new(path)).uses_pane_in_dock()
        {
            self.open_preview(json!({"path":path}), true, window, cx);
            return;
        }
        let state = &mut self.canvas_state;
        state.file = Some(tab);
        self.load_previews(None, window, cx);
        self.focus.focus(window, cx);
        self.sync(window, cx);
        self.enter_tabbed_terminal(window, cx);
        cx.notify();
    }

    /// Switch a local checkout after checking both the panel and canvas editors.
    pub(super) fn switch_files_branch(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = args["root"].as_str().filter(|root| Path::new(root).is_absolute()) else {
            return self.fail("Choose an absolute checkout folder");
        };
        let Some(branch) = args["branch"].as_str().filter(|branch| !branch.is_empty() && !branch.starts_with('-')) else {
            return self.fail("Choose a local branch");
        };
        let Ok(checkout) = Path::new(root).canonicalize() else { return self.fail("The checkout folder is unavailable"); };
        let within = |path: &str| Path::new(path).starts_with(root)
            || Path::new(path).canonicalize().is_ok_and(|path| path.starts_with(&checkout));
        let state = &mut self.canvas_state;
        let drafts = state.dirty.keys().map(String::as_str).chain(
            state.doc.panes.iter().filter(|p| state.card_drafts.contains(&p.id)).filter_map(|p| p.file()),
        );
        if drafts.into_iter().any(within) { return self.fail("Save your edits in this checkout before switching branches"); }
        if !state.switching_branches.insert(checkout.clone()) { return self.fail("A branch switch is already running in this checkout"); }
        let (root, branch) = (root.to_owned(), branch.to_owned());
        let reply = self.held_reply.take();
        let task_checkout = checkout.clone();
        let work = cx.background_executor().spawn(async move {
            let git = |args: &[&str]| {
                let args = args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
                let (code, out, error) = mods::run_blocking("git", &args, Some(root.clone()), std::time::Duration::from_secs(30))?;
                if code == 0 { Ok(out) } else if error.trim().is_empty() { Err("Git could not switch branches".into()) } else { Err(error.trim().to_owned()) }
            };
            let mut attempted = false;
            let result = (|| {
                let actual = git(&["rev-parse", "--show-toplevel"])?;
                if Path::new(actual.trim_end_matches(['\r', '\n'])).canonicalize().ok().as_ref() != Some(&task_checkout) {
                    return Err("Choose the checkout shown in Files".into());
                }
                git(&["show-ref", "--verify", "--", &format!("refs/heads/{branch}")])?;
                attempted = true;
                git(&["switch", "--no-guess", "--", &branch]).map(|_| ())
            })();
            (result, attempted.then_some(root))
        });
        cx.spawn_in(window, async move |this, cx| {
            let (result, refresh_root) = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.canvas_state.switching_branches.remove(&checkout);
                // A post-checkout hook can fail after Git changed HEAD and the working tree.
                if let Some(root) = refresh_root {
                    let affected = |path: &str| {
                        let path = Path::new(path);
                        path.starts_with(&root) || path.starts_with(&checkout)
                            || path.parent().and_then(|p| p.canonicalize().ok()).is_some_and(|p| p.starts_with(&checkout))
                    };
                    this.folders_checked.retain(|id, check| id.contains('/') || !affected(&check.cwd));
                    this.track_folders(cx);
                    let state = &mut this.canvas_state;
                    let paths = state.doc.panes.iter().filter_map(|pane| pane.path())
                        .chain(state.file_path().map(String::as_str))
                        .filter(|path| affected(path)).map(str::to_owned).collect::<HashSet<_>>();
                    mods::send_command("files", &json!({"name":"branch_changed","args":{"root":root,"paths":paths}}).to_string());
                    cx.notify();
                }
                if let Err(error) = &result { this.command_error("Switch branch", error, window, cx); }
            });
            if let Some(reply) = reply {
                let _ = reply.send(result.map_or_else(|e| json!({"error":e}), |_| json!({"ok":true})));
            }
        }).detach();
    }

    /// Opens a file as it is on another local branch, read-only, without touching the checkout
    /// every pane in it works in.
    pub(super) fn open_branch_file(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = args["root"].as_str().filter(|root| Path::new(root).is_absolute()) else {
            return self.fail("Choose an absolute checkout folder");
        };
        let (Some(branch), Some(rel)) = (args["branch"].as_str(), args["path"].as_str()) else {
            return self.fail("Choose a branch and a file");
        };
        let Ok(checkout) = Path::new(root).canonicalize() else { return self.fail("The checkout folder is unavailable"); };
        let Some(snapshot) = file_view::branch_snapshot_path(&checkout, branch, rel) else {
            return self.fail("Choose a local branch and a file inside the checkout");
        };
        let object = format!("refs/heads/{branch}:./{rel}");
        let reply = self.held_reply.take();
        let target = snapshot.clone();
        let work = cx.background_executor().spawn(async move {
            let out = std::process::Command::new("git").arg("-C").arg(&checkout).args(["cat-file", "blob", &object])
                .stdin(std::process::Stdio::null()).output().map_err(|e| format!("Cannot run git: {e}"))?;
            if !out.status.success() {
                let error = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                return Err(if error.is_empty() { "Git could not read the file on that branch".into() } else { error });
            }
            // Replace any older copy, then keep this one read-only so no editor saves into it.
            // shortcut: copies stay until the file is opened again; clear branch-view/ on start if it grows.
            let _ = std::fs::remove_file(&target);
            std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| format!("Cannot store the branch file: {e}"))?;
            std::fs::write(&target, &out.stdout).map_err(|e| format!("Cannot store the branch file: {e}"))?;
            let mut perms = std::fs::metadata(&target).map_err(|e| e.to_string())?.permissions();
            perms.set_readonly(true);
            std::fs::set_permissions(&target, perms).map_err(|e| e.to_string())
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| match &result {
                Ok(()) => this.open_preview(json!({"path":snapshot}), true, window, cx),
                Err(error) => this.command_error("Open branch file", error, window, cx),
            });
            if let Some(reply) = reply {
                let _ = reply.send(result.map_or_else(|e| json!({"error":e}), |()| json!({"ok":true})));
            }
        }).detach();
    }

    pub(super) fn panel_editor(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.canvas_state.file_path();
        let Some(path) = args["path"].as_str().or(active.map(String::as_str)).map(str::to_owned) else { return };
        let dirty = args["dirty"].as_bool();
        let done = args["done"].as_bool() == Some(true);
        let plan = self.canvas_state.doc.panel.tabs.iter().any(|tab| matches!(tab,
            canvas::PanelTab::File { path: open, role: canvas::FileRole::Plan, .. } if open == &path));
        // Source save callbacks can arrive after the editor's space is hidden.
        let pane = match args["pane"].as_str() {
            Some(id) => {
                if !self.canvas_state.doc.panes.iter().any(|pane| pane.id == id && pane.file() == Some(path.as_str())) { return; }
                Some(id.to_owned())
            }
            None if active == Some(&path) || done && plan
                || dirty.is_some() && self.canvas_state.dirty.contains_key(&path)
                || args["plan_edit"].as_u64().is_some_and(|id| self.plan_editors.get(&path).is_some_and(|edit| edit.id.0 == id)) => None,
            None => return,
        };
        let host = pane.clone().map_or(FileHost::Panel, |pane| FileHost::Card { pane });
        if let Some(dirty) = dirty {
            if self.canvas_state.shown_mode(&host, &path) == FileMode::Source {
                if let Some(pane) = pane {
                    if dirty { self.canvas_state.card_drafts.insert(pane); }
                    else { self.canvas_state.card_drafts.remove(&pane); }
                } else {
                    let state = &mut self.canvas_state;
                    if dirty && !state.dirty.contains_key(&path) {
                        state.dirty_generation += 1;
                        state.dirty.insert(path, state.dirty_generation);
                    } else if !dirty {
                        state.dirty.remove(&path);
                    }
                    cx.notify();
                }
            }
            return;
        }
        if done {
            let id = args["plan_edit"].as_u64();
            if id.is_some() && self.plan_editors.get(&path).is_none_or(|editor| Some(editor.id.0) != id) {
                return;
            }
            if file_view::can_preview(Path::new(&path)) {
                if let Err(error) = self.set_file_mode(&path, FileMode::Preview, pane.as_deref(), window, cx) {
                    self.command_error("Finish file edit", &error, window, cx);
                    return;
                }
                if plan && pane.is_none() {
                    if let Ok(text) = canvas::read_preview(Path::new(&path)) {
                        let revision = crate::comments::Revision::from_bytes(text.as_bytes());
                        // Resync now, not on the watcher's later reload, so a comment added right after Done anchors to the saved plan.
                        let target = crate::comments::Target::Plan(Path::new(&path).to_owned());
                        if let Some(set) = self.canvas_state.comment_sets.get(&target).filter(|set| set.revision != revision) {
                            let cleared = !set.comments.is_empty();
                            self.forget_comment_set(&target, cx);
                            if let Err(error) = self.load_comment_set(target, window, cx) {
                                self.command_error("Load plan comments", &error, window, cx);
                            }
                            if cleared {
                                self.toast(Toast {
                                    title: "Comments cleared: the plan changed".into(), body: None, level: Level::Info,
                                    action: Some(("preview.open".into(), json!({"path":path}))),
                                }, window, cx);
                            }
                        }
                        if let Some(review) = self.plan_reviews.get_mut(&path) {
                            review.revision = revision;
                        }
                        for view in self.canvas_state.previews.get(&path).into_iter().flat_map(|p| p.views.values()) {
                            view.update(cx, |view, cx| view.set_text(&text, cx));
                        }
                        if let Some(editor) = self.plan_editors.remove(&path) {
                            let _ = editor.reply.send(json!({"edit":"saved"}));
                        }
                    } else {
                        self.command_error("Finish plan edit", "The saved plan could not be read.", window, cx);
                        let _ = self.set_file_mode(&path, FileMode::Source, None, window, cx);
                    }
                }
                return;
            }
        } else {
            if let file_view::FileAccess::ReadOnly(_) = file_view::file_access(Path::new(&path)) {
                return self.fail("This file is read-only in Canopy");
            }
            let choice = args["choice"].as_str().unwrap_or("here");
            if choice == "here" {
                self.canvas_state.modes.insert((host, path.clone()), FileMode::Source);
            } else {
                let Some(editor) = self.panel_editors().into_iter().find(|e| e.key == choice) else { return };
                cx.spawn_in(window, async move |this, cx| {
                    let result = cx.background_executor().spawn(async move {
                        crate::spawn::command(&editor.argv[0]).args(&editor.argv[1..]).arg(&path)
                            .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()
                    }).await;
                    match result {
                        Ok(mut child) => { std::thread::spawn(move || { let _ = child.wait(); }); }
                        Err(e) => { let _ = this.update_in(cx, |this, window, cx| this.layout_notice("Editor", &format!("Could not open editor: {e}"), window, cx)); }
                    }
                }).detach();
            }
            self.canvas_state.doc.panel.editor = Some(choice.to_owned());
            self.canvas_changed(cx);
        }
        self.sync(window, cx);
        cx.notify();
    }

    /// Opens the original local document in Preview and reports launch errors.
    pub(super) fn open_in_preview(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        if !cfg!(target_os = "macos") { return self.fail("Preview is available on macOS"); }
        let Some(path) = Self::owned(args, "path").filter(|p| preview_external_path(Path::new(p))) else {
            return self.fail("Choose a local image or PDF");
        };
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move {
                let result = std::process::Command::new("/usr/bin/open")
                    .args(["-b", "com.apple.Preview", &path]).output()
                    .map_err(|e| format!("Could not open {path}: {e}"))?;
                if result.status.success() { Ok(()) } else {
                    Err(format!("Could not open {path}: {}", String::from_utf8_lossy(&result.stderr).trim()))
                }
            }).await;
            if let Err(error) = result {
                let _ = this.update_in(cx, |this, window, cx| this.command_error("Open in Preview", &error, window, cx));
            }
        }).detach();
    }

    /// The Files tree and bottom strip follow the same active space.
    fn panel_space(&self) -> Option<&crate::model::Space> {
        self.model.space(self.canvas_state.active_dock_space()?)
    }
    /// The space a window position belongs to: the room being shown, else the Home card under it.
    fn space_at(&self, position: Point<Pixels>) -> Option<String> {
        if let Some(room) = &self.canvas_state.doc.room { return Some(room.clone()); }
        let origin = self.bounds.borrow().get("canopy-canvas").map(|b| b.origin).unwrap_or_default();
        let p = self.canvas_state.doc.camera.to_world([
            f32::from(position.x - origin.x),
            f32::from(position.y - origin.y),
        ]);
        canvas::space_at(&self.canvas_state.doc.spaces, p).map(|s| s.space.clone())
    }
    /// The window root forwards modifier changes, including while a terminal has focus.
    pub(in crate::window) fn canvas_modifiers(&mut self, m: gpui::Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.has_canvas() && window.is_window_active() && !m.alt && !m.shift && !m.function
            && if cfg!(target_os = "macos") { m.platform && !m.control } else { m.control && !m.platform };
        if !held {
            self.hide_key_hints(window, cx);
        } else if self.canvas_state.hint_timer.is_none() && self.canvas_state.actions.is_none() {
            self.canvas_state.hint_timer = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(400)).await;
                this.update_in(cx, |this, window, cx| this.show_key_hints(window, cx))
            }));
        }
    }

    fn show_key_hints(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas_state.actions = Some(crate::keys::listing());
        if mods::publish_window(self.window_json(window)) { self.refresh_snapshot_mods(cx); }
        self.sync(window, cx);
        cx.notify();
    }

    pub(super) fn hide_key_hints(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.hint_timer.is_none() && self.canvas_state.actions.is_none() { return; }
        self.canvas_state.hint_timer = None;
        self.canvas_state.actions = None;
        if mods::publish_window(self.window_json(window)) { self.refresh_snapshot_mods(cx); }
        self.sync(window, cx);
        cx.notify();
    }
    /// Shows a space's room (None: Home) with the camera it had there; a first visit fits what is inside.
    pub(super) fn go_room(&mut self, room: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        // Any space tab or Home puts an expanded browser back, even the place already shown.
        self.collapse_browser(window, cx);
        if room == self.canvas_state.doc.room {
            if let Some(id) = room { self.activate_space_from_canvas(id, window, cx); }
            return;
        }
        let first = !self.canvas_state.doc.cameras.contains_key(&room.clone().unwrap_or_default());
        self.end_canvas_drag(cx);
        // Leaving a tiled place ends its grid at once (no ease into the next place).
        self.canvas_state.untile(self.person.tile_zoom_out, self.person.tile_restore_dock, self.person.tile_gap);
        self.canvas_state.motion = Motion::default();
        self.canvas_state.wheel_zoom = None;
        self.canvas_state.wheel_pan_at = None;
        self.canvas_state.step(canophy::Intent::Go(room.clone()));
        self.canvas_state.selected.clear();
        self.canvas_state.wire.selected = None;
        (self.canvas_state.wire.drag, self.canvas_state.wire.sticky) = (None, false);
        self.canvas_state.connecting = None;
        self.canvas_state.previous_camera = None;
        if let Some(id) = &room {
            self.canvas_state.recent.retain(|r| r != id);
            self.canvas_state.recent.insert(0, id.clone());
            self.model.active = Some(id.clone());
            self.sync_active_dock();
        }
        if first { self.canvas_command("canvas.fit", window, cx); }
        self.canvas_changed(cx);
        self.focus.focus(window, cx);
        self.sync(window, cx);
        cx.notify();
    }
    /// Selects a Home card without entering its room.
    fn activate_space_from_canvas(&mut self, space: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.active_dock_space() != Some(space.as_str()) {
            self.model.active = Some(space);
            self.sync(window, cx);
            cx.notify();
        }
    }
    /// Whether the canvas-keys strip shows one connect line instead of its key list: a wire
    /// follows the pointer, or a keyboard connection is pending.
    fn connect_hint(&self) -> bool {
        self.canvas_state.wire.sticky || self.canvas_state.connecting.is_some()
    }

    /// Own active drafts even while the canvas draws another room. Only visible slots start a copy.
    pub(super) fn draft_mods(&self) -> impl Iterator<Item = (String, Instance)> + '_ {
        let state = &self.canvas_state;
        let panel = state.dirty.keys().map(|path| self.panel_viewer(path));
        panel.chain(state.doc.panes.iter().filter_map(|pane| {
            let path = pane.file().filter(|_| state.card_drafts.contains(&pane.id))?;
            Some(file_view::viewer_slot(path, FileHost::Card { pane: pane.id.clone() }))
        }))
    }

    fn panel_viewer(&self, path: &str) -> (String, Instance) {
        let (slot, mut instance) = file_view::viewer_slot(path, FileHost::Panel);
        if self.canvas_state.doc.panel.tabs.iter().any(|tab| matches!(tab,
            canvas::PanelTab::File { path: open, role: canvas::FileRole::Plan, .. } if open == path))
        {
            instance.props["plan_source"] = json!(true);
        }
        if let Some(editor) = self.plan_editors.get(path) {
            instance.props["plan_edit"] = json!(editor.id.0);
        }
        (slot, instance)
    }

    pub(super) fn panel_mods(&self) -> Vec<(String, Instance)> {
        if !self.has_canvas() { return vec![]; }
        let mut slots = vec![];
        if self.canvas_state.connecting.is_some() {
            slots.push(("canvas-keys".into(), Instance { name: "canvas-keys".into(), props: json!({"connecting":self.canvas_state.connecting.is_some()}) }));
        }
        // A wire following the pointer (helper bar Connect, a clicked "+") shows only its one-line
        // hint, never the key list.
        if self.canvas_state.wire.sticky {
            slots.retain(|(slot, _)| slot != "canvas-keys");
            slots.push(("canvas-keys".into(), Instance { name: "canvas-keys".into(), props: json!({"pointer":true}) }));
        }
        for pane in &self.canvas_state.doc.panes {
            if !self.canvas_state.doc.shown(pane) { continue; }
            let host = FileHost::Card { pane: pane.id.clone() };
            if let Some(path) = pane.file().filter(|path| self.canvas_state.shown_mode(&host, path) == FileMode::Source) {
                slots.push(file_view::viewer_slot(path, host));
            }
            if let Some(name) = pane.mod_name().filter(|_| self.mod_pane_hint(pane).is_some()) {
                slots.push((format!("pane:{}", pane.id), Instance { name: name.into(), props: json!({"pane":pane.id}) }));
            }
        }
        // A docked mod pane runs while it is the panel's active tab, under the same slot it has
        // on the canvas.
        if let Some(pane) = self.canvas_state.active_panel_pane().and_then(|id| self.canvas_state.doc.panes.iter().find(|p| p.id == id))
            && let Some(name) = pane.mod_name().filter(|_| self.mod_pane_hint(pane).is_some())
        {
            slots.push((format!("pane:{}", pane.id), Instance { name: name.into(), props: json!({"pane":pane.id}) }));
        }
        let space = self.panel_space();
        if self.files_shown() {
            slots.push((
                "canvas-tree".into(),
                Instance {
                    name: "files".into(),
                    props: json!({"canvas":"tree","root":space.map(|s| &s.folder),"on":space.and_then(|s| s.machine.as_deref())}),
                },
            ));
        }
        if let Some(path) = self.canvas_state.file_path().filter(|path| self.canvas_state.shown_mode(&FileHost::Panel, path) == FileMode::Source) {
            slots.push(self.panel_viewer(path));
        }
        slots
    }
    /// Selects the tab of a dockable mod pane kind (`mod:changes`), or docks a new one.
    pub(in crate::window) fn show_dock(&mut self, kind: &str, window: &mut Window, cx: &mut Context<Self>) {
        let state = &self.canvas_state;
        // The strip's own ownership rules, so a pane with no explicit space is found too.
        let open = state.panel_tabs()
            .find(|t| t.pane_id().is_some_and(|id| state.doc.panes.iter().any(|p| &p.id == id && p.kind_name() == kind)))
            .cloned();
        match open {
            Some(tab) => self.select_panel_tab(tab, window, cx),
            None => self.run_key("canvas.pane_new", json!({"kind":kind}), window, cx),
        }
    }
    /// Lets go of a session's pending review: it was answered elsewhere, or a newer plan replaces it.
    pub(super) fn end_session_review(&mut self, session: &crate::plan_review::SessionId) {
        self.plan_reviews.retain(|_, review| {
            let keep = review.request.session_id != *session;
            if !keep { let _ = review.reply.send(json!(crate::plan_review::Decision::Cancel)); }
            keep
        });
    }

    /// Starts a pending review and selects the matching plan tab in the dock.
    pub(super) fn begin_plan_review(
        &mut self,
        id: crate::plan_review::ReviewId,
        mut request: crate::plan_review::Request,
        reply: std::sync::mpsc::Sender<Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.has_canvas() { return Err("Open the Canvas layout to review plans in Canopy".into()); }
        if request.terminal.as_ref().is_some_and(|terminal| !self.live.contains_key(&terminal.0)) {
            return Err("The plan's terminal is unavailable".into());
        }
        if !request.path.is_absolute() { return Err("The plan path must be absolute".into()); }
        request.path = request.path.canonicalize().map_err(|error| format!("Cannot find the plan: {error}"))?;
        let path = request.path.to_str().ok_or("The plan path must be UTF-8")?.to_owned();
        // shortcut: a plan rejected in Claude's own chooser keeps its buttons until the next plan; no hook reports that.
        self.end_session_review(&request.session_id);
        if self.plan_reviews.contains_key(&path) { return Err(format!("{path} already has a pending review")); }
        if self.plan_editors.contains_key(&path) || self.canvas_state.dirty.contains_key(&path)
        {
            return Err("This plan already has an open draft".into());
        }
        let content = canvas::read_preview(&request.path).map_err(|error| format!("Cannot read the plan: {error}"))?;
        if crate::comments::Revision::from_bytes(content.as_bytes()) != request.sha256 {
            return Err("The plan changed before Canopy opened it".into());
        }
        let terminal = request.terminal.clone();
        let origin = match &terminal {
            Some(terminal) => cell_space(&self.model, &self.live, &terminal.0),
            None => request.folder.as_deref().and_then(|folder| folder_space(&self.model, folder, self.canvas_state.active_dock_space())),
        }.map(|space| space.id.clone());
        let beside = self.plan_session(&path, terminal.as_ref());
        // Only a plan that opens as a tab takes the place of what is open now.
        if beside.is_none() && origin.as_deref().or_else(|| self.canvas_state.active_dock_space()) == self.canvas_state.active_dock_space() {
            if self.canvas_state.file_path().is_some_and(|file| self.canvas_state.dirty.contains_key(file)) {
                return Err("Finish the open editor draft before reviewing a plan".into());
            }
            if !self.finish_open_text_comment(window, cx) {
                return Err("Finish the open comment before reviewing a plan".into());
            }
        }
        let placed = self.place_plan(&path, terminal.clone(), terminal, origin.clone(), PlanIntent::Review, window, cx)?;
        let pane = beside.as_ref().and_then(|_| placed["pane"].as_str());
        self.set_file_mode(&path, FileMode::Preview, pane, window, cx)?;
        for view in self.canvas_state.previews.get(&path).into_iter().flat_map(|p| p.views.values()) {
            view.update(cx, |view, cx| view.set_text(&content, cx));
        }
        self.plan_revision_shown(&path, &content, window, cx);
        let revision = request.sha256.clone();
        self.plan_reviews.insert(path, super::PlanReviewWait { id, request, revision, reply });
        if beside.is_none() && let Some(space) = origin.filter(|space| self.canvas_state.active_dock_space() != Some(space.as_str())) {
            self.toast(Toast {
                title: "Plan ready for review".into(), body: None, level: Level::Info,
                action: Some(("space.select".into(), json!({"id":space}))),
            }, window, cx);
        }
        cx.notify();
        Ok(())
    }

    /// Opens a waiting editor's plan in the Source editor, as the Edit plan action does.
    pub(super) fn begin_plan_edit(
        &mut self,
        id: crate::plan_review::ReviewId,
        request: crate::plan_review::EditRequest,
        reply: std::sync::mpsc::Sender<Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        // A terminal this window does not show, or a path it cannot name, quietly keeps the terminal editor.
        let Some(path) = request.path.to_str() else { return Err(""); };
        if !self.live.contains_key(&request.terminal.0) { return Err(""); }
        if !self.has_canvas() { return Err("Open a space first: a plan opens as one of its tabs."); }
        if self.canvas_state.dirty.contains_key(path) { return Err("The plan has unsaved changes in Canopy. Save or discard them, then edit again."); }
        if self.plan_editors.contains_key(path) { return Err("The plan is already open for editing in Canopy."); }
        if self.plan_reviews.get(path).is_some_and(|review|
            review.request.terminal.as_ref() != Some(&request.terminal) || review.request.harness != crate::plan_review::Harness::Claude) {
            return Err("Another agent's review holds this plan in Canopy. Finish that review first.");
        }
        let tab = self.canvas_state.doc.panel.tabs.iter().find(|tab| matches!(tab,
            canvas::PanelTab::File { path: open, role: canvas::FileRole::Plan, opener: Some(terminal), .. }
                if open == path && *terminal == request.terminal)).cloned();
        if let Some(tab) = tab {
            let owner = self.canvas_state.panel_tab_space(&tab);
            self.canvas_state.show_dock_tab(tab, owner);
        } else if request.plan {
            let terminal = request.terminal;
            if let Err(error) = self.place_plan(path, Some(terminal.clone()), Some(terminal), None, PlanIntent::Edit, window, cx) {
                self.command_error("Open plan editor", &error, window, cx);
                return Err("");
            }
        } else {
            return Err("");
        }
        // Registered first, so the source editor opens with this wait's id and its Done reports back.
        self.plan_editors.insert(path.into(), super::PlanEditWait { id, reply });
        if let Err(error) = self.set_file_mode(path, FileMode::Source, None, window, cx) {
            self.plan_editors.remove(path);
            self.command_error("Open plan editor", &error, window, cx);
            return Err("");
        }
        cx.notify();
        Ok(())
    }

    fn decide_plan_review(
        &mut self,
        path: &str,
        id: crate::plan_review::ReviewId,
        action: PlanReviewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::plan_review::Decision;
        if self.plan_reviews.get(path).is_none_or(|review| review.id != id) { return; }
        if self.canvas_state.dirty.contains_key(path) {
            self.command_error("Finish plan review", "Save or discard the open plan draft first.", window, cx);
            return;
        }
        let review = &self.plan_reviews[path];
        let request = &review.request;
        let changed = review.revision != request.sha256;
        let approve = matches!(action, PlanReviewAction::Accept | PlanReviewAction::AcceptWithComments);
        if approve && request.harness == crate::plan_review::Harness::Codex && changed {
            self.command_error("Continue in Codex", "Send the edited plan with Request changes first.", window, cx);
            return;
        }
        let content = canvas::read_preview(&request.path).ok().filter(|content|
            crate::comments::Revision::from_bytes(content.as_bytes()) == review.revision);
        let target = crate::comments::Target::Plan(request.path.clone());
        if content.is_some() && !self.finish_text_comment_for(&target, window, cx) { return; }
        let review = &self.plan_reviews[path];
        if let PlanReviewAction::RequestChanges(Some(id)) = &action
            && self.canvas_state.comment_sets.get(&target)
                .is_none_or(|set| !set.comments.iter().any(|comment| &comment.id == id))
        {
            self.command_error("Send plan comment", "The comment is empty or no longer exists.", window, cx);
            return;
        }
        let decision = if let Some(plan) = content {
            if matches!(action, PlanReviewAction::Accept) {
                Decision::Approve { plan, mode: self.person.plan_approve }
            } else {
                let comments = self.canvas_state.comment_sets.get(&target)
                    .filter(|set| set.revision == review.revision)
                    .map(|set| {
                        if let PlanReviewAction::RequestChanges(Some(id)) = &action {
                            let mut selected = set.clone();
                            selected.comments.retain(|comment| &comment.id == id);
                            return crate::comments::format(&selected);
                        }
                        crate::comments::format(set)
                    }).filter(|text| !text.trim().is_empty());
                if approve {
                    let Some(comments) = comments else {
                        self.command_error("Approve with comments", "Add a comment to the plan first.", window, cx);
                        return;
                    };
                    Decision::Approve { plan: crate::plan_review::with_comments(&plan, &comments), mode: self.person.plan_approve }
                } else {
                    let mut message = comments.unwrap_or_else(|| "Please revise the plan and ask for review again.".into());
                    if changed {
                        message.push_str("\n\nUse this edited plan as the basis for the next proposal:\n\n");
                        message.push_str(&plan);
                    }
                    Decision::Changes { message }
                }
            }
        } else {
            self.toast(Toast {
                title: "Plan changed during review".into(),
                body: Some("Use the terminal to review the current plan.".into()),
                level: Level::Error,
                action: review.request.terminal.as_ref().map(|terminal| ("pane.focus".into(), json!({"pane": terminal.0}))),
            }, window, cx);
            Decision::Cancel
        };
        let approved = matches!(decision, Decision::Approve { .. });
        let review = self.plan_reviews.remove(path).unwrap();
        let _ = review.reply.send(json!(decision));
        if approved { self.close_plan_grid(path, window, cx); }
        cx.notify();
    }

    /// The button that answers the plan under review at `path`, with the other answers in its menu.
    /// A plan's tab and its pane both draw it.
    fn plan_decision(&self, path: &str, cx: &mut Context<Self>) -> Option<Div> {
        let review = self.plan_reviews.get(path)?;
        let codex = review.request.harness == crate::plan_review::Harness::Codex;
        let commented = self.canvas_state.has_comments(&crate::comments::Target::Plan(review.request.path.clone()));
        let mut actions = plan_actions(codex, commented, review.revision != review.request.sha256).into_iter();
        let (label, action) = actions.next()?;
        let rest: Vec<_> = actions.collect();
        let review = review.id.0;
        let args = json!({"path":path,"review":review,"action":action});
        let path = path.to_owned();
        Some(div().flex().flex_none().items_center().h(wpx(24.)).rounded(wpx(ui::RADIUS_SM)).overflow_hidden().bg(c("hover"))
            // A press here is not the start of a pane drag.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().id("plan-decide").debug_selector(|| "plan-decide".into()).flex().items_center().px(wpx(8.)).h_full().cursor_pointer()
                .role(gpui::Role::Button).aria_label(label).text_size(wpx(12.)).text_color(c("foreground"))
                .hover(|s| s.bg(c("border")))
                .on_click(cx.listener(move |this, _, window, cx| this.run("plan.decide", args.clone(), window, cx)))
                .child(label))
            .when(!rest.is_empty(), |d| d.child(div().id("plan-decide-menu").flex().items_center().justify_center().w(wpx(22.)).h_full()
                .role(gpui::Role::Button).aria_label("More plan actions").tooltip(strip_tooltip("More plan actions".into(), None))
                .border_l_1().border_color(c("border")).cursor_pointer().hover(|s| s.bg(c("border")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let items = rest.iter().map(|(label, action)| Item::new(*label, "plan.decide", json!({"path":path,"review":review,"action":action}))).collect();
                    this.open_list_menu(items, None, window, cx);
                }))
                .child(svg().path("mods/files/chevron-down.svg").size(wpx(12.)).text_color(c("muted-foreground"))))))
    }

    /// The session's pane that a plan opens beside in one grid (`agents.plan_view`). None: the plan
    /// opens as a tab, because the setting says so, the user keeps this plan in one, or the session
    /// has no pane standing on the canvas.
    fn plan_session(&self, path: &str, opener: Option<&crate::comments::AgentAddr>) -> Option<String> {
        if self.person.agents_plan_view != settings::PlanView::Grid { return None; }
        let state = &self.canvas_state;
        if matches!(open_plan(&state.doc, path), Some(OpenPlan::Tab { .. })) { return None; }
        let id = &opener?.0;
        let pane = state.doc.panes.iter().find(|p| p.id == *id && p.terminal().is_some())?;
        (pane.pinned.is_none() && !state.doc.docked(id) && !state.popped.contains_key(id)).then(|| id.clone())
    }

    /// Whether opening the grid of `session` now would take the user from something else: another
    /// space, a tab, another pane or grid, the chat or a comment being written.
    fn busy_away_from(&self, session: &str, window: &Window, cx: &App) -> bool {
        let state = &self.canvas_state;
        let typing = window.focused(cx).is_some() && !self.focus.is_focused(window)
            && !self.terms.get(&cell_slot(session)).is_some_and(|term| term.view.read(cx).owns_keyboard_focus(window, cx));
        typing || self.canvas_behind() || state.text_comment_editor.is_some()
            || !state.doc.panes.iter().any(|p| p.id == session && state.doc.shown(p))
            || state.entered().is_some_and(|id| id != session)
            || state.tile.as_ref().is_some_and(|tile| !tile.contains(session))
    }

    /// Opens the grid of a session with its plan beside it. A session already in a grid takes the
    /// plan into that one.
    fn open_plan_grid(&mut self, plan: &str, session: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(space) = self.canvas_state.doc.panes.iter().find(|p| p.id == session).map(|p| p.space.clone()) else { return };
        if self.canvas_state.doc.room != space { self.go_room(space, window, cx); }
        self.show_canvas(window, cx);
        if self.canvas_behind() { return; }
        if self.canvas_state.tile.as_ref().is_some_and(|tile| !tile.contains(session)) {
            self.leave_tile(self.person.tile_zoom_out, window, cx);
        }
        let state = &mut self.canvas_state;
        // The session comes last: a pane that joins goes beside the selected one.
        state.selected = vec![plan.to_owned(), session.to_owned()];
        if let Some(tile) = &mut state.tile {
            tile.zoomed = None;
            tile.others.remove(plan);
            if !tile.order.iter().any(|id| id == plan) { tile.order.push(plan.to_owned()); }
            self.tile_canvas(false, window, cx);
        } else {
            self.tile_canvas(true, window, cx);
        }
        // A grid of the two puts the plan on its side (`plan.side`), wherever their panes stood.
        let want = match self.person.plan_side { settings::Side::Right => [session, plan], settings::Side::Left => [plan, session] };
        if let Some(tree) = self.canvas_state.tile.as_mut().and_then(|tile| tile.tree.as_mut())
            && tree.leaves() == [want[1], want[0]]
            && tree.swap(plan, session)
        {
            self.tile_canvas(false, window, cx);
        }
        self.canvas_state.selected = vec![session.to_owned()];
        cx.notify();
    }

    /// `plan.show`: what the "Plan ready" toast runs.
    pub(super) fn plan_show(&mut self, args: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !person { return self.fail("only the user can open a plan's grid"); }
        let id = |key: &str| args[key].as_str().filter(|id| self.canvas_state.doc.panes.iter().any(|p| p.id == **id)).map(str::to_owned);
        let (Some(plan), Some(session)) = (id("plan"), id("session")) else { return self.fail("The plan or its session is closed") };
        self.open_plan_grid(&plan, &session, window, cx);
    }

    /// Ends the open grid a plan is in, once it is approved or moves to a tab: back to the view from
    /// before. A grid that holds other panes too stays, and only the plan leaves it.
    pub(super) fn close_plan_grid(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        let Some(plan) = state.doc.panes.iter().find(|p| is_plan(p, path)).map(|p| p.id.clone()) else { return };
        let Some(tile) = state.tile.as_mut().filter(|tile| tile.contains(&plan)) else { return };
        if tile.tree.as_ref().is_some_and(|tree| tree.leaves().len() <= 2) {
            let how = if tile.kept { settings::TileZoomOut::Keep } else { settings::TileZoomOut::Ungroup };
            return self.leave_tile(how, window, cx);
        }
        let cell = tile.rects(tile.gap).into_iter().filter(|(id, _)| *id == plan).collect::<Vec<_>>();
        let stood = tile.before.extract_if(.., |stood| stood.id == plan).collect::<Vec<_>>();
        tile.order.retain(|id| *id != plan);
        tile.others.insert(plan);
        if let Some(stood) = stood.first() { state.doc.scatter(&[], std::slice::from_ref(stood), false); }
        else { state.doc.scatter(&cell, &[], true); }
        self.tile_canvas(false, window, cx);
    }

    /// `plan.decide`: the plan header's button and its menu. The user's alone, or an agent could
    /// approve its own plan.
    pub(super) fn plan_decide(&mut self, args: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !person { return self.fail("only the user can decide a plan review"); }
        let Ok(action) = serde_json::from_value::<PlanReviewAction>(args["action"].clone()) else {
            return self.fail("plan.decide action is accept, accept_with_comments or request_changes");
        };
        let path = args["path"].as_str().unwrap_or_default();
        // The review the button was drawn for: a menu left open must not approve a newer plan unread.
        match self.plan_reviews.get(path).map(|review| review.id).filter(|id| args["review"].as_u64() == Some(id.0)) {
            Some(id) => self.decide_plan_review(path, id, action, window, cx),
            None => self.fail("This plan changed or was already answered: read it again, then decide"),
        }
    }

    /// Opens a Markdown plan as a panel tab and remembers the calling terminal as its first target.
    pub(super) fn open_plan_tab(
        &mut self,
        path: &str,
        opener: Option<crate::comments::AgentAddr>,
        wire: Option<crate::comments::AgentAddr>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        self.place_plan(path, opener, wire, None, PlanIntent::Show, window, cx)
    }

    /// `space` places a plan whose agent has no terminal here; without either, the current space.
    #[allow(clippy::too_many_arguments)]
    fn place_plan(
        &mut self,
        path: &str,
        mut opener: Option<crate::comments::AgentAddr>,
        mut wire: Option<crate::comments::AgentAddr>,
        space: Option<String>,
        intent: PlanIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        let path = Path::new(path);
        if !path.is_absolute() { return Err("canvas.pane_new: plan path must be absolute".into()); }
        if file_kind(path) != FileKind::Markdown { return Err("canvas.pane_new: plan path must be Markdown".into()); }
        let path = path.canonicalize().map_err(|e| format!("cannot open plan: {e}"))?;
        let content = canvas::read_preview(&path).map_err(|e| format!("cannot read plan: {e}"))?;
        let path = path.to_string_lossy().into_owned();
        if let Some(review) = self.plan_reviews.get(&path) {
            opener = review.request.terminal.clone();
            wire = opener.clone();
        }
        let target = crate::comments::Target::Plan(Path::new(&path).to_owned());
        let changed = match crate::comments::Store::app_home().load(target.clone(), Some(content.as_bytes())) {
            Ok(load) => load.plan_changed,
            Err(error) => {
                self.toast(Toast {
                    title: "Plan comments could not be checked".into(), body: Some(error.to_string()), level: Level::Error,
                    action: Some(("preview.open".into(), json!({"path":path}))),
                }, window, cx);
                false
            }
        };
        if changed {
            if let Some(set) = self.canvas_state.comment_sets.remove(&target) {
                for comment in set.comments {
                    self.canvas_state.comment_inputs.remove(&comment.id);
                    self.canvas_state.comment_enters.remove(&comment.id);
                }
            }
            self.canvas_state.comment_drafts.remove(&target);
            self.canvas_state.comment_sending.remove(&target);
            self.toast(Toast {
                title: "Comments cleared: the plan changed".into(), body: None, level: Level::Info,
                action: Some(("preview.open".into(), json!({"path":path}))),
            }, window, cx);
        }
        let existing = open_plan(&self.canvas_state.doc, &path);
        let beside = if intent == PlanIntent::Edit { None } else { self.plan_session(&path, opener.as_ref().or(wire.as_ref())) };
        if let Some(open) = existing {
            return self.show_open_plan(open, path, opener, wire, intent, beside, window, cx);
        }
        // A plain preview of this file has no plan comments.
        if beside.is_some() { self.canvas_state.previews.remove(&path); }
        let (spawn, space) = wire.as_ref().and_then(|address| {
            let pane = self.canvas_state.doc.panes.iter().find(|pane| pane.id == address.0 && pane.terminal().is_some())?;
            Some((Spawn::Beside(address.0.clone(), self.person.plan_side), pane.space.clone()))
        }).unwrap_or_else(|| {
            let space = opener.as_ref().and_then(|address| cell_space(&self.model, &self.live, &address.0))
                .map(|space| space.id.clone()).or(space).or_else(|| self.canvas_state.active_dock_space().map(str::to_owned));
            (Spawn::User { cursor: None }, space)
        });
        let (pane, path, _) = self.add_file_pane(Path::new(&path), &spawn, space, canvas::FileRole::Plan, false, window, cx)?;
        if beside.is_some() { return self.show_open_plan(OpenPlan::Card(pane), path, opener, wire, intent, beside, window, cx); }
        self.open_preview(json!({"path":path,"role":"plan","opener":opener,"pane_id":pane}), false, window, cx);
        let wired = wire.as_ref().is_some_and(|address| {
            !self.is_quick_command(&address.0)
                && self.canvas_state.doc.connect(&pane, &address.0)
        });
        self.canvas_changed(cx);
        Ok(json!({"kind":"plan","pane":pane,"path":path,"wired":wired}))
    }

    /// A plan that is already open is shown where it is: on the canvas, `beside` its session in one
    /// grid, or in its tab. Only an edit, or a review without a session on the canvas, moves it from
    /// its pane into a tab.
    #[allow(clippy::too_many_arguments)]
    fn show_open_plan(
        &mut self,
        open: OpenPlan,
        path: String,
        opener: Option<crate::comments::AgentAddr>,
        wire: Option<crate::comments::AgentAddr>,
        intent: PlanIntent,
        beside: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        let origin = opener.as_ref().map(|address| address.0.clone());
        let pane = match open {
            OpenPlan::Card(pane) if beside.is_some() => pane,
            OpenPlan::Card(pane) if intent == PlanIntent::Show && !self.plan_reviews.contains_key(&path) => {
                if self.canvas_state.doc.panes.iter().any(|p| p.id == pane && self.canvas_state.doc.shown(p)) {
                    self.toast_out_of_view(&pane, window, cx);
                } else {
                    self.toast(Toast {
                        title: "Plan is open in another space".into(), body: None, level: Level::Info,
                        action: Some(("pane.focus".into(), json!({"pane":pane}))),
                    }, window, cx);
                }
                pane
            }
            OpenPlan::Card(pane) => {
                self.open_preview(json!({"path":path,"role":"plan","opener":opener,"pane_id":pane}), false, window, cx);
                pane
            }
            OpenPlan::Tab { tab, pane } => {
                let tab = match (tab, opener) {
                    (canvas::PanelTab::File { path, role, opener: old, pane_id }, new) =>
                        canvas::PanelTab::File { path, role, opener: new.or(old), pane_id },
                    (tab @ canvas::PanelTab::Pane(_), _) => tab,
                };
                if let Some(saved) = self.canvas_state.doc.panel.tabs.iter_mut().find(|saved| **saved == tab) {
                    *saved = tab.clone();
                }
                let state = &mut self.canvas_state;
                if state.panel_tabs().any(|here| *here == tab) {
                    if state.file_path() != Some(&path) && state.file_path().is_some_and(|file| state.dirty.contains_key(file)) {
                        return Err("Save or discard the open Source draft first.".into());
                    }
                    if !self.finish_open_text_comment(window, cx) {
                        return Err("Finish the open comment first.".into());
                    }
                    // An agent reopening its plan must not take the keyboard.
                    self.bring_tab_forward(tab, window, cx);
                } else {
                    // Another space: it shows there, and this one stays put.
                    let owner = state.panel_tab_space(&tab);
                    state.show_dock_tab(tab, owner.clone());
                    if let Some(space) = owner {
                        self.toast(Toast {
                            title: "Plan is open in another space".into(), body: None, level: Level::Info,
                            action: Some(("space.select".into(), json!({"id":space.0}))),
                        }, window, cx);
                    }
                }
                pane
            }
        };
        let target = crate::comments::Target::Plan(Path::new(&path).to_owned());
        if let Some(origin) = origin {
            self.canvas_state.comment_ui.entry(target.clone()).and_modify(|state| state.target = Some(origin.clone()))
                .or_insert_with(|| comments_ui::State::for_origin(Some(origin.clone())));
        }
        self.load_comment_set(target, window, cx)?;
        let wired = wire.as_ref().is_some_and(|address| {
            !self.is_quick_command(&address.0) && self.canvas_state.doc.connect(&pane, &address.0)
        });
        self.canvas_changed(cx);
        if let Some(session) = beside
            && self.canvas_state.tile.as_ref().is_none_or(|tile| !tile.contains(&pane) || !tile.contains(&session))
        {
            if self.busy_away_from(&session, window, cx) {
                let name = Path::new(&path).file_name().map(|name| name.to_string_lossy().into_owned());
                self.toast(Toast {
                    title: "Plan ready".into(), body: name, level: Level::Info,
                    action: Some(("plan.show".into(), json!({"plan":pane,"session":session}))),
                }, window, cx);
            } else {
                self.open_plan_grid(&pane, &session, window, cx);
            }
        }
        cx.notify();
        Ok(json!({"kind":"plan","pane":pane,"path":path,"wired":wired}))
    }

    /// Opens a file as a pane (or a panel tab). `person` false is an agent or script, which never
    /// moves the camera.
    pub(super) fn open_preview(
        &mut self,
        args: Value,
        person: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let role = match args.get("role") {
            None => canvas::FileRole::Doc,
            Some(value) => match serde_json::from_value(value.clone()) {
                Ok(role) => role,
                Err(_) => return self.fail("file role must be doc or plan"),
            },
        };
        let opener = match args.get("opener") {
            None | Some(Value::Null) => None,
            Some(Value::String(address)) => Some(crate::comments::AgentAddr(address.clone())),
            _ => return self.fail("plan opener must be a terminal address"),
        };
        let pane_id = match args.get("pane_id") {
            None | Some(Value::Null) => None,
            Some(Value::String(id)) => Some(id.clone()),
            _ => return self.fail("plan pane_id must be a pane id"),
        };
        if role == canvas::FileRole::Plan
            && args["path"].as_str().is_some_and(|path| file_kind(Path::new(path)) != FileKind::Markdown)
        {
            return self.fail("plan previews require a Markdown file");
        }
        let point = match args.get("point") {
            Some(p) => match serde_json::from_value::<canophy::Point>(p.clone()) {
                Ok(p) if p.iter().all(|v| v.is_finite()) => p,
                _ => return self.fail("invalid canvas point"),
            },
            None => self.view_center(window),
        };
        let spawn = match args.get("point") {
            Some(Value::Null) | None => self.user_spawn(person, window),
            Some(_) => Spawn::Exact(point),
        };
        // The file picker answers later: it places the pane by what was asked, not by where the view was.
        let asked = args.get("point").cloned().unwrap_or(Value::Null);
        let Some(path) = args["path"].as_str() else {
            let paths = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Select file".into()),
            });
            cx.spawn_in(window, async move |this, cx| {
                if let Ok(Ok(Some(paths))) = paths.await {
                    if let Some(path) = paths.first() {
                        let _ = this.update_in(cx, |this, window, cx| {
                            this.open_preview(json!({"path":path,"point":asked}), true, window, cx)
                        });
                    }
                }
            })
            .detach();
            return;
        };
        if args["place"] != "canvas" && args.get("point").is_none() {
            let path = std::path::Path::new(path);
            if !path.is_absolute() {
                return self.fail("preview path must be absolute");
            }
            let canonical = path.canonicalize().unwrap_or_else(|_| path.to_owned());
            let kind = file_kind(&canonical);
            let state = &self.canvas_state;
            if state.file_path().is_some_and(|path| state.dirty.contains_key(path)) {
                if state.file_path().is_some_and(|path| Path::new(path) == canonical) { return; }
                if !person { return self.fail("Save or discard the open Source draft first."); }
                return self.change_panel(PanelChange::Open(args), window, cx);
            }
            if kind.uses_pane_in_dock() {
                let space = self.canvas_state.active_dock_space().map(str::to_owned);
                match self.add_file_pane(path, &spawn, space.clone(), role, true, window, cx) {
                    Ok((id, canonical, _)) => {
                        let state = &mut self.canvas_state;
                        if !state.remove_active_panel_file_owner(&canonical) {
                            state.doc.panel.file_spaces.remove(&canonical);
                            state.doc.panel.tabs.retain(|tab| tab.file() != Some(&canonical));
                        }
                        state.show_dock_tab(canvas::PanelTab::Pane(id), space.map(SpaceId));
                        self.canvas_changed(cx);
                        if person { self.focus.focus(window, cx); }
                        self.sync(window, cx);
                        cx.notify();
                    }
                    Err(error) => self.file_preview_error(path, error, window, cx),
                }
                return;
            }
            if let Err(error) = self.validate_preview(path, kind) {
                self.file_preview_error(path, error, window, cx);
                return;
            }
            let path = canonical.to_string_lossy().into_owned();
            if role == canvas::FileRole::Plan && pane_id.as_ref().is_some_and(|id| !self.canvas_state.doc.panes.iter().any(|pane| {
                pane.id == *id && matches!(&pane.kind, canvas::Kind::File { path: pane_path, role: canvas::FileRole::Plan } if pane_path == &path)
            })) {
                return self.fail("plan pane_id must name the plan's file pane");
            }
            if let Some(tab) = self.html_panel_tab(&path) {
                if person { self.select_panel_tab(tab, window, cx) } else { self.bring_tab_forward(tab, window, cx) }
                return;
            }
            if role == canvas::FileRole::Plan { self.close_plan_grid(&path, window, cx); }
            let was_plan = self.canvas_state.doc.panel.tabs.iter().any(|tab| matches!(tab,
                canvas::PanelTab::File { path: current, role: canvas::FileRole::Plan, .. } if current == &path));
            let tab = match role {
                canvas::FileRole::Doc => canvas::PanelTab::doc(path.clone()),
                canvas::FileRole::Plan => {
                    let opener = self.plan_reviews.get(&path)
                        .and_then(|review| review.request.terminal.clone()).or(opener);
                    canvas::PanelTab::plan(path.clone(), opener, pane_id.clone())
                }
            };
            canvas::open_panel_tab(&mut self.canvas_state.doc.panel.tabs, &tab);
            let tab = self.canvas_state.doc.panel.tabs.iter().find(|existing| **existing == tab).cloned().unwrap();
            if let canvas::PanelTab::File { role: canvas::FileRole::Plan, opener, .. } = &tab {
                let target = crate::comments::Target::Plan(Path::new(&path).to_owned());
                let origin = opener.as_ref().map(|address| address.0.clone());
                self.canvas_state.comment_ui.entry(target).and_modify(|state| {
                    if let Some(origin) = origin.clone() { state.target = Some(origin); }
                }).or_insert_with(|| comments_ui::State::for_origin(origin));
            }
            let state = &mut self.canvas_state;
            let owner = if tab.pane_id().is_some() {
                state.panel_tab_space(&tab)
            } else {
                let owner = state.active_dock_space().map(|id| SpaceId(id.to_owned()));
                state.add_panel_file_owner(&path, owner.clone());
                owner
            };
            state.show_dock_tab(tab, owner);
            if role == canvas::FileRole::Plan && !was_plan { self.canvas_state.previews.remove(&path); }
            let target = if role == canvas::FileRole::Plan {
                crate::comments::Target::Plan(Path::new(&path).to_owned())
            } else {
                crate::comments::Target::File(Path::new(&path).to_owned())
            };
            if let Err(error) = self.load_comment_set(target, window, cx) { self.fail(error); }
            if file_view::is_browser_file(&path)
                && self.canvas_state.file_mode(&FileHost::Panel, &path) == FileMode::Preview
            {
                match self.set_file_mode(&path, FileMode::Preview, None, window, cx) {
                    Ok(()) => return,
                    Err(error) => {
                        self.canvas_state.modes.insert((FileHost::Panel, path), FileMode::Source);
                        self.command_error("file.mode", &error, window, cx);
                    }
                }
            }
            self.load_previews(None, window, cx);
            // Nothing an agent opens takes the keyboard from what the user is writing.
            if person { self.focus.focus(window, cx); }
            self.sync(window, cx);
            cx.notify();
            return;
        }
        let room = self.canvas_state.doc.room.clone();
        match self.add_file_pane(std::path::Path::new(path), &spawn, room, role, false, window, cx) {
            Ok((id, ..)) => {
                if role == canvas::FileRole::Plan {
                    self.canvas_state.doc.undock(&id, point);
                    self.canvas_changed(cx);
                }
                let target = if role == canvas::FileRole::Plan {
                    crate::comments::Target::Plan(Path::new(path).to_owned())
                } else {
                    crate::comments::Target::File(Path::new(path).to_owned())
                };
                if let Err(error) = self.load_comment_set(target, window, cx) { self.fail(error); }
                if person { self.show_full_size(&id, window, cx) } else { self.toast_out_of_view(&id, window, cx) }
            },
            Err(error) => self.file_preview_error(Path::new(path), error, window, cx),
        }
    }

    /// The rects of the panes (and, on Home, space cards) in the current place that `pick` keeps.
    /// Pinned panes float over the camera, so zoom limits and fits leave them out.
    fn place_rects(&self, pick: impl Fn(&String) -> bool) -> Vec<canophy::Rect> {
        let doc = &self.canvas_state.doc;
        doc.panes.iter().filter(|c| doc.shown(c) && c.pinned.is_none() && pick(&c.id)).map(canvas::Pane::footprint)
            .chain(doc.spaces.iter().filter(|s| doc.room.is_none() && pick(&s.space)).map(|s| s.rect))
            .collect()
    }

    /// How far the camera may zoom in this place (see `canophy::zoom_range`).
    fn zoom_range(&self, window: &Window, _cx: &App) -> [f32; 2] {
        let [_, _, w, h] = self.open_canvas(window);
        canophy::zoom_range(&self.place_rects(|_| true), [w, h])
    }

    /// `zoom_range` widened to hold the current zoom, for gestures and zoom steps: a zoom left
    /// past a limit (a pane grew, or a sim went to actual size) moves back freely instead of
    /// being yanked to the limit on the next event; `settle_zoom` then eases it inside.
    fn gesture_range(&self, window: &Window, cx: &App) -> [f32; 2] {
        canophy::widen(self.zoom_range(window, cx), self.canvas_state.doc.camera.zoom())
    }

    /// Pushes each pane's layout into the views that draw it: a terminal's scale and world body
    /// (its grid reflows with the pane, including during edge scrolling), and a PDF's page
    /// display and destination raster scales. Runs after `sync_viewport`, so render only reads.
    pub(in crate::window) fn sync_panes(&mut self, cx: &mut Context<Self>) {
        self.sync_plan_marks(cx);
        self.canvas_state.drop_lost_fit();
        self.number_panes();
        let state = &self.canvas_state;
        let now = std::time::Instant::now();
        let motion = &state.motion.camera;
        let rested = motion.settled(now);
        let camera = state.doc.camera;
        let locked = state.locked();
        let doc = state.shown.as_ref().unwrap_or(&state.doc);
        // A terminal in a tab fills the tab's body, not its place on the canvas.
        for card in doc.panes.iter().filter(|p| p.terminal().is_some() && doc.docked(&p.id)) {
            if let Some(t) = self.terms.get(&cell_slot(&card.id)) { t.view.update(cx, |v, cx| v.leave_canvas(cx)); }
        }
        for card in doc.panes.iter().filter(|p| doc.shown(p)) {
            let layout = canophy::layout(canophy::pane_camera(motion, camera, card), card);
            match &card.kind {
                canvas::Kind::Terminal { .. } if !state.popped.contains_key(&card.id) => {
                    let Some(t) = self.terms.get(&cell_slot(&card.id)) else { continue };
                    // Resize follows the pane even while edge scrolling moves the camera.
                    let resizing = state.cell_resize.as_ref().is_some_and(|(id, _)| id == &card.id);
                    let tiled = state.is_cell(&card.id);
                    let settling = state.settling.is_some() && (tiled || state.fit.as_ref().is_some_and(|f| f.id == card.id));
                    // A neighbour in the fitted row keeps the grid of its own box.
                    let reflow = match state.row_size(&card.id) {
                        Some(own) => { let [w, h] = canophy::body_world(card, own); Reflow::Keep(size(px(w), px(h))) }
                        None if (rested && !settling) || resizing => Reflow::Now,
                        None => Reflow::Hold,
                    };
                    let [w, h] = layout.body_world;
                    let [_, _, br, bl] = self.pane_radii(&card.id, cx);
                    let corner = [bl, br].map(|r| layout.inner_radius(r));
                    t.view.update(cx, |v, cx| {
                        // Unentered cells let the wheel through, so the canvas pans over them, except
                        // in tile view (law 12), where the canvas never pans and a tile scrolls itself.
                        v.wheel_needs_focus = !locked;
                        v.set_scale(layout.scale, size(px(w), px(h)), reflow, corner, cx);
                    });
                }
                canvas::Kind::Pdf { .. } => {
                    let Some(view) = state.pdfs.get(&card.id) else { continue };
                    // The picture scales the page layout. Only the bitmap density changes.
                    let raster = rested.then(|| canophy::layout(camera, card).scale);
                    view.update(cx, |view, cx| {
                        view.set_fit_size(layout.body_world, cx);
                        view.set_display_scale(layout.scale, raster, cx);
                    });
                }
                canvas::Kind::Terminal { .. } | canvas::Kind::File { .. } | canvas::Kind::Image { .. }
                | canvas::Kind::Mod { .. } | canvas::Kind::Browser { .. } | canvas::Kind::Sim { .. } | canvas::Kind::Visual { .. } => {}
            }
        }
        if let Some(id) = state.active_panel_pane()
            && let Some(view) = state.pdfs.get(id)
        {
            let body = self.bounds.borrow().get(&format!("panel-body:{id}"))
                .map_or([400., 500.], |bounds| [bounds.size.width.into(), bounds.size.height.into()]);
            view.update(cx, |view, cx| {
                view.set_fit_size(body, cx);
                view.set_display_scale(1., Some(1.), cx);
            });
        }
        #[cfg(target_os = "macos")]
        if rested { self.sync_resting_browser_stills(cx); }
    }

    /// Measures the uncovered canvas and re-derives pinned panes when it changes.
    pub(in crate::window) fn sync_viewport(&mut self, window: &Window, cx: &mut Context<Self>) {
        // A locked canvas never moves its camera to follow the panels.
        let reveal = self.canvas_state.selected.last().filter(|_| !self.canvas_state.locked()).cloned();
        let was = self.canvas_state.viewport;
        self.set_viewport(reveal, window);
        let padded = self.canvas_state.fit.as_ref().is_some_and(|fit| fit.padding != self.person.canvas_fit_padding);
        // The row is in number order, so a new pane needs its number first.
        if self.canvas_state.fit.is_some() { self.number_panes(); }
        if was != self.canvas_state.viewport || padded || self.row_changed() { self.refit(window, cx); }
    }

    /// Takes the canvas's measured place. When that changed, pane `reveal` comes into view.
    fn set_viewport(&mut self, reveal: Option<String>, window: &Window) {
        let size = self.bounds.borrow().get("canopy-canvas").map(|b| b.size).unwrap_or(window.viewport_size());
        let view = canophy::Viewport { size: [f32::from(size.width), f32::from(size.height)], open: self.open_canvas_in(window.viewport_size()) };
        if view != self.canvas_state.viewport {
            self.canvas_state.viewport = view;
            self.canvas_state.step(canophy::Intent::ViewportChanged { reveal });
        }
    }

    /// The viewport centre in world pixels.
    pub(super) fn view_center(&self, window: &Window) -> canophy::Point {
        let size = self.bounds.borrow().get("canopy-canvas").map(|b| b.size).unwrap_or(window.viewport_size());
        self.canvas_state.doc.camera.to_world([f32::from(size.width) / 2., f32::from(size.height) / 2.])
    }

    fn validate_preview(&self, path: &Path, kind: FileKind) -> Result<(), String> {
        let result = match kind {
            FileKind::Pdf if pdf::has_pdf_header(path) => Ok(()),
            FileKind::Image if path.is_file() => Ok(()),
            FileKind::Pdf | FileKind::Image => Err("invalid or unreadable file".into()),
            FileKind::Svg | FileKind::Word | FileKind::Html | FileKind::Markdown | FileKind::Jsonl | FileKind::Text =>
                canvas::read_preview(path).map(|_| ()).map_err(|error| error.to_string()),
        };
        result.map_err(|error| format!("Can't preview {}: {error}", path.display()))
    }

    pub(super) fn file_preview_error(&mut self, path: &Path, error: String, window: &mut Window, cx: &mut Context<Self>) {
        self.toast(Toast {
            title: "Could not preview file".into(), body: Some(error.clone()), level: Level::Error,
            action: Some(("file.reveal".into(), json!({
                "path": if path.exists() { path } else { path.parent().unwrap_or(path) },
            }))),
        }, window, cx);
        self.fail(error);
    }

    /// Opens or moves a file-backed pane, returning its id, canonical path and kind.
    pub(super) fn add_file_pane(&mut self, path: &std::path::Path, spawn: &Spawn, space: Option<String>, role: canvas::FileRole, docked: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<(String, String, String), String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let canonical = path.canonicalize().map_err(|e| format!("Can't open {name}: {e}"))?
            .to_string_lossy().into_owned();
        let kind = file_kind(Path::new(&canonical));
        // A file under .canopy/visuals opens as a visual: same placement, reuse and wiring.
        let visual = crate::visual::Visual::parse(Path::new(&canonical));
        if visual.is_some() { crate::visual::check(Path::new(&canonical)).map_err(|e| format!("Can't open {name}: {e}"))?; }
        else { self.validate_preview(Path::new(&canonical), kind)?; }
        let (kind, natural) = if visual.is_some() {
            (visual_pane::kind(&canonical), visual_pane::natural(Path::new(&canonical)))
        } else { match kind {
            FileKind::Image => {
                let (w, h) = self.open_image(path, &canonical).map_err(|_| format!("Can't open {name}: not a readable image"))?;
                let natural = canophy::Natural { content: canophy::WorldSize::new(w as f32, h as f32), chrome: canophy::WorldSize::default() };
                (canvas::Kind::Image { path: canonical.clone() }, Some(natural))
            }
            FileKind::Pdf => (canvas::Kind::Pdf { path: canonical.clone(), highlights: vec![] }, None),
            FileKind::Svg | FileKind::Word | FileKind::Html | FileKind::Markdown | FileKind::Jsonl | FileKind::Text =>
                (canvas::Kind::File { path: canonical.clone(), role }, None),
        } };
        let path = canonical;
        let visual_dir = visual.map(|v| v.dir());
        let doc = &mut self.canvas_state.doc;
        // An HTML file showing its Preview is a browser pane on the canvas; reopening keeps it.
        let reuse = doc.panes.iter().find(|p| doc.docked(&p.id) == docked && (!docked || p.space == space)
            && (p.path() == Some(path.as_str()) || visual_dir.as_deref().is_some_and(|dir| visual_pane::shows(p, dir)) ||
                matches!(&p.kind, canvas::Kind::Browser { source: Some(source), .. } if *source == path))).map(|p| p.id.clone());
        // A visual's live page keeps its key across versions: a pane switched to another one reloads it.
        let mut reload = None;
        let (id, kind_name, parsed) = if let Some(pane) = reuse.and_then(|id| doc.panes.iter_mut().find(|p| p.id == id)) {
            // A reopened file pane moves to where it was opened.
            let id = pane.id.clone();
            let kind_name = pane.kind_name().to_owned();
            if let canvas::Kind::File { role: current, .. } = &mut pane.kind && role == canvas::FileRole::Plan {
                *current = role;
            }
            // Reopening a visual shows the version asked for in the pane it already has.
            if visual_dir.is_some() && pane.path() != Some(path.as_str()) {
                pane.kind = kind.clone();
                reload = pane.url().map(str::to_owned);
            }
            // A pane that changes space leaves its wires behind: wires join one space only.
            if pane.space != space {
                pane.space = space;
                doc.wires.retain(|w| w.a != id && w.b != id);
            }
            (id, kind_name, None)
        } else {
            let parsed = if let canvas::Kind::Pdf { path, .. } = &kind {
                pdf::parse_pdf(path).ok()
            } else {
                None
            };
            let natural = parsed.as_ref().and_then(|(_, doc)| pdf::natural_size(doc)).or(natural);
            let size = canophy::open_size(&canophy::traits(&kind), natural, &self.canvas_state.viewport);
            let id = doc.next_file_id();
            let z = doc.panes.iter().map(|p| p.z).max().unwrap_or(0) + 1;
            let pane = canvas::Pane { id: id.clone(), kind, rect: canophy::WorldRect::at(Default::default(), size), z, space, color: None, pinned: None };
            let kind_name = pane.kind_name().to_owned();
            doc.panes.push(pane);
            (id, kind_name, parsed)
        };
        self.seat_new(&id, spawn);
        if docked { self.canvas_state.doc.dock(&id); }
        if kind_name == "file" && file_view::is_browser_file(&path)
            && self.canvas_state.file_mode(&FileHost::Card { pane: id.clone() }, &path) == FileMode::Preview
        {
            if let Err(error) = self.set_file_mode(&path, FileMode::Preview, Some(&id), window, cx) {
                self.canvas_state.modes.insert((FileHost::Card { pane: id.clone() }, path.clone()), FileMode::Source);
                self.command_error("file.mode", &error, window, cx);
            }
        }
        self.load_previews(parsed.map(|pdf| (id.as_str(), pdf)), window, cx);
        if let Some(url) = reload && let Err(error) = self.load_browser(&id, &url, false, window, cx) {
            self.command_error("Visual not redrawn", &error, window, cx);
        }
        self.solve_layout(Some(&id), None, cx);
        self.canvas_changed(cx);
        cx.notify();
        let kind_name = self.canvas_state.doc.panes.iter().find(|pane| pane.id == id).map_or(kind_name, |pane| pane.kind_name().into());
        Ok((id, path, kind_name))
    }
    /// Adds a mod pane at `point` without arranging the canvas around it (the caller decides:
    /// a docked one never shows there); its mod copy receives the pane id.
    fn add_app_pane(&mut self, kind: canvas::Kind, point: canophy::Point, space: Option<String>, cx: &mut Context<Self>) -> String {
        let doc = &mut self.canvas_state.doc;
        let id = doc.next_file_id();
        let z = doc.panes.iter().map(|p| p.z).max().unwrap_or(0) + 1;
        let rect = canophy::WorldRect::at(point.into(), canophy::traits(&kind).default);
        doc.panes.push(canvas::Pane { id: id.clone(), kind, rect, z, space, color: None, pinned: None });
        self.canvas_changed(cx);
        cx.notify();
        id
    }

    fn load_previews(&mut self, parsed: Option<(&str, pdf::ParsedPdf)>, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_file_watches(window, cx);
        self.sync_browsers(cx);
        self.sync_pdf_views(parsed, window, cx);
        self.sync_image_sizes(window, cx);
        self.sync_visual_stills(None, window, cx);
        let plan_paths: HashSet<_> = self.canvas_state.doc.panel.tabs.iter().filter_map(|tab| match tab {
            canvas::PanelTab::File { path, role: canvas::FileRole::Plan, .. } => Some(path.clone()),
            canvas::PanelTab::File { .. } | canvas::PanelTab::Pane(_) => None,
        }).chain(self.canvas_state.doc.panes.iter().filter_map(|pane| match &pane.kind {
            canvas::Kind::File { path, role: canvas::FileRole::Plan } => Some(path.clone()),
            canvas::Kind::File { .. } | canvas::Kind::Terminal { .. }
            | canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Mod { .. }
            | canvas::Kind::Browser { .. } | canvas::Kind::Sim { .. } | canvas::Kind::Visual { .. } => None,
        })).collect();
        let mut shown: Vec<(FileHost, String)> = self.canvas_state.doc.panes.iter()
            .filter_map(|p| p.file().map(|path| (FileHost::Card { pane: p.id.clone() }, path.to_owned()))).collect();
        // Every open file tab keeps its view, so switching tabs keeps each one's scroll.
        shown.extend(self.canvas_state.doc.panel.tabs.iter().filter_map(|tab| match tab {
            canvas::PanelTab::File { path, .. } => Some((FileHost::Panel, path.clone())),
            canvas::PanelTab::Pane(_) => None,
        }).chain(self.canvas_state.file_path().map(|path| (FileHost::Panel, path.clone()))));
        shown.retain(|(_, path)| match file_kind(Path::new(path)) {
            FileKind::Markdown | FileKind::Jsonl | FileKind::Word => true,
            FileKind::Html => !file_view::is_browser_file(path),
            FileKind::Pdf | FileKind::Image | FileKind::Svg | FileKind::Text => false,
        });
        self.canvas_state.previews.retain(|path, preview| {
            preview.views.retain(|host, _| shown.iter().any(|(h, p)| h == host && p == path));
            !preview.views.is_empty()
        });
        self.canvas_state.outlines.get_mut().retain(|slot, _| shown.iter().any(|(h, p)| h.slot(p) == *slot));
        self.canvas_state.plan_texts.retain(|path, _| plan_paths.contains(path));
        for (host, path) in shown {
            if plan_paths.contains(&path) && !self.canvas_state.plan_texts.contains_key(&path)
                && let Ok(current) = preview_source(&path)
            {
                self.canvas_state.plan_texts.insert(path.clone(), viewer::PlanText::new(current));
            }
            if self.canvas_state.previews.get(&path).is_some_and(|p| p.views.contains_key(&host)) { continue; }
            let is_plan = plan_paths.contains(&path);
            let text = preview_source(&path).unwrap_or_default();
            let view = cx.new(|cx| if file_kind(Path::new(&path)) == FileKind::Html {
                gpui_base::TextViewState::html(&text, cx)
            } else {
                gpui_base::TextViewState::markdown(&text, cx)
            });
            let target = if is_plan {
                crate::comments::Target::Plan(Path::new(&path).to_owned())
            } else {
                crate::comments::Target::File(Path::new(&path).to_owned())
            };
            if is_plan && let Err(error) = self.load_comment_set(target.clone(), window, cx) {
                self.command_error("Load plan comments", &error, window, cx);
            }
            self.paint_preview(&target, &view, cx);
            // Highlights need the parsed text, which may land after this first refresh.
            let mut revision = view.read(cx).rendered_text().revision();
            cx.observe(&view, move |this, view, cx| {
                let committed = view.read(cx).rendered_text().revision();
                if revision != committed {
                    revision = committed;
                    this.paint_preview(&target, &view, cx);
                    cx.notify();
                }
            }).detach();
            self.canvas_state.previews.entry(path).or_insert_with(|| Preview { views: HashMap::new() })
                .views.insert(host, view);
        }
    }

    /// One native subscription per open path, including inactive dock tabs.
    fn sync_file_watches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        let paths: HashSet<_> = state.doc.panes.iter().filter_map(|pane| match &pane.kind {
            canvas::Kind::Browser { source, .. } => source.as_deref(),
            canvas::Kind::File { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Image { .. } | canvas::Kind::Visual { .. } => pane.path(),
            canvas::Kind::Terminal { .. } | canvas::Kind::Mod { .. } | canvas::Kind::Sim { .. } => None,
        }).chain(state.doc.panel.tabs.iter().filter_map(|tab| tab.file().map(String::as_str)))
            .chain(state.file_path().map(String::as_str)).map(str::to_owned).collect();
        // Nothing follows these files now, so what was decoded from them may go stale: forget it.
        let unwatched: Vec<String> = state.file_watches.keys().filter(|path| !paths.contains(*path)).cloned().collect();
        for path in &unwatched {
            state.image_sizes.remove(path);
            super::invalidate_image(&gpui::Resource::Path(Path::new(path).into()), window, cx);
        }
        state.file_watches.retain(|path, _| paths.contains(path));
        state.file_watch_failed.retain(|path| paths.contains(path));
        state.file_images.retain(|path, image| {
            if paths.contains(path) { return true; }
            cx.drop_image(image.clone(), Some(window));
            false
        });
        for path in paths {
            if self.canvas_state.file_watches.contains_key(&path) || self.canvas_state.file_watch_failed.contains(&path) { continue; }
            let watch = crate::files::watch_file(Path::new(&path), None);
            let watch = match watch {
                Ok(watch) => watch,
                Err(error) => {
                    // Without a watch the preview would silently stop following the file.
                    self.canvas_state.file_watch_failed.insert(path.clone());
                    self.toast(Toast {
                        title: "Can't follow changes to this file".into(), body: Some(error), level: Level::Error,
                        action: Some(("file.reveal".into(), json!({"path": path}))),
                    }, window, cx);
                    continue;
                }
            };
            let key = path.clone();
            let svg = cx.svg_renderer();
            let task = cx.spawn_in(window, async move |this, cx| {
                // One read at a time: events during a read fill the one-slot channel,
                // so a busy writer costs one follow-up read, not one per write.
                while watch.changed().await.is_ok() {
                    // Coalesce the truncate/write/rename burst, with no clock while idle.
                    cx.background_executor().timer(Duration::from_millis(35)).await;
                    watch.coalesce();
                    let read = path.clone();
                    let kind = file_kind(Path::new(&path));
                    let visual = crate::visual::Visual::parse(Path::new(&path)).is_some();
                    let Some(target) = this.update_in(cx, |this, _, _| {
                        // The last good render stays; a note says so only if the redraw is slow.
                        if visual { this.canvas_state.visual_redraw.insert(path.clone(), visual_pane::Redraw::Pending); }
                        let state = &this.canvas_state;
                        let plan = state.doc.panel.tabs.iter().any(|tab| matches!(tab,
                            canvas::PanelTab::File { path: open, role: canvas::FileRole::Plan, .. } if open == &path))
                            || state.doc.panes.iter().any(|pane| matches!(&pane.kind,
                            canvas::Kind::File { path: open, role: canvas::FileRole::Plan } if open == &path));
                        let file = Path::new(&path).to_owned();
                        if plan { Some(crate::comments::Target::Plan(file)) }
                        else {
                            let target = crate::comments::Target::File(file);
                            state.comment_sets.contains_key(&target).then_some(target)
                        }
                    }).ok() else { break };
                    if visual {
                        // Only a redraw slower than a glance shows its note: a timer only while it is pending.
                        let (weak, shown) = (this.clone(), path.clone());
                        cx.spawn(async move |cx| {
                            cx.background_executor().timer(Duration::from_millis(150)).await;
                            let _ = weak.update(cx, |this, cx| {
                                if this.canvas_state.visual_redraw.get(&shown) == Some(&visual_pane::Redraw::Pending) { cx.notify(); }
                            });
                        }).detach();
                    }
                    let comment_target = target.clone();
                    let svg = svg.clone();
                    let loaded = cx.background_executor().spawn(async move {
                        let updated = match kind {
                            FileKind::Pdf => pdf::parse_pdf(&read).ok().map(FileReload::Pdf),
                            FileKind::Image | FileKind::Svg => image_pane::decode_preview(Path::new(&read), kind, svg).ok().map(FileReload::Image),
                            FileKind::Word | FileKind::Html | FileKind::Markdown | FileKind::Jsonl | FileKind::Text =>
                                preview_source(&read).ok().map(FileReload::Text),
                        }?;
                        let comments = comment_target.map(|target| crate::comments::Store::app_home().load(target, None));
                        Some((updated, comments))
                    }).await;
                    let Some((updated, comments)) = loaded else {
                        if visual {
                            let why = crate::visual::check(Path::new(&path)).err().unwrap_or_else(|| "it did not draw".into());
                            let _ = this.update(cx, |this, cx| {
                                this.canvas_state.visual_redraw.insert(path.clone(), visual_pane::Redraw::Kept(why));
                                cx.notify();
                            });
                        }
                        continue;
                    };
                    if this
                        .update_in(cx, |this, window, cx| {
                            let is_plan = matches!(target, Some(crate::comments::Target::Plan(_)));
                            let target = crate::comments::Target::Plan(Path::new(&path).to_owned());
                            if is_plan {
                                let (plan_changed, revision) = match comments.expect("plan comments are always read") {
                                    Ok(load) => (load.plan_changed, Some(load.set.revision)),
                                    Err(error) => {
                                        this.toast(Toast {
                                            title: "Plan comments could not be checked".into(), body: Some(error.to_string()), level: Level::Error,
                                            action: Some(("preview.open".into(), json!({"path":path}))),
                                        }, window, cx);
                                        (false, None)
                                    }
                                };
                                let stale = this.canvas_state.comment_sets.get(&target)
                                    .is_some_and(|set| revision.as_ref() != Some(&set.revision));
                                if stale {
                                    for view in this.canvas_state.previews.get(&path).into_iter().flat_map(|p| p.views.values()) {
                                        view.update(cx, |view, cx| view.clear_range_highlights(cx));
                                    }
                                    this.canvas_state.comment_sending.remove(&target);
                                    this.forget_comment_set(&target, cx);
                                    this.publish_comment_sets(cx);
                                }
                                if plan_changed {
                                    this.toast(Toast {
                                        title: "Comments cleared: the plan changed".into(), body: None, level: Level::Info,
                                        action: Some(("preview.open".into(), json!({"path":path}))),
                                    }, window, cx);
                                }
                            } else {
                                let target = crate::comments::Target::File(Path::new(&path).to_owned());
                                // None when the set was opened after the background read; the next reload picks it up.
                                if this.canvas_state.comment_sets.contains_key(&target) && let Some(comments) = comments {
                                    match comments {
                                        Ok(load) => {
                                            let retained: HashSet<_> = load.set.comments.iter().map(|comment| comment.id.clone()).collect();
                                            let removed: Vec<_> = this.canvas_state.comment_sets.get(&target).into_iter()
                                                .flat_map(|set| set.comments.iter()).filter(|comment| !retained.contains(&comment.id))
                                                .map(|comment| comment.id.clone()).collect();
                                            for id in removed {
                                                this.canvas_state.comment_inputs.remove(&id);
                                                this.canvas_state.comment_enters.remove(&id);
                                            }
                                            for comment in &load.set.comments {
                                                this.ensure_comment_input(target.clone(), comment.id.clone(), &comment.text, window, cx);
                                            }
                                            this.canvas_state.comment_sets.insert(target, load.set);
                                            this.publish_comment_sets(cx);
                                        }
                                        Err(error) => this.toast(Toast {
                                            title: "File comments could not be updated".into(), body: Some(error.to_string()), level: Level::Error,
                                            action: Some(("preview.open".into(), json!({"path":path}))),
                                        }, window, cx),
                                    }
                                }
                            }
                            let text = match &updated {
                                FileReload::Text(text) if is_plan => Some(text.clone()),
                                FileReload::Text(_) | FileReload::Pdf(_) | FileReload::Image(_) => None,
                            };
                            this.apply_file_reload(&path, updated, window, cx);
                            if let Some(text) = text { this.plan_reloaded(&path, &text, window, cx); }
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
            self.canvas_state.file_watches.insert(key, task);
        }
    }

    fn apply_file_reload(&mut self, path: &str, updated: FileReload, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.canvas_state;
        match updated {
            FileReload::Pdf((bytes, doc)) => {
                for pane in state.doc.panes.iter().filter(|pane| pane.path() == Some(path)) {
                    if let Some(view) = state.pdfs.get(&pane.id) {
                        view.update(cx, |view, cx| view.replace_parsed(bytes.clone(), doc.clone(), cx));
                    }
                }
            }
            FileReload::Image(image) => {
                // The new drawing decoded: it replaces the last good one.
                state.visual_redraw.remove(path);
                // A redrawn SVG visual may have a new size; the decoded picture's is scaled.
                if file_kind(Path::new(path)) == FileKind::Svg && crate::visual::Visual::parse(Path::new(path)).is_some()
                    && let Ok(size) = std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| crate::visual::svg_size(&b))
                {
                    state.image_sizes.insert(path.to_owned(), size);
                }
                if file_kind(Path::new(path)) == FileKind::Image {
                    let dimensions = image.size(0);
                    state.image_sizes.insert(path.to_owned(), (dimensions.width.into(), dimensions.height.into()));
                    state.image_errors.remove(path);
                }
                if let Some(old) = state.file_images.insert(path.to_owned(), image) {
                    cx.drop_image(old, Some(window));
                }
                super::invalidate_image(&gpui::Resource::Path(Path::new(path).into()), window, cx);
            }
            FileReload::Text(text) => {
                for view in state.previews.get(path).into_iter().flat_map(|p| p.views.values()) {
                    view.update(cx, |view, cx| view.set_text(&text, cx));
                }
                if file_view::is_browser_file(path) {
                    self.reload_html_previews(path);
                    if crate::visual::Visual::parse(Path::new(path)).is_some() { self.sync_visual_stills(Some(path), window, cx); }
                }
            }
        }
        // SVG and images arrive as pictures, HTML as text: each new drawing is one version.
        if self.person.visuals_version_on == settings::VisualVersionOn::Save
            && crate::visual::Visual::parse(Path::new(path)).is_some_and(|v| v.at == crate::visual::Version::Working)
        {
            self.snapshot_visuals(vec![Path::new(path).to_owned()], window, cx);
        }
        mods::send_command("files", &json!({"name":"preview_changed","args":{"path":path}}).to_string());
    }

    /// The picture drawn for `path`: an HTML visual's still, else the last decode of the file.
    fn file_image(&self, path: &str) -> gpui::ImageSource {
        let state = &self.canvas_state;
        state.visual_stills.get(path).or_else(|| state.file_images.get(path)).cloned().map_or_else(|| Path::new(path).into(), Into::into)
    }

    pub(super) fn close_pop_outs(&mut self, cx: &mut Context<Self>) {
        for (_, handle) in self.canvas_state.popped.drain() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    pub(super) fn pop_canvas(
        &mut self,
        addr: String,
        bring_back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(handle) = self.canvas_state.popped.get(&addr).copied() {
            if bring_back {
                self.canvas_state.popped.remove(&addr);
                let _ = handle.update(cx, |_, window, _| window.remove_window());
                self.sync(window, cx);
                cx.notify();
            } else {
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            }
            return;
        }
        if bring_back || !self.live.contains_key(&addr) {
            return;
        }
        let core = self.core.clone();
        let title = self.live[&addr]["title"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(&addr)
            .to_owned();
        let owner = window.window_handle().downcast::<AppWindow>().unwrap();
        let closed_addr = addr.clone();
        let terminal_addr = addr.clone();
        let options = WindowOptions {
            app_id: cfg!(target_os = "linux").then(crate::desktop_app_id),
            ..Default::default()
        };
        let result = cx.open_window(options, move |window, cx| {
            window.set_window_title(&title);
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            window.observe_button_layout_changed(|window, _| window.refresh()).detach();
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            let frame = (title.into(), owner, closed_addr.clone());
            window.on_window_should_close(cx, move |_, cx| {
                return_popped_pane(owner, &closed_addr, cx);
                true
            });
            cx.new(|cx| {
                let terminal = cx.new(|cx| {
                    let mut terminal = TerminalView::attach(core, terminal_addr, (120, 40), cx);
                    terminal.standalone = true;
                    terminal
                });
                terminal.read(cx).focus_handle().clone().focus(window, cx);
                cx.on_release(|this: &mut PopOut, cx| this.terminal.read(cx).detach())
                    .detach();
                PopOut {
                    terminal,
                    _sub: None,
                    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                    frame,
                }
            })
        });
        match result {
            Ok(handle) => {
                let terminal = handle.read(cx).unwrap().terminal.clone();
                let block = self
                    .model
                    .pane_of(&addr)
                    .unwrap_or_else(|| "canvas-panel".into());
                let sub = self.setup_term(&terminal, &block, &addr, window, cx);
                let _ = handle.update(cx, |pop, _, _| pop._sub = Some(sub));
                self.canvas_state.popped.insert(addr.clone(), handle);
                self.sync(window, cx);
                cx.notify();
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// The standard pane size (world px, header and frame included): the `terminal_size` grid.
    /// New panes open at it and `canvas.equalize` returns panes to it.
    pub(super) fn default_pane_size(&self, window: &Window) -> canophy::Point {
        let body = crate::terminal::size_of_grid(self.person.terminal_size[0], self.person.terminal_size[1], window);
        // The 2 px is the frame around the body.
        [f32::from(body.width) + 2., f32::from(body.height) + canophy::layout::terminal_header().0 + 2.]
    }

    /// The grid a new terminal pane gets: its tile when it splits one in tile view, else the
    /// default pane. The shell starts at this size, so nothing it prints is rewrapped.
    fn new_pane_grid(&self, split: Option<(&str, canophy::Direction)>, window: &Window) -> (u16, u16) {
        let [w, h] = self.default_pane_size(window);
        let mut pane = [w, h];
        if let (Some((source, direction)), Some(tile)) = (split, self.canvas_state.tile.as_ref())
            && let Some(mut tree) = tile.tree.clone()
            && tree.split(source, "\0new".into(), direction, self.person.tile_split_ratio)
            && let Some((_, rect)) = tree.rects(tile.area, self.person.tile_gap).into_iter().find(|(id, _)| id == "\0new")
        {
            pane = [rect[2], rect[3]];
        }
        // The inverse of `default_pane_size`: minus the header and the 2 px frame.
        let body = gpui::size(px((pane[0] - 2.).max(1.)), px((pane[1] - canophy::layout::terminal_header().0 - 2.).max(1.)));
        crate::terminal::grid_size(body, crate::terminal::cell_size(window))
    }

    /// `canvas.expand {terminal?}` (and `pane.zoom` off the grid): brings the named terminal,
    /// else the one selected last, up and enters it. A popped-out one comes back first. An
    /// agent's call moves nothing.
    pub(super) fn expand_canvas_cell(&mut self, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(addr) = a["terminal"].as_str().map(str::to_owned).or_else(|| self.canvas_state.selected.last().cloned()) else {
            return self.fail("select a terminal pane first");
        };
        if !self.canvas_state.doc.panes.iter().any(|c| c.terminal().is_some() && c.id == addr) {
            return self.fail("no such terminal pane");
        }
        if self.canvas_state.popped.contains_key(&addr) {
            return self.pop_canvas(addr, true, window, cx);
        }
        if !person { return; }
        self.uncover_orchestrator(window, cx);
        self.show_canvas(window, cx);
        self.focus_agent(&addr);
        self.enter_canvas_agent(addr, window, cx);
    }

    /// Call before each step of a pan or zoom gesture (wheel, pinch, drag): panes stay laid out
    /// under the camera before its first step and move as one picture (law 8), so idle
    /// terminals replay their cached drawing. It rests once still for `GESTURE_REST`.
    fn camera_gesture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let since = std::time::Instant::now();
        let state = &mut self.canvas_state;
        state.motion.camera = state.motion.camera.gesture(state.doc.camera, since);
        state.gesture_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(canophy::motion::GESTURE_REST).await;
            let _ = this.update(cx, |this, cx| {
                if matches!(this.canvas_state.motion.camera, canophy::Motion::Gesture { since: s, .. } if s == since) { this.rest_camera(cx); }
            });
        }));
    }

    /// Ends a pan or zoom gesture: panes are laid out crisp under the live camera again, grids
    /// and pages refit, and mods see the panes once (a pinned pane's world rect followed the camera).
    fn rest_camera(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.canvas_state.motion.camera, canophy::Motion::Gesture { .. }) { return; }
        self.canvas_state.motion.camera = canophy::Motion::Rested;
        self.canvas_changed(cx);
        cx.notify();
    }

    /// Whether nothing moves the camera, so stills and grids may refit to the zoom.
    pub(super) fn camera_rested(&self) -> bool {
        self.canvas_state.motion.camera.settled(std::time::Instant::now())
    }

    /// One wheel or trackpad event on the canvas: Cmd (Ctrl) zooms at the pointer, else it pans.
    fn canvas_wheel(&mut self, e: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(window, cx);
        let zoom = wheel_zooms(e.modifiers);
        let delta = e.delta.pixel_delta(px(20.));
        let factor = if zoom { canvas::zoom_factor(f32::from(delta.y) * 0.005) } else { 1. };
        if !self.pull_out_of_grid(factor, window, cx) {
            if gesture_ended(e.touch_phase) && let Some(tile) = &mut self.canvas_state.tile { tile.pull = 1.; }
            self.canvas_state.wheel_zoom = None;
            return cx.stop_propagation();
        }
        if zoom && delta.y != px(0.) {
            let anchor = self.wire_local(e.position);
            self.zoom_gesture(f32::from(delta.y) * 0.005, anchor, window, cx);
            self.canvas_state.wheel_zoom = Some(WheelZoom { anchor, timeout: None });
        } else if !zoom && delta != point(px(0.), px(0.)) {
            self.camera_gesture(window, cx);
            self.canvas_state.motion.velocity = [0.; 2];
            self.canvas_state.step(canophy::Intent::Pan([delta.x.into(), delta.y.into()]));
            self.canvas_state.wheel_pan_at = Some(std::time::Instant::now());
            self.camera_changed(cx);
            cx.notify();
        }
        if gesture_ended(e.touch_phase) {
            self.canvas_state.wheel_pan_at = None;
            self.settle_wheel_zoom(window, cx);
        } else if let Some(gesture) = &mut self.canvas_state.wheel_zoom
            && (!cfg!(target_os = "macos") || !e.delta.precise())
        {
            // X11 and discrete wheels have no gesture-end event.
            gesture.timeout = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(WHEEL_GESTURE).await;
                let _ = this.update_in(cx, |this, window, cx| this.settle_wheel_zoom(window, cx));
            }));
        }
        cx.stop_propagation();
    }

    fn settle_wheel_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(gesture) = self.canvas_state.wheel_zoom.take() {
            self.settle_zoom(gesture.anchor, window, cx);
        }
    }

    /// Pinch uses the same pointer-anchored zoom as a modified wheel on every platform.
    fn canvas_pinch(&mut self, e: &PinchEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(window, cx);
        self.canvas_state.wheel_zoom = None;
        if !self.pull_out_of_grid(canvas::zoom_factor(e.delta), window, cx) {
            if gesture_ended(e.phase) && let Some(tile) = &mut self.canvas_state.tile { tile.pull = 1.; }
            return cx.stop_propagation();
        }
        let anchor = self.wire_local(e.position);
        if e.delta != 0. {
            self.zoom_gesture(e.delta, anchor, window, cx);
        }
        if gesture_ended(e.phase) {
            self.settle_zoom(anchor, window, cx);
        }
        cx.stop_propagation();
    }

    fn zoom_gesture(&mut self, delta: f32, anchor: canophy::Point, window: &mut Window, cx: &mut Context<Self>) {
        // Ends an ease or momentum; a gesture already moving keeps its raster.
        self.camera_gesture(window, cx);
        self.canvas_state.motion.velocity = [0.; 2];
        // First: the zoom's limits come from the panes' own sizes, not a fitted one's.
        self.canvas_state.unfit();
        let zoom = self.canvas_state.doc.camera.zoom() * canvas::zoom_factor(delta);
        let range = self.gesture_range(window, cx);
        self.canvas_state.step(canophy::Intent::ZoomAt { zoom, anchor, range });
        self.camera_changed(cx);
        cx.notify();
    }

    /// The view of the terminal pane last selected, for the keyboard to return to.
    pub(super) fn focused_cell(&self) -> Option<&Term> {
        let addr = self.canvas_state.selected.last()?;
        // A terminal in a tab takes the keyboard only while its tab shows.
        if self.canvas_state.doc.docked(addr) && self.canvas_state.active_panel_pane() != Some(addr) { return None; }
        self.terms.get(&cell_slot(addr))
    }

    /// Swaps a name for an input; Enter or blur dispatches `space.rename` / `tab.rename`.
    pub(super) fn rename_canvas(&mut self, target: Rename, window: &mut Window, cx: &mut Context<Self>) {
        let value = match &target {
            Rename::Space(id) => self.model.space(id).map(|s| s.name.clone()),
            Rename::Tab(id) => self.model.tab(id).map(|t| t.name.clone()),
            Rename::File(path) => Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned()),
        };
        let Some(value) = value else { return };
        let input = cx.new(|cx| {
            let mut input = gpui_base::input::InputState::new(window, cx);
            input.set_value(value, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
            input
        });
        let sub = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
            if matches!(event, gpui_base::input::InputEvent::PressEnter { .. } | gpui_base::input::InputEvent::Blur) {
                if let Some((target, _, _)) = this.canvas_state.rename.take() {
                    let name = input.read(cx).value().to_string();
                    let (command, id) = match target {
                        Rename::Space(id) => ("space.rename", id),
                        Rename::Tab(id) => ("tab.rename", id),
                        Rename::File(path) => return this.rename_panel_file(path, name, window, cx),
                    };
                    this.dispatch(command, &json!({"id":id,"name":name}), true, window, cx);
                    cx.notify();
                }
            }
        });
        self.canvas_state.rename = Some((target, input, sub));
        cx.notify();
    }
    /// A paste on the file column: opens a file copied in Finder (or a file
    /// manager), or a path copied as text, absolute or relative to the panel's folder.
    pub(super) fn paste_open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let item = cx.read_from_clipboard();
        let path = item.as_ref().and_then(crate::terminal::copied_files).and_then(|paths| paths.into_iter().next())
            .or_else(|| {
                let text = item.as_ref()?.text()?;
                let text = text.trim().trim_matches(['"', '\'']);
                let text = text.strip_prefix("file://").unwrap_or(text);
                let path = match text.strip_prefix("~/") { Some(rest) => Path::new(&home()).join(rest), None => Path::new(text).to_owned() };
                Some(if path.is_absolute() { path } else { Path::new(&self.panel_space()?.folder).join(path) })
            });
        match path.filter(|path| path.is_file()) {
            Some(path) => self.open_preview(json!({"path":path}), true, window, cx),
            None => self.command_error("Paste", "Copy a file, or the path of one, to open it here", window, cx),
        }
    }

    /// Whether a file's name can be edited in place: a local file Canopy may write.
    pub(super) fn file_renamable(&self, path: &str) -> bool {
        file_view::file_access(Path::new(path)) == file_view::FileAccess::Editable
            && self.panel_space().is_none_or(|space| space.machine.is_none())
    }

    /// The folders above a file, as the header's `a / b /` prefix: relative to the space's folder, else home.
    pub(super) fn parent_crumb(&self, path: &str) -> String {
        let root = self.panel_space().map(|s| s.folder.clone());
        let crumb = canvas::breadcrumb(path, root.as_deref().filter(|r| Path::new(path).starts_with(r)).or(Some(&home())));
        crumb.rsplit_once(" / ").map_or(String::new(), |(parent, _)| format!("{parent} /"))
    }

    /// A file's name as a ghost field: a hover tint, a border once clicked, then an input that
    /// renames the file on disk (`rename_panel_file`). The file header and the docked PDF and
    /// image header share it.
    pub(super) fn file_name_field(&self, path: String, cx: &mut Context<Self>) -> Stateful<Div> {
        let state = &self.canvas_state;
        let leaf = Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        let editing = state.rename.as_ref().filter(|(target, _, _)| *target == Rename::File(path.clone())).map(|(_, input, _)| input.clone());
        // shortcut: width from the character count at 12 px; measure the text if wide glyphs look cramped.
        let width = (leaf.chars().count() as f32 * 7.2 + 18.).clamp(60., 420.);
        div().id("panel-file-name").flex_none().h(px(24.)).flex().items_center().px(px(6.)).rounded(px(ui::RADIUS_SM))
            .text_size(px(12.)).text_color(c("foreground")).border_1().border_color(gpui::transparent_black())
            .when_some(editing, |d, input| d.w(px(width)).border_color(c("ring")).bg(c("page"))
                .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                    if e.keystroke.key == "escape" { this.canvas_state.rename = None; cx.stop_propagation(); cx.notify(); }
                }))
                .child(gpui_base::Input::new(&input)))
            .when(state.rename.as_ref().is_none_or(|(target, _, _)| *target != Rename::File(path.clone())), |d| d
                .max_w(px(420.)).cursor_text().hover(|d| d.bg(c("hover"))).tooltip(strip_tooltip("Rename".into(), None))
                .on_click(cx.listener(move |this, _, window, cx| this.rename_canvas(Rename::File(path.clone()), window, cx)))
                .child(div().min_w_0().truncate().child(leaf)))
    }

    /// Renames the panel's open file in its folder and moves its tab (or docked pane) to the new name.
    fn rename_panel_file(&mut self, from: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = name.trim().to_owned();
        let from_path = Path::new(&from);
        if from_path.file_name().is_some_and(|leaf| leaf.to_string_lossy() == name) { return cx.notify(); }
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
            return self.command_error("Rename file", "Enter a file name", window, cx);
        }
        if let file_view::FileAccess::ReadOnly(_) = file_view::file_access(from_path) {
            return self.command_error("Rename file", "This file is read-only in Canopy", window, cx);
        }
        if self.canvas_state.dirty.contains_key(&from) {
            return self.command_error("Rename file", "Save or discard your edits first.", window, cx);
        }
        let to = from_path.with_file_name(&name);
        let (old, new) = (from_path.to_owned(), to.clone());
        let work = cx.background_executor().spawn(async move { crate::file_ops::rename(&old, &new) });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Err(error) = result { return this.command_error("Rename file", &error, window, cx); }
                let new = to.to_string_lossy().into_owned();
                let old_tab = this.canvas_state.panel_tabs().find(|tab| tab.pane_id().is_none() && tab.file() == Some(&from)).cloned();
                // A docked PDF or image is a pane, not a file tab: reopen it under the new name.
                let old_pane = this.canvas_state.doc.panes.iter().find(|pane| this.canvas_state.doc.docked(&pane.id)
                    && matches!(&pane.kind, canvas::Kind::Pdf { path, .. } | canvas::Kind::Image { path } if *path == from))
                    .map(|pane| pane.id.clone());
                this.open_preview(json!({"path":new}), true, window, cx);
                if let Some(tab) = old_tab { this.close_panel_tab(&tab, window, cx); }
                if let Some(id) = old_pane { this.close_boxed_panes(&[id], cx); }
                mods::send_command("files", &json!({"name":"file_changed","args":{}}).to_string());
                this.toast(Toast { title: "File renamed".into(), body: Some(name), level: Level::Success,
                    action: Some(("preview.open".into(), json!({"path":new}))) }, window, cx);
            });
        }).detach();
        cx.notify();
    }

    /// Glides the camera to center a pane at the same zoom when it is not wholly in the part of
    /// the canvas no chrome covers.
    pub(super) fn reveal_pane(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.glide_to(id, self.canvas_state.doc.camera.zoom(), window, cx);
    }

    /// Eases the camera to 100% with pane `id` centered in view: the `Open` law for a pane the
    /// person opened, and a sim's actual size. Panes agents open never move the camera, so
    /// callers check who asked. A pinned or docked pane, or one in another place, is already
    /// where the person sees it.
    pub(super) fn show_full_size(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // What was asked for must be seen, not left under the orchestrator or behind a tab.
        self.uncover_orchestrator(window, cx);
        if !self.canvas_state.doc.docked(id) { self.show_canvas(window, cx); }
        // A pane the user opens while a grid is open joins it.
        if let Some(tile) = &mut self.canvas_state.tile && !tile.others.contains(id) && !tile.order.iter().any(|k| k == id) {
            tile.order.push(id.to_owned());
            self.tile_canvas(false, window, cx);
        }
        self.glide_to(id, 1., window, cx);
    }

    /// A pane an agent opened leaves the camera where it is (the `Open` law), so when the pane
    /// lands out of view one toast says so, with a jump to it.
    pub(super) fn toast_out_of_view(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane_in_view(id) { return; }
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return };
        let body = format!("{} pane {id}", pane.kind_name());
        // A terminal is entered like an agent you jump to; other panes are selected and revealed.
        let action = if pane.terminal().is_some() { json!({"name":"agent.focus","args":{"terminal":id}}) } else { json!({"name":"pane.focus","args":{"pane":id}}) };
        let spec = json!({"kind":"toast","notification":{"title":"An agent opened a pane out of view","body":body,"action":action}});
        self.open_overlay(mods::new_overlay_id(), spec, window, cx);
    }

    /// Whether the user can see pane `id` without moving anything. True for no such pane.
    pub(super) fn pane_in_view(&self, id: &str) -> bool {
        let (doc, view) = (&self.canvas_state.doc, self.canvas_state.viewport);
        doc.panes.iter().find(|p| p.id == id).is_none_or(|pane| pane.pinned.is_some() || doc.docked(id)
            || doc.shown(pane) && canophy::reveal(doc.camera, pane.rect, view.open, doc.camera.zoom()).is_none())
    }

    /// Eases the camera to show pane `id` at `zoom` (`canophy::reveal`).
    fn glide_to(&mut self, id: &str, zoom: f32, window: &mut Window, cx: &mut Context<Self>) {
        // Law 12: a locked camera stays put; a pane opened or focused while tiled stays where it lands.
        if self.canvas_state.locked() || self.fitted() == Some(id) { return; }
        self.canvas_state.unfit();
        let (doc, view) = (&self.canvas_state.doc, self.canvas_state.viewport);
        let Some(pane) = doc.panes.iter().find(|p| p.id == id && p.pinned.is_none() && doc.shown(p)) else { return };
        let from = doc.camera;
        if let Some(to) = canophy::reveal(from, pane.rect, view.open, zoom) {
            self.canvas_state.motion.camera = canophy::Motion::ease(from, to, view.center(), std::time::Instant::now());
            self.animate_camera(window, cx);
        }
    }

    fn animate_camera(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.motion.camera.target().is_some() {
            self.canvas_state.wheel_zoom = None;
        }
        if self.canvas_state.motion.frame { return; }
        self.canvas_state.motion.frame = true;
        if self.canvas_state.motion.sample.is_some_and(|t| t.elapsed() > Duration::from_millis(80)) && self.canvas_state.motion.camera.target().is_none() {
            self.canvas_state.motion.velocity = [0.; 2];
        }
        let entity = cx.entity().downgrade();
        window.on_next_frame(move |window, cx| {
            let _ = entity.update(cx, |this, cx| {
                let state = &mut this.canvas_state;
                state.motion.frame = false;
                let now = std::time::Instant::now();
                let mut active = false;
                if let Some((camera, going)) = state.motion.camera.frame(now) {
                    state.step(canophy::Intent::Camera(camera));
                    active = going;
                    if !active { state.motion.camera = canophy::Motion::Rested; }
                } else if state.drag.is_none() {
                    let dt = state.motion.sample.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(0.016).min(0.05);
                    state.motion.sample = Some(now);
                    let (v, before) = (state.motion.velocity, state.doc.camera);
                    state.step(canophy::Intent::Pan([v[0]*dt, v[1]*dt]));
                    let v = &mut state.motion.velocity;
                    let decay = canvas::friction(dt);
                    v[0] *= decay; v[1] *= decay;
                    active = v[0].abs().max(v[1].abs()) > 5.;
                    if !active { *v = [0.; 2]; }
                    // Momentum carries the drag's gesture on, so panes move as one picture until
                    // it stops; the save below also shows mods the panes.
                    state.motion.camera = if active { state.motion.camera.gesture(before, now) } else { canophy::Motion::Rested };
                }
                if active { this.animate_camera(window, cx); }
                else { this.canvas_changed(cx); }
                cx.notify();
            });
        });
        // Not window.request_animation_frame(): that is paint-only and this runs from events.
        cx.notify();
    }
    fn settle_zoom(&mut self, anchor: canophy::Point, window: &mut Window, cx: &mut Context<Self>) {
        // The gesture ended: draw crisp now rather than after `GESTURE_REST`.
        self.rest_camera(cx);
        let range = self.zoom_range(window, cx);
        let from = self.canvas_state.doc.camera;
        let zoom = from.zoom().clamp(range[0], range[1]);
        if zoom == from.zoom() { return; }
        let mut to = from;
        to.zoom_at(zoom, anchor);
        self.canvas_state.motion.camera = canophy::Motion::ease(from, to, anchor, std::time::Instant::now());
        self.animate_camera(window, cx);
    }
    /// Starts a terminal (or asks for a space) at `args["point"]`. A terminal the person
    /// starts eases the camera to it at 100% (the `Open` law); `person` is false for agents and
    /// scripts, which never move the camera.
    pub(super) fn create_canvas(
        &mut self,
        args: Value,
        person: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.create_canvas_at(args, None, person, window, cx);
    }

    fn create_canvas_at(
        &mut self,
        args: Value,
        split: Option<(&str, canophy::Direction)>,
        person: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // No point (the menu bar, a key): `placement` picks the spot.
        let asked = match args.get("point") {
            None => None,
            Some(v) => match serde_json::from_value::<canophy::Point>(v.clone()) {
                Ok(p) if p.iter().all(|v| v.is_finite()) => Some(p),
                _ => return self.fail("invalid canvas point"),
            },
        };
        let point = asked.unwrap_or_else(|| self.view_center(window));
        if args["kind"] == "space" {
            if args.get("folder").is_none() {
                // Asked again while it is open: never a second dialog or picker.
                if self.overlays.iter().any(|o| o.id == SPACE_DIALOG) { return; }
                let mut folders: Vec<String> = self.model.spaces.iter().rev()
                    .filter(|s| s.machine.is_none() && !s.folder.is_empty()).map(|s| s.folder.clone()).collect();
                folders.extend(self.canvas_state.doc.recent_folders.clone());
                folders.extend(self.model.recent.iter().filter(|r| !r.folder.is_empty()).map(|r| r.folder.clone()));
                let mut unique = std::collections::HashSet::new();
                folders.retain(|f| unique.insert(f.clone()));
                let mut args = args.clone(); args["point"] = json!(point);
                self.open_overlay(SPACE_DIALOG.into(), json!({"mod":"space-new", "kind":"dialog", "width":440, "props":{"args":args,"folders":folders}}), window, cx);
                return;
            }
            let folder = args["folder"].as_str().unwrap_or_default().trim().to_owned();
            let name = args["name"].as_str().unwrap_or_default().trim();
            let name = if name.is_empty() { std::path::Path::new(&folder).file_name().and_then(|s| s.to_str()).unwrap_or_default() } else { name }.to_owned();
            if name.is_empty() { return self.fail("space needs a name or folder"); }
            if let Err(error) = self.require_document(None) { return self.fail(error); }
            let id = self.model.fresh_id_on("sp", None);
            self.model.spaces.push(model::Space { id: id.clone(), name, folder: folder.clone(), machine: None, tabs: vec![], active: None, rest: Default::default() });
            canvas::remember_folder(&mut self.canvas_state.doc.recent_folders, &folder);
            let color = canvas::new_space_color(&self.canvas_state.doc.spaces, self.person.canvas_random_pane_colors);
            // A new space is a card on Home; you go straight inside it.
            self.canvas_state.doc.spaces.push(canvas::Space { space: id.clone(), rect: [point[0], point[1], canvas::SPACE_CARD[0], canvas::SPACE_CARD[1]], color, frame: true });
            self.go_room(Some(id), window, cx);
            self.flush_documents(false, window, cx);
            cx.notify();
            return;
        }
        if args.get("folder").is_some() { return self.fail("folder is only for kind space"); }
        // No space: the one under the point, so scripted creates land where they are placed.
        let space = Self::owned(&args, "space").or_else(|| self.canvas_state.doc.room.clone())
            .filter(|id| self.model.space(id).is_some());
        let machine = space.as_deref().and_then(|id| self.model.space(id)).and_then(|s| s.machine.as_deref());
        let space_folder = || space.as_deref().and_then(|id| self.model.space(id)).map(|s| s.folder.clone()).unwrap_or_else(home);
        let folder = match (split, self.person.tile_new_pane_cwd) {
            (None, _) => space_folder(),
            (Some(_), settings::SplitCwd::Home) => if machine.is_some() { String::new() } else { home() },
            (Some((source, _)), settings::SplitCwd::Follow) => self.live.get(source).and_then(|rec| {
                rec.pointer("/foreground/cwd").and_then(Value::as_str).or_else(|| rec["cwd"].as_str()).map(str::to_owned)
            }).or_else(|| self.cwds.get(source).cloned()).unwrap_or_else(space_folder),
        };
        if let Err(error) = self.require_document(machine) {
            return self.fail(error);
        }
        let argv = Self::argv(&args);
        // Asked before the new terminal takes the focus or the camera moves.
        let spawn = asked.map(Spawn::At).unwrap_or_else(|| self.user_spawn(person, window));
        let space = space.or_else(|| {
            self.model
                .spaces
                .iter()
                .find(|s| root_space(s))
                .map(|s| s.id.clone())
        });
        self.spawn_size = Some(self.new_pane_grid(split, window));
        let result = if let Some(space) = space {
            self.new_tab(Some(space), "", Some(folder), argv, None, window)
        } else {
            self.new_space("Canvas", Some(folder), None, argv, None, None, window)
        };
        match result {
            Ok(value) => {
                if let Some(addr) = value["terminal"].as_str() {
                    let size = self.default_pane_size(window);
                    let room = cell_space(&self.model, &self.live, addr).filter(|s| !root_space(s)).map(|s| s.id.clone());
                    let point = if self.canvas_state.locked() { point } else {
                        self.canvas_state.spawn_spot(&self.person, &spawn, addr, size, room.as_deref())
                    };
                    self.canvas_state.pending_points.insert(addr.to_owned(), point);
                    if let Some(mut quote) = args["quote"].as_object().cloned() {
                        quote.insert("terminal".into(), json!(addr));
                        self.quote_send(&Value::Object(quote), person, window, cx);
                    }
                    if let Err(error) = self.place_canvas_card(addr, point, size, cx) {
                        self.fail(error);
                    } else if let Some(rect) = self.canvas_state.doc.panes.iter().find(|c| c.id == addr).map(|c| c.rect) {
                        let state = &mut self.canvas_state;
                        state.step(canophy::Intent::Place(vec![(addr.to_owned(), canophy::WorldRect { w: size[0], h: size[1], ..rect })]));
                        if split.is_some() || state.locked() { state.pending_points.remove(addr); }
                        if let Some(tile) = &mut state.tile && let Some((source, direction)) = split {
                            tile.order.push(addr.to_owned());
                            tile.insert(Some(source), addr.to_owned(), direction, self.person.tile_split_ratio);
                        }
                        self.tile_canvas(false, window, cx);
                        self.canvas_changed(cx);
                        if person {
                            if !split.is_some_and(|(source, direction)| self.split_into_grid(source, addr, direction, window, cx)) {
                                self.show_full_size(addr, window, cx);
                                if split.is_some() { self.focus_canvas_pane(addr.to_owned(), window, cx); }
                            }
                        } else { self.toast_out_of_view(addr, window, cx); }
                        if split.is_some() { self.answer(Ok(json!({"pane":addr,"terminal":addr}))); }
                    }
                }
            }
            Err(error) => self.fail(error),
        }
    }

    pub(super) fn canvas_changed(&mut self, cx: &mut Context<Self>) {
        // Closing a cell removes its wires and leaves its grid.
        self.canvas_state.doc.prune_wires();
        self.sync_access();
        self.canvas_state.doc.seat_grids();
        self.save_canvas(true, cx);
    }

    /// After only the camera moved (a pan or zoom event): saves it, but mods see no pane
    /// change, so no event serializes every pane.
    pub(super) fn camera_changed(&mut self, cx: &mut Context<Self>) {
        self.save_canvas(false, cx);
    }

    /// Schedules the debounced canvas save; with `panes`, mods also see the panes.
    fn save_canvas(&mut self, panes: bool, cx: &mut Context<Self>) {
        self.canvas_state.save.dirty = true;
        self.canvas_state.save_task = None;
        self.canvas_state.save.pending = false;
        // Debounced: each change restarts the 500 ms timer. Camera animation saves once from its last frame.
        if self.canvas_state.rest.is_some() || self.canvas_state.layout_motion.is_some() || self.canvas_state.motion.camera.target().is_some() || self.canvas_state.motion.frame { return; }
        // Mods see panes once a move settles, not every drag frame.
        if panes && mods::publish_canvas_panes(serde_json::to_value(&self.canvas_state.doc.panes).unwrap_or_default()) { self.refresh_snapshot_mods(cx); }
        if !self.canvas_state.writable || !self.canvas_state.save.changed() {
            return;
        }
        self.canvas_state.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let Ok((doc, path, tx)) = this.update(cx, |this, _| {
                let (tx, rx) = std::sync::mpsc::channel();
                this.canvas_state.write_result = Some(rx);
                this.canvas_state.save.dirty = false;
                (this.canvas_state.document_to_save(), file("canvas.json"), tx)
            }) else {
                return;
            };
            cx.background_executor()
                .spawn(async move {
                    let _ = tx.send(doc.save(&path));
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.canvas_state.save_task = None;
                this.canvas_state.save.pending = false;
                // Changed while writing: save again. A failed write keeps the canvas dirty and
                // retries after a growing wait (2 s, 10 s, then every 60 s), so a transient
                // error does not leave unsaved data until the next change; a new change
                // saves at once instead. One toast per failure streak.
                let newer = this.canvas_state.save.dirty;
                let failure = match this.canvas_state.write_result.take().map(|rx| rx.recv()) {
                    Some(Ok(Err(e))) => Some(e.to_string()),
                    Some(Err(_)) => Some("the save thread ended".to_owned()),
                    Some(Ok(Ok(()))) | None => None,
                };
                match failure {
                    Some(e) => {
                        let save = &mut this.canvas_state.save;
                        save.failures += 1;
                        save.dirty = true;
                        if save.failures == 1 {
                            this.canvas_state.error = Some(format!("Canvas could not save: {e}"));
                        }
                        let wait = this.canvas_state.save.retry_after();
                        this.canvas_state.save_task = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(wait).await;
                            let _ = this.update(cx, |this, cx| this.canvas_changed(cx));
                        }));
                        cx.notify();
                    }
                    None => this.canvas_state.save.failures = 0,
                }
                if newer {
                    this.canvas_changed(cx);
                }
            });
        }));
    }
    /// The name a terminal pane's header shows, which `canvas.pane_list` reports: a paused
    /// agent's, else `terminal_name`.
    pub(super) fn header_name(&self, pane: &canvas::Pane) -> String {
        self.paused_agent(pane).and_then(|saved| crate::programs::saved_program(&saved.program)["name"].as_str().map(str::to_owned))
            .unwrap_or_else(|| self.terminal_name(&pane.id))
    }
    /// A terminal's shown name (`terminal_label`), with the name its tab was given.
    pub(super) fn terminal_name(&self, addr: &str) -> String {
        let given = self.model.pane_of(addr).and_then(|p| self.model.tab_of(&p)).map(|t| t.name.as_str());
        terminal_label(given, self.live.get(addr).unwrap_or(&Value::Null))
    }
    /// Menus can place a newly created terminal without duplicating membership or geometry rules.
    pub(super) fn place_canvas_card(
        &mut self,
        terminal: &str,
        point: canophy::Point,
        size: canophy::Point,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !point.iter().all(|v| v.is_finite()) {
            return Err("invalid canvas point".into());
        }
        if !self.live.contains_key(terminal) && self.model.pane_of(terminal).is_none() {
            return Err("no running terminal".into());
        }
        self.canvas_state.step(canophy::Intent::Adopt { id: terminal.into(), point, size });
        self.canvas_changed(cx);
        Ok(())
    }
    /// Save the current agent on terminal listings, including the hook's session ID.
    pub(super) fn sync_saved_agents(&mut self, previous: &HashMap<String, Value>, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;
        let mut errors = Vec::new();
        for pane in &mut self.canvas_state.doc.panes {
            let canvas::Kind::Terminal { agent, .. } = &mut pane.kind else { continue };
            let Some(record) = self.live.get(&pane.id).filter(|r| r["state"] == "live") else { continue };
            let current = live_agent_key(record);
            let exited = agent.as_ref().is_some_and(|saved| previous.get(&pane.id).is_some_and(|old| {
                live_agent_key(old) == Some(saved.program.0.as_str())
                    && old["pid"].as_u64().is_some() && old["pid"] == record["pid"]
            }));
            if current.is_none() && !exited { continue; }
            let session = match crate::wire::read_session(&pane.id) {
                Ok(session) => session,
                Err(error) => {
                    if previous.get(&pane.id) != Some(record) {
                        errors.push((pane.id.clone(), error.to_string()));
                    }
                    continue;
                }
            };
            if let Some(key) = current {
                let session = session.filter(|s| s.program.0 == key).map(|s| s.session)
                    .or_else(|| agent.as_ref().filter(|a| a.program.0 == key).and_then(|a| a.session.clone()));
                let saved = canvas::SavedAgent { program: crate::programs::ProgramKey(key.into()), session };
                if agent.as_ref() != Some(&saved) {
                    *agent = Some(saved);
                    changed = true;
                }
            } else if session.is_none() {
                *agent = None;
                changed = true;
            }
        }
        if changed {
            self.canvas_changed(cx);
            cx.notify();
        }
        for (id, error) in errors {
            self.toast(Toast { title: "Could not read the saved session".into(), body: Some(error),
                level: Level::Error, action: Some(("pane.focus".into(), json!({"pane":id}))) }, window, cx);
        }
    }

    /// An agent that just started in a terminal reports through its SessionStart hook. Its first
    /// finished turn is the check: by then SessionStart and UserPromptSubmit have both run, even
    /// after a slow folder-trust prompt. Driven by core listings, so nothing ticks while agents idle.
    /// One started without a flag it needs to be told apart (`codex` without `--no-daemon` runs its
    /// commands in a server its windows share) is known at once.
    pub(super) fn watch_integration(&mut self, previous: &HashMap<String, Value>, window: &mut Window, cx: &mut Context<Self>) {
        let mut unlinked = Vec::new();
        let turn = |record: &Value| record.get("turn").and_then(Value::as_u64).unwrap_or(0);
        if self.person.agents_missing_integration_toast {
            for (addr, record) in &self.live {
                let Some(key) = live_agent_key(record) else { continue };
                if previous.get(addr).and_then(live_agent_key) == Some(key) || self.integration_warned.contains(key)
                    || crate::programs::hooks_expected(key).is_none() { continue; }
                if lacks_run_flag(record, &crate::programs::startable()) {
                    unlinked.push((addr.clone(), key.to_owned()));
                    continue;
                }
                let seen = std::time::SystemTime::now() - INTEGRATION_SLACK;
                self.integration_pending.insert(addr.clone(), (key.to_owned(), turn(record), seen));
            }
        } else {
            self.integration_pending.clear();
        }
        for (addr, key) in unlinked { self.warn_unlinked(&addr, &key, window, cx); }
        let mut done = Vec::new();
        for (addr, (key, start, seen)) in &self.integration_pending {
            match self.live.get(addr) {
                // Gone, or something else runs there now: nothing to say.
                Some(record) if live_agent_key(record) == Some(key.as_str()) => {
                    if turn(record) > *start { done.push((addr.clone(), Some((key.clone(), *seen)))); }
                }
                _ => done.push((addr.clone(), None)),
            }
        }
        for (addr, check) in done {
            self.integration_pending.remove(&addr);
            if let Some((key, seen)) = check { self.check_integration(&addr, &key, seen, window, cx); }
        }
    }

    fn check_integration(&mut self, addr: &str, key: &str, since: std::time::SystemTime, window: &mut Window, cx: &mut Context<Self>) {
        let reported = crate::wire::read_session(addr).ok().flatten().is_some_and(|s| s.program.0 == key)
            && crate::wire::session_written(addr).is_some_and(|written| written >= since);
        if !reported { self.warn_unlinked(addr, key, window, cx); }
    }

    /// Says once per program that an agent has no working Canopy tools, and offers one that does.
    /// The conversation stays where it is: nothing tells for sure which session a terminal runs.
    fn warn_unlinked(&mut self, addr: &str, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hint) = crate::programs::hooks_expected(key) else { return };
        if !self.integration_warned.insert(key.to_owned()) { return; }
        let name = crate::programs::saved_program(&crate::programs::ProgramKey(key.into()))["name"].as_str().unwrap_or(key).to_owned();
        let mut body = format!("Canopy's tools, wiring and plan review will not work in {addr}. Open linked starts a new session beside it; this conversation stays here.");
        if !hint.is_empty() { body = format!("{body} {hint}"); }
        let mut note = json!({"title": format!("{name} is not linked"), "body": body, "level": "warning", "timeout": 20_000,
            "action": {"name": "pane.focus", "args": {"pane": addr}}});
        if let Some(run) = self.live.get(addr).and_then(|record| like_run(record, &crate::programs::startable())) {
            note["actions"] = json!([{"label": "Open linked", "name": "pane.split", "args": {"direction": "right", "pane": addr, "argv": run}}]);
        }
        self.open_overlay(mods::new_overlay_id(), json!({"kind": "toast", "notification": note}), window, cx);
    }

    fn paused_agent<'a>(&self, pane: &'a canvas::Pane) -> Option<&'a canvas::SavedAgent> {
        let canvas::Kind::Terminal { agent: Some(agent), .. } = &pane.kind else { return None };
        (self.live.get(&pane.id).and_then(live_agent_key) != Some(agent.program.0.as_str())).then_some(agent)
    }

    pub(super) fn resume_canvas_agent(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = args["pane"].as_str() else { return self.fail("choose a paused pane") };
        let Some(record) = self.live.get(id).filter(|r| r["state"] == "live") else { return self.fail("no live terminal") };
        let Some(agent) = self.canvas_state.doc.panes.iter().find(|p| p.id == id).and_then(|p| self.paused_agent(p)) else {
            return self.fail("the session is no longer paused");
        };
        if record["program"]["shell"] != true { return self.fail("the terminal is not at a shell"); }
        let Some(argv) = crate::programs::resume_argv(&agent.program, agent.session.as_ref()) else {
            return self.fail("this agent has no resume command");
        };
        if argv.iter().any(|word| word.chars().any(char::is_control)) {
            return self.fail("the resume command contains a control character");
        }
        let shell = record["program"]["name"].as_str().unwrap_or_default();
        let line = if matches!(shell, "pwsh" | "powershell") {
            crate::programs::powershell_line(&argv)
        } else {
            argv.iter().map(|word| crate::programs::shell_quote(word, shell == "fish")).collect::<Vec<_>>().join(" ")
        };
        let slot = cell_slot(id);
        if let Some(term) = self.terms.get(&slot) {
            if !term.view.read(cx).submit_line(&line) { self.fail("the terminal input is unavailable"); }
            return;
        }
        // A popped-out pane has no canvas stream. The core's send command also pastes and submits.
        let id = id.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let target = id.clone();
            let result = cx.background_executor().spawn(async move {
                match crate::wire::hc(&["send", "--", &target, &line], Duration::from_secs(5)) {
                    Ok((0, _, _)) => Ok(()),
                    Ok((_, _, error)) | Err(error) => Err(error),
                }
            }).await;
            if let Err(error) = result {
                let _ = this.update_in(cx, |this, window, cx| this.toast(Toast {
                    title: "Could not resume session".into(), body: Some(error), level: Level::Error,
                    action: Some(("pane.focus".into(), json!({"pane":id}))),
                }, window, cx));
            }
        }).detach();
    }

    pub(super) fn has_canvas(&self) -> bool {
        self.chrome
            .walk()
            .iter()
            .any(|n| matches!(n.kind, Kind::Canvas))
    }

    /// Whether `addr` is a quick command terminal (defaults/mods/quick-commands).
    pub(in crate::window) fn is_quick_command(&self, addr: &str) -> bool {
        self.live.get(addr).is_some_and(|rec| crate::quick_command::quick_command(&rec["labels"]).is_some())
    }

    /// A quick command running headless: no model pane and no pane change in flight.
    /// The canvas neither adopts it nor keeps a card for it.
    fn hidden_command(&self, addr: &str) -> bool {
        self.is_quick_command(addr)
            && self.model.pane_of(addr).is_none()
            && !self.changing_terminals.contains(addr)
    }

    pub(super) fn sync_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_canvas() || !self.listed_once || !core_layout_answered(self.documents.get("")) {
            return;
        }
        self.load_previews(None, window, cx);
        self.load_sims(window, cx);
        let missing: Vec<_> = self
            .live
            .keys()
            .filter(|a| {
                // A killed or ended terminal stays in `live` until the next listing; it is not adopted.
                self.model.pane_of(a).is_none()
                    && !self.changing_terminals.contains(*a)
                    && !self.closing_terminals.contains_key(*a)
                    && !a.contains('/')
                    && !self.hidden_command(a)
            })
            .cloned()
            .collect();
        for addr in missing {
            let parent_space = self.live[&addr]["parent"]
                .as_str()
                .and_then(|p| self.model.pane_of(p))
                .and_then(|p| self.model.space_of(&p))
                .map(|s| s.id.clone());
            let space = parent_space
                .or_else(|| {
                    self.model
                        .spaces
                        .iter()
                        .find(|s| root_space(s))
                        .map(|s| s.id.clone())
                })
                .unwrap_or_else(|| {
                    let id = self.model.fresh_id_on("sp", None);
                    self.model.spaces.push(model::Space {
                        id: id.clone(),
                        name: "Canvas".into(),
                        folder: home(),
                        machine: None,
                        tabs: vec![],
                        active: None,
                        rest: Default::default(),
                    });
                    id
                });
            let active = self.model.active.replace(space);
            let _ = self.keep_terminal(&addr, "tab", window, cx);
            self.model.active = active;
        }
        let ready: Vec<_> = self
            .canvas_state
            .pending_points
            .iter()
            .filter(|(addr, _)| self.live.contains_key(*addr))
            .map(|(a, p)| (a.clone(), *p))
            .collect();
        let default_size = self.default_pane_size(window);
        for (addr, point) in ready {
            self.canvas_state.pending_points.remove(&addr);
            if self.canvas_state.tile.as_ref().is_some_and(|t| t.contains(&addr)) { continue; }
            if let Err(error) = self.place_canvas_card(&addr, point, default_size, cx) {
                self.canvas_state.error = Some(error);
            }
        }
        let gone: Vec<_> = self
            .canvas_state
            .popped
            .keys()
            .filter(|a| !self.live.contains_key(*a))
            .cloned()
            .collect();
        for addr in gone {
            if let Some(handle) = self.canvas_state.popped.remove(&addr) {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        }
        let hidden: std::collections::HashSet<String> = self.live.keys()
            .filter(|a| self.hidden_command(a)).cloned().collect();
        let state = &mut self.canvas_state;
        let mut changed = false;
        let before = state.doc.spaces.len();
        state
            .doc
            .spaces
            .retain(|s| self.model.space(&s.space).is_some());
        changed |= before != state.doc.spaces.len();
        for space in &self.model.spaces {
            if !root_space(space) && !state.doc.spaces.iter().any(|s| s.space == space.id) {
                let rect = canvas::new_space_rect(&state.doc.spaces);
                state.doc.spaces.push(canvas::Space {
                    space: space.id.clone(),
                    rect,
                    color: canvas::new_space_color(&state.doc.spaces, self.person.canvas_random_pane_colors),
                    frame: true,
                });
                changed = true;
            }
        }
        if state.doc.room.as_ref().is_some_and(|id| !state.doc.spaces.iter().any(|s| &s.space == id)) {
            state.untile(settings::TileZoomOut::Ungroup, self.person.tile_restore_dock, self.person.tile_gap);
            state.step(canophy::Intent::Go(None));
            changed = true;
        }
        let before = state.doc.panes.len();
        state.doc.panes.retain(|c| {
            c.terminal().is_none()
                || ((self.live.contains_key(&c.id) || self.born.borrow().contains_key(&c.id))
                    && !hidden.contains(&c.id))
        });
        if before != state.doc.panes.len() {
            changed = true;
            // A tab goes with its terminal.
            let panes = &state.doc.panes;
            state.doc.panel.tabs.retain(|t| t.pane_id().is_none_or(|id| panes.iter().any(|p| p.id.as_str() == id.as_str())));
            let gone = state.file.as_ref().and_then(canvas::PanelTab::pane_id).is_some_and(|id| !panes.iter().any(|p| p.id.as_str() == id.as_str()));
            if gone {
                let next = state.panel_tabs().next_back().cloned();
                state.file = next;
            }
        }
        state.selected.retain(|id|state.doc.panes.iter().any(|c|&c.id==id));
        let mut addresses: Vec<_> = self.live.keys().cloned().collect();
        addresses.sort_by_key(|a| (self.live[a]["created_ms"].as_u64().unwrap_or(0), a.clone()));
        // Helpers an agent spawned; the camera stays put, so each out of view gets a toast.
        let mut helpers = Vec::new();
        // Parents are placed first even when a snapshot arrives out of order.
        for _ in 0..addresses.len().max(1) {
            let mut progress = false;
            for addr in &addresses {
                if state.doc.panes.iter().any(|c| c.terminal() == Some(addr.as_str())) {
                    continue;
                }
                if hidden.contains(addr) {
                    continue;
                }
                let parent = self.live[addr]["parent"].as_str();
                if parent.is_some_and(|p| {
                    p != addr
                        && self.live.contains_key(p)
                        && !state.doc.panes.iter().any(|c| c.terminal() == Some(p))
                }) {
                    continue;
                }
                let space = self.model.spaces.iter().find(|s| {
                    s.tabs.iter().any(|t| {
                        t.root
                            .terminals()
                            .iter()
                            .any(|n| n.terminal() == Some(addr))
                    })
                });
                // Cells land in their own room (None for Home), among that room's cells only.
                // A terminal being kept is not in the model yet: it lands in the space the keep
                // targets, so focusing it right away does not open Home (quick commands' Open).
                let room = match space {
                    Some(s) => (!root_space(s)).then(|| s.id.clone()),
                    None => match self.pending_terminals.get(addr).map(|p| &p.change) {
                        Some(TerminalChange::Keep { space, .. }) => self.model.space(space)
                            .filter(|s| !root_space(s)).map(|s| s.id.clone()),
                        Some(TerminalChange::Park) | None => None,
                    },
                };
                // A helper opens beside its parent, anything else where the person is looking.
                let spawn = parent.filter(|p| *p != addr && state.doc.panes.iter().any(|c| c.terminal() == Some(p)))
                    .map_or(Spawn::User { cursor: None }, |p| Spawn::Beside(p.to_owned(), settings::Side::Right));
                let r = state.spawn_spot(&self.person, &spawn, addr, default_size, room.as_deref());
                state.step(canophy::Intent::Adopt { id: addr.clone(), point: r, size: default_size });
                if parent.is_some_and(|p| p != addr) { helpers.push(addr.clone()); }
                if let Some(card) = state.doc.panes.iter_mut().find(|c| c.terminal() == Some(addr.as_str())) { card.space = room; }
                progress = true;
                changed = true;
            }
            if !progress {
                break;
            }
        }
        // The core says where a cell lives (None: Home); one it does not know yet keeps its last space.
        let members: Vec<_> = self.canvas_state.doc.panes.iter().map(|c| {
            let addr = match &c.kind {
                canvas::Kind::File { .. } | canvas::Kind::Mod { .. } => return None,
                canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Sim { .. } | canvas::Kind::Browser { .. } | canvas::Kind::Visual { .. } => return None,
                canvas::Kind::Terminal { .. } => &c.id,
            };
            cell_space(&self.model, &self.live, addr).map(|s| (!root_space(s)).then(|| s.id.clone()))
        }).collect();
        let state = &mut self.canvas_state;
        for (card, member) in state.doc.panes.iter_mut().zip(members) {
            if let Some(member) = member && card.space != member { card.space = member; changed = true; }
        }
        let spaces = &state.doc.spaces;
        state.doc.cameras.retain(|id, _| id.is_empty() || spaces.iter().any(|s| &s.space == id));
        if changed {
            // Tile view re-tiles below instead.
            if self.canvas_state.rest.is_none() && self.canvas_state.tile.is_none() {
                let members = self.canvas_members();
                let mut groups = std::collections::HashSet::new();
                let pins: Vec<_> = self.canvas_state.doc.panes.iter().zip(members)
                    .filter(|(c,space)|!c.boxed() && groups.insert(space.clone())).map(|(c,_)|c.id.clone()).collect();
                for pin in pins { self.solve_layout(Some(&pin),None,cx); }
            }
            self.canvas_changed(cx);
            // A cell that opened or closed in a tiled place joins or leaves the tiles.
            self.tile_canvas(false, window, cx);
        }
        for id in helpers { self.toast_out_of_view(&id, window, cx); }
    }
    /// Keeps the released programmatic quote action paste-only.
    pub(super) fn quote_send(&mut self, args: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(path), Some(text)) = (args["path"].as_str(), args["text"].as_str()) else {
            return self.fail("quote needs path and text");
        };
        if args["kind"] == "annotation" { return self.fail("Use canvas.pane_comment_send for annotations"); }
        if args["kind"] != "browser" && (!Path::new(path).is_absolute() || text.is_empty()) {
            return self.fail("quote needs an absolute path and non-empty text");
        }
        if args.get("argv").is_some() && args.get("terminal").is_none() {
            let mut create = json!({"argv":args["argv"],"quote":args});
            if let Some(space) = self.canvas_state.active_dock_space() { create["space"] = json!(space); }
            return self.create_canvas(create, person, window, cx);
        }
        let Some(addr) = args["terminal"].as_str() else { return self.fail("quote.send needs terminal or argv"); };
        self.deliver_quote(args, addr, false, window, cx);
        self.answer(Ok(json!({})));
    }

    fn deliver_quote(&mut self, args: &Value, addr: &str, submit: bool, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.live.get(addr).and_then(|record| {
            record.pointer("/foreground/cwd").and_then(Value::as_str).or_else(|| record["cwd"].as_str())
        });
        let delivery = crate::comments::Delivery {
            to: crate::comments::AgentAddr(addr.to_owned()),
            text: format_quote(args, cwd),
            images: Vec::new(),
            comment_ids: Vec::new(),
            subject: "quote",
            submit,
        };
        let pane = args["pane"].as_str().map(str::to_owned);
        let source = pane.clone();
        self.paste_comment_message(delivery, addr.to_owned(), Rc::new(()),
            move |this, agent, _| !submit || source.as_ref().is_some_and(|pane| {
                crate::wire::neighbors(&this.canvas_state.doc.wires, pane).iter().any(|peer| peer == agent)
            }),
            move |this, _, _, _, _, result, window, cx| {
                if let Err(error) = result {
                    this.toast(Toast {
                        title: "Could not deliver quote".into(), body: Some(error), level: Level::Error,
                        action: pane.as_ref().map(|pane| ("pane.focus".into(), json!({"pane":pane}))),
                    }, window, cx);
                }
            }, window, cx);
    }

    fn open_agent_for_quote(&mut self, addr: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.popped.contains_key(addr) { self.pop_canvas(addr.to_owned(), true, window, cx); }
        self.dispatch("panel.open", &json!({"terminal":addr}), true, window, cx);
        self.sync(window, cx);
    }

    /// Pastes optional stills and text, then submits after the visible prompt settles.
    fn paste_comment_message<Current, Delivered>(
        &mut self,
        outgoing: crate::comments::Delivery,
        pane: String,
        session: Rc<()>,
        is_current: Current,
        delivered: Delivered,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        Current: Fn(&Self, &str, &Rc<()>) -> bool + 'static,
        Delivered: Fn(&mut Self, &str, &str, &Rc<()>, &[crate::comments::CommentId], Result<(), String>, &mut Window, &mut Context<Self>) + 'static,
    {
        let addr = outgoing.to.0;
        let subject = outgoing.subject;
        let submit = outgoing.submit;
        let comment_ids = outgoing.comment_ids;
        cx.spawn_in(window, async move |this, cx| {
            let result = async {
                let mut paths = outgoing.images;
                if addr.contains('/') {
                    let addr = addr.clone();
                    paths = cx.background_executor().spawn(async move {
                        paths.into_iter().map(|path| {
                            let out = crate::spawn::command(crate::core_bin::path()).args(["put", "--json", &addr, &path])
                                .output().map_err(|e| format!("Cannot copy the {subject} to {addr}: {e}"))?;
                            if !out.status.success() {
                                return Err(format!("Cannot copy the {subject} to {addr}: {}", String::from_utf8_lossy(&out.stderr).trim()));
                            }
                            serde_json::from_slice::<Value>(&out.stdout).ok()
                                .and_then(|v| v["path"].as_str().map(str::to_owned))
                                .filter(|p| std::path::Path::new(p).is_absolute() && !p.chars().any(char::is_control))
                                .ok_or_else(|| format!("The {subject} copy to {addr} returned no absolute path"))
                        }).collect::<Result<Vec<_>, _>>()
                    }).await?;
                }
                let paths: Vec<_> = paths.into_iter().map(|p| {
                    if p.contains(' ') { crate::terminal::quote_paths([p]).trim_end().to_owned() } else { p }
                }).collect();
                let started = Instant::now();
                let mut opened = false;
                let agent = |app: &Self| app.live.get(&addr).is_some_and(is_agent);
                // An agent asking for approval would take the Enter as its answer.
                let asking = |app: &Self| app.live.get(&addr).is_some_and(|rec| rec["status"] == "blocked");
                const ASKING: &str = "The agent is waiting for an approval: answer it, then send again";
                let landed = |e: String| format!("{e}. {}", crate::comments::not_submitted(subject));
                let (view, paste_at, mut screen) = loop {
                    if started.elapsed() >= Duration::from_secs(30) { return Err("The agent did not get ready for a paste".into()); }
                    let ready = this.update_in(cx, |this, window, cx| {
                        if !is_current(this, &pane, &session) { return Err(format!("The {subject} closed")); }
                        if !agent(this) { return Ok(None); }
                        if asking(this) { return Err(ASKING.to_owned()); }
                        if !opened {
                            opened = true;
                            this.open_agent_for_quote(&addr, window, cx);
                        }
                        let Some(term) = this.terms.get(&cell_slot(&addr)) else { return Ok(None) };
                        let view = term.view.read(cx);
                        // A rejected first paste has landed nothing, so retry until the agent is ready.
                        if let Some((first, rest)) = paths.split_first() {
                            if !view.paste_own(first) { return Ok(None); }
                            if !rest.iter().all(|p| view.paste_own(p)) {
                                return Err(landed(format!("The agent stopped accepting the {subject}")));
                            }
                        }
                        if !view.paste_own(&outgoing.text) {
                            return if paths.is_empty() { Ok(None) } else { Err(landed(format!("The agent stopped accepting the {subject}"))) };
                        }
                        let stamped = view.annotation_input().ok_or_else(|| landed(format!("The agent stopped accepting the {subject}")))?;
                        let screen = view.screen_text();
                        term.focus.focus(window, cx);
                        Ok(Some((term.view.clone(), stamped, screen)))
                    }).map_err(|_| "The window closed".to_owned())??;
                    if let Some(ready) = ready { break ready; }
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                };
                if !submit { return Ok(()); }
                // From here the text sits in the agent's prompt: a failure must not invite a second paste.
                let start = Instant::now();
                // The settle counts from the paste's first echo, so a slow echo cannot be mistaken for a settled screen.
                let mut changed: Option<Instant> = None;
                loop {
                    cx.background_executor().timer(Duration::from_millis(50)).await;
                    let submitted = this.update_in(cx, |this, _, cx| {
                        let current = this.terms.get(&cell_slot(&addr)).is_some_and(|term| term.view == view);
                        let target = view.read(cx);
                        if !is_current(this, &pane, &session) || !current || !agent(this)
                            || target.annotation_input() != Some(paste_at)
                        {
                            return Err(landed(format!("The agent's prompt changed before the {subject} could be submitted")));
                        }
                        if asking(this) { return Err(landed(ASKING.into())); }
                        let next = target.screen_text();
                        if next != screen {
                            screen = next;
                            changed = Some(Instant::now());
                        }
                        if changed.is_some_and(|c| c.elapsed() >= Duration::from_millis(300)) || start.elapsed() >= Duration::from_secs(3) {
                            return target.press_enter().then_some(true).ok_or_else(|| landed("The agent disconnected before submit".into()));
                        }
                        Ok(false)
                    }).map_err(|_| "The window closed".to_owned())??;
                    if submitted { return Ok(()); }
                }
            }.await;
            let _ = this.update_in(cx, |this, window, cx| delivered(this, &addr, &pane, &session, &comment_ids, result, window, cx));
        }).detach();
    }

    /// Running agents a quote or annotation of `pane` can go to, best first: wired to the pane,
    /// then in `home`'s space, then by name. Each is (address, wired, row for the quote popover).
    fn ranked_agents(&self, pane: Option<&str>, home: Option<&str>) -> Vec<(String, bool, Value)> {
        let wired: Vec<String> = pane.map(|pane| crate::wire::neighbors(&crate::wire::all(&self.canvas_state.doc, |k| self.live.get(k).and_then(|r| r["parent"].as_str()).map(str::to_owned)), pane)).unwrap_or_default();
        let mut rows: Vec<_> = self.live.iter().filter(|(_, rec)| canvas_agent(rec)).map(|(addr, rec)| {
            let name = self.terminal_name(addr);
            let (icon, tint) = program_icon(rec);
            let elsewhere = self.model.pane_of(addr).and_then(|p| self.model.space_of(&p)).map(|s| s.id.as_str()) != home;
            let is_wired = wired.contains(addr);
            ((!is_wired, elsewhere, name.clone(), addr.clone()), (addr.clone(), is_wired, json!({"terminal":addr,"name":name,"icon":icon,"tint":tint,"wired":is_wired})))
        }).collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows.into_iter().map(|r| r.1).collect()
    }

    /// A finished TextView selection becomes a typed file or plan anchor.
    fn quote_selection(&mut self, target: crate::comments::Target, view: &Entity<gpui_base::TextViewState>, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let state = view.read(cx);
        let Some(range) = state.selected_source_range() else { return };
        let rendered = state.rendered_text();
        let Some(text) = rendered.source().get(range.clone()).filter(|text| !text.trim().is_empty()) else { return };
        let plan = matches!(target, crate::comments::Target::Plan(_));
        let anchor = crate::comments::Anchor::Text { start: range.start, end: range.end, quote: text.to_owned() };
        if plan {
            if let Err(error) = self.add_comment_draft(target, anchor, String::new(),
                [f32::from(position.x), f32::from(position.y)], window, cx)
            {
                self.command_error("Add comment", &error, window, cx);
            } else {
                view.update(cx, |view, cx| view.clear_selection(cx));
            }
            return;
        }
        let source = file_comments::Highlighted::Preview(view.clone());
        self.offer_highlight(target, anchor, position, source, cx);
    }

    pub(super) fn canvas_command(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Law 12: tile view locks the camera. The zoom keys size the text of every tile instead, as
        // in herdr's split view.
        if let Some(tile) = self.canvas_state.tile.as_mut()
            && matches!(name, "canvas.zoom_in" | "canvas.zoom_out" | "canvas.zoom_reset")
        {
            tile.text = match name {
                "canvas.zoom_in" => tile.text * 1.1,
                "canvas.zoom_out" => tile.text / 1.1,
                _ => self.person.tile_text_zoom,
            }.clamp(0.5, 4.);
            return self.sync_tile_text(cx);
        }
        if name.starts_with("canvas.fit") && self.zoom_out_of_grid(window, cx) { return; }
        if self.canvas_state.locked() && (name.starts_with("canvas.zoom") || name.starts_with("canvas.fit")) {
            // One toast at a time, with a way out.
            if !self.overlays.iter().any(|o| o.id == TILE_LOCKED_TOAST) {
                let spec = json!({"kind":"toast","notification":{"title":"Tile view is on","body":"Turn it off to fit the canvas.","level":"info",
                    "action":{"name":"canvas.tile","args":{},"label":"Turn off"}}});
                self.open_overlay(TILE_LOCKED_TOAST.into(), spec, window, cx);
            }
            return;
        }
        // An entered cell takes the zoom keys (and the View menu) for its own text.
        if matches!(name, "canvas.zoom_in" | "canvas.zoom_out" | "canvas.zoom_reset") {
            let entered = self.canvas_state.entered().filter(|k| self.canvas_state.doc.panes.iter().any(|c| c.id == *k && c.terminal().is_some()));
            if let Some(t) = entered.and_then(|k| self.terms.get(&cell_slot(k))) {
                let factor = match name { "canvas.zoom_in" => Some(1.1), "canvas.zoom_out" => Some(1. / 1.1), _ => None };
                t.view.update(cx, |v, cx| v.zoom_text(factor, cx));
                return;
            }
        }
        if name.starts_with("canvas.zoom") || name.starts_with("canvas.fit") {
            let one = match self.canvas_state.selected.as_slice() { [id] => Some(id.clone()), _ => None };
            if name == "canvas.fit" {
                // Fitting one pane sizes it to the room between the sides; again puts it back.
                if self.fitted().is_some() && self.fitted() == one.as_deref() { return self.leave_fit(window, cx); }
                if let Some(id) = one { return self.fit_pane(&id, window, cx); }
            }
            self.canvas_state.unfit();
        }
        // Zoom and fit around the middle of the canvas the toolbar leaves open.
        let open = self.open_canvas(window);
        let anchor = [open[0] + open[2] / 2., open[1] + open[3] / 2.];
        // Fit the selection, else everything in the current place.
        let fit_rects = if name.starts_with("canvas.fit") {
            let all = name == "canvas.fit_all" || self.canvas_state.selected.is_empty();
            self.place_rects(|key| all || self.canvas_state.selected.contains(key))
        } else { vec![] };
        if name == "panel.close" {
            if self.canvas_state.file_path().is_some_and(|path| self.canvas_state.dirty.contains_key(path)) {
                return self.change_panel(PanelChange::Hide, window, cx);
            }
            if !self.finish_open_text_comment(window, cx) { return; }
        }
        let range = self.zoom_range(window, cx);
        let state = &mut self.canvas_state;
        // A key during an ease eases from here to a step past where that ease was going.
        let from = state.doc.camera;
        let mut to = state.motion.camera.target().unwrap_or(from);
        match name {
            "view.agents" | "view.all" | "view.terminals" => {
                state.doc.view = match name {
                    "view.agents" => canvas::View::Agents,
                    "view.terminals" => canvas::View::Terminals,
                    _ => canvas::View::All,
                };
                state.selected.retain(|key| state.doc.panes.iter().any(|card|
                    !card.boxed() && card.id == *key && canvas::view_allows(&state.doc.view, matches!(card.kind, canvas::Kind::Terminal { agent: Some(_), .. }) || self.live.get(key).is_some_and(canvas_agent))));
                self.focus.focus(window, cx);
            }
            "panel.close" => {
                // The tabs stay, including any docked panes.
                state.file = None;
                self.focus.focus(window, cx);
            }
            "canvas.zoom_reset" => to.zoom_at(1f32.clamp(range[0], range[1]), anchor),
            "canvas.fit" | "canvas.fit_all" => canophy::focus_fit(&mut to, &mut state.previous_camera, &fit_rects, open),
            _ => to.step(if name == "canvas.zoom_in" { 1 } else { -1 }, anchor, canophy::widen(range, from.zoom())),
        }
        if name.starts_with("canvas.") {
            state.motion.camera = canophy::Motion::ease(from, to, anchor, std::time::Instant::now());
            self.animate_camera(window, cx);
        } else { self.canvas_changed(cx); }
        self.sync(window, cx);
        if name.starts_with("view.") { self.tile_canvas(false, window, cx); }
        cx.notify();
    }
    fn preview_card(
        &self,
        card: &canvas::Pane,
        file: &str,
        camera: canophy::Camera,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = Path::new(file);
        let body = self.file_body(file, FileHost::Card { pane: card.id.clone() }, cx);
        self.pane_card(card, "mods/files/file.svg".into(), path.file_name().unwrap_or_default().to_string_lossy().into_owned(), header_folder(path), None, body, camera, cx)
    }

    /// How the pane looks right now (see `ai_elements::PaneFrame`): entered, selected or at rest,
    /// in its color, or the accent while its input is synced.
    fn pane_look(&self, id: &str, synced: bool) -> PaneFrame {
        let state = &self.canvas_state;
        let focus = if state.entered() == Some(id) {
            PaneState::Entered
        } else if synced || state.selected.iter().any(|key| key == id) {
            PaneState::Selected
        } else {
            PaneState::Rest
        };
        let mut color = if synced { Some(c("accent")) } else { state.doc.effective_color(id).map(|hue| c(&hue.tint_token())) };
        let tiled = state.is_cell(id);
        // A cell has no line of its own: a synced one asks for one, a selected one gets `tile_ring`.
        let line = color.filter(|_| synced);
        if focus != PaneState::Rest && !synced && !tiled
            && let Some(chosen) = self.person.canvas_focus_border_color.as_deref()
        {
            color = Some(settings::color_or_literal(chosen));
        }
        let tint = if tiled { self.person.tile_pane_color.tint() } else { self.person.canvas_pane_color.tint() };
        PaneFrame { state: focus, color, target: self.wire_target().as_deref() == Some(id), cell: tiled.then_some(Cell { line }), tint }
    }

    /// Paints a pane's line or light at the pane's own scale.
    fn paint_pane<E: Styled>(el: E, frame: PaneFrame, scale: f32, cx: &App) -> E {
        let tokens = Tokens::of(cx);
        frame.paint(el, &tokens.surfaces.pane, &tokens, px(settings::ui_font_size() * scale))
    }

    /// Gives each new pane the smallest number free in its space (`Document::numbers`).
    fn number_panes(&mut self) {
        let Document { panes, numbers, .. } = &mut self.canvas_state.doc;
        if numbers.len() == panes.len() && panes.iter().all(|p| numbers.contains_key(&p.id)) { return; }
        numbers.retain(|id, _| panes.iter().any(|p| &p.id == id));
        for pane in panes.iter() {
            if numbers.contains_key(&pane.id) { continue; }
            let used: HashSet<usize> = panes.iter().filter(|p| p.space == pane.space).filter_map(|p| numbers.get(&p.id).copied()).collect();
            let free = (1..).find(|n| !used.contains(n)).unwrap_or(1);
            numbers.insert(pane.id.clone(), free);
        }
    }

    /// A terminal's header, drawn the same on its canvas pane and on its tab. `height` is in
    /// screen px; 0 leaves out what a zoomed-out pane has no room for. Also returns the views
    /// that must repaint it.
    pub(super) fn terminal_pane_header(&self, card: &canvas::Pane, height: f32, cx: &mut Context<Self>) -> (gpui::Stateful<Div>, Vec<gpui::EntityId>) {
        let addr = card.id.clone();
        let state = &self.canvas_state;
        let docked = state.doc.docked(&addr);
        let rec = self.live.get(&addr).unwrap_or(&Value::Null);
        let paused = self.paused_agent(card).map(|saved| json!({"program":crate::programs::saved_program(&saved.program)}));
        let name = self.header_name(card);
        let is_synced = state.synced.borrow().contains(&addr);
        let fill = Tokens::of(cx).surfaces.pane.background;
        let (icon, tint) = program_icon(paused.as_ref().unwrap_or(rec));
            let (name, detail, status) = if height > 0. {
                self.terminal_header_text(&addr, &name, paused.as_ref().map(|p| &p["program"]).unwrap_or(&rec["program"]), cx)
            } else {
                (name, String::new(), rec["status"].as_str().unwrap_or_default())
            };
            // Double-clicking the name edits its tab's name in place.
            let tab_id = self.model.pane_of(&addr).and_then(|p| self.model.tab_of(&p)).map(|t| t.id.clone());
            let editing = tab_id.as_ref().and_then(|id| state.rename.as_ref().filter(|(t, _, _)| *t == Rename::Tab(id.clone())));
            let name_box = div().min_w_0().line_clamp(1).text_ellipsis()
                .max_w(wpx(260.)).font_weight(FontWeight::MEDIUM)
                .when(editing.is_some(), |d| d.flex_1())
                .when_some(editing, |d, (_, input, _)| d.child(gpui_base::Input::new(input)))
                .when(editing.is_none(), |d| d.child(name.clone()))
                .id(SharedString::from(format!("canvas-name-{addr}")));
            let title = match tab_id {
                Some(id) => name_box.on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    let editing = this.canvas_state.rename.as_ref().is_some_and(|(t, _, _)| *t == Rename::Tab(id.clone()));
                    if editing || e.click_count == 2 {
                        if !editing { this.rename_canvas(Rename::Tab(id.clone()), window, cx); }
                        cx.stop_propagation();
                    }
                })).into_any_element(),
                None => name_box.into_any_element(),
            };
            let badge = |text: &'static str, token: &str| div().flex_none().px(wpx(5.)).rounded(wpx(3.)).border_1().border_color(c(token))
                .text_size(wpx(10.)).line_height(wpx(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(token)).child(text).into_any_element();
            let mut trailing = Vec::new();
            if is_synced { trailing.push(badge("SYNC", "accent")); }
            // The one orchestrator wears a badge like SYNC: same pill, in the done color.
            if self.orchestrator().as_deref() == Some(addr.as_str()) { trailing.push(badge("ORCHESTRATOR", "done")); }
            // A finished run of this agent's, in the same pill; a click lists its steps.
            if let Some((text, failed)) = self.activity_pill(&addr) {
                let token = if failed { "red" } else { "done" };
                let terminal = addr.clone();
                trailing.push(div().id(SharedString::from(format!("activity-{addr}"))).flex_none().px(wpx(5.)).rounded(wpx(3.)).border_1().border_color(c(token))
                    .text_size(wpx(10.)).line_height(wpx(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(token)).cursor_pointer()
                    .debug_selector(|| "activity-pill".into()).child(text.to_owned())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| this.open_activity(&terminal, e.position(), window, cx)))
                    .into_any_element());
            }
            if state.popped.contains_key(&addr) {
                trailing.push(svg().path("icons/external-link.svg").size(wpx(12.)).flex_none().text_color(c("muted-foreground")).into_any_element());
            }
            let mut watch = Vec::new();
            // Spinner while it works, amber when it needs the user.
            let status = match status {
                _ if !self.person.pane_header_show_status => None,
                "working" => {
                    watch.push(self.spinner.entity_id());
                    Some(div().flex_none().text_color(c("working")).child(self.spinner.clone()).into_any_element())
                }
                "blocked" => Some(StatusDot::new(Status::NeedsUser).into_any_element()),
                "done" => Some(div().flex_none().size(wpx(7.)).rounded_full().bg(c("done")).into_any_element()),
                _ => None,
            };
            let mut actions = Vec::new();
            if height > 0. && if docked { self.person.pane_header_buttons != settings::HeaderButtons::Never } else { self.header_actions_shown(&addr) } {
                actions = self.header_buttons(&addr, cx).into_iter().map(IntoElement::into_any_element).collect();
                if self.header_fade(&addr).is_some() { watch.push(self.header_fade.entity_id()); }
            }
            let header = PaneHeader {
                number: self.header_number(&addr, cx),
                icon: Some(div().flex_none().debug_selector(|| "cell-icon".into())
                    .child(icon_element(&icon, tint, wpx(14.), c("foreground"))).into_any_element()),
                title: Some(title),
                detail: detail.into(),
                trailing,
                status,
                fade: (!actions.is_empty()).then(|| self.header_fade(&addr)).flatten(),
                actions,
                ..Default::default()
            }.build(fill, cx);
            let header = header.w_full().h(px(height))
                .id(SharedString::from(format!("canvas-{addr}")))
                .debug_selector(|| "terminal-header".into());
        (header, watch)
    }

    /// A pane's number: what its header, the pane list, the switcher and the orchestrator show.
    fn pane_number(&self, id: &str) -> Option<usize> {
        self.canvas_state.doc.numbers.get(id).copied()
    }

    /// The number on a pane's header, unless `pane.header.show_number` hides it.
    /// A click on it adds or removes the pane from the selection, as shift-click does.
    fn header_number(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let number = self.pane_number(id).filter(|_| self.person.pane_header_show_number)?;
        let selected = &self.canvas_state.selected;
        let badge = ai_elements::NumberBadge::new(number).selected(selected.len() > 1 && selected.iter().any(|s| s == id));
        // Only noted here: the press goes on to drag the pane, and the release decides.
        let (before, id) = (selected.clone(), id.to_owned());
        Some(div().flex_none().debug_selector(|| "pane-number".into()).child(badge)
            .capture_any_mouse_down(cx.listener(move |this, e: &MouseDownEvent, _, _| {
                if e.button != MouseButton::Left || e.click_count != 1 { return; }
                this.canvas_state.number_press = Some(NumberPress { id: id.clone(), before: before.clone(), at: e.position });
            }))
            .into_any_element())
    }

    /// The release of a press on a pane's number: a pick, unless it dragged the pane.
    fn release_number(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(NumberPress { id, mut before, at: from }) = self.canvas_state.number_press.take() else { return };
        if (at - from).magnitude() > 3. { return; }
        if before.contains(&id) { before.retain(|s| s != &id); } else { before.push(id); }
        self.canvas_state.selected = before;
        cx.notify();
    }

    /// Whether a header shows its buttons now (`pane.header.buttons`).
    fn header_actions_shown(&self, id: &str) -> bool {
        match self.person.pane_header_buttons {
            // The one selected pane keeps them; in a selection of several they are noise.
            settings::HeaderButtons::Hover => self.canvas_state.bar_hover.as_deref() == Some(id) || matches!(self.canvas_state.selected.as_slice(), [only] if only == id),
            settings::HeaderButtons::Always => true,
            settings::HeaderButtons::Never => false,
        }
    }

    /// The cover that fades the buttons in, on the pane the pointer is over.
    fn header_fade(&self, id: &str) -> Option<AnyElement> {
        (self.person.pane_header_buttons == settings::HeaderButtons::Hover && self.canvas_state.bar_hover.as_deref() == Some(id))
            .then(|| self.header_fade.clone().into_any_element())
    }

    /// A header button that shows the pane's current color and opens its choices.
    fn pane_color_swatch(&self, id: &str, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let color = self.canvas_state.doc.effective_color(id);
        let fill = color.map_or_else(|| c("surface"), |hue| c(&hue.tint_token()));
        let value = color.map(|hue| hue.name());
        let palette: Vec<_> = self.canvas_state.doc.pane_palette.iter().map(|hue| hue.name()).collect();
        let id = id.to_owned();
        pane_action(SharedString::from(format!("pane-color-{id}")), format!("pane-color-{id}"), "icons/circle.svg", "Pane color", false, cx)
            .child(div().absolute().size(wpx(11.)).rounded_full().border_1().border_color(c("muted-foreground")).bg(fill))
            .tooltip(strip_tooltip("Pane color".into(), None))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                this.open_menu(MenuTab::CanvasColors, json!({"pane":id,"color":value,"palette":palette}), Some(e.position()), window, cx);
            }))
    }

    /// Changes publishes its Git totals from the mod that owns the file list.
    fn changes_summary(pane: &canvas::Pane) -> Option<Div> {
        let canvas::Kind::Mod { props, .. } = &pane.kind else { return None };
        if pane.mod_name() != Some("changes") { return None; }
        let summary = props.get("changes_summary")?;
        let files = summary["files"].as_u64()?;
        let add = summary["add"].as_u64()?;
        let del = summary["del"].as_u64()?;
        Some(div().flex().flex_none().items_center().gap(wpx(8.)).text_size(wpx(11.))
            .child(div().text_color(c("muted-foreground")).child(format!("{files} {}", if files == 1 { "file" } else { "files" })))
            .child(div().text_color(c("ansi2")).child(format!("+{add}")))
            .child(div().text_color(c("ansi1")).child(format!("−{del}"))))
    }

    /// The shared saved-rect frame, header drag and resize corner for boxed panes. It occludes
    /// the panes beneath it and raises itself on a click.
    #[allow(clippy::too_many_arguments)]
    fn pane_card(&self, card: &canvas::Pane, icon: SharedString, title: String, detail: String, extra: Option<HeaderExtra>, body: AnyElement, camera: canophy::Camera, cx: &mut Context<Self>) -> AnyElement {
        let layout = canophy::layout(camera, card);
        let [px0, py0, pw, ph] = layout.screen;
        let drag = card.id.clone();
        let color_menu = drag.clone();
        let raise = drag.clone();
        let shutdown = card.sim().is_some_and(|udid| !udid.is_empty() && !self.canvas_state.shutting_down_sims.contains(udid));
        let browser = card.url().is_some();
        let pane_menu = card.id.clone();
        let body_drag = card.id.clone();
        let head_enter = card.id.clone();
        // Entering wakes these itself, so the entering press stays out of them.
        let wakes = matches!(card.kind, canvas::Kind::Sim { .. } | canvas::Kind::Browser { .. } | canvas::Kind::Visual { .. });
        let surface = Tokens::of(cx).surfaces.pane;
        let frame = self.pane_look(&card.id, false);
        let radii = self.pane_radii(&card.id, cx);
        let fill = surface.background;
        // Drawn last, over the body, so it rounds its own corners.
        let mark = frame.cell_tint(px(settings::ui_font_size() * layout.scale));
        #[cfg(target_os = "macos")]
        let rest = card.id.clone();
        let card_element = div().id(SharedString::from(format!("preview-{}", card.id))).debug_selector(|| "pane-card".into()).role(gpui::Role::Group).aria_label(title.clone()).absolute().left(px(px0)).top(px(py0))
                .w(px(pw)).h(px(ph))
                .flex().flex_col().text_size(rems(1.)).map(|d| Self::paint_pane(d, frame, layout.scale, cx)).map(|d| rounded(d, radii)).overflow_hidden()
                .map(|d| self.as_cell(d, &card.id, cx))
                .occlude()
                // Capture phase: raise and select before the body handles input and can take focus.
                .capture_any_mouse_down(cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    if e.button != MouseButton::Left { return; }
                    // A click elsewhere leaves the entered pane.
                    if this.canvas_state.entered() != Some(raise.as_str()) {
                        this.leave_for(&raise, window, cx);
                        this.canvas_state.mode = true;
                    }
                    this.raise_pane(&raise, window, cx);
                    this.focus.focus(window, cx);
                    this.canvas_state.selected = vec![raise.clone()];
                    this.canvas_state.wire.selected = None;
                    if browser { this.select_browser_pane(&raise); }
                    cx.notify();
                }))
                // A browser's page has its own menu; a resting visual's still gets the pane menu.
                .when(!matches!(card.kind, canvas::Kind::Browser { .. }), |d| d.on_mouse_down(MouseButton::Right,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        let mut items = this.pane_helper_menu_items(&pane_menu, cx);
                        if shutdown {
                            items.push(Item::new("Shut down and close", "canvas.sim_shutdown", json!({"pane":pane_menu,"close":true})));
                        }
                        this.canvas_state.selected = vec![pane_menu.clone()];
                        this.canvas_state.wire.selected = None;
                        this.open_menu(MenuTab::CanvasPane, json!({"pane":pane_menu,"items":items}), Some(e.position), window, cx);
                        cx.stop_propagation();
                    })))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        #[cfg(target_os = "macos")]
        let card_element = card_element.when(card.url().is_some(), |d| d.on_mouse_down_out(
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                let state = &this.canvas_state;
                if matches!(e.button, MouseButton::Left | MouseButton::Right)
                    && state.drag.is_none() && !state.space_down && !state.hand
                {
                    this.rest_live_browser(&rest, cx);
                }
            }),
        ));
        let header = (layout.header > 0.).then(|| {
            let mut trailing: Vec<AnyElement> = Self::changes_summary(card).map(IntoElement::into_any_element).into_iter().collect();
            match extra {
                Some(HeaderExtra::Whole(row)) => return row,
                Some(HeaderExtra::Trailing(more)) => trailing.push(more),
                None => {}
            }
            if let canvas::Kind::File { path, role: canvas::FileRole::Plan } = &card.kind {
                trailing.extend(self.plan_changes_button(path, cx).map(IntoElement::into_any_element));
                trailing.extend(self.plan_decision(path, cx).map(IntoElement::into_any_element));
            }
            PaneHeader {
                    number: self.header_number(&card.id, cx),
                    icon: Some(div().flex_none().debug_selector(|| "pane-icon".into()).child(svg().path(icon).size(wpx(16.)).text_color(c("foreground"))).into_any_element()),
                    title: Some(div().min_w_0().truncate().child(title).into_any_element()),
                    detail: detail.into(),
                    trailing,
                    actions: self.header_actions_shown(&card.id).then(|| {
                        self.header_buttons(&card.id, cx).into_iter().map(IntoElement::into_any_element).collect()
                    }).unwrap_or_default(),
                    fade: self.header_fade(&card.id),
                    ..Default::default()
                }.build(fill, cx).id("pane-header")
        });
        let card_element = card_element
                .when_some(header, |d, head| d.child(head.debug_selector(|| "pane-header".into()).h(wpx(canvas::header_height(&card.kind))).flex_none()
                    .when(browser, |head| head.on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        this.open_menu(MenuTab::CanvasColors, json!({"pane":color_menu}), Some(e.position), window, cx);
                        cx.stop_propagation();
                    })))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        if e.click_count == 2 && this.canvas_state.entered() != Some(head_enter.as_str()) {
                            return this.enter_pane(&head_enter, true, window, cx);
                        }
                        this.start_preview_drag(&drag, e.position);
                    }))))
                .child(div().flex_1().min_h_0().overflow_hidden().child(body)
                    // Law 11: until the pane is entered, a press on its body moves it and the
                    // content never sees it; the frame's capture above already selected it. A
                    // double-click enters, and its second press goes on to the content, except
                    // where it would act: a device, a page or a visual.
                    .capture_any_mouse_down(cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        if e.button != MouseButton::Left { return; }
                        // A pane being annotated takes its marks without being entered, and one
                        // that asks for a device its clicks.
                        let entered = this.canvas_state.entered() == Some(body_drag.as_str()) || this.annotating(&body_drag) || this.sim_asks(&body_drag);
                        // Law 12: a tile is worked in without being entered.
                        let at = if this.canvas_state.locked() { canophy::Placement::Tiled } else { canophy::Placement::Canvas { entered } };
                        match canophy::press_owner(at) {
                            canophy::Owner::Canvas if e.click_count == 2 => {
                                this.enter_pane(&body_drag, true, window, cx);
                                if wakes { cx.stop_propagation(); }
                            }
                            canophy::Owner::Canvas => {
                                this.start_preview_drag(&body_drag, e.position);
                                cx.stop_propagation();
                            }
                            canophy::Owner::Content => {}
                        }
                    })))
                .children(self.resize_zones(card, &layout, cx))
                .children(mark.map(|d| rounded(d, radii)));
        ScaledPane::new(layout.scale, card_element).into_any_element()
    }

    /// Starts a boxed pane move from its header or shared helper bar.
    fn start_preview_drag(&mut self, id: &str, position: Point<Pixels>) {
        self.begin_layout();
        self.canvas_state.shown = Some(self.canvas_state.doc.clone());
        self.canvas_state.preview_drag = Some((id.to_owned(), None, position));
    }

    /// Eight resize hitboxes shared by expanded terminals and boxed panes: overlay chrome, so
    /// the same screen size at every zoom, and none on a pane too small to grab (`GRIP_MIN`).
    /// Tile view uses split dividers in place of pane grips.
    fn resize_zones(&self, card: &canvas::Pane, layout: &canophy::Layout, cx: &mut Context<Self>) -> Vec<gpui::Stateful<Div>> {
        if self.canvas_state.locked() || self.canvas_state.doc.grid_of(&card.id).is_some() { return vec![]; }
        let boxed = card.boxed();
        let browser = card.url().is_some();
        let [_, _, width, height] = card.pinned.unwrap_or(card.rect.array());
        let inside = [layout.screen[2] - 2. * canophy::layout::BORDER, layout.screen[3] - 2. * canophy::layout::BORDER];
        grip_rects(inside).into_iter().map(|(zone, [x, y, w, h])| {
            let id = card.id.clone();
            let cursor = match zone {
                (0, _) => CursorStyle::ResizeUpDown,
                (_, 0) => CursorStyle::ResizeLeftRight,
                (a, b) if a == b => CursorStyle::ResizeUpLeftDownRight,
                _ => CursorStyle::ResizeUpRightDownLeft,
            };
            div().id(SharedString::from(format!("canvas-resize-{id}-{}-{}", zone.0, zone.1)))
                .absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).cursor(cursor).block_mouse_except_scroll()
                .when(boxed && zone == (1, 1), |d| d.rounded_br(wpx(self.canvas_corner_radius(cx)))
                .border_r_2().border_b_2().border_color(c("muted-foreground"))
                .hover(|d| d.border_color(c("foreground"))))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.begin_layout();
                    this.raise_pane(&id, window, cx);
                    if browser { this.select_browser_pane(&id); }
                    let state = &mut this.canvas_state;
                    state.shown = Some(state.doc.clone());
                    state.resize_zone = zone;
                    if boxed {
                        state.preview_drag = Some((id.clone(), Some([width, height]), e.position));
                    } else {
                        state.selected = vec![id.clone()];
                        state.cell_resize = Some((id.clone(), e.position));
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
        }).collect()
    }

    /// Shortcut hints for an empty canvas, like VS Code's empty editor: only actions that have a key.
    fn empty_hints(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let keys = crate::keys::listing();
        let rows: Vec<_> = [
            ("New terminal", "canvas.new"),
            ("New agent", "canvas.agents"),
            ("Go to pane", "mod.open:picker"),
            ("Command palette", "app.palette"),
            ("Fit all panes", "canvas.fit"),
        ].into_iter().filter_map(|(label, command)| {
            let binding = action_binding(&keys, command)?;
            let caps = crate::keys::caps(&binding).into_iter().map(|cap| {
                div().min_w(px(18.)).h(px(18.)).px(px(4.)).flex().items_center()
                    .justify_center().rounded(px(4.)).bg(c("popover")).border_1()
                    .border_color(c("border")).text_size(px(11.)).text_color(c("muted-foreground")).child(cap)
            });
            Some(div().flex().items_center().h(px(28.)).gap(px(12.))
                .child(div().w(px(160.)).text_right().text_size(px(12.)).text_color(c("muted-foreground")).child(label))
                .child(div().w(px(160.)).flex().gap(px(4.)).children(caps)))
        }).collect();
        let recent = self.recent_rows(cx);
        // Centred in the canvas the toolbar leaves open, so it never sits under the toolbar.
        let [x, y, w, h] = self.open_canvas_in(Size::default());
        // Too narrow for a whole row: show none rather than a cut one.
        let fits = w <= 0. || w >= HINTS_WIDTH;
        (fits && (!rows.is_empty() || !recent.is_empty())).then(|| {
            let list = (!recent.is_empty()).then(|| div().w(px(480.)).max_w_full().mt(px(20.)).flex().flex_col()
                .child(div().h(px(28.)).px(px(8.)).flex().items_center().text_size(px(11.)).text_color(c("muted-foreground")).child("Recent"))
                .children(recent));
            let place = div().absolute();
            let place = if w > 0. && h > 0. { place.left(px(x)).top(px(y)).w(px(w)).h(px(h)) } else { place.inset_0() };
            place.flex().items_center().justify_center()
                .child(div().flex().flex_col().items_center().child(div().flex().flex_col().children(rows)).children(list))
                .into_any_element()
        })
    }

    /// Home's recent list: up to 5 closed spaces not open now; a click reopens one in its folder.
    fn recent_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.canvas_state.doc.room.is_some() { return Vec::new(); }
        let home = super::home();
        // Open spaces by folder, as `Model::recent` keys them; the Home space is not one to reopen.
        let open: Vec<&str> = self.model.spaces.iter().filter(|s| !root_space(s)).map(|s| s.folder.as_str()).collect();
        let shown = |folder: &str| match folder.strip_prefix(home.trim_end_matches(['/', '\\'])) {
            Some(rest) if home.len() > 1 && (rest.is_empty() || rest.starts_with(['/', '\\'])) => format!("~{rest}"),
            _ => folder.to_owned(),
        };
        self.model.recent.iter().map(|r| (if r.name.is_empty() { crate::model::folder_name(&r.folder, &home) } else { r.name.clone() }, r))
            .filter(|(_, r)| !open.contains(&r.folder.as_str())).take(5).enumerate().map(|(i, (name, r))| {
                let (reopen, folder) = (json!({"name":r.name,"folder":r.folder}), shown(&r.folder));
                div().id(("recent-space", i)).h(px(28.)).px(px(8.)).rounded(px(4.)).flex().items_center().gap(px(12.))
                    .text_size(px(12.)).cursor_pointer().hover(|d| d.bg(c("hover")))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| this.dispatch("space.new", &reopen, true, window, cx)))
                    .child(div().flex_none().text_color(c("foreground")).child(name))
                    .child(div().min_w_0().truncate().text_color(c("muted-foreground")).child(folder))
                    .into_any_element()
            }).collect()
    }

    /// The canvas node: its panes, what floats over them, and the shell around them.
    pub(super) fn render_canvas(&self, owner: &Node, cx: &mut Context<Self>) -> AnyElement {
        self.canvas_state.chrome.borrow_mut().clear();
        self.canvas_state.marquee_cells.borrow_mut().clear();
        self.bounds.borrow_mut().retain(|key, _| !key.starts_with("cover:canvas-float:") && key != shell::DRAG_STRIP);
        let over = self.render_floats(owner, cx);
        self.render_shell(Self::canvas_area, over, cx)
    }

    /// The canvas itself and, apart, the controls that find room between its panes and the toolbar.
    fn canvas_area(&self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let state = &self.canvas_state;
        // A pane that leaves the selection leaves sync input; under two, sync ends.
        let synced = {
            let mut synced = state.synced.borrow_mut();
            synced.retain(|a| state.selected.contains(a));
            if synced.len() < 2 { synced.clear(); }
            crate::terminal::set_synced(self.terms.values().filter(|t| synced.contains(&t.address))
                .map(|t| (t.address.clone(), t.view.read(cx).sync_handle())).collect());
            synced.clone()
        };
        let shown_doc = state.shown.as_ref().unwrap_or(&state.doc);
        let camera = state.doc.camera;
        let motion = &state.motion.camera;
        let cam = |card: &canvas::Pane| canophy::pane_camera(motion, camera, card);
        let framed = |card: &canvas::Pane, element: AnyElement| {
            if card.pinned.is_some() { return element; }
            let (scale, shift) = canophy::picture(cam(card), camera);
            Picture::new(scale, shift, element).into_any_element()
        };
        let mut marquee_cells = state.marquee_cells.borrow_mut();
        let bounds = self.canvas_bounds();
        let viewport = bounds
            .map(|b| [f32::from(b.size.width), f32::from(b.size.height)])
            .unwrap_or([1200., 800.]);
        let maps = self.bounds.clone();
        let fitted = self.fitted().is_some();
        let bg = self.person.canvas_color.as_deref().unwrap_or("canvas");
        let panning = matches!(state.drag, Some((None, _)));
        // A locked canvas shows the not-allowed cursor while a pane is held to be moved.
        let (locked, pane_pressed) = (state.locked(), state.move_pointer_held());
        let view = cx.entity();
        let edges = self.wire_edges();
        let mut area = div()
            .id("canopy-canvas")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .bg(c(bg))
            .children(self.person.canvas_dots.then(|| dots::layer(camera, Tokens::of(cx).foreground)))
            .map(|d| match (&state.drag, state.space_down || state.hand) {
                (None | Some((Some(_), _)), true) => d.cursor(if state.locked() { CursorStyle::OperationNotAllowed } else { CursorStyle::OpenHand }),
                _ => d,
            })
            // Middle drag, or left drag with Space held, starts a camera pan.
            .capture_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, _, cx| {
                if (e.button == MouseButton::Left && this.canvas_state.wire.sticky)
                    || this.canvas_input_covered(e.position) || this.canvas_state.locked() { return; }
                // A press ends any camera motion; a gesture's end also shows mods the panes.
                this.rest_camera(cx);
                let state = &mut this.canvas_state;
                state.motion.camera = canophy::Motion::Rested;
                state.motion.velocity = [0.; 2];
                state.motion.sample = Some(std::time::Instant::now());
                if matches!(e.button, MouseButton::Middle | MouseButton::Navigate(_))
                    || (e.button == MouseButton::Left && (state.space_down || state.hand))
                {
                    state.selected.clear();
                    state.drag = Some((None, e.position));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |b, window, _| {
                        let mut maps = maps.borrow_mut();
                        // A fitted pane follows a new size in the next frame, which something must ask for.
                        if fitted && maps.get("canopy-canvas") != Some(&b) { window.request_animation_frame(); }
                        maps.insert("canopy-canvas".into(), b);
                        #[cfg(target_os = "macos")]
                        maps.insert("browser-canvas".into(), b);
                    },
                    move |b, _, window, _| {
                        // Pane hitboxes hide the area behind them, but window listeners still
                        // see gestures and drags that cross from one pane or surface to another.
                        let down = view.clone();
                        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture || e.button != MouseButton::Left
                                || !b.contains(&e.position) || down.read(cx).canvas_input_covered(e.position)
                            { return; }
                            down.update(cx, |this, cx| {
                                if this.wire_pick(e.position, window, cx) || this.enter_stepped(e, window, cx) {
                                    cx.stop_propagation();
                                }
                            });
                        });
                        let up = view.clone();
                        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture || e.button != MouseButton::Left { return; }
                            up.update(cx, |this, cx| {
                                this.release_number(e.position, cx);
                                if this.end_tile_swap(e.position, window, cx) || this.end_tile_drag(cx) {
                                    cx.stop_propagation();
                                } else if this.wire_release(e.position, window, cx) {
                                    cx.stop_propagation();
                                } else if this.canvas_state.marquee.is_some() {
                                    this.update_marquee(e.position, b, window.scale_factor(), true);
                                    this.canvas_state.marquee = None;
                                    let click = !this.canvas_state.pan_moved && b.contains(&e.position)
                                        && !this.canvas_input_covered(e.position);
                                    this.end_canvas_drag(cx);
                                    this.animate_camera(window, cx);
                                    if let Some(space) = click.then(|| this.space_at(e.position)).flatten() {
                                        this.activate_space_from_canvas(space, window, cx);
                                    }
                                    if this.canvas_state.tile.is_some() {
                                        cx.defer_in(window, |this, window, cx| this.tile_canvas(false, window, cx));
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                } else if this.canvas_state.resizing_pane() || this.canvas_state.move_pointer().is_some() {
                                    let grid = this.clicked_grid(e);
                                    this.end_canvas_drag(cx);
                                    this.canvas_changed(cx);
                                    if let Some(id) = grid { this.open_grid(&id, window, cx); }
                                    cx.stop_propagation();
                                    cx.notify();
                                }
                            });
                        });
                        let move_view = view.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture { return; }
                            move_view.update(cx, |this, cx| {
                                this.tools_near(e, b, cx);
                                if this.tile_drag_move(e, window, cx) {
                                    cx.stop_propagation();
                                    return;
                                }
                                if this.canvas_state.marquee.is_some() {
                                    if e.pressed_button == Some(MouseButton::Left) {
                                        if this.update_marquee(e.position, b, window.scale_factor(), false) {
                                            cx.notify();
                                        }
                                    } else {
                                        this.canvas_state.marquee = None;
                                        cx.notify();
                                    }
                                    cx.stop_propagation();
                                    return;
                                }
                                if b.contains(&e.position) && this.wire_pointer(e, cx) {
                                    cx.stop_propagation();
                                    return;
                                }
                                let resize = this.canvas_state.resizing_pane();
                                if e.pressed_button == Some(MouseButton::Left)
                                    && (resize || this.queue_canvas_move(e.position, window, cx))
                                {
                                    if resize { this.apply_resize(e.position, [0., 0.], window, cx); }
                                    let speed = this.edge_speed(e.position, b);
                                    let state = &mut this.canvas_state;
                                    if (resize || state.drag_live) && speed != [0., 0.] {
                                        let last = state.edge_drag.map_or_else(std::time::Instant::now, |(_, last)| last);
                                        state.edge_drag = Some((e.position, last));
                                        this.layout_frame(window, cx);
                                    } else {
                                        state.edge_drag = None;
                                    }
                                    cx.stop_propagation();
                                } else if e.pressed_button.is_none() && (resize || this.canvas_state.move_pointer().is_some()) {
                                    this.end_canvas_drag(cx);
                                    this.canvas_changed(cx);
                                    cx.notify();
                                }
                            });
                        });
                        let exit = view.clone();
                        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && exit.read(cx).canvas_state.edge_drag.is_some() {
                                exit.update(cx, |this, _| this.canvas_state.edge_drag = None);
                            }
                        });
                        let pinch = view.clone();
                        window.on_mouse_event(move |e: &PinchEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture && b.contains(&e.position)
                                && !pinch.read(cx).canvas_input_covered(e.position)
                                && !pinch.read(cx).content_owns_pinch(e.position)
                            {
                                pinch.update(cx, |this, cx| this.canvas_pinch(e, window, cx));
                            }
                        });
                        let wheel = view.clone();
                        window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
                            if !b.contains(&e.position) || wheel.read(cx).canvas_input_covered(e.position) { return; }
                            // Capture before inactive panes can scroll. Bubble after eligible children,
                            // so a terminal that owns keyboard focus can scroll its own output. Content
                            // that owns the wheel keeps it even when it does not stop it (a list scrolls
                            // without stopping) or is at its edge, so the pane never pans as it scrolls.
                            let claim = match phase {
                                DispatchPhase::Capture => wheel.read(cx).claims_wheel(e),
                                DispatchPhase::Bubble => wheel.read(cx).wheel_pane_owner(e.position) != Some(canophy::Owner::Content),
                            };
                            if claim {
                                wheel.update(cx, |this, cx| this.canvas_wheel(e, window, cx));
                            }
                        });
                        if locked && (panning || pane_pressed) {
                            window.set_window_cursor_style(CursorStyle::OperationNotAllowed);
                        } else if panning {
                            window.set_window_cursor_style(CursorStyle::ClosedHand);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(self.wire_layer(viewport, false, &edges))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let origin = this
                    .bounds
                    .borrow()
                    .get("canopy-canvas")
                    .map(|b| b.origin)
                    .unwrap_or_default();
                let p = window.mouse_position() - origin;
                let point = this
                    .canvas_state
                    .doc
                    .camera
                    .to_world([f32::from(p.x), f32::from(p.y)]);
                for path in paths.paths() {
                    this.open_preview(json!({"path":path,"point":point}), true, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    if this.wire_menu(e.position, window, cx) { cx.stop_propagation(); return; }
                    let origin = this
                        .bounds
                        .borrow()
                        .get("canopy-canvas")
                        .map(|b| b.origin)
                        .unwrap_or_default();
                    let point = this.canvas_state.doc.camera.to_world([
                        f32::from(e.position.x - origin.x),
                        f32::from(e.position.y - origin.y),
                    ]);
                    let space = this.space_at(e.position);
                    let machine = space
                        .as_deref()
                        .and_then(|s| this.model.space(s))
                        .and_then(|s| s.machine.clone());
                    this.open_menu(
                        MenuTab::CanvasEmpty,
                        json!({"point":point,"space":space,"machine":machine}),
                        Some(e.position),
                        window,
                        cx,
                    );
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                // Reached only on empty canvas: panes, space cards and controls stop propagation.
                // A click takes the keyboard back to the canvas; dragging draws a selection box
                // (Shift adds to the selection). Space+drag, middle drag and scrolling pan.
                // A double-click fits every pane, and another one goes back (`canvas.fit_all`).
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    if this.wire_click(e.position, window, cx) { return; }
                    if !this.canvas_state.mode { this.leave_entered(window, cx); }
                    this.canvas_state.mode = true;
                    this.focus.focus(window, cx);
                    if e.click_count == 2 {
                        // A locked canvas has nothing to fit.
                        if !this.canvas_state.locked() { this.canvas_command("canvas.fit_all", window, cx); }
                        return;
                    }
                    let base = if e.modifiers.shift { this.canvas_state.selected.clone() } else { vec![] };
                    this.canvas_state.selected = base.clone();
                    this.canvas_state.marquee = Some(Marquee { start: e.position, area: [0.; 4], base });
                    this.canvas_state.pan_moved = false;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                // The button came up outside the window: end any drag instead of panning on hover.
                if e.pressed_button.is_none()
                    && matches!(this.canvas_state.drag, Some((None, _)))
                {
                    this.end_canvas_drag(cx);
                    this.canvas_changed(cx);
                    cx.notify();
                    return;
                }
                let Some((None, previous)) = this.canvas_state.drag else { return };
                let d = [
                    f32::from(e.position.x - previous.x),
                    f32::from(e.position.y - previous.y),
                ];
                let now = std::time::Instant::now();
                let dt = this.canvas_state.motion.sample.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(0.016).max(0.001);
                this.canvas_state.motion.velocity = [d[0]/dt, d[1]/dt];
                this.canvas_state.motion.sample = Some(now);
                this.camera_gesture(window, cx);
                this.canvas_state.step(canophy::Intent::Pan(d));
                this.canvas_state.pan_moved = true;
                this.canvas_state.drag.as_mut().unwrap().1 = e.position;
                this.camera_changed(cx);
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.end_canvas_drag(cx);
                    this.animate_camera(window, cx);
                    cx.notify();
                }),
            )
            // A press may have entered a pane. Reconcile after the event so its drag has ended.
            .capture_any_mouse_up(cx.listener(|this, _: &MouseUpEvent, window, cx| {
                if this.canvas_state.tile.is_some() && this.canvas_state.marquee.is_none() {
                    cx.defer_in(window, |this, window, cx| this.tile_canvas(false, window, cx));
                }
            }));
        // Middle and the side buttons pan; any of them ending the pan.
        for button in [MouseButton::Middle, MouseButton::Navigate(NavigationDirection::Back), MouseButton::Navigate(NavigationDirection::Forward)] {
            area = area.on_mouse_up(button, cx.listener(|this, _, window, cx| {
                this.end_canvas_drag(cx);
                this.animate_camera(window, cx);
                cx.notify();
            }));
        }
        // Home shows each space as a card; double-click it (or Enter) to go inside.
        for space in shown_doc.spaces.iter().filter(|_| shown_doc.room.is_none() && state.fit.is_none()) {
            if self.model.spaces.iter().any(|s| s.id == space.space && root_space(s)) {
                continue;
            }
            let id = space.space.clone();
            let menu_id = id.clone();
            let label = self.model.space(&id).map(|s| self.model.space_name(s, &home())).unwrap_or_default();
            let inside: Vec<_> = shown_doc.panes.iter().filter(|c| c.terminal().is_some() && c.space.as_ref() == Some(&id))
                .map(|c| self.live.get(&c.id).unwrap_or(&Value::Null)).collect();
            let working = inside.iter().filter(|r| canvas_agent(r) && r["status"] == "working").count();
            let blocked = inside.iter().any(|r| canvas_agent(r) && r["status"] == "blocked");
            let summary = match (inside.len(), working) {
                (0, _) => "Empty".to_owned(),
                (n, 0) => format!("{n} terminal{}", if n == 1 { "" } else { "s" }),
                (n, w) => format!("{n} terminal{} · {w} working", if n == 1 { "" } else { "s" }),
            };
            // The card scales like a pane; its name above it keeps its screen size, as in Figma.
            let ([x, y, sw, sh], scale) = canophy::layout::surface(camera, space.rect);
            marquee_cells.insert(id.clone(), [x, y, sw, sh]);
            let selected = state.selected.contains(&id);
            let rename_id = id.clone();
            let color = c(&space.color.name());
            // Like a Figma frame: the name sits above a rounded box tinted with the space's color.
            let name = div()
                .id(SharedString::from(format!("space-label-{id}")))
                .absolute().top(px(-24.)).left_0().w_full().h(px(20.))
                .tooltip(path_tooltip(label.to_string(), &self.model.space(&id).map(|s| s.folder.clone()).unwrap_or_default()))
                .flex().items_center().gap(px(6.))
                .text_size(px(12.)).text_color(c(if selected { "foreground" } else { "muted-foreground" }))
                .child(div().flex_none().size(px(8.)).rounded_full().bg(color))
                .child(div().flex_1().min_w_0().truncate().map(|d| {
                    if let Some((editing, input, _)) = &state.rename {
                        if *editing == Rename::Space(id.clone()) { return d.child(gpui_base::Input::new(input)); }
                    }
                    d.child(label)
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    // Double-click the name to rename, as in Figma; the box's double-click goes inside.
                    if e.click_count == 2 {
                        this.rename_canvas(Rename::Space(rename_id.clone()), window, cx);
                        cx.stop_propagation();
                    }
                }));
            area = area.child(ScaledPane::new(scale,
                div()
                    .id(SharedString::from(format!("space-card-{id}")))
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(sw))
                    .h(px(sh))
                    .rounded(wpx(ui::RADIUS_LG))
                    .border_1()
                    .border_color(if selected { c("ring") } else { color.opacity(0.35) })
                    .bg(color.opacity(self.person.space_fill))
                    .p(wpx(12.))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .child(name)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(wpx(6.))
                            .text_size(wpx(12.))
                            .text_color(c("muted-foreground"))
                            .when(blocked, |d| d.child(StatusDot::new(Status::NeedsUser)))
                            .child(summary),
                    )
                    .capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                        if e.keystroke.key == "escape" && this.canvas_state.rename.is_some() {
                            this.canvas_state.rename = None;
                            this.focus.focus(window, cx);
                            cx.stop_propagation(); cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                            if this.canvas_state.rename.as_ref().is_some_and(|(editing, _, _)| *editing == Rename::Space(id.clone())) {
                                cx.stop_propagation(); return;
                            }
                            if e.click_count == 2 {
                                this.go_room(Some(id.clone()), window, cx);
                                cx.stop_propagation(); return;
                            }
                            if e.modifiers.shift {
                                if this.canvas_state.selected.contains(&id) { this.canvas_state.selected.retain(|s| s != &id); }
                                else { this.canvas_state.selected.push(id.clone()); }
                            } else { this.canvas_state.selected = vec![id.clone()]; }
                            this.begin_layout();
                            this.canvas_state.shown = Some(this.canvas_state.doc.clone());
                            this.canvas_state.space_drag = Some((id.clone(), false, e.position));
                            this.activate_space_from_canvas(id.clone(), window, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                            this.open_menu(MenuTab::CanvasSpace, json!({"id":menu_id}), Some(e.position), window, cx);
                            cx.stop_propagation();
                        }),
                    ),
            ));
        }
        // Every pane kind joins one z-sorted list, so overlapping panes stack the same whatever they are.
        // A rename's input is its own view: typing notifies it, not this window, so no pane replays meanwhile.
        let renaming = state.rename.is_some();
        let mut drawn: Vec<((bool, bool, u64), AnyElement)> = Vec::new();
        let mut drawn_sims = vec![];
        let mut drawn_pages = vec![];
        // An expanded browser fills the canvas area: no other pane is drawn.
        for card in shown_doc.panes.iter().filter(|p| state.browser_tab.is_none() && shown_doc.shown(p) && canophy::visible(camera, p.rect, viewport)
            && !state.hides(p)) {
            let element = match &card.kind {
                // Drawn by the terminal path below.
                canvas::Kind::Terminal { .. } => continue,
                canvas::Kind::File { path, .. } => {
                    self.preview_card(card, path, cam(card), cx)
                }
                canvas::Kind::Image { path } => self.image_card(card, path, cam(card), cx),
                canvas::Kind::Visual { path, .. } => {
                    drawn_pages.extend(self.page_key(&card.id));
                    self.visual_card(card, path, cam(card), cx)
                }
                canvas::Kind::Pdf { path, .. } => {
                    let Some(element) = self.pdf_card(card, path, cam(card), cx) else { continue };
                    element
                }
                canvas::Kind::Browser { .. } => {
                    drawn_pages.extend(self.page_key(&card.id));
                    let layout = canophy::layout(cam(card), card);
                    let number = self.header_number(&card.id, cx);
                    let row = self.browser_header(&card.id, browser::Host::Pane, layout.body_world[0], number, cx);
                    let body = self.browser_body(card, layout, cx);
                    self.pane_card(card, "icons/globe.svg".into(), String::new(), String::new(), Some(HeaderExtra::Whole(row)), body, cam(card), cx)
                }
                canvas::Kind::Mod { .. } => {
                    let name = card.mod_name().unwrap();
                    let (icon, title, body) = if let Some(hint) = self.folders.get(name).and_then(|f| f.hint.pane.as_ref()) {
                        let slot = format!("pane:{}", card.id);
                        let view = self.render_slot(&slot, cx);
                        // An editor scrolls itself; its edges fade like any scrolling pane's.
                        let fades = self.slot_editor(&slot, cx).map(|editor| edge_fades(Tokens::of(cx).surfaces.pane.background,
                            move |cx| { let editor = editor.read(cx); (-editor.scroll_offset().y, editor.max_scroll()) }));
                        (SharedString::from(hint.icon.clone()), hint.label.clone(), div().relative().size_full().text_size(px(settings::ui_font_size())).child(view).children(fades).into_any_element())
                    } else {
                        ("icons/x.svg".into(), card.kind_name().to_owned(), div().p(wpx(12.)).text_color(c("muted-foreground")).child(format!("Mod {name} is not installed")).into_any_element())
                    };
                    self.pane_card(card, icon, title, String::new(), None, body, cam(card), cx)
                }
                canvas::Kind::Sim { .. } => {
                    drawn_sims.push(card.id.clone());
                    let (title, detail) = self.sim_title(card, cx);
                    let body = self.sim_card_body(card, canophy::layout(cam(card), card), cx);
                    self.pane_card(card, "icons/smartphone.svg".into(), title, detail, self.sim_switch(card, cx).map(HeaderExtra::Trailing), body, cam(card), cx)
                }
            };
            marquee_cells.insert(card.id.clone(), canophy::layout(camera, card).screen);
            let element = framed(card, element);
            drawn.push((canvas_paint_order(state, card), element));
        }
        // A docked simulator is drawn while its tab is the panel's active one.
        drawn_sims.extend(state.active_panel_pane().filter(|id| state.doc.panes.iter().any(|p| p.id == *id && p.sim().is_some())).map(str::to_owned));
        // A live simulator streams only while its pane is drawn.
        #[cfg(target_os = "macos")]
        self.show_sims(&drawn_sims, cx);
        // A resting page that leaves sight is checked once for media still playing.
        self.watch_pages(&drawn_pages, cx);
        let cards: HashMap<_, _> = shown_doc
            .panes
            .iter()
            .filter(|card| {
                card.terminal().is_some() && shown_doc.shown(card)
                    && !state.hides(card)
                    && canvas::view_allows(
                    &state.doc.view,
                    self.live
                        .get(&card.id)
                        .is_some_and(canvas_agent) || self.paused_agent(card).is_some(),
                )
            })
            .map(|card| (card.id.as_str(), (card, card.rect.array())))
            .collect();
        let shown: Vec<_> = cards
            .values()
            .filter(|(_, rect)| canophy::visible(camera, *rect, viewport))
            .map(|(card, rect)| {
                let mut card = (*card).clone();
                card.rect = (*rect).into();
                card
            })
            .collect();
        let mut shown = shown;
        shown.sort_by_key(|c| c.z);
        for card in shown {
            let addr = card.id.clone();
            let drag_addr = addr.clone();
            let rec = self.live.get(&addr).unwrap_or(&Value::Null);
            let paused = self.paused_agent(&card).map(|saved| json!({"program":crate::programs::saved_program(&saved.program)}));
            // Terminal panes scale with their world rect.
            let layout = canophy::layout(cam(&card), &card);
            marquee_cells.insert(card.id.clone(), canophy::layout(camera, &card).screen);
            let [x, y, sw, sh] = layout.screen;
            let popped = state.popped.contains_key(&addr);
            let is_synced = synced.contains(&addr);
            let frame = self.pane_look(&addr, is_synced);
            let radii = self.pane_radii(&addr, cx);
            // Drawn last, over the body, so it rounds its own corners.
            let mark = frame.cell_tint(px(settings::ui_font_size() * layout.scale));
            let (_, bottom) = canophy::layout::terminal_header();
            let (icon, tint) = program_icon(paused.as_ref().unwrap_or(rec));
            let (header, mut watch) = self.terminal_pane_header(&card, layout.header, cx);
            let mut header = header.capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" && this.canvas_state.rename.as_ref().is_some_and(|(t, _, _)| matches!(t, Rename::Tab(_))) {
                    this.canvas_state.rename = None;
                    this.focus.focus(window, cx);
                    cx.stop_propagation(); cx.notify();
                }
            }));
            let menu_addr = addr.clone();
            header = header.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.open_card_menu(&menu_addr, e.position, window, cx);
                    cx.stop_propagation();
                }),
            );
            let header = header.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.canvas_state.pan_moved = false;
                    this.raise_pane(&drag_addr, window, cx);
                    this.begin_layout();
                    if e.modifiers.shift {
                        if this.canvas_state.selected.contains(&drag_addr) { this.canvas_state.selected.retain(|id|id!=&drag_addr); }
                        else { this.canvas_state.selected.push(drag_addr.clone()); }
                    } else if !this.canvas_state.selected.contains(&drag_addr) { this.canvas_state.selected = vec![drag_addr.clone()]; }
                    if !this.canvas_state.locked() {
                        this.canvas_state.drag = Some((Some(drag_addr.clone()), e.position));
                    }
                    cx.stop_propagation();
                    this.leave_for(&drag_addr, window, cx);
                    this.canvas_state.mode = true;
                    this.focus.focus(window, cx);
                    if e.click_count == 2 {
                        // Double-click enters the cell: its terminal takes the keyboard.
                        this.canvas_state.selected = vec![drag_addr.clone()];
                        this.canvas_state.drag = None;
                        this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
                        return;
                    }
                    if let Some(p) = this.model.pane_of(&addr) {
                        this.model.focus_pane(&p);
                        if this.model.active.as_deref() != this.canvas_state.active_dock_space() {
                            this.sync(window, cx);
                        }
                    }
                    this.focus.focus(window, cx);
                    cx.notify();
                }),
            );
            // A pane whose terminal is elsewhere says where, over an empty body.
            let note: Option<(&str, &str, Vec<(&'static str, &'static str, Value)>)> = if popped {
                Some(("In its own window", "This terminal is popped out", vec![
                    ("Show window", "panel.open", json!({"terminal":card.id})), ("Bring back", "panel.bring_back", json!({"terminal":card.id}))]))
            } else {
                paused.as_ref().map(|_| ("Paused session", "Resume where you left off", vec![("Resume", "canvas.resume", json!({"pane":card.id}))]))
            };
            // The terminal is drawn at the pane's scale; `sync_panes` gave it its grid.
            let slot = cell_slot(&card.id);
            let live = self.terms.get(&slot);
            watch.extend(live.map(|t| t.view.entity_id()));
            let (select_addr, mode_addr) = (card.id.clone(), card.id.clone());
            let body = div()
                .id(SharedString::from(format!("canvas-body-{}", card.id)))
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .capture_any_mouse_down(cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    let placement = if this.canvas_state.locked() {
                        canophy::Placement::Tiled
                    } else {
                        canophy::Placement::Canvas { entered: this.canvas_state.entered() == Some(mode_addr.as_str()) }
                    };
                    let owner = canophy::press_owner(placement);
                    if e.button == MouseButton::Left && owner == canophy::Owner::Canvas {
                        this.raise_pane(&mode_addr, window, cx);
                        this.leave_for(&mode_addr, window, cx);
                        this.canvas_state.mode = true;
                        this.focus.focus(window, cx);
                        if e.click_count == 2 {
                            this.canvas_state.selected = vec![mode_addr.clone()];
                            this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
                        } else {
                            if e.modifiers.shift {
                                if this.canvas_state.selected.contains(&mode_addr) { this.canvas_state.selected.retain(|k| k != &mode_addr); }
                                else { this.canvas_state.selected.push(mode_addr.clone()); }
                            } else if !this.canvas_state.selected.contains(&mode_addr) { this.canvas_state.selected = vec![mode_addr.clone()]; }
                            if !this.canvas_state.locked() {
                                this.begin_layout();
                                this.canvas_state.pan_moved = false;
                                this.canvas_state.drag = Some((Some(mode_addr.clone()), e.position));
                            }
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    if this.canvas_state.locked() {
                        if this.canvas_state.entered() != Some(&select_addr) {
                            this.focus_canvas_pane(select_addr.clone(), window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                    // The terminal took the focus; the cell is the one selected, and the canvas does not pan.
                    // A synced pane keeps the selection, or typing into it would end sync input.
                    if !this.canvas_state.synced.borrow().contains(&select_addr) { this.canvas_state.selected = vec![select_addr.clone()]; }
                    this.raise_pane(&select_addr, window, cx);
                    if let Some(p) = this.model.pane_of(&select_addr) {
                        this.model.focus_pane(&p);
                        if this.model.active.as_deref() != this.canvas_state.active_dock_space() {
                            this.sync(window, cx);
                        }
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(match live {
                    Some(t) => shown_terminal(&t.view, cx),
                    None => div().size_full().rounded_bl(px(layout.inner_radius(radii[3]) * layout.scale)).rounded_br(px(layout.inner_radius(radii[2]) * layout.scale))
                        .bg(crate::terminal::hsla(crate::vt::theme().bg)).into_any_element(),
                });
            let replay = (!renaming).then(|| Replay { id: format!("pane-{}", card.id).into(), rev: self.pane_rev, watch });
            drawn.push((canvas_paint_order(state, &card), framed(&card, ScaledPane::new(layout.scale, div()
                .id(SharedString::from(format!("canvas-cell-{}", card.id)))
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(sw))
                .h(px(sh))
                .text_size(rems(1.))
                .map(|d| rounded(d, radii))
                .map(|d| self.as_cell(d, &card.id, cx))
                .map(|d| Self::paint_pane(d, frame, layout.scale, cx))
                .overflow_hidden()
                .flex()
                .flex_col()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children((layout.header > 0.).then_some(header))
                .when(bottom, |d| d.flex_col_reverse())
                .child(div().relative().flex().flex_1().min_h_0().w_full()
                    .child(body.when(paused.is_some(), |d| d.opacity(0.3)))
                    .when_some(note, |d, (title, detail, buttons)| {
                        d.child(div().absolute().inset_0().flex().items_center().justify_center()
                            .child(div().flex().flex_col().items_center().gap(wpx(6.)).p(wpx(10.))
                                .rounded(wpx(self.canvas_corner_radius(cx))).bg(c("surface")).occlude()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(icon_element(&icon, tint, wpx(22.), c("foreground")))
                                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(c("foreground")).child(title))
                                .child(div().text_size(wpx(12.)).text_color(c("muted-foreground")).child(detail))
                                .child(div().flex().gap(wpx(6.)).children(buttons.into_iter().map(|(label, command, args)| {
                                    annotate::annotation_text_button(label, None).cursor_pointer()
                                        .on_click(cx.listener(move |this, _, window, cx| this.run(command, args.clone(), window, cx)))
                                })))))
                    }))
                .children(self.resize_zones(&card, &layout, cx))
                .children(mark.map(|d| rounded(d, radii))))
                .replay(replay).into_any_element())));
        }
        // Each kept grid's sheet lies just under its own panes, and its lines just over them.
        let (mut layers, lines): (Vec<_>, Vec<_>) = self.kept_sheets(shown_doc, viewport, cx).into_iter().unzip();
        layers.extend(drawn);
        layers.extend(lines);
        layers.sort_by_key(|(z, _)| *z);
        area = area.children(self.tile_sheet(cx));
        for (_, pane) in layers { area = area.child(pane); }
        area = area.children(self.tile_dividers(cx));
        area = area.children(self.tile_sheet_edge(cx));
        area = area.children(shown_doc.panes.iter().filter(|pane| shown_doc.shown(pane))
            .filter_map(|pane| self.tile_ring(&pane.id, canophy::layout(cam(pane), pane).screen, cx)));
        area = area.children(self.tile_drop_preview(cx));
        if !shown_doc.panes.iter().any(|p| shown_doc.shown(p))
            && (state.doc.room.is_some() || self.model.spaces.iter().all(|s| root_space(s)))
        {
            area = area.children(self.empty_hints(cx));
        }
        area = area.child(self.wire_layer(viewport, true, &edges));
        if let Some(Marquee { area: [x, y, w, h], .. }) = &state.marquee {
            area = area.child(div().absolute().left(px(*x)).top(px(*y)).w(px(*w)).h(px(*h))
                .border_1().border_color(c("ring")).bg(c("ring").opacity(0.08)));
        }
        let controls = self.wire_handles(cx);
        let panes = shown_doc.panes.iter().filter(|pane| shown_doc.shown(pane) && !state.hides(pane))
            .filter_map(|pane| self.pane_screen_bounds(pane)).collect();
        [area.into_any_element(), chrome::Layer { controls, panes, placed: state.chrome.clone(), bounds: self.bounds.clone() }.into_any_element()]
    }

    /// An open tab: a file under its header, or a docked pane under its own.
    fn file_page(&self, cx: &mut Context<Self>) -> Div {
        let state = &self.canvas_state;
        let bounds = self.bounds.clone();
        let width = bounds.borrow().get("canvas-panel").map_or(800., |b| f32::from(b.size.width));
        let panel = div().debug_selector(|| "canvas-panel".into())
            .child(canvas(move |b, _, _| { bounds.borrow_mut().insert("canvas-panel".into(), b); }, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            .relative().size_full().overflow_hidden().flex().flex_col();
        let docked = state.file.as_ref().and_then(canvas::PanelTab::pane).and_then(|id| self.docked_panel(id, cx));
        if let Some((header, body)) = docked {
            return panel.child(header).child(div().flex().flex_col().flex_1().min_h_0().w_full().child(body));
        }
        let plan = match state.file.as_ref() {
            Some(canvas::PanelTab::File { path, role: canvas::FileRole::Plan, .. }) => Some(path),
            _ => None,
        };
        let plan_preview = plan.filter(|path| state.shown_mode(&FileHost::Panel, path) == FileMode::Preview);

        let root = self.panel_space().map(|s| s.folder.clone());
        let path = state.file_path().map(String::as_str).or(root.as_deref()).unwrap_or("");
        let header = if plan.is_some() {
            String::new()
        } else {
            match file_view::file_access(Path::new(path)) {
                file_view::FileAccess::ReadOnly(file_view::ReadOnly::Branch { branch, rel }) =>
                    format!("{branch} · read-only · {}", rel.replace('/', " / ")),
                file_view::FileAccess::Editable | file_view::FileAccess::ReadOnly(file_view::ReadOnly::Transcript) =>
                    canvas::breadcrumb(path, root.as_deref().filter(|r| Path::new(path).starts_with(r)).or(Some(&home()))),
            }
        };
        // The header's icon tools, left to right: what the design shows. A narrow panel folds them
        // into More, so the file's path keeps its room. Every other action is a More row only.
        let mut menu_only: Vec<helper_bar::BarAction> = Vec::new();
        let mut tools: Vec<helper_bar::BarAction> = Vec::new();
        let previewable = state.file_path().filter(|path| file_view::can_preview(Path::new(path)));
        if let Some(path) = previewable.filter(|_| plan_preview.is_some()) {
            let mut action = file_view::mode_action(path, FileMode::Preview, None);
            (action.icon, action.label) = ("mods/workspace-chrome/square-pen.svg".into(), "Edit plan".into());
            tools.push(action);
        }
        // Preview and Source of one file. A plan's way to its source is Edit plan, above.
        let modes = previewable.filter(|_| plan.is_none()).map(|path| {
            let shown = state.shown_mode(&FileHost::Panel, path);
            let path = path.clone();
            let pick = self.act(cx, move |this, ix: usize, window, cx| {
                let mode = if ix == 0 { FileMode::Preview } else { FileMode::Source };
                this.run("file.mode", json!({"path":path,"mode":mode}), window, cx);
            });
            ai_elements::Segments::new("panel-file-modes", usize::from(shown == FileMode::Source))
                .item("Preview").item("Source").on_pick(pick).flex_none()
        });
        if let Some(path) = state.file_path() {
            let find = helper_bar::BarAction { icon: "icons/search.svg".into(), label: "Find".into(), command: "file.find".into(), args: json!({"path":path}) };
            if modes.is_some() { menu_only.push(find) } else { tools.push(find) }
        }
        if let Some(path) = state.file_path().filter(|path| cfg!(target_os = "macos") && preview_external_path(Path::new(path))) {
            menu_only.push(helper_bar::BarAction { icon: "icons/external-link.svg".into(), label: "Open in Preview".into(), command: "preview.external".into(), args: json!({"path":path}) });
        }
        if state.file_path().is_some() {
            menu_only.push(helper_bar::BarAction { icon: "mods/workspace-chrome/pin.svg".into(), label: "Move to canvas".into(), command: "panel.to_canvas".into(), args: json!({}) });
        }
        // A plan's header keeps its room for the decision and Send all.
        let ask = state.file_path().filter(|_| plan.is_none() && modes.is_none() && width >= 520.).cloned();
        let folded = if width < 520. || plan.is_some() { std::mem::take(&mut tools) } else { Vec::new() };
        // A local file tab's name is a ghost field: a hover tint, a border once clicked.
        let renamable = state.file.as_ref().filter(|tab| matches!(tab, canvas::PanelTab::File { role: canvas::FileRole::Doc, .. }))
            .and_then(canvas::PanelTab::file).filter(|path| file_view::file_access(Path::new(path.as_str())) == file_view::FileAccess::Editable
                && self.panel_space().is_none_or(|space| space.machine.is_none()))
            .cloned();
        let header = match &renamable {
            Some(_) => header.rsplit_once(" / ").map_or(String::new(), |(parent, _)| format!("{parent} /")),
            None => header,
        };
        let name_field = renamable.map(|path| self.file_name_field(path, cx));
        // Who this file's comments go to, chosen in More. A plan under review goes with its decision.
        let commented = state.file_path().map(|path| if plan.is_some() { crate::comments::Target::Plan(path.into()) } else { crate::comments::Target::File(path.into()) })
            .filter(|target| state.has_comments(target))
            .filter(|_| plan_preview.is_none_or(|path| !self.plan_reviews.contains_key(path)));
        // The design's crumbs: the folders quiet, then the file.
        let faint = ai_elements::Tokens::of(cx).faint;
        let chevron = || svg().path("icons/chevron-right.svg").size(ai_elements::u(13.)).flex_none().text_color(faint);
        let mut parts: Vec<&str> = header.trim_end_matches(" /").split(" / ").filter(|part| !part.is_empty()).collect();
        let current = if name_field.is_some() { None } else { parts.pop() };
        let mut crumbs = div().id("panel-file-hint").flex().items_center().gap(ai_elements::u(6.)).min_w_0().overflow_hidden().whitespace_nowrap();
        for (ix, part) in parts.iter().enumerate() {
            if ix > 0 { crumbs = crumbs.child(chevron()); }
            crumbs = crumbs.child(div().min_w_0().truncate().text_color(faint).child(part.to_string()));
        }
        if let Some(current) = current {
            if !parts.is_empty() { crumbs = crumbs.child(chevron()); }
            crumbs = crumbs.child(div().flex_none().max_w_full().truncate().child(current.to_owned()));
        } else if !parts.is_empty() {
            crumbs = crumbs.child(chevron());
        }
        let floats = ai_elements::Tokens::of(cx).surfaces.panel.gap > 0.;
        let height = if floats { 44. } else { 38. };
        let panel = panel.child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(ai_elements::u(6.))
                .pl(ai_elements::u(18.))
                .pr(ai_elements::u(10.))
                .min_h(ai_elements::u(height))
                .flex_none()
                .text_size(ai_elements::u(13.))
                .line_height(ai_elements::u(18.))
                .child(crumbs)
                .children(name_field)
                .child(div().flex_1())
                .children(plan_preview.and_then(|path| self.plan_changes_button(path, cx)))
                .children(plan_preview.and_then(|path| self.plan_decision(path, cx)))
                .children(modes)
                .when_some(ask, |d, path| {
                    let ask = self.act(cx, move |this, (): (), window, cx| this.run("chat.draft", json!({"text": format!("@{path} ")}), window, cx));
                    d.child(ai_elements::Button::new("panel-ask").variant(ai_elements::Variant::Ghost).size(ai_elements::ButtonSize::Sm).has_icon()
                        .child(ai_elements::Icon::new("icons/quote.svg")).child("Ask about file").on_click(move |_, window, cx| ask((), window, cx)))
                })
                .children(tools.into_iter().map(|action| {
                    let (command, args) = (action.command.clone(), action.args.clone());
                    panel_button(SharedString::from(format!("panel-tool-{}", action.command)), action.icon, c("muted-foreground"), c("hover"))
                        .aria_label(action.label.clone())
                        .tooltip(strip_tooltip(action.label.to_string(), Some(&action.command)))
                        .on_click(cx.listener(move |this, _, window, cx| this.run(&command, args.clone(), window, cx)))
                }))
                .child(panel_button("panel-more", "icons/ellipsis.svg", c("muted-foreground"), c("hover"))
                    .aria_label("More")
                    .tooltip(strip_tooltip("More".into(), None))
                    .debug_selector(|| "panel-more".into())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let on = mods::shared("files.auto_save").and_then(|v| v.as_bool()).unwrap_or(true);
                        let mut items: Vec<Item> = folded.iter().chain(&menu_only).map(|a| Item::new(a.label.to_string(), &a.command, a.args.clone()).icon(a.icon.to_string(), true)).collect();
                        if !items.is_empty() { items.push(Item::heading("")); }
                        if let Some(path) = this.canvas_state.file_path().cloned() {
                            // An agent transcript is read, not edited.
                            if file_kind(Path::new(&path)) != FileKind::Word && file_view::file_access(Path::new(&path)) == file_view::FileAccess::Editable {
                                items.push(Item::new("Edit here", "panel.editor", json!({"choice":"here","path":path})).icon("mods/workspace-chrome/square-pen.svg", true));
                                items.extend(this.panel_editors().into_iter().map(|e|
                                    Item::new(format!("Open in {}", e.name), "panel.editor", json!({"choice":e.key,"path":path})).icon(e.icon, e.tint)));
                            }
                            items.push(Item::new("Copy path", "file.copy_path", json!({"path": path})).icon("icons/copy.svg", true));
                            items.push(Item::new("Reveal in Finder", "file.reveal", json!({"path": path})));
                        }
                        // The list of installed editors is read again for the next time.
                        this.check_editors(window, cx);
                        if let Some(target) = &commented {
                            let (pane, home, _) = this.comment_context(target);
                            let chosen = this.comment_recipient(target, None).ok().map(|to| to.0);
                            let agents = this.ranked_agents(pane.as_deref(), home.as_deref());
                            if !agents.is_empty() { items.push(Item::heading("Comments go to")); }
                            items.extend(agents.into_iter().map(|(address, _, row)| Item::new(row["name"].as_str().unwrap_or_default(), "canvas.pane_comment_target", json!({"target": target, "to": address}))
                                .icon(row["icon"].as_str().unwrap_or("icons/agent.svg"), row["tint"].as_bool().unwrap_or(true))
                                .checked(chosen.as_deref() == Some(address.as_str()))));
                            if chosen.is_some() || !items.is_empty() { items.push(Item::heading("")); }
                        }
                        items.push(Item::new("Auto save", "files.auto_save", json!({"on": !on})).checked(on));
                        this.open_list_menu(items, None, window, cx);
                    }))),
        );
        panel.children(state.file_path().map(|path| div().flex().flex_1().min_h_0().child(self.file_body(path, FileHost::Panel, cx))))
    }
}

/// The width of one shortcut hint row: two columns and the gap.
const HINTS_WIDTH: f32 = 332.;

const TAB_INSET: f32 = 12.;

/// Space left of the bar's Home tab: macOS traffic lights sit there, except in full screen.
fn bar_inset(macos: bool, fullscreen: bool) -> f32 {
    if macos && !fullscreen { 76. } else { TAB_INSET }
}

/// How long a plain wheel pan keeps owning the wheel after its last event (covers momentum).
const WHEEL_GESTURE: Duration = Duration::from_millis(150);

/// Screen pixels per second to pan while dragging within 32 pixels of an edge.
fn edge_pan(pointer: Point<Pixels>, bounds: Bounds<Pixels>) -> canophy::Point {
    if !bounds.contains(&pointer) { return [0., 0.]; }
    full_speed([pointer_ramp(pointer.x, bounds.left(), bounds.right()), pointer_ramp(pointer.y, bounds.top(), bounds.bottom())])
}

/// -1..1 along one axis: toward 1 as `at` nears `start`, toward -1 as it nears `end`.
fn pointer_ramp(at: Pixels, start: Pixels, end: Pixels) -> f32 {
    let ramp = |distance: Pixels| (1. - f32::from(distance) / 32.).max(0.);
    ramp(at - start) - ramp(end - at)
}

/// A direction scaled so its strongest pull pans 900 screen px per second.
fn full_speed([x, y]: canophy::Point) -> canophy::Point {
    let speed = 900. / x.hypot(y).max(1.);
    [x * speed, y * speed]
}

/// Screen pixels per second to pan while a dragged `rect` touches or passes an edge of `bounds`:
/// a quarter speed on contact, full speed 36 px past it. On an axis where the pane covers both
/// edges, a push would never end, so the pointer near an edge pans instead, as in `edge_pan`.
fn edge_push(rect: Bounds<Pixels>, bounds: Bounds<Pixels>, pointer: Point<Pixels>) -> canophy::Point {
    let push = |over: Pixels| if over < px(0.) { 0. } else { (0.25 + f32::from(over) / 48.).min(1.) };
    let axis = |before: Pixels, after: Pixels, at: Pixels, start: Pixels, end: Pixels| {
        if before >= px(0.) && after >= px(0.) { pointer_ramp(at, start, end) } else { push(before) - push(after) }
    };
    full_speed([
        axis(bounds.left() - rect.left(), rect.right() - bounds.right(), pointer.x, bounds.left(), bounds.right()),
        axis(bounds.top() - rect.top(), rect.bottom() - bounds.bottom(), pointer.y, bounds.top(), bounds.bottom()),
    ])
}

/// A pane's eight resize grips inside its frame (`size`, screen px), each with its zone and
/// `[x, y, w, h]` from the frame's inner top-left. Overlay chrome: the same screen size at
/// every zoom, and none when the pane is too small to grab (`GRIP_MIN`). The browser mask
/// leaves these same rects to GPUI.
pub(super) fn grip_rects([w, h]: canophy::Point) -> Vec<((i8, i8), canophy::Rect)> {
    if w < GRIP_MIN || h < GRIP_MIN { return vec![]; }
    let (edge, corner) = (GRIP_EDGE, GRIP_CORNER);
    let thick = |other: i8| if other == 0 { edge } else { corner };
    // Along one axis: start and length for this zone side, `across` being the other side's zone.
    let span = |side: i8, across: i8, len: f32| match side { -1 => (0., thick(across)), 1 => (len - thick(across), thick(across)), _ => (corner, len - 2. * corner) };
    [(-1i8, -1i8), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)].into_iter().map(|zone| {
        let ((x, gw), (y, gh)) = (span(zone.0, zone.1, w), span(zone.1, zone.0, h));
        (zone, [x, y, gw, gh])
    }).collect()
}

/// A pane's resize edges and corners, in screen px at every zoom (overlay chrome).
pub(super) const GRIP_EDGE: f32 = 8.;
pub(super) const GRIP_CORNER: f32 = 12.;
/// Below this screen size (either side) a pane shows no resize grips: they would cover it.
pub(super) const GRIP_MIN: f32 = 48.;

/// Panes paint by z, with pinned panes over every canvas pane.
fn canvas_paint_order(state: &State, pane: &canvas::Pane) -> (bool, bool, u64) {
    let (pinned, z) = paint_order(pane);
    (pinned, state.tile.as_ref().is_some_and(|tile| tile.contains(&pane.id)), z)
}

pub(super) fn paint_order(p: &canvas::Pane) -> (bool, u64) { (p.pinned.is_some(), p.z) }

/// Whether the wheel with these modifiers zooms the canvas (Cmd on macOS, Ctrl elsewhere).
fn wheel_zooms(m: Modifiers) -> bool {
    if cfg!(target_os = "macos") { m.platform } else { m.control }
}

fn gesture_ended(phase: TouchPhase) -> bool {
    matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled)
}

/// Whether the canvas takes a wheel event before the cell under it: always when zooming, and
/// for a plain wheel while a pan that began on the canvas last moved less than `WHEEL_GESTURE` ago.
fn wheel_claimed(zoom: bool, last_pan: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    zoom || last_pan.is_some_and(|t| now.saturating_duration_since(t) < WHEEL_GESTURE)
}

impl AppWindow {
    fn claims_wheel(&self, e: &ScrollWheelEvent) -> bool {
        wheel_claimed(wheel_zooms(e.modifiers), self.canvas_state.wheel_pan_at, std::time::Instant::now())
            || (gesture_ended(e.touch_phase) && self.canvas_state.wheel_zoom.is_some())
            || self.wheel_pane_owner(e.position) == Some(canophy::Owner::Canvas)
    }

    /// Law 10 for the pane under the pointer on this canvas: None over empty canvas. A popped-out
    /// pane's placeholder here is not its content, so it pans.
    fn wheel_pane_owner(&self, position: Point<Pixels>) -> Option<canophy::Owner> {
        let pane = self.canvas_pane_at(position)?;
        // Annotating is being in the page: the wheel scrolls it.
        if self.canvas_state.annotations.get(&pane.id).is_some_and(|a| a.takes_wheel()) { return Some(canophy::Owner::Content); }
        Some(match self.placement(&pane.id) {
            canophy::Placement::Popped => canophy::Owner::Canvas,
            at => canophy::wheel_owner(at),
        })
    }
}

/// What a boxed pane adds to its header.
pub(super) enum HeaderExtra {
    /// Shown after the path.
    Trailing(AnyElement),
    /// The whole header, in place of the number, title and buttons: a browser's row.
    Whole(Stateful<Div>),
}

/// Whether the core has answered for this machine's layout (with a document, or that it has none).
/// Before that the model has no spaces, and pruning would wipe every saved space card; `sync`
/// runs again when the answer arrives.
fn core_layout_answered(slot: Option<&crate::mirror_sync::Slot>) -> bool {
    slot.is_some_and(|s| s.document.is_some() || s.read_attempted)
}

/// The overlay id of the "Tile view is on" toast, so a second one is not opened while it shows.
const TILE_LOCKED_TOAST: &str = "tile-locked";

fn window_size(window: &Window) -> canophy::Point {
    let s = window.viewport_size();
    [f32::from(s.width), f32::from(s.height)]
}

/// The window slot of an expanded cell's terminal view.
pub(super) fn cell_slot(addr: &str) -> String {
    format!("{CELL_SLOT}{addr}")
}
pub(super) const CELL_SLOT: &str = "canvas:";

/// Hover labels use the window-owned tooltip, including the current key binding when present.
/// The margin around a strip tooltip's pill.
const TOOLTIP_MARGIN: f32 = 4.;

/// The tab row's bottom edge in window coordinates, measured as it paints.
struct StripBottom(Pixels);
impl Global for StripBottom {}

/// Hangs a tooltip 1 px below the tab row, whether its button is a full-height tab or a
/// smaller icon. GPUI places a tooltip right under the element it belongs to (its anchor), so
/// the pill is padded down by the difference.
struct PinnedTooltip(AnyView, Pixels);
impl Render for PinnedTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pt(self.1).child(self.0.clone())
    }
}

fn pin_below_strip(view: AnyView, window: &mut Window, cx: &mut App) -> AnyView {
    let Some(StripBottom(bottom)) = cx.try_global::<StripBottom>().map(|b| StripBottom(b.0)) else { return view; };
    let top = window.tooltip_anchor().map_or(window.mouse_position().y + px(1.), |anchor| anchor.bottom());
    let pad = (bottom + px(1.)) - top - px(TOOLTIP_MARGIN);
    cx.new(|_| PinnedTooltip(view, pad.max(Pixels::ZERO))).into()
}

/// A tooltip for a tab row button: `strip_tooltip`, pinned just below the row.
pub(super) fn top_strip_tooltip(label: String, command: Option<&str>) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
    let tooltip = strip_tooltip(label, command);
    move |window, cx| {
        let view = tooltip(window, cx);
        pin_below_strip(view, window, cx)
    }
}

/// A tooltip's label, the shortcut beside it, and under it a path in muted text.
struct StripTooltip(SharedString, Option<SharedString>, Option<SharedString>);
impl Render for StripTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_base::Tooltip::new("strip-tooltip").m(px(TOOLTIP_MARGIN)).px(px(8.)).py(px(4.))
            .rounded(px(6.)).bg(c("popover")).text_color(c("foreground")).text_size(px(12.))
            .child(gpui_base::v_flex().gap(px(2.))
                .child(gpui_base::h_flex().gap(px(8.)).child(self.0.clone())
                    .when_some(self.1.clone(), |d, key| d.child(div().text_color(c("muted-foreground")).child(key))))
                .when_some(self.2.clone(), |d, path| d.child(div().text_color(c("muted-foreground")).child(path))))
    }
}
pub(super) fn strip_tooltip(label: String, command: Option<&str>) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
    let command = command.map(str::to_owned);
    move |_, cx| {
        let key = command.as_deref().and_then(|command| action_key(&crate::keys::listing(), command));
        cx.new(|_| StripTooltip(label.clone().into(), key.map(Into::into), None)).into()
    }
}

/// A name with its folder or file path under it, home shown as `~`. Every path hover uses this.
pub(super) fn path_tooltip(label: String, path: &str) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
    let path = (!path.is_empty()).then(|| SharedString::from(home_relative(path, &home())));
    move |_, cx| cx.new(|_| StripTooltip(label.clone().into(), None, path.clone())).into()
}

/// `path_tooltip`, pinned just below the tab row like `top_strip_tooltip`.
pub(super) fn top_strip_path_tooltip(label: String, path: &str) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
    let tooltip = path_tooltip(label, path);
    move |window, cx| {
        let view = tooltip(window, cx);
        pin_below_strip(view, window, cx)
    }
}

/// The folder of the file at `path`, as its pane's header shows it.
fn header_folder(path: &Path) -> String {
    home_relative(&path.parent().unwrap_or(path).to_string_lossy(), &super::home())
}

/// `path` with a leading `home` folder written as `~`.
fn home_relative(path: &str, home: &str) -> String {
    match Path::new(path).strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) if !home.is_empty() => format!("~/{}", rest.display()),
        _ => path.to_owned(),
    }
}

fn action_key(keys: &[(String, String, String)], command: &str) -> Option<String> {
    action_binding(keys, command).map(|k| crate::keys::pretty(&k))
}

/// Prefer the binding used while navigating the canvas.
fn action_binding(keys: &[(String, String, String)], command: &str) -> Option<String> {
    keys.iter().filter(|(_, _, action)| {
        if action == command { return true; }
        if !action.starts_with('{') { return false; }
        let Ok(value) = serde_json::from_str::<serde_json::Map<String, Value>>(action) else { return false };
        let Ok((name, args)) = (crate::keys::CommandBinding { value }).command() else { return false };
        let Some(args) = args.as_object() else { return false };
        if let Some((wanted, arg)) = command.split_once(':') {
            name == wanted && args.len() == 1 && crate::commands::find(wanted)
                .and_then(|cmd| cmd.args.first()).is_some_and(|first| args.get(first.name).and_then(Value::as_str) == Some(arg))
        } else {
            name == command && args.is_empty()
        }
    }).min_by_key(|(section, _, _)| match section.as_str() { "canvas-mode" => 0, "canvas" => 1, "global" => 2, _ => 3 })
        .map(|(_, key, _)| key.clone())
}

/// A 24 px plain icon button for canvas and panel controls.
fn panel_button(id: impl Into<SharedString>, icon: impl Into<SharedString>, fg: Hsla, hover: Hsla) -> Stateful<Div> {
    let id = id.into();
    div()
        .id(id.clone())
        .group(id.clone())
        .role(gpui::Role::Button)
        .size(wpx(24.))
        .flex_none()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .flex()
        .items_center()
        .justify_center()
        .rounded(wpx(ui::RADIUS_SM))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(svg().path(icon).size(wpx(14.)).text_color(fg).group_hover(id, |s| s.text_color(c("foreground"))))
}

/// What a terminal is called on its header, panel tab and quote row: a name the
/// person gave it, else a quick command's name (docs/site/content/quick-commands.md),
/// else an agent's program name ("Claude Code"), else "terminal" for a shell,
/// else the command's basename ("uv"), never its flags. An agent's own title is
/// left out so the name is stable, including before the agent reports.
fn terminal_label(given: Option<&str>, rec: &Value) -> String {
    if given.is_none() {
        if let Some(name) = crate::quick_command::quick_command(&rec["labels"]) {
            return name.to_owned();
        }
    }
    let program = &rec["program"];
    let key = program["key"].as_str().unwrap_or_default();
    let shown = program["name"].as_str().unwrap_or_default();
    let generic = |s: &str| s.is_empty() || s == "shell" || s == "terminal" || s == key || s == shown;
    if let Some(name) = given.or(rec["name"].as_str()).map(str::trim).filter(|s| !generic(s)) {
        return name.to_owned();
    }
    if crate::programs::agent_program(program) || canvas_agent(rec) {
        return if shown.is_empty() { "agent" } else { shown }.to_owned();
    }
    if program["shell"] == true {
        return if shown.is_empty() { "terminal" } else { shown }.to_owned();
    }
    let mut argv: Vec<&str> = rec.pointer("/foreground/argv").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    // The app's launch wrapper (`zsh -lic '"$@"; exec "$0" -li' zsh <cmd>...`, see programs::resolve) names <cmd>.
    if argv.len() > 4 && argv[2].contains("\"$@\"") { argv.drain(..4); }
    match argv.first().and_then(|a| a.rsplit('/').next()).filter(|b| !b.is_empty()) {
        Some(base) => base.to_owned(),
        None if shown.is_empty() => "terminal".into(),
        None => shown.to_owned(),
    }
}

/// A program's icon and whether to draw it in one color (`tint`) or its own colors.
fn program_icon(rec: &Value) -> (String, bool) {
    if crate::quick_command::quick_command(&rec["labels"]).is_some() {
        return ("icons/zap.svg".into(), true);
    }
    let program = &rec["program"];
    let fallback = if canvas_agent(rec) { "icons/agent.svg" } else { "icons/shell.svg" };
    (program["icon"].as_str().unwrap_or(fallback).to_owned(), program["tint"].as_bool().unwrap_or(true))
}

/// Tinted glyphs are one-color masks; brand icons keep their colors as images.
fn icon_element(icon: &str, tint: bool, size: impl Into<gpui::Length> + std::marker::Copy, color: Hsla) -> AnyElement {
    if tint {
        svg().path(SharedString::from(icon.to_owned())).size(size).flex_none().text_color(color).into_any_element()
    } else {
        img(icon.to_owned()).size(size).flex_none().into_any_element()
    }
}

/// The hook can run a moment before the core reports the agent in the foreground.
const INTEGRATION_SLACK: std::time::Duration = std::time::Duration::from_secs(5);

fn live_agent_key(rec: &Value) -> Option<&str> {
    if rec["state"] != "live" || !crate::programs::agent_program(&rec["program"]) { return None; }
    rec["program"]["key"].as_str()
}

/// Whether a core record is an agent: its program is one, or it reports an agent status. A plain
/// shell is not, though it also has `$HC_TERMINAL_ID`.
pub(super) fn is_agent(rec: &Value) -> bool { canvas_agent(rec) || crate::programs::agent_program(&rec["program"]) }

fn canvas_agent(rec: &Value) -> bool {
    rec["program"]["agent"] == true
        || rec["status"]
            .as_str()
            .is_some_and(|s| matches!(s, "idle" | "working" | "blocked" | "done"))
}

/// The argv that starts what a live cell runs: its program's `run` among the startable agents (None for a plain shell).
fn like_run(rec: &Value, startable: &[Value]) -> Option<Vec<String>> {
    let key = rec["program"]["key"].as_str()?;
    let entry = startable.iter().find(|e| e["key"] == key)?;
    serde_json::from_value(entry["run"].clone()).ok()
}

/// Whether an agent runs without one of the flags its `run` in programs.json always has. Only for
/// a plain start: a subcommand (`codex exec`) is left to the check after its first turn.
fn lacks_run_flag(rec: &Value, startable: &[Value]) -> bool {
    let Some(run) = like_run(rec, startable) else { return false };
    let argv: Vec<String> = rec.as_object().and_then(super::running_argv).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    let Some((program, args)) = argv.split_first() else { return false };
    let named = |path: &str| std::path::Path::new(path).file_name().map(|n| n.to_owned());
    run.first().is_some_and(|first| named(first) == named(program)) && args.first().is_none_or(|a| a.starts_with('-'))
        && run[1..].iter().any(|flag| !args.contains(flag))
}

/// The space a cell belongs to; unkept children have no pane, so they share their ancestor's.
fn cell_space<'a>(model: &'a model::Model, live: &HashMap<String,Value>, terminal: &str) -> Option<&'a model::Space> {
    let mut address = terminal;
    for _ in 0..=live.len() {
        if let Some(space) = model.pane_of(address).and_then(|p|model.space_of(&p)) { return Some(space); }
        address = live.get(address)?["parent"].as_str()?;
    }
    None
}

/// The space on this machine whose folder holds `folder`: the deepest one, `current` on a tie.
fn folder_space<'a>(model: &'a model::Model, folder: &Path, current: Option<&str>) -> Option<&'a model::Space> {
    model.spaces.iter()
        .filter(|space| space.machine.is_none() && !root_space(space) && !space.folder.is_empty() && folder.starts_with(&space.folder))
        .max_by_key(|space| (Path::new(&space.folder).components().count(), Some(space.id.as_str()) == current))
}

/// The spaces shown in the spaces strip, in order (`canvas.space:N` counts these).
pub(super) fn strip_spaces(model: &model::Model) -> Vec<String> {
    model.spaces.iter().filter(|s| !root_space(s)).map(|s| s.id.clone()).collect()
}

/// The space ctrl-tab enters: the most recent other one (`back`: the oldest), among `ids`.
pub(super) fn recent_space(recent: &[String], ids: &[String], current: Option<&String>, back: bool) -> Option<String> {
    let mut known: Vec<&String> = recent.iter().filter(|r| ids.contains(r) && Some(*r) != current).collect();
    known.extend(ids.iter().filter(|i| !recent.contains(i) && Some(*i) != current));
    if back { known.last() } else { known.first() }.map(|s| (*s).clone())
}

/// The home "Canvas" space holds root terminals; it has no frame on the canvas.
pub(super) fn root_space(s: &model::Space) -> bool {
    s.name == "Canvas" && s.folder == home() && s.machine.is_none()
}

/// Why a plan is being opened. A review or edit is recorded only after its tab is open,
/// so the caller says it is starting.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlanIntent { Show, Review, Edit }

/// What the user can do with a plan under review, the header button's own action first. With
/// comments the button sends them, so none are dropped by habit. Codex's hook cannot approve,
/// and its chooser cannot take an edited plan.
fn plan_actions(codex: bool, commented: bool, edited: bool) -> Vec<(&'static str, PlanReviewAction)> {
    use PlanReviewAction::{Accept, AcceptWithComments, RequestChanges};
    let changes = ("Request changes", RequestChanges(None));
    match (codex, commented) {
        (true, _) if edited => vec![changes],
        (true, true) => vec![changes, ("Continue in Codex", Accept)],
        (true, false) => vec![("Continue in Codex", Accept), changes],
        (false, true) => vec![("Approve with comments", AcceptWithComments), ("Approve without comments", Accept), changes],
        (false, false) => vec![("Approve", Accept), changes],
    }
}

/// Where a plan is already open.
#[derive(Debug, PartialEq, Eq)]
enum OpenPlan {
    /// A panel tab, holding this pane.
    Tab { tab: canvas::PanelTab, pane: String },
    /// A plan pane on the canvas with no tab.
    Card(String),
}

/// The open copy of the plan at canonical `path`.
fn open_plan(doc: &canvas::Document, path: &str) -> Option<OpenPlan> {
    let tab = doc.panel.tabs.iter().find_map(|tab| match tab {
        canvas::PanelTab::File { path: open, role: canvas::FileRole::Plan, pane_id: Some(pane), .. }
            if open == path && doc.panes.iter().any(|p| p.id == *pane) => Some(OpenPlan::Tab { tab: tab.clone(), pane: pane.clone() }),
        canvas::PanelTab::File { .. } | canvas::PanelTab::Pane(_) => None,
    });
    tab.or_else(|| doc.panes.iter()
        .find(|pane| is_plan(pane, path))
        .map(|pane| OpenPlan::Card(pane.id.clone())))
}

/// Whether `pane` shows the plan at canonical `path`.
fn is_plan(pane: &canvas::Pane, path: &str) -> bool {
    matches!(&pane.kind, canvas::Kind::File { path: open, role: canvas::FileRole::Plan } if open == path)
}

fn preview_source(path: &str) -> std::io::Result<String> {
    let text = canvas::read_preview(Path::new(path))?;
    Ok(match file_kind(Path::new(path)) {
        FileKind::Jsonl => numbered_code(&text),
        FileKind::Word => numbered_code(&text),
        FileKind::Markdown | FileKind::Html | FileKind::Text | FileKind::Svg | FileKind::Image | FileKind::Pdf => text,
    })
}

fn numbered_code(text: &str) -> String {
    text.lines()
        .enumerate()
        .map(|(i, line)| format!("    {:>4}  {line}", i + 1))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod preview_tests {
    #[test]
    fn transcripts_wait_for_the_file_and_keep_agent_markup_literal() {
        let path = std::env::temp_dir().join(format!("canopy-transcript-preview-{}.jsonl", std::process::id()));
        let path = path.to_str().unwrap();
        assert_eq!(super::preview_source(path).unwrap_err().kind(), std::io::ErrorKind::NotFound);
        std::fs::write(path, serde_json::json!({"type":"assistant","message":{"content":"![image](https://example.com)\n<script>run()</script>"}}).to_string()).unwrap();
        let text = super::preview_source(path).unwrap();
        assert!(text.contains("![image](https://example.com)"));
        assert!(text.lines().all(|line| line.starts_with("    ")));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn numbered_code_keeps_markdown_literal() {
        assert_eq!(
            super::numbered_code("```\n![image](https://example.com)\n\nend"),
            "       1  ```\n       2  ![image](https://example.com)\n       3  \n       4  end"
        );
        assert_eq!(super::numbered_code(""), "");
    }
}

fn format_quote(quote: &Value, cwd: Option<&str>) -> String {
    if quote["kind"] == "browser" { return browser::format_quote(quote, cwd); }
    let path = std::path::Path::new(quote["path"].as_str().unwrap_or_default());
    let display = cwd.and_then(|cwd| path.strip_prefix(cwd).ok()).unwrap_or(path);
    let mut header = format!("@{}", display.display());
    if let Some(body) = viewer_quote(quote, &header) { return with_message(quote, body); }
    if let Some(start) = quote["start"].as_u64() {
        header.push_str(&format!(":{start}"));
        if let Some(end) = quote["end"].as_u64().filter(|end| *end != start) { header.push_str(&format!("-{end}")); }
    }
    let text = quote["text"].as_str().unwrap_or_default().trim_end_matches(['\r', '\n']);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    // An image (a sim pane's annotation) is the file and what it shows, not a code block.
    let body = if ["png", "jpg", "jpeg"].iter().any(|e| ext.eq_ignore_ascii_case(e)) {
        format!("{header}\n{text}")
    } else if ext.eq_ignore_ascii_case("md") {
        format!("{header}\n{}", text.split('\n').map(|line| format!("> {line}")).collect::<Vec<_>>().join("\n"))
    } else { format!("{header}\n```{ext}\n{text}\n```") };
    with_message(quote, body)
}

/// Appends the quote's optional message after a blank line.
fn with_message(quote: &Value, body: String) -> String {
    match quote["message"].as_str().map(str::trim).filter(|m| !m.is_empty()) {
        Some(message) => format!("{body}\n\n{message}"),
        None => body,
    }
}

fn preview_external_path(path: &Path) -> bool {
    path.is_absolute() && matches!(file_kind(path), FileKind::Pdf | FileKind::Image)
}

/// The quote body for image and PDF panes (`kind` set), after the `@path` header.
fn viewer_quote(quote: &Value, header: &str) -> Option<String> {
    let text = quote["text"].as_str().unwrap_or_default().trim_end_matches(['\r', '\n']);
    match quote["kind"].as_str()? {
        "pdf" => Some(format!("{header} page {}\n{}", quote["page"].as_u64().unwrap_or_default(), text.split('\n').map(|line| format!("> {line}")).collect::<Vec<_>>().join("\n"))),
        "image-region" => {
            let r = |i: usize| quote["region"][i].as_u64().unwrap_or_default();
            Some(format!("{header} region {},{} {}x{} {}", r(0), r(1), r(2), r(3), quote["crop"].as_str().unwrap_or_default()))
        }
        "image" => Some(header.to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod quote_tests {
    use super::format_quote;
    use serde_json::json;
    #[test]
    fn formats_viewer_quotes_with_their_source_location() {
        let pdf = json!({"kind":"pdf","path":"/work/a.pdf","page":2,"text":"first\nsecond"});
        assert_eq!(format_quote(&pdf, Some("/work")), "@a.pdf page 2\n> first\n> second");
        let mut region = json!({"kind":"image-region","path":"/work/a.png","region":[2,3,4,5],"crop":"/tmp/crop.png"});
        assert_eq!(format_quote(&region, Some("/work")), "@a.png region 2,3 4x5 /tmp/crop.png");
        region["message"] = json!("  explain this  ");
        assert_eq!(format_quote(&region, None), "@/work/a.png region 2,3 4x5 /tmp/crop.png\n\nexplain this");
        assert_eq!(format_quote(&json!({"kind":"image","path":"/work/a.png","text":"a.png"}), Some("/work")), "@a.png");
    }

    #[test]
    fn quote_sources_and_format() {
        assert_eq!(format_quote(&json!({"path":"/a.md","text":"a","pane":"p1"}), None), "@/a.md\n> a");
        let code = json!({"path":"/work/a.rs","text":"fn main() {}\n  x","start":12,"end":13});
        assert_eq!(format_quote(&code, Some("/work")), "@a.rs:12-13\n```rs\nfn main() {}\n  x\n```");
        assert_eq!(format_quote(&json!({"path":"/work/a.md","text":"hello\nworld","start":2,"end":3}), None), "@/work/a.md:2-3\n> hello\n> world");
        assert_eq!(format_quote(&json!({"path":"/a.md","start":12,"end":12,"text":"a\n"}), None), "@/a.md:12\n> a");
        assert_eq!(format_quote(&json!({"path":"/a.md","text":"a","message":"  why?\n"}), None), "@/a.md\n> a\n\nwhy?");
        assert_eq!(format_quote(&json!({"path":"/a.md","text":"a","message":" "}), None), "@/a.md\n> a");
        assert_eq!(format_quote(&json!({"path":"/t/s.png","text":"Annotated screenshot","message":"fix this"}), None), "@/t/s.png\nAnnotated screenshot\n\nfix this");
    }
}

#[cfg(test)]
mod layout_answer_tests {
    use super::core_layout_answered;
    use crate::mirror_sync::Slot;
    #[test]
    fn space_cards_wait_for_the_cores_answer_even_when_it_has_no_layout() {
        assert!(!core_layout_answered(None));
        assert!(!core_layout_answered(Some(&Slot::default())), "a slow core start must not prune");
        let mut tried = Slot::default();
        tried.read_attempted = true;
        assert!(core_layout_answered(Some(&tried)), "an unavailable layout still lets the canvas sync");
    }
}

#[cfg(test)]
mod input_tests {
    use super::{AppWindow, FileHost, FileMode, PlanReviewAction, WHEEL_GESTURE, edge_pan, edge_push, wheel_claimed};
    use gpui::{Context, Window};
    use std::path::Path;
    use super::super::tests::{in_own_process, open_window, running_alone};
    use gpui::{Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, PinchEvent, ScrollDelta,
        ScrollWheelEvent, TestAppContext, TouchPhase, VisualTestContext, point, px, size};
    use serde_json::json;
    use std::time::Instant;
    use crate::{canophy, canvas};


    #[test]
    fn a_pan_in_progress_keeps_the_wheel_until_it_goes_quiet() {
        let t = Instant::now();
        assert!(!wheel_claimed(false, None, t), "a fresh plain wheel belongs to the cell under it");
        assert!(wheel_claimed(true, None, t), "zoom always belongs to the canvas");
        assert!(wheel_claimed(false, Some(t), t + WHEEL_GESTURE / 2));
        assert!(!wheel_claimed(false, Some(t), t + WHEEL_GESTURE));
    }

    #[test]
    fn edge_pan_ramps_toward_each_canvas_edge() {
        let bounds = Bounds::new(point(px(10.), px(20.)), size(px(200.), px(200.)));
        let pan = |x, y| edge_pan(point(px(x), px(y)), bounds);
        assert_eq!(pan(110., 120.), [0., 0.]);
        assert_eq!(pan(42., 120.), [0., 0.]);
        assert_eq!(pan(26., 120.), [450., 0.]);
        assert_eq!(pan(209., 120.), [-871.875, 0.]);
        assert_eq!(pan(110., 20.), [0., 900.]);
        assert_eq!(pan(110., 204.), [0., -450.]);
        assert_eq!(pan(9., 120.), [0., 0.]);
        let [x, y] = pan(10., 20.);
        assert!((x.hypot(y) - 900.).abs() < 0.001);
    }

    #[test]
    fn edge_push_starts_when_a_pane_touches_an_edge() {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(400.), px(300.)));
        let push = |x, y| edge_push(Bounds::new(point(px(x), px(y)), size(px(100.), px(80.))), bounds, point(px(200.), px(150.)));
        assert_eq!(push(150., 100.), [0., 0.]);
        assert_eq!(push(1., 100.), [0., 0.]);
        assert_eq!(push(0., 100.), [225., 0.]);
        assert_eq!(push(-36., 100.), [900., 0.]);
        assert_eq!(push(300., 100.), [-225., 0.]);
        assert_eq!(push(150., 256.), [0., -900.]);
        // A pane past both side edges, more on one side, does not push either way: across
        // that axis the pointer near an edge decides, as in a plain drag.
        let wide = Bounds::new(point(px(-60.), px(100.)), size(px(480.), px(80.)));
        assert_eq!(edge_push(wide, bounds, point(px(200.), px(150.))), [0., 0.]);
        assert_eq!(edge_push(wide, bounds, point(px(392.), px(150.))), [-675., 0.]);
        // The other axis still pushes on contact.
        let tall_wide = Bounds::new(point(px(-60.), px(0.)), size(px(480.), px(80.)));
        assert_eq!(edge_push(tall_wide, bounds, point(px(200.), px(40.))), [0., 225.]);
    }

    const WHEEL: &str = "window::canvas_view::input_tests::wheel_over_panes";
    const RESIZE: &str = "window::canvas_view::input_tests::resize_over_panes";

    #[test]
    fn canvas_gestures_respect_the_entered_terminal() { in_own_process(WHEEL); }

    #[test]
    fn pane_edges_can_shrink_and_drag_past_the_view() { in_own_process(RESIZE); }

    pub(super) fn panes(cx: &mut TestAppContext) -> (Entity<AppWindow>, &mut VisualTestContext) {
        let (view, cx) = open_window(cx, "canvas-input", "", json!({"id":"root","type":"canvas"}));
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| {
            this.model.add_space("root", "Canvas", &super::super::home(), crate::model::Tab::new("tab1", "", "pane1", "t1"));
            this.live.insert("t1".into(), json!({"state":"live", "pid":1}));
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[400,250]},"rect":[100,120,400,250],"z":1},
                {"id":"p1","kind":"image","props":{"path":"/missing.png"},"rect":[560,350,300,180],"z":0}
            ])).unwrap();
            this.canvas_state.mode = true;
            this.sync(window, cx);
            cx.notify();
        });
        cx.run_until_parked();
        (view, cx)
    }

    const FOCUS: &str = "window::canvas_view::input_tests::pane_focus_by_address";

    #[test]
    fn pane_focus_takes_a_terminal_address() { in_own_process(FOCUS); }

    /// A helper card and a toast name a terminal by its address, which is its canvas pane's id.
    #[gpui::test]
    fn pane_focus_by_address(cx: &mut TestAppContext) {
        if !running_alone(FOCUS) { return; }
        let (view, cx) = panes(cx);
        for tiled in [false, true] {
            view.update_in(cx, |this, window, cx| {
                if tiled { this.tile_canvas(true, window, cx); }
                this.canvas_state.selected.clear();
                this.canvas_state.mode = true;
                this.surface.expanded = true;
                let reply = this.run_as("pane.focus", json!({"pane":"t1"}), true, window, cx);
                assert!(reply.get("error").is_none(), "tiled {tiled}: {reply}");
                assert_eq!(this.canvas_state.selected, ["t1"], "tiled {tiled}");
                assert!(!this.canvas_state.mode && !this.surface.expanded, "tiled {tiled}: entered, the chat no longer over it");
            });
            cx.run_until_parked();
        }
        view.update_in(cx, |this, window, cx| {
            let helper = crate::thread::Entry::Helper { pane: "t7".into(), name: "Haiku 2".into(), task: String::new() };
            this.chat.add(helper).unwrap();
            let reply = this.run_as("pane.focus", json!({"pane":"t7"}), true, window, cx);
            assert_eq!(reply["error"], "Haiku 2 has ended");
            assert_eq!(this.run_as("pane.focus", json!({"pane":"nope"}), true, window, cx)["error"], "no such pane");
        });
    }

    const NOTICE: &str = "window::canvas_view::input_tests::typed_notice_targets";

    #[test]
    fn typed_notices_send_copy_and_focus_the_target() { in_own_process(NOTICE); }

    #[gpui::test]
    fn typed_notice_targets(cx: &mut TestAppContext) {
        if !running_alone(NOTICE) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            let record = this.live.get_mut("t1").unwrap();
            record["name"] = json!("Codex");
            record["status"] = json!("idle");
            let reply = this.control(
                json!({"do":"notice.send","args":{"kind":"question","body":"Which branch?"}}),
                super::super::Source::Agent("t1".into()), window, cx,
            );
            let toast = |this: &AppWindow| this.copies[&this.overlays.last().unwrap().slot].inst.props.clone();
            assert_eq!(reply, json!({"sent":true}));
            let terminal = toast(this);
            assert_eq!(terminal["title"], "Codex has a question");
            assert_eq!(terminal["body"], "Which branch?");

            let reply = this.run_as("notice.send", json!({"kind":"failed","pane":"p1"}), true, window, cx);
            assert_eq!(reply, json!({"sent":true}));
            let pane = toast(this);
            assert_eq!(pane["title"], "missing.png stopped with an error");
            assert_eq!(this.run_as("notice.send", json!({"kind":"finished","pane":"p1"}), true, window, cx), json!({"sent":false}));

            for (toast, target) in [(pane, "p1"), (terminal, "t1")] {
                let action = &toast["action"];
                this.run(action["name"].as_str().unwrap(), action["args"].clone(), window, cx);
                assert_eq!(this.canvas_state.selected, [target]);
            }

            this.live.insert("t2".into(), json!({"state":"live","pid":2,"parent":"t1","name":"Helper"}));
            let reply = this.run_as("notice.send", json!({"kind":"note","pane":"t2","body":"Tests pass"}), true, window, cx);
            assert_eq!(reply, json!({"sent":true}));
            let action = &toast(this)["action"];
            this.run(action["name"].as_str().unwrap(), action["args"].clone(), window, cx);
            assert!(this.overlays.iter().any(|overlay| overlay.id == "terminal-peek"));
        });
    }

    const RENAMED: &str = "window::canvas_view::input_tests::renamed_terminal_in_the_list";

    #[test]
    fn a_renamed_terminal_is_listed_by_its_new_name() { in_own_process(RENAMED); }

    #[gpui::test]
    fn renamed_terminal_in_the_list(cx: &mut TestAppContext) {
        if !running_alone(RENAMED) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes.retain(|p| p.id == "t1");
            this.live.insert("t1".into(), json!({"state":"live","pid":1,"program":{"shell":true,"name":"zsh","key":"zsh"}}));
            let user = || crate::caller::Source::User(None);
            // Past the document check, which needs a core.
            this.dispatch("tab.rename", &json!({"id":"t1","name":"api"}), true, window, cx);
            let list = this.control(json!({"do":"canvas.pane_list","args":{"lines":0}}), user(), window, cx);
            assert_eq!(list["panes"][0]["name"], "api", "{list}");
            // A paused agent's header names the agent, not the shell that waits under it.
            let canvas::Kind::Terminal { agent, .. } = &mut this.canvas_state.doc.panes[0].kind else { unreachable!() };
            *agent = Some(canvas::SavedAgent { program: crate::programs::ProgramKey("claude".into()), session: None });
            let list = this.control(json!({"do":"canvas.pane_list","args":{"lines":0}}), user(), window, cx);
            assert_eq!(list["panes"][0]["name"], this.header_name(&this.canvas_state.doc.panes[0]), "{list}");
            assert_ne!(list["panes"][0]["name"], "api", "{list}");
        });
    }

    const KEYS: &str = "window::canvas_view::input_tests::keys_stay_with_the_canvas";

    #[test]
    fn a_terminal_takes_the_keyboard_only_once_entered() { in_own_process(KEYS); }

    /// A cell's view is its tab pane's too, and focusing that pane must not type canvas keys into it.
    #[gpui::test]
    fn keys_stay_with_the_canvas(cx: &mut TestAppContext) {
        if !running_alone(KEYS) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.model.add_space("other", "Other", "/tmp", crate::model::Tab::new("tab2", "", "pane2", "t2"));
            this.model.active = Some("root".into());
            this.live.insert("t2".into(), json!({"state":"live", "pid":2}));
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[400,250]},"space":"root","rect":[0,0,400,250],"z":1},
                {"id":"t2","kind":"terminal","props":{"size":[400,250]},"space":"other","rect":[0,0,400,250],"z":0}
            ])).unwrap();
            this.sync(window, cx);
        });
        cx.run_until_parked();
        let canvas_has_keys = |cx: &mut VisualTestContext| { cx.run_until_parked(); view.update_in(cx, |this, window, _| this.focus.is_focused(window)) };
        // A first visit also fits the view, so only a later one hands the keyboard on last.
        for space in ["other", "root", "other"] {
            view.update_in(cx, |this, window, cx| this.go_room(Some(space.into()), window, cx));
            assert!(canvas_has_keys(cx), "{space} opened in canvas mode");
        }
        view.update_in(cx, |this, window, cx| this.refocus_pane(window, cx));
        assert!(canvas_has_keys(cx), "a click on a mod block");
        view.update_in(cx, |this, window, cx| this.refocus(window, cx));
        assert!(canvas_has_keys(cx), "a click on a floating block");
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.selected = vec!["t2".into()];
            this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
        });
        cx.run_until_parked();
        let entered = |cx: &mut VisualTestContext| { cx.run_until_parked(); view.update_in(cx, |this, window, _| this.terms[&super::cell_slot("t2")].focus.is_focused(window)) };
        assert!(entered(cx));
        view.update_in(cx, |this, window, cx| this.refocus(window, cx));
        assert!(entered(cx), "an entered terminal keeps it");
    }

    const ASKS: &str = "window::canvas_view::input_tests::an_asking_agent";

    #[test]
    fn an_asking_agent_is_told_and_guarded_settings_always_ask() { in_own_process(ASKS); }

    #[gpui::test]
    fn an_asking_agent(cx: &mut TestAppContext) {
        if !running_alone(ASKS) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.live.insert("t1".into(), json!({"state":"live", "pid":1, "program":{"agent":true,"key":"claude"}, "labels":{"canopy.role":"orchestrator"}}));
            let mut ask = |this: &mut AppWindow, command: &str, args: serde_json::Value| {
                let (tx, rx) = std::sync::mpsc::channel();
                this.held_reply = Some(tx);
                let now = this.gate("t1", command, &args, window, cx);
                let dialog = this.overlays.last().map(|o| o.id.clone());
                (now, rx, dialog)
            };
            // A no: closing the dialog answers the waiting command.
            let (now, rx, dialog) = ask(this, "terminal.kill", json!({"terminal":"t1"}));
            assert!(now.unwrap()["asked"].is_string());
            assert_eq!(rx.try_recv().unwrap(), json!({"waiting": true}));
            let id = dialog.unwrap();
            this.close_overlay(&id, window, cx);
            let answer = rx.try_recv().unwrap();
            assert_eq!(answer["approved"], false);
            assert!(answer["error"].as_str().unwrap().contains("said no to terminal.kill on t1"));
        });
        view.update_in(cx, |this, window, cx| {
            // A yes with Always allow: the command's reply, and only that command is remembered.
            let (tx, rx) = std::sync::mpsc::channel();
            this.held_reply = Some(tx);
            this.gate("t1", "config.set", &json!({"key":"orchestrator.confirm","value":"never"}), window, cx).unwrap();
            let id = this.overlays.last().unwrap().id.clone();
            let _ = rx.try_recv();
            let run = json!({"command":"config.set", "args":{"key":"canvas.gap","value":12}, "ask": id, "dont_ask": true});
            let ran = this.run_as("orchestrator.run", run.clone(), true, window, cx);
            assert!(ran.get("error").is_none(), "{ran}");
            assert_eq!(rx.try_recv().unwrap()["approved"], true);
            assert_eq!(this.person.orchestrator_allow, [crate::tier::Allowed::try_from("config.set:canvas.gap".to_owned()).unwrap()]);
            assert!(this.run_as("orchestrator.run", run, true, window, cx)["error"].as_str().unwrap().contains("already answered"));
            // Neither that allowance nor `never` covers a guarded setting; `app.core` is never theirs.
            this.person.orchestrator_confirm = crate::tier::Confirm::Never;
            assert!(this.gate("t1", "config.set", &json!({"key":"orchestrator.confirm","value":"never"}), window, cx).unwrap()["asked"].is_string());
            assert!(this.gate("t1", "config.set", &json!({"key":"app.core","value":"/x"}), window, cx).unwrap()["error"].is_string());
            assert!(this.gate("t1", "config.set", &json!({"key":"canvas.gap","value":1}), window, cx).is_none());
        });
    }

    const OFF: &str = "window::canvas_view::input_tests::orchestrator_off";

    #[test]
    fn the_persons_commands_stay_theirs_with_the_orchestrator_off() { in_own_process(OFF); }

    #[gpui::test]
    fn orchestrator_off(cx: &mut TestAppContext) {
        if !running_alone(OFF) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.person.orchestrator_enabled = false;
            this.live.insert("t1".into(), json!({"state":"live", "pid":1, "program":{"agent":true,"key":"claude"}, "labels":{}}));
            let run = json!({"command":"app.quit", "args":{"argv":["sh"]}});
            for (name, args) in [("orchestrator.run", run), ("orchestrator.set", json!({"terminal":"t1"})), ("orchestrator.clear", json!(null)), ("canvas.close_focused", json!(null))] {
                let reply = this.control(json!({"do": name, "args": args}), crate::caller::Source::Agent("t1".into()), window, cx);
                assert!(reply["error"].as_str().is_some_and(|e| e.contains("only the user")), "{name}: {reply}");
            }
            // The rest is checked as it is with the orchestrator on.
            assert!(this.gate("t1", "terminal.kill", &json!({"terminal":"t9"}), window, cx).unwrap()["asked"].is_string());
            assert!(this.gate("t1", "terminal.kill", &json!({"terminal":"t1"}), window, cx).is_none());
            // A caller that is no agent is the person at a shell.
            assert!(this.gate("t9", "orchestrator.clear", &json!(null), window, cx).is_none());
        });
    }

    const OWN: &str = "window::canvas_view::input_tests::agent_rules";

    #[test]
    fn agents_are_free_on_their_own_and_ask_for_the_rest() { in_own_process(OWN); }

    #[gpui::test]
    fn agent_rules(cx: &mut TestAppContext) {
        if !running_alone(OWN) { return; }
        use crate::caller::Source;
        use serde_json::Value;
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes.retain(|p| p.id == "t1");
            this.canvas_state.doc.panes.push(serde_json::from_value(json!({"id":"t2","kind":"terminal","props":{"size":[400,250]},"rect":[600,120,400,250],"z":0})).unwrap());
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({"state":"live","cwd":"/work/app","program":{"agent":true,"key":"claude"},"labels":{}})); }
            // Sends one command as an agent, holding the reply as the socket does.
            let send = |this: &mut AppWindow, caller: &str, name: &str, args: Value, window: &mut Window, cx: &mut Context<AppWindow>| {
                let (tx, rx) = std::sync::mpsc::channel();
                this.held_reply = Some(tx);
                let now = this.control(json!({"do":name,"args":args}), Source::Agent(caller.into()), window, cx);
                this.held_reply = None;
                (now, rx)
            };
            let asks = |this: &AppWindow, caller: &str, name: &str, args: Value| this.may_run(caller, name, &args).map(|(_, ask)| ask);
            for (me, other) in [("t1", "t2"), ("t2", "t1")] {
                for (name, args) in [("canvas.pane_read", json!({"pane":other})), ("terminal.park", json!({"terminal":other})), ("quote.send", json!({"terminal":other,"text":"x"}))] {
                    assert_eq!(asks(this, me, name, args.clone()), Ok(true), "{me} {name}");
                    let own: Value = serde_json::from_str(&args.to_string().replace(other, me)).unwrap();
                    assert_eq!(asks(this, me, name, own), Ok(false), "{me} {name} own");
                }
            }
            assert!(this.asks.is_empty(), "checking asks nobody");
            // Without a name the handler would take the user's selection.
            for name in ["canvas.browser_reload", "terminal.paste"] {
                let (now, _) = send(this, "t1", name, json!({}), window, cx);
                assert!(now["error"].as_str().is_some_and(|e| e.contains("name the pane")), "{name}: {now}");
            }
            assert!(send(this, "t1", "canvas.close", json!({"terminals":["t1"],"dont_ask":true}), window, cx).0["error"].is_string());

            // What an agent opens is its own, and not the other's.
            let (opened, _) = send(this, "t1", "canvas.note_new", json!({}), window, cx);
            let note = opened["pane"].as_str().unwrap_or_else(|| panic!("{opened}")).to_owned();
            this.canvas_state.doc.wires.clear();
            assert_eq!(asks(this, "t1", "canvas.pane_read", json!({"pane":note})), Ok(false));
            assert_eq!(asks(this, "t2", "canvas.pane_read", json!({"pane":note})), Ok(true));
            // Opening a file another pane already shows would move that pane: it is a target.
            let file = std::env::temp_dir().join(format!("canopy-rules-{}.md", std::process::id()));
            std::fs::write(&file, "x").unwrap();
            let shown = json!({"kind":"file","path":file.to_str().unwrap()});
            assert_eq!(asks(this, "t1", "canvas.pane_new", shown.clone()), Ok(false));
            this.run_as("canvas.pane_new", shown.clone(), true, window, cx);
            assert_eq!(asks(this, "t1", "canvas.pane_new", shown), Ok(true));
            let _ = std::fs::remove_file(file);
            // A wire gives the pane, not the life of a terminal the agent did not start.
            assert!(this.canvas_state.doc.connect("t1", "t2"));
            assert_eq!(asks(this, "t2", "terminal.park", json!({"terminal":"t1"})), Ok(false));
            assert_eq!(asks(this, "t2", "terminal.kill", json!({"terminal":"t1"})), Ok(true));
            this.canvas_state.doc.wires.clear();

            // Asked, then a yes with Always allow: it runs, and only that is remembered.
            let before = this.canvas_state.doc.panes.iter().find(|p| p.id == "t2").unwrap().rect.array();
            let move_t2 = json!({"pane":"t2","x":100,"y":600});
            let (now, rx) = send(this, "t1", "canvas.pane_move", move_t2.clone(), window, cx);
            assert!(now["asked"].is_string(), "{now}");
            assert_eq!(rx.try_recv().unwrap(), json!({"waiting": true}));
            assert_eq!(this.canvas_state.doc.panes.iter().find(|p| p.id == "t2").unwrap().rect.array(), before);
            let id = this.overlays.last().unwrap().id.clone();
            let yes = json!({"command":"canvas.pane_move","args":move_t2,"ask":id,"dont_ask":true});
            assert!(this.run_as("orchestrator.run", yes, true, window, cx).get("error").is_none());
            assert_eq!(rx.try_recv().unwrap()["approved"], true);
            assert_ne!(this.canvas_state.doc.panes.iter().find(|p| p.id == "t2").unwrap().rect.array(), before);
            assert_eq!(this.person.agents_allow.iter().cloned().map(String::from).collect::<Vec<_>>(), ["claude@/work/app: canvas.pane_move t2"]);
            assert!(this.person.orchestrator_allow.is_empty() && this.asks.is_empty());
            let (again, _) = send(this, "t1", "canvas.pane_move", json!({"pane":"t2","x":100,"y":900}), window, cx);
            assert_eq!(again.get("error"), None, "{again}");
            assert!(this.asks.is_empty(), "allowed: not asked again");
            // Not another command, target or folder.
            for (name, args) in [("canvas.pane_resize", json!({"pane":"t2","width":500,"height":300})), ("canvas.pane_move", json!({"pane":note,"x":1,"y":1}))] {
                let caller = if args["pane"] == "t2" { "t1" } else { "t2" };
                send(this, caller, name, args, window, cx);
            }
            this.live.get_mut("t1").unwrap()["cwd"] = json!("/work/other");
            send(this, "t1", "canvas.pane_move", json!({"pane":"t2","x":1,"y":1}), window, cx);
            assert_eq!(this.asks.len(), 3);
        });
    }

    const QUEUE: &str = "window::canvas_view::input_tests::question_queue";

    #[test]
    fn questions_show_one_at_a_time_in_order_and_in_plain_words() { in_own_process(QUEUE); }

    #[gpui::test]
    fn question_queue(cx: &mut TestAppContext) {
        if !running_alone(QUEUE) { return; }
        use crate::caller::Source;
        use serde_json::Value;
        let (view, cx) = panes(cx);
        let send = |this: &mut AppWindow, who: &str, name: &str, args: Value, window: &mut Window, cx: &mut Context<AppWindow>| {
            this.control(json!({"do":name,"args":args}), Source::Agent(who.into()), window, cx)
        };
        // The dialog that is up, if just one is.
        let up = |this: &AppWindow| {
            let mut dialogs = this.overlays.iter().filter(|o| o.kind == crate::window::OverlayKind::Dialog);
            let props = this.copies[&dialogs.next().map(|o| o.slot.clone())?].inst.props.clone();
            assert!(dialogs.next().is_none(), "one dialog at a time");
            Some(props)
        };
        // A missing file would fail every command for its own reason.
        let logo = std::env::temp_dir().join("logo.png");
        std::fs::write(&logo, "x").unwrap();
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[400,250]},"rect":[0,0,400,250],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[400,250]},"rect":[500,0,400,250],"z":1},
                {"id":"p1","kind":"browser","props":{"url":"","home":""},"rect":[0,300,300,200],"z":2},
                {"id":"p2","kind":"sim","props":{"udid":""},"rect":[400,300,300,200],"z":3},
                {"id":"p3","kind":"image","props":{"path":logo.to_str().unwrap()},"rect":[800,300,300,200],"z":4}
            ])).unwrap();
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({"state":"live","pid":1,"cwd":"/work/app","program":{"agent":true,"key":"claude","name":"Claude Code"},"labels":{}})); }
            let (one, two) = (this.terminal_name("t1"), this.terminal_name("t2"));
            let title = |name: &str, id: &str| if name == id { id.to_owned() } else { format!("{name} ({id})") };
            for (target, shown) in [("p1", "the blank page (p1)".to_owned()), ("p2", "the empty simulator (p2)".into()), ("p3", "logo.png (p3)".into()), ("t2", title(&two, "t2"))] {
                assert_eq!(this.shown_target(target), shown);
            }
            for (who, name, args) in [("t1", "canvas.pane_read", json!({"pane":"p1"})), ("t1", "canvas.pane_pin", json!({"pane":"p3"})), ("t1", "canvas.arrange", json!({})), ("t2", "canvas.pane_read", json!({"pane":"p2"}))] {
                assert!(send(this, who, name, args, window, cx)["asked"].is_string(), "{name}");
            }
            assert_eq!((this.asks.len(), this.ask_queue.len()), (4, 3));
            // A fourth of its own is refused without a toast; the same again joins its question.
            let toasts = this.overlays.len();
            let refused = send(this, "t1", "canvas.pane_read", json!({"pane":"p2"}), window, cx);
            assert!(refused["error"].as_str().is_some_and(|e| e.contains("already wait")), "{refused}");
            assert!(send(this, "t1", "canvas.arrange", json!({}), window, cx)["asked"].is_string());
            assert!(send(this, "t1", "canvas.browser_reload", json!({}), window, cx)["error"].is_string(), "an agent's slip");
            assert_eq!((this.asks.len(), this.overlays.len()), (4, toasts), "no toast");
            let first = up(this).unwrap();
            assert_eq!(first["title"], format!("Let {one} use the blank page (p1)?"));
            assert_eq!(first["detail"], "Read a pane's text.");
            assert_eq!(first["fine"], "canvas.pane_read · pane: p1");
            assert_eq!(first["dontAskLabel"], "Always allow Claude Code in app to do this with the blank page (p1)");
            assert_eq!(crate::mods::shared("confirm.waiting"), Some(json!(3)));
            let id = this.overlays.last().unwrap().id.clone();
            this.close_overlay(&id, window, cx);
        });
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| {
            assert_eq!(up(this).unwrap()["fine"], "canvas.pane_pin · pane: p3", "the next in order");
            // The second agent goes: its waiting question leaves the line, unshown.
            this.live.remove("t2");
            this.close_stale_asks(window, cx);
            assert_eq!((this.asks.len(), this.ask_queue.len()), (2, 1));
            assert_eq!(crate::mods::shared("confirm.waiting"), Some(json!(1)));
            // A yes closes its dialog and brings the next one.
            let id = this.overlays.iter().find(|o| this.asks.contains_key(&o.id)).unwrap().id.clone();
            let run = json!({"command":"canvas.pane_pin","args":{"pane":"p3"},"ask":id});
            let ran = this.run_as("orchestrator.run", run, true, window, cx);
            assert!(ran.get("error").is_none(), "{ran}");
        });
        cx.run_until_parked();
        view.update_in(cx, |this, _, _| {
            let title = up(this).unwrap()["title"].clone();
            assert_eq!(title, format!("Let {} change Canopy?", this.terminal_name("t1")));
            assert!(this.ask_queue.is_empty());
        });
    }

    const DOCKED: &str = "window::canvas_view::input_tests::docked_reuse";

    #[test]
    fn a_free_page_docked_at_the_side_is_offered_and_stays_docked() { in_own_process(DOCKED); }

    #[gpui::test]
    fn docked_reuse(cx: &mut TestAppContext) {
        if !running_alone(DOCKED) { return; }
        use crate::caller::Source;
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes.retain(|p| p.id == "t1");
            this.live.insert("t1".into(), json!({"state":"live","cwd":"/work/app","program":{"agent":true,"key":"claude"},"labels":{}}));
            // The user's own new page, opened as it is by default.
            let free = this.run_as("canvas.pane_new", json!({"kind":"browser"}), true, window, cx)["pane"].as_str().unwrap().to_owned();
            assert!(this.canvas_state.doc.docked(&free));
            let open = json!({"kind":"browser","wire":"t1","reuse":true});
            let (tx, _rx) = std::sync::mpsc::channel();
            this.held_reply = Some(tx);
            this.control(json!({"do":"canvas.pane_new","args":open}), Source::Agent("t1".into()), window, cx);
            let id = this.asks.keys().next().expect("asked").clone();
            let run = json!({"command":"canvas.pane_new","args":open,"ask":id});
            let panes = this.canvas_state.doc.panes.len();
            assert!(this.run_as("orchestrator.run", run, true, window, cx).get("error").is_none());
            assert_eq!(this.canvas_state.doc.panes.len(), panes, "used, not opened");
            assert!(this.canvas_state.doc.docked(&free), "still docked");
            assert_eq!(this.may_run("t1", "canvas.pane_read", &json!({"pane":free})).map(|(_, ask)| ask), Ok(false));
        });
    }

    const REUSE: &str = "window::canvas_view::input_tests::free_pane_reuse";

    #[test]
    fn a_free_page_is_offered_to_one_agent_at_a_time() { in_own_process(REUSE); }

    #[gpui::test]
    fn free_pane_reuse(cx: &mut TestAppContext) {
        if !running_alone(REUSE) { return; }
        use crate::caller::Source;
        use serde_json::Value;
        let (view, cx) = panes(cx);
        let open = |who: &str| json!({"kind":"browser","wire":who,"place":"canvas","reuse":true});
        let send = move |this: &mut AppWindow, who: &str, window: &mut Window, cx: &mut Context<AppWindow>| {
            let (tx, rx) = std::sync::mpsc::channel();
            this.held_reply = Some(tx);
            let now = this.control(json!({"do":"canvas.pane_new","args":open(who)}), Source::Agent(who.into()), window, cx);
            this.held_reply = None;
            (now, rx)
        };
        for yes in [true, false] {
            let (free, id, rx) = view.update_in(cx, |this, window, cx| {
                this.canvas_state.doc.panes.retain(|p| p.id == "t1");
                this.canvas_state.doc.wires.clear();
                for t in ["t1", "t2"] { this.live.insert(t.into(), json!({"state":"live","cwd":"/work/app","program":{"agent":true,"key":"claude"},"labels":{}})); }
                let free = this.run_as("canvas.pane_new", json!({"kind":"browser","place":"canvas"}), true, window, cx)["pane"].as_str().unwrap().to_owned();
                let (_, rx) = send(this, "t1", window, cx);
                assert_eq!(rx.try_recv().unwrap(), json!({"waiting": true}));
                let id = this.overlays.last().unwrap().id.clone();
                // The pane is spoken for: a second agent gets its own, and is not asked.
                let (now, _) = send(this, "t2", window, cx);
                assert!(now["pane"].as_str().is_some_and(|p| p != free), "{now}");
                assert_eq!(this.asks.len(), 1);
                if yes {
                    let run = json!({"command":"canvas.pane_new","args":open("t1"),"ask":id});
                    assert!(this.run_as("orchestrator.run", run, true, window, cx).get("error").is_none());
                } else {
                    this.close_overlay(&id, window, cx);
                }
                (free, id, rx)
            });
            cx.run_until_parked();
            view.update_in(cx, |this, _, _| {
                let answer: Value = rx.try_recv().unwrap();
                assert!(this.asks.is_empty(), "{id}");
                assert_eq!(answer["pane"].as_str() == Some(free.as_str()), yes, "{answer}");
                assert_eq!(crate::wire::neighbors(&this.canvas_state.doc.wires, &free).iter().any(|p| p == "t1"), yes);
            });
        }
    }

    const SOURCES: &str = "window::canvas_view::input_tests::callers_are_placed";

    #[test]
    fn a_caller_is_who_the_system_says() { in_own_process(SOURCES); }

    #[gpui::test]
    fn callers_are_placed(cx: &mut TestAppContext) {
        if !running_alone(SOURCES) { return; }
        use crate::caller::Source;
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            let agent = json!({"agent":true,"key":"claude"});
            for (id, record) in [
                ("t1", json!({"state":"live", "pid":101, "program":agent, "labels":{}})),
                ("t2", json!({"state":"live", "pid":102, "program":agent, "labels":{}})),
                ("t3", json!({"state":"live", "pid":103, "program":{"key":"shell"}})),
                ("t4", json!({"state":"live", "pid":104, "program":{"key":"shell"}, "parent":"t1"})),
                ("t5", json!({"state":"live", "pid":105, "program":{"key":"shell"}, "parent":"gone"})),
                ("t6", json!({"state":"finished", "pid":106, "program":agent})),
                ("t7", json!({"state":"live", "pid":107, "program":{"key":"shell"}, "labels":{"canopy.starter":"t1"}})),
            ] { this.live.insert(id.into(), record); }
            let agent = |id: &str| Source::Agent(id.into());
            // Two agents in one folder, whatever either claims.
            assert_eq!(this.source(Some(&[900, 101, 50]), Some("t2")), agent("t1"));
            assert_eq!(this.source(Some(&[901, 102, 50]), None), agent("t2"));
            assert_eq!(this.source(Some(&[902, 103]), None), Source::User(Some("t3".into())));
            assert_eq!(this.source(Some(&[903, 104]), None), agent("t1"), "a shell an agent started is the agent");
            assert_eq!(this.source(Some(&[903, 107]), None), agent("t1"), "one it opened through the window too");
            // A terminal the window just started stays known while an older listing arrives, then goes.
            this.live.insert("t8".into(), json!({"state":"live", "starting":true, "labels":{"canopy.starter":"t1"}}));
            this.born.borrow_mut().insert("t8".into(), std::time::Instant::now());
            let known = this.live.clone();
            this.terminals_listed(json!({"terminals":[]}), window, cx);
            assert!(this.live.contains_key("t8") && !this.live.contains_key("t1"));
            this.born.borrow_mut().clear();
            this.terminals_listed(json!({"terminals":[]}), window, cx);
            assert!(!this.live.contains_key("t8"));
            this.live = known;
            for (pids, why) in [(&[904, 105][..], "nobody knows who started it"), (&[905, 106], "a finished terminal"), (&[906, 7], "outside Canopy"), (&[], "the system did not say")] {
                assert_eq!(this.source(Some(pids), Some("t3")), Source::Unknown, "{why}");
            }

            // A picture of the window shows every pane: an agent asks first.
            assert!(this.control(json!({"shot":"/nowhere/x.png"}), agent("t1"), window, cx)["asked"].is_string());
            this.asks.clear();

            // It may ask how Canopy is, and nothing else.
            for cmd in [json!({"do":"canvas.tidy"}), json!({"do":"canvas.pane_list"}), json!({"do":"note.anything"}), json!({"ls":true}), json!({"shot":"/tmp/x.png"}), json!({"ls":true,"status":true})] {
                assert!(this.control(cmd.clone(), Source::Unknown, window, cx)["error"].as_str().is_some_and(|e| e.contains("cannot tell which terminal")), "{cmd}");
            }
            for cmd in [json!({"status":true}), json!({"commands":true})] { assert!(this.control(cmd, Source::Unknown, window, cx).get("error").is_none()); }
            this.person.agents_unknown_callers = crate::settings::UnknownCallers::Ask;
            assert!(this.control(json!({"do":"tab.new"}), Source::Unknown, window, cx)["asked"].is_string());
            this.close_stale_asks(window, cx);
            assert_eq!(this.asks.len(), 1, "it has no terminal to be gone from");
            for (name, args) in [("orchestrator.set", json!({"terminal":"t1"})), ("config.set", json!({"key":"app.core","value":"/x"})), ("tab.new", json!({"argv":["sh","-c","x"]}))] {
                assert!(this.control(json!({"do":name,"args":args}), Source::Unknown, window, cx)["error"].is_string(), "{name}");
            }

            // An agent wires only what it already has rights to, itself or through a new pane.
            let mut may = |name: &str, args: serde_json::Value| this.gate("t1", name, &args, window, cx).is_none();
            assert!(may("wire.connect", json!({"a":"t1","b":"t4"})) && may("wire.connect", json!({"a":"t4","b":"t7"})));
            assert!(!may("wire.connect", json!({"a":"t1","b":"t2"})) && !may("wire.connect", json!({"a":"t2","b":"t1"})) && !may("wire.connect", json!({"a":"t2","b":"t3"})));
            // A plain shell runs what it is sent, its own too.
            assert!(may("agent.send", json!({"terminal":"t1","text":"x"})) && !may("agent.send", json!({"terminal":"t4","text":"ls"})));
            assert!(may("canvas.pane_new", json!({"kind":"browser","wire":"t1"})) && !may("canvas.pane_new", json!({"kind":"browser","wire":"t2"})));
            // Two panes wired to it are not its to join, and no Always allow could bring a wire back.
            let wires = this.canvas_state.doc.wires.clone();
            for peer in ["t2", "t3"] { this.canvas_state.doc.wires.push(crate::canvas::Wire { a: "t1".into(), b: peer.into(), born: false }); }
            assert!(this.gate("t1", "canvas.pane_read", &json!({"pane":"t2"}), window, cx).is_none(), "wired");
            assert!(this.may_run("t1", "wire.connect", &json!({"a":"t2","b":"t3"})).unwrap().1);
            assert!(this.allowance("t1", "wire.connect", &json!({"a":"t2","b":"t3"})).is_none());
            this.canvas_state.doc.wires = wires;
            // A mod's command always asks: it may run what the agent wrote.
            let mut may = |name: &str, args: serde_json::Value| this.gate("t1", name, &args, window, cx).is_none();
            assert!(!may("quick-commands.run", json!({"name":"api","terminal":"t1"})));
            assert!(!may("quick-commands.run", json!({"name":"api"})), "nothing named: the user is asked");
            assert!(!may("quick-commands.run", json!({"name":"api","terminal":"t2"})));
        });
    }

    const SHORTHAND: &str = "window::canvas_view::input_tests::shorthand_is_checked";

    #[test]
    fn a_command_is_checked_as_it_will_run() { in_own_process(SHORTHAND); }

    /// `name:value` and the 0.1.0 names are spelled out before any check, so none sees less than the run.
    #[gpui::test]
    fn shorthand_is_checked(cx: &mut TestAppContext) {
        if !running_alone(SHORTHAND) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.live.insert("t1".into(), json!({"state":"live", "pid":1, "program":{"agent":true,"key":"claude"}, "labels":{"canopy.role":"orchestrator"}}));
            this.live.insert("t5".into(), json!({"state":"live", "pid":5, "program":{"agent":true,"key":"claude"}, "labels":{}}));
            let mut ask = |this: &mut AppWindow, command: &str, args: serde_json::Value| {
                let before = this.overlays.len();
                let reply = this.control(json!({"do": command, "args": args}), crate::caller::Source::Agent("t1".into()), window, cx);
                let card = (this.overlays.len() > before).then(|| this.copies[&this.overlays.last().unwrap().slot].inst.props["detail"].as_str().unwrap().to_owned());
                // Answered no, so the next question shows at once and none piles up.
                if card.is_some() { let id = this.overlays.last().unwrap().id.clone(); this.close_overlay(&id, window, cx); }
                (reply, card)
            };
            for key in ["orchestrator.confirm", "orchestrator.allow", "agents.hook_trust", "brain.active"] {
                let (reply, card) = ask(this, &format!("config.set:{key}"), json!({"value": "never"}));
                assert!(reply["asked"].is_string() && card.unwrap().contains(key), "{key}: {reply}");
            }
            let (reply, card) = ask(this, "config.set:app.core", json!({"value": "/x"}));
            assert!(reply["error"].as_str().unwrap().contains("only the user") && card.is_none(), "{reply}");
            let (reply, card) = ask(this, "terminal.kill:t5", json!(null));
            assert!(reply["asked"].is_string() && card.unwrap().contains("terminal: t5"), "{reply}");
            // An old name is checked under its new one.
            let (reply, card) = ask(this, "context.close", json!(null));
            assert!(reply["asked"].is_string() && card.unwrap().contains("tab.close"), "{reply}");
            // The card shows what is approved, and says what was cut.
            let long = format!("a\n{}", "x".repeat(400));
            let (_, card) = ask(this, "config.set", json!({"key":"orchestrator.confirm", "value": long}));
            let card = card.unwrap();
            assert!(card.contains("key: orchestrator.confirm") && card.contains("value: a?x") && card.contains('…') && !card.contains(&"x".repeat(100)), "{card}");
        });
    }

    const AGREED: &str = "window::canvas_view::input_tests::agreed_settings";

    #[test]
    fn the_agreed_settings_apply_without_a_restart() { in_own_process(AGREED); }

    /// From config.toml as a user types it and as Settings writes it (`withSettings`, by the page's
    /// own key names): what is on screen follows each time, with no restart. The diff view's is in
    /// `long_diff_headless`.
    #[gpui::test]
    fn agreed_settings(cx: &mut TestAppContext) {
        use serde_json::json;
        if !running_alone(AGREED) { return; }
        let (view, cx) = open_window(cx, "unused", "", json!({"id":"root","type":"canvas",
            "floating":[{"id":"toolbar","content":{"mod":"unused"},"edge":"bottom","align":"center"}]}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([{"id":"f1","kind":"file","props":{"path":"/missing.md"},"rect":[100,120,300,200],"z":1}])).unwrap();
            this.canvas_state.doc.room = None;
            this.sync(window, cx);
            cx.notify();
        });
        let frame = |cx: &mut gpui::VisualTestContext| {
            for _ in 0..3 {
                cx.run_until_parked();
                cx.update(|window, cx| window.simulate_next_frame(cx));
                view.update(cx, |this, cx| { this.canvas_state.settle_for_test(); cx.notify(); });
            }
            cx.executor().advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
        };
        let apply = |cx: &mut gpui::VisualTestContext, config: &str| {
            std::fs::write(crate::settings::path(), config).unwrap();
            view.update_in(cx, |this, window, cx| { this.watched.settings = Some(std::time::UNIX_EPOCH); this.reload_config(window, cx); });
            frame(cx);
        };
        let shown = |cx: &mut gpui::VisualTestContext| (cx.debug_bounds("pane-number").is_some(), cx.debug_bounds("canvas-dots").is_some());
        // Whether a browser asked for with no place opens docked, as a tab.
        let docked = |cx: &mut gpui::VisualTestContext| view.update_in(cx, |this, window, cx| {
            let id = this.pane_new(&json!({"kind":"browser","url":"localhost:3000"}), true, window, cx).unwrap()["pane"].as_str().unwrap().to_owned();
            let docked = this.canvas_state.doc.docked(&id);
            this.canvas_state.doc.panes.retain(|p| p.id != id);
            docked
        });
        // The room left of the fitted pane.
        let gap = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| {
            let pane = this.canvas_state.doc.panes.iter().find(|p| p.id == "f1").unwrap();
            crate::canophy::layout::screen(this.canvas_state.doc.camera, pane, pane.rect.array())[0] - this.shell.sides()[0]
        });
        let tucked = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| this.tucked_by(0., 100.) > 0.);

        // Narrow enough that the padding, not the pane kind's widest fit, sets the fitted width.
        cx.simulate_resize(gpui::size(px(700.), px(900.)));
        frame(cx);
        let base = "[app]\nlayout = \"test\"\n";
        let typed = format!("{base}[canvas]\nnew_browser = \"canvas\"\nfit_padding = 0\ndots = false\n[tile]\ntoolbar = \"shown\"\n[pane.header]\nshow_number = false\n");
        let page = json!({"canvas_new_browser":"canvas", "canvas_fit_padding":0, "tile_toolbar":"shown", "pane_header_show_number":false, "canvas_dots":false});
        let written = crate::config::with_settings(base, page.as_object().unwrap()).unwrap();
        for changed in [typed, written] {
            apply(cx, base);
            assert_eq!(shown(cx), (true, true), "a number and dots");
            assert!(docked(cx), "a new browser is a tab");
            view.update_in(cx, |this, window, cx| this.fit_pane("f1", window, cx));
            frame(cx);
            assert_eq!(view.read_with(cx, |this, _| this.fitted().map(str::to_owned)).as_deref(), Some("f1"));
            let padded = gap(cx);
            apply(cx, &changed);
            assert!(gap(cx) + 32. < padded, "the fitted pane takes the room at once: {padded} then {}", gap(cx));
            view.update_in(cx, |this, window, cx| this.leave_fit(window, cx));
            frame(cx);
            assert_eq!(shown(cx), (false, false));
            assert!(!docked(cx), "a new browser lands on the canvas");

            apply(cx, base);
            view.update_in(cx, |this, window, cx| this.run_key("canvas.tile", json!({}), window, cx));
            frame(cx);
            assert!(tucked(cx), "the grid's toolbar is tucked away");
            apply(cx, &changed);
            assert!(!tucked(cx), "and stands up");
            view.update_in(cx, |this, window, cx| this.run_key("canvas.tile", json!({}), window, cx));
            frame(cx);
        }
        apply(cx, base);
        // A value it rejects keeps what was there and says why, where the Settings page reads it.
        apply(cx, &format!("{base}[canvas]\nfit_padding = 999\n"));
        assert_eq!(view.read_with(cx, |this, _| this.person.canvas_fit_padding), 64., "what was there stays");
        let why = std::fs::read_to_string(crate::mods::app_dir().join("settings.error")).unwrap();
        assert!(why.contains("canvas.fit_padding must be in 0..256"), "{why}");
    }

    const ROW: &str = "window::canvas_view::input_tests::fitting_in_a_row";

    #[test]
    fn a_fit_stands_every_pane_in_a_row_and_puts_each_back() { in_own_process(ROW); }

    #[gpui::test]
    fn fitting_in_a_row(cx: &mut TestAppContext) {
        if !running_alone(ROW) { return; }
        let (view, cx) = panes(cx);
        type Own = (String, canophy::WorldRect, Option<[f32; 2]>);
        let own = |doc: &canvas::Document| -> Vec<Own> { doc.panes.iter().map(|p| (p.id.clone(), p.rect, p.size())).collect() };
        let frame = |cx: &mut VisualTestContext| {
            for _ in 0..3 {
                view.update(cx, |this, cx| {
                    this.canvas_state.settle_for_test();
                    if let Some(to) = this.canvas_state.motion.camera.target() { this.canvas_state.step(canophy::Intent::Camera(to)); }
                    this.canvas_state.motion.camera = canophy::Motion::Rested;
                    cx.notify();
                });
                cx.run_until_parked();
                cx.update(|window, cx| { window.simulate_next_frame(cx); });
                cx.run_until_parked();
            }
        };
        let grid = |cx: &mut VisualTestContext| view.read_with(cx, |this, cx| this.terms[&super::cell_slot("t1")].view.read(cx).dimensions());
        for count in [2, 4, 9] {
            view.update(cx, |this, cx| {
                let doc = &mut this.canvas_state.doc;
                doc.panes.retain(|p| p.id == "t1");
                for i in 1..count {
                    // On top of each other and of the terminal, as a user may leave them.
                    let pane = json!({"id":format!("p{i}"),"kind":"file","props":{"path":"/missing.md"},"rect":[90 + 7 * i,110 + 5 * i,300,200],"z":1});
                    doc.panes.push(serde_json::from_value(pane).unwrap());
                }
                doc.numbers.clear();
                cx.notify();
            });
            frame(cx);
            let (before, camera, cells) = view.update(cx, |this, _| (own(&this.canvas_state.doc), this.canvas_state.doc.camera, this.pane_number("t1")));
            assert_eq!(cells, Some(1));
            let cells = grid(cx);
            // Step through them all, ending on a neighbour of the terminal.
            for i in (0..count).chain([1]) {
                let id = if i == 0 { "t1".to_owned() } else { format!("p{i}") };
                view.update_in(cx, |this, window, cx| this.fit_pane(&id, window, cx));
                frame(cx);
                view.update(cx, |this, _| {
                    let doc = &this.canvas_state.doc;
                    assert_eq!(this.fitted(), Some(id.as_str()));
                    for (at, a) in doc.panes.iter().enumerate() {
                        for b in &doc.panes[at + 1..] {
                            let [a, b] = [a.rect.array(), b.rect.array()];
                            assert!(a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0], "{count}: {a:?} {b:?}");
                            assert_eq!((a[1], a[3]), (b[1], b[3]), "same top and height");
                        }
                    }
                    let pane = doc.panes.iter().find(|p| p.id == id).unwrap();
                    let [x, _, w, _] = canophy::layout::screen(doc.camera, pane, pane.rect.array());
                    let canvas = f32::from(this.canvas_bounds().unwrap().size.width);
                    let [left, _, right, _] = this.shell.sides();
                    assert!(((x - left) - (canvas - right - x - w)).abs() < 1., "{id} is between the sides: {x} {w} of {canvas}");
                    let saved = this.canvas_state.document_to_save();
                    assert_eq!((own(&saved), saved.camera), (before.clone(), camera), "a quit while fitted saves what the user arranged");
                });
                if i == 0 { assert_ne!(grid(cx), cells, "the fitted terminal takes the fitted box"); }
                else { assert_eq!(grid(cx), cells, "a neighbour's program hears of no new size"); }
            }
            view.update_in(cx, |this, window, cx| {
                this.leave_fit(window, cx);
                assert_eq!((own(&this.canvas_state.doc), this.canvas_state.motion.camera.target()), (before.clone(), Some(camera)));
                this.fit_pane("t1", window, cx);
                this.fit_pane("p1", window, cx);
                this.canvas_state.step(canophy::Intent::Pan([10., 0.]));
                assert_eq!((this.fitted(), own(&this.canvas_state.doc)), (None, before.clone()), "a pan puts every pane back");
            });
            frame(cx);
            assert_eq!(grid(cx), cells);
        }
        // A pane that closes or opens while fitted leaves or joins the row; the rest stay put.
        cx.simulate_resize(gpui::size(px(1500.), px(900.)));
        view.update_in(cx, |this, window, cx| this.fit_pane("p1", window, cx));
        frame(cx);
        view.update(cx, |this, cx| {
            this.canvas_state.doc.panes.retain(|p| p.id != "p2");
            let pane = json!({"id":"new","kind":"file","props":{"path":"/missing.md"},"rect":[0,0,300,200],"z":1});
            this.canvas_state.doc.panes.push(serde_json::from_value(pane).unwrap());
            cx.notify();
        });
        frame(cx);
        let next = view.update(cx, |this, _| {
            assert!(this.canvas_state.in_row("new") && !this.canvas_state.in_row("p2"));
            assert_eq!(this.fitted(), Some("p1"));
            let pane = this.canvas_state.doc.panes.iter().find(|p| p.id == "new").unwrap();
            assert_eq!(this.pane_number("new"), Some(3), "it takes the closed pane's number and place");
            canophy::layout(this.canvas_state.doc.camera, pane).screen
        });
        // A press on the neighbour showing at the side steps to it.
        let canvas = view.read_with(cx, |this, _| this.canvas_bounds().unwrap());
        cx.simulate_click(canvas.origin + point(px(next[0] + 20.), px(next[1] + 200.)), gpui::Modifiers::none());
        frame(cx);
        view.update(cx, |this, _| assert_eq!(this.fitted(), Some("new"), "{next:?} in {canvas:?}"));
    }

    const ENTERING: &str = "window::canvas_view::input_tests::entering_fits";

    #[test]
    fn a_double_click_fits_every_kind_and_leaving_puts_all_back() { in_own_process(ENTERING); }

    #[gpui::test]
    fn entering_fits(cx: &mut TestAppContext) {
        if !running_alone(ENTERING) { return; }
        let (view, cx) = panes(cx);
        cx.simulate_resize(gpui::size(px(1500.), px(900.)));
        view.update(cx, |this, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[400,250]},"rect":[100,120,400,250],"z":1},
                {"id":"p1","kind":"image","props":{"path":"/missing.png"},"rect":[560,350,300,180],"z":0},
                {"id":"p2","kind":"file","props":{"path":"/missing.md"},"rect":[900,120,300,200],"z":0}
            ])).unwrap();
            this.canvas_state.doc.numbers.clear();
            this.canvas_state.step(canophy::Intent::Camera(canophy::Camera::new(0., 0., 0.8)));
            cx.notify();
        });
        let frame = |cx: &mut gpui::VisualTestContext| for _ in 0..3 {
            cx.run_until_parked();
            view.update(cx, |this, cx| { this.canvas_state.settle_for_test(); this.canvas_state.finish_camera_for_test(); cx.notify(); });
            cx.run_until_parked();
        };
        frame(cx);
        let own = |view: &Entity<AppWindow>, cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _|
            (this.canvas_state.doc.panes.iter().map(|p| (p.rect, p.size())).collect::<Vec<_>>(), this.canvas_state.doc.camera));
        let at = |id: &str, cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| {
            let pane = this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap();
            let [x, y, w, h] = canophy::layout(this.canvas_state.doc.camera, pane).screen;
            this.canvas_bounds().unwrap().origin + point(px(x + w / 2.), px(y + h / 2.))
        });
        let press = |position: gpui::Point<gpui::Pixels>, click_count: usize, cx: &mut gpui::VisualTestContext| {
            cx.simulate_event(MouseDownEvent { position, modifiers: Modifiers::default(), button: MouseButton::Left, click_count, first_mouse: false });
            cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
            cx.run_until_parked();
        };
        let entered = |id: &str, cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| {
            assert_eq!((this.canvas_state.entered(), this.fitted()), (Some(id), Some(id)));
            let pane = this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap();
            let [x, _, w, _] = canophy::layout::screen(this.canvas_state.doc.camera, pane, pane.rect.array());
            let ([left, _, right, _], canvas) = (this.shell.sides(), f32::from(this.canvas_bounds().unwrap().size.width));
            assert!(((x - left) - (canvas - right - x - w)).abs() < 1., "{id} is between the sides: {x} {w} of {canvas}");
        });
        let before = own(&view, cx);
        for id in ["t1", "p1", "p2"] {
            let middle = at(id, cx);
            press(middle, 1, cx);
            press(middle, 2, cx);
            frame(cx);
            entered(id, cx);
            view.update_in(cx, |this, window, cx| this.canvas_keyboard("canvas.mode", &json!({}), true, window, cx));
            frame(cx);
            assert!(view.read_with(cx, |this, _| this.fitted().is_none()));
            let after = own(&view, cx);
            // Raising a pane is all that a visit leaves behind.
            assert_eq!(after, before, "{id}: every place, size and the view are back");
        }
        // A fit that was there before entering stays when the pane is left.
        view.update_in(cx, |this, window, cx| { this.fit_pane("p1", window, cx); this.enter_pane("p1", true, window, cx); });
        view.update_in(cx, |this, window, cx| { this.canvas_keyboard("canvas.leave", &json!({}), true, window, cx); assert_eq!(this.fitted(), Some("p1")); });
        view.update_in(cx, |this, window, cx| { this.canvas_keyboard("canvas.leave", &json!({}), true, window, cx); assert_eq!(this.fitted(), None); });
        frame(cx);
        assert_eq!(own(&view, cx), before);
        // From inside one pane, a double-click on its neighbor enters that one, although the first
        // press slid the row. Leaving then still goes back to the view from before the first.
        view.update_in(cx, |this, window, cx| this.enter_pane("t1", true, window, cx));
        frame(cx);
        let edge = view.read_with(cx, |this, _| {
            let pane = this.canvas_state.doc.panes.iter().find(|p| p.id == "p1").unwrap();
            let [x, y, ..] = canophy::layout(this.canvas_state.doc.camera, pane).screen;
            this.canvas_bounds().unwrap().origin + point(px(x + 20.), px(y + 200.))
        });
        press(edge, 1, cx);
        frame(cx);
        press(edge, 2, cx);
        frame(cx);
        entered("p1", cx);
        view.update_in(cx, |this, window, cx| this.canvas_keyboard("canvas.mode", &json!({}), true, window, cx));
        frame(cx);
        assert_eq!(own(&view, cx), before);
        // An agent's enter moves nothing, and neither does the user's with the setting off.
        view.update_in(cx, |this, window, cx| {
            this.enter_pane("p1", false, window, cx);
            assert_eq!(this.fitted(), None);
            this.person.zoom_on_enter = false;
            this.enter_pane("p2", true, window, cx);
            assert_eq!(this.fitted(), None);
        });
        assert_eq!(own(&view, cx), before);
    }

    const FITTING: &str = "window::canvas_view::input_tests::fitting_and_switching";

    #[test]
    fn a_fit_is_only_a_view_and_the_switcher_picks_on_release() { in_own_process(FITTING); }

    #[gpui::test]
    fn fitting_and_switching(cx: &mut TestAppContext) {
        if !running_alone(FITTING) { return; }
        let (view, cx) = panes(cx);
        let file = |id: &str, x: f32| serde_json::from_value::<canvas::Pane>(json!({"id":id,"kind":"file","props":{"path":"/missing.md"},"rect":[x,0,300,200],"z":1})).unwrap();
        view.update_in(cx, |this, _, cx| {
            this.canvas_state.doc.panes = vec![file("p1", 0.), file("p2", 900.)];
            this.canvas_state.doc.room = None;
            this.live.clear();
            this.canvas_state.doc.numbers.clear();
            cx.notify();
        });
        cx.run_until_parked();
        let (rect, camera) = view.update_in(cx, |this, window, cx| {
            assert_eq!((this.pane_number("p1"), this.pane_number("p2")), (Some(1), Some(2)));
            let before = (this.canvas_state.doc.panes[0].rect, this.canvas_state.doc.camera);
            this.fit_pane("p1", window, cx);
            assert_eq!(this.fitted(), Some("p1"));
            assert!(matches!(this.bar_situation(), super::bar::BarSituation::Fitted { index: 1, total: 2 }));
            before
        });
        cx.run_until_parked();
        for width in [1500., 1100.] {
            cx.simulate_resize(gpui::size(px(width), px(900.)));
            // The canvas is measured as it paints; the fit follows in the frame after.
            for _ in 0..2 {
                view.update(cx, |_, cx| cx.notify());
                cx.run_until_parked();
            }
            view.update_in(cx, |this, _, _| {
                let state = &this.canvas_state;
                let [x, _, w, _] = canophy::layout::screen(state.doc.camera, &state.doc.panes[0], state.doc.panes[0].rect.array());
                let canvas = f32::from(this.canvas_bounds().unwrap().size.width);
                let [left, _, right, _] = this.shell.sides();
                assert!(((x - left) - (canvas - right - x - w)).abs() < 1., "padding {x} {w} of {canvas}");
                // What is saved is the pane's own place and the camera from before.
                let saved = state.document_to_save();
                assert_eq!((saved.panes[0].rect, saved.camera), (rect, camera));
            });
        }
        // A pan ends the fit and puts the pane back.
        view.update_in(cx, |this, _, cx| {
            this.canvas_state.step(canophy::Intent::Pan([10., 0.]));
            assert_eq!((this.fitted(), this.canvas_state.doc.panes[0].rect), (None, rect));
            // Another selected pane, so a click on a number has something to add to.
            this.canvas_state.selected = vec!["other".into()];
            cx.notify();
        });
        for picked in [2, 1] {
            cx.run_until_parked();
            let badge = cx.debug_bounds("pane-number").unwrap().center();
            cx.simulate_click(badge, gpui::Modifiers::none());
            view.update(cx, |this, _| assert_eq!(this.canvas_state.selected.len(), picked, "a number toggles its pane"));
        }
        view.update_in(cx, |this, window, cx| {
            // The switcher opens on the next pane; Escape changes nothing, release picks.
            this.canvas_state.selected = vec!["p1".into()];
            this.run_key("canvas.switch:next", serde_json::Value::Null, window, cx);
            assert!(this.end_switch(None, window, cx));
            assert_eq!((this.fitted(), this.canvas_state.selected.as_slice()), (None, &["p1".to_owned()][..]));
            this.run_key("canvas.switch:next", serde_json::Value::Null, window, cx);
            this.switch_modifiers(gpui::Modifiers { control: true, ..Default::default() }, window, cx);
            assert!(this.fitted().is_none(), "Ctrl is still held");
            this.switch_modifiers(gpui::Modifiers::default(), window, cx);
            assert_eq!(this.fitted(), Some("p2"));
            // A closed pane's number is free for the next one.
            this.leave_fit(window, cx);
            this.canvas_state.doc.panes.remove(0);
            this.canvas_state.doc.panes.push(file("p3", 1800.));
            this.number_panes();
            assert_eq!((this.pane_number("p3"), this.pane_number("p2")), (Some(1), Some(2)));
        });
    }

    const ARRANGE: &str = "window::canvas_view::input_tests::arranging_and_undoing";

    #[test]
    fn undo_and_canvas_actions_do_what_they_say() { in_own_process(ARRANGE); }

    #[gpui::test]
    fn arranging_and_undoing(cx: &mut TestAppContext) {
        if !running_alone(ARRANGE) { return; }
        use crate::orchestrator::{Action, Layout, Open, Outcome, Run};
        let (view, cx) = panes(cx);
        let file = std::env::temp_dir().join(format!("canopy-open-twice-{}.md", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        view.update_in(cx, |this, window, cx| {
            let act = |this: &mut AppWindow, action: Action, window: &mut Window, cx: &mut Context<AppWindow>| -> Outcome {
                let done = std::rc::Rc::new(std::cell::RefCell::new(None));
                let kept = done.clone();
                this.orchestrator_act(Run::new(vec![action]), move |_, outcome, _, _| *kept.borrow_mut() = Some(outcome), window, cx);
                let outcome = done.borrow_mut().take().unwrap();
                assert!(outcome.ok, "{}", outcome.text);
                outcome
            };
            this.canvas_state.doc.panes.retain(|p| p.id == "t1");
            for (n, id) in ["t2", "t3"].iter().enumerate() {
                this.live.insert((*id).into(), json!({"state":"live", "pid":2 + n}));
                let x = 600. * (n + 1) as f32;
                this.canvas_state.doc.panes.push(serde_json::from_value(json!({"id":id,"kind":"terminal","props":{"size":[400,250]},"rect":[x,900,400,250],"z":2 + n})).unwrap());
            }
            // Everything in one place to begin with.
            let room = this.canvas_state.doc.room.clone();
            for p in &mut this.canvas_state.doc.panes { p.space = room.clone(); }
            let rects = |this: &AppWindow| this.canvas_state.doc.panes.iter().map(|p| p.rect.array()).collect::<Vec<_>>();
            let members = |this: &AppWindow| this.canvas_state.tile.as_ref().map(|t| t.order.len());

            // "Tile everything" is everything, whatever is selected.
            let free = rects(this);
            this.canvas_state.selected = vec!["t1".into(), "t2".into()];
            let tiled = act(this, Action::Arrange { layout: Layout::Tile }, window, cx);
            assert_eq!(members(this), Some(3));
            assert!(this.orchestrator_undo(&tiled.undo, window, cx).is_empty());
            assert_eq!((members(this), rects(this)), (None, free.clone()));

            // Tidying from tile view and undoing it keeps the free layout under the tiles.
            this.canvas_state.selected.clear();
            this.tile_canvas(true, window, cx);
            let tidied = act(this, Action::Arrange { layout: Layout::Tidy }, window, cx);
            assert_eq!(members(this), None);
            assert_ne!(rects(this), free, "tidying moved something, or undo proves nothing");
            assert!(this.orchestrator_undo(&tidied.undo, window, cx).is_empty());
            assert_eq!(members(this), Some(3));
            this.tile_canvas(true, window, cx);
            assert_eq!(members(this), None);

            // Undo of opening a file that was open leaves its pane.
            let opened = this.run_as("canvas.pane_new", json!({"kind":"file","path":file,"place":"canvas"}), true, window, cx);
            let id = opened["pane"].as_str().unwrap_or_else(|| panic!("{opened}")).to_owned();
            let again = act(this, Action::Open { what: Open::File(file.to_str().unwrap().into()), name: None }, window, cx);
            assert!(this.orchestrator_undo(&again.undo, window, cx).is_empty());
            assert!(this.canvas_state.doc.panes.iter().any(|p| p.id == id));

            // A group with nothing on screen is refused: the rest is not tiled in its place.
            for t in ["t2", "t3"] {
                this.model.add_space(t, "Web", &super::super::home(), crate::model::Tab::new(&format!("tab-{t}"), "", &format!("pane-{t}"), t));
                this.live.get_mut(t).unwrap()["labels"] = json!({"canopy.group":"api"});
                this.canvas_state.doc.panes.iter_mut().find(|p| p.id == t).unwrap().space = Some("elsewhere".into());
            }
            this.canvas_state.doc.room = Some("root".into());
            for p in &mut this.canvas_state.doc.panes { if p.space != Some("elsewhere".into()) { p.space = Some("root".into()); } }
            let reply = this.run_as("group.tile", json!({"name":"api"}), false, window, cx);
            assert!(reply["error"].as_str().is_some_and(|e| e.contains("go to its space")), "{reply}");
            assert_eq!(members(this), None);

            // Rows say where a pane is, and closing a space takes its panes out of the list.
            let scene = this.orchestrator_scene();
            let snapshot = scene.snapshot(None, &[]);
            assert!(snapshot.lines().any(|l| l.starts_with("t2 ") && l.contains("in t2 \"Web\"") && l.contains("group \"api\"")), "{snapshot}");
            let list = json!({"actions":[{"do":"close","space":"t2"},{"do":"pane","pane":"t2","change":"pin"}]});
            let refused = crate::orchestrator::parse(&list, &scene).map(|_| ()).unwrap_err();
            assert!(refused.contains("already closes"), "{refused}");
        });
        let _ = std::fs::remove_file(&file);
    }

    const SHOWN: &str = "window::canvas_view::input_tests::approvals_name_their_target";

    #[test]
    fn what_destroys_is_checked_and_approved_as_it_was_shown() { in_own_process(SHOWN); }

    #[gpui::test]
    fn approvals_name_their_target(cx: &mut TestAppContext) {
        if !running_alone(SHOWN) { return; }
        use crate::orchestrator::Action;
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes.push(serde_json::from_value(json!({"id":"f1","kind":"file","props":{"path":"/missing.md"},"rect":[0,0,300,180],"z":2})).unwrap());
            this.live.insert("t1".into(), json!({"state":"live", "pid":1, "program":{"agent":true,"key":"claude"}, "labels":{"canopy.role":"orchestrator"}}));
            this.live.insert("t5".into(), json!({"state":"live", "pid":5, "program":{"agent":true,"key":"claude"}, "labels":{}}));
            // An unrelated agent ends no space, trashes no file and resets no layout.
            for (name, args) in [("space.close", json!({"id":"sp1","confirmed":true})), ("layout.reset", json!(null)), ("file.trash", json!({"path":"/tmp/x"})), ("canvas.browser_clear", json!({"confirmed":true}))] {
                let reply = this.control(json!({"do": name, "args": args}), crate::caller::Source::Agent("t5".into()), window, cx);
                assert!(reply["error"].as_str().is_some_and(|e| e.contains("only the orchestrator")), "{name}: {reply}");
            }
            // The orchestrator is not asked about a target the question cannot name.
            this.canvas_state.selected.clear();
            for name in ["canvas.close", "pane.close", "canvas.sim_shutdown"] {
                let reply = this.gate("t1", name, &json!(null), window, cx).unwrap();
                assert!(reply["error"].as_str().is_some_and(|e| e.contains("name")), "{name}: {reply}");
            }
            assert!(this.asks.is_empty());
            // Closing what Undo cannot bring back whole asks; an ordinary file pane does not.
            let scene = this.orchestrator_scene();
            let close = |id: &str| Action::Close { pane: crate::orchestrator::Ref::Pane(crate::orchestrator::PaneId(id.into())) };
            let asks = |id: &str| close(id).asks(&scene, crate::tier::Gate { origin: crate::tier::Origin::Typed, policy: crate::tier::Confirm::Destructive, allow: &[] });
            let doc = &this.canvas_state.doc;
            let of = |want: fn(&crate::canvas::Kind) -> bool| doc.panes.iter().find(|p| want(&p.kind)).unwrap().id.clone();
            assert!(asks(&of(|k| matches!(k, crate::canvas::Kind::Image { .. }))));
            assert!(!asks(&of(|k| matches!(k, crate::canvas::Kind::File { .. }))));
        });
    }

    const RETRY: &str = "window::canvas_view::input_tests::retried_and_orphaned_questions";

    #[test]
    fn a_retried_command_asks_once_and_a_gone_agent_is_never_typed_to() { in_own_process(RETRY); }

    #[gpui::test]
    fn retried_and_orphaned_questions(cx: &mut TestAppContext) {
        if !running_alone(RETRY) { return; }
        let (view, cx) = panes(cx);
        let claude = json!({"state":"live", "pid":1, "program":{"agent":true,"key":"claude"}, "labels":{"canopy.role":"orchestrator"}});
        let shell = json!({"state":"live", "pid":1, "program":{"shell":true,"key":"shell"}, "labels":{}});
        view.update_in(cx, |this, window, cx| {
            this.live.insert("t1".into(), claude.clone());
            let ask = |this: &mut AppWindow, window: &mut Window, cx: &mut Context<AppWindow>| {
                let (tx, rx) = std::sync::mpsc::channel();
                this.held_reply = Some(tx);
                this.gate("t1", "terminal.kill", &json!({"terminal":"t1"}), window, cx).unwrap();
                assert_eq!(rx.try_recv().unwrap(), json!({"waiting": true}));
                rx
            };
            let killed = ask(this, window, cx);
            let retried = ask(this, window, cx);
            let dialogs = this.overlays.iter().filter(|o| o.kind == crate::window::OverlayKind::Dialog).count();
            assert_eq!((this.asks.len(), dialogs), (1, 1), "one question");
            assert!(killed.try_recv().unwrap()["asked"].is_string(), "the earlier command is let go");
            // The agent exits: the dialog goes, and nothing runs.
            this.live.insert("t1".into(), shell.clone());
            this.close_stale_asks(window, cx);
            assert!(this.asks.is_empty() && retried.try_recv().unwrap()["approved"] == false);
            // An answer for an agent that left a shell behind is told to the user, not typed.
            this.live.insert("t1".into(), claude.clone());
            drop(ask(this, window, cx));
            this.live.insert("t1".into(), shell.clone());
            let id = this.asks.keys().next().unwrap().clone();
            this.close_overlay(&id, window, cx);
            let toast = this.copies[&this.overlays.last().unwrap().slot].inst.props.to_string();
            assert!(toast.contains("Could not tell") && toast.contains("no longer runs there") && toast.contains("said no to terminal.kill on t1"), "{toast}");
        });
    }

    const SWITCHED: &str = "window::canvas_view::input_tests::actions_outlive_their_thread";

    #[test]
    fn actions_finished_after_the_thread_changed_are_reported() { in_own_process(SWITCHED); }

    #[gpui::test]
    fn actions_outlive_their_thread(cx: &mut TestAppContext) {
        if !running_alone(SWITCHED) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            let generation = this.chat.start_act();
            // A pick waits for the list; "Apply now" changes the thread under it.
            this.chat.pick_project(Some("general"), Some("t1")).unwrap();
            this.chat.pick_now().unwrap();
            let outcome = crate::orchestrator::Outcome { text: "1. open: done (pane p1)\nNot run: 2. close".into(), ok: false,
                line: "Opened a terminal".into(), undo: vec![crate::orchestrator::Reverse::Go(None)], steps: vec![], detail: String::new() };
            let profiles = crate::brain::profile::Profiles::load().unwrap();
            assert!(!this.chat_act_done(generation, outcome, &profiles, window, cx), "no brain is waiting for it");
            assert!(this.chat.take_undo().is_some(), "Undo is kept");
            let toast = this.copies[&this.overlays.last().unwrap().slot].inst.props.to_string();
            assert!(toast.contains("Not run: 2. close"), "{toast}");
        });
    }

    const DIALOGS: &str = "window::canvas_view::input_tests::agent_dialogs";

    #[test]
    fn an_agent_cannot_open_a_dialog_that_runs_commands() { in_own_process(DIALOGS); }

    /// A shipped dialog runs the command its props name with the user's rights, so only the user
    /// may open one or set its props.
    #[gpui::test]
    fn agent_dialogs(cx: &mut TestAppContext) {
        if !running_alone(DIALOGS) { return; }
        use serde_json::Value;
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, window, cx| {
            this.live.get_mut("t1").unwrap()["status"] = json!("working");
            this.documents.get_mut("").unwrap().available = true;
            // The fixture's file panes name missing files, whose errors would fill the replies.
            this.canvas_state.doc.panes.retain(|p| p.terminal().is_some());
            // The user's clone: an agent is asked about making one.
            assert_eq!(this.run_as("mod.clone", json!({"name": "confirm", "as": "mine"}), true, window, cx)["error"], Value::Null);
            let mut agent = |this: &mut AppWindow, name: &str, args: Value| this.control(json!({"do": name, "args": args}), crate::caller::Source::Agent("t1".into()), window, cx);
            let props = json!({"title": "Continue?", "command": {"name": "app.quit"}});
            let refused = |reply: Value| assert!(reply["error"].as_str().is_some_and(|e| e.contains("only the user")), "{reply}");
            for name in ["confirm", "prompt", "picker", "menu", "toast", "space-new", "worktree"] {
                refused(agent(this, "tab.new", json!({"mod": name, "props": props})));
                refused(agent(this, "mod.open", json!({"name": name})));
            }
            refused(agent(this, "pane.split", json!({"direction": "right", "pane": "pane1", "mod": "confirm", "props": props})));
            refused(agent(this, "canvas.pane_new", json!({"kind": "mod:confirm"})));
            refused(agent(this, "layout.set", json!({"layout": {"id": "root", "type": "block", "content": {"mod": "confirm", "props": props}}})));
            // A clone runs props the same way, and so does the copy an edited one moves to.
            refused(agent(this, "tab.new", json!({"mod": "mine", "props": props})));
            let own = serde_json::from_value(json!({"id":"d1","kind":"mod:confirm","props":{},"rect":[0,0,200,100],"z":1})).unwrap();
            this.canvas_state.doc.panes.push(own);
            refused(agent(this, "canvas.pane_set", json!({"pane": "d1", "props": props})));
            // Ordinary mods are still an agent's to open and write.
            let note = agent(this, "canvas.pane_new", json!({"kind": "mod:note"}));
            assert_eq!(agent(this, "canvas.pane_set", json!({"pane": note["pane"], "props": {"text": "hi"}}))["error"], Value::Null, "{note}");
            assert_eq!(agent(this, "tab.new", json!({"mod": "changes"}))["error"], Value::Null);
            // The user's clicks and keys still do all of it.
            assert_eq!(this.run_as("tab.new", json!({"mod": "confirm", "props": props}), true, window, cx)["error"], Value::Null);
        });
    }

    const DRAFT: &str = "window::canvas_view::input_tests::dirty_panel_guard";

    #[test]
    #[cfg_attr(windows, ignore = "fails on Windows CI, see issue #142")]
    fn dirty_draft_requires_discard_to_leave_the_editor() { in_own_process(DRAFT); }

    #[gpui::test]
    fn dirty_panel_guard(cx: &mut TestAppContext) {
        if !running_alone(DRAFT) { return; }
        let (view, cx) = panes(cx);
        let path = Path::new(&super::super::home()).join("first.md");
        let next = path.with_file_name("second.md");
        std::fs::write(&path, "original text").unwrap();
        std::fs::write(&next, "next tab").unwrap();
        let path = path.to_str().unwrap();
        let next = next.to_str().unwrap();
        let slot = view.update_in(cx, |this, window, cx| {
            for path in [next, path] {
                this.open_preview(json!({"path":path}), true, window, cx);
            }
            this.set_file_mode(path, FileMode::Source, None, window, cx).unwrap();
            let slot = FileHost::Panel.slot(path);
            this.panel_editor(&json!({"path":path,"dirty":true}), window, cx);
            slot
        });
        for hide in [false, true] {
            // Each round reopens the editor, so compare against the one this round starts with.
            let editor = view.read_with(cx, |this, _| this.copies[&slot].id);
            let prompt = |cx: &mut VisualTestContext| view.update_in(cx, |this, window, cx| {
                if hide {
                    this.canvas_command("panel.close", window, cx);
                } else {
                    this.select_panel_tab(canvas::PanelTab::doc(next), window, cx);
                }
                let overlay = this.overlays.last().unwrap();
                let copy = &this.copies[&overlay.slot];
                assert_eq!(copy.inst.name, "confirm");
                assert_eq!(copy.inst.props["cancel"], "Keep editing");
                assert_eq!(copy.inst.props["alternate"]["label"], "Discard");
                assert!(copy.inst.props["command"].is_null(), "Enter keeps the draft");
                overlay.id.clone()
            });
            let cancel = prompt(cx);
            view.update_in(cx, |this, window, cx| this.close_overlay(&cancel, window, cx));
            view.read_with(cx, |this, _| {
                assert_eq!(this.canvas_state.file_path().map(String::as_str), Some(path));
                assert!(this.canvas_state.dirty.contains_key(path));
                assert_eq!(this.copies[&slot].id, editor, "the same Source editor holds the draft");
            });
            let id = prompt(cx);
            view.update_in(cx, |this, window, cx| {
                this.close_overlay(&id, window, cx);
                this.discard_panel_draft(&id, window, cx);
                let selected = if hide { None } else { Some(next) };
                assert_eq!(this.canvas_state.file_path().map(String::as_str), selected);
                assert!(!this.canvas_state.dirty.contains_key(path));
                if !hide {
                    this.select_panel_tab(canvas::PanelTab::doc(path), window, cx);
                    this.set_file_mode(path, FileMode::Source, None, window, cx).unwrap();
                    this.panel_editor(&json!({"path":path,"dirty":true}), window, cx);
                }
            });
        }
        assert_eq!(std::fs::read_to_string(path).unwrap(), "original text");
    }

    const MARQUEE: &str = "window::canvas_view::input_tests::marquee_over_panes";

    #[test]
    fn marquee_selects_pane_edges() { in_own_process(MARQUEE); }

    #[gpui::test]
    fn marquee_over_panes(cx: &mut TestAppContext) {
        if !running_alone(MARQUEE) { return; }
        let (view, cx) = panes(cx);
        view.update_in(cx, |this, _, cx| {
            // Simulate a layout ease: saved geometry and the frame on screen differ.
            *this.canvas_state.doc.panes[0].size_mut().unwrap() = [340., 200.];
            this.canvas_state.doc.panes[1].rect = [530., 170., 180., 140.].into();
            let mut shown = this.canvas_state.doc.clone();
            for pane in &mut shown.panes { pane.rect.x -= 30.; }
            this.canvas_state.shown = Some(shown);
            cx.notify();
        });
        cx.run_until_parked();
        let origin = view.update(cx, |this, _| this.bounds.borrow()["canopy-canvas"].origin);
        let at = |x, y| origin + point(px(x), px(y));
        let none = Modifiers::default();
        for (id, [left, top, right, bottom]) in [
            ("t1", [70., 120., 470., 370.]),
            ("p1", [500., 170., 680., 310.]),
        ] {
            let x = (left + right) / 2.;
            let y = (top + bottom) / 2.;
            for (side, start, end) in [
                ("left", at(left - 10., y - 10.), at(left + 10., y + 10.)),
                ("right", at(right + 10., y - 10.), at(right - 10., y + 10.)),
                ("top", at(x - 10., top - 10.), at(x + 10., top + 10.)),
                ("bottom", at(x - 10., bottom + 10.), at(x + 10., bottom - 10.)),
            ] {
                cx.simulate_mouse_down(start, MouseButton::Left, none);
                assert!(view.read_with(cx, |this, _| this.canvas_state.marquee.is_some()), "{id} {side}: the drag starts on empty canvas");
                cx.simulate_mouse_move(end, MouseButton::Left, none);
                view.read_with(cx, |this, _| {
                    assert_eq!(this.canvas_state.selected, [id], "{id} {side}: selects during the drag");
                });
                cx.simulate_mouse_up(end, MouseButton::Left, none);
                view.read_with(cx, |this, _| {
                    assert_eq!(this.canvas_state.selected, [id], "{id} {side}: keeps selection on release");
                    assert!(this.canvas_state.marquee.is_none(), "{id} {side}: release clears the box");
                });
            }
        }
    }

    const FIT_DOUBLE: &str = "window::canvas_view::input_tests::double_click_fits_all";

    #[test]
    fn double_click_on_empty_canvas_fits_all() { in_own_process(FIT_DOUBLE); }

    #[gpui::test]
    fn double_click_fits_all(cx: &mut TestAppContext) {
        if !running_alone(FIT_DOUBLE) { return; }
        let (view, cx) = panes(cx);
        // Look far away from both panes, so every click lands on empty canvas.
        let away = view.update(cx, |this, cx| {
            let open = this.canvas_state.viewport.open;
            let away = canophy::Camera::centered([-5000., -5000.], [open[2], open[3]], 2.);
            this.canvas_state.step(canophy::Intent::Camera(away));
            cx.notify();
            away
        });
        cx.run_until_parked();
        let origin = view.update(cx, |this, _| this.bounds.borrow()["canopy-canvas"].origin);
        let none = Modifiers::default();
        let double_click = |cx: &mut VisualTestContext, [x, y]: canophy::Point| {
            let position = origin + point(px(x), px(y));
            for click_count in [1, 2] {
                cx.simulate_event(MouseDownEvent { position, modifiers: none, button: MouseButton::Left, click_count, first_mouse: false });
                cx.simulate_mouse_up(position, MouseButton::Left, none);
            }
            view.read_with(cx, |this, _| this.canvas_state.motion.camera.target().unwrap_or(this.canvas_state.doc.camera))
        };
        let fitted = double_click(cx, [300., 300.]);
        view.read_with(cx, |this, _| {
            let open = this.canvas_state.viewport.open;
            for pane in &this.canvas_state.doc.panes {
                assert!(canophy::reveal(fitted, pane.rect, open, fitted.zoom()).is_none(), "{} is in view after the fit", pane.id);
            }
        });
        // Finish the fit ease, as it does before a person double-clicks again (test windows draw no frames).
        view.update(cx, |this, cx| {
            this.canvas_state.step(canophy::Intent::Camera(fitted));
            this.canvas_state.motion.camera = canophy::Motion::Rested;
            cx.notify();
        });
        cx.run_until_parked();
        // Below the terminal and left of the image: empty canvas inside the fitted view.
        assert_eq!(double_click(cx, fitted.to_screen([300., 450.])), away, "a second double-click goes back to the view before the fit");
    }

    const BODY_DRAG: &str = "window::canvas_view::input_tests::file_body_drag";

    #[test]
    fn dragging_an_unentered_file_body_moves_the_pane() { in_own_process(BODY_DRAG); }

    #[gpui::test]
    fn file_body_drag(cx: &mut TestAppContext) {
        if !running_alone(BODY_DRAG) { return; }
        let (view, cx) = panes(cx);
        let path = std::env::temp_dir().join(format!("canopy-body-drag-{}.md", std::process::id()));
        std::fs::write(&path, "# Notes\n\nsome text to select\n").unwrap();
        view.update_in(cx, |this, window, cx| {
            let file: canvas::Pane = serde_json::from_value(json!({
                "id":"f1","kind":"file","props":{"path":path},"rect":[100,600,300,200],"z":3
            })).unwrap();
            this.canvas_state.doc.panes.push(file);
            this.load_previews(None, window, cx);
            this.canvas_state.mode = true;
            cx.notify();
        });
        cx.run_until_parked();
        let origin = view.update(cx, |this, _| this.bounds.borrow()["canopy-canvas"].origin);
        let camera = view.read_with(cx, |this, _| this.canvas_state.doc.camera);
        let at = |p: canophy::Point| { let s = camera.to_screen(p); origin + point(px(s[0]), px(s[1])) };
        let rect = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.doc.panes.iter().find(|p| p.id == "f1").unwrap().rect);
        let before = rect(cx);
        let none = Modifiers::default();
        // Press in the body, well below the header, and drag.
        cx.simulate_event(MouseDownEvent { position: at([250., 720.]), modifiers: none, button: MouseButton::Left, click_count: 1, first_mouse: false });
        cx.simulate_mouse_move(at([290., 750.]), MouseButton::Left, none);
        cx.simulate_mouse_up(at([290., 750.]), MouseButton::Left, none);
        view.read_with(cx, |this, _| {
            assert!(this.canvas_state.entered().is_none(), "a body drag does not enter the pane");
            assert_eq!(this.canvas_state.selected, ["f1"], "a body press selects the pane");
        });
        let after = rect(cx);
        assert_ne!((after.x, after.y), (before.x, before.y), "a body drag moves an unentered file pane");
        let _ = std::fs::remove_file(path);
    }

    #[gpui::test]
    fn wheel_over_panes(cx: &mut TestAppContext) {
        if !running_alone(WHEEL) { return; }
        let (view, cx) = panes(cx);
        let origin = view.update(cx, |this, _| this.bounds.borrow()["canopy-canvas"].origin);
        let at = |x, y| origin + point(px(x), px(y));
        let position = at(200., 220.);
        let camera = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.doc.camera);
        let none = Modifiers::default();
        let wheel = |cx: &mut VisualTestContext, position, y, touch_phase, modifiers| {
            cx.simulate_event(ScrollWheelEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(y))), modifiers, touch_phase });
        };
        let before = camera(cx);
        wheel(cx, at(520., 220.), 20., TouchPhase::Moved, none);
        assert_eq!(camera(cx).origin()[1], before.origin()[1] - 20., "empty canvas pans once");
        wheel(cx, at(520., 220.), 0., TouchPhase::Ended, none);
        wheel(cx, position, 20., TouchPhase::Moved, none);
        assert_eq!(camera(cx).origin()[1], before.origin()[1] - 40., "unentered terminal pans once");
        wheel(cx, position, 0., TouchPhase::Ended, none);

        cx.simulate_event(MouseDownEvent { position, modifiers: none, button: MouseButton::Left, click_count: 2, first_mouse: false });
        cx.simulate_mouse_up(position, MouseButton::Left, none);
        assert!(cx.update(|window, cx| view.read(cx).focused_cell().unwrap().focus.is_focused(window)));
        let before = camera(cx);
        wheel(cx, position, 30., TouchPhase::Moved, none);
        assert_eq!(camera(cx), before, "an entered terminal keeps plain scroll");

        let zoom = Modifiers { platform: cfg!(target_os = "macos"), control: !cfg!(target_os = "macos"), ..none };
        wheel(cx, position, 1000., TouchPhase::Moved, zoom);
        let limit = camera(cx).zoom();
        assert!(limit > before.zoom());
        wheel(cx, position, 1000., TouchPhase::Moved, zoom);
        assert_eq!(camera(cx).zoom(), limit, "zoom stops at the limit instead of stretching past it");
        wheel(cx, position, 0., TouchPhase::Ended, none);
        assert!(view.update(cx, |this, _| this.canvas_state.motion.camera.target().is_none() && this.canvas_state.wheel_zoom.is_none()), "nothing to spring back from");

        let before = camera(cx);
        cx.simulate_event(PinchEvent { position, delta: -0.1, modifiers: none, phase: TouchPhase::Moved });
        assert!(camera(cx).zoom() < before.zoom(), "pinch reaches the canvas over an entered terminal");

        let notch = ScrollWheelEvent { position, delta: ScrollDelta::Lines(point(0., 50.)), modifiers: zoom, touch_phase: TouchPhase::Moved };
        cx.simulate_event(notch.clone());
        cx.executor().advance_clock(WHEEL_GESTURE / 2);
        cx.simulate_event(notch);
        cx.executor().advance_clock(WHEEL_GESTURE / 2);
        cx.run_until_parked();
        assert!(view.read_with(cx, |this, _| this.canvas_state.wheel_zoom.is_some()), "new wheel input postpones the gesture end");
        cx.executor().advance_clock(WHEEL_GESTURE / 2);
        cx.run_until_parked();
        assert!(view.read_with(cx, |this, _| this.canvas_state.wheel_zoom.is_none()), "wheel input without an end ends after a quiet period");

        view.update(cx, |this, cx| {
            let browser: canvas::Pane = serde_json::from_value(json!({
                "id":"b1","kind":"browser","props":{"home":""},"rect":[100,120,300,200],"z":2
            })).unwrap();
            this.canvas_state.doc.panes.push(browser);
            this.canvas_state.step(canophy::Intent::Camera(canophy::Camera::default()));
            this.canvas_state.selected = vec!["b1".into()];
            this.canvas_state.mode = true;
            cx.notify();
        });
        cx.run_until_parked();
        // At zoom 1 this small canvas cannot zoom out further, so pinch in.
        let pinch = PinchEvent { position, delta: 0.1, modifiers: none, phase: TouchPhase::Moved };
        let before = camera(cx);
        cx.simulate_event(pinch.clone());
        assert!(camera(cx).zoom() > before.zoom(), "pinch reaches the canvas through an unentered browser pane");

        view.update(cx, |this, cx| {
            this.canvas_state.mode = false;
            cx.notify();
        });
        cx.run_until_parked();
        let before = camera(cx);
        cx.simulate_event(pinch);
        assert_eq!(camera(cx), before, "an entered browser owns the pinch");

        // Law 10: a file pane pans the canvas until it is entered, then scrolls its text.
        let path = std::env::temp_dir().join(format!("canopy-wheel-{}.md", std::process::id()));
        std::fs::write(&path, "A paragraph of text.\n\n".repeat(150)).unwrap();
        view.update_in(cx, |this, window, cx| {
            let file: canvas::Pane = serde_json::from_value(json!({
                "id":"f1","kind":"file","props":{"path":path},"rect":[100,120,300,200],"z":3
            })).unwrap();
            this.canvas_state.doc.panes.push(file);
            this.load_previews(None, window, cx);
            this.canvas_state.selected = vec!["f1".into()];
            this.canvas_state.mode = true;
            this.canvas_state.wheel_pan_at = None;
            cx.notify();
        });
        cx.run_until_parked();
        let plain = ScrollWheelEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(20.))), modifiers: none, touch_phase: TouchPhase::Moved };
        assert!(view.read_with(cx, |this, _| this.claims_wheel(&plain)), "a selected file pane pans the canvas");
        cx.simulate_event(MouseDownEvent { position, modifiers: none, button: MouseButton::Left, click_count: 1, first_mouse: false });
        cx.simulate_mouse_up(position, MouseButton::Left, none);
        assert!(view.read_with(cx, |this, _| this.canvas_state.entered().is_none()), "a click selects without entering");
        cx.simulate_event(MouseDownEvent { position, modifiers: none, button: MouseButton::Left, click_count: 2, first_mouse: false });
        cx.simulate_mouse_up(position, MouseButton::Left, none);
        assert_eq!(view.read_with(cx, |this, _| this.canvas_state.entered().map(str::to_owned)), Some("f1".into()), "a double-click enters");
        // Entering zooms the camera onto the pane, so scroll where the pane is now.
        cx.run_until_parked();
        let position = view.read_with(cx, |this, _| {
            let pane = this.canvas_state.doc.panes.iter().find(|p| p.id == "f1").unwrap();
            let [left, top, width, height] = canophy::layout(this.canvas_state.doc.camera, pane).screen;
            at(left + width / 2., top + height / 2.)
        });
        let plain = ScrollWheelEvent { position, ..plain };
        assert_eq!(view.read_with(cx, |this, _| this.wheel_pane_owner(position)), Some(canophy::Owner::Content), "the pointer is over the entered pane");
        assert!(!view.read_with(cx, |this, _| this.claims_wheel(&plain)), "an entered file pane scrolls its own text");
        let offset = |cx: &mut VisualTestContext| view.read_with(cx, |this, cx| {
            this.canvas_state.previews.values().next().and_then(|p| p.views.get(&super::FileHost::Card { pane: "f1".into() }))
                .map(|text| text.read(cx).list_state().scroll_px_offset_for_scrollbar())
        });
        let (before, scrolled) = (camera(cx), offset(cx));
        wheel(cx, position, -60., TouchPhase::Moved, none);
        cx.run_until_parked();
        assert_eq!(camera(cx), before, "the canvas does not pan under an entered file pane");
        assert!(scrolled.zip(offset(cx)).is_some_and(|(a, b)| a != b), "the entered file pane's text scrolls");
        assert!(view.read_with(cx, |this, _| this.claims_wheel(&ScrollWheelEvent { modifiers: zoom, ..plain.clone() })), "Cmd+wheel still zooms the canvas");
        let _ = std::fs::remove_file(path);
        // Escape leaves a file, and keeps it selected.
        cx.simulate_keystrokes("escape");
        assert_eq!(view.read_with(cx, |this, _| (this.canvas_state.entered().is_none(), this.canvas_state.selected.clone())), (true, vec!["f1".into()]), "Escape leaves the file");

        // A long note is entered the same way, keeps the wheel even at its ends, and Escape leaves it.
        view.update_in(cx, |this, window, cx| {
            let note: canvas::Pane = serde_json::from_value(json!({
                "id":"n1","kind":"mod:note","props":{"text":"A line of the note.\n".repeat(200)},"rect":[100,120,300,200],"z":99
            })).unwrap();
            // The note alone: a live terminal would be laid out again on top of it.
            this.live.clear();
            this.canvas_state.settle_for_test();
            this.canvas_state.finish_camera_for_test();
            this.canvas_state.doc.panes = vec![note];
            this.canvas_state.step(canophy::Intent::Camera(canophy::Camera::default()));
            this.canvas_state.wheel_pan_at = None;
            this.sync(window, cx);
            cx.notify();
        });
        cx.run_until_parked();
        let position = at(250., 250.);
        cx.simulate_event(MouseDownEvent { position, modifiers: none, button: MouseButton::Left, click_count: 2, first_mouse: false });
        cx.simulate_mouse_up(position, MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |this, _| this.canvas_state.entered().map(str::to_owned)), Some("n1".into()), "a double-click enters a note");
        let position = view.read_with(cx, |this, _| {
            let note = this.canvas_state.doc.panes.iter().find(|p| p.id == "n1").unwrap();
            let [left, top, width, height] = canophy::layout(this.canvas_state.doc.camera, note).screen;
            at(left + width / 2., top + height / 2.)
        });
        let before = camera(cx);
        // Up at the top, down past the end.
        for dy in [200., -100_000., -200.] { wheel(cx, position, dy, TouchPhase::Moved, none); }
        cx.run_until_parked();
        assert_eq!(camera(cx), before, "the canvas does not move under an entered note");
        cx.simulate_keystrokes("escape");
        assert!(view.read_with(cx, |this, _| this.canvas_state.entered().is_none()), "Escape leaves the note");
        cx.run_until_parked();
        let before = camera(cx);
        wheel(cx, at(250., 250.), -60., TouchPhase::Moved, none);
        assert_ne!(camera(cx), before, "a note you have not entered pans the canvas");
    }

    const EVERY_KIND: &str = "window::canvas_view::input_tests::content_panes_enter_and_leave";

    #[test]
    fn content_panes_are_entered_by_a_double_click_and_left_by_escape() { in_own_process(EVERY_KIND); }

    #[gpui::test]
    fn content_panes_enter_and_leave(cx: &mut TestAppContext) {
        if !running_alone(EVERY_KIND) { return; }
        let home = crate::mods::app_dir();
        // A second mod pane beside the shipped note.
        std::fs::create_dir_all(home.join("mods/second")).unwrap();
        std::fs::write(home.join("mods/second/mod.json"), r#"{"place":"none","title":"Second","pane":{"label":"Second","icon":"icons/agent.svg"}}"#).unwrap();
        std::fs::write(home.join("mods/second/main.js"), r#"import { View, div } from "gpui-kit"; export default class Second extends View { render() { return div().size_full().child("second"); } }"#).unwrap();
        let (image, pdf) = (home.join("probe.png"), home.join("probe.pdf"));
        image::RgbaImage::from_pixel(40, 30, image::Rgba([90, 90, 90, 255])).save(&image).unwrap();
        std::fs::write(&pdf, crate::brain::files::tests::PDF).unwrap();
        let (view, cx) = open_window(cx, "probe", "", json!({"id":"root","type":"canvas"}));
        cx.run_until_parked();
        let origin = view.read_with(cx, |this, _| this.bounds.borrow()["canopy-canvas"].origin);
        let none = Modifiers::default();
        for (kind, props) in [("image", json!({"path":image})), ("pdf", json!({"path":pdf})), ("mod:note", json!({"text":"A note."})), ("mod:second", json!({}))] {
            view.update_in(cx, |this, window, cx| {
                let pane: canvas::Pane = serde_json::from_value(json!({"id":"p1","kind":kind,"props":props,"rect":[100,120,300,200],"z":1})).unwrap();
                this.canvas_state.settle_for_test();
                this.canvas_state.finish_camera_for_test();
                this.canvas_state.doc.panes = vec![pane];
                this.canvas_state.selected.clear();
                this.canvas_state.mode = true;
                this.canvas_state.step(canophy::Intent::Camera(canophy::Camera::default()));
                this.load_previews(None, window, cx);
                this.sync(window, cx);
                cx.notify();
            });
            cx.run_until_parked();
            let middle = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| {
                let [left, top, width, height] = canophy::layout(this.canvas_state.doc.camera, &this.canvas_state.doc.panes[0]).screen;
                origin + point(px(left + width / 2.), px(top + height / 2.))
            });
            let entered = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.entered().map(str::to_owned));
            let position = middle(cx);
            cx.simulate_click(position, none);
            cx.run_until_parked();
            assert_eq!(entered(cx), None, "{kind}: a click selects without entering");
            cx.simulate_event(MouseDownEvent { position, modifiers: none, button: MouseButton::Left, click_count: 2, first_mouse: false });
            cx.simulate_mouse_up(position, MouseButton::Left, none);
            cx.run_until_parked();
            assert_eq!(entered(cx), Some("p1".into()), "{kind}: a double-click enters");
            let position = middle(cx);
            let before = view.read_with(cx, |this, _| this.canvas_state.doc.camera);
            view.update(cx, |this, _| this.canvas_state.wheel_pan_at = None);
            for dy in [200., -10_000.] {
                cx.simulate_event(ScrollWheelEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(dy))), modifiers: none, touch_phase: TouchPhase::Moved });
            }
            cx.run_until_parked();
            assert_eq!(view.read_with(cx, |this, _| this.canvas_state.doc.camera), before, "{kind}: the canvas stays under an entered pane");
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            assert_eq!(entered(cx), None, "{kind}: Escape leaves");
        }
    }

    const PANEL_WHEEL: &str = "window::canvas_view::input_tests::wheel_over_file_panel";
    #[cfg(unix)]
    const PLAN_REVIEW: &str = "window::canvas_view::input_tests::review_event_selects_the_plan";

    const PLAN_HOSTED: &str = "window::canvas_view::input_tests::hosted_plans_flow";
    const PLAN_PANEL: &str = "window::canvas_view::input_tests::plan_uses_full_panel";
    const PLAN_COMMENT: &str = "window::canvas_view::input_tests::plan_comment_pointer_flow";
    const PLAN_EDIT: &str = "window::canvas_view::input_tests::plan_edit_source_flow";
    #[cfg(unix)]
    const VISUAL_RESUME: &str = "window::canvas_view::input_tests::visual_comments_stay_until_resumed";

    #[cfg(unix)]
    #[test]
    fn visual_comments_outlive_a_failed_resume() { in_own_process(VISUAL_RESUME); }

    #[cfg(unix)]
    #[gpui::test]
    fn visual_comments_stay_until_resumed(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt;
        if !running_alone(VISUAL_RESUME) { return; }
        let (view, cx) = panes(cx);
        let project = std::env::temp_dir().join(format!("canopy-visual-resume-{}", std::process::id()));
        let dir = project.join(".canopy/visuals/card");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.svg"), "<svg/>").unwrap();
        crate::visual::set_drawn_by(&dir, &serde_json::from_value(json!({"program":"claude","session":"s1"})).unwrap()).unwrap();
        // A stand-in core: it logs each `run`, which works only once `ok` exists. This test has its own process.
        let hc = project.join("hc");
        std::fs::write(&hc, "#!/bin/sh\n[ \"$1\" = run ] || exit 1\necho run >> \"$(dirname \"$0\")/calls\"\ntest -f \"$(dirname \"$0\")/ok\"\n").unwrap();
        std::fs::set_permissions(&hc, std::fs::Permissions::from_mode(0o755)).unwrap();
        crate::core_bin::use_core(hc);
        let target = crate::comments::Target::Visual(dir.clone());
        let store = crate::comments::Store::app_home();
        store.save(&crate::comments::CommentSet {
            target: target.clone(),
            revision: Default::default(),
            comments: vec![crate::comments::Comment::new(crate::comments::Anchor::Region { rect: [0., 0., 1., 1.], within: None }, "Make it blue".into())],
        }).unwrap();
        let left = || store.load(target.clone(), None).unwrap().set.comments.len();
        let calls = || std::fs::read_to_string(project.join("calls")).unwrap_or_default().lines().count();
        let send = |this: &mut AppWindow, window: &mut Window, cx: &mut Context<AppWindow>| {
            this.pane_comment_command("canvas.pane_comment_send", &json!({"target":target}), true, window, cx)
        };
        view.update_in(cx, |this, window, cx| {
            send(this, window, cx).unwrap();
            assert_eq!(send(this, window, cx).unwrap_err(), "These comments are already being sent");
        });
        cx.run_until_parked();
        assert_eq!((calls(), left()), (1, 1), "a failed resume keeps the comments");
        std::fs::write(project.join("ok"), "").unwrap();
        view.update_in(cx, |this, window, cx| { send(this, window, cx).unwrap(); });
        cx.run_until_parked();
        assert_eq!((calls(), left()), (2, 0), "a resumed agent has the comments");
        std::fs::remove_dir_all(project).unwrap();
    }

    const VISUAL_RESTORE: &str = "window::canvas_view::input_tests::restored_visual_keeps_its_author_flow";

    #[test]
    fn restored_visual_keeps_its_author() { in_own_process(VISUAL_RESTORE); }

    #[gpui::test]
    fn restored_visual_keeps_its_author_flow(cx: &mut TestAppContext) {
        if !running_alone(VISUAL_RESTORE) { return; }
        let (view, cx) = panes(cx);
        let project = std::env::temp_dir().join(format!("canopy-visual-restore-{}", std::process::id()));
        let dir = project.join(".canopy/visuals/card");
        std::fs::create_dir_all(&dir).unwrap();
        let agent = |session: &str| -> canvas::SavedAgent { serde_json::from_value(json!({"program":"claude","session":session})).unwrap() };
        // `t1` runs session `session` and reports a tool use in the project.
        let seen = |session: &str, cx: &mut VisualTestContext| view.update_in(cx, |this, window, cx| {
            for pane in &mut this.canvas_state.doc.panes {
                if let canvas::Kind::Terminal { agent: saved, .. } = &mut pane.kind { *saved = Some(agent(session)); }
            }
            this.visual_command("canvas.visual_seen", &json!({"cwd":project,"terminal":"t1"}), window, cx);
        });
        std::fs::write(dir.join("index.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'/>").unwrap();
        crate::visual::snapshot(&dir, 0).unwrap();
        seen("drew", cx);
        std::thread::sleep(std::time::Duration::from_millis(20));
        crate::visual::restore(&dir, 1, 0).unwrap();
        seen("other", cx);
        assert_eq!(crate::visual::drawn_by(&dir), Some(agent("drew")), "a restored version is no new drawing");
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.join("index.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'/>").unwrap();
        seen("redrew", cx);
        assert_eq!(crate::visual::drawn_by(&dir), Some(agent("redrew")), "the next drawing is");
        std::fs::remove_dir_all(project).unwrap();
    }

    const VISUAL_PANES: &str = "window::canvas_view::input_tests::visual_pane_flow";

    #[test]
    fn visual_panes_behave_as_drawings() { in_own_process(VISUAL_PANES); }

    #[gpui::test]
    fn visual_pane_flow(cx: &mut TestAppContext) {
        if !running_alone(VISUAL_PANES) { return; }
        let (view, cx) = panes(cx);
        let project = std::env::temp_dir().join(format!("canopy-visual-panes-{}", std::process::id()));
        let dir = project.join(".canopy/visuals/card");
        std::fs::create_dir_all(&dir).unwrap();
        let svg = |side: u32| format!("<svg xmlns='http://www.w3.org/2000/svg' width='{side}' height='{side}'/>");
        std::fs::write(dir.join("index.svg"), svg(10)).unwrap();
        let dir = dir.canonicalize().unwrap();
        let index = dir.join("index.svg");
        let resource = gpui::Resource::Path(index.as_path().into());
        crate::visual::snapshot(&dir, 0).unwrap();

        // A version saved while the agent keeps drawing: SVG arrives as a picture, not as text.
        view.update_in(cx, |this, window, cx| {
            this.listed_once = false;
            this.open_preview(json!({"path":index,"point":[0, 0]}), true, window, cx);
        });
        cx.run_until_parked();
        std::fs::write(&index, svg(20)).unwrap();
        view.update_in(cx, |this, window, cx| {
            this.person.visuals_version_on = crate::settings::VisualVersionOn::Save;
            let image = super::image_pane::decode_preview(&index, super::FileKind::Svg, cx.svg_renderer()).unwrap();
            this.apply_file_reload(index.to_str().unwrap(), super::FileReload::Image(image), window, cx);
        });
        cx.run_until_parked();
        assert_eq!(crate::visual::snapshots(&dir).unwrap().len(), 2);

        // Showing another version drops what was decoded from the working file, which may change meanwhile.
        let id = view.read_with(cx, |this, _| this.canvas_state.doc.panes.iter().find(|p| matches!(p.kind, canvas::Kind::Visual { .. })).unwrap().id.clone());
        view.update_in(cx, |this, window, cx| {
            cx.fetch_asset::<gpui::ImgResourceLoader>(&resource);
            this.visual_command("canvas.visual_show", &json!({"pane":id,"version":"v1"}), window, cx);
            assert!(!cx.has_asset::<gpui::ImgResourceLoader>(&resource));
        });

        // An HTML visual without a page of its own takes comments on its still.
        let html = dir.join("index.html");
        std::fs::write(&html, "<p>hi</p>").unwrap();
        view.update_in(cx, |this, window, cx| {
            let pane = this.canvas_state.doc.panes.iter_mut().find(|p| p.id == id).unwrap();
            pane.kind = canvas::Kind::Visual { path: html.to_str().unwrap().into(), page: None };
            this.still_landed(html.to_str().unwrap().into(), super::browser::render_image(image::RgbaImage::new(40, 30)));
            this.canvas_state.selected = vec![id.clone()];
            this.quote_image(window, cx);
            let (_, anchor) = &this.canvas_state.comment_drafts[&crate::comments::Target::Visual(dir.clone())];
            assert_eq!(*anchor, crate::comments::Anchor::Region { rect: [0., 0., 40., 30.], within: None });
        });

        // With a page of its own it has an address, and is still not a browser pane.
        // macOS would make a native web view here, which a test window cannot hold.
        #[cfg(not(target_os = "macos"))]
        view.update_in(cx, |this, window, cx| {
            let pane = this.canvas_state.doc.panes.iter_mut().find(|p| p.id == id).unwrap();
            let page = canvas::Tab { id: "t1".into(), url: "file:///index.html".into(), title: String::new() };
            pane.kind = canvas::Kind::Visual { path: html.to_str().unwrap().into(), page: Some(page) };
            this.canvas_state.comment_drafts.clear();
            let browser = this.add_browser_pane("http://localhost:3000".into(), [600., 0.], None, None, cx);
            this.select_browser_pane(&browser);
            this.select_browser_pane(&id);
            assert!(this.selected_browser().is_none());
            // Nothing can navigate the visual away from its drawing.
            this.pane_command("canvas.pane_open", &json!({"pane":id,"target":"http://localhost:5000"}), false, window, cx);
            assert_eq!(this.reply.take().unwrap()["error"], format!("pane {id} (visual) has no verb open"));
            // A terminal link goes to the browser used last, not to the visual clicked since.
            let panes = this.canvas_state.doc.panes.len();
            this.open_link("t1", "http://localhost:4000".into(), window, cx);
            assert_eq!(this.canvas_state.doc.panes.len(), panes + 1);
            let opened = this.canvas_state.doc.panes.iter().find(|p| p.url() == Some("http://localhost:4000")).unwrap();
            assert_eq!(this.canvas_state.last_browser.as_deref(), Some(opened.id.as_str()));
            // Close-pane closes the visual.
            this.canvas_state.selected = vec![id.clone()];
            this.close_focused(window, cx);
            assert!(!this.canvas_state.doc.panes.iter().any(|p| p.id == id));
        });
        std::fs::remove_dir_all(project).unwrap();
    }

    const MISSING_HOOKS: &str = "window::canvas_view::input_tests::missing_hooks_warn_after_the_first_turn";

    #[test]
    fn missing_hooks_toast_waits_for_a_turn() { in_own_process(MISSING_HOOKS); }

    #[gpui::test]
    fn missing_hooks_warn_after_the_first_turn(cx: &mut TestAppContext) {
        if !running_alone(MISSING_HOOKS) { return; }
        let (view, cx) = panes(cx);
        let claude = |turn: u64| json!({"state":"live","pid":1,"turn":turn,"program":{"key":"claude","agent":true}});
        view.update_in(cx, |this, window, cx| {
            // t2's SessionStart hook reported: its first turn passes quietly.
            let before = this.live.clone();
            this.live.insert("t2".into(), claude(0));
            this.watch_integration(&before, window, cx);
            let sessions = crate::mods::app_dir().join("sessions");
            std::fs::create_dir_all(&sessions).unwrap();
            std::fs::write(sessions.join("t2.json"), r#"{"program":"claude","session":"s1","cwd":"/tmp"}"#).unwrap();
            let before = this.live.clone();
            this.live.insert("t2".into(), claude(1));
            this.watch_integration(&before, window, cx);
            assert!(this.integration_warned.is_empty() && this.integration_pending.is_empty());

            // t1 never reports. Before a turn (say, a folder-trust prompt) nothing is said.
            let before = this.live.clone();
            this.live.insert("t1".into(), claude(0));
            this.watch_integration(&before, window, cx);
            assert!(this.integration_pending.contains_key("t1") && this.integration_warned.is_empty());
            let before = this.live.clone();
            this.live.insert("t1".into(), claude(1));
            this.watch_integration(&before, window, cx);
            assert!(this.integration_warned.contains("claude"), "a finished turn without a report warns");
            assert!(this.integration_pending.is_empty());
        });
    }

    #[test]
    fn a_plain_codex_is_known_to_be_unlinked_at_once() {
        let startable = [json!({"key":"codex","run":["codex","--no-daemon"]}), json!({"key":"claude","run":["claude"]})];
        let lacks = |key: &str, argv: &[&str]| super::lacks_run_flag(&json!({"program":{"key":key},"argv":["zsh"],"foreground":{"argv":argv}}), &startable);
        assert!(lacks("codex", &["codex"]) && lacks("codex", &["/opt/bin/codex", "-m", "x"]));
        assert!(!lacks("codex", &["codex", "--no-daemon", "-m", "x"]) && !lacks("codex", &["codex", "exec", "hi"]) && !lacks("claude", &["claude"]));
        assert!(!lacks("codex", &["node", "codex.js"]) && !lacks("codex", &[]), "it cannot tell");
    }

    #[test]
    fn file_panel_scrolls() { in_own_process(PANEL_WHEEL); }

    #[test]
    fn plan_comments_reopen_with_caret_at_end() { in_own_process(PLAN_COMMENT); }

    #[test]
    fn plan_edit_opens_source_and_reports_done() { in_own_process(PLAN_EDIT); }

    #[gpui::test]
    fn plan_edit_source_flow(cx: &mut TestAppContext) {
        if !running_alone(PLAN_EDIT) { return; }
        let (view, cx) = panes(cx);
        let path = std::env::temp_dir().join(format!("canopy-plan-edit-{}.md", std::process::id()));
        std::fs::write(&path, "# Offline retries\n").unwrap();
        let path = path.canonicalize().unwrap();
        let file = path.to_str().unwrap();
        let (reply, answer) = std::sync::mpsc::channel();
        view.update_in(cx, |this, window, cx| {
            this.listed_once = false;
            this.live.insert("t1".into(), json!({"state":"live","pid":1}));
            let request = crate::plan_review::EditRequest {
                terminal: crate::comments::AgentAddr("t1".into()), path: path.clone(), plan: true,
            };
            assert!(this.begin_plan_edit(crate::plan_review::ReviewId(1), request, reply, window, cx).is_ok());
            assert_eq!(this.canvas_state.shown_mode(&super::FileHost::Panel, file), super::FileMode::Source);
            assert_eq!(this.panel_viewer(file).1.props["plan_edit"], 1, "the source editor reports Done for this wait");
        });
        cx.run_until_parked();
        assert!(answer.try_recv().is_err(), "the caller waits while the plan is open for editing");
        std::fs::write(&path, "# Offline retries\n\nRetry three times.\n").unwrap();
        view.update_in(cx, |this, window, cx| {
            this.panel_editor(&json!({"path":file,"done":true,"plan_edit":1}), window, cx);
            assert_eq!(this.canvas_state.shown_mode(&super::FileHost::Panel, file), super::FileMode::Preview);
        });
        assert_eq!(answer.try_recv().unwrap()["edit"], "saved");
        let (reply, answer) = std::sync::mpsc::channel();
        view.update_in(cx, |this, window, cx| {
            let request = crate::plan_review::EditRequest {
                terminal: crate::comments::AgentAddr("t1".into()), path: path.clone(), plan: true,
            };
            assert!(this.begin_plan_edit(crate::plan_review::ReviewId(2), request, reply, window, cx).is_ok());
            this.file_mode_command(&json!({"path":file,"mode":"preview"}), window, cx);
        });
        assert_eq!(answer.try_recv().unwrap()["edit"], "cancel", "Preview without Done cancels the waiting editor");
        // With plans in tabs, one that sits on the canvas as a card moves into a tab when a review or edit starts.
        view.update(cx, |this, _| this.person.agents_plan_view = crate::settings::PlanView::Tab);
        let card = path.with_file_name(format!("canopy-plan-card-{}.md", std::process::id()));
        let content = "# Card plan\n";
        std::fs::write(&card, content).unwrap();
        let card_file = card.to_str().unwrap();
        for review in [false, true] {
            view.update_in(cx, |this, window, cx| {
                this.open_preview(json!({"path":card,"role":"plan","place":"canvas"}), true, window, cx);
                assert!(matches!(super::open_plan(&this.canvas_state.doc, card_file), Some(super::OpenPlan::Card(_))));
                let terminal = crate::comments::AgentAddr("t1".into());
                let (reply, _answer) = std::sync::mpsc::channel();
                let id = crate::plan_review::ReviewId(3);
                if review {
                    let request = serde_json::from_value(json!({
                        "harness":"claude","terminal":terminal,"session_id":"s","path":card,
                        "sha256":crate::comments::Revision::from_bytes(content.as_bytes()),
                    })).unwrap();
                    this.begin_plan_review(id, request, reply, window, cx).unwrap();
                } else {
                    let request = crate::plan_review::EditRequest { terminal, path: card.clone(), plan: true };
                    this.begin_plan_edit(id, request, reply, window, cx).unwrap();
                }
                let Some(tab @ canvas::PanelTab::File { .. }) = this.canvas_state.file.clone() else {
                    panic!("the card should move into a plan tab");
                };
                assert_eq!(tab.file().map(String::as_str), Some(card_file));
                this.close_panel_tab(&tab, window, cx);
            });
        }
        std::fs::remove_file(card).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[gpui::test]
    fn plan_comment_pointer_flow(cx: &mut TestAppContext) {
        use gpui::Focusable;
        if !running_alone(PLAN_COMMENT) { return; }
        let (view, cx) = panes(cx);
        let path = std::env::temp_dir().join(format!("canopy-plan-comment-{}.md", std::process::id()));
        let text = "Check the offline retry behavior.\n";
        std::fs::write(&path, text).unwrap();
        let path = path.canonicalize().unwrap();
        let target = crate::comments::Target::Plan(path.clone());
        view.update_in(cx, |this, window, cx| {
            this.listed_once = false;
            this.open_preview(json!({"path":path,"role":"plan"}), true, window, cx);
        });
        cx.run_until_parked();
        let bounds = view.read_with(cx, |this, _| this.bounds.borrow()[&format!("file-comments:{target:?}")]);
        let origin = bounds.origin;
        // Just inside the page's inset: the column is at most 760 wide, centered, 32 in.
        let inset = ((bounds.size.width - px(760.)) / 2.).max(px(0.)) + px(32.);
        let start = origin + point(inset + px(1.), px(27.));
        let end = start + point(px(90.), px(0.));
        let outside = origin + point(px(12.), px(160.));
        let none = Modifiers::default();
        let more = cx.debug_bounds("panel-more").expect("the dock offers More").center();
        cx.simulate_mouse_down(more, MouseButton::Left, none);
        cx.simulate_mouse_up(more, MouseButton::Left, none);
        let copy = view.read_with(cx, |this, _| this.copies.values()
            .flat_map(|c| c.inst.props["target"]["items"].as_array().cloned().unwrap_or_default())
            .find(|row| row[0] == "Copy path")
            .expect("More offers Copy path"));
        view.update_in(cx, |this, window, cx| {
            this.close_menus(window, cx);
            this.run(copy[1].as_str().unwrap(), copy[2].clone(), window, cx);
        });
        cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), Some(path.to_string_lossy().into_owned())));
        cx.simulate_mouse_move(start, None, none);
        cx.simulate_mouse_move(end, None, none);
        view.read_with(cx, |this, cx| {
            assert!(this.canvas_state.text_comment_editor.is_none());
            assert!(this.canvas_state.previews[path.to_str().unwrap()].views[&super::FileHost::Panel]
                .read(cx).selected_source_range().is_none());
        });
        // A mouse-up can be lost when the pointer leaves the window.
        cx.simulate_mouse_down(start, MouseButton::Left, none);
        cx.simulate_mouse_move(end, None, none);
        view.read_with(cx, |this, cx| {
            assert!(this.canvas_state.previews[path.to_str().unwrap()].views[&super::FileHost::Panel]
                .read(cx).selected_source_range().is_none());
        });
        cx.simulate_mouse_up(outside, MouseButton::Left, none);
        cx.simulate_mouse_down(start, MouseButton::Left, none);
        cx.simulate_mouse_move(end, MouseButton::Left, none);
        cx.simulate_mouse_up(end, MouseButton::Left, none);
        let body = "Keep the first line\nand append 📝";
        view.update_in(cx, |this, window, cx| {
            let (active, id) = this.canvas_state.text_comment_editor.as_ref().expect("selecting the plan opens the field");
            assert_eq!(active, &target);
            let input = &this.canvas_state.comment_inputs[id];
            assert!(input.read(cx).focus_handle(cx).is_focused(window));
            input.update(cx, |state, cx| state.set_value(body, window, cx));
        });
        cx.simulate_mouse_down(outside, MouseButton::Left, none);
        cx.simulate_mouse_up(outside, MouseButton::Left, none);
        view.read_with(cx, |this, _| {
            assert!(this.canvas_state.text_comment_editor.is_none());
            assert_eq!(this.canvas_state.comment_sets[&target].comments[0].text, body);
        });
        cx.simulate_mouse_down(start, MouseButton::Left, none);
        cx.simulate_mouse_move(end, MouseButton::Left, none);
        cx.simulate_mouse_up(end, MouseButton::Left, none);
        view.read_with(cx, |this, _| {
            assert!(this.canvas_state.text_comment_editor.is_none(), "reselecting the passage opens no editor");
            assert_eq!(this.canvas_state.comment_sets[&target].comments.len(), 1);
        });
        let underline = start + point(px(25.), px(0.));
        cx.simulate_mouse_down(underline, MouseButton::Left, none);
        cx.simulate_mouse_up(underline, MouseButton::Left, none);
        view.update_in(cx, |this, window, cx| {
            let (_, id) = this.canvas_state.text_comment_editor.as_ref().expect("the underline reopens the field");
            let input = this.canvas_state.comment_inputs[id].read(cx);
            assert!(input.focus_handle(cx).is_focused(window));
            assert_eq!(input.cursor(), body.len());
        });
        cx.simulate_mouse_down(outside, MouseButton::Left, none);
        cx.simulate_mouse_up(outside, MouseButton::Left, none);
        view.update_in(cx, |this, window, cx| {
            let crate::comments::Anchor::Text { end, .. } = &this.canvas_state.comment_sets[&target].comments[0].anchor else {
                panic!("the first comment has a text anchor");
            };
            let end = *end;
            let bottom = bounds.origin.y + bounds.size.height - px(2.);
            let add = |start, end| json!({"target":target,"anchor":{"kind":"text","start":start,"end":end,"quote":&text[start..end]},
                "text":"","point":{"x":f32::from(bounds.origin.x + px(30.)),"y":f32::from(bottom)}});
            let overlap = this.run_as("canvas.pane_comment_add", add(end - 1, end + 1), false, window, cx);
            assert!(overlap["error"].is_null(), "{overlap}");
            assert!(this.canvas_state.text_comment_editor.is_none(), "one overlapping character is enough");
            let next = this.run_as("canvas.pane_comment_add", add(end, end + 3), false, window, cx);
            assert!(next["error"].is_null(), "{next}");
            assert!(this.canvas_state.text_comment_editor.is_some(), "an adjacent range opens the editor");
        });
        cx.run_until_parked();
        let card = cx.debug_bounds("file-comment-editor").expect("the comment card is drawn");
        assert!(bounds.contains(&card.origin) && bounds.contains(&card.bottom_right()));
        cx.simulate_mouse_down(outside, MouseButton::Left, none);
        cx.simulate_mouse_up(outside, MouseButton::Left, none);
        view.update_in(cx, |this, window, cx| {
            assert!(this.canvas_state.text_comment_editor.is_none());
            assert_eq!(this.canvas_state.comment_sets[&target].comments.len(), 1, "empty draft was discarded");
            let invalid = this.run_as("canvas.pane_comment_add", json!({"target":"plan","anchor":{},"text":""}), false, window, cx);
            assert!(invalid["error"].as_str().unwrap().contains("argument target must be an object"));
            let invalid = this.run_as("canvas.pane_comment_send", json!({"target":target,"to":false}), false, window, cx);
            assert!(invalid["error"].as_str().unwrap().contains("argument to must be a string"));
            let send = this.run_as("canvas.pane_comment_send", json!({"target":target}), false, window, cx);
            assert_eq!(send["error"], "No agent is running to send this to");
        });
        std::fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn review_event_opens_docked_plan() { in_own_process(PLAN_REVIEW); }

    #[cfg(unix)]
    #[gpui::test]
    fn review_event_selects_the_plan(cx: &mut TestAppContext) {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixStream;
        if !running_alone(PLAN_REVIEW) { return; }
        let (view, cx) = panes(cx);
        let path = std::env::temp_dir().join(format!("canopy-review-{}.md", std::process::id()));
        let content = "# Fixture plan for terminal two\n";
        std::fs::write(&path, content).unwrap();
        let event = json!({
            "hook_event_name":"PermissionRequest", "tool_name":"ExitPlanMode", "session_id":"fixture-session",
            "tool_input":{"planFilePath":path,"plan":content},
        });
        let request = crate::plan_review::claude_request(&event, Some("t2")).unwrap().unwrap();
        let canonical = request.path.clone();
        let codex_path = path.with_file_name(format!("canopy-codex-review-{}.md", std::process::id()));
        let codex_content = "# Codex plans a separate task\n";
        std::fs::write(&codex_path, codex_content).unwrap();
        let codex_path = codex_path.canonicalize().unwrap();
        let codex_request: crate::plan_review::Request = serde_json::from_value(json!({
            "harness":"codex","terminal":"t3","session_id":"other-session","path":codex_path,
            "sha256":crate::comments::Revision::from_bytes(codex_content.as_bytes()),
        })).unwrap();
        let (codex_reply, codex_answer) = std::sync::mpsc::channel();
        let (mut hook, socket) = UnixStream::pair().unwrap();
        let (requests, incoming) = async_channel::unbounded();
        let server = std::thread::spawn(move || crate::control::serve(socket, requests));
        writeln!(hook, "{}", json!({"do":"plan.review","args":request})).unwrap();
        let opening = incoming.recv_blocking().unwrap();
        view.update_in(cx, |this, window, cx| {
            for (space, terminal) in [("claude-project", "t2"), ("codex-project", "t3")] {
                let folder = Path::new(&super::super::home()).join(space);
                this.model.add_space(space, space, folder.to_str().unwrap(), crate::model::Tab::new(space, "", space, terminal));
                this.canvas_state.doc.cameras.insert(space.into(), Default::default());
            }
            this.go_room(Some("claude-project".into()), window, cx);
            this.live.insert("t2".into(), json!({"state":"live","pid":2}));
            this.handle(opening, window, cx);
            let Some(canvas::PanelTab::File { path, role, opener, pane_id }) = this.canvas_state.file.clone() else {
                panic!("review should select a plan tab");
            };
            assert_eq!(std::path::Path::new(&path), canonical);
            assert_eq!(role, canvas::FileRole::Plan);
            assert_eq!(opener, Some(crate::comments::AgentAddr("t2".into())));
            assert!(pane_id.is_some());
        });
        cx.run_until_parked();
        view.read_with(cx, |this, cx| {
            let preview = this.canvas_state.previews[canonical.to_str().unwrap()].views.values().next().unwrap();
            assert_eq!(preview.read(cx).rendered_text().as_str().trim(), "Fixture plan for terminal two");
        });
        view.update_in(cx, |this, window, cx| {
            use crate::comments::{Anchor, Target};
            use crate::plan_review::ReviewId;
            this.live.insert("t3".into(), json!({"state":"live","pid":3}));
            let mut collision = codex_request.clone();
            collision.path = canonical.clone();
            assert!(this.begin_plan_review(ReviewId(9), collision, codex_reply.clone(), window, cx)
                .unwrap_err().contains("already has a pending review"));
            this.begin_plan_review(ReviewId(10), codex_request, codex_reply, window, cx).unwrap();
            let claude_tab = this.canvas_state.panel_tabs()
                .find(|tab| tab.file().map(String::as_str) == canonical.to_str()).cloned().unwrap();
            assert_eq!(this.canvas_state.file.as_ref(), Some(&claude_tab), "an offscreen review cannot replace this space's plan");
            assert_eq!(this.canvas_state.panel_tabs().count(), 1);
            this.go_room(Some("codex-project".into()), window, cx);
            let codex_tab = this.canvas_state.file.clone().unwrap();
            assert_eq!(codex_tab.file().map(String::as_str), codex_path.to_str());

            let add_comment = |this: &mut AppWindow, path: &Path, quote: &str, feedback: &str, window: &mut Window, cx: &mut Context<AppWindow>| {
                let target = Target::Plan(path.to_owned());
                let anchor = Anchor::Text { start: 2, end: 2 + quote.len(), quote: quote.into() };
                this.add_comment_draft(target, anchor, String::new(), [20., 20.], window, cx).unwrap();
                let (_, draft) = this.canvas_state.text_comment_editor.as_ref().unwrap();
                this.canvas_state.comment_inputs[draft].update(cx, |input, cx| input.set_value(feedback, window, cx));
            };
            let codex_file = codex_path.to_str().unwrap();
            // What the Source editor's Done reports after saving the person's edit; comments come after.
            std::fs::write(&codex_path, "# Revised plans a separate task\n").unwrap();
            this.panel_editor(&json!({"path":codex_file,"done":true}), window, cx);
            add_comment(this, &codex_path, "Revised", "Feedback only for Codex", window, cx);
            this.go_room(Some("claude-project".into()), window, cx);
            assert_eq!(this.canvas_state.file.as_ref(), Some(&claude_tab));
            add_comment(this, &canonical, "Fixture", "Check terminal two", window, cx);
            let path = canonical.to_str().unwrap();
            this.decide_plan_review(path, this.plan_reviews[path].id, PlanReviewAction::RequestChanges(None), window, cx);
            assert_eq!(this.plan_reviews.len(), 1);
            assert!(codex_answer.try_recv().is_err());
            this.close_panel_tab(&claude_tab, window, cx);
            assert!(this.plan_reviews.contains_key(codex_path.to_str().unwrap()));
            this.canvas_command("panel.close", window, cx);
            assert!(this.plan_reviews.contains_key(codex_path.to_str().unwrap()));
            this.go_room(Some("codex-project".into()), window, cx);
            assert_eq!(this.canvas_state.file, Some(codex_tab));
            this.decide_plan_review(codex_file, ReviewId(10), PlanReviewAction::Accept, window, cx);
            assert!(this.plan_reviews.contains_key(codex_file), "an edited plan requires a new proposal");
            let target = Target::Plan(codex_path.clone());
            let args = json!({"target":target,"to":"t2"});
            assert_eq!(args["target"]["value"], codex_file);
            assert_eq!(this.pane_comment_command("canvas.pane_comment_send", &args, true, window, cx).unwrap_err(),
                "Send review comments to the originating terminal");
            this.pane_comment_command("canvas.pane_comment_send", &json!({"target":target}), true, window, cx).unwrap();
            assert!(this.plan_reviews.is_empty());
        });
        let codex_reply = codex_answer.try_recv().expect("Codex received its own decision");
        assert_eq!(codex_reply["decision"], "changes");
        let codex_message = codex_reply["message"].as_str().unwrap();
        assert!(codex_message.contains("Feedback only for Codex"));
        assert!(codex_message.contains("> Revised"));
        assert!(codex_message.contains("# Revised plans a separate task"));
        assert!(!codex_message.contains("Check terminal two"));
        let mut line = String::new();
        BufReader::new(&hook).read_line(&mut line).unwrap();
        let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["decision"], "changes");
        let message = reply["message"].as_str().unwrap();
        assert!(message.contains("Check terminal two"));
        assert!(!message.contains("Feedback only for Codex"));
        drop(hook);
        let closing = incoming.recv_blocking().unwrap();
        view.update_in(cx, |this, window, cx| {
            this.handle(closing, window, cx);
            assert!(this.plan_reviews.is_empty());
        });
        server.join().unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(codex_path).unwrap();
    }

    const PLAN_GRID: &str = "window::canvas_view::input_tests::plan_grid_flow";

    #[test]
    fn a_plan_opens_beside_its_session() { in_own_process(PLAN_GRID); }

    /// `agents.plan_view = "grid"`: the plan and its session fill the canvas until it is approved.
    #[gpui::test]
    fn plan_grid_flow(cx: &mut TestAppContext) {
        use crate::plan_review::ReviewId;
        if !running_alone(PLAN_GRID) { return; }
        let (view, cx) = panes(cx);
        let path = std::env::temp_dir().join(format!("canopy-plan-grid-{}.md", std::process::id()));
        let (reply, answer) = std::sync::mpsc::channel();
        let ask = |this: &mut AppWindow, id: u64, text: &str, window: &mut Window, cx: &mut Context<AppWindow>| {
            std::fs::write(&path, text).unwrap();
            let request = crate::plan_review::claude_request(&json!({
                "hook_event_name":"PermissionRequest", "tool_name":"ExitPlanMode", "session_id":"s", "cwd":"/",
                "tool_input":{"planFilePath":path,"plan":text},
            }), Some("t1")).unwrap().unwrap();
            this.begin_plan_review(ReviewId(id), request, reply.clone(), window, cx).unwrap();
            this.canvas_state.settle_for_test();
        };
        let grid = |this: &AppWindow| this.canvas_state.tile.as_ref().map(|tile| tile.tree.as_ref().unwrap().leaves().into_iter().map(str::to_owned).collect::<Vec<_>>());
        let toasts = |this: &AppWindow| this.overlays.iter().filter(|o| this.copies[&o.slot].inst.props.to_string().contains("Plan ready")).count();
        view.update_in(cx, |this, window, cx| {
            this.listed_once = false;
            this.canvas_state.doc.panes.retain(|p| p.id == "t1");
            let (home, camera) = (this.canvas_state.doc.panes[0].rect, this.canvas_state.doc.camera);
            // Working in the session itself is not being elsewhere.
            this.canvas_state.selected = vec!["t1".into()];
            ask(this, 1, "# One\n", window, cx);
            let file = path.canonicalize().unwrap().to_str().unwrap().to_owned();
            let plan = this.canvas_state.doc.panes[1].id.clone();
            assert_eq!(grid(this), Some(vec!["t1".into(), plan.clone()]), "the session, then its plan");
            assert!(this.canvas_state.file.is_none() && !this.canvas_state.doc.docked(&plan), "no tab");
            assert_eq!(toasts(this), 0);
            // Request changes keeps the grid, and the next version lands in it.
            this.decide_plan_review(&file, ReviewId(1), PlanReviewAction::RequestChanges(None), window, cx);
            assert_eq!(answer.try_recv().unwrap()["decision"], "changes");
            ask(this, 2, "# Two\n", window, cx);
            assert_eq!(grid(this).map(|g| g.len()), Some(2));
            let decide = |action: &str| json!({"path":file,"review":2,"action":action});
            assert!(this.run_as("plan.decide", decide("accept"), false, window, cx)["error"].is_string(), "never an agent");
            this.run_as("plan.decide", decide("accept"), true, window, cx);
            this.canvas_state.settle_for_test();
            assert_eq!(answer.try_recv().unwrap()["decision"], "approve");
            assert_eq!((grid(this), this.canvas_state.doc.panes[0].rect), (None, home), "back to the view from before");
            assert_eq!(this.canvas_state.motion_target_for_test(), camera);
            assert!(this.canvas_state.doc.panes.iter().any(|p| p.id == plan), "the plan stays as a pane");

            // Writing somewhere else: nothing moves, a toast opens it.
            let writing = cx.focus_handle();
            writing.focus(window, cx);
            ask(this, 3, "# Three\n", window, cx);
            assert_eq!((grid(this), toasts(this)), (None, 1));
            assert!(writing.is_focused(window), "the keyboard stays where the user writes");
            assert!(this.run_as("plan.show", json!({"plan":plan,"session":"t1"}), false, window, cx)["error"].is_string());
            this.person.plan_side = crate::settings::Side::Left;
            this.run_as("plan.show", json!({"plan":plan,"session":"t1"}), true, window, cx);
            this.canvas_state.settle_for_test();
            assert_eq!(grid(this), Some(vec![plan.clone(), "t1".into()]), "plan.side = left");
            // Edit plan moves it into a tab, and the grid ends.
            this.file_mode_command(&json!({"path":file,"mode":"source"}), window, cx);
            assert_eq!(this.canvas_state.shown_mode(&super::FileHost::Panel, &file), super::FileMode::Source);
            assert!(grid(this).is_none() && this.plan_reviews.contains_key(&file));
            this.file_mode_command(&json!({"path":file,"mode":"preview"}), window, cx);
            // Closing the plan hands the decision back to the terminal.
            this.close_boxed_panes(std::slice::from_ref(&plan), cx);
            assert!(this.plan_reviews.is_empty());

            // A grid the user made keeps its other panes when the plan is done.
            this.canvas_state.file = None;
            this.focus.focus(window, cx);
            this.live.insert("t9".into(), json!({"state":"live"}));
            this.canvas_state.doc.panes.push(serde_json::from_value(json!({"id":"t9","kind":"terminal","props":{"size":[400,250]},"rect":[900,120,400,250],"z":5})).unwrap());
            this.canvas_state.selected = vec!["t9".into(), "t1".into()];
            this.tile_canvas(true, window, cx);
            ask(this, 4, "# Four\n", window, cx);
            assert_eq!(grid(this).map(|g| g.len()), Some(3));
            this.decide_plan_review(&file, ReviewId(4), PlanReviewAction::Accept, window, cx);
            assert_eq!(grid(this), Some(vec!["t1".into(), "t9".into()]));
            this.tile_canvas(false, window, cx);
            assert_eq!(grid(this).map(|g| g.len()), Some(2), "and the plan does not come back into it");
        });
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn background_session_plans_open_beside_the_others() { in_own_process(PLAN_HOSTED); }

    /// Claude's daemon hosts background sessions, so their hooks name no terminal.
    #[gpui::test]
    fn hosted_plans_flow(cx: &mut TestAppContext) {
        use crate::comments::{Anchor, Target};
        use crate::plan_review::ReviewId;
        if !running_alone(PLAN_HOSTED) { return; }
        let (view, cx) = panes(cx);
        let review = |name: &str, terminal: Option<&str>, folder: &Path| {
            let path = std::env::temp_dir().join(format!("canopy-hosted-{name}-{}.md", std::process::id()));
            let content = format!("# Plan {name}\n");
            std::fs::write(&path, &content).unwrap();
            crate::plan_review::claude_request(&json!({
                "hook_event_name":"PermissionRequest", "tool_name":"ExitPlanMode", "session_id":name, "cwd":folder,
                "tool_input":{"planFilePath":path,"plan":content},
            }), terminal).unwrap().unwrap()
        };
        view.update_in(cx, |this, window, cx| {
            let home = super::super::home();
            let folder = |space: &str| Path::new(&home).join(space);
            for (space, terminal) in [("one", "t2"), ("two", "t3")] {
                this.model.add_space(space, space, folder(space).to_str().unwrap(), crate::model::Tab::new(space, "", space, terminal));
                this.canvas_state.doc.cameras.insert(space.into(), Default::default());
                this.live.insert(terminal.into(), json!({"state":"live","pid":2}));
            }
            this.person.agents_plan_view = crate::settings::PlanView::Tab;
            this.go_room(Some("one".into()), window, cx);
            let requests = [
                review("terminal", Some("t2"), &folder("one")),
                review("worktree", None, &folder("one").join(".claude/worktrees/fix")),
                review("nowhere", None, Path::new("/nowhere")),
                review("offscreen", None, &folder("two")),
            ];
            let paths = requests.clone().map(|request| request.path.to_str().unwrap().to_owned());
            let (reply, answer) = std::sync::mpsc::channel();
            for (id, request) in requests.into_iter().enumerate() {
                this.begin_plan_review(ReviewId(id as u64), request, reply.clone(), window, cx).unwrap();
            }
            let open = |this: &AppWindow| this.canvas_state.panel_tabs().filter_map(|tab| tab.file().cloned()).collect::<Vec<_>>();
            assert_eq!(open(this), paths[..3], "every plan of this space has its tab");
            assert_eq!(this.canvas_state.file_path(), Some(&paths[2]), "the newest one is in front");
            this.go_room(Some("two".into()), window, cx);
            assert_eq!(open(this), paths[3..], "a plan waits in the space its folder belongs to");

            this.decide_plan_review(&paths[3], ReviewId(3), PlanReviewAction::AcceptWithComments, window, cx);
            assert!(this.plan_reviews.contains_key(&paths[3]) && answer.try_recv().is_err(), "nothing to add yet");
            let target = Target::Plan(paths[3].clone().into());
            this.add_comment_draft(target, Anchor::Text { start: 2, end: 6, quote: "Plan".into() }, String::new(), [20., 20.], window, cx).unwrap();
            let (_, draft) = this.canvas_state.text_comment_editor.clone().unwrap();
            this.canvas_state.comment_inputs[&draft].update(cx, |input, cx| input.set_value("Skip the cache", window, cx));
            this.decide_plan_review(&paths[3], ReviewId(3), PlanReviewAction::AcceptWithComments, window, cx);
            let approved = answer.try_recv().unwrap();
            assert_eq!((&approved["decision"], &approved["mode"]), (&json!("approve"), &json!("auto")));
            let plan = approved["plan"].as_str().unwrap();
            assert!(plan.starts_with("# Plan offscreen\n") && plan.contains("> Plan\n\nSkip the cache"), "{plan}");
            assert_eq!(this.plan_reviews.len(), 3, "the other reviews still wait");
            for (label, action) in super::plan_actions(false, true, false) {
                let args = json!({"path":paths[0],"review":0,"action":action});
                assert!(this.run_as("plan.decide", args.clone(), false, window, cx)["error"].is_string(), "an agent cannot: {label}");
                assert_eq!(serde_json::from_value::<PlanReviewAction>(args["action"].clone()).unwrap(), action);
            }
            assert!(this.plan_reviews.contains_key(&paths[0]));

            // The same session asks again: its old review goes, others stay.
            let (again, _again) = std::sync::mpsc::channel();
            let request = review("nowhere", None, Path::new("/nowhere"));
            let session = request.session_id.clone();
            this.begin_plan_review(ReviewId(9), request, again, window, cx).unwrap();
            assert_eq!(answer.try_recv().unwrap()["decision"], "cancel");
            assert!(this.plan_reviews[&paths[2]].id == ReviewId(9));
            let stale = this.run_as("plan.decide", json!({"path":paths[2],"review":2,"action":"accept"}), true, window, cx);
            assert!(stale["error"].is_string() && this.plan_reviews.contains_key(&paths[2]), "a menu opened on the old plan cannot approve the new one");
            this.run_as("plan.decide", json!({"path":paths[0],"review":0,"action":"accept"}), true, window, cx);
            assert_eq!(answer.try_recv().unwrap()["decision"], "approve", "the header button decides its plan");
            // Approved in Claude's own chooser.
            this.handle(crate::mods::Request::PlanAnswered(session), window, cx);
            assert!(!this.plan_reviews.contains_key(&paths[2]) && this.plan_reviews.len() == 1);
            for path in paths { std::fs::remove_file(path).unwrap(); }
        });
    }

    #[test]
    fn plan_panel_uses_full_panel() { in_own_process(PLAN_PANEL); }

    #[gpui::test]
    fn plan_uses_full_panel(cx: &mut TestAppContext) {
        if !running_alone(PLAN_PANEL) { return; }
        let (view, cx) = panes(cx);
        let doc_path = std::env::temp_dir().join(format!("canopy-panel-doc-{}.md", std::process::id()));
        let plan_path = std::env::temp_dir().join(format!("canopy-panel-plan-{}.md", std::process::id()));
        std::fs::write(&doc_path, "# Notes\n").unwrap();
        std::fs::write(&plan_path, "# Plan\n").unwrap();
        let doc_path = doc_path.canonicalize().unwrap().to_string_lossy().into_owned();
        let plan_path = plan_path.canonicalize().unwrap().to_string_lossy().into_owned();
        view.update_in(cx, |this, window, cx| {
            this.listed_once = false;
            this.canvas_state.doc.panel.tree_hidden = false;
            this.open_preview(json!({"path":doc_path}), true, window, cx);
            this.open_preview(json!({"path":plan_path,"role":"plan"}), true, window, cx);
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |this, _| this.panel_mods().iter().any(|(slot, _)| slot == "canvas-tree")), "the files stay beside a plan");
        view.update_in(cx, |this, window, cx| {
            this.select_panel_tab(crate::canvas::PanelTab::doc(doc_path.clone()), window, cx);
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |this, _| this.panel_mods().iter().any(|(slot, _)| slot == "canvas-tree")));
        view.update_in(cx, |this, window, cx| {
            this.select_panel_tab(crate::canvas::PanelTab::plan(plan_path.clone(), None, None), window, cx);
        });
        cx.run_until_parked();
        assert!(!view.read_with(cx, |this, _| this.canvas_state.doc.panel.tree_hidden));
        let _ = std::fs::remove_file(doc_path);
        let _ = std::fs::remove_file(plan_path);
    }

    #[gpui::test]
    fn wheel_over_file_panel(cx: &mut TestAppContext) {
        if !running_alone(PANEL_WHEEL) { return; }
        let (view, cx) = panes(cx);
        let path = std::env::temp_dir().join(format!("canopy-panel-wheel-{}.md", std::process::id()));
        std::fs::write(&path, "A paragraph of text.\n\n".repeat(150)).unwrap();
        let path = path.canonicalize().unwrap().to_string_lossy().into_owned();
        view.update_in(cx, |this, window, cx| {
            // File tabs can open before the core sends its first listing.
            this.listed_once = false;
            this.canvas_state.doc.panel.tree_hidden = true;
            // The same file as a canvas pane keeps its own scroll.
            this.canvas_state.doc.panes.push(serde_json::from_value(json!({
                "id":"f1","kind":"file","props":{"path":path},"rect":[100,120,300,200],"z":3
            })).unwrap());
            this.open_preview(json!({"path":path}), true, window, cx);
        });
        cx.run_until_parked();
        let position = view.read_with(cx, |this, _| this.bounds.borrow()["canvas-panel"].center());
        let offset_in = |cx: &mut VisualTestContext, host: super::FileHost| {
            view.read_with(cx, |this, cx| this.canvas_state.previews.get(&path).and_then(|p| p.views.get(&host))
                .map(|text| text.read(cx).list_state().scroll_px_offset_for_scrollbar()))
        };
        let offset = |cx: &mut VisualTestContext| offset_in(cx, super::FileHost::Panel);
        let card = |cx: &mut VisualTestContext| offset_in(cx, super::FileHost::Card { pane: "f1".into() });
        let (before, card_before) = (offset(cx), card(cx));
        assert!(card_before.is_some(), "the pane has its own view of the file");
        cx.simulate_event(ScrollWheelEvent {
            position, delta: ScrollDelta::Pixels(point(px(0.), px(-120.))),
            modifiers: Modifiers::default(), touch_phase: TouchPhase::Moved,
        });
        cx.run_until_parked();
        let after = offset(cx);
        let card_after = card(cx);
        let _ = std::fs::remove_file(path);
        assert!(before.zip(after).is_some_and(|(before, after)| before != after),
            "a Markdown tab has a preview that scrolls on a plain wheel event");
        assert_eq!(card_after, card_before, "scrolling the tab leaves the pane's view where it was");
    }

    #[gpui::test]
    fn resize_over_panes(cx: &mut TestAppContext) {
        if !running_alone(RESIZE) { return; }
        let (view, cx) = panes(cx);
        let bounds = view.update(cx, |this, _| this.bounds.borrow()["canopy-canvas"]);
        let at = |x, y| bounds.origin + point(px(x), px(y));
        let none = Modifiers::default();
        let left = MouseButton::Left;
        let rect = |cx: &mut VisualTestContext, id| view.read_with(cx, |this, _| this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap().rect.array());

        let grid = |cx: &mut VisualTestContext| view.read_with(cx, |this, cx| {
            this.terms.get(&super::cell_slot("t1")).unwrap().view.read(cx).dimensions()
        });
        let before_grid = grid(cx);
        cx.simulate_mouse_down(at(104., 188.), left, none);
        cx.simulate_mouse_move(at(150., 188.), left, none);
        assert!(view.read_with(cx, |this, _| this.canvas_state.layout_motion.is_none()), "resize follows the pointer without layout motion");
        cx.update(|window, cx| window.simulate_next_frame(cx));
        assert_ne!(grid(cx), before_grid, "the terminal reflows before release");
        cx.simulate_mouse_up(at(150., 188.), left, none);
        assert_eq!(rect(cx, "t1"), [146., 120., 354., 250.]);

        cx.simulate_mouse_down(at(564., 430.), left, none);
        cx.simulate_mouse_move(at(600., 430.), left, none);
        cx.simulate_mouse_up(at(600., 430.), left, none);
        assert_eq!(rect(cx, "p1"), [596., 350., 264., 180.]);

        let position = point(bounds.left() + px(4.), bounds.top() + px(188.));
        cx.simulate_mouse_down(at(150., 188.), left, none);
        cx.simulate_mouse_move(position, left, none);
        let before = rect(cx, "t1");
        cx.update(|window, cx| window.simulate_next_frame(cx));
        let camera_x = view.read_with(cx, |this, _| this.canvas_state.doc.camera.origin()[0]);
        assert!(camera_x < 0.);
        let after = rect(cx, "t1");
        assert!((after[0] - before[0] - camera_x).abs() < 0.001, "the resized edge follows the pointer as the canvas pans");
        cx.simulate_mouse_up(position, left, none);
        cx.update(|window, cx| window.simulate_next_frame(cx));
        assert_eq!(view.read_with(cx, |this, _| this.canvas_state.doc.camera.origin()[0]), camera_x, "release stops edge scrolling");
    }
}

#[cfg(test)]
mod terminal_label_tests {
    use super::{terminal_label, program_icon};
    use serde_json::json;
    #[test]
    fn names_say_what_runs() {
        let claude = |title: &str| json!({"status":"idle","cwd":"/w/canopy","title":title,
            "program":{"key":"claude","name":"Claude Code","agent":true,"shell":false}});
        assert_eq!(terminal_label(None, &claude("")), "Claude Code");
        assert_eq!(terminal_label(None, &claude("Claude Code")), "Claude Code");
        assert_eq!(terminal_label(None, &claude("~/w/canopy")), "Claude Code");
        assert_eq!(terminal_label(None, &claude("canopy")), "Claude Code");
        // The agent's own title never names the cell.
        assert_eq!(terminal_label(None, &claude("Fix pill labels")), "Claude Code");
        // Before the agent reports: no status, no agent flag, argv full of flags.
        let early = json!({"foreground":{"argv":["claude","--settings","{\"hooks\":{}}"]},"program":{"key":"claude","name":"Claude Code"}});
        assert_eq!(terminal_label(None, &early), "Claude Code");
        assert_eq!(terminal_label(Some("review"), &claude("Fix pill labels")), "review");
        assert_eq!(terminal_label(Some("claude"), &claude("")), "Claude Code");
        let shell = json!({"foreground":{"argv":["zsh"]},"program":{"key":"shell","name":"zsh","shell":true}});
        assert_eq!(terminal_label(Some(""), &shell), "zsh");
        let uv = json!({"foreground":{"argv":["uv","run","main.py"]},"program":{"key":"uv","name":"uv","shell":false}});
        assert_eq!(terminal_label(None, &uv), "uv");
        let wrapped = json!({"foreground":{"argv":["/bin/zsh","-lic","\"$@\"; exec \"$0\" -li","/bin/zsh","claude"]},"program":{"key":"zsh","name":"zsh","shell":false}});
        assert_eq!(terminal_label(None, &wrapped), "claude");
    }

    /// Quick commands use their label and glyph, with pane names taking precedence.
    #[test]
    fn quick_command_names_and_icons() {
        let rec = json!({"labels":{"canopy.command":"api","canopy.command.name":"compose up"},"program":{"shell":true,"key":"shell","name":"shell"}});
        assert_eq!(terminal_label(None, &rec), "compose up");
        assert_eq!(terminal_label(Some("mine"), &rec), "mine");
        assert_eq!(program_icon(&rec), ("icons/zap.svg".to_owned(), true));
    }
}

#[cfg(test)]
mod spacing_membership_tests {
    use super::{cell_space, model};
    use std::collections::HashMap;
    use serde_json::json;
    #[test]
    fn children_inherit_spaces_without_looping_on_bad_parent_edges() {
        let mut model = model::Model::default();
        model.spaces.push(model::Space { id:"s".into(),name:"work".into(),folder:"/tmp".into(),machine:None,
            tabs:vec![model::Tab::new("tab","parent","pane","parent")],active:None,rest:Default::default() });
        let live = HashMap::from([
            ("child".into(),json!({"parent":"parent"})),
            ("grandchild".into(),json!({"parent":"child"})),
            ("cycle".into(),json!({"parent":"cycle"})),
        ]);
        assert_eq!(cell_space(&model,&live,"grandchild").unwrap().id,"s");
        assert!(cell_space(&model,&live,"cycle").is_none());
        assert!(cell_space(&model,&live,"missing").is_none());
    }
}

#[cfg(test)]
mod settings_tests {
    use super::{settings, point, px, TestAppContext, json};
    use super::super::tests::{in_own_process, open_window, running_alone};
    const TEST: &str = "window::canvas_view::settings_tests::drop_layout";

    #[test]
    fn drop_waits_for_release() { in_own_process(TEST); }

    #[test]
    fn pane_moves_follow_frames_and_flush_on_release() {
        in_own_process("window::canvas_view::settings_tests::queued_moves");
    }

    #[gpui::test]
    fn queued_moves(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::settings_tests::queued_moves") { return; }
        let (view, cx) = open_window(cx, "probe", "", json!({"id":"root","type":"row","children":[]}));
        let x = |doc: &crate::canvas::Document| [doc.panes[0].rect.x, doc.panes[1].rect.x];
        let solves = view.update_in(cx, |this, window, cx| {
            this.person.canvas_push = settings::CanvasPush::Live;
            this.canvas_state.doc.camera.zoom_at(1., [0., 0.]);
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[200,100]},"rect":[0,0,200,100],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[200,100]},"rect":[300,0,200,100],"z":1},
                {"id":"t3","kind":"terminal","props":{"size":[200,100]},"rect":[520,0,200,100],"z":2}
            ])).unwrap();
            this.canvas_state.selected = vec!["t1".into(), "t2".into()];
            this.begin_layout();
            this.canvas_state.drag = Some((Some("t1".into()), point(px(0.), px(0.))));
            let solves = this.canvas_state.layout_solves;
            for at in [90., 230., 200.] {
                assert!(this.queue_canvas_move(point(px(at), px(0.)), window, cx));
            }
            assert_eq!(x(&this.canvas_state.doc), [0., 300.]);
            assert_eq!(this.canvas_state.layout_solves, solves);
            solves
        });

        cx.update(|window, cx| window.simulate_next_frame(cx));
        view.update_in(cx, |this, window, cx| {
            assert_eq!(this.canvas_state.layout_solves, solves + 1);
            assert_eq!(x(&this.canvas_state.doc), [200., 500.]);
            assert_eq!(x(this.canvas_state.shown.as_ref().unwrap()), [200., 500.]);
            assert_ne!(this.canvas_state.doc.panes[2].rect.array(), [520., 0., 200., 100.]);

            assert!(this.queue_canvas_move(point(px(245.), px(0.)), window, cx));
            this.end_canvas_drag(cx);
            assert_eq!(x(&this.canvas_state.doc), [245., 545.]);
            assert_eq!(this.canvas_state.layout_solves, solves + 2);
        });

        cx.update(|window, cx| window.simulate_next_frame(cx));
        view.update_in(cx, |this, window, cx| {
            assert_eq!(x(&this.canvas_state.doc), [245., 545.]);
            assert_eq!(this.canvas_state.layout_solves, solves + 2);

            this.canvas_state.doc.camera.zoom_at(2., [0., 0.]);
            this.canvas_state.doc.panes[2].pinned = Some([10., 20., 240., 120.]);
            this.begin_layout();
            this.canvas_state.preview_drag = Some(("t3".into(), None, point(px(0.), px(0.))));
            assert!(this.queue_canvas_move(point(px(30.), px(15.)), window, cx));
            this.end_canvas_drag(cx);
            assert_eq!(this.canvas_state.doc.panes[2].pinned, Some([40., 35., 240., 120.]));
            assert_eq!(this.canvas_state.layout_solves, solves + 2);
        });
    }

    #[gpui::test]
    fn drop_layout(cx: &mut TestAppContext) {
        if !running_alone(TEST) { return; }
        let (view, cx) = open_window(cx, "probe", "", json!({"id":"root","type":"row","children":[]}));
        view.update_in(cx, |this, _, cx| {
            this.person.canvas_push = settings::CanvasPush::Drop;
            for resize in [false, true] {
                this.canvas_state.doc.panes = serde_json::from_value(json!([
                    {"id":"t1","kind":"terminal","props":{"size":[200,100]},"rect":[0,0,200,100],"z":0},
                    {"id":"t2","kind":"terminal","props":{"size":[200,100]},"rect":[400,0,200,100],"z":1}
                ])).unwrap();
                this.begin_layout();
                if resize {
                    this.canvas_state.cell_resize = Some(("t1".into(), point(px(0.),px(0.))));
                    *this.canvas_state.doc.panes[0].size_mut().unwrap() = [500.,100.];
                } else {
                    this.canvas_state.drag = Some((Some("t1".into()), point(px(0.),px(0.))));
                    this.canvas_state.doc.panes[0].rect.x = 400.;
                }
                let neighbour = this.canvas_state.doc.panes[1].rect;
                this.solve_layout(Some("t1"), None, cx);
                assert_eq!(this.canvas_state.doc.panes[1].rect, neighbour);
                this.end_canvas_drag(cx);
                assert_ne!(this.canvas_state.doc.panes[1].rect, neighbour);
                assert!(this.canvas_state.pending_layout.is_none());
            }
        });
    }
}

#[cfg(test)]
mod tile_tests {
    use super::{TestAppContext, json};
    use gpui::{point, px, Modifiers, MouseButton, MouseDownEvent};
    use super::super::tests::{in_own_process, open_window, running_alone};
    const TEST: &str = "window::canvas_view::tile_tests::tile_toggles";

    /// No pane covers another: what leaving a grid by hand must leave.
    fn assert_apart(doc: &crate::canvas::Document) {
        for (i, a) in doc.panes.iter().enumerate() {
            for b in &doc.panes[i + 1..] {
                assert!(!crate::canophy::units::intersects(a.footprint(), b.footprint()), "{} covers {}", a.id, b.id);
            }
        }
    }
    const ENTER: &str = "window::canvas_view::tile_tests::enter_tiled_pane";
    const TEXT: &str = "window::canvas_view::tile_tests::tiles_share_one_text_zoom";

    #[test]
    fn tiled_terminals_share_text_zoom() { in_own_process(TEXT); }

    /// Panes zoomed apart on the canvas read at one size while tiled, starting at
    /// `tile.text_zoom`, the zoom keys size them together, and leaving tile view gives each its own back.
    #[gpui::test]
    fn tiles_share_one_text_zoom(cx: &mut TestAppContext) {
        if !running_alone(TEXT) { return; }
        let (view, cx) = open_window(cx, "tile-text", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1}
            ])).unwrap();
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({"address":t,"state":"live"})); }
            this.sync(window, cx);
        });
        cx.run_until_parked();
        let zooms = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, cx| ["t1", "t2"].map(|t| {
            this.terms.get(&super::cell_slot(t)).map(|term| term.view.read(cx).text_zoom()).expect("a terminal view")
        }));
        view.update_in(cx, |this, window, cx| {
            this.terms[&super::cell_slot("t1")].view.update(cx, |v, cx| v.zoom_text(Some(2.), cx));
            this.canvas_state.doc.camera = crate::canophy::Camera::new(0., 0., 0.8);
            this.canvas_state.selected = vec!["t1".into(), "t2".into()];
            this.tile_canvas(true, window, cx);
        });
        assert_eq!(zooms(cx), [0.85, 0.85], "tiles start at `tile.text_zoom`, whatever the canvas showed");
        view.update_in(cx, |this, window, cx| this.canvas_command("canvas.zoom_in", window, cx));
        let [a, b] = zooms(cx);
        assert!(a == b && (a - 0.935).abs() < 1e-5, "zoom sizes every tile together: {a} {b}");
        view.update_in(cx, |this, window, cx| this.canvas_command("canvas.zoom_reset", window, cx));
        assert_eq!(zooms(cx), [0.85, 0.85], "reset goes back to the starting size");
        view.update_in(cx, |this, window, cx| this.tile_canvas(true, window, cx));
        assert_eq!(zooms(cx), [2., 1.]);
    }

    #[test]
    fn double_click_keeps_the_tiled_view() { in_own_process(ENTER); }

    #[gpui::test]
    fn enter_tiled_pane(cx: &mut TestAppContext) {
        if !running_alone(ENTER) { return; }
        let (view, cx) = open_window(cx, "tile-enter", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1}
            ])).unwrap();
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({})); }
            let keys = if cfg!(target_os = "macos") { include_str!("../../defaults/keys.macos.json") } else { include_str!("../../defaults/keys.json") };
            crate::keys::install(crate::keys::parse(keys).unwrap(), cx);
            this.layout_name = "main".into();
            this.person.zoom_on_enter = true;
            this.person.tile_focus_grows = false;
            this.canvas_state.selected = vec!["t1".into(), "t2".into()];
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        let (position, rect, camera) = view.read_with(cx, |this, _| {
            let pane = &this.canvas_state.doc.panes[0];
            let camera = this.canvas_state.doc.camera;
            let [x, y, w, h] = crate::canophy::layout(camera, pane).screen;
            (this.bounds.borrow()["canopy-canvas"].origin + point(px(x + w / 2.), px(y + h / 2.)), pane.rect, camera)
        });
        for click_count in [1, 2] {
            cx.simulate_event(MouseDownEvent { position, modifiers: Modifiers::default(), button: MouseButton::Left, click_count, first_mouse: false });
            cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
        }
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert_eq!(this.canvas_state.entered(), Some("t1"));
            assert_eq!(this.canvas_state.doc.panes[0].rect, rect);
            assert_eq!(this.canvas_state.doc.camera, camera);
            assert!(this.canvas_state.motion.camera.target().is_none());
        });

        cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-alt-right" } else { "alt-right" });
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| {
            assert_eq!(this.canvas_state.entered(), Some("t2"), "pane.go reaches the canvas from an entered terminal");
            let area = this.canvas_state.tile.as_ref().unwrap().area;
            let split = this.canvas_state.doc.panes[1].rect;
            this.run_key("pane.zoom", json!({}), window, cx);
            assert_eq!(this.canvas_state.doc.panes[1].rect.array(), area);
            assert_eq!(this.canvas_state.doc.panes[0].rect, rect, "zoom leaves the other pane's geometry intact");
            this.run_key("pane.zoom", json!({}), window, cx);
            assert_eq!(this.canvas_state.doc.panes[1].rect, split);
            this.canvas_state.mode = true;
            this.focus.focus(window, cx);
        });
        cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-ctrl-left" } else { "ctrl-alt-shift-left" });
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert!(this.canvas_state.doc.panes[0].rect.w < rect.w, "pane.resize reaches the split from canvas mode");
        });
    }

    const DROP: &str = "window::canvas_view::tile_tests::dragging_a_grip_previews_and_makes_the_split";
    #[test]
    fn grip_drag_drop_check() { in_own_process(DROP); }

    /// Dragging a pane's grip over another tile previews the shape the drop makes, then makes it.
    #[gpui::test]
    fn dragging_a_grip_previews_and_makes_the_split(cx: &mut TestAppContext) {
        if !running_alone(DROP) { return; }
        let (view, cx) = open_window(cx, "tile-drop", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1},
                {"id":"t3","kind":"terminal","props":{"size":[600,400]},"rect":[0,500,600,400],"z":2}
            ])).unwrap();
            for t in ["t1", "t2", "t3"] { this.live.insert(t.into(), json!({})); }
            this.canvas_state.selected = vec!["t1".into(), "t2".into(), "t3".into()];
            // The file column stays: sliding shut, it would cover the left tile for a moment.
            this.person.tile_close_dock = false;
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        // A point `fx`, `fy` of the way across a tile, in window coordinates.
        let spot = |cx: &gpui::VisualTestContext, id: &str, fx: f32, fy: f32| view.read_with(cx, |this, _| {
            let [x, y, w, h] = this.canvas_state.marquee_cells.borrow()[id];
            this.canvas_bounds().unwrap().origin + point(px(x + w * fx), px(y + h * fy))
        });
        let rect = |cx: &gpui::VisualTestContext, id: &str| view.read_with(cx, |this, _| {
            this.canvas_state.tile.as_ref().unwrap().tree.as_ref().unwrap()
                .rects(this.canvas_state.tile.as_ref().unwrap().area, this.person.tile_gap).into_iter().find(|(k, _)| k == id).unwrap().1
        });
        let t1 = rect(cx, "t1");

        // A new pane's shell is born at the grid its pane will have, so nothing it prints
        // (zsh pads its `%` mark to the width it starts at) is rewrapped by a later resize.
        view.update_in(cx, |this, window, _| {
            let default = this.person.terminal_size;
            let split = this.new_pane_grid(Some(("t1", crate::canophy::Direction::Right)), window);
            assert!(split.0 < default[0], "a split tile is narrower than the default pane: {split:?}");
            // Outside a split the default pane's own grid comes back.
            assert_eq!(this.new_pane_grid(None, window), (default[0], default[1]));
        });

        // Over the middle of t1: the preview is t1's own shape (a swap).
        let middle = spot(cx, "t1", 0.5, 0.5);
        view.update(cx, |this, _| {
            this.canvas_state.tile.as_mut().unwrap().swap_drag = Some("t3".into());
            assert!(this.update_drop(middle));
            let drop = this.canvas_state.tile.as_ref().unwrap().drop.as_ref().unwrap();
            assert_eq!((drop.target.as_str(), drop.zone), ("t1", None));
        });

        // Over t1's left edge: the preview is t3 standing left of t1.
        let edge = spot(cx, "t1", 0.05, 0.5);
        view.update(cx, |this, _| {
            assert!(this.update_drop(edge));
            let tile = this.canvas_state.tile.as_ref().unwrap();
            let drop = tile.drop.as_ref().unwrap();
            assert_eq!((drop.target.as_str(), drop.zone), ("t1", Some(crate::canophy::Direction::Left)));
            assert!(drop.rect[2] < this.canvas_state.doc.camera.rect_to_screen(t1)[2], "the preview takes part of t1");
            assert!(!this.update_drop(edge), "the same spot is not a change");
        });

        // Releasing there makes it: t3 sits left of t1, level with it, and the preview is gone.
        view.update_in(cx, |this, window, cx| assert!(this.end_tile_swap(edge, window, cx)));
        cx.run_until_parked();
        let (t3, t1_after) = (rect(cx, "t3"), rect(cx, "t1"));
        assert!(t3[0] < t1_after[0] && t3[1] == t1_after[1] && t3[3] == t1_after[3], "t3 {t3:?} t1 {t1_after:?}");
        view.read_with(cx, |this, _| {
            let tile = this.canvas_state.tile.as_ref().unwrap();
            assert!(tile.drop.is_none() && tile.swap_drag.is_none());
        });
    }

    const SHEET: &str = "window::canvas_view::tile_tests::the_grid_sheet";

    #[test]
    fn the_grid_is_one_sheet_over_a_tucked_toolbar() { in_own_process(SHEET); }

    /// Law 12 and the tucked toolbar: cells cover the sheet on whole pixels, and neither raising
    /// the toolbar nor a moving side resizes what runs inside before it should.
    #[gpui::test]
    fn the_grid_sheet(cx: &mut TestAppContext) {
        if !running_alone(SHEET) { return; }
        let (view, cx) = open_window(cx, "sheet", "", json!({"id":"root","type":"canvas",
            "floating":[{"id":"toolbar","content":{"mod":"toolbar"},"edge":"bottom","align":"center"}]}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1},
                {"id":"t3","kind":"terminal","props":{"size":[600,400]},"rect":[0,500,600,400],"z":2}
            ])).unwrap();
            for t in ["t1", "t2", "t3"] { this.live.insert(t.into(), json!({})); }
            this.canvas_state.doc.wires.push(crate::canvas::Wire { a: "t1".into(), b: "t2".into(), born: false });
            assert_eq!(this.wire_edges().len(), 1);
            this.run_key("canvas.tile", json!({}), window, cx);
            this.canvas_state.settle_for_test();
            assert!(this.wire_edges().is_empty(), "a grid draws no wires");
            cx.notify();
        });
        let frame = |cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, cx| window.simulate_next_frame(cx));
            view.update(cx, |this, cx| { this.canvas_state.settle_for_test(); cx.notify(); });
            cx.run_until_parked();
        };
        frame(cx);
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        frame(cx);
        let cells = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| {
            let tile = this.canvas_state.tile.as_ref().unwrap();
            (tile.area, tile.rects(0.))
        });
        let (area, placed) = cells(cx);
        let filled: f32 = placed.iter().map(|(_, [_, _, w, h])| w * h).sum();
        assert!((filled - area[2] * area[3]).abs() < 1., "no gap, no empty cell: {placed:?} in {area:?}");
        cx.update(|window, _| {
            for v in placed.iter().flat_map(|(_, [x, y, w, h])| [x - area[0], y - area[1], x + w - area[0], y + h - area[1]]) {
                assert!((v * window.scale_factor()).fract().abs() < 0.001, "edges sit on device pixels: {placed:?}");
            }
        });

        let canvas = view.read_with(cx, |this, _| this.canvas_bounds().unwrap());
        let edge = point(canvas.center().x, canvas.bottom() - px(2.));
        let raised = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| this.tucked_by(0., 100.) == 0.);
        assert!(!raised(cx));
        cx.simulate_mouse_move(edge, None, Modifiers::default());
        frame(cx);
        assert!(raised(cx), "the pointer at the bottom edge brings the toolbar up");
        assert_eq!(cells(cx), (area, placed.clone()), "raising it never resizes a cell");
        cx.simulate_mouse_move(canvas.center(), None, Modifiers::default());
        frame(cx);
        assert!(!raised(cx), "and moving away hides it");
        // Focus events reach only an active window.
        cx.update(|window, _| window.activate_window());
        frame(cx);
        view.update_in(cx, |this, window, cx| { this.tools_focus[0].focus(window, cx); cx.notify(); });
        frame(cx);
        assert!(raised(cx), "the keyboard brings it up");
        assert_eq!(cells(cx), (area, placed.clone()));
        view.update_in(cx, |this, window, cx| { this.focus.focus(window, cx); cx.notify(); });
        frame(cx);
        assert!(!raised(cx));

        // A side that moves re-tiles at once; the programs inside hear of it once it rests.
        view.update_in(cx, |this, window, cx| { this.canvas_state.doc.panel.tree_hidden = true; this.sync(window, cx); cx.notify(); });
        frame(cx);
        assert_ne!(cells(cx).0, area, "the sheet follows the side");
        assert!(view.read_with(cx, |this, _| this.canvas_state.settling.is_some()));
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert!(view.read_with(cx, |this, _| this.canvas_state.settling.is_none()));

        // Always shown, the toolbar takes its own room instead.
        let tall = cells(cx).0[3];
        view.update_in(cx, |this, window, cx| {
            this.person.tile_toolbar = crate::settings::TileToolbar::Shown;
            this.tile_canvas(false, window, cx);
        });
        frame(cx);
        view.update_in(cx, |this, window, cx| this.tile_canvas(false, window, cx));
        assert!(raised(cx) && cells(cx).0[3] < tall, "{tall} {:?}", cells(cx).0);
    }

    const SAVED: &str = "window::canvas_view::tile_tests::saved_while_tiled";

    #[test]
    fn a_grid_is_never_what_gets_saved() { in_own_process(SAVED); }

    /// Quitting or crashing in a grid must leave canvas.json as leaving the grid would.
    #[gpui::test]
    fn saved_while_tiled(cx: &mut TestAppContext) {
        use crate::canophy::Camera;
        if !running_alone(SAVED) { return; }
        let (view, cx) = open_window(cx, "saved", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":3},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1},
                {"id":"f1","kind":"file","props":{"path":"/tmp/a.md"},"rect":[0,500,300,200],"z":2}
            ])).unwrap();
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({})); }
            let camera = Camera::new(-40., -30., 0.5);
            this.canvas_state.doc.camera = camera;
            this.person.tile_close_dock = true;
            this.person.tile_zoom_out = crate::settings::TileZoomOut::Ungroup;
            let geometry = |doc: &crate::canvas::Document| doc.panes.iter().map(|p| (p.id.clone(), p.rect, p.size(), p.z)).collect::<Vec<_>>();
            let before = geometry(&this.canvas_state.doc);
            let files = this.canvas_state.doc.panel.tree_hidden;
            let saved = |this: &mut super::AppWindow| {
                this.canvas_state.save.dirty = true;
                this.canvas_state.flush();
                crate::canvas::Document::load(&super::file("canvas.json")).unwrap().0
            };
            // Entered from a fitted pane: the fit is no part of it either.
            this.fit_pane("t1", window, cx);
            assert!(this.canvas_state.fit.is_some());
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            let disk = saved(this);
            assert_eq!((geometry(&disk), disk.panel.tree_hidden), (before.clone(), files), "as it was");
            // A pane opened in the grid, then one cell zoomed.
            this.live.insert("new".into(), json!({}));
            this.canvas_state.doc.panes.push(serde_json::from_value(json!({"id":"new","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":9})).unwrap());
            this.tile_canvas(false, window, cx);
            this.canvas_state.settle_for_test();
            this.run_key("pane.zoom", json!({"pane":"t2"}), window, cx);
            this.canvas_state.settle_for_test();
            let disk = saved(this);
            assert!(this.canvas_state.locked(), "saving leaves the grid on");
            assert_eq!(geometry(&disk)[..3], before[..], "every pane where it was");
            assert_eq!(disk.camera, this.canvas_state.tile.as_ref().unwrap().camera);
            let new = disk.panes[3].rect.array();
            assert!(disk.panes[..3].iter().all(|p| { let r = p.rect.array(); new[0] >= r[0] + r[2] || r[0] >= new[0] + new[2] || new[1] >= r[1] + r[3] || r[1] >= new[1] + new[3] }), "the new one lies clear: {new:?}");
            // The Grid button keeps them where the grid is instead, at their own sizes.
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            let sizes = |doc: &crate::canvas::Document| doc.panes.iter().map(|p| (p.id.clone(), p.size(), p.z)).collect::<Vec<_>>();
            assert_eq!(sizes(&this.canvas_state.doc)[..3], sizes(&disk)[..3]);
            assert_apart(&this.canvas_state.doc);
        });
    }

    const KEPT: &str = "window::canvas_view::tile_tests::kept_grid";

    #[test]
    fn a_grid_stays_on_the_canvas_until_it_is_ungrouped() { in_own_process(KEPT); }

    /// Grid over two kept grids makes one of all their panes, every cell alike.
    #[test]
    fn two_grids_group_into_one_even_grid() { in_own_process(JOINED); }

    const JOINED: &str = "window::canvas_view::tile_tests::joined_grids";

    #[gpui::test]
    fn joined_grids(cx: &mut TestAppContext) {
        if !running_alone(JOINED) { return; }
        let (view, cx) = open_window(cx, "joined", "", json!({"id":"root","type":"canvas"}));
        cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(900.)));
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| {
            let at = |i: usize| [(i % 4) as f32 * 700., (i / 4) as f32 * 500.];
            this.canvas_state.doc.panes = (0..6).map(|i| serde_json::from_value(json!(
                {"id":format!("t{i}"),"kind":"terminal","props":{"size":[600,400]},"rect":[at(i)[0],at(i)[1],600,400],"z":i})).unwrap()).collect();
            for i in 0..6 { this.live.insert(format!("t{i}"), json!({})); }
            let start: Vec<_> = this.canvas_state.doc.panes.iter().map(|p| p.rect.array()).collect();
            let name = |ids: std::ops::Range<usize>| ids.map(|i| format!("t{i}")).collect::<Vec<_>>();
            for ids in [name(0..4), name(4..6)] {
                this.canvas_state.selected = ids;
                this.run_key("canvas.tile", json!({}), window, cx);
                this.canvas_state.settle_for_test();
                this.canvas_command("canvas.fit_all", window, cx);
                this.canvas_state.settle_for_test();
            }
            assert_eq!(this.canvas_state.doc.grids.len(), 2);

            // Evening out works on a grid left on the canvas too.
            let small = |this: &super::AppWindow| this.canvas_state.doc.panes.iter().skip(4).map(|p| p.rect.w.round()).collect::<Vec<_>>();
            let even = small(this);
            let grid = this.canvas_state.doc.grids.iter_mut().find(|g| g.tree.contains("t4")).unwrap();
            if let crate::canophy::Split::Node { kids, .. } = &mut grid.tree { kids[0].1 = 3.; }
            this.canvas_state.doc.seat_grids();
            assert_ne!(small(this), even);
            this.canvas_state.selected = vec!["t4".into()];
            this.run_key("pane.equalize", json!({}), window, cx);
            assert_eq!(small(this), even);

            this.canvas_state.selected = name(0..6);
            this.run_key("canvas.tile", json!({}), window, cx);
            this.canvas_state.settle_for_test();
            let cells: Vec<_> = this.canvas_state.doc.panes.iter().map(|p| p.rect).collect();
            assert!(this.canvas_state.locked());
            assert!(cells.iter().all(|r| (r.w - cells[0].w).abs() < 2. && (r.h - cells[0].h).abs() < 2.), "{cells:?}");
            this.canvas_command("canvas.fit_all", window, cx);
            this.canvas_state.settle_for_test();
            assert_eq!(this.canvas_state.doc.grids.len(), 1, "one grid now");
            this.run_key("canvas.ungroup", json!({"pane":"t0"}), window, cx);
            this.canvas_state.settle_for_test();
            assert!(this.canvas_state.doc.grids.is_empty());
            let sizes: Vec<_> = this.canvas_state.doc.panes.iter().map(|p| [p.rect.w, p.rect.h]).collect();
            assert_eq!(sizes, start.iter().map(|r| [r[2], r[3]]).collect::<Vec<_>>(), "each takes back its own size");
            assert_apart(&this.canvas_state.doc);
        });
    }

    /// Zooming out leaves the grid standing, a click opens it again, Ungroup puts the panes back.
    #[gpui::test]
    fn kept_grid(cx: &mut TestAppContext) {
        use crate::canophy::{Camera, Intent};
        use gpui::{PinchEvent, TouchPhase};
        if !running_alone(KEPT) { return; }
        let (view, cx) = open_window(cx, "kept", "", json!({"id":"root","type":"canvas"}));
        let sizes = |this: &super::AppWindow| this.canvas_state.doc.panes.iter().map(|p| p.size()).collect::<Vec<_>>();
        let rects = |this: &super::AppWindow| this.canvas_state.doc.panes.iter().map(|p| p.rect.array()).collect::<Vec<_>>();
        let start = vec![[0., 0., 600., 400.], [700., 0., 600., 400.], [0., 500., 600., 400.]];
        let free = Camera::new(-40., -30., 0.5);
        let settle = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |this, cx| { this.canvas_state.settle_for_test(); this.canvas_state.finish_camera_for_test(); cx.notify(); });
            cx.run_until_parked();
        };
        let open = view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1},
                {"id":"t3","kind":"terminal","props":{"size":[600,400]},"rect":[0,500,600,400],"z":2}
            ])).unwrap();
            for t in ["t1", "t2", "t3"] { this.live.insert(t.into(), json!({})); }
            this.canvas_state.step(Intent::Camera(free));
            this.canvas_state.selected = vec!["t1".into(), "t2".into()];
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            sizes(this)
        });
        settle(cx);
        // Quitting now keeps the grid too.
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.save.dirty = true;
            this.canvas_state.flush();
            let disk = crate::canvas::Document::load(&super::file("canvas.json")).unwrap().0;
            assert_eq!(disk.grids.len(), 1);
            assert_eq!(disk.panes.iter().map(|p| p.size()).collect::<Vec<_>>(), open);
            this.canvas_command("canvas.fit_all", window, cx);
        });
        settle(cx);
        view.update(cx, |this, _| {
            assert!(!this.canvas_state.locked() && this.canvas_state.mode, "the canvas is free");
            assert_eq!(this.canvas_state.doc.grids.len(), 1);
            assert_eq!(sizes(this), open, "no terminal gets a new size");
            assert_eq!(rects(this)[2], start[2], "the other pane did not have to move");
            assert!(this.overlays.iter().all(|o| o.id != super::TILE_LOCKED_TOAST));
            // Dragging one of its panes carries the other.
            let before = rects(this);
            this.canvas_state.step(Intent::Move { ids: vec!["t2".into()], world: [3000., 40.], screen: [0., 0.] });
            let after = rects(this);
            for i in [0, 1] { assert_eq!([after[i][0] - before[i][0], after[i][1] - before[i][1]], [3000., 40.]); }
            this.canvas_state.step(Intent::Camera(Camera::new(after[0][0] - 50., after[0][1] - 50., 0.5)));
        });
        settle(cx);
        // A click opens it, a slip of a pinch does nothing, a real one lets go.
        let position = view.read_with(cx, |this, _| {
            let [x, y, w, h] = crate::canophy::layout(this.canvas_state.doc.camera, &this.canvas_state.doc.panes[1]).screen;
            this.bounds.borrow()["canopy-canvas"].origin + point(px(x + w / 2.), px(y + h / 2.))
        });
        cx.simulate_click(position, Modifiers::default());
        settle(cx);
        view.read_with(cx, |this, _| {
            assert!(this.canvas_state.locked() && this.canvas_state.doc.grids.is_empty());
            assert_eq!((this.canvas_state.entered(), sizes(this)), (Some("t2"), open.clone()));
        });
        for (delta, locked) in [(-0.02, true), (-0.2, false)] {
            cx.simulate_event(PinchEvent { position, delta, modifiers: Modifiers::default(), phase: TouchPhase::Moved });
            cx.run_until_parked();
            assert_eq!(view.read_with(cx, |this, _| this.canvas_state.locked()), locked, "pinch {delta}");
        }
        settle(cx);
        view.update_in(cx, |this, window, cx| {
            assert_eq!(this.canvas_state.doc.grids.len(), 1);
            assert!(this.canvas_state.doc.camera.zoom() < 1., "the pinch goes on from the open grid");
            // A pane that is told to fit opens the whole grid.
            this.fit_pane("t1", window, cx);
            assert!(this.canvas_state.locked());
            this.zoom_out_of_grid(window, cx);
            this.ungroup(&json!({"pane":"t1"}), window, cx);
            this.canvas_state.settle_for_test();
            assert!(this.canvas_state.doc.grids.is_empty());
            let own = |r: &[[f32; 4]]| r.iter().map(|r| [r[2], r[3]]).collect::<Vec<_>>();
            assert_eq!(own(&rects(this)), own(&start), "every pane has its own size back");
            assert_eq!(rects(this)[2], start[2], "a pane outside the grid never moved");
            assert_apart(&this.canvas_state.doc);
        });
    }

    const LOCK: &str = "window::canvas_view::tile_tests::tile_view_locks";

    #[test]
    fn tile_view_locks_the_canvas() { in_own_process(LOCK); }

    #[gpui::test]
    fn tile_view_locks(cx: &mut TestAppContext) {
        use crate::canophy::{Camera, Intent};
        use gpui::{PinchEvent, ScrollDelta, ScrollWheelEvent, TouchPhase};
        if !running_alone(LOCK) { return; }
        let (view, cx) = open_window(cx, "tile-lock", "", json!({"id":"root","type":"canvas"}));
        let free = Camera::new(-40., -30., 0.5);
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1},
                {"id":"far","kind":"image","props":{"path":"/missing.png"},"rect":[5000,5000,300,180],"z":2}
            ])).unwrap();
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({})); }
            this.person.zoom_on_enter = true;
            this.person.tile_focus_grows = false;
            this.person.tile_zoom_out = crate::settings::TileZoomOut::Ungroup;
            // So that showing the files again narrows the canvas below.
            this.person.tile_close_dock = true;
            this.canvas_state.step(Intent::Camera(free));
            this.canvas_state.selected = vec!["t1".into(), "t2".into()];
            assert!(!this.canvas_state.locked());
            this.run_key("canvas.tile", json!({}), window, cx);
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        let state = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| {
            (this.canvas_state.locked(), this.canvas_state.doc.camera, this.canvas_state.doc.panes.iter().map(|p| p.rect).collect::<Vec<_>>())
        });
        let (locked, tiled_camera, tiled) = state(cx);
        assert!(locked, "the shortcut turns the lock (and the lit button) on");
        let needs_focus = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, cx| this.terms[&super::cell_slot("t1")].view.read(cx).wheel_needs_focus);
        assert!(!needs_focus(cx), "an unfocused tile scrolls its own history");
        view.update(cx, |this, cx| {
            let s = &mut this.canvas_state;
            s.step(Intent::Pan([30., 30.]));
            s.step(Intent::ZoomAt { zoom: 2., anchor: [10., 10.], range: [0.1, 4.] });
            s.step(Intent::Move { ids: vec!["t1".into()], world: [50., 50.], screen: [50., 50.] });
            s.step(Intent::Resize { id: "t1".into(), zone: (1, 1), world: [50., 50.], screen: [50., 50.] });
            cx.notify();
        });
        assert_eq!(state(cx), (true, tiled_camera, tiled.clone()), "pan, zoom, move and resize do nothing while tiled");

        // A pane that is not a tile stays put and the camera never glides to it; zoom keys toast once.
        let target = view.read_with(cx, |this, _| this.canvas_state.motion.camera.target());
        view.update_in(cx, |this, window, cx| {
            assert!(matches!(this.placement("t1"), crate::canophy::Placement::Tiled));
            assert!(matches!(this.placement("far"), crate::canophy::Placement::Canvas { entered: false }), "only tiles scroll without being entered");
            this.reveal_pane("far", window, cx);
            this.show_full_size("far", window, cx);
            this.run_key("pane.focus", json!({"pane":"far"}), window, cx);
            this.canvas_command("canvas.zoom_in", window, cx);
            this.canvas_command("canvas.fit", window, cx);
            assert_eq!(this.overlays.iter().filter(|o| o.id == super::TILE_LOCKED_TOAST).count(), 1, "one toast, not one per key");
        });
        cx.run_until_parked();
        assert_eq!(state(cx), (true, tiled_camera, tiled.clone()), "the camera does not glide away while tiled");
        assert!(view.read_with(cx, |this, _| this.canvas_state.motion.camera.target() == target), "no ease toward a pane");

        // Wheel, Cmd/Ctrl+wheel and pinch over a tile never move the view; a plain wheel goes to the tile.
        let (position, owner) = view.read_with(cx, |this, _| {
            let [x, y, w, h] = crate::canophy::layout(this.canvas_state.doc.camera, &this.canvas_state.doc.panes[0]).screen;
            let at = this.bounds.borrow()["canopy-canvas"].origin + point(px(x + w / 2.), px(y + h / 2.));
            (at, this.wheel_pane_owner(at))
        });
        assert_eq!(owner, Some(crate::canophy::Owner::Content), "a plain wheel over a terminal tile scrolls the terminal");
        let none = Modifiers::default();
        let zoom = Modifiers { platform: cfg!(target_os = "macos"), control: !cfg!(target_os = "macos"), ..none };
        for modifiers in [none, zoom] {
            cx.simulate_event(ScrollWheelEvent { position, delta: ScrollDelta::Pixels(point(px(0.), px(40.))), modifiers, touch_phase: TouchPhase::Moved });
        }
        cx.simulate_event(PinchEvent { position, delta: 0.2, modifiers: none, phase: TouchPhase::Moved });
        assert_eq!(state(cx), (true, tiled_camera, tiled.clone()));

        // A press and drag on a tile moves nothing and keeps tile view on.
        cx.simulate_event(MouseDownEvent { position, modifiers: none, button: MouseButton::Left, click_count: 1, first_mouse: false });
        cx.simulate_mouse_move(position + point(px(80.), px(60.)), MouseButton::Left, none);
        cx.simulate_mouse_up(position + point(px(80.), px(60.)), MouseButton::Left, none);
        cx.run_until_parked();
        assert_eq!(state(cx), (true, tiled_camera, tiled.clone()));

        // The file column makes the canvas narrower, and the tiles follow it there and back.
        let before = view.read_with(cx, |this, _| this.bounds.borrow()["canopy-canvas"].size.width);
        for hidden in [false, true] {
            view.update_in(cx, |this, window, cx| { this.canvas_state.doc.panel.tree_hidden = hidden; this.sync(window, cx); cx.notify(); });
            cx.run_until_parked();
            view.update_in(cx, |_, _, cx| cx.notify());
            cx.run_until_parked();
            let width = view.read_with(cx, |this, _| this.bounds.borrow()["canopy-canvas"].size.width);
            if hidden {
                assert_eq!((width, state(cx)), (before, (true, tiled_camera, tiled.clone())), "and back");
            } else {
                assert!(width < before, "the files narrowed the canvas");
                assert!(state(cx).0 && state(cx).2 != tiled, "the tiles keep to it");
            }
        }
        // Resizing the window re-tiles to the new size.
        cx.simulate_resize(gpui::size(px(900.), px(600.)));
        cx.run_until_parked();
        view.update_in(cx, |_, _, cx| cx.notify());
        cx.run_until_parked();
        let (still_locked, _, resized) = state(cx);
        assert!(still_locked && resized != tiled, "a window resize re-tiles");

        // The button path turns it off: panes and view return, and nothing stays "tiled".
        view.update_in(cx, |this, window, cx| { this.tile_canvas(true, window, cx); this.canvas_state.settle_for_test(); });
        cx.run_until_parked();
        let (locked, camera, rects) = state(cx);
        assert!(!locked && view.read_with(cx, |this, _| this.canvas_state.tile.is_none()));
        assert_eq!(camera, free, "the view comes back");
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(needs_focus(cx), "outside tile view the wheel pans over an unentered terminal again");
        assert_eq!(rects[2], [5000., 5000., 300., 180.].into(), "a pane outside the grid never moved");
        view.read_with(cx, |this, _| assert_apart(&this.canvas_state.doc));
        view.update(cx, |this, _| { this.canvas_state.step(Intent::Pan([5., 5.])); });
        assert_ne!(state(cx).1, free, "the canvas pans again");

        // Double-click now enters and centres at 100% as usual.
        view.update(cx, |this, _| this.canvas_state.step(Intent::Camera(free)));
        let position = view.read_with(cx, |this, _| {
            let [x, y, w, h] = crate::canophy::layout(this.canvas_state.doc.camera, &this.canvas_state.doc.panes[0]).screen;
            this.bounds.borrow()["canopy-canvas"].origin + point(px(x + w / 2.), px(y + h / 2.))
        });
        for click_count in [1, 2] {
            cx.simulate_event(MouseDownEvent { position, modifiers: none, button: MouseButton::Left, click_count, first_mouse: false });
            cx.simulate_mouse_up(position, MouseButton::Left, none);
        }
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert_eq!(this.canvas_state.entered(), Some("t1"));
            let target = this.canvas_state.motion.camera.target().expect("entering eases the camera");
            assert_eq!(target.zoom(), 1., "entering centres the pane at 100% again");
        });
    }

    #[test]
    fn one_busy_terminal_render_check() { in_own_process("window::canvas_view::tile_tests::one_busy_terminal_renders_only_itself"); }

    #[gpui::test]
    fn one_busy_terminal_renders_only_itself(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::one_busy_terminal_renders_only_itself") { return; }
        let (view, cx) = open_window(cx, "busy", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = (0..5).map(|i| serde_json::from_value(json!({
                "id":format!("t{}", i + 1), "kind":"terminal", "props":{"size":[200,120]},
                "rect":[i * 100,0,200,120], "z":i
            })).unwrap()).collect();
            for i in 1..=5 { this.live.insert(format!("t{i}"), json!({})); }
            this.sync(window, cx);
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        let terminals = view.read_with(cx, |this, _| (1..=5).map(|i| this.terms[&super::cell_slot(&format!("t{i}"))].view.clone()).collect::<Vec<_>>());
        assert!(terminals.iter().all(|t| t.read_with(cx, |terminal, _| terminal.on_screen_this_frame())));
        let before = crate::bench::TERMINAL.load(std::sync::atomic::Ordering::Relaxed);
        let windows_before = view.read_with(cx, |this, _| this.renders);
        terminals[0].update(cx, |terminal, cx| terminal.ingest_test(b"busy output", cx));
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        let delta = crate::bench::TERMINAL.load(std::sync::atomic::Ordering::Relaxed) - before;
        eprintln!("busy output: terminal renders {delta}, window renders {}", view.read_with(cx, |this, _| this.renders) - windows_before);
        assert_eq!(delta, 1);
    }

    /// The file tree and the status bar are mods: each redraws the window once when it first shows.
    fn settle_mods(cx: &mut gpui::VisualTestContext) {
        for _ in 0..10 { cx.executor().advance_clock(std::time::Duration::from_millis(500)); cx.run_until_parked(); }
    }

    #[test]
    #[cfg_attr(windows, ignore = "fails on Windows CI, see issue #142")]
    fn pane_replay_check() { in_own_process("window::canvas_view::tile_tests::panes_repaint_only_when_changed"); }

    /// Five terminals: an idle frame and a neighbour's output paint no other pane; its own
    /// output, a selection change and a camera move do.
    #[gpui::test]
    fn panes_repaint_only_when_changed(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::panes_repaint_only_when_changed") { return; }
        let (view, cx) = open_window(cx, "replay", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = (0..5).map(|i| serde_json::from_value(json!({
                "id":format!("t{}", i + 1), "kind":"terminal", "props":{"size":[200,120]},
                "rect":[i * 100,0,200,120], "z":i
            })).unwrap()).collect();
            for i in 1..=5 { this.live.insert(format!("t{i}"), json!({})); }
            this.sync(window, cx);
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        settle_mods(cx);
        let terminals = view.read_with(cx, |this, _| (1..=5).map(|i| this.terms[&super::cell_slot(&format!("t{i}"))].view.clone()).collect::<Vec<_>>());
        let painted = || crate::bench::PANE_PAINTS.load(std::sync::atomic::Ordering::Relaxed);
        // Panes painted while `act` runs and the window settles (a test window may draw inside `act`).
        let panes_painted = |cx: &mut gpui::VisualTestContext, act: &dyn Fn(&mut gpui::VisualTestContext)| {
            let before = painted();
            act(cx);
            cx.executor().advance_clock(std::time::Duration::from_millis(50));
            cx.run_until_parked();
            painted() - before
        };
        assert_eq!(panes_painted(cx, &|_| {}), 0, "an idle canvas paints no pane");
        assert_eq!(panes_painted(cx, &|cx| terminals[0].update(cx, |terminal, cx| terminal.ingest_test(b"busy output", cx))), 1, "a terminal's output paints only its pane");
        assert_eq!(panes_painted(cx, &|cx| view.update(cx, |this, cx| { this.canvas_state.selected = vec!["t2".into()]; cx.notify(); })), 5, "a selection change paints every pane (the ring moved)");
        assert_eq!(panes_painted(cx, &|cx| view.update(cx, |this, cx| {
            this.canvas_state.doc.camera = crate::canophy::Camera::new(30., 10., 0.8);
            this.canvas_state.settle_for_test();
            cx.notify();
        })), 5, "zoom and pan paint every visible pane");
        view.update(cx, |this, cx| {
            for t in ["t2", "t3"] { this.live.insert(t.into(), json!({"status":"working"})); }
            cx.notify();
        });
        cx.run_until_parked();
        // With the 50 ms of `panes_painted`, one step.
        let step = |cx: &mut gpui::VisualTestContext| cx.executor().advance_clock(std::time::Duration::from_millis(50));
        // The change of status settles first (it saves, and publishes to the mods).
        for _ in 0..20 { panes_painted(cx, &step); }
        let rebuilt = || crate::bench::TERMINAL.load(std::sync::atomic::Ordering::Relaxed);
        let before = rebuilt();
        let painted: Vec<_> = (0..5).map(|_| panes_painted(cx, &step)).collect();
        assert_eq!(painted, [2; 5], "a step of the working spinner paints only the panes that show it");
        terminals[0].update(cx, |terminal, cx| terminal.ingest_test(b"more output", cx));
        assert_eq!(panes_painted(cx, &step), 3, "the terminal that printed and the two spinners");
        assert_eq!(panes_painted(cx, &step), 2);
        assert_eq!(rebuilt() - before, 1, "only the terminal that printed is built again");
        view.update(cx, |this, cx| {
            for t in ["t2", "t3"] { this.live.insert(t.into(), json!({"status":"idle"})); }
            cx.notify();
        });
        // Settles like the start did: the headers follow the next status sync.
        for _ in 0..20 { panes_painted(cx, &step); }
        assert_eq!(panes_painted(cx, &step), 0, "nobody works: nothing turns");
    }

    #[test]
    fn rename_repaint_check() { in_own_process("window::canvas_view::tile_tests::rename_typing_repaints_its_pane"); }

    /// A rename's input is a view of its own: typing must still reach the screen.
    #[gpui::test]
    fn rename_typing_repaints_its_pane(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::rename_typing_repaints_its_pane") { return; }
        let (view, cx) = open_window(cx, "rename", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[200,120]},"rect":[0,0,200,120],"z":0}
            ])).unwrap();
            this.live.insert("t1".into(), json!({}));
            this.sync(window, cx);
            this.canvas_state.settle_for_test();
            this.model.add_space("sp1", "one", "/tmp", crate::model::Tab::new("tab-1", "", "pane-1", "t9"));
            this.sync(window, cx);
            let space = "sp1".to_owned();
            this.rename_canvas(super::Rename::Space(space), window, cx);
        });
        cx.run_until_parked();
        settle_mods(cx);
        let input = view.read_with(cx, |this, _| this.canvas_state.rename.as_ref().unwrap().1.clone());
        let before = crate::bench::PANE_PAINTS.load(std::sync::atomic::Ordering::Relaxed);
        input.update_in(cx, |input, window, cx| input.set_value("typed", window, cx));
        cx.run_until_parked();
        assert!(crate::bench::PANE_PAINTS.load(std::sync::atomic::Ordering::Relaxed) > before, "typing in a rename paints the pane");
    }

    #[test]
    #[cfg_attr(windows, ignore = "fails on Windows CI, see issue #142")]
    fn idle_canvas_render_check() { in_own_process("window::canvas_view::tile_tests::idle_canvas_does_not_render"); }

    #[gpui::test]
    fn idle_canvas_does_not_render(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::idle_canvas_does_not_render") { return; }
        let (view, cx) = open_window(cx, "idle", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1}
            ])).unwrap();
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({})); }
            this.sync(window, cx);
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        settle_mods(cx);
        let before = view.read_with(cx, |this, _| this.renders);
        assert!(before > 0, "the canvas must have rendered before the idle check");
        cx.executor().advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |this, _| this.renders), before);
    }

    #[test]
    #[cfg_attr(windows, ignore = "fails on Windows CI, see issue #142")]
    fn failed_canvas_save_check() { in_own_process("window::canvas_view::tile_tests::failed_canvas_save_retries_with_backoff"); }

    /// A write that fails (a folder sits where canvas.json goes) shows one toast and is retried
    /// after 2 s, 10 s, then every 60 s, until it succeeds.
    #[gpui::test]
    fn failed_canvas_save_retries_with_backoff(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::failed_canvas_save_retries_with_backoff") { return; }
        let (view, cx) = open_window(cx, "save", "", json!({"id":"root","type":"canvas"}));
        cx.run_until_parked();
        let path = crate::mods::app_dir().join("canvas.json");
        let _ = std::fs::remove_file(&path);
        std::fs::create_dir_all(&path).unwrap();
        let toasts = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| this.overlays.len());
        let tick = |cx: &mut gpui::VisualTestContext, ms| { cx.executor().advance_clock(std::time::Duration::from_millis(ms)); cx.run_until_parked(); };
        let change = |cx: &mut gpui::VisualTestContext| view.update(cx, |this, cx| { this.canvas_state.writable = true; this.canvas_changed(cx); });
        let timer = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.save_task.is_some());
        let failures = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |this, _| this.canvas_state.save.failures);
        change(cx);
        assert!(timer(cx), "a change schedules the save");
        tick(cx, 600);
        assert_eq!(failures(cx), 1, "the write failed");
        tick(cx, 300);
        assert_eq!(toasts(cx), 1, "one toast says the canvas could not save");
        assert!(timer(cx), "the unsaved canvas is retried after a wait, not forgotten");
        tick(cx, 1000);
        assert_eq!(failures(cx), 1, "not retried before 2 s");
        tick(cx, 1800);
        assert_eq!(failures(cx), 2, "retried after 2 s");
        tick(cx, 9000);
        assert_eq!(failures(cx), 2, "then waits 10 s");
        tick(cx, 1500);
        assert_eq!(failures(cx), 3, "retried after 10 s");
        assert_eq!(toasts(cx), 1, "later failures in the streak stay quiet");
        // The folder goes away: the next retry succeeds and the streak ends.
        std::fs::remove_dir_all(&path).unwrap();
        tick(cx, 61_000);
        assert_eq!(failures(cx), 0, "a success ends the streak");
        assert!(!timer(cx), "nothing pending once saved");
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn resize_wakes_housekeeping_check() { in_own_process("window::canvas_view::tile_tests::a_resize_wakes_housekeeping"); }

    /// A resize notifies nothing else, so hidden tabs are refit only if the bounds observer asks.
    #[gpui::test]
    fn a_resize_wakes_housekeeping(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::a_resize_wakes_housekeeping") { return; }
        let (view, cx) = open_window(cx, "resize", "", json!({"id":"root","type":"canvas"}));
        cx.executor().advance_clock(std::time::Duration::from_secs(3));
        cx.run_until_parked();
        assert!(view.read_with(cx, |this, _| this.wake.is_empty()), "idle: nothing is asking for a pass");
        cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(700.)));
        assert!(view.read_with(cx, |this, _| !this.wake.is_empty()), "a resize asks for a pass");
    }

    #[test]
    #[cfg_attr(windows, ignore = "fails on Windows CI, see issue #142")]
    fn toast_clock_check() { in_own_process("window::canvas_view::tile_tests::a_toast_closes_and_its_clock_stops"); }

    #[gpui::test]
    fn a_toast_closes_and_its_clock_stops(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::a_toast_closes_and_its_clock_stops") { return; }
        let (view, cx) = open_window(cx, "clock", "", json!({"id":"root","type":"canvas"}));
        cx.run_until_parked();
        assert!(view.read_with(cx, |this, _| this.toast_clock.is_none()), "no toast, no clock");
        view.update_in(cx, |this, window, cx| this.toast(crate::window::Toast { title: "hi".into(), body: None, level: crate::window::Level::Info, action: None }, window, cx));
        assert!(view.read_with(cx, |this, _| this.toast_clock.is_some() && this.overlays.len() == 1));
        // Deadlines are real time, not the test clock's: make this one due now.
        view.update(cx, |this, _| for o in &mut this.overlays { o.expires = Some((std::time::Instant::now(), std::time::Duration::from_secs(5))); });
        cx.executor().advance_clock(std::time::Duration::from_millis(500));
        cx.run_until_parked();
        assert!(view.read_with(cx, |this, _| this.toast_clock.is_none() && this.overlays.is_empty()), "the toast is gone and the clock stopped");
    }

    #[test]
    fn single_attach_check() { in_own_process("window::canvas_view::tile_tests::a_canvas_terminal_is_attached_once"); }

    /// Its tab's pane and its canvas cell share one view, and either way of ending closes the pane.
    #[gpui::test]
    fn a_canvas_terminal_is_attached_once(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::a_canvas_terminal_is_attached_once") { return; }
        let (view, cx) = open_window(cx, "once", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0}
            ])).unwrap();
            // t2 is in a tab only: it stays attached there.
            this.model.spaces.push(crate::model::Space { id: "s".into(), name: "s".into(), folder: "/tmp".into(), machine: None, tabs: vec![], active: None, rest: Default::default() });
            for t in ["t1", "t2"] {
                this.live.insert(t.into(), json!({}));
                this.model.spaces[0].tabs.push(crate::model::Tab::new(&format!("tab-{t}"), t, &format!("pane-{t}"), t));
            }
            this.sync(window, cx);
            let mut slots: Vec<_> = this.terms.values().map(|t| t.address.clone()).collect();
            slots.sort_unstable();
            assert_eq!(slots, ["t1", "t2"]);
            let pane = this.model.pane_of("t1").unwrap();
            let cell = &this.terms[&super::cell_slot("t1")];
            assert_eq!(this.tab_term(&pane).unwrap().view, cell.view);
            cell.view.clone().update(cx, |v, _| v.ended = Some("exited".into()));
            this.terminal_ended(&super::cell_slot("t1"), window, cx);
            assert_eq!(this.model.pane_of("t1"), None, "its program ended, so its pane goes");
        });
    }

    const LAYOUTS: &str = "window::canvas_view::tile_tests::a_terminal_view_follows_the_layout";

    #[test]
    fn terminal_views_across_layouts() { in_own_process(LAYOUTS); }

    /// From the canvas to tabs and back a terminal keeps its view, and so its images. Beside an
    /// agent block each agent has a view of its own, so another one shows at once.
    #[gpui::test]
    fn a_terminal_view_follows_the_layout(cx: &mut TestAppContext) {
        if !running_alone(LAYOUTS) { return; }
        let canvas = json!({"id":"root","type":"canvas"});
        let tabs = json!({"id":"tabs","type":"block","content":{"tab":"active"}});
        let both = json!({"id":"root","type":"row","children":[{"id":"c","type":"canvas"},{"id":"agent","type":"block","content":{"agent":"focused"}}]});
        let (view, cx) = open_window(cx, "layouts", "", canvas.clone());
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"space":"s","rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"space":"s","rect":[700,0,600,400],"z":0}
            ])).unwrap();
            this.model.add_space("s", "s", "/tmp", crate::model::Tab::new("tab1", "", "pane1", "t1"));
            this.model.add_tab("s", crate::model::Tab::new("tab2", "", "pane2", "t2"));
            for t in ["t1", "t2"] {
                this.live.insert(t.into(), json!({}));
                this.model.agents.insert(t.into(), crate::model::Agent { word: Some("idle".into()), seen: true, ..Default::default() });
            }
            this.canvas_state.doc.room = Some("s".into());
            this.sync(window, cx);
        });
        cx.run_until_parked();
        let cell = view.read_with(cx, |this, _| this.terms[&super::cell_slot("t2")].view.clone());
        cell.update(cx, |v, cx| v.zoom_text(Some(2.), cx));
        assert!(cell.read_with(cx, |v, _| v.on_canvas_test()));
        for (layout, slot) in [(&tabs, "pane2".to_owned()), (&canvas, super::cell_slot("t2"))] {
            view.update_in(cx, |this, window, cx| {
                this.chrome = serde_json::from_value(layout.clone()).unwrap();
                this.sync(window, cx);
                assert_eq!(this.terms[&slot].view, cell, "{slot}");
                assert_eq!(this.terms.len(), 2);
            });
            cx.run_until_parked();
            assert_eq!(cell.read_with(cx, |v, _| (v.on_canvas_test(), v.text_zoom())), (layout == &canvas, 2.));
        }
        view.update_in(cx, |this, window, cx| {
            this.chrome = serde_json::from_value(both).unwrap();
            this.sync(window, cx);
            for t in ["1", "2"] {
                // What a press in a cell does: no `sync`.
                this.model.focus_pane(&format!("pane{t}"));
                let shown = this.shown_agent().unwrap();
                assert_eq!(shown, format!("t{t}"));
                assert!(this.agent_view("agent", &shown).is_some(), "{shown} is not blank");
            }
        });
    }

    #[test]
    fn hidden_terminal_render_check() { in_own_process("window::canvas_view::tile_tests::hidden_terminal_output_does_not_render"); }

    #[gpui::test]
    fn hidden_terminal_output_does_not_render(cx: &mut TestAppContext) {
        if !running_alone("window::canvas_view::tile_tests::hidden_terminal_output_does_not_render") { return; }
        let (view, cx) = open_window(cx, "hidden", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"space":"other","rect":[0,0,600,400],"z":1}
            ])).unwrap();
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({})); }
            this.sync(window, cx);
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        let hidden = view.read_with(cx, |this, _| this.terms[&super::cell_slot("t2")].view.clone());
        let before = view.read_with(cx, |this, _| this.renders);
        assert!(before > 0 && !hidden.read_with(cx, |terminal, _| terminal.on_screen_this_frame()));
        hidden.update(cx, |terminal, cx| terminal.ingest_test(b"hidden output", cx));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |this, _| this.renders), before);
        // A pane that was on screen gives its drawing back once it has been away a while.
        let holds = |cx: &mut gpui::VisualTestContext| hidden.read_with(cx, |terminal, _| terminal.holds_drawing_test());
        hidden.update(cx, |terminal, _| { terminal.first_row_test(); });
        assert!(holds(cx));
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(3));
        cx.run_until_parked();
        assert!(!holds(cx));
        view.update(cx, |this, cx| {
            this.canvas_state.doc.room = Some("other".into());
            this.canvas_state.settle_for_test();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(hidden.read_with(cx, |terminal, _| terminal.on_screen_this_frame()));
        assert!(hidden.read_with(cx, |terminal, _| terminal.first_row_test()).starts_with("hidden output"));
    }

    #[test]
    fn tile_view_fills_the_view_and_puts_everything_back() { in_own_process(TEST); }

    #[gpui::test]
    fn tile_toggles(cx: &mut TestAppContext) {
        if !running_alone(TEST) { return; }
        let (view, cx) = open_window(cx, "probe", "", json!({"id":"root","type":"row","children":[]}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[600,400]},"rect":[700,0,600,400],"z":1},
                {"id":"t3","kind":"terminal","props":{"size":[600,400]},"rect":[0,500,600,400],"z":2},
                                {"id":"f1","kind":"file","props":{"path":"/tmp/a.md"},"rect":[900,900,300,200],"z":4}
            ])).unwrap();
            for t in ["t1", "t2", "t3"] { this.live.insert(t.into(), json!({})); }
            let before: Vec<_> = this.canvas_state.doc.panes.iter().map(|c| (c.rect, c.size())).collect();
            this.person.tile_focus_grows = true;
            this.canvas_state.doc.camera = crate::canophy::Camera::new(300., -40., 0.5);
            this.canvas_state.selected = vec!["t2".into()];
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            let cards = &this.canvas_state.doc.panes;
            let area = |i: usize| cards[i].rect.w * cards[i].rect.h;
            assert!(this.canvas_state.tile.is_some());
            assert!(area(1) > area(0) && area(1) > area(2), "the selected tile is the largest: {:?}", cards.iter().map(|c| c.rect).collect::<Vec<_>>());
            assert!(cards.iter().take(3).all(|c| c.size() == Some([c.rect.w, c.rect.h])), "tiles stay expanded at their tile size");
            assert!(cards[3].rect != before[3].0, "every pane on the canvas joins the grid");
            // Initial grid weights stay in place when focus moves.
            this.canvas_state.selected = vec!["t1".into()];
            this.tile_canvas(false, window, cx);
            this.canvas_state.settle_for_test();
            let cards = &this.canvas_state.doc.panes;
            assert!(cards[1].rect.w * cards[1].rect.h > cards[0].rect.w * cards[0].rect.h);
            assert!(cards[0].rect.x < cards[1].rect.x && cards[0].rect.y < cards[2].rect.y, "the active tile grows in its own slot");
            // Jittered rects (a click that nudged tiles) do not reorder them.
            let this_cards = &mut this.canvas_state.doc.panes;
            this_cards[0].rect.y += 30.;
            this_cards[1].rect.y -= 30.;
            this.tile_canvas(false, window, cx);
            this.canvas_state.settle_for_test();
            let cards = &this.canvas_state.doc.panes;
            assert!(cards[0].rect.x < cards[1].rect.x && cards[0].rect.y == cards[1].rect.y, "same slots after jitter");
            // Off: the panes stay where the grid was, at their own sizes.
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            assert!(this.canvas_state.tile.is_none());
            assert_eq!(this.canvas_state.motion_target_for_test(), crate::canophy::Camera::new(300., -40., 0.5), "the camera goes back too");
            let sizes = |doc: &crate::canvas::Document| doc.panes.iter().map(|c| c.size()).collect::<Vec<_>>();
            assert_eq!(sizes(&this.canvas_state.doc), before.iter().map(|p| p.1).collect::<Vec<_>>());
            assert_apart(&this.canvas_state.doc);
            for (pane, (rect, _)) in this.canvas_state.doc.panes.iter_mut().zip(&before) { pane.rect = *rect; }
            // Two selected cells tile alone: the others stay put, under them.
            this.canvas_state.selected = vec!["t1".into(), "t3".into()];
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            let cards = &this.canvas_state.doc.panes;
            assert_eq!((cards[1].rect, cards[3].rect), (before[1].0, before[3].0), "non-members keep their place");
            assert!(cards[0].rect != before[0].0 && cards[2].rect != before[2].0, "members tile");
            assert!(cards[0].z > cards[1].z && cards[2].z > cards[1].z, "members draw above the rest");
            this.tile_canvas(true, window, cx);
            this.canvas_state.settle_for_test();
            let cards = &this.canvas_state.doc.panes;
            assert_eq!((cards[1].rect, cards[3].rect), (before[1].0, before[3].0), "non-members never moved");
            assert_eq!(cards.iter().map(|c| c.size()).collect::<Vec<_>>(), before.iter().map(|p| p.1).collect::<Vec<_>>());
            assert_apart(&this.canvas_state.doc);
        });
    }
}

#[cfg(test)]
mod bar_tests {
    use super::bar_inset;

    #[test]
    fn bar_leaves_room_for_traffic_lights_only_on_macos_outside_full_screen() {
        assert_eq!(bar_inset(true, false), 76.);
        assert_eq!(bar_inset(true, true), 12.);
        assert_eq!(bar_inset(false, false), 12.);
    }
}

#[cfg(test)]
mod like_tests {
    use super::like_run;
    use serde_json::json;
    #[test]
    fn like_resolves_to_the_programs_run_or_nothing() {
        let startable = [json!({"key":"uv","run":["uv","run","python"]})];
        assert_eq!(like_run(&json!({"program":{"key":"uv"}}), &startable), Some(vec!["uv".into(), "run".into(), "python".into()]));
        assert_eq!(like_run(&json!({"program":{"key":"shell"}}), &startable), None);
        assert_eq!(like_run(&json!({}), &startable), None);
    }
}

#[cfg(test)]
mod recent_space_tests {
    use super::recent_space;

    #[test]
    fn ctrl_tab_toggles_the_last_two_and_falls_back_to_tab_order() {
        let ids: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        let recent: Vec<String> = ["b", "a"].map(String::from).to_vec();
        assert_eq!(recent_space(&recent, &ids, Some(&"b".into()), false).as_deref(), Some("a"));
        assert_eq!(recent_space(&recent, &ids, Some(&"b".into()), true).as_deref(), Some("c"));
        assert_eq!(recent_space(&[], &ids, None, false).as_deref(), Some("a"));
        assert_eq!(recent_space(&["gone".into()], &ids[..1], Some(&"a".into()), false), None);
    }
}

#[cfg(test)]
mod pane_action_tests {
    use super::{TestAppContext, json};
    use super::super::tests::{in_own_process, open_window, running_alone};
    const TARGETS: &str = "window::canvas_view::pane_action_tests::targets_headless";

    #[test]
    fn pane_targets_stay_in_the_current_space() { in_own_process(TARGETS); }

    #[gpui::test]
    fn targets_headless(cx: &mut TestAppContext) {
        if !running_alone(TARGETS) { return; }
        let (view, cx) = open_window(cx, "pane-targets", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{},"rect":[0,0,220,36],"z":0},
                {"id":"t2","kind":"terminal","props":{},"space":"other","rect":[0,0,220,36],"z":1}
            ])).unwrap();
            this.canvas_state.selected = vec!["t1".into(), "t2".into(), "p1".into()];
            assert_eq!(this.targets(window), ["t1"]);
            this.close_focused(window, cx);
            assert!(this.closing_terminals.is_empty() && this.canvas_state.doc.panes.len() == 2, "several selected panes are not closed");
            this.canvas_state.doc.room = Some("other".into());
            assert_eq!(this.targets(window), ["t2"]);
            this.canvas_state.selected.clear();
            assert!(this.targets(window).is_empty());
        });
    }

    const NEW_SPACE: &str = "window::canvas_view::pane_action_tests::new_space_headless";

    /// Runs the New space dialog check in an isolated test window.
    #[test]
    fn new_space_opens_one_dialog_one_picker_and_one_space() { in_own_process(NEW_SPACE); }

    /// The dialog, by keyboard: asked twice it opens once, its picker holds it open, a pick makes one space.
    #[gpui::test]
    fn new_space_headless(cx: &mut TestAppContext) {
        if !running_alone(NEW_SPACE) { return; }
        let (view, cx) = open_window(cx, "new-space", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            let document = this.documents.entry("".into()).or_default();
            document.read_attempted = true;
            document.available = true;
            this.canvas_state.doc.recent_folders = vec!["/tmp/old".into()];
            // As the + button and Cmd+N ask.
            this.run("space.new", json!({}), window, cx);
            this.run("space.new", json!({}), window, cx);
            assert_eq!(this.overlays.iter().filter(|o| o.id == super::SPACE_DIALOG).count(), 1);
        });
        let settle = |cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            cx.executor().advance_clock(std::time::Duration::from_millis(100));
            cx.run_until_parked();
        };
        settle(cx);
        assert!(!cx.did_prompt_for_paths(), "earlier folders: the dialog waits");
        // Up from the first match is "Add folder".
        cx.simulate_keystrokes("up enter");
        settle(cx);
        assert!(cx.did_prompt_for_paths());
        view.update_in(cx, |this, window, cx| {
            this.close_overlay(super::SPACE_DIALOG, window, cx);
            assert!(this.overlays.iter().any(|o| o.id == super::SPACE_DIALOG), "stays while the picker is open");
        });
        cx.simulate_path_prompt_response(|options| {
            assert!(options.directories && !options.files && !options.multiple);
            Some(vec!["/tmp/picked".into()])
        });
        settle(cx);
        view.update(cx, |this, _| {
            let made: Vec<_> = this.model.spaces.iter().map(|s| (s.name.as_str(), s.folder.as_str())).collect();
            assert_eq!(made, [("picked", "/tmp/picked")]);
            assert!(!this.overlays.iter().any(|o| o.id == super::SPACE_DIALOG));
        });
    }

    const QUICK_COMMAND: &str = "window::canvas_view::pane_action_tests::quick_command_headless";

    /// Runs the quick command canvas check in an isolated test window.
    #[test]
    fn quick_command_terminals_stay_off_the_canvas_until_kept() { in_own_process(QUICK_COMMAND); }

    /// Sync leaves a headless quick command without a model pane or card.
    #[gpui::test]
    fn quick_command_headless(cx: &mut TestAppContext) {
        if !running_alone(QUICK_COMMAND) { return; }
        let (view, cx) = open_window(cx, "quick-command", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            let addr = "t1";
            this.listed_once = true;
            let document = this.documents.entry("".into()).or_default();
            document.read_attempted = true;
            document.available = true;
            this.live.insert(addr.into(), json!({"address":addr,"labels":{
                "canopy.command":"api","canopy.command.name":"compose up","canopy.command.space":"sp1"
            }}));
            this.canvas_state.doc.place(addr, [0., 0.], [220., 36.]);
            this.sync_canvas(window, cx);
            assert!(!this.changing_terminals.contains(addr));
            assert!(this.model.pane_of(addr).is_none());
            assert!(!this.canvas_state.doc.panes.iter().any(|c| c.terminal() == Some(addr)));
        });
    }

    const KEEP_ROOM: &str = "window::canvas_view::pane_action_tests::keep_room_headless";

    /// Runs the pending-keep placement check in an isolated test window.
    #[test]
    fn a_terminal_being_kept_lands_in_its_space() { in_own_process(KEEP_ROOM); }

    /// While a keep waits on the core, the terminal's card goes to the keep's space, not Home,
    /// so focusing it at once (quick commands' Open) stays in that space.
    #[gpui::test]
    fn keep_room_headless(cx: &mut TestAppContext) {
        if !running_alone(KEEP_ROOM) { return; }
        let (view, cx) = open_window(cx, "keep-room", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            let addr = "t9";
            this.listed_once = true;
            let document = this.documents.entry("".into()).or_default();
            document.read_attempted = true;
            document.available = true;
            this.model.add_space("sp1", "proj", "/tmp/proj", crate::model::Tab::new("tb1", "1", "p1", "t1"));
            this.live.insert(addr.into(), json!({"address":addr,"labels":{"canopy.command":"api","canopy.command.space":"sp1"}}));
            let (_tx, reply) = std::sync::mpsc::channel();
            this.changing_terminals.insert(addr.into());
            this.pending_terminals.insert(addr.into(), super::super::PendingTerminalChange { reply, change: super::super::TerminalChange::Keep {
                space: "sp1".into(), tab: "tb2".into(), pane: "p2".into(), name: "api".into(), target: None, axis: crate::layout::Axis::Column,
            }});
            this.sync_canvas(window, cx);
            let card = this.canvas_state.doc.panes.iter().find(|c| c.terminal() == Some(addr)).expect("the kept terminal has a card");
            assert_eq!(card.space.as_deref(), Some("sp1"));
        });
    }

    const CLOSE: &str = "window::canvas_view::pane_action_tests::close_headless";

    #[test]
    fn close_removes_every_selected_pane() { in_own_process(CLOSE); }

    #[gpui::test]
    fn close_headless(cx: &mut TestAppContext) {
        if !running_alone(CLOSE) { return; }
        let (view, cx) = open_window(cx, "pane-close", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.person.confirm_close_terminal = false;
            this.listed_once = true;
            this.documents.entry("".into()).or_default().read_attempted = true;
            for i in 1..=3 {
                let key = format!("t{i}");
                this.canvas_state.doc.place(&key, [i as f32 * 300., 0.], [220., 36.]);
                this.live.insert(key.clone(), json!({"address":key}));
                this.canvas_state.selected.push(key);
            }
            this.focus.focus(window, cx);
            this.run_key("canvas.close", json!({}), window, cx);
            assert_eq!(this.closing_terminals.len(), 3, "the shared close command must terminate every target");
            // Deliver the core listing after the requested terminations, without a real core.
            let remaining: Vec<_> = this.live.iter().filter(|(key, _)| !this.closing_terminals.contains_key(*key)).map(|(_, rec)| rec.clone()).collect();
            this.terminals_listed(json!({"terminals":remaining}), window, cx);
            assert!(this.canvas_state.doc.panes.is_empty(), "all three selected cards must be gone");
        });
    }

    const CLOSE_COMMAND: &str = "window::canvas_view::pane_action_tests::close_command_headless";

    /// Runs the quick command close check in an isolated test window.
    #[test]
    fn closing_a_quick_command_pane_keeps_the_command() { in_own_process(CLOSE_COMMAND); }

    /// Closing selected panes ends the plain terminal but only parks the quick command.
    #[gpui::test]
    fn close_command_headless(cx: &mut TestAppContext) {
        if !running_alone(CLOSE_COMMAND) { return; }
        let (view, cx) = open_window(cx, "close-command", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.person.confirm_close_terminal = false;
            this.listed_once = true;
            this.documents.entry("".into()).or_default().read_attempted = true;
            for (i, key) in ["t1", "t2"].into_iter().enumerate() {
                this.canvas_state.doc.place(key, [i as f32 * 300., 0.], [220., 36.]);
                let labels = if key == "t2" { json!({"canopy.command":"api"}) } else { json!({}) };
                this.live.insert(key.into(), json!({"address":key,"labels":labels}));
                this.canvas_state.selected.push(key.into());
            }
            this.focus.focus(window, cx);
            this.run_key("canvas.close", json!({}), window, cx);
            assert!(this.closing_terminals.contains_key("t1"), "a plain terminal is ended");
            assert!(!this.closing_terminals.contains_key("t2"), "a quick command is only parked");
        });
    }

    const WIRED: &str = "window::canvas_view::pane_action_tests::wired_close_headless";

    #[test]
    fn closing_a_wired_pane_asks_first() { in_own_process(WIRED); }

    /// A parent whose helper ends with it, and a terminal joined to another by a drawn wire:
    /// neither closes until the person picks, even with the terminal prompt switched off.
    #[gpui::test]
    fn wired_close_headless(cx: &mut TestAppContext) {
        if !running_alone(WIRED) { return; }
        let (view, cx) = open_window(cx, "wired-close", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.person.confirm_close_terminal = false;
            for (i, key) in ["t1", "t2", "t3", "t4"].into_iter().enumerate() {
                this.canvas_state.doc.place(key, [i as f32 * 300., 0.], [220., 36.]);
            }
            this.live.insert("t1".into(), json!({"address":"t1"}));
            this.live.insert("t2".into(), json!({"address":"t2","parent":"t1"}));
            this.live.insert("t3".into(), json!({"address":"t3"}));
            this.live.insert("t4".into(), json!({"address":"t4"}));
            this.canvas_state.doc.wires.push(crate::canvas::Wire { a: "t3".into(), b: "t4".into(), born: false });
            let dialogs = this.overlays.len();

            this.run_key("canvas.close", json!({"terminal":"t1"}), window, cx);
            assert!(this.closing_terminals.is_empty(), "a helper that ends with its parent must be asked about");
            this.run_key("canvas.close", json!({"terminals":["t1"],"wired":"all"}), window, cx);
            assert!(this.closing_terminals.is_empty(), "Close all asks once more");
            assert_eq!(this.overlays.len(), dialogs + 2);
            this.run_key("canvas.close", json!({"terminals":["t1","t2"],"wired":"confirmed"}), window, cx);
            assert_eq!(this.closing_terminals.len(), 2);

            this.run_key("canvas.close", json!({"terminal":"t3"}), window, cx);
            assert_eq!(this.closing_terminals.len(), 2, "a drawn wire asks before closing");
            this.run_key("canvas.close", json!({"terminals":["t3"],"wired":"cut"}), window, cx);
            assert!(this.closing_terminals.contains_key("t3") && !this.closing_terminals.contains_key("t4"), "cut closes only t3");
        });
    }

    const OVERLAP: &str = "window::canvas_view::pane_action_tests::overlap_headless";

    #[test]
    fn a_click_on_overlapping_panes_raises_only_the_front_one() { in_own_process(OVERLAP); }

    /// Real pointer events through hit testing: an expanded terminal over a boxed pane (the
    /// pane_card that sims, browsers and notes share) keeps the click where they overlap.
    #[gpui::test]
    fn overlap_headless(cx: &mut TestAppContext) {
        use gpui::{point, px, Modifiers};
        if !running_alone(OVERLAP) { return; }
        let (view, cx) = open_window(cx, "pane-overlap", "", json!({"id":"root","type":"canvas"}));
        cx.run_until_parked();
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("root", "Canvas", &super::super::home(), crate::model::Tab::new("tab1", "", "pane1", "t1"));
            this.live.insert("t1".into(), json!({"state":"live", "pid":1}));
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[600,400]},"rect":[0,0,600,400],"z":2},
                {"id":"p1","kind":"image","props":{"path":"/missing.png"},"rect":[300,100,400,400],"z":1}
            ])).unwrap();
            this.sync(window, cx);
            cx.notify();
        }));
        cx.run_until_parked();
        let origin = view.update(cx, |this, _| this.bounds.borrow()["canopy-canvas"].origin);
        let at = |x: f32, y: f32| origin + point(px(x), px(y));
        let front = |cx: &mut gpui::VisualTestContext| view.update(cx, |this, _| this.canvas_state.doc.panes.iter().max_by_key(|p| p.z).unwrap().id.clone());
        let none = Modifiers::default();

        cx.simulate_click(at(450., 250.), none);
        cx.run_until_parked();
        assert_eq!(front(cx), "t1", "a click where the terminal covers the pane must not raise the pane behind");

        cx.simulate_click(at(650., 300.), none);
        cx.run_until_parked();
        assert_eq!(front(cx), "p1", "a click on the pane's own part raises it");
        view.update(cx, |this, _| assert_eq!(this.canvas_state.selected, ["p1"], "a click on the boxed pane body selects it"));

        cx.simulate_click(at(450., 250.), none);
        cx.run_until_parked();
        assert_eq!(front(cx), "p1", "now in front, the pane keeps the overlap");

        cx.simulate_click(at(100., 250.), none);
        cx.run_until_parked();
        assert_eq!(front(cx), "t1", "a click on the terminal's own part raises it again");
    }
}


#[cfg(test)]
mod hint_tests {
    #[test]
    fn header_shortcuts_match_typed_split_direction() {
        let rows = vec![
            ("global".into(), "cmd-d".into(), r#"{"command":"pane.split","args":{"direction":"right"}}"#.into()),
            ("global".into(), "cmd-shift-d".into(), r#"{"command":"pane.split","args":{"direction":"down"}}"#.into()),
        ];
        assert_eq!(super::action_binding(&rows, "pane.split:down").as_deref(), Some("cmd-shift-d"));
        assert_eq!(super::action_binding(&rows, "pane.split:right").as_deref(), Some("cmd-d"));
    }

    #[test]
    fn path_tooltips_write_home_as_tilde() {
        assert_eq!(super::home_relative("/Users/a/projects/x", "/Users/a"), "~/projects/x");
        assert_eq!(super::home_relative("/Users/a", "/Users/a"), "~");
        assert_eq!(super::home_relative("/Users/ab/x", "/Users/a"), "/Users/ab/x");
        assert_eq!(super::home_relative("/srv/x", ""), "/srv/x");
    }

    #[test]
    fn tooltip_keys_prefer_canvas_then_layout_then_global() {
        let mut rows: Vec<_> = [("mod:test", "q"), ("global", "cmd-x"), ("canvas", "cmd-w"), ("canvas-mode", "x")]
            .into_iter().map(|(section, key)| (section.into(), key.into(), "canvas.close".into())).collect();
        for expected in ["x", "cmd-w", "cmd-x", "q"] {
            assert_eq!(super::action_key(&rows, "canvas.close"), Some(crate::keys::pretty(expected)));
            rows.pop();
        }
        assert_eq!(super::action_key(&rows, "canvas.close"), None);
    }
}

#[cfg(test)]
mod scale_tests {
    use super::{TestAppContext, json};
    use super::super::tests::{in_own_process, open_window, running_alone};
    use crate::canophy::{Camera, Intent};
    use gpui::{Bounds, Pixels, VisualTestContext};
    const TEST: &str = "window::canvas_view::scale_tests::panes_scale_as_pictures_headless";
    /// Every pane part these name: a mod pane's card, header and icon, and a terminal header.
    const PARTS: [&str; 5] = ["pane-card", "pane-header", "pane-icon", "terminal-header", "cell-icon"];

    #[test]
    fn panes_scale_as_pictures() { in_own_process(TEST); }

    /// The picture law: drawn at 50%, each part of a pane sits at its 100% place and size
    /// halved (to a pixel, the frame being 1 screen px at every zoom). A length left in `px`
    /// inside a pane breaks this.
    #[gpui::test]
    fn panes_scale_as_pictures_headless(cx: &mut TestAppContext) {
        if !running_alone(TEST) { return; }
        let (view, cx) = open_window(cx, "probe", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, _, _| {
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"m1","kind":"mod:none","props":{},"rect":[100,100,400,300],"z":0},
                {"id":"t1","kind":"terminal","props":{},"rect":[100,500,600,400],"z":1}
            ])).unwrap();
        });
        let at = |cx: &mut VisualTestContext, zoom: f32| -> Vec<Bounds<Pixels>> {
            view.update(cx, |this, cx| { this.canvas_state.step(Intent::Camera(Camera::new(0., 0., zoom))); cx.notify(); });
            cx.run_until_parked();
            let origin = view.read_with(cx, |this, _| this.bounds.borrow()["canopy-canvas"].origin);
            PARTS.map(|part| {
                let b = cx.debug_bounds(part).unwrap_or_else(|| panic!("{part} is not drawn"));
                Bounds::new(b.origin - origin, b.size)
            }).to_vec()
        };
        let (full, half) = (at(cx, 1.), at(cx, 0.5));
        for ((part, f), h) in PARTS.iter().zip(full).zip(half) {
            let close = |a: Pixels, b: Pixels| (f32::from(a) * 0.5 - f32::from(b)).abs() <= 1.;
            assert!(close(f.origin.x, h.origin.x) && close(f.origin.y, h.origin.y) && close(f.size.width, h.size.width) && close(f.size.height, h.size.height),
                "{part}: {f:?} at 100% but {h:?} at 50%");
        }
    }
}
