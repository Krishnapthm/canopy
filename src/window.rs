// Modified for Canopy.
//! The window. The chrome (`layouts/<name>.json`) is a tree of the locked
//! primitives; a `{ "tab": "active" }` block shows the selected
//! tab's terminals as it arranges them. Every visible part that isn't a
//! terminal is a mod. Commands (commands.rs) are the one way to change
//! anything: keys, mods, menus and agents all run them.

use gpui_base::FocusTrapElement as _;
use crate::{canvas, caller::Source, hc::Core, notice};
mod floats;
mod chat_pane;
mod chat_previews;
pub(crate) use canvas_view::art::tile as drawing_tile;
mod chat_view;
mod canvas_view;
pub(crate) use canvas_view::browser::available as browser_available;
pub(crate) use canvas_view::browser::forget_browser_data_if_until_quit;
mod ui;
mod updates;
mod movable;
mod pane_drag;
mod pane_size;
pub(crate) mod titlebar;

use crate::layout::{Axis, Background as Paint, Content, Fit, HeaderContent, Kind, Line, Node, PaneFrame, Size as Span};
use crate::model::{self, Tab, Model};
use crate::mods::{self, Found, Instance, Request};
use crate::menu::{MenuAt, MenuRequest, MenuTab};
use crate::settings;
use crate::layout_sync;
use crate::terminal::{Reflow, TerminalEvent, TerminalView, scroll_target};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use ai_elements::OnSurface as _;
use gpui_shell::action::ShellAction;
use gpui_shell::{ShellRoot, ShellRuntime, Watcher};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const HEADER_HEIGHT: f32 = 30.0;
const HANDLE: f32 = 6.0;

// The three native buttons plus their trailing breathing room (also used by the tabs mod).
const TRAFFIC_LIGHT_WIDTH: f32 = 64.0;

fn traffic_light_divider_inset(n: &Node, axis: Axis, index: usize, macos: bool, zoom: f32) -> f32 {
    if !macos || axis != Axis::Row || n.titlebar != Some(crate::layout::Titlebar::Layout) {
        return 0.0;
    }
    let Some([x, _]) = n.traffic_lights else { return 0.0 };
    let shown: Vec<_> = n.children().iter().filter(|child| !child.hidden).collect();
    let mut edge = n.padding.map_or(0.0, |padding| padding.axes().1)
        + index as f32 * (n.gap.unwrap_or(0.0) + n.divider.as_ref().map_or(0.0, |line| line.width));
    for child in shown.iter().take(index + 1) {
        let Some(Span::Px { px }) = child.size else { return 0.0 };
        edge += px;
    }
    if edge * zoom < x || edge * zoom > x + TRAFFIC_LIGHT_WIDTH {
        return 0.0;
    }
    // Keep the toolbar continuous above the rail; the divider starts with the content.
    shown.iter().skip(index).take(2).filter_map(|column| {
        let header = column.children().iter().find(|child| !child.hidden)?;
        match header.size {
            Some(Span::Px { px }) if header.window_drag => Some(px),
            _ => None,
        }
    }).reduce(f32::min).unwrap_or(0.0)
}

fn separator_line(row: bool, width: f32, color: Hsla, top: f32) -> Div {
    div().bg(color)
        .when(row, |d| d.w(px(width)))
        .when(row && top == 0.0, |d| d.h_full())
        .when(row && top > 0.0, |d| d.absolute().top(px(top)).bottom_0())
        .when(!row, |d| d.h(px(width)).w_full())
}

fn c(name: &str) -> Hsla {
    settings::color_or_literal(name)
}

/// How much of the window's bottom edge an overlay bar covers (the shipped layouts'
/// status bar), so bottom-anchored content can sit above it.
// shortcut: reads only the root's last child, which is where layouts put a status bar; walk deeper if one nests it.
fn bottom_overlay(root: &Node) -> Pixels {
    let last = root.children().iter().rev().find(|c| !c.hidden);
    match (root.axis(), last) {
        (Some(Axis::Column), Some(bar)) if bar.overlay => match bar.size {
            Some(Span::Px { px }) => settings::z(px),
            _ => px(0.),
        },
        _ => px(0.),
    }
}

fn file(name: &str) -> PathBuf {
    mods::app_dir().join(name)
}

fn is_dark(a: gpui::WindowAppearance) -> bool {
    matches!(a, gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark)
}

/// A layout's theme after picking `name`: it takes the half of its own
/// lightness; the other half stays (a single theme of the other lightness
/// becomes that half).
fn with_theme(was: Option<crate::layout::ThemeChoice>, name: String) -> crate::layout::ThemeChoice {
    use crate::layout::ThemeChoice::{One, Pair};
    let light = settings::theme_is_light(&name);
    let (l, d) = match was {
        Some(Pair { light, dark }) => (light, dark),
        Some(One(x)) if settings::theme_is_light(&x) == light => return One(name),
        Some(One(x)) => (x.clone(), x),
        None => (settings::DEFAULT_LIGHT.into(), settings::DEFAULT_DARK.into()),
    };
    if light { Pair { light: name, dark: d } } else { Pair { light: l, dark: name } }
}

fn mtime(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok()?.modified().ok()
}

/// The user's shell. Read it only here: tests get plain `sh` instead, as a profile takes seconds
/// to load (every window test asks the shell what is installed) and differs by machine.
pub fn shell() -> String {
    if cfg!(all(test, unix)) { return "/bin/sh".into(); }
    if cfg!(windows) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let pwsh = std::env::split_paths(&path).any(|d| d.join("pwsh.exe").is_file());
        return if pwsh { "pwsh.exe" } else { "powershell.exe" }.into();
    }
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())
}

fn unix_agent_argv(sh: String, cmd: Vec<String>, login: bool) -> Vec<String> {
    let fish = std::path::Path::new(&sh).file_name().and_then(|s| s.to_str()) == Some("fish");
    let script = match (fish, login) {
        (true, true) => "command $argv[2..]; exec $argv[1] -li",
        (true, false) => "command $argv[2..]; exec $argv[1] -i",
        (false, true) => "\"$@\"; exec \"$0\" -li",
        (false, false) => "\"$@\"; exec \"$0\" -i",
    };
    let mut run = vec![sh.clone(), if login { "-lic" } else { "-ic" }.into(), script.into(), sh];
    run.extend(cmd);
    run
}

fn launch_failure(record: &Value, output: &str) -> Option<String> {
    let code = record["exit_code"].as_i64().filter(|c| *c != 0)?;
    let elapsed = record["finished_ms"].as_u64()?.checked_sub(record["created_ms"].as_u64()?)?;
    if record["reason"].as_str() != Some("exited") || elapsed > 2000 {
        return None;
    }
    let lines = output.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>();
    let tail = lines[lines.len().saturating_sub(5)..].join("\n");
    Some(if tail.is_empty() { format!("Exit code {code}") } else { format!("Exit code {code}\n{tail}") })
}

/// Use the current root status report for alert copy. Terminal notices and titles
/// arrive separately and can still describe an earlier prompt.
fn agent_alert_copy(alert: model::Alert, name: &str, report: &Value) -> (String, &'static str, Option<String>) {
    let (suffix, level, detail) = match alert {
        model::Alert::Blocked => match (report["state"].as_str(), report["kind"].as_str()) {
            (Some("blocked"), Some("permission")) => ("needs your permission", "warning", true),
            (Some("blocked"), Some("question")) => ("has a question", "warning", true),
            _ => ("needs you", "warning", false),
        },
        model::Alert::Done => ("finished", "info", report["state"] == "done" && report["kind"].is_null()),
    };
    let body = report["msg"].as_str().filter(|_| detail)
        .map(|text| text.chars().filter(|c| !c.is_control()).take(200).collect::<String>().trim().to_owned())
        .filter(|text| !text.is_empty());
    (format!("{name} {suffix}"), level, body)
}

/// The shipped layouts (defaults/layouts), the default first: `docked` has its panels beside the
/// canvas, `islands` floats them over it. Layouts Canopy no longer ships (main, classic,
/// terminals) leave the app home on start unless edited (`mods::sync_layouts`).
const LAYOUTS: &[(&str, &str)] = &[
    ("docked", include_str!("../defaults/layouts/docked.json")),
    ("islands", include_str!("../defaults/layouts/islands.json")),
];

/// Pictures shipped layouts name as their `preview`, written beside them.
const LAYOUT_PREVIEWS: &[(&str, &str)] = &[
    ("docked.svg", include_str!("../defaults/layouts/docked.svg")),
    ("docked-light.svg", include_str!("../defaults/layouts/docked-light.svg")),
    ("islands.svg", include_str!("../defaults/layouts/islands.svg")),
    ("islands-light.svg", include_str!("../defaults/layouts/islands-light.svg")),
];

pub fn shipped_layouts() -> Vec<&'static str> {
    LAYOUTS.iter().map(|(n, _)| *n).collect()
}

fn shipped_layout(name: &str) -> &'static str {
    LAYOUTS.iter().find(|(n, _)| *n == name).unwrap_or(&LAYOUTS[0]).1
}

/// A layout as shipped (docked for names Canopy doesn't ship).
fn default_layout(name: &str) -> Node {
    serde_json::from_str(shipped_layout(name)).expect("defaults/layouts are valid")
}

fn layout_path(name: &str) -> PathBuf {
    file(&format!("layouts/{name}.json"))
}

/// Layout names on disk, in order: the shipped ones, then the user's own alphabetically.
/// A layout whose mods are gone (Zen after the update) isn't offered;
/// `layout.switch {name}` still reaches it.
pub(crate) fn layout_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(file("layouts"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_owned))
        .filter(|n| missing_mods(n).is_empty())
        .collect();
    names.sort_by_key(|n| (LAYOUTS.iter().position(|(name, _)| name == n).unwrap_or(LAYOUTS.len()), n.clone()));
    names
}

fn state_path(name: &str) -> PathBuf {
    file(&format!("layouts/.state/{name}.json"))
}

/// The clicks on a layout (layout_sync.rs), none if unreadable.
fn read_state(name: &str) -> layout_sync::State {
    std::fs::read_to_string(state_path(name)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn state_text(s: &layout_sync::State) -> String {
    serde_json::to_string_pretty(s).unwrap_or_default() + "\n"
}

/// Where to set `path` aside: `<path>.<tag>-<time>`, with `-2`, `-3` ... when
/// that's taken, so an older one is never replaced.
pub(crate) fn aside(path: &std::path::Path, tag: &str) -> PathBuf {
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    (1..).map(|i| path.with_file_name(if i == 1 { format!("{name}.{tag}-{stamp}") } else { format!("{name}.{tag}-{stamp}-{i}") })).find(|p| !p.exists()).unwrap_or_else(|| path.to_path_buf())
}

/// Writes through a temporary file and a rename, so a reader never sees half
/// a file. Says whether it worked.
fn write_atomic(path: &std::path::Path, text: &str) -> bool {
    match crate::persist::write_atomic(path, text) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!("cannot write {}: {error}", path.display());
            false
        }
    }
}

/// Every `"mod": "<name>"` in a layout tree.
fn named_mods(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => o.iter().for_each(|(k, v)| match v {
            Value::String(s) if k == "mod" => out.push(s.clone()),
            _ => named_mods(v, out),
        }),
        Value::Array(a) => a.iter().for_each(|v| named_mods(v, out)),
        _ => {}
    }
}

/// The mods a layout file names that aren't in mods/ (frame mods are always there).
fn missing_mods(name: &str) -> Vec<String> {
    let Some(layout) = std::fs::read_to_string(layout_path(name)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return vec![] };
    let mut used = Vec::new();
    named_mods(&layout, &mut used);
    used.sort();
    used.dedup();
    used.retain(|m| m != "chat" && !m.starts_with("frame-") && !mods::mods_dir().join(m).is_dir());
    used
}

fn install_layouts() {
    if let Err(e) = mods::sync_layouts(&mods::app_dir(), LAYOUTS) {
        tracing::warn!("cannot install layouts: {e}");
    }
    let dir = file("layouts");
    crate::mods::remove_retired_asset(
        &dir,
        "win98.svg",
        &[
            "e678058d704b89dc809d85c9ecfd4b1b011d01a3589ff85d2e056091561b1c45",
        ],
    );
    for (name, text) in LAYOUT_PREVIEWS {
        let _ = mods::write_if_changed(&file(&format!("layouts/{name}")), text);
    }
}

fn clone_layout(name: &str, to: &str) -> std::io::Result<()> {
    if !mods::valid_name(name) || !mods::valid_name(to) {
        return Err(std::io::Error::other("names use letters, digits, - or _"));
    }
    let mut node: Node = serde_json::from_str(&std::fs::read_to_string(layout_path(name))?)?;
    node.cloned_from = Some(crate::layout::ClonedFrom { name: name.into(), version: env!("CARGO_PKG_VERSION").into() });
    let text = layout_sync::text_of(&node);
    use std::io::Write;
    let mut dest = std::fs::OpenOptions::new().write(true).create_new(true).open(layout_path(to))?;
    let result = (|| {
        dest.write_all(text.as_bytes())?;
        mods::copy_layout_state(&mods::app_dir(), name, to)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(layout_path(to));
        let _ = std::fs::remove_file(state_path(to));
    }
    result
}

struct Term {
    view: Entity<TerminalView>,
    address: String,
    focus: FocusHandle,
    _sub: Subscription,
}

enum TerminalChange {
    Keep { space: String, tab: String, pane: String, name: String, target: Option<String>, axis: Axis },
    Park,
}

struct PendingTerminalChange {
    change: TerminalChange,
    reply: std::sync::mpsc::Receiver<Result<(), String>>,
}

/// The slot of a terminal shown in a pane in place of its own (`<pane>#swap`).
const SWAP: &str = "#swap";

struct Copy {
    inst: Instance,
    /// Its number for commands (`mods::prepare_load`); 0 if it never loaded.
    id: u64,
    root: Option<Entity<ShellRoot>>,
    _watch: Option<Watcher>,
    error: Option<String>,
    /// The `changes` mod's pane, drawn by the app.
    changes: Option<Entity<canvas_view::ChangesView>>,
}

/// A notification (defaults/mods/toast): see AGENTS.md "Toasts" for when to raise one.
pub(crate) struct Toast { pub title: String, pub body: Option<String>, pub level: Level, pub action: Option<(String, Value)> }

#[derive(Clone, Copy)]
pub(crate) enum Level { Info, Success, Warning, Error }

impl Level {
    fn name(self) -> &'static str {
        match self { Level::Info => "info", Level::Success => "success", Level::Warning => "warning", Level::Error => "error" }
    }
}

/// The overlay spec `open_overlay` takes for a toast; absent fields are left out.
pub(crate) fn toast_json(t: &Toast) -> Value {
    let mut note = json!({"title": t.title, "level": t.level.name()});
    if let Some(body) = &t.body { note["body"] = json!(body); }
    if let Some((name, args)) = &t.action {
        note["action"] = json!({"name": name, "args": args});
        // The jump button says "Go to" unless the command has a better word.
        if name == "chat.api_key" { note["action"]["label"] = json!("Set API key"); }
        if name == "chat.apply_now" { note["action"]["label"] = json!("Apply now"); }
        if name == "voice.download" { note["action"]["label"] = json!("Download"); }
        if name == "voice.setup" { note["action"]["label"] = json!("Open voice settings"); }
        // Only its button undoes: a click elsewhere on the toast must not.
        if name == "app.propose_undo" {
            note["actions"] = json!([{"label": "Undo", "name": name, "args": args}]);
            note.as_object_mut().map(|n| n.remove("action"));
        }
        // A button of its own, shown on the closed toast too: a click elsewhere only opens the chat.
        if name == "chat.start_over" {
            note["actions"] = json!([{"label": "Start over", "name": name, "args": args}]);
            note["action"] = json!({"name": "canvas.pane_new", "args": {"kind": "chat"}});
        }
    }
    json!({"kind": "toast", "notification": note})
}

#[derive(Clone, Copy, PartialEq)]
enum OverlayKind {
    Dialog,
    Popup,
    Toast,
    /// Stays until closed, moves where it's dropped, comes to the front when
    /// pressed (`movable.rs`). Never holds the keyboard on its own.
    Window,
}

impl OverlayKind {
    /// Dialogs and popups hold the keyboard while open (Esc closes them).
    fn modal_keys(self) -> bool {
        matches!(self, OverlayKind::Dialog | OverlayKind::Popup)
    }
}

struct Overlay {
    id: String,
    kind: OverlayKind,
    slot: String,
    at: Point<Pixels>,
    /// Popup hangs above the floating block under the pointer.
    above: bool,
    /// As designed; drawn at the current zoom. Up to 1: a share of the window.
    size: Size<f32>,
    /// A toast's deadline and its full timeout, which restarts when the pointer leaves it.
    /// None: it stays until closed (any other overlay, or a toast its mod kept).
    expires: Option<(Instant, Duration)>,
    focus: FocusHandle,
    /// Blocks instead of one mod (terminals too), ids prefixed with the overlay's.
    layout: Option<Node>,
    /// `at: "top"`: centered, this far below the window's top.
    top: Option<f32>,
    /// As tall as its content (size.height is the most).
    fit: bool,
    /// A click beside it doesn't close it (the first-run welcome).
    modal: bool,
    /// `frame: "none"`: no border, corners, shadow or background; the mod draws its own.
    bare: bool,
    /// A window: where its top left is (None: centered) and its name (`key`).
    place: Option<Point<Pixels>>,
    key: Option<String>,
    /// An app-owned overlay that stays open across layout switches.
    frame: bool,
}

struct Drag {
    container: String,
    index: usize,
    axis: Axis,
}

#[derive(Default)]
struct Watched {
    settings: Option<SystemTime>,
    keys: Option<SystemTime>,
    programs: Option<SystemTime>,
}

pub struct AppWindow {
    #[cfg(test)]
    pub(crate) renders: usize,
    /// Counts this view's own `notify`s (not a terminal's output): terminal panes replay their last
    /// frame while it holds. shortcut: every notify of this view repaints every pane (hover on chrome
    /// and toasts notify it too); give those their own views to fix that.
    pane_rev: u64,
    /// Turns in the header of every working agent.
    spinner: Entity<canvas_view::Spinner>,
    pulse: Entity<canvas_view::Pulse>,
    header_fade: Entity<ai_elements::FadeIn>,
    canvas_state: canvas_view::State,
    core: Arc<Core>,
    runtime: Option<Rc<ShellRuntime>>,
    chrome: Node,
    /// Which layout `chrome` is (`layouts/<name>.json`).
    layout_name: String,
    /// The agent an `{ "agent": "focused" }` block shows (by address); any core
    /// terminal, so sub-agents outside workspaces work too.
    agent: Option<String>,
    /// The agent view that has the keyboard, so it's only taken on change.
    agent_focused: Option<String>,
    /// A CLI of another build was already told.
    warned_build: bool,
    /// `canopy run`: the last runs, and the `canvas.expect`s waiting to come true.
    /// The finished run each terminal pane still shows (canvas_view/activity.rs).
    activity: HashMap<String, canvas_view::activity::Activity>,
    runs: canvas_view::Runs,
    /// Commands agents wait on the user's answer for, by dialog overlay id.
    asks: std::collections::HashMap<String, canvas_view::Ask>,
    /// Questions not shown yet, oldest first: their overlay id and dialog.
    ask_queue: std::collections::VecDeque<(String, Value)>,
    /// Agents' own questions (`agent.ask`).
    quiet: canvas_view::Quiet,
    /// Panes showing another terminal for now (pane → address), e.g. a sub-agent
    /// looked at in place of its parent. Not saved; the pane keeps its own.
    swapped: HashMap<String, String>,
    float_drag: Option<floats::FloatDrag>,
    pane_drag: Option<pane_drag::PaneDrag>,
    pane_grip_hover: Option<String>,
    /// Each pane's top row the grip sits centered in: its top header, else a strip.
    pane_grip_rows: RefCell<HashMap<String, f32>>,
    /// A window (`kind: "window"` overlay) being pressed or dragged.
    win_drag: Option<movable::WinDrag>,
    float_anims: HashMap<String, floats::FloatAnim>,
    float_reveal: HashMap<String, floats::Reveal>,
    float_hover: HashSet<String>,
    /// Bumped on every hover change, so a delayed leave knows it's still current.
    float_leave: HashMap<String, u64>,
    model: Model,
    /// Terminal views by block id (panes and chrome terminal blocks).
    terms: HashMap<String, Term>,
    /// Mod copies by slot (block id, `<stack>#header`, or `overlay:<id>`).
    copies: HashMap<String, Copy>,
    overlays: Vec<Overlay>,
    folders: BTreeMap<String, Found>,
    /// Mods placed once; later the layout decides where (or whether) they show.
    seen: BTreeSet<String>,
    bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    layout_overlay_bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    hidden_fit: pane_size::HiddenFit,
    drag: Option<Drag>,
    written_layout: String,
    /// The shown layout as its file has it; `chrome` is this plus the clicks
    /// (layout_sync.rs).
    file_chrome: Node,
    written_state: String,
    picked_theme: Option<crate::layout::ThemeChoice>,
    /// Whether the shown layout's file read and parsed (or is simply
    /// missing): a broken one is never written over.
    layout_file_ok: bool,
    written_view: String,
    /// config.toml: zoom and sounds.
    person: settings::Person,
    /// What the last command made or why it didn't (for callers that wait for it).
    reply: Option<Value>,
    /// The control socket caller of the command running now. A command that answers later
    /// (a browser pane's read or shot) takes it and sends its reply when ready.
    held_reply: Option<std::sync::mpsc::Sender<Value>>,
    /// The terminal that sent the control request running now (None: the person). Commands that
    /// act as their caller read it: leases and reports.
    control_caller: Option<String>,
    /// Who holds each simulator and browser pane (src/lease.rs), and the one clock that ends idle
    /// leases: it runs only while a lease exists.
    leases: crate::lease::Leases,
    lease_clock: Option<Task<()>>,
    /// Helpers started with `--device`, and whether each reported (src/verify.rs).
    device_helpers: crate::verify::Helpers,
    /// A plan-review hook stays blocked until the person decides in the rendered plan tab.
    plan_reviews: HashMap<String, PlanReviewWait>,
    plan_editors: HashMap<String, PlanEditWait>,
    /// The `where` label last written per terminal address.
    written_where: HashMap<String, String>,
    /// `herdr.seen` turns written but not yet back from the core.
    written_seen: HashMap<String, u64>,
    /// Per terminal: what was last notified this turn (docs/site/content/notifications.md), and the last `canopy.notice` label read.
    notices: HashMap<String, notice::Pane>,
    /// Per terminal: what its last notification went out as, for one that replaces it.
    delivered: HashMap<String, notice::Delivered>,
    /// Problems sent to the desktop whose words are only in their toast: shown when the window is
    /// active again.
    #[cfg(not(target_os = "macos"))]
    waiting_toasts: Vec<Value>,
    notice_labels: HashMap<String, String>,
    /// Agents the person is looking at, and the turn they were shared as seen at.
    looked: HashMap<String, u64>,
    watched: Watched,
    /// Core's terminal records by address.
    live: HashMap<String, Value>,
    listed_once: bool,
    /// Agents already warned about missing Canopy hooks this run: one toast per agent, not per start.
    integration_warned: std::collections::HashSet<String>,
    /// Agents that appeared and have not finished a turn yet: (program key, turn then, when seen).
    integration_pending: HashMap<String, (String, u64, std::time::SystemTime)>,
    #[cfg(target_os = "macos")]
    notification_focus: Option<String>,
    /// Live folders by address (from the shell process).
    cwds: HashMap<String, String>,
    /// What the Changes list and panes read (changes_view.rs).
    changes_column: canvas_view::ChangesColumn,
    /// The file a press in the Changes list asks the Changes tab to show.
    changes_reveal: Option<String>,
    /// When each terminal's repo and branch were last read, and what it was doing.
    folders_checked: HashMap<String, FolderCheck>,
    /// When Canopy started each terminal: a listing already in flight can't know them yet.
    born: RefCell<HashMap<String, Instant>>,
    /// The grid the next terminal is born at, set by a canvas pane that knows its size before the
    /// shell starts (zsh pads its `%` mark to the width it starts at, so a later resize leaves it behind).
    spawn_size: Option<(u16, u16)>,
    /// Connection epoch: ignore replies from an old connection.
    core_generation: u64,
    checking_closed: bool,
    documents_watching: bool,
    draining: bool,
    changing_terminals: HashSet<String>,
    /// Closed terminals stay excluded until kill completes and a listing drops them.
    closing_terminals: HashMap<String, bool>,
    pending_terminals: std::collections::BTreeMap<String, PendingTerminalChange>,
    /// Each machine owns a document; the empty key is this core.
    documents: std::collections::BTreeMap<String, crate::mirror_sync::Slot>,
    initial_view: Option<crate::mirror::View>,
    pointer: Point<Pixels>,
    /// Where a press on a `window_drag` node started, until it moves the window.
    drag_from: Option<Point<Pixels>>,
    /// How often the window was told to move: the test window cannot do it.
    #[cfg(test)]
    moves: usize,
    titlebar_applied: Option<(crate::layout::Titlebar, Option<[f32; 2]>)>,
    /// Whether the window was full screen at the last render (the canvas bar drops its traffic-light inset).
    fullscreen: bool,
    focused_pane: Option<String>,
    /// The mod block holding the keyboard for directional navigation.
    focused_block: Option<String>,
    synced_model_pane: Option<String>,
    /// A terminal block in a window (an overlay's layout) holding the keyboard.
    /// `focused()` reports it like a layout terminal block; the focused pane stays.
    window_terminal: Option<String>,
    /// Whether the last sync showed the tab, to hand it the keyboard back when a stack shows it again.
    tab_shown: bool,
    pane_history: Vec<String>,
    window_active: bool,
    /// The system's appearance; a layout with a light and a dark theme follows it.
    system_dark: bool,
    /// The OS tells us when files change (`files.rs`); else the disk is polled.
    file_events: Option<crate::files::FileEvents>,
    /// Asks the housekeeping task for a pass (`wake`); one pending ask is enough.
    wake: async_channel::Sender<()>,
    /// Closes toasts when their time is up; runs only while a toast has a deadline.
    toast_clock: Option<Task<()>>,
    /// The orchestrator chat's thread and brain (src/chat.rs; glue in window/chat_pane.rs).
    chat: crate::chat::Chat,
    /// The chat's view, once the chat has been shown (window/chat_view.rs).
    chat_view: Option<chat_pane::ChatSlot>,
    /// The orchestrator's surface at the window's edge (window/canvas_view/surface.rs).
    surface: canvas_view::Surface,
    /// Each agent's plan limits as last read, for the spaces strip's meters (`read_usage`).
    usage: Vec<crate::usage::Reading>,
    /// Where the shell's regions go this frame.
    shell: canvas_view::Regions,
    sides: canvas_view::Sides,
    fields: canvas_view::Fields,
    /// The window just came to front: repos are looked at again once (`track_folders`).
    folders_stale: bool,
    /// Wakes housekeeping on every redraw request (anything that changed what shows).
    _wake_on_notify: Option<Subscription>,
    focus: FocusHandle,
    /// Held by the file column, where a paste opens the copied file.
    panel_paste_focus: FocusHandle,
    /// Held by the toolbar and the two islands tile view tucks away with it.
    tools_focus: [FocusHandle; 3],
    _tasks: Vec<Task<()>>,
    /// Gives the keyboard back when what had it leaves the screen (`restore_focus`).
    _focus_lost: Option<Subscription>,
    _canvas_keys: Option<Subscription>,
    /// Remembers where the window is (`place.rs`); the write waiting to settle.
    _place: Option<Subscription>,
    place_write: Option<Task<()>>,
}

struct PlanReviewWait {
    id: crate::plan_review::ReviewId,
    request: crate::plan_review::Request,
    revision: crate::comments::Revision,
    reply: std::sync::mpsc::Sender<Value>,
}

struct PlanEditWait {
    id: crate::plan_review::ReviewId,
    reply: std::sync::mpsc::Sender<Value>,
}

impl AppWindow {
    pub fn new(core: Arc<Core>, requests: async_channel::Receiver<Request>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let runtime = ShellRuntime::new_with_components(cx, mods::components()).map_err(|e| tracing::error!("script runtime failed, mods are off: {e:#}")).ok();
        let (wake_tx, wake_rx) = async_channel::bounded(1);
        let file_events = crate::files::watch(&mods::app_dir(), #[cfg(test)] cx.background_executor().clone());
        if let (Some(runtime), Some(events)) = (&runtime, &file_events) {
            runtime.set_source_revision_provider(events.revision_provider());
        }
        mods::note_fonts(cx);
        let seen = std::fs::read_to_string(file("seen.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut w = AppWindow {
            #[cfg(test)]
            renders: 0,
            pane_rev: 0,
            spinner: cx.new(|_| canvas_view::Spinner::default()),
            pulse: cx.new(|_| canvas_view::Pulse::default()),
            header_fade: cx.new(|_| ai_elements::FadeIn::new()),
            canvas_state: canvas_view::State::load(),
            core,
            runtime,
            chrome: default_layout(LAYOUTS[0].0),
            layout_name: LAYOUTS[0].0.into(),
            agent: None,
            agent_focused: None,
            warned_build: false,
            asks: Default::default(),
            ask_queue: Default::default(),
            quiet: Default::default(),
            runs: Default::default(),
            activity: Default::default(),
            swapped: HashMap::new(),
            float_drag: None,
            pane_drag: None,
            pane_grip_hover: None,
            pane_grip_rows: RefCell::default(),
            win_drag: None,
            float_anims: HashMap::new(),
            float_reveal: HashMap::new(),
            float_hover: HashSet::new(),
            float_leave: HashMap::new(),
            model: Model::default(),
            terms: HashMap::new(),
            copies: HashMap::new(),
            overlays: Vec::new(),
            folders: mods::scan().into_iter().map(|f| (f.id.clone(), f)).collect(),
            seen,
            bounds: Default::default(),
            layout_overlay_bounds: Default::default(),
            hidden_fit: Default::default(),
            drag: None,
            written_layout: String::new(),
            file_chrome: default_layout(LAYOUTS[0].0),
            written_state: String::new(),
            picked_theme: None,
            layout_file_ok: true,
            written_view: String::new(),
            person: settings::Person::default(),
            reply: None,
            held_reply: None,
            control_caller: None,
            leases: Default::default(),
            lease_clock: None,
            device_helpers: Default::default(),
            plan_reviews: HashMap::new(),
            plan_editors: HashMap::new(),
            written_where: HashMap::new(),
            written_seen: HashMap::new(),
            notices: HashMap::new(),
            delivered: HashMap::new(),
            #[cfg(not(target_os = "macos"))]
            waiting_toasts: Vec::new(),
            notice_labels: HashMap::new(),
            looked: HashMap::new(),
            watched: Watched::default(),
            live: HashMap::new(),
            listed_once: false,
            integration_warned: Default::default(),
            integration_pending: Default::default(),
            #[cfg(target_os = "macos")]
            notification_focus: None,
            cwds: HashMap::new(),
            changes_column: Default::default(),
            changes_reveal: None,
            folders_checked: HashMap::new(),
            born: RefCell::new(HashMap::new()),
            spawn_size: None,
            core_generation: 0,
            checking_closed: false,
            documents_watching: false,
            draining: false,
            changing_terminals: HashSet::new(),
            closing_terminals: HashMap::new(),
            pending_terminals: Default::default(),
            documents: {
                let mut local = crate::mirror_sync::Slot::default();
                local.connection(true, None, None);
                [(String::new(), local)].into()
            },
            initial_view: std::fs::read_to_string(file("view.json")).ok().and_then(|s| serde_json::from_str(&s).ok()),
            pointer: Point::default(),
            drag_from: None,
            #[cfg(test)]
            moves: 0,
            titlebar_applied: None,
            fullscreen: false,
            focused_pane: None,
            focused_block: None,
            synced_model_pane: None,
            window_terminal: None,
            tab_shown: true,
            pane_history: Vec::new(),
            window_active: true,
            system_dark: is_dark(window.appearance()),
            file_events,
            wake: wake_tx,
            toast_clock: None,
            chat: crate::chat::Chat::new(crate::thread::Store::new(crate::thread::default_root()), true),
            chat_view: None,
            usage: Vec::new(),
            surface: canvas_view::Surface::new(cx),
            shell: Default::default(),
            sides: Default::default(),
            fields: Default::default(),
            folders_stale: false,
            _wake_on_notify: None,
            focus: cx.focus_handle(),
            panel_paste_focus: cx.focus_handle(),
            tools_focus: std::array::from_fn(|_| cx.focus_handle()),
            _tasks: Vec::new(),
            _focus_lost: None,
            _canvas_keys: None,
            _place: None,
            place_write: None,
        };
        w._wake_on_notify = Some(cx.observe_self(|this, _| this.wake()));
        let owner = cx.weak_entity();
        let owner_window = window.window_handle();
        w._canvas_keys = Some(cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != owner_window { return; }
            let swallowed = owner.update(cx, |this, cx| {
                if this.record_shortcut(&event.keystroke) { return true; }
                #[cfg(target_os = "macos")]
                if this.annotation_escape(&event.keystroke, window, cx) { return true; }
                this.canvas_key(&event.keystroke, window, cx)
            }).unwrap_or(false);
            if swallowed { cx.stop_propagation(); }
        }));
        w._focus_lost = Some(cx.on_focus_lost(window, |this, window, cx| this.restore_focus(window, cx)));
        // The keyboard in the tucked toolbar brings it up.
        for handle in w.tools_focus.clone() {
            fn check(this: &mut AppWindow, window: &mut Window, cx: &mut Context<AppWindow>) {
                this.canvas_state.tools_focused = this.tools_focus.iter().any(|h| h.contains_focused(window, cx));
                cx.notify();
            }
            cx.on_focus_in(&handle, window, check).detach();
            cx.on_focus_out(&handle, window, |this, _, window, cx| check(this, window, cx)).detach();
        }
        w._place = Some(cx.observe_window_bounds(window, |this, window, cx| {
            // A menu is anchored to window pixels, so a resize would leave it in the wrong place.
            this.close_menus(window, cx);
            // A resize notifies nothing else: hidden tabs are refit by housekeeping.
            this.wake();
            if let Some(t) = crate::place::changed(window, cx) {
                this.place_write = Some(t);
            }
        }));
        cx.observe_in(&cx.entity(), window, |this, _, window, cx| {
            this.pane_rev += 1;
            this.check_expects(window, cx);
        }).detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.close_menus(window, cx);
            }
            #[cfg(not(target_os = "macos"))]
            if window.is_window_active() {
                this.show_waiting_toasts(window, cx);
            }
            this.window_state_changed(window, cx);
        }).detach();
        cx.observe_window_appearance(window, |this, window, cx| this.window_state_changed(window, cx)).detach();
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        window.observe_button_layout_changed(|window, _| window.refresh()).detach();
        let closing = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            // On macOS, the app quit hook saves the main window and GPUI drops the pop-outs.
            if cfg!(target_os = "macos") {
                cx.quit();
                return false;
            }
            let _ = closing.update(cx, |this, cx| {
                this.close_pop_outs(cx);
                this.prepare_close(window, cx);
            });
            crate::place::save(window, cx);
            true
        });
        settings::install_themes();
        crate::programs::install_icons();
        w.programs_read(crate::programs::load(), window, cx);
        w.watched.programs = mtime(&crate::programs::path());
        w.reload_config(window, cx);
        mods::warm_known_agents();
        #[cfg(not(test))]
        crate::sim::warm();
        // Test windows run this startup too; they must never write the person's harness folders.
        #[cfg(not(test))]
        if let Err(error) = crate::skill::install_for_installed() {
            w.toast(Toast {
                title: "Could not install the Canopy skill".into(),
                body: Some(error.to_string()),
                level: Level::Error,
                action: None,
            }, window, cx);
        }
        #[cfg(not(test))]
        if let Err(error) = crate::usage::track_claude_limits() {
            w.toast(Toast {
                title: "Could not track Claude limits".into(),
                body: Some(error.to_string()),
                level: Level::Error,
                action: None,
            }, window, cx);
        }
        w.check_editors(window, cx);
        #[cfg(not(test))]
        if w.person.updates_check {
            w.check_for_update(false, window, cx);
        }
        // Homes from before `app.layout` keep their choice of a layout of their own.
        if let Some(own) = mods::leave_main(&mods::app_dir(), mods::shared("layout").as_ref().and_then(Value::as_str)) {
            w.write_person(|p| p.layout = own, window, cx);
        }
        install_layouts();
        let name = w.person.layout.clone();
        if !layout_path(&name).exists() { w.no_layout(&name, window, cx); }
        // A layout whose mods are gone (Zen, T4, ADE after the update took
        // theirs) starts on Canopy's instead of a wall of "did not load".
        let gone = missing_mods(&name);
        w.load_layout(if gone.is_empty() && layout_path(&name).exists() { &name } else { LAYOUTS[0].0 });
        w.apply_look(window, cx);
        w.show_layout_notes(window, cx);
        if let Some(error)=w.canvas_state.error.take() {w.layout_notice("Canvas",&error,window,cx);}
        if !gone.is_empty() {
            let note = json!({ "title": format!("{name} needs mods that aren't here"), "body": format!("Showing docked instead. Missing: {}. Your {name} layout file is still there.", gone.join(", ")), "level": "info", "timeout": 12000 });
            w.open_overlay(mods::new_overlay_id(), json!({ "kind": "toast", "notification": note }), window, cx);
        }

        // Housekeeping runs when something asked for it (`wake`), never on a clock:
        // an idle window has no timer ticking. The timers below exist only while
        // work is pending.
        w._tasks.push(cx.spawn_in(window, async move |this, cx| {
            while wake_rx.recv().await.is_ok() {
                // A burst of changes is one pass.
                cx.background_executor().timer(Duration::from_millis(150)).await;
                while wake_rx.try_recv().is_ok() {}
                loop {
                    let Ok(again) = this.update_in(cx, |this, window, cx| this.housekeep(window, cx)) else { return };
                    // At most two passes a second, so a failing read retries at a steady pace.
                    cx.background_executor().timer(Duration::from_millis(350)).await;
                    if !again && wake_rx.is_empty() { break; }
                    while wake_rx.try_recv().is_ok() {}
                }
            }
        }));
        if w.file_events.is_none() {
            // shortcut: the no-OS-watcher fallback scans the disk once a second for ever; only used when the watcher failed to start, replace if that is ever common.
            w._tasks.push(cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this.update_in(cx, |this, window, cx| this.scan_disk(window, cx)).is_err() { break; }
                }
            }));
        }
        // The mods runtime's totals feed the benchmark log (`HERDR_APP_BENCH`) only.
        if std::env::var_os("HERDR_APP_BENCH").is_some() {
            w._tasks.push(cx.spawn_in(window, async move |this, cx| {
                loop {
                    let ok = this.update(cx, |this, _| if let Some(r) = &this.runtime { crate::bench::note_mods(&r.read_metrics()) }).is_ok();
                    if !ok { break; }
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
            }));
        }
        if let Some(events) = w.file_events.clone() {
            w._tasks.push(cx.spawn_in(window, async move |this, cx| {
                while let Ok(mut changed) = events.changes.recv().await {
                    // An editor's save is several events: take them together.
                    cx.background_executor().timer(Duration::from_millis(80)).await;
                    while let Ok(more) = events.changes.try_recv() {
                        changed.extend(more);
                    }
                    if this.update_in(cx, |this, window, cx| this.files_changed(changed, window, cx)).is_err() {
                        break;
                    }
                }
            }));
        }
        w._tasks.push(cx.spawn_in(window, async move |this, cx| {
            while let Ok(req) = requests.recv().await {
                if this.update_in(cx, |this, window, cx| this.handle(req, window, cx)).is_err() {
                    break;
                }
            }
        }));
        w._tasks.push(cx.spawn_in(window, async move |this, cx| {
            // The terminals come from the core's events (a snapshot, then each
            // change). The loop sleeps until the core says something; only a
            // missing subscription (the core is down) is retried on a timer.
            let mut subscription = None;
            let mut subscribed_generation = u64::MAX;
            let mut event_lines = crate::hc::EventLines::default();
            let mut known_machines = Value::Null;
            let mut relist = false;
            loop {
                let Ok((core, generation)) = this.update(cx, |this, _| {
                    (this.core.clone(), this.core_generation)
                }) else { break };
                if generation != subscribed_generation {
                    drop(subscription.take());
                    event_lines = crate::hc::EventLines::default();
                    subscribed_generation = generation;
                    let local_core = core.clone();
                    let (sub, result) = cx.background_executor().spawn(async move {
                        let sub = local_core.subscribe().ok();
                        let result = crate::mirror_sync::round(&local_core, crate::mirror_sync::Work {
                            machine: String::new(), version: 0, write: None,
                        });
                        (sub, result)
                    }).await;
                    subscription = sub.map(|(channel, events, snapshot)| {
                        event_lines = crate::hc::EventLines::new(&snapshot);
                        (channel, events)
                    });
                    relist = true;
                    if this.update_in(cx, |this, window, cx| {
                        if generation != this.core_generation { return; }
                        this.documents.entry(String::new()).or_default().connection(true, None, None);
                        this.documents_updated(None, vec![result], window, cx);
                        this.sync(window, cx);
                    }).is_err() { break; }
                }
                // Sleep until news.
                let mut first = None;
                if !relist {
                    match subscription.as_ref().map(|(_, events)| events.clone()) {
                        Some(events) => first = Some(events.recv().await),
                        // shortcut: machines send no events and are not asked here while hc::REMOTE_ENABLED is off; asking them again needs a timer raced against the events.
                        None => cx.background_executor().timer(Duration::from_secs(1)).await,
                    }
                }
                let relisting = std::mem::take(&mut relist);
                let (sub, machines, refresh, listed, lines, machine_names) = cx.background_executor().spawn(async move {
                    // The local stream forwards remote doc events too.
                    let mut sub = subscription;
                    let (mut refresh, mut terminals) = (false, relisting);
                    if sub.is_none() && let Ok((channel, events, snapshot)) = core.subscribe() {
                        event_lines = crate::hc::EventLines::new(&snapshot);
                        sub = Some((channel, events));
                        (refresh, terminals) = (true, true);
                    }
                    let mut closed = false;
                    if let Some((channel, events)) = &sub {
                        for event in first.into_iter().chain(std::iter::from_fn(|| events.try_recv().ok().map(Ok))) {
                            if let Ok(crate::hc::Stream::Data(bytes)) = event {
                                let pushed = event_lines.push(&bytes);
                                refresh |= pushed.docs;
                                terminals |= pushed.terminals;
                                core.credit(*channel, bytes.len());
                            } else { (refresh, closed) = (true, true); }
                        }
                    }
                    // A stream that ended is subscribed to again, with a fresh snapshot.
                    if closed { sub = None; }
                    let machines = if crate::hc::REMOTE_ENABLED && terminals { core.call("machine.list", json!({})).ok() } else { None };
                    let machines_changed = machines.as_ref().is_some_and(|m| m != &known_machines);
                    if let Some(m) = &machines { known_machines = m.clone(); }
                    let listed = (terminals || machines_changed).then(|| event_lines.local_live(&core.hello, &known_machines));
                    (sub, machines, refresh, listed, event_lines, known_machines)
                }).await;
                let watching = sub.is_some();
                subscription = sub;
                event_lines = lines;
                known_machines = machine_names;
                let (seen, resynced) = event_lines.take_seen();
                if this.update_in(cx, |this, window, cx| {
                    if generation != this.core_generation { return; }
                    // Our seen writes the core has applied (or, after a fresh
                    // snapshot, can't tell): its labels decide again.
                    if resynced {
                        this.written_seen.clear();
                    } else {
                        this.written_seen.retain(|a, w| seen.get(a).is_none_or(|s| s < w));
                    }
                    this.documents_watching = watching;
                    if watching { this.documents.entry(String::new()).or_default().connection(true, None, None); }
                    let changed = this.documents_updated(machines, vec![], window, cx);
                    match listed {
                        Some(v) => this.terminals_listed(v, window, cx),
                        None => this.tend_terminals(false, window, cx),
                    }
                    if changed { this.sync(window, cx); }
                    // The hidden tabs settle over two passes.
                    if this.fit_hidden_tabs(window, cx) { this.wake(); }
                    this.flush_documents(refresh, window, cx);
                }).is_err() { break; }
                // News that comes meanwhile waits here: a busy agent's title changes many times
                // a second, and the window takes them at most twice a second.
                cx.background_executor().timer(Duration::from_millis(400)).await;
            }
        }));
        w._tasks.push(cx.spawn_in(window, async move |this, cx| {
            // Cores restart (upgrades, crashes) and their programs survive: keep
            // the panes, reconnect, reattach the same terminals.
            loop {
                let Ok(core) = this.update(cx, |this, _| this.core.clone()) else { break };
                core.closed().await;
                tracing::warn!("lost the core; reconnecting");
                let fresh = loop {
                    cx.background_executor().timer(Duration::from_millis(1000)).await;
                    if let Ok(core) = cx.background_executor().spawn(async { Core::connect() }).await {
                        break core;
                    }
                };
                if this.update(cx, |this, cx| this.reconnected(fresh, cx)).is_err() {
                    break;
                }
            }
        }));
        w.window_state_changed(window, cx);
        w.sync(window, cx);
        w.restore_focus(window, cx);
        // The first time the app opens: the frame's welcome (it sets
        // "frame.welcomed" when you start or skip).
        cx.defer_in(window, |this, window, cx| this.open_kept_windows(window, cx));
        // 0.1.0 kept space colors under its own word.
        if mods::shared("space.colors").is_none()
            && let Some(c) = mods::shared("project.colors")
        {
            mods::set_shared("space.colors".into(), c);
        }
        let first_install = mods::shared("frame.welcomed").is_none();
        if first_install {
            cx.defer_in(window, |this, window, cx| this.open_welcome(window, cx));
        }
        w
    }

    fn open_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A window over the live app (nothing dims), centered and movable:
        // each step changes what's behind it, and a click beside it doesn't end it.
        let spec = json!({ "mod": "frame-welcome", "kind": "window", "width": 660, "height": 600 });
        self.open_overlay(mods::new_overlay_id(), spec, window, cx);
    }

    fn reconnected(&mut self, core: Arc<Core>, cx: &mut Context<Self>) {
        tracing::info!("reconnected to the core");
        self.core_generation += 1;
        self.documents_watching = false;
        for (machine, slot) in &mut self.documents {
            slot.available = false;
            slot.connected = machine.is_empty();
            slot.read_attempted = false;
            slot.pending = None;
            slot.blocked = false;
        }
        self.core = core.clone();
        self.publish(cx);
        for (_, view) in self.terminal_views(cx) {
            view.update(cx, |v, cx| v.reattach(core.clone(), cx));
        }
        cx.notify();
    }

    fn report(&mut self, what: &str, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Settings and keys both live in config.toml.
        let name = if matches!(what, "settings" | "keys") { crate::config::FILE.to_owned() } else { format!("{what}.json") };
        tracing::warn!("{name} not applied: {message}");
        self.open_overlay(mods::new_overlay_id(), json!({"kind":"toast", "notification":{"title":format!("{name} was not applied"), "body":message, "level":"error", "action":{"name":"canvas.pane_new","args":{"kind":"file","path":crate::config::path()}}}}), window, cx);
        let _ = std::fs::write(file(&format!("{what}.error")), format!("{name} was not applied: {}\n", message.strip_prefix(&format!("{name}: ")).unwrap_or(&message)));
    }

    /// Says what is wrong with programs.json, as a toast and in `programs.error`, or clears that.
    fn programs_read(&mut self, read: Result<Option<String>, String>, window: &mut Window, cx: &mut Context<Self>) {
        match read {
            Ok(None) => { let _ = std::fs::remove_file(file("programs.error")); }
            Ok(Some(ignored)) => {
                tracing::warn!("{ignored}");
                let _ = std::fs::write(file("programs.error"), format!("{ignored}\n"));
                self.toast(Toast { title: "programs.json was partly applied".into(), body: Some(ignored), level: Level::Warning,
                    action: Some(("canvas.pane_new".into(), json!({"kind":"file","path":crate::programs::path()}))) }, window, cx);
            }
            Err(e) => self.report("programs", &e, window, cx),
        }
    }

    // ---- config files ------------------------------------------------------

    /// Changes config.toml from inside the app (the zoom keys). If the file
    /// is broken mid-edit, the change applies for now without touching it.
    fn write_person(&mut self, change: impl FnOnce(&mut settings::Person), window: &mut Window, cx: &mut Context<Self>) {
        let broken = settings::load_person().is_err();
        change(&mut self.person);
        if !broken {
            if let Err(e) = settings::write_person(&self.person) {
                tracing::warn!("cannot write config.toml: {e}");
            }
            self.watched.settings = mtime(&settings::path());
        }
        self.apply_look(window, cx);
    }

    /// Runs with the shown layout's look (its root node) at the person's zoom.
    fn apply_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A layout's fonts arrive with its mod: added since the start, they load now.
        if settings::load_home_fonts(cx) {
            mods::note_fonts(cx);
        }
        #[cfg(target_os = "macos")]
        crate::macos::apply_person(&self.person, cx);
        let s = settings::Settings::compose(&self.person, &self.chrome.look, self.system_dark);
        let problems = s.problems();
        if !problems.is_empty() {
            self.report_layout(&problems.join("; "));
        }
        let old_theme = settings::theme();
        if settings::set(s) {
            for term in self.terms.values() {
                term.view.read(cx).refresh_theme();
            }
            mods::apply_theme(cx);
            if old_theme != settings::theme() {
                self.refresh_preview_comment_highlights(cx);
            }
            self.refresh_mods(cx);
            window.refresh();
        }
    }

    fn reload_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = (self.watched.settings, self.watched.programs);
        // What starting did to the config (moved in from settings.json and keys.json), once.
        if let Some((body, level)) = crate::config::take_note() {
            self.open_overlay(mods::new_overlay_id(), json!({"kind":"toast", "notification":{"title":"Settings now live in config.toml", "body":body, "level":level,
                "action":{"name":"canvas.pane_new","args":{"kind":"file","path":crate::config::path()}}}}), window, cx);
        }
        let s_time = mtime(&settings::path());
        if s_time.is_none() || s_time != self.watched.settings {
            let old_gap = self.person.canvas_gap;
            // The first read is the start's, which picks the layout itself.
            let old_layout = self.watched.settings.is_some().then(|| self.person.layout.clone());
            let loaded = settings::load_person();
            match loaded {
                Ok(p) => {
                    #[cfg(not(test))]
                    let integration_changed = p.integration() != self.person.integration();
                    self.person = p;
                    crate::programs::set_integration(self.person.integration());
                    if let Some(unknown) = self.person.agents_integration_off_for.iter().find(|key| !crate::programs::is_program(key)) {
                        self.toast(Toast { title: format!("No agent called \"{unknown}\""),
                            body: Some("agents.integration_off_for takes keys from programs.json, such as \"claude\" or \"codex\".".into()),
                            level: Level::Warning, action: Some(("canvas.pane_new".into(), json!({"kind":"file","path":crate::config::path()}))) }, window, cx);
                    }
                    // Startup installs once after this; a later change adds or removes the skill where it belongs.
                    #[cfg(not(test))]
                    if integration_changed && self.watched.settings.is_some() && let Err(error) = crate::skill::install_for_installed() {
                        self.toast(Toast { title: "Could not update the Canopy skill".into(), body: Some(error.to_string()), level: Level::Error, action: None }, window, cx);
                    }
                    let _ = std::fs::remove_file(file("settings.error"));
                    if let Some(warning) = std::fs::read_to_string(settings::path()).ok().and_then(|t| settings::unknown_keys(&t)) {
                        self.open_overlay(mods::new_overlay_id(), json!({"kind":"toast", "notification":{"title":crate::config::FILE, "body":warning, "level":"warning",
                            "action":{"name":"canvas.pane_new","args":{"kind":"file","path":crate::config::path()}}}}), window, cx);
                    }
                }
                Err(e) => self.report("settings", &e, window, cx),
            }
            self.watched.settings = mtime(&settings::path());
            self.apply_look(window, cx);
            // An open Settings page reads the file again, and why the app refused it.
            mods::send_command("frame-settings", "config");
            if old_layout.is_some_and(|old| old != self.person.layout) {
                let name = self.person.layout.clone();
                if layout_path(&name).exists() { self.show_layout(&name, window, cx); } else { self.no_layout(&name, window, cx); }
            }
            if old_gap != self.person.canvas_gap && self.listed_once {
                let pins: Vec<_> = self.canvas_state.doc.panes.iter().map(|c| c.id.clone()).collect();
                for pin in pins { self.solve_layout(Some(&pin), None, cx); }
                let spaces: Vec<_> = self.canvas_state.doc.spaces.iter().map(|s| s.space.clone()).collect();
                for space in spaces { self.solve_layout(None, Some(&space), cx); }
                self.canvas_changed(cx);
            }
            self.tile_canvas(false, window, cx);
            cx.notify();
        }
        let k_time = mtime(&crate::keys::path());
        if k_time.is_none() || k_time != self.watched.keys {
            match crate::keys::load() {
                Ok(bindings) => {
                    crate::keys::install(bindings, cx);
                    self.refresh_mods(cx);
                    let _ = std::fs::remove_file(file("keys.error"));
                }
                Err(e) => {
                    self.report("keys", &e, window, cx);
                    if self.watched.keys.is_none() {
                        crate::keys::install(vec![], cx);
                    }
                }
            }
            self.watched.keys = mtime(&crate::keys::path());
        }
        let p_time = mtime(&crate::programs::path());
        if p_time != self.watched.programs {
            let read = crate::programs::load();
            let applied = read.is_ok();
            self.programs_read(read, window, cx);
            if applied {
                mods::warm_known_agents();
                self.check_editors(window, cx);
            }
            self.watched.programs = p_time;
            self.publish(cx);
        }
        // Brain profiles name agents from programs.json, so both files are loaded by now.
        if before != (self.watched.settings, self.watched.programs) { self.chat_config_changed(window, cx); }
    }

    /// Makes `name` the shown layout (its file, or its default if missing or
    /// broken), with the person's clicks on it.
    fn load_layout(&mut self, name: &str) {
        self.layout_name = name.to_owned();
        self.written_layout.clear();
        let mut from_file = false;
        // A file that's there but broken or unreadable is shown as shipped for
        // now and never written to (nor its clicks) until it's fixed.
        self.layout_file_ok = true;
        let mut chrome = match std::fs::read_to_string(layout_path(name)) {
            Ok(text) => match serde_json::from_str::<Node>(&text) {
                Ok(n) => {
                    self.written_layout = text;
                    from_file = true;
                    let _ = std::fs::remove_file(file("layout.error"));
                    n
                }
                Err(e) => {
                    self.report_layout(&e.to_string());
                    self.layout_file_ok = false;
                    default_layout(name)
                }
            },
            Err(e) => {
                self.layout_file_ok = e.kind() == std::io::ErrorKind::NotFound;
                default_layout(name)
            }
        };
        if from_file {
            self.keep_ids(&mut chrome);
        } else {
            fill_ids(&mut chrome, &mut self.model);
        }
        self.file_chrome = chrome.clone();
        let mut state = read_state(name);
        if self.layout_file_ok {
            // Clicks on fields the file changed since (an edit while the app
            // was closed or another layout showed, an update) give way.
            state.forget_since_saved(&chrome);
        }
        self.picked_theme = state.theme.clone();
        state.apply(&mut chrome);
        self.chrome = chrome;
        self.written_state.clear();
        if self.layout_file_ok {
            self.write_state(&state);
        }
        mods::set_shared("layout".into(), json!(name));
    }

    fn report_layout(&self, message: &str) {
        let name = &self.layout_name;
        tracing::warn!("layouts/{name}.json not applied: {message}");
        let _ = std::fs::write(file("layout.error"), format!("layouts/{name}.json was not applied: {message}\n"));
    }

    /// config.toml names a layout that is not in layouts/: the shown one stays.
    fn no_layout(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.toast(Toast { title: format!("No layout called \"{name}\""), body: Some(format!("app.layout can be {}.", layout_names().join(", "))),
            level: Level::Warning, action: Some(("canvas.pane_new".into(), json!({"kind":"file","path":crate::config::path()}))) }, window, cx);
    }

    /// Picks the layout `name`, or the next one after the current, and keeps the choice in
    /// config.toml.
    fn switch_layout(&mut self, name: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let names = layout_names();
        let next = match name {
            Some(n) if mods::valid_name(n) && layout_path(n).exists() => n.to_owned(),
            Some(n) => {
                tracing::warn!("no layout {n:?} in layouts/");
                return;
            }
            None => {
                let i = names.iter().position(|n| *n == self.layout_name).map_or(0, |i| i + 1);
                match names.get(i % names.len().max(1)) {
                    Some(n) => n.clone(),
                    None => return,
                }
            }
        };
        self.show_layout(&next, window, cx);
        self.write_person(|p| p.layout = next, window, cx);
    }

    fn show_layout(&mut self, next: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.save();
        self.float_drag = None;
        self.pane_drag = None;
        self.float_anims.clear();
        self.float_reveal.clear();
        self.float_hover.clear();
        let other = next != self.layout_name;
        if other {
            self.close_windows(window, cx);
            self.drop_layout_copies(window, cx);
        }
        self.load_layout(next);
        self.apply_look(window, cx);
        // Whatever the new layout shows takes the keyboard.
        self.focused_pane = None;
        self.agent_focused = None;
        self.sync(window, cx);
        if other {
            self.open_kept_windows(window, cx);
        }
    }

    fn check_layout_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(text) = std::fs::read_to_string(layout_path(&self.layout_name)) else { return };
        if text == self.written_layout {
            return;
        }
        match serde_json::from_str::<Node>(&text) {
            Ok(mut n) => {
                self.written_layout = text;
                let was_broken = !self.layout_file_ok;
                self.layout_file_ok = true;
                self.keep_ids(&mut n);
                // What the file now sets on purpose wins over a click on it.
                // Coming back from a broken file, the clicks are the saved ones
                // (what showed meanwhile was only the shipped stand-in).
                let state = if was_broken {
                    let mut s = read_state(&self.layout_name);
                    s.forget_since_saved(&n);
                    s
                } else {
                    let mut s = layout_sync::State::between(&self.file_chrome, &self.chrome);
                    s.theme = self.picked_theme.clone();
                    s.forget_edited(&self.file_chrome, &n);
                    s
                };
                self.file_chrome = n.clone();
                self.chrome = n;
                self.picked_theme = state.theme.clone();
                state.apply(&mut self.chrome);
                self.write_state(&state);
                let _ = std::fs::remove_file(file("layout.error"));
                self.apply_look(window, cx);
                self.sync(window, cx);
            }
            Err(e) => {
                self.written_layout = text;
                self.layout_file_ok = false;
                self.report_layout(&e.to_string());
            }
        }
    }

    /// Live folders used for unnamed spaces; not restart state.
    fn note_pane_folders(&mut self) {
        let panes: Vec<(String, String)> =
            self.model.tabs().flat_map(|c| c.root.terminals()).filter_map(|n| Some((n.id.clone(), n.terminal()?.to_owned()))).collect();
        self.model.pane_folders.retain(|p, _| panes.iter().any(|(id, _)| id == p));
        for (pane, addr) in panes {
            if let Some(cwd) = self.cwds.get(&addr) {
                self.model.pane_folders.insert(pane, cwd.clone());
            }
        }
    }

    /// Writes the clicks to the layout's state file and, only when something
    /// else changed (a mod docked, `layout.set`), the layout file.
    fn save(&mut self) {
        // Quitting (also the OS ending the session): programs may end in any
        // order now. Their panes aren't closing; the next start brings them back.
        if QUITTING.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        self.note_pane_folders();
        let mut state = layout_sync::State::between(&self.file_chrome, &self.chrome);
        state.theme = self.picked_theme.clone();
        if self.layout_file_ok {
            self.write_state(&state);
        }
        let edited = layout_sync::without_clicks(&self.file_chrome, &self.chrome);
        if edited != self.file_chrome && self.layout_file_ok && !shipped_layouts().contains(&self.layout_name.as_str()) {
            let path = layout_path(&self.layout_name);
            // Someone (an agent) changed the file since we read it: theirs
            // wins; the watcher loads it next.
            let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
            if !self.written_layout.is_empty() && on_disk != self.written_layout {
                tracing::info!("layouts/{}.json changed meanwhile: not overwritten", self.layout_name);
            } else {
                let layout = layout_sync::text_of(&edited);
                if write_atomic(&path, &layout) {
                    self.written_layout = layout;
                    self.file_chrome = edited;
                }
            }
        }
        self.save_view();
    }

    fn save_view(&mut self) {
        let mut view = crate::mirror::View::capture(&self.model);
        if let Some(saved) = &self.initial_view {
            view.preserve_unloaded(saved, |machine| self.documents.get(machine.unwrap_or("")).is_some_and(|s| s.document.is_some()));
        }
        let view = serde_json::to_string_pretty(&view).unwrap_or_default() + "\n";
        if self.documents.values().any(|s| s.document.is_some()) && view != self.written_view && write_atomic(&file("view.json"), &view) {
            self.written_view = view;
        }
    }

    /// What installing layouts kept of the person's own, as toasts.
    fn show_layout_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for note in mods::take_sync_notes() {
            let (title, body) = match note {
                mods::SyncNote::Edited(clone) => (format!("Your edits are in {clone}"), "Canopy's own layouts and mods can't be changed: clone one to make it yours.".to_owned()),
                mods::SyncNote::Native(name) => (format!("Canopy draws the {name} pane itself now"), format!("Your edited mods/{name} folder is kept but no longer loaded.")),
            };
            let n = json!({ "title": title, "body": body, "level": "info", "timeout": 12000 });
            self.open_overlay(mods::new_overlay_id(), json!({ "kind": "toast", "notification": n }), window, cx);
        }
    }

    /// Writes the clicks, with the file they were made on (so a later change
    /// to the file can win over them).
    fn write_state(&mut self, state: &layout_sync::State) {
        let mut state = state.clone();
        if !state.is_empty() {
            state.file = serde_json::to_value(&self.file_chrome).ok();
        }
        let text = state_text(&state);
        if text == self.written_state {
            return;
        }
        let path = state_path(&self.layout_name);
        let ok = if state.is_empty() {
            std::fs::remove_file(&path).is_ok() || !path.exists()
        } else {
            let _ = std::fs::create_dir_all(file("layouts/.state"));
            write_atomic(&path, &text)
        };
        if ok {
            self.written_state = text;
        }
    }

    /// Gives nodes without an id one and writes it into the file, so clicks
    /// on them (keyed by id) still find them next time.
    fn keep_ids(&mut self, n: &mut Node) {
        let before = n.clone();
        // Never one the tree (or yesterday's generated ids in it) already has.
        let taken: std::collections::HashSet<String> = n.walk().iter().map(|x| x.id.clone()).collect();
        let mut i = 0;
        n.fill_ids(&mut || loop {
            i += 1;
            let id = format!("node-{i}");
            if !taken.contains(&id) {
                break id;
            }
        });
        if *n != before {
            let text = layout_sync::text_of(n);
            if write_atomic(&layout_path(&self.layout_name), &text) {
                self.written_layout = text;
            }
        }
    }

    // ---- making the screen match the model ---------------------------------

    /// Visible slots: terminal blocks (id → address) and mod slots (key → instance).
    fn visible(&self) -> (Vec<(String, String)>, Vec<(String, Instance)>) {
        let mut terms = Vec::new();
        if self.has_canvas() {
            let born = self.born.borrow();
            let selected = self.canvas_state.selected.last();
            for card in self.canvas_state.doc.panes.iter().filter(|c| c.terminal().is_some() && !self.canvas_state.popped.contains_key(&c.id)
                && (self.live.contains_key(&c.id) || (selected == Some(&c.id) && born.contains_key(&c.id))))
            {
                terms.push((canvas_view::cell_slot(&card.id), card.id.clone()));
            }
        }
        let mut mods = self.panel_mods();
        let visit = |n: &Node, terms: &mut Vec<(String, String)>, mods: &mut Vec<(String, Instance)>| match n.content() {
            Some(Content::Terminal { terminal }) => terms.push((n.id.clone(), terminal.clone())),
            Some(Content::Mod { name, props }) => mods.push((n.id.clone(), Instance { name: name.clone(), props: props.clone() })),
            _ => {}
        };
        let stacks = |root: &Node, mods: &mut Vec<(String, Instance)>| {
            for n in visible_nodes(root) {
                if let Kind::Stack { header: Some(h), .. } = &n.kind
                    && let HeaderContent::Mod { name, props } = &h.content
                {
                    mods.push((format!("{}#header", n.id), Instance { name: name.clone(), props: props.clone() }));
                }
            }
        };
        for n in self.chrome.visible_blocks() {
            visit(n, &mut terms, &mut mods);
            // An agent block with an agent outside every tab gets its own view.
            if matches!(n.content(), Some(Content::Agent { .. }))
                && let Some(addr) = self.shown_agent()
                && self.model.pane_of(&addr).is_none()
            {
                terms.push((n.id.clone(), addr));
            }
        }
        stacks(&self.chrome, &mut mods);
        for n in visible_nodes(&self.chrome) {
            for f in n.floating.iter().filter(|f| !f.hidden) {
                match &f.content {
                    Content::Mod { name, props } => mods.push(float_mod(&f.id, name, props)),
                    Content::Terminal { terminal } => terms.push((floats::slot(&f.id), terminal.clone())),
                    _ => {}
                }
            }
        }
        if self.shows_tab()
            && let Some(c) = self.model.active_tab()
        {
            let header = self.pane_frame().and_then(|f| f.header.as_ref()).and_then(|h| match &h.content {
                HeaderContent::Mod { name, props } => Some((name.clone(), props.clone())),
                HeaderContent::Builtin(_) => None,
            });
            for n in c.shown().visible_blocks() {
                if let Some((name, props)) = &header
                    && n.is_pane()
                {
                    mods.push(pane_header_mod(n, name, props));
                }
                visit(n, &mut terms, &mut mods);
                if let Some(a) = self.swapped.get(&n.id) {
                    terms.push((format!("{}{SWAP}", n.id), a.clone()));
                }
            }
        }
        for o in &self.overlays {
            if let Some(c) = self.copies.get(&o.slot) {
                mods.push((o.slot.clone(), c.inst.clone()));
            }
            if let Some(l) = &o.layout {
                for n in l.visible_blocks() {
                    visit(n, &mut terms, &mut mods);
                }
            }
        }
        (terms, mods)
    }

    /// Mod slots whose copy may stay alive: every one in the layout (hidden
    /// nodes, inactive stack children, hidden floats), every pane mod of every
    /// tab (zoomed or not shown), and the overlays.
    fn owned_mods(&self) -> HashMap<String, Instance> {
        let mut out: HashMap<String, Instance> = self.panel_mods().into_iter().collect();
        out.extend(self.draft_mods());
        let inst = |name: &String, props: &Value| Instance { name: name.clone(), props: props.clone() };
        for n in self.chrome.walk() {
            if let Some(Content::Mod { name, props }) = n.content() {
                out.insert(n.id.clone(), inst(name, props));
            }
            if let Kind::Stack { header: Some(h), .. } = &n.kind
                && let HeaderContent::Mod { name, props } = &h.content
            {
                out.insert(format!("{}#header", n.id), inst(name, props));
            }
            for f in &n.floating {
                if let Content::Mod { name, props } = &f.content {
                    let (slot, i) = float_mod(&f.id, name, props);
                    out.insert(slot, i);
                }
            }
        }
        // The layout's pane header, shown or not (`pane_frame` says what's drawn now).
        let header = self
            .chrome
            .walk()
            .into_iter()
            .find_map(|n| match n.content() {
                Some(Content::Context { pane: Some(f), .. }) => f.header.as_ref(),
                _ => None,
            })
            .and_then(|h| match &h.content {
                HeaderContent::Mod { name, props } => Some((name.clone(), props.clone())),
                HeaderContent::Builtin(_) => None,
            });
        for c in self.model.tabs() {
            for n in c.root.walk() {
                if let Some(Content::Mod { name, props }) = n.content() {
                    out.insert(n.id.clone(), inst(name, props));
                }
                if let Some((name, props)) = &header
                    && n.is_pane()
                {
                    let (slot, i) = pane_header_mod(n, name, props);
                    out.insert(slot, i);
                }
            }
        }
        for o in &self.overlays {
            if let Some(c) = self.copies.get(&o.slot) {
                out.insert(o.slot.clone(), c.inst.clone());
            }
            if let Some(l) = &o.layout {
                for n in l.visible_blocks() {
                    if let Some(Content::Mod { name, props }) = n.content() {
                        out.insert(n.id.clone(), inst(name, props));
                    }
                }
            }
        }
        out
    }

    /// Another layout: its mods start fresh. Pane mods (they belong to their
    /// tab) and overlays stay.
    fn drop_layout_copies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let gone: Vec<_> = self.copies.keys().filter(|s| {
            self.model.tab_of(s).is_none() && !self.overlays.iter().any(|o| o.slot == **s || o.layout.as_ref().is_some_and(|l| l.find(s).is_some()))
        }).cloned().collect();
        for slot in gone {
            self.remove_copy(&slot, window, cx);
        }
    }

    fn remove_copy(&mut self, slot: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(copy) = self.copies.remove(slot)
            && let (Some(runtime), Some(root)) = (&self.runtime, copy.root)
        {
            runtime.close(&root, std::time::Instant::now() + Duration::from_millis(250), window, cx).detach();
        }
    }

    pub(crate) fn close_mods_now(&self, deadline: std::time::Instant, window: &mut Window, cx: &mut Context<Self>) {
        let Some(runtime) = &self.runtime else { return };
        mods::final_cleanup(self.core.clone(), deadline, || {
            for root in self.copies.values().filter_map(|copy| copy.root.as_ref()) {
                runtime.close_now(root, deadline, window, cx);
            }
        });
    }

    fn shows_tab(&self) -> bool {
        self.chrome.visible_blocks().iter().any(|n| matches!(n.content(), Some(Content::Context { .. })))
    }

    fn agent_block(&self) -> Option<String> {
        self.chrome.visible_blocks().iter().find(|n| matches!(n.content(), Some(Content::Agent { .. }))).map(|n| n.id.clone())
    }

    fn shows_agent(&self) -> bool {
        self.agent_block().is_some()
    }

    /// The mod listing agents chooses navigation order; model order is the fallback.
    fn agent_order(&self) -> Vec<String> {
        let m = &self.model;
        mods::agent_order(m.all_addresses().into_iter().filter(|a| m.status(a).is_some()).collect())
    }

    /// The agent an agent block shows: the chosen one while it lives, else the
    /// focused pane if it's an agent, else the first agent.
    fn shown_agent(&self) -> Option<String> {
        let focused = self.model.focused_pane().and_then(|p| self.model.address_of(&p));
        self.agent
            .clone()
            .filter(|a| self.live.contains_key(a))
            .or_else(|| focused.filter(|a| self.model.status(a).is_some()))
            .or_else(|| self.agent_order().into_iter().next())
    }

    /// The terminal view showing `addr` in an agent block: its pane's, or the block's own.
    fn agent_view(&self, block: &str, addr: &str) -> Option<&Term> {
        self.model.pane_of(addr).and_then(|p| self.terms.get(&p)).or_else(|| self.terms.get(block).filter(|t| t.address == addr))
    }

    /// The terminal view of a tab's pane: its own, or the canvas cell's when that is the one
    /// attached (`sync` never attaches a terminal twice).
    fn tab_term(&self, pane: &str) -> Option<&Term> {
        self.terms.get(pane).or_else(|| self.terms.get(&canvas_view::cell_slot(&self.model.address_of(pane)?)))
    }

    /// What's on screen now, for done-vs-seen.
    fn visible_addresses(&self) -> Vec<String> {
        let (terms, _) = self.visible();
        // A swapped-in terminal is drawn instead of its pane's own.
        let covered: HashSet<&str> = terms.iter().filter_map(|(slot, _)| slot.strip_suffix(SWAP)).collect();
        let mut out: Vec<String> = terms.iter().filter(|(slot, _)| !covered.contains(slot.as_str())).map(|(_, a)| a.clone()).collect();
        if self.shows_agent() {
            out.extend(self.shown_agent());
        }
        out
    }

    /// Makes `addr` the shown agent; a pane showing it also becomes the focused pane.
    fn focus_agent(&mut self, addr: &str) {
        if let Some(p) = self.model.pane_of(addr) {
            self.model.focus_pane(&p);
        }
        self.focused_pane = None;
        self.agent = Some(addr.to_owned());
    }

    /// On the canvas: goes to the agent's space, brings its pane into view and
    /// enters it, so the next keystroke goes to that agent.
    fn enter_canvas_agent(&mut self, addr: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(space) = self.canvas_state.doc.panes.iter().find(|c| c.id == addr).map(|c| c.space.clone()) else { return };
        self.go_room(space, window, cx);
        self.canvas_state.selected = vec![addr.clone()];
        self.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
        // After entering: the expanded cell is what must be on screen.
        self.reveal_pane(&addr, window, cx);
    }

    /// The parent chain's top: the agent a sub-agent belongs to in the agent order.
    fn root_agent(&self, addr: &str) -> String {
        let mut cur = addr.to_owned();
        for _ in 0..32 {
            let parent = self.live.get(&cur).and_then(|r| r.get("parent")).and_then(Value::as_str);
            match parent {
                Some(p) if self.live.contains_key(p) => cur = p.to_owned(),
                _ => break,
            }
        }
        cur
    }

    /// Creates what's visible, drops what isn't, publishes state, saves, focuses.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_active_dock();
        self.chat_follow_space(window, cx);
        // The picker finds open file tabs by this; set_shared is a no-op when unchanged.
        let doc = &self.canvas_state.doc;
        let files: Vec<_> = doc.panel.tabs.iter().filter_map(|tab| {
            tab.file().or_else(|| {
                let id = tab.pane()?;
                let pane = doc.panes.iter().find(|pane| pane.id == *id)?;
                match &pane.kind {
                    crate::canvas::Kind::Browser { source, .. } => source.as_ref(),
                    _ => None,
                }
            })
        }).collect();
        mods::set_shared("canvas.files".into(), json!(files));
        self.sync_canvas(window,cx);
        self.model.order_spaces();
        let (model, live) = (&self.model, &self.live);
        self.swapped.retain(|p, a| model.address_of(p).is_some() && live.contains_key(a));
        let (mut terms, mods_visible) = self.visible();
        let covered: HashSet<&str> = terms.iter().filter_map(|(slot, _)| slot.strip_suffix(SWAP)).collect();
        let mut displayed: HashSet<String> = terms.iter().filter(|(slot, _)| !covered.contains(slot.as_str())).map(|(slot, _)| slot.clone()).collect();
        // Agent blocks reuse their agent's pane view even when its tab isn't shown.
        if self.shows_agent()
            && let Some(addr) = self.shown_agent()
            && let Some(pane) = self.model.pane_of(&addr)
        {
            displayed.insert(pane);
        }
        for (id, t) in &self.terms {
            if !displayed.contains(id) {
                t.view.update(cx, |v, _| v.blur());
            }
        }
        // Every tab's terminals stay attached (only visible ones are drawn): tab
        // switches are instant and kitty images survive, which a repaint can't bring back.
        // One on the canvas already is, through its cell: a second view would hold its screen
        // and history twice and take its output twice. An agent block draws a view of its own, and
        // which agent it shows can change without a `sync`, so beside one every pane keeps its view.
        let shared = !self.shows_agent();
        for c in self.model.tabs() {
            for n in c.root.terminals() {
                if let Some(a) = n.terminal()
                    && !terms.iter().any(|(id, _)| *id == n.id || (shared && *id == canvas_view::cell_slot(a)))
                {
                    terms.push((n.id.clone(), a.to_owned()));
                }
            }
        }
        let want_terms: HashSet<String> = terms.iter().map(|(id, _)| id.clone()).collect();
        for (id, address) in terms {
            if self.terms.get(&id).is_some_and(|t| t.address == address) {
                continue;
            }
            let rec = self.live.get(&address);
            let dim = |k: &str, d: u64| rec.and_then(|r| r.get(k)).and_then(Value::as_u64).unwrap_or(d) as u16;
            let size_hint = (dim("cols", 120), dim("rows", 40));
            // Between the canvas and a tab the view moves, with its images, search and text zoom.
            let moved = self.terms.iter().find(|(slot, t)| t.address == address && !want_terms.contains(*slot)).map(|(slot, _)| slot.clone());
            let view = match moved.and_then(|slot| self.terms.remove(&slot)) {
                Some(t) => {
                    t.view.update(cx, |v, cx| v.leave_canvas(cx));
                    t.view
                }
                None => cx.new(|cx| TerminalView::attach(self.core.clone(), address.clone(), size_hint, cx)),
            };
            let sub = self.setup_term(&view, &id, &address, window, cx);
            let focus = view.read(cx).focus_handle().clone();
            self.terms.insert(id, Term { view, address, focus, _sub: sub });
        }
        // A terminal opened while tiled (Cmd+D) reads at the tiles' size from its first frame.
        if self.canvas_state.locked() || !self.canvas_state.doc.grids.is_empty() { self.sync_tile_text(cx); }
        let gone: Vec<String> = self.terms.keys().filter(|id| !want_terms.contains(*id)).cloned().collect();
        for id in gone {
            if let Some(t) = self.terms.remove(&id) {
                t.view.read(cx).detach();
            }
        }

        // A mod copy lives while its slot is in the layout, hidden or not (an
        // inactive stack child, a hidden column, a pane in another tab), so it
        // keeps its place; only shown slots start a copy. Gone or changed: dropped.
        let owned = self.owned_mods();
        let gone: Vec<_> = self.copies.iter().filter(|(slot, copy)| owned.get(*slot).is_none_or(|inst| *inst != copy.inst)).map(|(slot, _)| slot.clone()).collect();
        for slot in gone {
            self.remove_copy(&slot, window, cx);
        }
        let want: HashMap<String, Instance> = mods_visible.into_iter().collect();
        for (slot, inst) in want {
            if !self.copies.contains_key(&slot) {
                let copy = self.load(inst, window, cx);
                if slot.starts_with("float:")
                    && let Some(root) = &copy.root
                {
                    root.update(cx, |r, cx| r.set_fit_content(true, cx));
                }
                self.copies.insert(slot, copy);
            }
        }
        self.publish_shown_copies();
        if let Some(copy) = self.copies.get("canvas-tree") {
            mods::send_command_to(copy.id, &json!({"name":"selected","args":{"path":self.canvas_state.file_path()}}).to_string());
        }

        // Keyboard to the focused pane when it changes (never steal it from an open dialog).
        let model_pane = self.model.focused_pane();
        let block = terminal_block(&self.chrome, self.focused_pane.as_deref());
        let focused = if block.is_some() && model_pane == self.synced_model_pane {
            self.focused_pane.clone()
        } else {
            model_pane.clone()
        };
        let pane_changed = focused != self.focused_pane;
        // A pane focused some other way, or the block leaving, ends it.
        if (pane_changed && self.focused_block != focused) || self.focused_block.as_ref().is_some_and(|b| !self.mod_block_shown(b)) {
            self.focused_block = None;
        }
        // Mod blocks too, so `pane.go` goes back to a mod it came from.
        self.pane_history.retain(|id| {
            self.copies.contains_key(id) || self.model.spaces.iter().any(|s| s.tabs.iter().any(|t| t.root.find(id).is_some()))
        });
        if let Some(id) = self.focused_block.as_ref().or(model_pane.as_ref()) {
            remember_pane(&mut self.pane_history, id);
        }
        self.synced_model_pane = model_pane;
        self.focused_pane = focused.clone();
        let no_dialog = !self.overlays.iter().any(|o| o.kind.modal_keys());
        // The tab shown again (`layout.select` back from another stack child): its
        // focused pane gets the keyboard, which went to the window while it was hidden.
        let tab_shown = self.shows_tab();
        let revealed = tab_shown && !self.tab_shown;
        self.tab_shown = tab_shown;
        // On the canvas only from nobody or another terminal: a text field (the chat, a browser
        // address, a rename) keeps the keyboard, whatever an agent opens, and releasing Cmd after a
        // paste does not pull it out mid-edit.
        let free = window.focused(cx).is_none_or(|f| self.terms.values().any(|term| term.focus == f));
        if self.has_canvas() && !self.canvas_state.mode && let Some(t) = self.focused_cell() {
            if no_dialog && free { t.focus.focus(window, cx); }
        } else if terminal_block(&self.chrome, focused.as_deref()).is_some() {
            if pane_changed && no_dialog && let Some(f) = focused.as_deref().and_then(|p| self.pane_focus(p, cx)) {
                f.focus(window, cx);
            }
        } else if let Some(block) = self.agent_block() {
            let shown = self.shown_agent();
            if shown != self.agent_focused || pane_changed {
                self.agent_focused = shown.clone();
                if no_dialog && let Some(t) = shown.and_then(|a| self.agent_view(&block, &a)) {
                    t.focus.focus(window, cx);
                }
            }
        } else if pane_changed {
            // Outside an agent view, the agent shown later follows the focused pane.
            self.agent = None;
            // A mod pane takes the keyboard on a click; until then the window holds
            // it, so another tab's terminal can't keep it (and pull its tab back).
            if no_dialog && (free || !self.has_canvas()) {
                focused.and_then(|p| self.pane_focus(&p, cx)).unwrap_or_else(|| self.focus.clone()).focus(window, cx);
            }
        } else if revealed {
            self.refocus_pane(window, cx);
        }
        if self.window_active {
            let visible = self.visible_addresses();
            self.model.mark_seen(&visible);
        }
        self.share_seen(cx);
        self.publish(cx);
        self.save();
        cx.notify();
    }

    /// Shares what the person looks at as `herdr.seen` (docs/site/content/files-and-folders.md): an
    /// agent on screen in the active window, once per turn while it stays
    /// there, so a phone marking it unread isn't undone by a screen nobody
    /// watches. Only ever raises it. True when a status changed.
    fn share_seen(&mut self, cx: &mut Context<Self>) -> bool {
        let looking: HashSet<String> = if self.window_active { self.visible_addresses().into_iter().collect() } else { HashSet::new() };
        self.looked.retain(|a, _| looking.contains(a));
        let mut changed = false;
        for addr in looking {
            let Some(a) = self.model.agents.get(&addr) else { continue };
            let turn = a.turn;
            if a.word.is_none() || !self.live.contains_key(&addr) || self.looked.get(&addr) == Some(&turn) {
                continue;
            }
            self.looked.insert(addr.clone(), turn);
            if a.seen_turn.is_some_and(|s| s >= turn) {
                continue;
            }
            // Shown as seen now, not after the core's round trip.
            changed |= self.model.set_turn(&addr, turn, Some(turn));
            self.written_seen.insert(addr.clone(), turn);
            let core = self.core.clone();
            cx.spawn(async move |this, cx| {
                let params = json!({ "terminal": addr, "labels": { "herdr.seen": turn.to_string() } });
                let Err(e) = cx.background_executor().spawn(async move { core.call("terminal.label", params) }).await else { return };
                tracing::warn!("seen label for {addr}: {e:#}");
                let _ = this.update(cx, |this, _| {
                    if this.written_seen.get(&addr) == Some(&turn) {
                        this.written_seen.remove(&addr);
                        this.looked.remove(&addr);
                    }
                });
            })
            .detach();
        }
        changed
    }

    /// The keyboard never ends up nowhere. When what had it leaves the screen (a
    /// mod hidden but kept alive, a closed pane, a hidden mod focusing itself on a
    /// reload), it goes to the top dialog, else the shown agent or focused pane,
    /// else the window, where the app's keys work.
    fn restore_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.overlays.iter().rev().find(|o| o.kind.modal_keys()).map(|o| o.focus.clone());
        // A mod block holding the keyboard gets it back (a popup over it closed).
        if dialog.is_none() && self.focused_block.as_ref().is_some_and(|b| self.mod_block_shown(b)) {
            self.focus.focus(window, cx);
            return self.hand_keyboard();
        }
        let shown = if self.has_canvas() {
            #[cfg(target_os = "macos")]
            let annotation = self.annotation_focus(cx);
            #[cfg(not(target_os = "macos"))]
            let annotation = None;
            annotation.or_else(|| self.focused_cell().filter(|_| !self.canvas_state.mode).map(|t| t.focus.clone()))
        } else if terminal_block(&self.chrome, self.focused_pane.as_deref()).is_some() {
            self.focused_pane.as_deref().and_then(|p| self.pane_focus(p, cx))
        } else if let Some(block) = self.agent_block() {
            self.shown_agent().and_then(|a| self.agent_view(&block, &a)).map(|t| t.focus.clone())
        } else if self.shows_tab() {
            self.model.focused_pane().and_then(|p| self.pane_focus(&p, cx))
        } else {
            None
        };
        dialog.or(shown).unwrap_or_else(|| self.focus.clone()).focus(window, cx);
    }

    /// The terminal view a pane shows: the swapped-in one, else its own.
    fn pane_term(&self, pane: &str) -> Option<&Term> {
        self.swapped.get(pane).and_then(|_| self.terms.get(&format!("{pane}{SWAP}"))).or_else(|| self.tab_term(pane))
    }

    /// Key path for `terminal.copy`. Copies and clears when there is a selection.
    /// Returns whether it copied. False means the key should reach the program.
    fn copy_key(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if self.copy_pdf_selection(window, cx) { return true; }
        let Some(t) = self.focused_terminal(window, cx) else { return true };
        t.view.update(cx, |v, cx| {
            if !v.copy(cx) {
                return false;
            }
            v.clear_selection(cx);
            true
        })
    }

    /// Peeks, floats and swapped-in views own keyboard focus without changing the model pane.
    fn focused_terminal(&self, window: &Window, cx: &App) -> Option<&Term> {
        self.terms.values().find(|t| t.view.read(cx).owns_keyboard_focus(window, cx))
            .or_else(|| self.focused_pane.as_deref().and_then(|p| self.pane_term(p)))
            .or_else(|| self.model.focused_pane().and_then(|p| self.pane_term(&p)))
    }

    fn shown_terminal_view(&self, address: &str, window: &Window, cx: &App) -> Result<Entity<TerminalView>, String> {
        if !self.live.contains_key(address) {
            return Err(format!("no running terminal {address:?}"));
        }

        let own_pane = self.model.pane_of(address);
        // The view the person sees wins over a hidden one, such as a peek over its own tab's pane.
        let best = self.terms.iter().filter(|(_, t)| t.address == address).max_by_key(|(pane, t)| {
            let view = t.view.read(cx);
            (view.owns_keyboard_focus(window, cx), view.on_screen_this_frame(), own_pane.as_deref() == Some(pane.as_str()))
        });
        best.map(|(_, t)| t.view.clone()).ok_or_else(|| format!("terminal {address:?} is running but not shown in this window, so it has no view"))
    }

    fn scroll_terminal(&self, args: &Value, window: &Window, cx: &mut Context<Self>) -> Result<(), String> {
        let target = scroll_target(args)?;

        let view = match Self::owned(args, "terminal") {
            Some(address) => self.shown_terminal_view(&address, window, cx)?,
            None => self.focused_terminal(window, cx).map(|t| t.view.clone()).ok_or("no focused terminal to scroll")?,
        };

        view.update(cx, |view, cx| view.scroll_history(target, cx));
        Ok(())
    }

    /// Gives the focused pane the keyboard, unless something other than the
    /// window holds it: a dialog, a mod block, an input.
    fn refocus_pane(&self, window: &mut Window, cx: &mut App) {
        let dialog = self.overlays.iter().any(|o| o.kind.modal_keys());
        let window_holds_keys = window.focused(cx).is_none() || self.focus.is_focused(window);
        if dialog || self.focused_block.is_some() || !window_holds_keys {
            return;
        }
        if let Some(f) = self.focused_pane.as_ref().and_then(|p| self.pane_focus(p, cx)) {
            f.focus(window, cx);
        }
    }

    /// Where a pane takes the keyboard. One drawn as a canvas cell takes it only once entered:
    /// until then the canvas has it, and its keys must not reach the terminal's program.
    fn pane_focus(&self, pane: &str, cx: &App) -> Option<FocusHandle> {
        let term = self.pane_term(pane)?;
        let is = |other: Option<&Term>| other.is_some_and(|t| t.view == term.view);
        let cell = is(self.terms.get(&canvas_view::cell_slot(&term.address)));
        if cell && (self.canvas_state.mode || !is(self.focused_cell())) { return None; }
        Some(term.view.read(cx).focus_target(cx))
    }

    fn load(&self, inst: Instance, window: &mut Window, cx: &mut Context<Self>) -> Copy {
        let mut copy = Copy { inst, id: 0, root: None, _watch: None, error: None, changes: None };
        // The app draws the chat and the Changes pane itself (`render_slot`).
        if copy.inst.name == "chat" { return copy; }
        if copy.inst.name == "changes" {
            copy.changes = Some(self.new_changes_view(copy.inst.props.clone(), cx));
            return copy;
        }
        let (Some(runtime), Some(folder)) = (&self.runtime, self.folders.get(&copy.inst.name)) else {
            copy.error = Some(format!("no mod folder ~/.config/canopy/mods/{}", copy.inst.name));
            return copy;
        };
        copy.id = mods::prepare_load(&copy.inst);
        match runtime.try_load(&folder.dir, window, cx) {
            Ok(root) => {
                if self.file_events.is_none() {
                    copy._watch = runtime.watch(&root, window, cx).map_err(|e| tracing::warn!("{}: no hot reload: {e:#}", copy.inst.name)).ok();
                }
                copy.root = Some(root);
            }
            Err(e) => {
                tracing::warn!("mod {} failed to load: {e:#}", copy.inst.name);
                copy.error = Some(format!("{e:#}"));
            }
        }
        copy
    }

    fn refresh_mods(&self, cx: &mut Context<Self>) {
        self.refresh_mods_matching(|_| true, cx);
    }

    fn refresh_snapshot_mods(&self, cx: &mut Context<Self>) {
        self.refresh_mods_matching(mods::snapshot_changed, cx);
    }

    fn refresh_mods_matching(&self, changed: impl Fn(u64) -> bool, cx: &mut Context<Self>) {
        if let Some(runtime) = &self.runtime {
            for c in self.copies.values() {
                if let Some(root) = &c.root
                    && changed(c.id)
                {
                    let _ = runtime.refresh(root, cx);
                }
            }
        }
    }

    /// How a terminal shows (`program` for mods): its agent, else what it runs.
    fn program(&self, addr: &str) -> Value {
        let rec = self.live.get(addr).and_then(Value::as_object);
        program_of(rec.and_then(|r| r.get("report")).unwrap_or(&Value::Null), rec.and_then(running_argv))
    }

    /// Tells mods what changed (they re-render only if something did).
    fn publish(&mut self, cx: &mut Context<Self>) {
        self.wake();
        let m = &self.model;
        let doc = &self.canvas_state.doc;
        let home = home();
        let active = if self.has_canvas() { self.canvas_state.active_dock_space() } else { m.active.as_deref() };
        let spaces: Vec<Value> = m
            .spaces
            .iter()
            .enumerate()
            .map(|(i, p)| {
                // The branch of the terminal the space shows first.
                let first = p.active_tab().and_then(|c| c.focused_pane()).and_then(|pane| m.address_of(&pane));
                let branch = first.and_then(|a| m.folder_info.get(&a)).and_then(|f| f.branch.clone());
                let mut space = model::space_json(m, p, i, branch.as_deref(), &home, active == Some(p.id.as_str()));
                space["color"] = json!(doc.space_color(&p.id));
                space
            })
            .collect();
        // A window's terminal with the keyboard first, then a layout terminal block.
        let block = overlay_terminal_block(&self.overlays, self.window_terminal.as_deref())
            .or_else(|| terminal_block(&self.chrome, self.focused_pane.as_deref()));
        let focused_pane = if block.is_some() { None } else { m.focused_pane() };
        let mut agents = Vec::new();
        let mut panes = Vec::new();
        for pr in &m.spaces {
            for (ci, ctx) in pr.tabs.iter().enumerate() {
                for p in ctx.root.panes() {
                    let focused = m.active.as_deref() == Some(pr.id.as_str()) && focused_pane.as_deref() == Some(p.id.as_str());
                    let zoomed = ctx.zoomed.as_deref() == Some(p.id.as_str());
                    // A mod pane: what it shows, no terminal.
                    if let Some(Content::Mod { name, .. }) = p.content() {
                        panes.push(json!({ "pane": p.id, "terminal": null, "mod": name, "tab": ctx.id, "title": name, "focused": focused, "zoomed": zoomed, "movable": self.pane_movable(&p.id), "color": null }));
                        continue;
                    }
                    let Some(addr) = p.terminal() else { continue };
                    let a = m.agents.get(addr);
                    let title = self.tab_term(&p.id).map(|t| t.view.read(cx).title.clone()).or_else(|| {
                        self.live.get(addr).and_then(|r| r.get("title")).and_then(Value::as_str).map(str::to_owned)
                    });
                    panes.push(json!({
                        "pane": p.id, "terminal": addr, "tab": ctx.id, "name": ctx.name, "title": title.clone().unwrap_or_default(),
                        "color": doc.effective_color(addr),
                        "cwd": self.cwds.get(addr), "branch": m.folder_info.get(addr).and_then(|f| f.branch.clone()),
                        "status": m.status(addr), "app": a.and_then(|a| a.app.clone()), "program": self.program(addr),
                        "focused": focused, "zoomed": zoomed, "movable": self.pane_movable(&p.id),
                    }));
                    let Some(status) = m.status(addr) else { continue };
                    agents.push(json!({
                        "address": addr, "pane": p.id, "space": pr.id, "space_name": m.space_name(pr, &home),
                        "tab": ctx.id, "tab_index": ci + 1, "tab_name": Model::tab_name(pr, ctx),
                        "status": status, "app": a.and_then(|a| a.app.clone()), "program": self.program(addr), "title": title.unwrap_or_default(),
                        "seq": a.map(|a| a.seq).unwrap_or(0),
                        "pinned": self.live.get(addr).and_then(|r| r.pointer("/labels/herdr.pinned")).and_then(Value::as_str).is_some_and(|v| !v.is_empty()),
                        "focused": m.active.as_deref() == Some(pr.id.as_str()) && focused_pane.as_deref() == Some(p.id.as_str()),
                    }));
                }
            }
        }
        let focused = m.active_space().and_then(|p| {
            let ctx = p.active_tab()?;
            if let Some(block) = block {
                let address = block.terminal()?;
                return Some(json!({ "space": p.id, "tab": ctx.id, "pane": null, "terminal": address,
                    "shown": null, "agent": self.shown_agent(), "cwd": self.cwds.get(address) }));
            }
            let pane = ctx.focused_pane()?;
            let cwd = (if self.shows_agent() { self.shown_agent() } else { m.address_of(&pane) }).and_then(|a| self.cwds.get(&a).cloned());
            Some(json!({ "space": p.id, "tab": ctx.id, "terminal": m.address_of(&pane), "shown": self.swapped.get(&pane),
                "pane": pane, "agent": self.shown_agent(), "cwd": cwd }))
        });
        let machines = self.documents.iter().map(|(name, slot)| json!({
            "name": (!name.is_empty()).then_some(name), "layout": slot.layout(),
        })).collect();
        let mut changed = mods::publish_machines(Value::Array(machines));
        changed |= mods::publish_spaces(Value::Array(spaces));
        changed |= mods::publish_agents(Value::Array(agents));
        changed |= mods::publish_panes(Value::Array(panes));
        changed |= mods::publish_canvas_panes(serde_json::to_value(&self.canvas_state.doc.panes).unwrap_or_default());
        changed |= mods::publish_focused(focused.unwrap_or(Value::Null));
        changed |= mods::publish_floats(self.float_placements());
        changed |= mods::publish_layout(&self.chrome);
        if changed {
            self.refresh_snapshot_mods(cx);
        }
        self.write_where(cx);
    }

    /// Tells the core where each terminal lives, in words: the `where` label,
    /// `<space> / <tab>`, which hc shows in its picker and `ls`.
    /// Sub-agents get their parent's. The ids (`herdr.space`,
    /// `herdr.tab`) are what the app groups by; only this follows renames
    /// and moves. Written only when it changes.
    fn write_where(&mut self, cx: &mut Context<Self>) {
        let m = &self.model;
        let home = home();
        let mut want: HashMap<String, String> = HashMap::new();
        for p in &m.spaces {
            let name = m.space_name(p, &home);
            for c in &p.tabs {
                for a in model::addresses(&c.root) {
                    want.insert(a, format!("{name} / {}", Model::tab_name(p, c)));
                }
            }
        }
        for addr in self.live.keys() {
            if want.contains_key(addr) {
                continue;
            }
            let mut cur = addr.clone();
            for _ in 0..32 {
                let Some(p) = self.live.get(&cur).and_then(|r| r.get("parent")).and_then(Value::as_str) else { break };
                if let Some(place) = want.get(p).cloned() {
                    want.insert(addr.clone(), place);
                    break;
                }
                cur = p.to_owned();
            }
        }
        self.written_where.retain(|a, _| self.live.contains_key(a));
        for (addr, place) in want {
            if self.written_where.get(&addr) == Some(&place) || !self.live.contains_key(&addr) {
                continue;
            }
            // Off the UI thread (a terminal on a slow machine answers late); a
            // failed write is forgotten so the next publish tries again.
            self.written_where.insert(addr.clone(), place.clone());
            let core = self.core.clone();
            cx.spawn(async move |this, cx| {
                let params = json!({ "terminal": addr, "labels": { "where": place } });
                let Err(e) = cx.background_executor().spawn(async move { core.call("terminal.label", params) }).await else { return };
                tracing::warn!("where label for {addr}: {e:#}");
                let _ = this.update(cx, |this, _| {
                    if this.written_where.get(&addr) == Some(&place) {
                        this.written_where.remove(&addr);
                    }
                });
            })
            .detach();
        }
    }

    fn flush_documents(&mut self, refresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.draining || !self.documents_watching { return; }
        let generation = self.core_generation;
        for (machine, slot) in &mut self.documents {
            slot.dirty |= refresh;
            if !slot.ready() { continue; }
            let doc = crate::mirror::Document::capture(&self.model, (!machine.is_empty()).then_some(machine.as_str()));
            let write = (self.drag.is_none() && slot.available && slot.document.as_ref() != Some(&doc)).then_some(doc);
            if write.is_none() && slot.available && !slot.dirty { continue; }
            let (tx, rx) = std::sync::mpsc::channel();
            slot.pending = Some(rx);
            slot.dirty = false;
            let work = crate::mirror_sync::Work { machine: machine.clone(), version: slot.version, write };
            let core = self.core.clone();
            // Quit can block the foreground before the continuation gets a turn.
            let job = cx.background_executor().spawn(async move {
                let (machine, outcome) = crate::mirror_sync::round(&core, work);
                let _ = tx.send(outcome);
                machine
            });
            cx.spawn_in(window, async move |this, cx| {
                let machine = job.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    if generation != this.core_generation || this.draining { return; }
                    let result = this.documents.get_mut(&machine).and_then(|s| s.pending.take()).and_then(|rx| rx.try_recv().ok());
                    if let Some(result) = result
                        && this.documents_updated(None, vec![(machine, result)], window, cx) { this.sync(window, cx); }
                });
            }).detach();
        }
    }

    /// Opens a notification toast.
    pub(crate) fn toast(&mut self, t: Toast, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(mods::new_overlay_id(), toast_json(&t), window, cx);
    }

    fn layout_notice(&mut self, title: &str, body: &str, window: &mut Window, cx: &mut Context<Self>) {
        let spec = json!({"kind":"toast", "notification":{"title":title,"body":body,"level":"info"}});
        self.open_overlay(mods::new_overlay_id(), spec, window, cx);
    }

    /// Finish the accepted edit and any newer projection before the window goes.
    pub fn drain_documents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas_state.flush();
        if self.draining { return; }
        self.save();
        self.draining = true;
        QUITTING.store(true, std::sync::atomic::Ordering::SeqCst);
        while let Some(address) = self.pending_terminals.keys().next().cloned() {
            let pending = self.pending_terminals.remove(&address).unwrap();
            let timeout = Duration::from_secs(if address.contains('/') { 2 } else { 10 });
            let result = pending.reply.recv_timeout(timeout).unwrap_or_else(|e| Err(format!("terminal change did not finish before quit: {e}")));
            self.apply_terminal_change(address, pending.change, result, window, cx);
        }
        let machines = self.documents.keys().cloned().collect::<Vec<_>>();
        for machine in machines {
            let timeout = Duration::from_secs(if machine.is_empty() { 10 } else { 2 });
            let deadline = Instant::now() + timeout;
            let pending = self.documents.get_mut(&machine).and_then(|s| s.pending.take());
            if let Some(pending) = pending {
                match pending.recv_timeout(timeout) {
                    Ok(result) => { self.documents_updated(None, vec![(machine.clone(), result)], window, cx); }
                    Err(e) => {
                        tracing::error!("layout on {machine:?} could not finish saving before quit: {e}");
                        continue;
                    }
                }
            }
            let slot = &self.documents[&machine];
            let doc = crate::mirror::Document::capture(&self.model, (!machine.is_empty()).then_some(machine.as_str()));
            if slot.document.as_ref() == Some(&doc) { continue; }
            if !slot.available {
                tracing::error!("layout on {machine:?} could not save before quit: {}", slot.error.as_deref().unwrap_or("machine unavailable"));
                continue;
            }
            let work = crate::mirror_sync::Work { machine: machine.clone(), version: slot.version, write: Some(doc) };
            let result = crate::mirror_sync::round_timeout(&self.core, work, deadline.saturating_duration_since(Instant::now()));
            self.documents_updated(None, vec![result], window, cx);
        }
        self.save_view();
        self.release_pdfs(window, cx);
    }

    fn documents_updated(&mut self, machines: Option<Value>, results: Vec<(String, crate::mirror_sync::Outcome)>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        use crate::mirror_sync::Outcome;
        let mut changed = false;
        // The listing every 500 ms brings the machines alone: redraw only when
        // one's state moved, or the whole window draws twice a second for nothing.
        let shown = |d: &std::collections::BTreeMap<String, crate::mirror_sync::Slot>| {
            d.iter().map(|(m, s)| (m.clone(), s.connected, s.available, s.blocked, s.error.clone(), s.layout())).collect::<Vec<_>>()
        };
        let (listing, was) = (results.is_empty(), shown(&self.documents));
        for (machine, result) in results {
            let Some(slot) = self.documents.get_mut(&machine) else { continue };
            let first = slot.document.is_none();
            slot.read_attempted = true;
            let (document, version, replace, conflict) = match result {
                Outcome::Read(d, v) => {
                    let replace = !slot.available || slot.version != v || slot.document.is_none();
                    let projection = crate::mirror::Document::capture(&self.model, (!machine.is_empty()).then_some(machine.as_str()));
                    let unsent = slot.document.as_ref().is_some_and(|old| old != &projection);
                    let conflict = replace && unsent && projection != d;
                    (d, v, replace, conflict)
                }
                Outcome::Written(d, v) => (d, v, false, false),
                Outcome::Conflict(d, v) => (d, v, true, true),
                error @ (Outcome::Unavailable(_) | Outcome::Undecodable(_) | Outcome::Blocked(_)) => {
                    let blocked = !matches!(&error, Outcome::Unavailable(_));
                    let error = match error {
                        Outcome::Unavailable(e) | Outcome::Undecodable(e) | Outcome::Blocked(e) => e,
                        _ => unreachable!(),
                    };
                    let notify = slot.connected && blocked && slot.notified_error.as_ref() != Some(&error);
                    slot.available = false;
                    slot.blocked = blocked;
                    if slot.connected || slot.error.is_none() { slot.error = Some(error.clone()); }
                    if notify {
                        tracing::warn!("layout on {machine:?} unavailable: {error}");
                        slot.notified_error = Some(error.clone());
                        self.layout_notice("Layout unavailable", &format!("{}: {error}", if machine.is_empty() { "This machine" } else { &machine }), window, cx);
                    }
                    continue;
                }
            };
            slot.version = version;
            slot.available = slot.connected;
            slot.blocked = false;
            if slot.connected { slot.error = None; slot.notified_error = None; }
            slot.document = Some(document.clone());
            if replace {
                let on = (!machine.is_empty()).then_some(machine.as_str());
                document.replace(&mut self.model, on);
                if first && let Some(view) = &self.initial_view { view.apply_machine(&mut self.model, on); }
                changed = true;
            }
            if conflict {
                self.layout_notice("Layout changed elsewhere", "The other screen's layout is shown.", window, cx);
            }
        }
        if let Some(machines) = machines {
            // Temporary machines are agents' short-lived sandboxes: the app leaves them out.
            let kept = || machines["machines"].as_array().into_iter().flatten().filter(|m| m["temporary"] != true);
            let states = kept().filter_map(|m| Some((m["name"].as_str()?, m["state"].as_str()?))).collect::<HashMap<_, _>>();
            for machine in kept() {
                let Some(name) = machine["name"].as_str() else { continue };
                let state = machine["state"].as_str().unwrap_or("unavailable");
                let reason = (state != "connected").then(|| machine["why"].as_str().map(str::to_owned).unwrap_or_else(|| match state {
                    "needs_update" => format!("{name} needs a core update; run hc machine update {name}"),
                    "needs_login" => format!("{name} needs login; run hc machine login {name}"),
                    _ => format!("{name} is {state}"),
                }));
                self.documents.entry(name.to_owned()).or_default().connection(state == "connected", machine["since_ms"].as_u64(), reason);
            }
            if self.model.spaces.iter().any(|s| s.machine.as_deref().is_some_and(|m| !states.contains_key(m))) {
                let mut view = crate::mirror::View::capture(&self.model);
                if let Some(saved) = &self.initial_view {
                    view.preserve_unloaded(saved, |m| self.documents.get(m.unwrap_or("")).is_some_and(|s| s.document.is_some()));
                }
                self.initial_view = Some(view);
            }
            self.documents.retain(|m, _| m.is_empty() || states.contains_key(m.as_str()));
            let before = self.model.spaces.len();
            self.model.spaces.retain(|s| s.machine.as_deref().is_none_or(|m| states.contains_key(m)));
            changed |= before != self.model.spaces.len();
        }
        if !listing || changed || shown(&self.documents) != was {
            self.publish(cx);
            cx.notify();
        }
        changed
    }

    // ---- core facts --------------------------------------------------------

    fn terminal_views(&self, cx: &App) -> Vec<(String, Entity<TerminalView>)> {
        self.terms.values().map(|t| (t.address.clone(), t.view.clone()))
            .chain(self.canvas_state.popped.iter().filter_map(|(addr, handle)| {
                handle.read(cx).ok().map(|pop| (addr.clone(), pop.terminal.clone()))
            })).collect()
    }

    fn setup_term(&self, view: &Entity<TerminalView>, block: &str, address: &str, window: &mut Window, cx: &mut Context<Self>) -> Subscription {
        self.tell_term(view, address, cx);
        let (block, addr) = (block.to_owned(), address.to_owned());
        cx.subscribe_in(view, window, move |this, _, ev: &TerminalEvent, window, cx| match ev {
            TerminalEvent::Preview(path) => {
                if this.has_canvas() { this.open_preview(json!({"path":path}), true, window, cx); }
                else { crate::links::open(&crate::links::Target::File(path.clone())); }
            }
            TerminalEvent::OpenUrl(url) => this.open_link(&addr, url.clone(), window, cx),
            TerminalEvent::Peek(address) => this.peek_terminal(address, window, cx),
            TerminalEvent::TitleChanged => {
                this.publish(cx);
                if this.has_canvas() { cx.notify(); }
            }
            TerminalEvent::Ended => this.terminal_ended(&block, window, cx),
            // A canvas cell gets its own menu; tab layouts keep the pane menu.
            TerminalEvent::ContextMenu(at) if this.has_canvas() && this.canvas_state.doc.panes.iter().any(|c| c.id == addr) => {
                this.open_card_menu(&addr, *at, window, cx)
            }
            TerminalEvent::ContextMenu(at) => {
                this.open_menu(MenuTab::Pane, json!({ "pane": block.trim_end_matches(SWAP), "terminal": addr }), Some(*at), window, cx)
            }
        })
    }

    /// What a terminal view takes from the core's facts: its folder.
    fn tell_term(&self, view: &Entity<TerminalView>, addr: &str, cx: &mut Context<Self>) {
        let cwd = self.cwds.get(addr).map(std::path::PathBuf::from);
        view.update(cx, |v, _| v.cwd = cwd);
    }

    /// Includes running terminals without a pane, such as parked terminals.
    #[cfg(target_os = "macos")]
    pub(crate) fn has_live_terminals(&self) -> bool {
        self.live.values().any(|t| t["state"] == "live")
    }

    fn terminals_listed(&mut self, v: Value, window: &mut Window, cx: &mut Context<Self>) {
        let first = !self.listed_once;
        let mut list = v.get("terminals").cloned().unwrap_or(Value::Array(vec![]));
        let mut live = HashMap::new();
        for t in list.as_array_mut().into_iter().flatten() {
            let Some(obj) = t.as_object_mut() else { continue };
            let report = obj.remove("status").unwrap_or(Value::Null);
            let word = report.get("state").cloned().unwrap_or_else(|| if report.is_string() { report.clone() } else { Value::Null });
            obj.insert("status".into(), word);
            obj.insert("program".into(), program_of(&report, running_argv(obj)));
            obj.insert("report".into(), report);
            // As the panes show it: a spinning title would change every listing.
            if let Some(title) = obj.get("title").and_then(Value::as_str).map(|t| crate::terminal::shown_title(t).into_owned()) {
                obj.insert("title".into(), title.into());
            }
            if let Some(a) = obj.get("address").and_then(Value::as_str) {
                live.insert(a.to_owned(), Value::Object(obj.clone()));
            }
        }
        // A listing asked for before a terminal started does not know it yet; its own start brings another.
        for (addr, record) in &self.live {
            if record["starting"] == true && self.born.borrow().get(addr).is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
                live.entry(addr.clone()).or_insert_with(|| record.clone());
            }
        }
        let previous = std::mem::replace(&mut self.live, live);
        self.close_stale_asks(window, cx);
        self.closing_terminals.retain(|addr, completed| !*completed || self.live.contains_key(addr));
        // A new sub-agent changes only this list; mods that show teams need to redraw.
        #[cfg(target_os = "macos")]
        crate::macos::show_activity(crate::quick_command::activity(list.as_array().map_or(&[][..], Vec::as_slice)), cx);
        let terminals_changed = mods::publish_terminals(list);
        self.tend_terminals(true, window, cx);
        self.sync_saved_agents(&previous, window, cx);
        // Agents running before Canopy started are not news.
        if !first { self.watch_integration(&previous, window, cx); }
        if terminals_changed {
            self.refresh_snapshot_mods(cx);
        }
        self.sync_verify(window, cx);
    }

    /// Every tick, with or without news from the core: where the terminals go
    /// (a layout that arrived late can place one now), what they mean now (a
    /// finished agent you're looking at is no longer news), their folders, their
    /// streams. `listed`: the list itself changed.
    fn tend_terminals(&mut self, listed: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Place newly labeled terminals first: one that is blocked on its first
        // listing is ours, and must ring.
        let mut changed = self.reconcile(window, cx);
        self.sync_canvas(window,cx);
        if listed { cx.notify(); }
        if let Some(error) = self.canvas_state.error.take() {
            self.toast(Toast { title: "Canvas".into(), body: Some(error), level: Level::Error, action: None }, window, cx);
        }
        let visible: HashSet<String> = self.visible_addresses().into_iter().collect();
        let mut alerts = Vec::new();
        let mut glows = Vec::new();
        let mut turned = Vec::new();
        let mut notices = Vec::new();
        for (addr, rec) in &self.live {
            if let Some(label) = rec.pointer("/labels/canopy.notice").and_then(Value::as_str)
                && self.notice_labels.get(addr).map(String::as_str) != Some(label)
            {
                self.notice_labels.insert(addr.clone(), label.to_owned());
                // A sub-agent's hooks stay quiet; what it chose to send is for the person.
                if let Some(notice) = notice::Notice::parse(label).filter(|n| n.sent || n.kind == notice::Kind::Note || rec["parent"].as_str().is_none_or(str::is_empty)) {
                    let turn = rec.get("turn").and_then(Value::as_u64).unwrap_or(0);
                    notices.push((addr.clone(), notice, turn, visible.contains(addr) && self.window_active));
                }
            }
            let word = rec.get("status").and_then(Value::as_str).map(str::to_owned);
            let app = rec.get("report").and_then(|r| r.get("app")).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
            let looking = visible.contains(addr) && self.window_active;
            let prev = self.model.agents.get(addr).and_then(|a| a.word.clone());
            let parent = rec.get("parent").and_then(Value::as_str).filter(|p| !p.is_empty());
            let child = parent.is_some();
            if let Some(alert) = self.model.alert_for(addr, child, prev.as_deref(), word.as_deref(), looking) {
                alerts.push((addr.clone(), alert, looking));
            }
            if let Some(parent) = parent {
                glows.push((addr.clone(), parent.to_owned(), prev.clone(), word.clone()));
            }
            changed |= self.model.set_word(addr, word, app, looking);
            let turn = rec.get("turn").and_then(Value::as_u64).unwrap_or(0);
            // A local agent finished a turn: its project's visuals may be new or have versions to keep.
            if self.listed_once && !addr.contains('/') && self.model.agents.get(addr).is_some_and(|a| turn > a.turn)
                && let Some(cwd) = self.cwds.get(addr)
            {
                turned.push((std::path::PathBuf::from(cwd), Some(addr.clone())));
            }
            let label = rec.pointer("/labels/herdr.seen").and_then(Value::as_str).and_then(|s| s.parse::<u64>().ok());
            changed |= self.model.set_turn(addr, turn, label.max(self.written_seen.get(addr).copied()));
        }
        self.written_seen.retain(|a, _| self.live.contains_key(a));
        if !self.listed_once || !turned.is_empty() { self.read_usage(cx); }
        if !turned.is_empty() {
            // Harnesses without hooks: what the agent drew this turn opens now.
            self.visuals_changed(turned.clone(), window, cx);
            if self.person.visuals_version_on == settings::VisualVersionOn::Turn {
                self.snapshot_visuals(turned.into_iter().map(|(cwd, _)| cwd).collect(), window, cx);
            }
        }
        let panes = &self.canvas_state.doc.panes;
        let known = |a: &String| self.live.contains_key(a) || a.strip_prefix(notice::PANE).is_some_and(|id| panes.iter().any(|p| p.id == id));
        self.notices.retain(|a, _| known(a));
        self.delivered.retain(|a, _| a == notice::CHAT || known(a));
        self.notice_labels.retain(|a, _| self.live.contains_key(a));
        changed |= self.share_seen(cx);
        // Changes already made before Canopy started aren't news.
        if self.listed_once {
            // A typed notice first: it replaces the generic alert for the same turn.
            for (addr, notice, turn, looking) in notices {
                self.chat_helper_notice(&addr, notice.kind, turn, window, cx);
                self.notice(&addr, notice, turn, looking, window, cx);
            }
            for (addr, alert, looking) in alerts {
                self.alert(&addr, alert, looking, window, cx);
            }
            for (addr, parent, prev, word) in glows {
                self.pulse_status(&addr, &parent, prev.as_deref(), word.as_deref(), cx);
            }
        }
        self.track_folders(cx);
        for (address, view) in self.terminal_views(cx) {
            if self.live.get(&address).is_some_and(|r| r["pid"].as_u64().is_some()) {
                view.update(cx, |v, cx| v.reattach_if_needed(self.core.clone(), cx));
            }
            self.tell_term(&view, &address, cx);
        }
        self.listed_once = true;
        if changed {
            self.sync(window, cx);
        } else if listed {
            self.publish(cx);
        }
        #[cfg(target_os = "macos")]
        if let Some(address) = self.notification_focus.take() {
            self.focus_notification(address, window, cx);
        }
    }

    /// Saves new versions of the visuals in these folders' projects (`.canopy/visuals`, see
    /// src/visual.rs), off the window thread, and toasts new ones out of sight. A failure
    /// toasts: a lost version is lost work.
    pub(crate) fn snapshot_visuals(&mut self, folders: Vec<std::path::PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let keep = self.person.visuals_keep;
        cx.spawn_in(window, async move |this, cx| {
            let errors = cx.background_executor().spawn(async move {
                let mut roots: Vec<_> = folders.iter().filter_map(|folder| crate::visual::existing_root(folder)).collect();
                roots.sort();
                roots.dedup();
                let (mut taken, mut errors) = (Vec::new(), Vec::new());
                for root in &roots {
                    let (t, e) = crate::visual::snapshot_all(root, keep);
                    taken.extend(t);
                    errors.extend(e);
                }
                (taken, errors)
            }).await;
            let (taken, errors) = errors;
            let _ = this.update_in(cx, |this, window, cx| {
                this.toast_new_versions(&taken, window, cx);
                if !errors.is_empty() {
                    this.toast(Toast { title: "Visual versions not saved".into(), body: Some(errors.join("\n")), level: Level::Error, action: None }, window, cx);
                }
            });
        }).detach();
    }

    /// Tells the person an agent needs them or finished: Canopy's sounds, and a
    /// clickable toast or macOS notification unless they're looking at that agent.
    fn alert(&mut self, addr: &str, alert: model::Alert, looking: bool, window: &mut Window, cx: &mut Context<Self>) {
        let turn = self.live.get(addr).and_then(|r| r.get("turn")).and_then(Value::as_u64).unwrap_or(0);
        let event = notice::Event::Generic { needs_you: alert == model::Alert::Blocked };
        let decision = notice::decide(self.notices.entry(addr.to_owned()).or_default(), &event, turn, notice::now_ms(), &settings::get().notify);
        if decision == notice::Decision::Drop { return; }
        self.notices.entry(addr.to_owned()).or_default().record(&event, decision, turn, notice::now_ms());
        // A new event: nothing it could replace is on screen.
        if decision == notice::Decision::Show { self.delivered.remove(addr); }
        if settings::get().sounds.enabled {
            crate::sound::play(if alert == model::Alert::Blocked { "blocked" } else { "done" });
        }
        // Needing the person brings a settled tab back.
        if let Some(ctx) = self.model.pane_of(&self.root_agent(addr)).and_then(|p| self.model.tab_of(&p)).map(|c| c.id.clone())
            && self.model.unsettle(&ctx)
        {
            self.save();
            self.publish(cx);
        }
        if looking {
            return;
        }
        let rec = self.live.get(addr);
        let app = self.model.agents.get(addr).and_then(|a| a.app.clone());
        let name = rec
            .and_then(|r| r.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned))
            .or_else(|| app.as_deref().map(crate::programs::name))
            .unwrap_or_else(|| "An agent".into());
        // A sub-agent lives where its top agent does.
        let home = self.root_agent(addr);
        let place = self.model.pane_of(&home).and_then(|pane| {
            let (p, c) = (self.model.space_of(&pane)?, self.model.tab_of(&pane)?);
            Some(format!("{} / {}", self.model.space_name(p, &self::home()), Model::tab_name(p, c)))
        });
        let report = rec.map_or(&Value::Null, |r| &r["report"]);
        let (title, level, detail) = agent_alert_copy(alert, &name, report);
        let notification = json!({
            "title": title, "body": detail.or(place), "level": level,
            "action": { "name": "agent.focus", "args": { "terminal": addr } },
        });
        self.deliver(addr, notification, false, window, cx);
    }

    /// Where a notification goes: a macOS banner or a Linux `notify-send` while Canopy is in
    /// the background (`desktop_notifications`), else a toast whose action jumps to the pane.
    /// A `system_body` replaces the body outside Canopy. `replace`: it takes the place of the
    /// pane's last one.
    fn deliver(&mut self, addr: &str, notification: Value, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let prior = self.delivered.remove(addr).filter(|_| replace).unwrap_or_default();
        // macOS replaces a banner by its identifier, one per pane.
        #[cfg(target_os = "macos")]
        if settings::get().desktop_notifications
            && crate::notify_mac::post(addr, &notification, cx)
        {
            return;
        }
        #[cfg(not(target_os = "macos"))]
        if settings::get().desktop_notifications && !self.window_active {
            let banner = notice::Banner::default();
            let title = notification["title"].as_str().unwrap_or_default();
            let body = notification.get("system_body").unwrap_or(&notification["body"]).as_str().unwrap_or_default();
            if notice::notify_send(title, body, prior.banner.get().copied(), banner.clone()) {
                // The banner only says to look: keep the words for then.
                if notification["offer"] == true && !self.waiting_toasts.contains(&notification) {
                    self.waiting_toasts.push(notification);
                }
                self.delivered.insert(addr.to_owned(), notice::Delivered { banner, ..Default::default() });
                return;
            }
        }
        if let Some(old) = prior.toast {
            self.remove_overlay(&old, window, cx);
        }
        let id = mods::new_overlay_id();
        self.delivered.entry(addr.to_owned()).or_default().toast = Some(id.clone());
        self.open_overlay(id, json!({ "kind": "toast", "notification": notification }), window, cx);
    }

    #[cfg(not(target_os = "macos"))]
    fn show_waiting_toasts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for notification in std::mem::take(&mut self.waiting_toasts) {
            self.open_overlay(mods::new_overlay_id(), json!({ "kind": "toast", "notification": notification }), window, cx);
        }
    }

    /// `pane.notify`: a pane (a mod, or a terminal named by its pane) raises a typed notice.
    fn pane_notify(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(pane), Some(kind)) = (Self::owned(a, "pane"), Self::arg(a, "kind").and_then(notice::Kind::parse)) else {
            return self.fail("pane.notify needs a pane and a kind");
        };
        let text = match notice::check(kind, Self::arg(a, "text").unwrap_or_default(), &settings::get().notify) {
            Ok(text) => text,
            Err(error) => return self.fail(error),
        };
        let notice = notice::Notice { kind, turn: None, text, at: notice::now_ms(), sent: true };
        let terminal = self.model.address_of(&pane).unwrap_or_else(|| pane.clone());
        if self.live.contains_key(&terminal) {
            let turn = self.live[&terminal].get("turn").and_then(Value::as_u64).unwrap_or(0);
            let looking = self.window_active && self.visible_addresses().contains(&terminal);
            self.chat_helper_notice(&terminal, kind, turn, window, cx);
            self.notice(&terminal, notice, turn, looking, window, cx);
        } else if let Some(found) = self.canvas_state.doc.panes.iter().find(|p| p.id == pane && p.boxed()) {
            let looking = self.window_active && self.canvas_state.shows_pane(found) && self.pane_in_view(&pane);
            self.notice(&format!("{}{pane}", notice::PANE), notice, 0, looking, window, cx);
        } else {
            self.fail(format!("no pane {pane:?}"));
        }
    }

    /// Who a notice's heading names, and where they are; None when nothing on screen holds them.
    fn notice_source(&self, addr: &str, sent: bool) -> Option<(String, Option<String>)> {
        if let Some(id) = addr.strip_prefix(notice::PANE) {
            let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id)?;
            let place = pane.space.as_ref().and_then(|s| self.model.space(s)).map(|s| self.model.space_name(s, &self::home()));
            let mut name = pane.mod_name().unwrap_or_else(|| pane.kind_name()).to_owned();
            name[..1].make_ascii_uppercase();
            return Some((name, place));
        }
        // A sub-agent may have no pane of its own: it lives where its top agent does.
        let home = self.model.pane_of(addr).or_else(|| self.model.pane_of(&self.root_agent(addr)))?;
        let name = self.live.get(addr)
            .and_then(|r| r.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned))
            .or_else(|| self.model.agents.get(addr).and_then(|a| a.app.as_deref()).map(crate::programs::name))
            .unwrap_or_else(|| if sent { "A command".into() } else { "An agent".into() });
        let place = self.model.space_of(&home).zip(self.model.tab_of(&home))
            .map(|(p, c)| format!("{} / {}", self.model.space_name(p, &self::home()), Model::tab_name(p, c)));
        Some((name, place))
    }

    /// A typed notice from a hook, `canopy notify` or a pane: sound, a settled tab coming back, and
    /// one notification unless the person is looking at the sender (docs/site/content/notifications.md).
    fn notice(&mut self, addr: &str, mut notice: notice::Notice, turn: u64, looking: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, place)) = self.notice_source(addr, notice.sent) else { return };
        let cfg = &settings::get().notify;
        // A label or a hook may carry more than the limit.
        notice.text = notice.text.map(|t| notice::shorten(&t, notice.kind.max_words(cfg)));
        let event = notice::Event::Notice(notice.clone());
        let now = notice::now_ms();
        let decision = notice::decide(self.notices.entry(addr.to_owned()).or_default(), &event, turn, now, cfg);
        if decision == notice::Decision::Drop { return; }
        self.notices.entry(addr.to_owned()).or_default().record(&event, decision, turn, now);
        let needs_you = !matches!(notice.kind, notice::Kind::Finished | notice::Kind::Note);
        if decision == notice::Decision::Show && settings::get().sounds.enabled {
            crate::sound::play(if needs_you { "blocked" } else { "done" });
        }
        if let Some(ctx) = self.model.pane_of(&self.root_agent(addr)).and_then(|p| self.model.tab_of(&p)).map(|c| c.id.clone())
            && needs_you && self.model.unsettle(&ctx)
        {
            self.save();
            self.publish(cx);
        }
        if decision == notice::Decision::Show { self.delivered.remove(addr); }
        if looking { return; }
        let (title, level, body) = notice::copy(&notice, &name, place.as_deref());
        let (command, args) = notice::jump(addr);
        let notification = json!({
            "title": title, "body": body, "level": level,
            "action": { "name": command, "args": args },
        });
        self.deliver(addr, notification, decision == notice::Decision::Replace, window, cx);
    }

    #[cfg(target_os = "macos")]
    fn focus_notification(&mut self, address: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.listed_once {
            // Clicking a notification can start Canopy before its first terminal listing.
            self.notification_focus = Some(address);
            return;
        }
        cx.activate(true);
        window.activate_window();
        let (command, args) = notice::jump(&address);
        self.run(command, args, window, cx);
    }

    /// Keeps the model true to core, on every listing: drops panes whose terminal
    /// is gone (ended while hidden, or while the app was closed) and places
    /// terminals labeled `herdr.space` that aren't shown (started by an
    /// agent, a script, or before a restart). Returns whether anything changed.
    fn reconcile(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // No fresh shells while quitting: the next start brings them back.
        if QUITTING.load(std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        let missing = self.model.tabs().flat_map(|c| c.root.terminals()).chain(self.chrome.terminals())
            .filter_map(|n| n.terminal().filter(|a| !self.live.contains_key(*a) && !self.just_born(a)).map(|a| (n.id.clone(), a.to_owned())))
            .collect::<Vec<_>>();
        if !missing.is_empty() && !self.checking_closed {
            self.check_closed(missing, window, cx);
        }
        let mut orphans = self.live.iter()
            .filter(|(a, _)| self.model.pane_of(a).is_none() && !self.changing_terminals.contains(*a) && !self.closing_terminals.contains_key(*a))
            .filter_map(|(a, r)| {
                let machine = a.split_once('/').map(|(m, _)| m);
                if !self.documents.get(machine.unwrap_or("")).is_some_and(|s| s.available) { return None; }
                let labels = r.get("labels")?;
                let space = labels.get("herdr.space")?.as_str().filter(|s| !s.is_empty())?;
                let tab = labels.get("herdr.tab").and_then(Value::as_str).filter(|s| !s.is_empty());
                Some((a.clone(), crate::mirror::qualify(space, machine), tab.map(|t| crate::mirror::qualify(t, machine))))
            }).collect::<Vec<_>>();
        orphans.sort();
        for (addr, space, tab) in orphans {
            self.start_adoption(addr, space, tab, window, cx);
        }
        false
    }

    fn start_adoption(&mut self, addr: String, space: String, tab: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.changing_terminals.insert(addr.clone());
        let core = self.core.clone();
        let generation = self.core_generation;
        cx.spawn_in(window, async move |this, cx| {
            let (address, wanted_space, wanted_tab) = (addr.clone(), space.clone(), tab.clone());
            let ready = cx.background_executor().spawn(async move {
                let record = core.call("terminal.get", json!({"terminal":address}))?;
                let machine = address.split_once('/').map(|(m, _)| m);
                if !adoptable(&record, &wanted_space, wanted_tab.as_deref(), machine) { return Ok(false); }
                if record["keep"].as_bool() != Some(true) {
                    core.call("terminal.keep", json!({"terminal":address,"keep":true}))?;
                }
                anyhow::Ok(true)
            }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.changing_terminals.remove(&addr);
                if generation != this.core_generation || this.draining { return; }
                if matches!(ready, Ok(true)) && this.model.pane_of(&addr).is_none()
                    && this.require_document(addr.split_once('/').map(|(m, _)| m)).is_ok()
                {
                    this.adopt(&addr, &space, tab.as_deref());
                    this.sync(window, cx);
                    this.flush_documents(false, window, cx);
                }
            });
        }).detach();
    }

    /// Puts a live terminal where its labels say, without changing what's
    /// shown. A space or tab the app doesn't know is made under the label's
    /// id, unnamed (called Canopy's way).
    fn adopt(&mut self, addr: &str, space: &str, ctx: Option<&str>) {
        let machine = addr.split_once('/').map(|(m, _)| m.to_owned());
        let pane = self.model.fresh_id_on("p", machine.as_deref());
        let ctx_id = ctx.map(str::to_owned).unwrap_or_else(|| self.model.fresh_id_on("tb", machine.as_deref()));
        // Found by its labels: no names, so they're called Canopy's way.
        let new_ctx = Tab::new(&ctx_id, "", &pane, addr);
        if self.model.space(space).is_none() {
            // Its live folder may not be read yet: the core's record has it.
            let rec = self.live.get(addr);
            let folder = self
                .cwds
                .get(addr)
                .cloned()
                .or_else(|| rec.and_then(|r| r.get("foreground").and_then(|f| f.get("cwd")).or_else(|| r.get("cwd"))).and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_else(|| mods::home().to_string_lossy().into_owned());
            let active = self.model.active.clone();
            self.model.add_space(space, "", &folder, new_ctx);
            self.model.space_mut(space).unwrap().machine = machine;
            self.model.active = active.or(Some(space.to_owned()));
            return;
        }
        let target = self.model.tab(&ctx_id).and_then(|c| c.root.panes().last().map(|p| p.id.clone()));
        if let Some(target) = target {
            let tab = self.model.tab_of(&target).unwrap();
            let focused = tab.focused.clone();
            let before = tab.before.clone();
            let zoomed = tab.zoomed.clone();
            let id = tab.id.clone();
            self.model.split(&target, Axis::Row, &pane, addr);
            let tab = self.model.tab_mut(&id).unwrap();
            tab.focused = focused;
            tab.before = before;
            tab.zoomed = zoomed;
            return;
        }
        let keep = self.model.space(space).and_then(|p| p.active.clone());
        self.model.add_tab(space, new_ctx);
        if let Some(p) = self.model.space_mut(space) {
            p.active = keep;
        }
    }

    /// Reads each terminal's live folder, and its repo and branch for mods.
    fn track_folders(&mut self, cx: &mut Context<Self>) {
        let home = mods::home().to_string_lossy().into_owned();
        let mut todo: HashMap<(Option<String>, String), Vec<String>> = HashMap::new();
        let mut moved = false;
        let stale = std::mem::take(&mut self.folders_stale);
        for (addr, rec) in &self.live {
            // Core's live folder of what runs there (any machine), else the shell's (local).
            let cwd = rec
                .get("foreground")
                .and_then(|f| f.get("cwd"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                // (a pid on another machine means nothing here)
                .or_else(|| rec.get("pid").and_then(Value::as_u64).filter(|_| !addr.contains('/')).and_then(crate::process_cwd::read).map(|p| p.to_string_lossy().into_owned()))
                .or_else(|| rec.get("cwd").and_then(Value::as_str).map(str::to_owned));
            let Some(cwd) = cwd else { continue };
            let busy = busy(rec);
            let last = self.folders_checked.get_mut(addr);
            if recheck(last.as_deref(), &cwd, busy, stale) {
                moved |= self.cwds.get(addr) != Some(&cwd);
                self.cwds.insert(addr.clone(), cwd.clone());
                let repo = last.as_ref().is_none_or(|l| l.cwd != cwd || l.repo); // until git says otherwise
                self.folders_checked.insert(addr.clone(), FolderCheck { cwd: cwd.clone(), busy, repo });
                // Another machine's terminal (`vps/t7`): git runs there.
                todo.entry((addr.split_once('/').map(|(m, _)| m.to_owned()), cwd)).or_insert_with(Vec::new).push(addr.clone());
            } else if let Some(last) = last {
                last.busy = busy;
            }
        }
        self.folders_checked.retain(|a, _| self.live.contains_key(a));
        // Refresh unnamed spaces when a terminal moves.
        if moved {
            self.save();
        }
        // Once per machine and folder, however many terminals are there.
        for ((on, cwd), addrs) in todo {
            let home = home.clone();
            cx.spawn(async move |this, cx| {
                let asked = cwd.clone();
                let (info, repo) = cx.background_executor().spawn(async move { folder_info(&asked, &home, on.as_deref()) }).await;
                let _ = this.update(cx, |this, cx| {
                    let mut changed = false;
                    // Not one that moved on meanwhile: its own answer is coming.
                    for addr in addrs.into_iter().filter(|a| this.cwds.get(a) == Some(&cwd)) {
                        if let Some(check) = this.folders_checked.get_mut(&addr) {
                            check.repo = repo;
                        }
                        if this.model.folder_info.get(&addr) != Some(&info) {
                            this.model.folder_info.insert(addr, info.clone());
                            changed = true;
                        }
                    }
                    if changed {
                        this.publish(cx);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn terminal_ended(&mut self, block: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pane) = block.strip_suffix(SWAP) {
            self.swapped.remove(pane);
            self.focused_pane = None;
            return self.sync(window, cx);
        }
        // A canvas cell's view is its tab pane's too: that pane is what closes.
        let pane = block.strip_prefix(canvas_view::CELL_SLOT).and_then(|address| self.model.pane_of(address));
        let block = pane.as_deref().unwrap_or(block);
        if let Some(address) = self.model.address_of(block) {
            self.notify_launch_failure(&address, window, cx);
        }
        if let Some(o) = self.overlays.iter().find(|o| o.layout.as_ref().is_some_and(|l| l.find(block).is_some())) {
            let id = o.id.clone();
            return self.close_overlay(&id, window, cx);
        }
        // How its stream ended, for `reconcile` (`hc run --rm` leaves no record).
        if let Some((address, why)) = self.tab_term(block).and_then(|t| Some((t.address.clone(), t.view.read(cx).ended.clone()?))) {
            // The program ended on its own (or was killed): its pane goes now. A
            // stream that just broke (the core died) says neither.
            let closed = matches!(why.as_str(), "exited" | "killed" | "finished");
            // Its pane goes before the live listing drops it; until then nothing may adopt it again.
            if closed { self.closing_terminals.insert(address.clone(), true); }
            if closed && self.chrome.find(block).and_then(Node::terminal) == Some(address.as_str()) {
                self.chrome.remove_slot(block);
                return self.sync(window, cx);
            }
            if closed && self.model.address_of(block).as_deref() == Some(address.as_str()) {
                self.model.remove_pane(block, self.has_canvas());
                return self.sync(window, cx);
            }
        }
        // Otherwise the next listing checks closure; core owns lost terminals.
    }

    fn notify_launch_failure(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.born.borrow_mut().remove(address).is_none() {
            return;
        }
        let core = self.core.clone();
        let address = address.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let failure = cx.background_executor().spawn(async move {
                let record = core.call("terminal.get", json!({"terminal": address})).ok()?;
                launch_failure(&record, "")?;
                let output = core.call("terminal.read", json!({"terminal": address, "lines": 5})).unwrap_or(Value::Null);
                launch_failure(&record, output["text"].as_str().unwrap_or_default())
            }).await;
            if let Some(body) = failure {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.open_overlay(mods::new_overlay_id(), json!({"kind":"toast", "notification":{"title":"Terminal failed to start", "body":body, "level":"error"}}), window, cx);
                });
            }
        }).detach();
    }

    // ---- creating terminals ------------------------------------------------

    /// The folder new terminals in `space` start in: where its shown tab's focused
    /// pane is now (Canopy's "follow"), else the folder the space was made in.
    fn folder_for(&self, space: &str) -> String {
        let p = self.model.space(space);
        let here = p.and_then(|p| p.active_tab()).and_then(|c| c.focused_pane()).and_then(|f| self.model.address_of(&f)).and_then(|a| self.cwds.get(&a).cloned());
        here.or_else(|| p.map(|p| p.folder.clone())).unwrap_or_else(home)
    }

    /// Require an available layout before editing spaces or starting terminals.
    fn require_document(&self, machine: Option<&str>) -> Result<(), String> {
        if !crate::hc::REMOTE_ENABLED && machine.is_some() { return Err(crate::hc::REMOTE_PAUSED.into()); }
        match self.documents.get(machine.unwrap_or("")) {
            Some(slot) if slot.available => Ok(()),
            Some(slot) => Err(slot.error.clone().unwrap_or_else(|| "This machine's layout is unavailable. Try again when it reconnects.".into())),
            None => Err(match machine {
                Some(m) => format!("Canopy has no machine called {m}. See hc machine ls; machines added with --temp stay out of Canopy."),
                None => "This machine's layout is unavailable. Try again when it reconnects.".into(),
            }),
        }
    }

    fn machine_of(&self, space: &str) -> Option<String> {
        self.model.space(space).and_then(|p| p.machine.clone())
    }

    /// Starts a terminal for `space`, on `on` (another machine) or here. An
    /// empty `cwd`: the machine's home. With no argv, that machine's core
    /// picks its own shell.
    fn spawn(&mut self, argv: Option<Vec<String>>, cwd: String, follow: bool, space: &str, ctx: &str, on: Option<&str>, size: Option<(u16, u16)>, window: &Window) -> Result<(String, String), String> {
        let argv = argv.unwrap_or_default();
        let size = self.spawn_size.take().or(size);
        self.require_document(on)?;
        let mut labels = json!({ "herdr.space": crate::mirror::local(space, on), "herdr.tab": crate::mirror::local(ctx, on), "herdr.seen": "0" });
        // The core knows no parent for a terminal the window starts, so an agent's is labelled.
        if let Some((agent, _)) = self.lease_agent().filter(|_| on.is_none()) { labels[canvas_view::STARTER] = json!(agent); }
        let (addr, cwd) = run_following_folder(cwd, follow, on, |cwd| match self.core.run(argv.clone(), cwd.clone(), labels.clone(), on, size, crate::terminal::initial_display(window)) {
            // An agent on a machine without `sh` (Windows): in its PowerShell instead.
            Err(e) if on.is_some() && argv.first().map(String::as_str) == Some("sh") && format!("{e:#}").contains("not found") => {
                self.core.run(Self::powershell_argv(&argv), cwd, labels.clone(), on, size, crate::terminal::initial_display(window))
            }
            r => r,
        })
        .map_err(|e| format!("cannot start a terminal: {e:#}"))?;
        self.born.borrow_mut().insert(addr.clone(), Instant::now());
        // Known at once, with whose it is: the next request may name it before the core lists it.
        self.live.entry(addr.clone()).or_insert_with(|| json!({"address": addr, "state": "live", "starting": true, "labels": labels}));
        // Follow the launch folder until the first live folder report arrives.
        if !cwd.is_empty() {
            self.cwds.insert(addr.clone(), cwd.clone());
        }
        Ok((addr, cwd))
    }

    /// The PowerShell form of a remote agent start (`agent_argv`): the program,
    /// then a shell that stays.
    fn powershell_argv(sh: &[String]) -> Vec<String> {
        let cmd = sh.get(4..).unwrap_or_default();
        vec!["powershell.exe".into(), "-NoLogo".into(), "-NoExit".into(), "-Command".into(), crate::programs::powershell_line(cmd)]
    }

    /// An agent with its first message, in a shell that stays when the agent exits
    /// (on another machine: that machine's shell).
    fn agent_argv(argv: Option<Vec<String>>, task: Option<&str>, on: Option<&str>) -> Option<Vec<String>> {
        let task = task.map(str::trim).filter(|t| !t.is_empty());
        argv.filter(|a| !a.is_empty()).map(|mut cmd| {
            if on.is_none() && !cfg!(windows) && let Ok(exe) = std::env::current_exe() {
                let env = crate::programs::session_launch(&mut cmd, &exe.to_string_lossy());
                cmd = crate::programs::env_argv(cmd, env);
            }
            cmd.extend(task.map(str::to_owned));
            if on.is_some() {
                return crate::remote_shell::launch(cmd);
            }
            let sh = shell();
            if cfg!(windows) {
                // PowerShell has no `-ic`: run it, then stay. `&` finds npm's `.cmd` shims too.
                return vec![sh, "-NoExit".into(), "-Command".into(), crate::programs::powershell_line(&cmd)];
            }
            // macOS terminal sessions load login profiles (including Homebrew's PATH).
            unix_agent_argv(sh, cmd, cfg!(target_os = "macos"))
        })
    }

    /// A space with its first tab and terminal, shown at once.
    /// `machine`: another machine (`hc machine ls`); its space starts in that machine's home.
    fn new_space(&mut self, name: &str, folder: Option<String>, ctx_name: Option<&str>, argv: Option<Vec<String>>, task: Option<&str>, machine: Option<String>, window: &Window) -> Result<Value, String> {
        let follow = folder.is_none();
        let on = machine.as_deref();
        // The focused pane's folder only means something on its own machine.
        let here = || self.model.focused_pane().and_then(|p| self.model.address_of(&p))
            .filter(|a| a.split_once('/').map(|(m, _)| m) == on)
            .and_then(|a| self.cwds.get(&a).cloned());
        let folder = folder.or_else(here).unwrap_or_else(|| if on.is_some() { String::new() } else { home() });
        let (space, ctx, pane) = (self.model.fresh_id_on("sp", on), self.model.fresh_id_on("tb", on), self.model.fresh_id_on("p", on));
        let size = self.initial_size(&Tab::new(&ctx, "", &pane, "").root, &pane, window);
        let (addr, folder) = self.spawn(Self::agent_argv(argv.clone(), task, on).or(argv), folder, follow, &space, &ctx, on, size, window)?;
        let ctx_name = ctx_name.map(str::trim).unwrap_or_default();
        self.model.add_space(&space, name.trim(), &folder, Tab::new(&ctx, ctx_name, &pane, &addr));
        if let Some(p) = self.model.space_mut(&space) {
            p.machine = machine;
        }
        Ok(json!({ "space": space, "tab": ctx, "terminal": addr }))
    }

    /// A tab in a space (default: the shown one), shown at once.
    fn new_tab(&mut self, space: Option<String>, name: &str, folder: Option<String>, argv: Option<Vec<String>>, task: Option<&str>, window: &Window) -> Result<Value, String> {
        let space = space.or_else(|| self.model.active_space().map(|p| p.id.clone())).ok_or("no space yet: make one first (space.new)")?;
        if self.model.space(&space).is_none() {
            return Err(format!("no space {space:?}"));
        }
        let follow = folder.is_none();
        let folder = folder.unwrap_or_else(|| self.folder_for(&space));
        let on = self.machine_of(&space);
        let (ctx, pane) = (self.model.fresh_id_on("tb", on.as_deref()), self.model.fresh_id_on("p", on.as_deref()));
        let size = self.initial_size(&Tab::new(&ctx, "", &pane, "").root, &pane, window);
        let (addr, _) = self.spawn(Self::agent_argv(argv.clone(), task, on.as_deref()).or(argv), folder, follow, &space, &ctx, on.as_deref(), size, window)?;
        self.model.add_tab(&space, Tab::new(&ctx, name.trim(), &pane, &addr));
        self.model.active = Some(space.clone());
        Ok(json!({ "space": space, "tab": ctx, "terminal": addr }))
    }

    /// A tab whose only pane is a mod (a file, a board), shown at once.
    fn new_mod_tab(&mut self, space: Option<String>, name: &str, m: String, props: Value) -> Result<Value, String> {
        let space = space.or_else(|| self.model.active_space().map(|p| p.id.clone())).ok_or("no space yet: make one first (space.new)")?;
        if self.model.space(&space).is_none() {
            return Err(format!("no space {space:?}"));
        }
        if !self.folders.contains_key(&m) {
            return Err(format!("no mod {m:?} in mods/"));
        }
        let machine = self.machine_of(&space);
        self.require_document(machine.as_deref())?;
        let (ctx, pane) = (self.model.fresh_id_on("tb", machine.as_deref()), self.model.fresh_id_on("p", machine.as_deref()));
        self.model.add_tab(&space, Tab::with_pane(&ctx, name.trim(), Node::block(pane.clone(), Content::Mod { name: m, props })));
        self.model.active = Some(space.clone());
        Ok(json!({ "space": space, "tab": ctx, "pane": pane }))
    }

    fn split(&mut self, pane: Option<String>, axis: Axis, argv: Option<Vec<String>>, folder: Option<String>, window: &Window) -> Result<Value, String> {
        let target = pane.or_else(|| self.model.focused_pane()).ok_or("no pane to split")?;
        let (Some(p), Some(c)) = (self.model.space_of(&target), self.model.tab_of(&target)) else { return Err(format!("no pane {target:?}")) };
        let (space, ctx, fallback) = (p.id.clone(), c.id.clone(), p.folder.clone());
        let target_addr = self.model.address_of(&target);
        let follow = folder.is_none();
        let cwd = folder.unwrap_or_else(|| target_addr.as_ref().and_then(|a| self.cwds.get(a).cloned()).unwrap_or(fallback));
        // A split stays on the machine of the pane it splits (else its space's).
        let on = target_addr.and_then(|a| a.split_once('/').map(|(m, _)| m.to_owned())).or_else(|| self.machine_of(&space));
        let new = self.model.fresh_id_on("p", on.as_deref());
        let mut root = self.model.tab(&ctx).expect("target tab").root.clone();
        root.split(&target, axis, Node::block(new.clone(), Content::Terminal { terminal: String::new() }), "initial-size".into());
        let size = self.model.active_tab().filter(|tab| tab.id == ctx)
            .and_then(|_| self.initial_size(&root, &new, window));
        let (addr, _) = self.spawn(argv, cwd, follow, &space, &ctx, on.as_deref(), size, window)?;
        self.model.split(&target, axis, &new, &addr);
        Ok(json!({ "pane": new, "terminal": addr }))
    }

    /// A mod as a pane beside the target (a viewer next to the shell).
    fn split_mod(&mut self, pane: Option<String>, axis: Axis, name: String, props: Value) -> Result<Value, String> {
        let target = pane.or_else(|| self.model.focused_pane()).ok_or("no pane to split")?;
        if self.model.tab_of(&target).is_none() {
            return Err(format!("no pane {target:?}"));
        }
        if !self.folders.contains_key(&name) {
            return Err(format!("no mod {name:?} in mods/"));
        }
        let machine = self.model.space_of(&target).and_then(|s| s.machine.clone());
        self.require_document(machine.as_deref())?;
        let new = self.model.fresh_id_on("p", machine.as_deref());
        self.model.split_with(&target, axis, Node::block(new.clone(), Content::Mod { name, props }));
        Ok(json!({ "pane": new }))
    }

    /// Ask only whether a missing terminal is closed. Core owns restarting it.
    fn check_closed(&mut self, missing: Vec<(String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        self.checking_closed = true;
        let core = self.core.clone();
        let generation = self.core_generation;
        cx.spawn_in(window, async move |this, cx| {
            let checked = cx.background_executor().spawn(async move {
                missing.into_iter().map(|(pane, addr)| {
                    let result = core.call("terminal.get", json!({"terminal":addr}));
                    (pane, addr, result)
                }).collect::<Vec<_>>()
            }).await;
            let _ = this.update_in(cx, |this, window, cx| this.checked_closed(generation, checked, window, cx));
        }).detach();
    }

    fn checked_closed(&mut self, generation: u64, checked: Vec<(String, String, anyhow::Result<Value>)>, window: &mut Window, cx: &mut Context<Self>) {
        self.checking_closed = false;
        if generation != self.core_generation { return; }
        let mut changed = false;
        for (pane, addr, result) in checked {
            if self.chrome.find(&pane).and_then(Node::terminal) == Some(addr.as_str()) {
                // A failed lookup is not evidence the program exited.
                if result.as_ref().is_ok_and(|v| v["state"] == "finished") {
                    self.chrome.remove_slot(&pane);
                    changed = true;
                }
            } else if self.model.address_of(&pane).as_deref() == Some(&addr) {
                let closed = match result {
                    Ok(v) => matches!(v["reason"].as_str(), Some("exited" | "killed")),
                    Err(e) => crate::hc::error_kind(&e) == Some("not_found"),
                };
                if closed {
                    self.notify_launch_failure(&addr, window, cx);
                    self.model.remove_pane(&pane, self.has_canvas());
                    changed = true;
                }
            }
        }
        if changed { self.sync(window, cx); }
    }

    fn just_born(&self, addr: &str) -> bool {
        let mut born = self.born.borrow_mut();
        // Keep launch facts until hidden panes have passed through `check_closed`.
        born.retain(|_, t| t.elapsed() < Duration::from_secs(30));
        born.get(addr).is_some_and(|t| t.elapsed() < Duration::from_secs(5))
    }

    /// Gives a running terminal without a pane (a sub-agent, say) one in the
    /// shown space and focuses it; already in a pane: focuses that.
    fn keep_terminal(&mut self, addr: &str, place: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        if let Some(p) = self.model.pane_of(addr) {
            self.model.focus_pane(&p);
            return Ok(json!({ "pane": p }));
        }
        if !self.live.contains_key(addr) { return Err(format!("no running terminal {addr:?}")); }
        if self.changing_terminals.contains(addr) { return Err("This terminal already has a pane change in progress.".into()); }
        let space = self.model.active_space().map(|p| p.id.clone()).ok_or("no space to keep it in")?;
        let machine = self.machine_of(&space);
        if addr.split_once('/').map(|(m, _)| m) != machine.as_deref() {
            return Err("A terminal's pane must stay on its own machine.".into());
        }
        self.require_document(machine.as_deref())?;
        let target = matches!(place, "right" | "down").then(|| self.model.focused_pane()).flatten();
        let ctx = target.as_deref().and_then(|p| self.model.tab_of(p)).map(|t| t.id.clone())
            .unwrap_or_else(|| self.model.fresh_id_on("tb", machine.as_deref()));
        let pane = self.model.fresh_id_on("p", machine.as_deref());
        let name = self.live.get(addr).and_then(|r| r["name"].as_str()).filter(|s| !s.is_empty()).map(str::to_owned)
            .or_else(|| self.live.get(addr).and_then(|r| crate::quick_command::quick_command(&r["labels"])).map(str::to_owned))
            .or_else(|| self.model.agents.get(addr).and_then(|a| a.app.as_deref()).map(crate::programs::name)).unwrap_or_else(|| addr.to_owned());
        let (address, place) = (addr.to_owned(), place.to_owned());
        let reply = json!({"pending":true,"terminal":addr,"pane":pane,"tab":ctx});
        self.start_terminal_change(address, TerminalChange::Keep {
            space, tab: ctx, pane, name, target, axis: if place == "right" { Axis::Row } else { Axis::Column },
        }, window, cx);
        Ok(reply)
    }

    /// Parking changes labels/keep in the background; only a successful reply removes the pane.
    fn park_terminal(&mut self, addr: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        self.require_document(addr.split_once('/').map(|(m, _)| m))?;
        if self.changing_terminals.contains(addr) { return Err("This terminal already has a pane change in progress.".into()); }
        self.start_terminal_change(addr.to_owned(), TerminalChange::Park, window, cx);
        Ok(json!({"pending":true,"terminal":addr}))
    }

    fn start_terminal_change(&mut self, address: String, change: TerminalChange, window: &mut Window, cx: &mut Context<Self>) {
        let machine = address.split_once('/').map(|(m, _)| m);
        let (keep, labels) = match &change {
            TerminalChange::Keep { space, tab, .. } => (true, json!({
                "herdr.space":crate::mirror::local(space, machine), "herdr.tab":crate::mirror::local(tab, machine),
            })),
            TerminalChange::Park => (false, json!({"herdr.space":"","herdr.tab":""})),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.changing_terminals.insert(address.clone());
        self.pending_terminals.insert(address.clone(), PendingTerminalChange { change, reply: rx });
        let core = self.core.clone();
        let addr = address.clone();
        // The drain must not need the foreground continuation to start this work.
        let job = cx.background_executor().spawn(async move {
            let result = (|| {
                core.call("terminal.label", json!({"terminal":addr,"labels":labels}))?;
                core.call("terminal.keep", json!({"terminal":addr,"keep":keep}))?;
                anyhow::Ok(())
            })().map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
        });
        cx.spawn_in(window, async move |this, cx| {
            job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.draining { return; }
                let Some(pending) = this.pending_terminals.remove(&address) else { return };
                let result = pending.reply.try_recv().unwrap_or_else(|e| Err(format!("terminal change reply missing: {e}")));
                this.apply_terminal_change(address, pending.change, result, window, cx);
            });
        }).detach();
    }

    fn apply_terminal_change(&mut self, address: String, change: TerminalChange, result: Result<(), String>, window: &mut Window, cx: &mut Context<Self>) {
        self.changing_terminals.remove(&address);
        if let Err(error) = result {
            tracing::error!("terminal change for {address} failed: {error}");
            if !self.draining { self.layout_notice("Could not change terminal pane", &error, window, cx); }
            return;
        }
        match change {
            TerminalChange::Keep { space, tab, pane, name, target, axis } => {
                if !self.live.contains_key(&address) { return; }
                if self.model.space(&space).is_none() {
                    if let Err(error) = self.park_terminal(&address, window, cx) {
                        tracing::error!("cannot undo pane placement into closed space: {error}");
                    }
                    return;
                }
                if self.model.pane_of(&address).is_none() {
                    let destination = target.filter(|p| self.model.tab_of(p).is_some_and(|t| t.id == tab))
                        .or_else(|| self.model.tab(&tab).and_then(|t| t.root.panes().first().map(|p| p.id.clone())));
                    if let Some(target) = destination {
                        self.model.split(&target, axis, &pane, &address);
                    } else {
                        self.model.add_tab(&space, Tab::new(&tab, &name, &pane, &address));
                    }
                }
                if let Some(pane) = self.model.pane_of(&address) { self.model.focus_pane(&pane); }
            }
            TerminalChange::Park => {
                if let Some(pane) = self.model.pane_of(&address) { self.model.remove_pane(&pane, self.has_canvas()); }
            }
        }
        if !self.draining {
            self.sync(window, cx);
            self.flush_documents(false, window, cx);
        }
    }

    /// Kills exactly these terminals. The core itself ends a terminal's children that
    /// die with their parent (see `dying_children`), so close dialogs list those first.
    fn kill(&mut self, addresses: &[String], cx: &mut Context<Self>) {
        let doomed: Vec<String> = addresses.to_vec();
        self.closing_terminals.extend(doomed.iter().cloned().map(|a| (a, false)));
        // Off the UI thread: a kill waits for the program to go, and for slow machines.
        let core = self.core.clone();
        cx.spawn(async move |this, cx| {
            for address in doomed {
                let core = core.clone();
                let addr = address.clone();
                let result = cx.background_executor().spawn(async move {
                    core.call("terminal.kill", json!({ "terminal": addr }))
                }).await;
                let _ = this.update(cx, |this, _| {
                    if result.is_ok() && this.live.contains_key(&address) {
                        // The live snapshot may still predate the kill's reply.
                        this.closing_terminals.insert(address, true);
                    } else {
                        this.closing_terminals.remove(&address);
                    }
                });
            }
        }).detach();
    }

    // ---- commands ----------------------------------------------------------

    /// Runs a keys.json action string: `name`, `name:value` (the value fills
    /// the command's first argument), `send:<text>`, or `<mod>.<command>`.
    fn run_action(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        // `send:` is only meaningful in a terminal, which handles it before it gets here.
        if !action.starts_with("send:") {
            self.run_key(action, Value::Null, window, cx);
        }
    }

    fn run_key(&mut self, name: &str, args: Value, window: &mut Window, cx: &mut Context<Self>) {
        // Close the dialog holding the keyboard, not the terminal behind it.
        let implicit_close = match crate::keys::current(name).as_str() {
            "tab.close" => Self::arg(&args, "id").is_none(),
            "canvas.close_focused" => true,
            "canvas.browser_tab_close" => args["pane"].is_null() && self.selected_browser().is_none(),
            "pane.close" => Self::arg(&args, "pane").is_none(),
            _ => false,
        };
        if implicit_close && self.overlays.iter().any(|o| o.kind.modal_keys())
        {
            self.run("overlay.close", json!({}), window, cx);
        } else {
            self.run(name, args, window, cx);
        }
    }

    fn argv(args: &Value) -> Option<Vec<String>> {
        args.get("argv").and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    fn arg<'a>(args: &'a Value, k: &str) -> Option<&'a str> {
        args.get(k).and_then(Value::as_str)
    }

    fn owned(args: &Value, k: &str) -> Option<String> {
        Self::arg(args, k).map(str::to_owned)
    }

    fn answer(&mut self, r: Result<Value, String>) {
        if let Err(e) = &r {
            tracing::warn!("{e}");
        }
        self.reply = Some(r.unwrap_or_else(|e| json!({ "error": e })));
    }

    fn fail(&mut self, message: impl Into<String>) {
        self.answer(Err(message.into()));
    }

    /// Runs a command for the person (keys, clicks, menus, mods): a missing
    /// name is asked for.
    fn run(&mut self, name: &str, args: Value, window: &mut Window, cx: &mut Context<Self>) {
        // A click or key has nobody to read the reply: show why it failed.
        if let Some(error) = self.run_as(name, args, true, window, cx).get("error").and_then(Value::as_str) {
            self.command_error(name, error, window, cx);
        }
    }

    /// Runs a local file operation off the UI thread (a folder copy can take long); a failure
    /// reaches the person as a toast, since a mod's `run` gets no answer back. A control caller
    /// is answered when the operation finishes.
    fn file_operation(&mut self, operation: crate::file_ops::Operation, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        use crate::file_ops::{self, Operation::*};
        let args = args.clone();
        let reply = self.held_reply.take();
        let work = cx.background_executor().spawn(async move {
            let path = |key: &str| args[key].as_str().map(Path::new);
            let required = |key| path(key).ok_or_else(|| format!("{key} must be a path"));
            let result = (|| match operation {
                Rename => file_ops::rename(required("from")?, required("to")?),
                Copy | Move => {
                    let from = required("from")?;
                    let to = file_ops::destination(from, path("to"), path("into"))?;
                    if matches!(operation, Copy) { file_ops::copy(from, &to) } else { file_ops::move_entry(from, &to) }
                }
                Mkdir => file_ops::mkdir(required("path")?),
                New => file_ops::new_file(required("path")?),
                Trash => file_ops::trash(required("path")?),
                Reveal => file_ops::reveal(required("path")?),
                Open => file_ops::open(required("path")?),
            })();
            let moved = (matches!(operation, Move) && path("into").is_some()).then(|| args["from"].clone());
            (result, moved)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (result, moved) = work.await;
            let _ = this.update_in(cx, |this, window, cx| match &result {
                Ok(()) if !matches!(operation, Reveal | Open) => {
                    mods::send_command("files", &json!({"name":"file_changed","args":{"moved":moved}}).to_string());
                }
                Ok(()) => {}
                Err(error) => this.command_error("File", error, window, cx),
            });
            if let Some(reply) = reply {
                let _ = reply.send(result.map_or_else(|e| json!({"error":e}), |()| json!({})));
            }
        }).detach();
    }

    fn command_error(&mut self, name: &str, error: &str, window: &mut Window, cx: &mut Context<Self>) {
        let spec = json!({"kind":"toast", "notification":{"title":format!("{name} failed"),"body":error,"level":"error"}});
        self.open_overlay(mods::new_overlay_id(), spec, window, cx);
    }

    /// Runs a command and says what it made or why not. Scripts and agents
    /// (`person: false`) never get a dialog: a missing argument is an error.
    fn run_as(&mut self, name: &str, args: Value, person: bool, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let (name, mut args) = match crate::commands::resolve(name, args) {
            Ok(resolved) => resolved,
            Err(error) => return json!({ "error": error }),
        };
        let name = name.as_str();
        let Some(command) = crate::commands::find(name) else {
            // `<mod>.<command>` goes to that mod's nextCommand().
            if let Some((m, c)) = name.split_once('.')
                // With arguments the mod gets `{"name","args"}` as JSON, else just the name.
                && mods::send_command(m, &if args.as_object().is_some_and(|a| !a.is_empty()) {
                    json!({"name":c,"args":args}).to_string()
                } else {
                    c.to_owned()
                })
            {
                return json!({ "ok": true });
            }
            tracing::warn!("unknown command {name:?}");
            return json!({ "error": format!("unknown command {name:?}: see `canopy commands`; a mod's are <mod>.<command> and need the mod loaded") });
        };
        if let Err(error) = crate::commands::validate_args(command, &args) {
            return json!({ "error": error });
        }
        if !person && let Some(dialog) = self.dialog_named(name, &args) {
            let error = format!("only the user can open the {dialog:?} mod or set its props: it runs the commands its props name");
            if let Some(caller) = self.control_caller.clone() {
                let title = format!("{} was refused {name}", self.terminal_name(&caller));
                self.toast(Toast { title, body: Some(error.clone()), level: Level::Warning, action: Some(("agent.focus".into(), json!({"terminal": caller}))) }, window, cx);
            }
            return json!({ "error": error });
        }
        if !crate::hc::REMOTE_ENABLED && (Self::arg(&args, "machine").is_some_and(|m| !m.is_empty())
            || ["terminal", "space", "pane"].into_iter().any(|key| Self::arg(&args, key).is_some_and(|id| id.contains('/')))
            || (["space.", "tab.", "pane."].into_iter().any(|prefix| name.starts_with(prefix))
                && Self::arg(&args, "id").is_some_and(|id| id.contains('/')))
            || (name == "mod.open" && Self::arg(&args, "name") == Some("machine-add")))
        {
            return json!({"error":crate::hc::REMOTE_PAUSED});
        }
        let canvas_pane = self.has_canvas() && matches!(name,
            "pane.split" | "pane.close" | "pane.zoom" | "pane.go" | "pane.swap" | "pane.resize" | "pane.equalize");
        // pane.go from a mod block starts at the block, not at the terminal block focused before it.
        if !canvas_pane && terminal_block(&self.chrome, self.focused_pane.as_deref()).is_some()
            && needs_model_pane(name, &args)
            && !(name == "pane.go" && self.focused_block.is_some())
        {
            return json!({ "error": "a terminal layout block is focused, not a pane; focus a pane or pass an explicit pane id" });
        }
        // On Home the space's card takes the name in place; inside a space the prompt asks for it.
        if person && name == "space.rename" && self.canvas_state.doc.room.is_none() && args.get("name").is_none_or(Value::is_null) {
            if let Some(id) = Self::owned(&args, "id").filter(|id| self.canvas_state.doc.spaces.iter().any(|s| &s.space == id)) {
                self.rename_canvas(canvas_view::Rename::Space(id), window, cx);
                return json!({"asked":"name"});
            }
        }
        if person && name == "space.new" && args.get("folder").is_none() && Self::arg(&args, "machine").is_none_or(str::is_empty) {
            if !args.is_object() { args = json!({}); }
            args["kind"] = json!("space");
            self.create_canvas(args, person, window, cx);
            return json!({"asked":"space"});
        }
        if person && name == "canvas.pane_open" && args["target"].is_null() {
            if let Some(id) = Self::owned(&args, "pane").or_else(|| self.selected_browser()) {
                if let Err(error) = self.focus_browser_url(&id, cx) { return json!({"error":error}); }
            } else {
                self.ask_url(args, window, cx);
            }
            return json!({"asked":"url"});
        }
        if person && matches!(name, "space.rename" | "tab.rename") && args.get("name").is_none_or(Value::is_null) {
            self.ask_name(name, args, window, cx);
            return json!({ "asked": "name" });
        }
        if let Some(arg) = crate::commands::missing(command, &args) {
            return json!({ "error": format!("{name} needs {arg}") });
        }
        if name == "space.new" {
            let machine = new_space_machine(&args, person, &self.model);
            if !args.is_object() { args = json!({}); }
            args["machine"] = json!(machine);
        }
        if !canvas_pane && matches!(name, "space.new" | "space.close" | "space.rename" | "space.move" | "tab.new" | "tab.close" | "tab.rename" | "tab.move" | "pane.split" | "pane.close" | "pane.swap" | "terminal.keep" | "terminal.park") {
            let node = ["id", "space", "pane"].into_iter().find_map(|k| Self::arg(&args, k));
            let target = node.and_then(|id| self.model.space(id).or_else(|| self.model.space_of(id))).or_else(|| self.model.active_space());
            let machine = if name == "space.new" { Self::arg(&args, "machine") }
                else if name == "terminal.park" { Self::arg(&args, "terminal").and_then(|a| a.split_once('/').map(|(m, _)| m)) }
                else { target.and_then(|s| s.machine.as_deref()) };
            if let Err(error) = self.require_document(machine) { return json!({"error":error}); }
        }
        if name == "layout.resize"
            && let Some(space) = Self::arg(&args, "id").and_then(|id| self.model.space_of(id))
            && let Err(error) = self.require_document(space.machine.as_deref())
        { return json!({"error":error}); }
        self.reply = None;
        if canvas_pane {
            self.canvas_pane_command(name, &args, person, window, cx);
        } else {
            self.dispatch(name, &args, person, window, cx);
        }
        self.flush_documents(false, window, cx);
        self.reply.take().unwrap_or_else(|| json!({ "ok": true }))
    }

    /// The mod this command would open or write to, when it is one that runs what its props name
    /// (mod.json `runs_props`, such as `confirm`). Every way a command makes a mod or sets its
    /// props belongs here. A shipped mod the user edited moves to `<name>-edited`, so that copy
    /// counts too.
    fn dialog_named(&self, name: &str, args: &Value) -> Option<String> {
        let arg = |key: &str| Self::owned(args, key).into_iter().collect::<Vec<_>>();
        let of_kind = |kind: &str| kind.strip_prefix("mod:").map(str::to_owned).into_iter().collect::<Vec<_>>();
        let mods = match name {
            "tab.new" | "pane.split" => arg("mod"),
            "mod.open" => arg("name"),
            "canvas.pane_new" => of_kind(args["kind"].as_str().unwrap_or_default()),
            "canvas.pane_set" => self.canvas_state.doc.panes.iter().find(|p| Some(p.id.as_str()) == args["pane"].as_str())
                .map_or_else(Vec::new, |p| of_kind(p.kind_name())),
            "layout.set" => {
                let mut used = vec![];
                named_mods(&args["layout"], &mut used);
                used
            }
            _ => vec![],
        };
        let runs = |name: &str| self.folders.get(name).is_some_and(|f| f.hint.runs_props);
        mods.into_iter().find(|m| runs(m) || m.split_once("-edited").is_some_and(|(shipped, _)| runs(shipped)))
    }

    /// Asks the person for a new name (space.rename, tab.rename), then runs it with it.
    /// The prompt starts with the name someone gave, empty for an automatic one.
    fn ask_name(&mut self, name: &str, mut args: Value, window: &mut Window, cx: &mut Context<Self>) {
        if !args.is_object() {
            args = json!({});
        }
        let (title, hint, current) = match name {
            "space.rename" => {
                let id = Self::owned(&args, "id").or_else(|| self.model.active.clone());
                let current = id.as_deref().and_then(|i| self.model.space(i)).map(|p| p.name.clone());
                args["id"] = json!(id);
                ("rename space", "empty: named after its folder", current)
            }
            _ => {
                let id = Self::owned(&args, "id").or_else(|| self.model.active_tab().map(|c| c.id.clone()));
                let current = id.as_deref().and_then(|i| self.model.tab(i)).map(|c| c.name.clone());
                args["id"] = json!(id);
                ("rename tab", "empty: its number", current)
            }
        };
        // Once: a second rename press closes the open prompt instead of stacking another.
        if self.overlays.iter().any(|o| o.id == "rename") {
            self.close_overlay("rename", window, cx);
            return;
        }
        let spec = json!({ "mod": "prompt", "kind": "dialog", "width": 380,
            "props": { "title": title, "value": current.as_deref().unwrap_or(""), "hint": hint, "command": { "name": name, "args": args } } });
        self.open_overlay("rename".into(), spec, window, cx);
    }

    /// Asks the person for a web address when Open URL has no pane target.
    fn ask_url(&mut self, args: Value, window: &mut Window, cx: &mut Context<Self>) {
        let spec = json!({ "mod": "prompt", "kind": "dialog", "width": 420, "props": {
            "title": "open a page", "label": "Address", "field": "target", "value": "", "submit": "Open",
            "hint": "localhost:3000 opens over http; other bare names over https", "command": { "name": "canvas.pane_open", "args": args } } });
        self.open_overlay(mods::new_overlay_id(), spec, window, cx);
    }

    fn dispatch(&mut self, name: &str, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        let active_ctx = self.model.active_tab().map(|c| c.id.clone());
        match name {
            name if canvas_view::ui_commands::NAMES.contains(&name) => self.ui_command(name, a, person, window, cx),
            "panel.close" | "canvas.tab" if !person && self.canvas_state.file_path().is_some_and(|path| self.canvas_state.dirty.contains_key(path)) => {
                return self.fail("Save or discard the open Source draft first.");
            }
            "canvas.zoom_in" | "canvas.zoom_out" | "canvas.zoom_reset" | "canvas.fit" | "canvas.fit_all" | "panel.close" | "view.agents" | "view.all" | "view.terminals" => { self.canvas_command(name, window, cx); }
            "canvas.mode" | "canvas.leave" | "canvas.enter" | "canvas.go" | "canvas.space" | "canvas.switch" | "canvas.home" | "canvas.select_all" | "canvas.connect" | "canvas.nudge" | "canvas.new" | "canvas.agents" => return self.canvas_keyboard(name, a, person, window, cx),
            "canvas.arrange" => self.arrange_canvas(a, window, cx),
            "canvas.expect" => self.expect(a, window, cx),
            "ui.look" | "ui.press" => self.ui_test_command(name, a, window, cx),
            "canvas.tab" => {
                let n = a["index"].as_u64().unwrap_or(0) as usize;
                // A number key without a tab does nothing; an agent hears about it.
                if !self.show_tab(n, window, cx) && !person { return self.fail(format!("no tab {n}")); }
            }
            "canvas.tile" => self.group_panes(window, cx),
            "canvas.ungroup" => self.ungroup(a, window, cx),
            "canvas.pane_lease" | "canvas.pane_release" | "verify.report" => self.verify_command(name, a, window, cx),
            "agent.ask" => self.agent_ask(a, window, cx),
            "agent.answer" => {
                if person { self.agent_answer(a, window, cx) } else { self.fail("only the user can answer an agent's question") }
            }
            "canvas.pane_list" | "group.set" | "group.tile" | "orchestrator.set" | "orchestrator.clear" | "orchestrator.run" | "config.get" | "config.set" | "agent.changes" | "agent.stop" | "agent.send" | "agent.check" => self.orchestrator_command(name, a, person, window, cx),
            "canvas.draw" | "canvas.drawing_image" | "canvas.drawing_rename" | "canvas.drawing_remove" => self.drawing_command(name, a, window, cx),
            "app.propose" | "app.propose_undo" => self.propose_command(name, a, window, cx),
            "chat.hello" | "chat.send" | "chat.stop" | "chat.approve" | "chat.brain" | "chat.model" | "chat.effort" | "chat.project" | "chat.start_over" | "chat.terminal" | "chat.apply_now" | "chat.memory" | "chat.instructions" | "chat.api_key" | "chat.api_key_remove" | "chat.undo" | "chat.answer" | "chat.toggle" => {
                if person { self.chat_command(name, a, window, cx) } else { self.fail("only the person can use the chat") }
            }
            "voice.toggle" | "voice.setup" | "voice.status" | "voice.key" | "voice.key_remove" | "voice.download" => {
                if !person { self.fail("only the user can use the microphone and set up voice") }
                else if name == "voice.toggle" { self.voice_toggle(window, cx) }
                else if name == "voice.setup" { self.voice_setup(window, cx) }
                else { self.voice_command(name, a, window, cx) }
            }
            "memory.refresh" | "memory.forget" | "memory.review" => {
                if person { self.memory_command(name, a, window, cx) } else { self.fail("only the person can change memory here") }
            }
            "canvas.undo" => self.undo_canvas(window, cx),
            "canvas.equalize" => self.equalize_panes(window, cx),
            "canvas.sync" => self.toggle_sync(window, cx),
            "canvas.front" | "canvas.back" => self.stack_panes(name == "canvas.front", a["terminal"].as_str(), window, cx),
            "wire.connect" | "wire.remove" => self.wire_command(name, a, cx),
            "usage.refresh" => self.refresh_usage_popup(window, cx),
            "usage.open" => self.toggle_tool_popup(canvas_view::USAGE_POPUP, window, cx),
            "quick_commands.open" => self.toggle_tool_popup(canvas_view::QUICK_POPUP, window, cx),
            "canvas.resume" => if person { self.resume_canvas_agent(a, window, cx) } else { self.fail("only the person can resume a session") },
            // The dialogs hand back lists of panes, notes among them: only the person may close those.
            "canvas.close" if !person && self.written_pane(&a["panes"]).is_some() => {
                let id = self.written_pane(&a["panes"]).unwrap_or_default();
                self.fail(format!("pane {id} holds text the person wrote: only they can close it. Nothing was closed."))
            }
            "canvas.close" => self.close_canvas_cell(a, window, cx),
            "canvas.close_focused" => if person { self.close_focused(window, cx) } else { self.fail("only the person can close the focused pane") },
            "canvas.note_new" => {
                let mut args = json!({"kind":"mod:note"});
                if let Some(point) = a.get("point") { args["point"] = point.clone(); }
                self.pane_command("canvas.pane_new", &args, person, window, cx);
            }
            "canvas.pane_new" | "canvas.pane_set" | "canvas.pane_read" | "canvas.pane_shot" | "canvas.pane_open" | "canvas.pane_pin" | "canvas.pane_dock" | "canvas.pane_comment_add" | "canvas.pane_comment_send" | "canvas.pane_comment_target" | "canvas.comments_target" => self.pane_command(name, a, person, window, cx),
            "plan.show" => self.plan_show(a, person, window, cx),
            "plan.decide" => self.plan_decide(a, person, window, cx),
            "plan.changes" => self.plan_changes(a, person, cx),
            "quote.send" => self.quote_send(a, person, window, cx),
            "canvas.browser_annotate" | "canvas.sim_annotate" | "canvas.annotate_send" | "canvas.annotate_action" => self.annotation_command(name, a, window, cx),
            "canvas.browser_back" | "canvas.browser_forward" | "canvas.browser_reload" | "canvas.browser_home" | "canvas.browser_pick" | "canvas.browser_shot" | "canvas.browser_external"
            | "canvas.browser_copy" | "canvas.browser_viewport" | "canvas.browser_expand" | "canvas.browser_pop"
            | "canvas.browser_cookies" | "canvas.browser_links" | "canvas.browser_clear" | "canvas.browser_inspect" | "canvas.browser_open_file" | "canvas.browser_allow_folder"
            | "canvas.browser_tab_new" | "canvas.browser_tab_select" | "canvas.browser_tab_close" => self.browser_command(name, a, person, window, cx),
            "canvas.visual_versions" | "canvas.visual_show" | "canvas.visual_restore" | "canvas.visual_open_outside" | "canvas.visual_seen" => self.visual_command(name, a, window, cx),
            name if name.starts_with("canvas.sim_") => self.sim_command(name, a, person, window, cx),
            "canvas.pane_quote" => {
                if !self.quote_pdf_selection(window, cx) { self.quote_image(window, cx); }
            }
            "canvas.pdf_copy_selection" | "canvas.pdf_find" | "canvas.pdf_highlight" | "canvas.pdf_prev" | "canvas.pdf_next" | "canvas.pdf_zoom_out" | "canvas.pdf_zoom_reset" | "canvas.pdf_zoom_in" | "canvas.pdf_clear" => self.pdf_command(name, a["pane"].as_str(), window, cx),
            "app.menu" => {
                let Some(target) = crate::app_menu::popup(&self.canvas_state.doc.view, a["group"].as_str()) else {
                    return self.fail("Unknown main menu group");
                };
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                let anchor = self.main_menu_anchor();
                #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
                let anchor = None;
                self.open_menu(MenuTab::Primary, target, anchor, window, cx);
            }
            "panel.open" => {
                let Some(addr)=Self::arg(a,"terminal").filter(|a|self.live.contains_key(*a)) else {return self.fail("no running terminal")};
                if self.canvas_state.popped.contains_key(addr) { self.pop_canvas(addr.to_owned(), false, window, cx); return; }
                self.expand_canvas_cell(a, person, window, cx);
            }
            "canvas.expand" => self.expand_canvas_cell(a, person, window, cx),
            "panel.pop_out" | "panel.bring_back" => {
                let selected = self.canvas_state.selected.last().cloned();
                if let Some(addr) = Self::owned(a, "terminal").or(selected) {
                    self.pop_canvas(addr, name == "panel.bring_back", window, cx);
                }
            }
            "panel.select_tab" => {
                if let (Some(id), Some(path)) = (a["space"].as_str(), a["path"].as_str()) {
                    if self.canvas_state.active_dock_space() == Some(id)
                        && self.canvas_state.file_path().map(String::as_str) == Some(path)
                    { return; }
                    if !person && self.canvas_state.file_path().is_some_and(|file| self.canvas_state.dirty.contains_key(file)) {
                        return self.fail("Save or discard the open Source draft first.");
                    }
                    self.change_panel(canvas_view::PanelChange::SelectInSpace { space: id.to_owned(), path: path.to_owned() }, window, cx);
                }
            }
            "panel.show" => {
                if !person && self.canvas_state.file_path().is_some_and(|file| self.canvas_state.dirty.contains_key(file)) {
                    return self.fail("Save or discard the open Source draft first.");
                }
                // `mod:<kind>` names a pane by what it is; anything else is a tab as canvas.json writes it.
                match a["tab"].as_str() {
                    Some(kind) if kind.starts_with("mod:") => self.show_dock(kind, window, cx),
                    _ => match serde_json::from_value::<crate::canvas::PanelTab>(a["tab"].clone()) {
                        Ok(tab) => self.select_panel_tab(tab, window, cx),
                        Err(_) => self.fail("panel.show: tab must be a file path, pane:<id> or mod:<kind>"),
                    },
                }
            }
            "panel.close_tab" => {
                if !person { return self.fail("only the person can close a file tab"); }
                if let Some(id) = a["pane"].as_str() {
                    let Some(tab) = self.canvas_state.doc.panel.tabs.iter().find(|saved| saved.pane_id().is_some_and(|p| p == id)).cloned() else { return self.fail(format!("pane {id} has no tab")) };
                    self.close_panel_tab(&tab, window, cx);
                } else if let Some(path) = a["path"].as_str() {
                    let tab = canvas::PanelTab::doc(path.to_owned());
                    let state = &mut self.canvas_state;
                    let Some(saved) = state.doc.panel.tabs.iter().find(|saved| **saved == tab).cloned() else { return };
                    if a["confirmed"] == true && let Some(generation) = state.dirty.get(path) {
                        // The draft changed after the dialog opened, so the person has not seen this one.
                        if a["generation"].as_u64() != Some(*generation) { return; }
                        state.dirty.remove(path);
                        if saved.pane_id().is_none() { state.doc.panel.file_spaces.remove(path); }
                    }
                    self.close_panel_tab(&saved, window, cx);
                }
            }
            "file.mode" => self.file_mode_command(a, window, cx),
            "panel.to_canvas" => self.panel_to_canvas(window, cx),
            "panel.tree" => {
                let hidden = !a["on"].as_bool().unwrap_or(self.canvas_state.doc.panel.tree_hidden);
                if person && !hidden && !self.files_fit(window) {
                    return self.command_error("Files", "Make the window wider, or the orchestrator narrower, to show the files", window, cx);
                }
                let state = &mut self.canvas_state;
                state.doc.panel.tree_hidden = hidden;
                self.canvas_changed(cx);
                self.sync(window, cx);
                cx.notify();
            }
            "files.branch_switch" => self.switch_files_branch(a, window, cx),
            "files.branch_open" => self.open_branch_file(a, window, cx),
            "file.copy_path" => match a["path"].as_str() {
                Some(path) => {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(path.to_owned()));
                    self.toast(Toast { title: "Path copied".into(), body: None, level: Level::Success, action: None }, window, cx);
                }
                None => self.fail("file.copy_path requires a path"),
            },
            "files.auto_save" => match a["on"].as_bool() {
                Some(on) => mods::set_shared("files.auto_save".into(), json!(on)),
                None => self.fail("files.auto_save requires a boolean on"),
            },
            "panel.editor" if !person && (a["dirty"].is_boolean() || a["plan_edit"].is_number() || a["done"] == true) => return self.fail("only the editor can report a save or unsaved changes"),
            "panel.editor" => self.panel_editor(a, window, cx),
            "file.rename" => self.file_operation(crate::file_ops::Operation::Rename, a, window, cx),
            "file.copy" => self.file_operation(crate::file_ops::Operation::Copy, a, window, cx),
            "file.move" => self.file_operation(crate::file_ops::Operation::Move, a, window, cx),
            "file.mkdir" => self.file_operation(crate::file_ops::Operation::Mkdir, a, window, cx),
            "file.new" => self.file_operation(crate::file_ops::Operation::New, a, window, cx),
            "file.trash" => self.file_operation(crate::file_ops::Operation::Trash, a, window, cx),
            "file.reveal" => self.file_operation(crate::file_ops::Operation::Reveal, a, window, cx),
            "file.open" => self.file_operation(crate::file_ops::Operation::Open, a, window, cx),
            "app.open_config" => self.open_preview(json!({"path": crate::config::path()}), person, window, cx),
            "preview.external" => self.open_in_preview(a, window, cx),
            "preview.open" => self.open_preview(a.clone(), person, window, cx),
            "canvas.hand" => {
                self.canvas_state.hand = a["on"].as_bool().unwrap_or(!self.canvas_state.hand);
                if mods::publish_window(self.window_json(window)) { self.refresh_snapshot_mods(cx); }
                cx.notify();
            }
            "canvas.create" => {
                self.create_canvas(a.clone(), person, window, cx);
            }
            "canvas.space_style" => {
                let Some(color) = Self::arg(a, "color").and_then(canvas::Hue::from_name) else { return self.fail("invalid space color") };
                let Some(space) = Self::arg(a, "id").and_then(|id| self.canvas_state.doc.spaces.iter_mut().find(|s| s.space == id)) else { return self.fail("no such canvas space") };
                space.color = color;
                self.canvas_changed(cx);
            }
            "canvas.pane_color" | "canvas.pane_color_next" => {
                let doc = &mut self.canvas_state.doc;
                let Some(index) = Self::arg(a, "pane").and_then(|id| doc.panes.iter().position(|p| p.id == id)) else { return self.fail("no such canvas pane") };
                let color = if name == "canvas.pane_color_next" {
                    let Some(color) = doc.suggest_pane_color(index) else { return self.fail("No unused pane color") };
                    Some(color)
                } else if a["color"].is_null() {
                    None
                } else {
                    let Some(color) = Self::arg(a, "color").and_then(canvas::Hue::parse) else { return self.fail("Choose a named color or enter a hex color such as #3a78e8") };
                    Some(color)
                };
                if name == "canvas.pane_color"
                    && let Some(color @ canvas::Hue::Hex(_)) = color
                    && !doc.pane_palette.contains(&color)
                {
                    doc.pane_palette.push(color);
                }
                doc.panes[index].color = color;
                self.canvas_changed(cx);
            }
            // ---- spaces
            "space.new" => {
                let name = Self::arg(a, "name").unwrap_or_default();
                let r = self.new_space(name, Self::owned(a, "folder"), Self::arg(a, "tab"), Self::argv(a), Self::arg(a, "task"), Self::owned(a, "machine").filter(|m| !m.is_empty()), window);
                self.answer(r);
            }
            "space.close" => {
                let Some(id) = Self::owned(a, "id").or_else(|| self.model.active.clone()) else { return self.fail("no space to close") };
                let boxed: Vec<_> = self.canvas_state.doc.panes.iter().filter(|p| p.boxed() && p.space.as_deref() == Some(id.as_str())).map(|p| p.id.clone()).collect();
                let Some(p) = self.model.space(&id) else { return self.fail(format!("no space {id:?}")) };
                // Its notes close with it, and only the person may delete their text.
                if !person && let Some(pane) = self.written_pane(&json!(boxed)) {
                    return self.fail(format!("pane {pane} holds text the person wrote: only they can close its space. Nothing was closed."));
                }
                let space_name = self.model.space_name(p, &home());
                if let Some(path) = self.unsaved_only_in(&id) {
                    let name = Path::new(&path).file_name().unwrap_or_default().to_string_lossy();
                    self.toast(Toast { title: format!("Save or discard {name} before closing {space_name}"), body: None, level: Level::Warning,
                        action: Some(("panel.select_tab".into(), json!({"space": id, "path": path}))) }, window, cx);
                    return;
                }
                if self.refuse_to_close_drafts(&boxed) { return; }
                let p = self.model.space(&id).unwrap();
                if a.get("confirmed").and_then(Value::as_bool) != Some(true) {
                    if !person {
                        return self.fail("space.close ends its terminals: pass confirmed: true");
                    }
                    let panes: usize = p.tabs.iter().map(|c| c.root.panes().len()).sum();
                    let detail = format!("{} and its {panes} terminal{} close. This cannot be undone.", self.model.space_name(p, &home()), if panes == 1 { "" } else { "s" });
                    self.confirm("Delete space?", &detail, "Delete", "space.close", json!({ "id": id, "confirmed": true }), window, cx);
                    return;
                }
                self.close_space_files(&id, window, cx);
                let addrs = self.model.remove_space(&id);
                self.kill(&addrs, cx);
                // Terminals went with the space; its file, browser and other boxed panes stay on the canvas document, so close them too (this tears down browser pages).
                if !boxed.is_empty() { self.close_boxed_panes(&boxed, cx); }
            }
            "space.rename" => {
                let Some(id) = Self::owned(a, "id").or_else(|| self.model.active.clone()) else { return self.fail("no space to rename") };
                let Some(name) = Self::arg(a, "name") else { return self.fail("space.rename needs name (empty: automatic)") };
                let Some(p) = self.model.space_mut(&id) else { return self.fail(format!("no space {id:?}")) };
                p.name = name.trim().to_owned();
            }
            "space.move" => {
                let (Some(id), Some(i)) = (Self::arg(a, "id"), a.get("index").and_then(Value::as_u64)) else { return self.fail("space.move needs id and index") };
                if !self.model.move_space(id, i as usize) { return self.fail(format!("no space {id:?}")); }
            }
            "space.select" => {
                let id = Self::owned(a, "id").or_else(|| {
                    let i = a.get("index").and_then(Value::as_u64)? as usize;
                    self.model.spaces.get(i.checked_sub(1)?).map(|p| p.id.clone())
                });
                match id.filter(|id| self.model.space(id).is_some()) {
                    Some(id) if self.has_canvas() && self.model.space(&id).is_some_and(|space| !canvas_view::root_space(space)) => {
                        self.go_room(Some(id), window, cx);
                        return;
                    }
                    Some(id) => self.model.active = Some(id),
                    None => return self.fail("no such space"),
                }
            }
            "space.next" | "space.prev" => {
                let n = self.model.spaces.len();
                if let Some(i) = self.model.active_index().filter(|_| n > 0) {
                    let j = if name == "space.next" { (i + 1) % n } else { (i + n - 1) % n };
                    let id = self.model.spaces[j].id.clone();
                    if self.has_canvas() && !canvas_view::root_space(&self.model.spaces[j]) {
                        self.go_room(Some(id), window, cx);
                        return;
                    }
                    self.model.active = Some(id);
                }
            }
            // ---- tabs
            "tab.new" => {
                let name = Self::arg(a, "name").unwrap_or_default();
                let r = match Self::owned(a, "mod") {
                    Some(m) => self.new_mod_tab(Self::owned(a, "space"), name, m, a.get("props").cloned().unwrap_or(Value::Null)),
                    // A person's new tab with no space open starts one, as space.new does.
                    None if person && a.get("space").is_none() && self.model.active_space().is_none() => {
                        self.new_space(if self.has_canvas() {"Canvas"} else {""}, Self::owned(a, "folder"), Some(name), Self::argv(a), Self::arg(a, "task"), None, window)
                    }
                    None => self.new_tab(Self::owned(a, "space"), name, Self::owned(a, "folder"), Self::argv(a), Self::arg(a, "task"), window),
                };
                self.answer(r);
            }
            "tab.close" => {
                let Some(id) = Self::owned(a, "id").or(active_ctx) else { return self.fail("no tab to close") };
                let Some(p) = self.model.space_of(&id) else { return self.fail(format!("no tab {id:?}")) };
                // The space stays open without terminals, but ending its last ones needs a yes.
                let last = (p.tabs.len() == 1).then(|| crate::model::addresses(&p.tabs[0].root).len()).filter(|n| *n > 0);
                if let Some(n) = last && a.get("confirmed").and_then(Value::as_bool) != Some(true) {
                    if !person {
                        return self.fail("tab.close ends the last terminals of its space: pass confirmed: true");
                    }
                    let detail = format!("The last {} in {} end{}. The space stays open. This cannot be undone.",
                        if n == 1 { "terminal".to_owned() } else { format!("{n} terminals") }, self.model.space_name(p, &home()), if n == 1 { "s" } else { "" });
                    self.confirm("Close terminals?", &detail, "Close", "tab.close", json!({ "id": id, "confirmed": true }), window, cx);
                    return;
                }
                let (addrs, _) = self.model.remove_tab(&id, true);
                self.kill(&addrs, cx);
            }
            "tab.rename" => {
                let Some(id) = Self::owned(a, "id").or(active_ctx) else { return self.fail("no tab to rename") };
                let Some(name) = Self::arg(a, "name") else { return self.fail("tab.rename needs name (empty: its number)") };
                // A terminal or pane id names the tab it is in.
                let id = match self.model.tab(&id) {
                    Some(_) => id,
                    None => self.model.tab_of(&self.model.pane_of(&id).unwrap_or_else(|| id.clone())).map_or(id, |t| t.id.clone()),
                };
                let Some(c) = self.model.tab_mut(&id) else { return self.fail(format!("no tab {id:?}")) };
                c.name = name.trim().to_owned();
            }
            "tab.move" => {
                let (Some(id), Some(i)) = (Self::arg(a, "id"), a.get("index").and_then(Value::as_u64)) else { return self.fail("tab.move needs id and index") };
                let Some(pid) = self.model.space_of(id).map(|p| p.id.clone()) else { return self.fail(format!("no tab {id:?}")) };
                let p = self.model.space_mut(&pid).unwrap();
                let from = p.tabs.iter().position(|c| c.id == id).unwrap();
                let c = p.tabs.remove(from);
                let to = (i as usize).saturating_sub(1).min(p.tabs.len());
                p.tabs.insert(to, c);
            }
            "tab.settle" | "tab.unsettle" => {
                let Some(id) = Self::owned(a, "id").or(active_ctx) else { return self.fail("no tab") };
                let found = if name == "tab.settle" { self.model.settle(&id, model::now_ms()) } else { self.model.tab(&id).is_some() && { self.model.unsettle(&id); true } };
                if !found {
                    return self.fail(format!("no tab {id:?}"));
                }
            }
            "tab.select" => {
                // By position among the tabs the lists show (settled ones are put away).
                let id = Self::owned(a, "id").or_else(|| {
                    let i = a.get("index").and_then(Value::as_u64)? as usize;
                    self.model.active_space()?.tabs.iter().filter(|c| c.settled.is_none()).nth(i.checked_sub(1)?).map(|c| c.id.clone())
                });
                if !id.is_some_and(|id| self.model.select_tab(&id)) {
                    return self.fail("no such tab");
                }
            }
            "tab.next" | "tab.prev" => {
                if let Some(p) = self.model.active_space()
                    && let Some(i) = active_ctx.as_ref().and_then(|c| p.tabs.iter().position(|x| x.id == *c))
                {
                    let n = p.tabs.len();
                    let step = |k: usize| if name == "tab.next" { (i + k) % n } else { (i + n * k - k) % n };
                    if let Some(id) = (1..n).map(|k| &p.tabs[step(k)]).find(|c| c.settled.is_none()).map(|c| c.id.clone()) {
                        self.model.select_tab(&id);
                    }
                }
            }
            // ---- panes
            "pane.resize" | "pane.equalize" => return self.fail(format!("{name} requires tile view")),
            "pane.split" => {
                let axis = match Self::arg(a, "direction") {
                    Some("right") => Axis::Row,
                    Some("down") => Axis::Column,
                    other => return self.fail(format!("pane.split direction is \"right\" or \"down\", not {other:?}")),
                };
                let r = match Self::owned(a, "mod") {
                    Some(name) => self.split_mod(Self::owned(a, "pane"), axis, name, a.get("props").cloned().unwrap_or(Value::Null)),
                    None => self.split(Self::owned(a, "pane"), axis, Self::argv(a), None, window),
                };
                self.answer(r);
            }
            "pane.close" => {
                let Some(pane) = Self::owned(a, "pane").or_else(|| self.model.focused_pane()) else { return self.fail("no pane to close") };
                let Some(c) = self.model.tab_of(&pane) else { return self.fail(format!("no pane {pane:?}")) };
                if c.root.find(&pane).is_some_and(|n| !n.closable()) {
                    return;
                }
                if c.root.panes().len() == 1 {
                    let id = c.id.clone();
                    return self.dispatch("tab.close", &json!({ "id": id }), person, window, cx);
                }
                let addr = self.model.address_of(&pane);
                self.model.remove_pane(&pane, self.has_canvas());
                self.kill(&addr.into_iter().collect::<Vec<_>>(), cx);
            }
            "pane.zoom" => {
                let pane = Self::owned(a, "pane").or_else(|| self.model.focused_pane());
                if let Some(pane) = pane
                    && let Some(ctx) = self.model.tab_of(&pane).map(|c| c.id.clone())
                    && let Some(c) = self.model.tab_mut(&ctx)
                    && c.root.panes().len() > 1
                {
                    c.zoomed = if c.zoomed.as_deref() == Some(pane.as_str()) { None } else { Some(pane) };
                }
            }
            "pane.focus" => {
                // A boxed canvas pane (file, browser, mod...): go to its place, select it, bring it into view.
                if let Some(id) = Self::owned(a, "pane") && let Some(space) = self.canvas_state.doc.panes.iter().find(|p| p.id == id && p.boxed()).map(|p| p.space.clone()) {
                    if person { self.uncover_orchestrator(window, cx); }
                    self.go_room(space, window, cx);
                    self.canvas_state.selected = vec![id.clone()];
                    if person && !self.canvas_state.doc.docked(&id) { self.show_canvas(window, cx); }
                    if self.canvas_state.doc.docked(&id) {
                        self.select_panel_tab(crate::canvas::PanelTab::Pane(id), window, cx);
                    } else {
                        self.reveal_pane(&id, window, cx);
                    }
                    cx.notify();
                    return;
                }
                // A terminal's canvas pane goes by its address, so `pane` may name either (a helper
                // card, a toast): go to it as `agent.focus` does.
                if let Some(id) = Self::owned(a, "pane") && self.model.pane_of(&id).is_some() && self.canvas_state.doc.panes.iter().any(|p| p.id == id) {
                    // Asked by the user: not left under the orchestrator they clicked in, or behind a tab.
                    if person { self.uncover_orchestrator(window, cx); self.show_canvas(window, cx); }
                    self.focus_agent(&id);
                    if self.has_canvas() { self.enter_canvas_agent(id, window, cx); }
                    return;
                }
                if Self::arg(a, "pane").is_none()
                    && let Some(terminal) = Self::arg(a, "terminal")
                    && let Some(block) = self.chrome.visible_blocks().into_iter().find(|n| n.terminal() == Some(terminal))
                {
                    let id = block.id.clone();
                    self.focused_block = None;
                    self.focused_pane = Some(id.clone());
                    self.synced_model_pane = self.model.focused_pane();
                    if !self.overlays.iter().any(|o| o.kind.modal_keys()) && let Some(f) = self.pane_focus(&id, cx) {
                        f.focus(window, cx);
                    }
                    self.publish(cx);
                    cx.notify();
                    return;
                }
                let pane = Self::owned(a, "pane").map(|p| self.model.pane_of(&p).unwrap_or(p)).or_else(|| Self::arg(a, "terminal").and_then(|t| self.model.pane_of(t)));
                let Some(p) = pane.filter(|p| self.model.tab_of(p).is_some()) else {
                    // A helper that ended has no pane left: say which one.
                    let ended = Self::arg(a, "pane").and_then(|id| self.chat.helpers().into_iter().find(|(t, _)| t == id));
                    return self.fail(ended.map_or_else(|| "no such pane".into(), |(_, name)| format!("{name} has ended")));
                };
                self.focused_block = None;
                self.model.focus_pane(&p);
                self.focused_pane = None;
                self.agent = self.model.address_of(&p);
                self.swapped.remove(&p);
            }
            "pane.go" => {
                let dir = Self::arg(a, "direction").unwrap_or_default();
                if !matches!(dir, "left" | "right" | "up" | "down") {
                    return self.fail(format!("{name} direction is left, right, up or down, not {dir:?}"));
                }
                return self.go(dir, window, cx);
            }
            "pane.swap" => {
                let by = match swap_by(a) {
                    Ok(by) => by,
                    Err(e) => return self.fail(e),
                };
                let explicit = Self::arg(a, "pane").is_some();
                let pane = Self::owned(a, "pane").or_else(|| self.model.focused_pane());
                let r = match (by, pane) {
                    (SwapBy::Direction(dir), Some(pane)) => self.swap_pane(&pane, explicit, dir),
                    (SwapBy::Direction(_), None) => Ok(()),
                    (SwapBy::Target(target), Some(pane)) => self.model.swap_panes(&pane, target),
                    (SwapBy::Target(_), None) => Err("no pane to swap".into()),
                };
                if let Err(e) = r {
                    return self.fail(e);
                }
            }
            // ---- terminals
            "terminal.open" => {
                let argv = Self::argv(a);
                let r = match Self::arg(a, "place").unwrap_or("tab") {
                    "right" => self.split(None, Axis::Row, argv, Self::owned(a, "folder"), window),
                    "down" => self.split(None, Axis::Column, argv, Self::owned(a, "folder"), window),
                    _ => {
                        let name = Self::owned(a, "name")
                            .or_else(|| argv.as_ref().and_then(|v| v.first()).map(|p| p.rsplit('/').next().unwrap_or(p).to_owned()))
                            .unwrap_or_else(|| "shell".into());
                        if self.has_canvas() && self.model.active_space().is_none() {self.new_space("Canvas",Self::owned(a,"folder").or_else(||Some(home())),Some(&name),argv,None,None,window)} else {self.new_tab(None, &name, Self::owned(a, "folder"), argv, None, window)}
                    }
                };
                self.answer(r);
            }
            "terminal.keep" => {
                let r = self.keep_terminal(Self::arg(a, "terminal").unwrap_or_default(), Self::arg(a, "place").unwrap_or("tab"), window, cx);
                self.answer(r);
            }
            "terminal.park" => {
                let r = self.park_terminal(Self::arg(a, "terminal").unwrap_or_default(), window, cx);
                self.answer(r);
            }
            "terminal.pin" => {
                let Some(pinned) = a.get("pinned").and_then(Value::as_bool) else { return self.fail("terminal.pin pinned is true or false") };
                let t = Self::arg(a, "terminal").unwrap_or_default().to_owned();
                if !self.live.contains_key(&t) {
                    return self.fail(format!("no running terminal {t:?}"));
                }
                let core = self.core.clone();
                let params = json!({ "terminal": t, "labels": { "herdr.pinned": if pinned { "1" } else { "" } } });
                cx.background_executor()
                    .spawn(async move {
                        if let Err(e) = core.call("terminal.label", params) {
                            tracing::warn!("pin label: {e:#}");
                        }
                    })
                    .detach();
            }
            "terminal.kill" => {
                let t = Self::arg(a, "terminal").unwrap_or_default();
                if !self.live.contains_key(t) {
                    return self.fail(format!("no running terminal {t:?}"));
                }
                self.kill(&[t.to_owned()], cx);
            }
            "terminal.peek" => {
                let t = Self::arg(a, "terminal").unwrap_or_default();
                if !self.live.contains_key(t) {
                    return self.fail(format!("no running terminal {t:?}"));
                }
                self.peek_terminal(t, window, cx);
            }
            "terminal.show" => {
                let pane = Self::owned(a, "pane").or_else(|| self.model.focused_pane());
                let target = Self::arg(a, "terminal").filter(|t| self.live.contains_key(*t)).map(str::to_owned);
                if let Some(p) = pane {
                    match target {
                        // One with a pane of its own is shown there.
                        Some(t) if let Some(own) = self.model.pane_of(&t) => {
                            self.swapped.remove(&p);
                            self.model.focus_pane(&own);
                        }
                        Some(t) => {
                            self.swapped.insert(p.clone(), t);
                            self.model.focus_pane(&p);
                        }
                        None => {
                            self.swapped.remove(&p);
                        }
                    }
                    self.focused_pane = None;
                }
            }
            "terminal.search" => {
                let Some(t) = self.focused_terminal(window, cx) else { return self.fail("no focused terminal to search") };
                t.view.update(cx, |view, cx| view.open_search(window, cx));
                return;
            }
            "file.find" => {
                if person { self.find_command(a, window, cx) } else { return self.fail("only the person can open find") }
            }
            "terminal.paste" if self.panel_paste_focus.is_focused(window) => {
                self.paste_open_file(window, cx);
                return;
            }
            "terminal.copy" | "terminal.paste" | "terminal.paste_image" => {
                if let Some(t) = self.focused_terminal(window, cx) {
                    t.view.update(cx, |v, cx| match name {
                        "terminal.paste" => v.paste(cx),
                        "terminal.paste_image" => v.paste_image(cx),
                        // A command, not a key: copy and leave the selection.
                        _ => { let _ = v.copy(cx); }
                    });
                }
                return;
            }
            "terminal.select_all" => {
                let view = match Self::owned(a, "terminal") {
                    Some(address) => self.shown_terminal_view(&address, window, cx),
                    None => self.focused_terminal(window, cx).map(|t| t.view.clone()).ok_or_else(|| "no focused terminal to select".into()),
                };
                match view {
                    Ok(view) => view.update(cx, |view, cx| view.select_all(cx)),
                    Err(error) => self.fail(error),
                }
                return;
            }
            "terminal.scroll" => {
                if let Err(error) = self.scroll_terminal(a, window, cx) {
                    self.fail(error);
                }
            }
            "pane.notify" => self.pane_notify(a, window, cx),
            // ---- agents
            "agent.focus" => {
                let t = Self::arg(a, "terminal").unwrap_or_default().to_owned();
                if !self.live.contains_key(&t) {
                    return self.fail(format!("no running terminal {t:?}"));
                }
                // A toast's jump: not left under the orchestrator, or behind a tab.
                if person { self.uncover_orchestrator(window, cx); self.show_canvas(window, cx); }
                self.focus_agent(&t);
                if self.has_canvas() {
                    self.enter_canvas_agent(t, window, cx);
                }
            }
            "agent.next" | "agent.prev" => {
                let order = self.agent_order();
                if order.is_empty() {
                    return;
                }
                let current = self.shown_agent().map(|a| self.root_agent(&a));
                let n = order.len();
                let next = match current.and_then(|c| order.iter().position(|a| *a == c)) {
                    Some(i) if name == "agent.next" => (i + 1) % n,
                    Some(i) => (i + n - 1) % n,
                    None if name == "agent.next" => 0,
                    None => n - 1,
                };
                let addr = order[next].clone();
                self.focus_agent(&addr);
            }
            // ---- layout
            "layout.switch" => {
                self.switch_layout(Self::arg(a, "name"), window, cx);
                return;
            }
            "layout.clone" => {
                self.save();
                let name = Self::owned(a, "name").unwrap_or_else(|| self.layout_name.clone());
                let to = Self::owned(a, "as").unwrap_or_else(|| format!("{name}-copy"));
                if let Err(e) = clone_layout(&name, &to) {
                    return self.fail(format!("cannot clone layout: {e}"));
                }
                self.switch_layout(Some(&to), window, cx);
                return;
            }
            "mod.clone" => {
                let name = Self::arg(a, "name").unwrap_or_default();
                let to = Self::owned(a, "as").unwrap_or_else(|| format!("{name}-copy"));
                if let Err(e) = mods::clone_mod(name, &to) {
                    return self.fail(format!("cannot clone mod: {e}"));
                }
                self.folders = mods::scan().into_iter().map(|f| (f.id.clone(), f)).collect();
            }
            "layout.set" if shipped_layouts().contains(&self.layout_name.as_str()) => {
                let n = match serde_json::from_value::<Node>(a.get("layout").cloned().unwrap_or_default()) {
                    Ok(n) => n,
                    Err(e) => return self.fail(format!("layout: {e}")),
                };
                if layout_sync::without_clicks(&self.chrome, &n) != self.chrome {
                    return self.fail("Only supported click/look fields can change on Canopy's own layouts: clone one for other changes");
                }
                let mut state = layout_sync::State::between(&self.file_chrome, &n);
                if n.look.theme == self.chrome.look.theme {
                    state.theme = self.picked_theme.clone();
                }
                self.chrome = self.file_chrome.clone();
                state.apply(&mut self.chrome);
                self.picked_theme = state.theme;
                self.apply_look(window, cx);
            }
            // A deliberate edit: the file becomes this tree, clicks start over.
            "layout.set" => match serde_json::from_value::<Node>(a.get("layout").cloned().unwrap_or_default()) {
                Ok(mut n) => {
                    fill_ids(&mut n, &mut self.model);
                    let text = layout_sync::text_of(&n);
                    if !write_atomic(&layout_path(&self.layout_name), &text) {
                        return self.fail(format!("cannot write layouts/{}.json", self.layout_name));
                    }
                    self.written_layout = text;
                    self.layout_file_ok = true;
                    self.file_chrome = n.clone();
                    self.chrome = n;
                    self.picked_theme = None;
                    self.write_state(&layout_sync::State::default());
                    self.apply_look(window, cx);
                }
                Err(e) => return self.fail(format!("layout: {e}")),
            },
            "layout.toggle" | "layout.show" | "layout.hide" => {
                let id = Self::arg(a, "id").unwrap_or_default();
                let Some(n) = self.chrome.find_mut(id) else { return self.fail(format!("no node {id:?} in the shown layout")) };
                n.hidden = match name {
                    "layout.toggle" => !n.hidden,
                    "layout.show" => false,
                    _ => true,
                };
            }
            "layout.resize" => {
                let id = Self::arg(a, "id").unwrap_or_default();
                let Some(n) = self.find_node_mut(id) else { return self.fail(format!("no node {id:?}")) };
                if let Some(px) = a.get("px").and_then(Value::as_f64) {
                    n.size = Some(Span::Px { px: px as f32 });
                } else if let Some(w) = a.get("weight").and_then(Value::as_f64) {
                    n.size = Some(Span::Weight { weight: w as f32 });
                }
            }
            "layout.reset" => {
                let name = Self::owned(a, "name").unwrap_or_else(|| self.layout_name.clone());
                let Some((_, text)) = LAYOUTS.iter().find(|(n, _)| *n == name) else {
                    return self.fail(format!("{name:?} isn't a layout Canopy ships"));
                };
                // Theirs is kept under a name nothing else has (never over an older one).
                if layout_path(&name).exists() {
                    if let Err(e) = std::fs::rename(layout_path(&name), aside(&layout_path(&name), "old")) {
                        return self.fail(format!("cannot set layouts/{name}.json aside: {e}"));
                    }
                }
                if !write_atomic(&layout_path(&name), text) {
                    return self.fail(format!("cannot write layouts/{name}.json"));
                }
                let _ = std::fs::remove_file(state_path(&name));
                if name == self.layout_name {
                    self.load_layout(&name);
                    self.apply_look(window, cx);
                }
            }
            "layout.select" => {
                let (s, ch) = (Self::arg(a, "stack").unwrap_or_default(), Self::arg(a, "child").unwrap_or_default());
                if !self.chrome.select(s, ch) {
                    return self.fail(format!("no stack {s:?} with a child {ch:?}"));
                }
            }
            "mod.open" => {
                let name = Self::arg(a, "name").unwrap_or_default();
                let Some(f) = self.folders.get(name) else { return self.fail(format!("no mod folder {name:?}")) };
                let mut spec = mod_overlay(&f.dir);
                spec["mod"] = json!(name);
                // One popup per mod: running mod.open again toggles it, like app.settings.
                let id = format!("mod-{name}");
                if self.overlays.iter().any(|o| o.id == id) {
                    self.close_overlay(&id, window, cx);
                } else {
                    self.open_overlay(id, spec, window, cx);
                }
            }
            "overlay.close" => {
                let id = Self::owned(a, "id").or_else(|| self.overlays.iter().rev().find(|o| o.kind.modal_keys()).map(|o| o.id.clone()));
                if let Some(id) = id {
                    self.close_overlay(&id, window, cx);
                }
                return;
            }
            // ---- the app
            "app.welcome" => {
                self.open_welcome(window, cx);
                return;
            }
            "app.palette" => {
                // Once: a second press closes the palette instead of stacking another.
                if self.overlays.iter().any(|o| o.id == "palette") {
                    self.close_overlay("palette", window, cx);
                } else {
                    let spec = json!({ "mod": "frame-palette", "kind": "popup", "at": "top", "offset": 60, "width": 620, "height": 0.85 });
                    self.open_overlay("palette".into(), spec, window, cx);
                }
                return;
            }
            "app.settings" => {
                // Once: a second press doesn't stack another; asking for a section opens it there.
                let section = Self::owned(a, "section");
                let open = self.overlays.iter().any(|o| o.id == "settings");
                if open && section.is_some() {
                    self.close_overlay("settings", window, cx);
                }
                if !open || section.is_some() {
                    let spec = json!({ "mod": "frame-settings", "kind": "dialog", "width": 880, "props": { "section": section } });
                    self.open_overlay("settings".into(), spec, window, cx);
                }
                return;
            }
            "app.help" => {
                if self.overlays.iter().any(|o| o.id == "help") {
                    self.close_overlay("help", window, cx);
                } else {
                    let spec = json!({ "mod": "help", "kind": "dialog", "width": 640, "height": 520 });
                    self.open_overlay("help".into(), spec, window, cx);
                }
                return;
            }
            "app.reset" => self.reset(window, cx),
            "app.theme" => {
                let name = Self::arg(a, "name").unwrap_or_default().to_owned();
                if !settings::theme_exists(&name) {
                    return self.fail(format!("no theme {name:?}"));
                }
                // A layout is a look: the theme goes on the shown layout's root,
                // as its light or its dark half (the other half stays).
                let current = crate::layout::ThemeChoice::Pair {
                    light: settings::get().theme_light.clone(),
                    dark: settings::get().theme_dark.clone(),
                };
                self.chrome.look.theme = Some(with_theme(Some(current), name));
                self.picked_theme = self.chrome.look.theme.clone();
                self.save();
                self.apply_look(window, cx);
            }
            "app.zoom_in" | "app.zoom_out" | "app.zoom_reset" => {
                let zoom = settings::next_zoom(match name {
                    "app.zoom_in" => 1,
                    "app.zoom_out" => -1,
                    _ => 0,
                });
                self.write_person(|p| p.zoom = zoom, window, cx);
            }
            "app.update_check" => self.check_for_update(true, window, cx),
            "app.update" => if person { self.update_now(a, window, cx) } else { self.fail("only the person can update Canopy") },
            "app.quit" => cx.quit(),
            "window.shot" => {
                if self.shows_phone() { return self.fail("the window shows a real phone. Use canopy device see for a phone wired to you, or ask the user for a screenshot"); }
                let path = Self::arg(a, "path").unwrap_or_default();
                let saved = crate::control::save_shot(window, std::path::Path::new(path));
                self.answer(saved.map(|()| json!({ "path": path })).map_err(|e| format!("cannot save screenshot: {e:#}")));
            }
            "window.close" | "window.minimize" | "window.maximize" => return self.window_command(name, window, cx),
            // Hiding apps is macOS's (bound natively there).
            "app.hide" | "app.hide_others" | "app.show_all" => return,
            other => {
                tracing::warn!("command {other:?} is listed but not handled");
                return;
            }
        }
        self.sync(window, cx);
    }

    fn find_node_mut(&mut self, id: &str) -> Option<&mut Node> {
        if self.chrome.find(id).is_some() {
            return self.chrome.find_mut(id);
        }
        self.model.spaces.iter_mut().flat_map(|p| p.tabs.iter_mut()).find_map(|c| c.root.find_mut(id))
    }

    /// The nearest visible pane, also considering focusable mods for `pane.go`.
    fn neighbor(&self, from: &str, dir: &str, use_history: bool) -> Option<String> {
        let bounds = self.bounds.borrow();
        let cur = *bounds.get(from)?;
        let mut candidates: Vec<String> = self.model.active_tab().into_iter()
            .flat_map(|c| c.shown().visible_blocks().into_iter().filter(|n| n.is_pane()).map(|n| n.id.clone()))
            .collect();
        if use_history {
            candidates.extend(self.chrome.visible_blocks().into_iter().filter(|n| self.focusable(&n.id)).map(|n| n.id.clone()));
        }
        let candidates = candidates.into_iter().filter(|id| id != from).filter_map(|id| Some((id.clone(), *bounds.get(&id)?)));
        nearest(cur, dir, candidates, if use_history { &self.pane_history } else { &[] })
    }

    /// `pane.go`: the nearest pane or focusable mod.
    fn go(&mut self, dir: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.focused_block.clone().or_else(|| self.model.focused_pane()) else { return };
        let Some(to) = self.neighbor(&from, dir, true) else { return };
        if self.focusable(&to) {
            return self.focus_block(&to, window, cx);
        }
        self.focused_block = None;
        self.model.focus_pane(&to);
        self.focused_pane = None;
        self.sync(window, cx);
    }

    /// Until the mod takes the keyboard, the window holds the keys.
    fn focus_block(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.tab_of(id).is_some() {
            self.model.focus_pane(id);
            self.focused_pane = None;
        }
        self.focused_block = Some(id.to_owned());
        self.sync(window, cx);
        if !self.overlays.iter().any(|o| o.kind.modal_keys()) {
            self.focus.focus(window, cx);
            self.hand_keyboard();
        }
    }

    /// Its copy gets `focus` from `nextCommand()`.
    fn hand_keyboard(&self) {
        if let Some(copy) = self.focused_block.as_ref().and_then(|b| self.copies.get(b)) {
            mods::send_command_to(copy.id, "focus");
        }
    }

    /// A mod block on screen: in the layout, or a mod pane of the shown tab.
    fn mod_block_shown(&self, id: &str) -> bool {
        self.copies.contains_key(id)
            && (self.chrome.visible_blocks().iter().any(|n| n.id == id && matches!(n.content(), Some(Content::Mod { .. })))
                || self.model.active_tab().is_some_and(|t| t.shown().visible_blocks().iter().any(|n| n.id == id)))
    }

    /// Its mod.json says `"focusable": true` (`go` asks only of visible blocks).
    fn focusable(&self, id: &str) -> bool {
        self.copies.get(id).and_then(|c| self.folders.get(&c.inst.name)).is_some_and(|f| f.hint.focusable)
    }

    fn swap_pane(&mut self, from: &str, explicit: bool, dir: &str) -> Result<(), String> {
        let neighbor = self.neighbor(from, dir, false);
        swap_with_neighbor(&mut self.model, from, explicit, neighbor)
    }

    // ---- overlays ----------------------------------------------------------

    /// A destructive confirmation: `accept` (in red) runs `command`.
    #[allow(clippy::too_many_arguments)]
    fn confirm(&mut self, title: &str, detail: &str, accept: &str, command: &str, args: Value, window: &mut Window, cx: &mut Context<Self>) {
        let spec = json!({ "mod": "confirm", "kind": "dialog", "width": 400,
            "props": { "title": title, "detail": detail, "accept": accept, "destructive": true, "command": { "name": command, "args": args } } });
        self.open_overlay(mods::new_overlay_id(), spec, window, cx);
    }

    /// The one way a menu opens. Any other open menu closes first, so two never stack; opening
    /// a `toggles()` tab while it is open closes it instead.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn open_menu(&mut self, tab: MenuTab, target: Value, at: impl Into<MenuAt>, window: &mut Window, cx: &mut Context<Self>) {
        let at = at.into();
        if let MenuAt::At(p) = at {
            self.pointer = p;
        }
        let requested = self.chrome.terminal_menu.as_deref().unwrap_or("menu");
        let name = if self.folders.contains_key(requested) {
            requested
        } else {
            tracing::warn!(mod_name = requested, "terminal menu mod not found; using menu");
            "menu"
        };
        let defaults = self.folders.get(name).map(|f| mod_overlay(&f.dir)).unwrap_or_else(|| json!({}));
        let home = target["group"].is_null();
        let mut spec = terminal_menu_spec(name, &defaults, tab, target);
        if name == "menu" {
            let previews = spec["props"]["target"]["items"].as_array()
                .and_then(|rows| rows.iter().map(crate::menu::Item::parse).collect::<Option<Vec<_>>>())
                .and_then(|items| crate::menu::preview_width(&items));
            spec["width"] = json!(previews.unwrap_or_else(|| tab.width(spec["width"].as_f64().unwrap_or(f64::from(MENU_BOX)) as f32)));
            if let Some(width) = previews { spec["props"]["previewWidth"] = json!(width); }
        }
        // A menu opens a submenu beside itself (the frame is two boxes wide). Near the right edge the
        // frame moves left so its first box stays under the pointer and the submenu opens on the left.
        let frame = settings::z(spec["width"].as_f64().unwrap_or(220.0) as f32);
        if at != MenuAt::Above && tab.has_submenus() && let Some(x) = menu_flip(self.pointer.x, frame, settings::z(MENU_BOX), window.viewport_size().width) {
            spec["at"] = json!({"x": f32::from(x), "y": f32::from(self.pointer.y)});
            spec["props"]["flip"] = json!(true);
        }
        if at == MenuAt::Above {
            spec["at"] = json!("above");
        }
        const MAIN: &str = "main-menu";
        let was_open = self.overlays.iter().any(|o| o.id == MAIN);
        self.close_menus(window, cx);
        if tab.toggles() && was_open && home {
            return;
        }
        let id = if tab.toggles() { MAIN.into() } else { mods::new_overlay_id() };
        self.open_overlay(id, spec, window, cx);
    }

    /// A list menu of typed rows: the one way Rust code shows its own choices.
    pub(crate) fn open_list_menu(&mut self, items: Vec<crate::menu::Item>, at: impl Into<MenuAt>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu(MenuTab::Primary, json!({"items": items}), at, window, cx);
    }

    /// Closes every open menu popup (stock or replacement `menu` mod: they are told a `tab`).
    fn close_menus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.overlays.iter()
            .filter(|o| o.kind == OverlayKind::Popup && self.copies.get(&o.slot).is_some_and(|c| c.inst.props["tab"].is_string()))
            .map(|o| o.id.clone())
            .collect();
        for id in ids {
            self.close_overlay(&id, window, cx);
        }
    }

    /// A mod's `openMenu`: parse once here, a bad request is a toast.
    fn open_menu_for_mod(&mut self, spec: Value, window: &mut Window, cx: &mut Context<Self>) {
        match serde_json::from_value::<MenuRequest>(spec) {
            Ok(r) => {
                let target = if r.target.is_null() { json!({}) } else { r.target };
                self.open_menu(r.tab, target, MenuAt::from(r.at), window, cx);
            }
            Err(e) => self.command_error("openMenu", &e.to_string(), window, cx),
        }
    }

    /// The layout's notification mod (`"toast"` on the root), else the shipped `toast`.
    fn toast_mod(&self) -> &str {
        let requested = self.chrome.toast.as_deref().unwrap_or("toast");
        if self.folders.contains_key(requested) {
            requested
        } else {
            tracing::warn!(mod_name = requested, "toast mod not found; using toast");
            "toast"
        }
    }

    fn open_overlay(&mut self, id: String, spec: Value, window: &mut Window, cx: &mut Context<Self>) {
        let kind = match spec.get("kind").and_then(Value::as_str) {
            Some("popup") => OverlayKind::Popup,
            Some("toast") => OverlayKind::Toast,
            Some("window") => OverlayKind::Window,
            _ => OverlayKind::Dialog,
        };
        let key = spec.get("key").and_then(Value::as_str).filter(|k| !k.is_empty() && kind == OverlayKind::Window).map(str::to_owned);
        // One window per name: opening it again replaces it, in its place.
        let mut place = key.as_deref().and_then(movable::place_of);
        if let Some(k) = &key
            && let Some(old) = self.overlays.iter().find(|o| o.key.as_ref() == Some(k)).map(|o| (o.id.clone(), o.place))
        {
            place = old.1.or(place);
            self.remove_overlay(&old.0, window, cx);
        }
        let layout = spec.get("layout").filter(|_| kind != OverlayKind::Toast).and_then(|l| match serde_json::from_value::<Node>(l.clone()) {
            Ok(n) => Some(overlay_layout(n, &id)),
            Err(e) => {
                tracing::warn!("overlay layout: {e}");
                None
            }
        });
        let (name, mut props) = if kind == OverlayKind::Toast {
            (self.toast_mod().to_owned(), spec.get("notification").cloned().unwrap_or(Value::Null))
        } else {
            (spec.get("mod").and_then(Value::as_str).unwrap_or_default().to_owned(), spec.get("props").cloned().unwrap_or(json!({})))
        };
        if !props.is_object() {
            props = json!({});
        }
        props["overlay"] = json!(id);
        let num = |k: &str, d: f32| spec.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32);
        let size = match kind {
            // As tall as its text (an expanded toast), up to `height`.
            OverlayKind::Toast => size(340.0, num("height", 0.6)),
            // No size: as big as its content (0 = unset).
            OverlayKind::Window => size(num("width", 0.0), num("height", 0.0)),
            // No height: as tall as the content, up to most of the window.
            _ => size(num("width", 420.0), num("height", 0.85)),
        };
        // Over the floating block the pointer pressed (above its button), else over the canvas
        // toolbar (a key such as Shift+N), so the menu never opens wherever the pointer last was.
        let above = (spec.get("at").and_then(Value::as_str) == Some("above")).then(|| {
            let bounds = self.bounds.borrow();
            bounds.iter().find(|(id, bounds)| id.starts_with("float:") && !id.ends_with("#content") && bounds.contains(&self.pointer))
                .map(|(_, bounds)| point(self.pointer.x - px(16.), bounds.origin.y - px(8.)))
                .or_else(|| bounds.get("float:toolbar").map(|bar| point(bar.origin.x, bar.origin.y - px(8.))))
        }).flatten();
        let at = match spec.get("at") {
            Some(v) if v.get("x").is_some() => point(px(num_in(v, "x")), px(num_in(v, "y"))),
            _ => above.unwrap_or(self.pointer),
        };
        let top = (spec.get("at").and_then(Value::as_str) == Some("top")).then(|| num("offset", 0.0));
        let fit = layout.is_none() && spec.get("fit") != Some(&Value::Bool(false)) && (matches!(kind, OverlayKind::Popup | OverlayKind::Toast) || (matches!(kind, OverlayKind::Dialog | OverlayKind::Window) && spec.get("height").is_none()));
        if kind == OverlayKind::Window && place.is_none() && spec.get("at").is_some_and(|v| v.get("x").is_some()) {
            place = Some(at);
        }
        let timeout = props.get("timeout").and_then(Value::as_f64).unwrap_or(match props.get("level").and_then(Value::as_str) {
            Some("error" | "warning") => 8000.0,
            _ => 5000.0,
        });
        let slot = format!("overlay:{id}");
        // The frame takes the keyboard first, so a mod that focuses itself while loading wins.
        let focus = cx.focus_handle();
        if kind.modal_keys() && spec["focus"] != false {
            focus.focus(window, cx);
        }
        if layout.is_none() {
            let copy = self.load(Instance { name, props }, window, cx);
            // Popups (menus) are as tall as what's in them; `height` is the most.
            if fit
                && let Some(root) = &copy.root
            {
                root.update(cx, |r, cx| r.set_fit_content(true, cx));
            }
            self.copies.insert(slot.clone(), copy);
        }
        let first_term = layout.as_ref().and_then(|l| l.visible_blocks().into_iter().find(|n| matches!(n.content(), Some(Content::Terminal { .. }))).map(|n| n.id.clone()));
        let has_layout = layout.is_some();
        let timed = kind == OverlayKind::Toast;
        self.overlays.push(Overlay {
            id,
            kind,
            slot,
            at,
            above: above.is_some() || spec["at"]["above"] == true,
            size,
            expires: (kind == OverlayKind::Toast).then(|| { let t = Duration::from_millis(timeout as u64); (Instant::now() + t, t) }),
            focus,
            layout,
            top,
            fit,
            modal: spec.get("modal").and_then(Value::as_bool).unwrap_or(false),
            bare: spec.get("frame").and_then(Value::as_str) == Some("none"),
            place,
            key: key.clone(),
            frame: spec.get("mod").and_then(Value::as_str).is_some_and(|m| m.starts_with("frame-")),
        });
        if let Some(k) = &key {
            if spec.get("keep").and_then(Value::as_bool) == Some(true) {
                movable::keep(&self.layout_name, k, &spec);
            } else {
                movable::forget(&self.layout_name, k);
            }
        }
        if has_layout {
            self.sync(window, cx);
            if kind.modal_keys()
                && let Some(t) = first_term.and_then(|b| self.terms.get(&b))
            {
                t.focus.focus(window, cx);
            }
        } else {
            self.publish_shown_copies();
        }
        if timed { self.arm_toast_clock(window, cx); }
        cx.notify();
    }

    fn peek_terminal(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_overlay("terminal-peek", window, cx);
        self.open_overlay("terminal-peek".into(), json!({
            "kind": "dialog",
            "width": 0.8,
            "height": 0.8,
            "layout": {
                "type": "column",
                "children": [
                    { "type": "block", "size": { "px": 34 }, "content": { "mod": "peek", "props": { "terminal": address } } },
                    { "type": "block", "content": { "terminal": address } }
                ]
            }
        }), window, cx);
    }

    /// Settings must record bound keys before GPUI runs their actions. Mods cannot intercept them.
    fn record_shortcut(&self, key: &gpui::Keystroke) -> bool {
        let Some(request) = mods::shared("settings.record-shortcut") else { return false; };
        let Some(overlay) = self.overlays.iter().rev().find(|o| o.kind.modal_keys()) else { return false; };
        if request.as_str() != Some(overlay.id.as_str()) { return false; }
        let Some(copy) = self.copies.get(&overlay.slot).filter(|c| c.inst.name == "frame-settings") else { return false; };
        if !matches!(key.key.as_str(), "shift" | "control" | "alt" | "platform" | "function") {
            mods::set_shared("settings.record-shortcut".into(), Value::Null);
            mods::send_command_to(copy.id, &json!({"shortcut":key.unparse()}).to_string());
        }
        true
    }

    /// Which copies are on screen, for `<mod>.<command>` (`mods::send_command`).
    fn publish_shown_copies(&self) {
        let (_, shown) = self.visible();
        mods::set_shown_copies(shown.iter().filter_map(|(s, i)| self.copies.get(s).filter(|c| c.inst == *i)).map(|c| c.id).collect());
    }

    /// Closes an overlay; a kept window stays closed on the next start too.
    /// Closes toasts whose time is up. One under the pointer is being read: its full timeout
    /// starts again instead, so it leaves that long after the pointer does.
    fn expire_toasts(&mut self, pointer: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let bounds = self.bounds.borrow();
        let mut expired = vec![];
        for o in &mut self.overlays {
            let Some((deadline, timeout)) = o.expires else { continue };
            if bounds.get(&format!("cover:overlay:{}", o.id)).is_some_and(|b| b.contains(&pointer)) {
                o.expires = Some((now + timeout, timeout));
            } else if deadline <= now {
                expired.push(o.id.clone());
            }
        }
        drop(bounds);
        for id in expired {
            self.close_overlay(&id, window, cx);
        }
    }

    fn close_overlay(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // The folder picker's answer goes to the New space dialog: it stays until then.
        if id == canvas_view::SPACE_DIALOG && mods::picking_folder() { return; }
        if let Some(k) = self.overlays.iter().find(|o| o.id == id).and_then(|o| o.key.clone()) {
            movable::forget(&self.layout_name, &k);
        }
        self.remove_overlay(id, window, cx);
    }

    fn remove_overlay(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.overlays.iter().position(|o| o.id == id) {
            if mods::shared("settings.record-shortcut").as_ref().and_then(Value::as_str) == Some(id) {
                mods::set_shared("settings.record-shortcut".into(), Value::Null);
            }
            let o = self.overlays.remove(i);
            // A question closed without a yes is a no.
            if let Some(ask) = self.asks.remove(&o.id) { self.ask_closed(ask, window, cx); }
            // After this one is gone.
            if !self.ask_queue.is_empty() { cx.defer_in(window, Self::show_next_ask); }
            if self.win_drag.as_ref().is_some_and(|d| d.id == o.id) {
                self.win_drag = None;
            }
            self.bounds.borrow_mut().remove(&o.slot);
            self.bounds.borrow_mut().remove(&format!("cover:overlay:{}", o.id));
            gpui_shell::forget_menu_covers(&format!("canopy-menu-cover:{}:", o.id));
            // A card that only opened under the pointer never had the keyboard.
            let tool = canvas_view::is_tool(&o.id);
            let had_keys = !tool || o.focus.contains_focused(window, cx);
            if tool { self.tool_closed(&o.id, window); }
            self.remove_copy(&o.slot, window, cx);
            if o.layout.is_some() {
                self.sync(window, cx);
            } else {
                self.publish_shown_copies();
            }
            // The keyboard never ends up nowhere: back to a dialog still open,
            // else the pane, else the window (where the app's keys work). A
            // window in the background had none to give back (one that had it:
            // `restore_focus` runs on its own when its focus goes).
            if o.kind.modal_keys() && had_keys {
                self.restore_focus(window, cx);
            }
            cx.notify();
        }
    }

    /// The escape hatch: set the files aside and go back to the default screen.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let layout = format!("layouts/{}.json", self.layout_name);
        for name in [layout.as_str(), "keys.json"] {
            if file(name).exists() {
                let _ = std::fs::rename(file(name), aside(&file(name), "reset"));
            }
        }
        let _ = std::fs::remove_file(state_path(&self.layout_name));
        tracing::warn!("escape hatch: {layout} and keys.json set aside as *.reset-<time>");
        self.watched.keys = None;
        install_layouts();
        self.drop_layout_copies(window, cx);
        self.load_layout(LAYOUTS[0].0);
        self.write_person(|p| p.layout = LAYOUTS[0].0.into(), window, cx);
        self.focused_pane = None;
        self.agent_focused = None;
        let ids: Vec<String> = self.overlays.iter().map(|o| o.id.clone()).collect();
        for id in ids {
            self.close_overlay(&id, window, cx);
        }
        self.show_layout_notes(window, cx);
        self.reload_config(window, cx);
    }

    fn handle(&mut self, req: Request, window: &mut Window, cx: &mut Context<Self>) {
        match req {
            Request::Run { name, args } if name == "panel.discard_draft" => {
                if let Some(id) = args["id"].as_str() { self.discard_panel_draft(id, window, cx); }
            }

            Request::Run { name, args } => self.run(&name, args, window, cx),
            Request::OpenOverlay { id, spec } => self.open_overlay(id, spec, window, cx),
            Request::OpenMenu { spec } => self.open_menu_for_mod(spec, window, cx),
            Request::CloseOverlay { id } => self.close_overlay(&id, window, cx),
            Request::KeepOverlay { id } => if let Some(o) = self.overlays.iter_mut().find(|o| o.id == id) { o.expires = None },
            Request::Refresh => self.refresh_mods(cx),
            #[cfg(target_os = "macos")]
            Request::FocusNotification { address } => self.focus_notification(address, window, cx),
            #[cfg(target_os = "macos")]
            Request::NotificationToast { notification } => {
                self.open_overlay(mods::new_overlay_id(), json!({"kind": "toast", "notification": notification}), window, cx);
            }
            Request::PlanReview { id, request, reply } => {
                if !self.person.open_plans_in_canopy {
                    let _ = reply.send(json!({"decision":"cancel"}));
                } else {
                    let terminal = request.terminal.clone().filter(|terminal| self.live.contains_key(&terminal.0));
                    if let Err(error) = self.begin_plan_review(id, request, reply.clone(), window, cx) {
                        let _ = reply.send(json!({"error":error}));
                        self.toast(Toast {
                            title: "Could not open plan review".into(), body: Some(error), level: Level::Error,
                            action: terminal.map(|terminal| ("pane.focus".into(), json!({"pane":terminal.0}))),
                        }, window, cx);
                    }
                }
            }
            Request::PlanReviewClosed(id) => {
                self.plan_reviews.retain(|_, review| review.id != id);
                self.plan_editors.retain(|_, editor| editor.id != id);
                self.sync(window, cx);
                cx.notify();
            }
            Request::PlanAnswered(session) => {
                let path = self.plan_reviews.iter().find(|(_, review)| review.request.session_id == session).map(|(path, _)| path.clone());
                self.end_session_review(&session);
                if let Some(path) = path { self.close_plan_grid(&path, window, cx); }
                self.sync(window, cx);
                cx.notify();
            }
            Request::PlanEdit { id, request, reply } => {
                let refused = if self.person.open_plans_in_canopy { self.begin_plan_edit(id, request, reply.clone(), window, cx).err() } else { Some("") };
                if let Some(reason) = refused {
                    // The caller falls back to the terminal editor; say why it did not open here.
                    if !reason.is_empty() {
                        self.toast(Toast { title: "Editing the plan in the terminal".into(), body: Some(reason.into()), level: Level::Warning, action: None }, window, cx);
                    }
                    let _ = reply.send(json!({"edit":"unavailable"}));
                }
            }
            Request::Tell(tell) => self.tell(tell, window, cx),
            Request::Unread(terminal) => self.quiet.unread(&terminal),
            Request::Control { cmd, from, reply } => {
                self.held_reply = Some(reply);
                let source = self.source(from.as_deref(), cmd["caller"].as_str().filter(|c| !c.is_empty()));
                let answer = self.control(cmd, source, window, cx);
                if let Some(reply) = self.held_reply.take() { let _ = reply.send(answer); }
            }
        }
    }

    /// Who sent a request: the terminal nearest above the calling process, and whether an agent
    /// runs in it or started it. `claimed` counts only where the system cannot tell (`None`).
    fn source(&self, from: Option<&[u32]>, claimed: Option<&str>) -> Source {
        let runs = |pid: u32| self.live.iter().find(|(id, r)| !id.contains('/') && r["state"] != "finished" && r["pid"].as_u64() == Some(pid.into())).map(|(id, _)| id.as_str());
        let terminal = match from {
            Some(pids) => pids.iter().find_map(|pid| runs(*pid)),
            None if claimed.is_none() => return Source::User(None),
            None => claimed,
        };
        let Some(terminal) = terminal else {
            return if crate::caller::test_home() { Source::User(None) } else { Source::Unknown };
        };
        let mut at = terminal;
        for _ in 0..64 {
            // Its parent is gone, so what started this shell is not known.
            let Some(record) = self.live.get(at) else { return Source::Unknown };
            if canvas_view::is_agent(record) { return Source::Agent(at.to_owned()); }
            match canvas_view::started_by(record) {
                Some(starter) => at = starter,
                None => return Source::User(Some(terminal.to_owned())),
            }
        }
        Source::Unknown
    }

    fn control(&mut self, mut cmd: Value, source: Source, window: &mut Window, cx: &mut Context<Self>) -> Value {
        // `canopy shot` shows every pane at once: a command like any other, so an agent asks first.
        if let Some(path) = cmd.get("shot").cloned() {
            cmd["do"] = json!("window.shot");
            cmd["args"] = json!({ "path": path });
        }
        // A second launch (`raise`) is a plain socket write; every CLI request names its build.
        if cmd.get("raise").is_none()
            && let Some(other) = crate::control::other_build(cmd.get("build").and_then(Value::as_str))
            && !std::mem::replace(&mut self.warned_build, true)
        {
            let body = format!("It is {other}; this window is {}. Reinstall or restart so both match.", crate::control::shown_build(crate::control::build()));
            self.toast(Toast { title: "The canopy command is another build".into(), body: Some(body), level: Level::Warning, action: None }, window, cx);
        }
        // `canopy test` asks first, and runs nothing anywhere else.
        if cmd.get("test_home").is_some() { return json!({ "test_home": crate::caller::test_home() }); }
        if let Some(terminal) = cmd.get("ping").and_then(Value::as_str) {
            return json!({ "live": self.live.contains_key(terminal) });
        }
        // What any process may ask: nothing about the user's panes, and nothing that changes one.
        let safe = ["commands", "raise", "status"].iter().any(|k| cmd.get(*k).is_some()) && cmd.get("ls").is_none();
        if source == Source::Unknown && cmd.get("do").is_none() && !safe { return json!({ "error": canvas_view::UNKNOWN_CALLER }); }
        // `canopy run` (control.rs): the check before a list runs, its result, and reading it back.
        if let Some(steps) = cmd.get("run_check") {
            if cmd.get("test").is_some() && !crate::caller::test_home() {
                return json!({"problems": ["canopy test only runs in a window on a test home"]});
            }
            let script = cmd.get("script");
            let plan = self.run_check(steps, &source, script);
            let begins = plan["run"].is_string() && script.is_none_or(|s| s["run"].is_null());
            if let Source::Agent(terminal) = &source && begins { self.run_activity(terminal, None, window, cx); }
            return plan;
        }
        if let Some(result) = cmd.get("run_record") {
            let kept = self.run_record(result, &source);
            // A script's steps come one at a time, then an empty list ends it: it shows once, whole.
            let ended = result["steps"].as_array().is_some_and(Vec::is_empty);
            let shown = match cmd.get("script") {
                None => Some(result.clone()),
                Some(_) => ended.then(|| self.run_show(result["run"].as_str().unwrap_or_default(), &source)),
            };
            if let (Source::Agent(terminal), Some(shown)) = (&source, shown) { self.run_activity(terminal, Some(&shown), window, cx); }
            return kept;
        }
        if let Some(id) = cmd.get("run_show").and_then(Value::as_str) { return self.run_show(id, &source); }
        if let Some(name) = cmd.get("do").and_then(Value::as_str) {
            // Before any gate: each checks the command and arguments that will run.
            let (name, args) = match crate::commands::resolve(name, cmd.get("args").cloned().unwrap_or(Value::Null)) {
                Ok(resolved) => resolved,
                Err(error) => return json!({ "error": error }),
            };
            let name = name.as_str();
            let stopped = match &source {
                Source::User(_) => None,
                Source::Agent(caller) => self.gate(caller, name, &args, window, cx),
                Source::Unknown => Some(self.gate_unknown(name, args.clone(), window, cx)),
            };
            if let Some(stopped) = stopped { return stopped; }
            self.control_caller = source.terminal().map(str::to_owned);
            let reply = self.run_checked(name, args, window, cx);
            self.control_caller = None;
            return reply;
        }
        if cmd.get("commands").is_some() {
            return crate::commands::listing();
        }
        // Canopy was launched again: this window comes to the front instead.
        if cmd.get("raise").is_some() {
            cx.activate(true);
            window.activate_window();
            return json!({ "ok": true });
        }
        if cmd.get("ls").is_some() {
            return self.world();
        }
        if cmd.get("status").is_some() {
            let round = |v: f32| (v as f64 * 100.0).round() / 100.0;
            let errors: Vec<String> = ["settings", "keys", "layout", "programs"]
                .iter()
                .filter_map(|w| std::fs::read_to_string(file(&format!("{w}.error"))).ok())
                .chain(self.copies.values().filter_map(|c| Some(format!("mod {}: {}", c.inst.name, c.error.as_ref()?))))
                .chain(self.documents.iter().filter_map(|(m, s)| s.error.as_ref().map(|e| format!("layout {}: {e}", if m.is_empty() { "local" } else { m }))))
                .collect();
            return json!({
                "zoom": round(settings::zoom()),
                "font_size": round(settings::font_size()),
                "ui_font_size": round(settings::ui_font_size()),
                "space": self.model.active,
                "tab": self.model.active_tab().map(|c| c.id.clone()),
                "focused_pane": self.focused_pane,
                "layout": self.layout_name,
                "agent": self.shown_agent(),
                "floats": self.float_status(),
                "overlays": self.overlays.iter().map(|o| match &o.layout {
                    Some(_) => Some("layout".to_owned()),
                    None => self.copies.get(&o.slot).map(|c| c.inst.name.clone()),
                }).collect::<Vec<_>>(),
                "errors": errors,
                // MB, from the OS: the footprint on macOS, resident memory on Linux.
                "memory": crate::bench::memory().map(|(now, peak)| json!({ "mb": now >> 20, "peak_mb": peak >> 20 })),
            });
        }
        json!({ "error": "expected { do }, { ls }, { commands } or { status }" })
    }

    /// Spaces, their tabs and terminals, for `canopy ls`. Sub-agents are listed
    /// under the terminal that started them.
    fn world(&self) -> Value {
        let m = &self.model;
        let doc = &self.canvas_state.doc;
        let children = |addr: &str| -> Vec<String> {
            let mut out: Vec<String> = self
                .live
                .iter()
                .filter(|(_, r)| r.get("parent").and_then(Value::as_str) == Some(addr))
                .map(|(a, _)| a.clone())
                .collect();
            out.sort();
            out
        };
        let terminal = |pane: &str, addr: &str| {
            let rec = self.live.get(addr);
            json!({
                "terminal": addr, "pane": pane, "status": m.status(addr), "color": doc.effective_color(addr),
                "app": m.agents.get(addr).and_then(|a| a.app.clone()),
                "name": rec.and_then(|r| r.get("name")).cloned(),
                "sub_agents": children(addr),
            })
        };
        let spaces: Vec<Value> = m
            .spaces
            .iter()
            .map(|p| {
                let active = p.active_tab().map(|c| c.id.clone());
                let tabs: Vec<Value> = p
                    .tabs
                    .iter()
                    .map(|c| {
                        let terms: Vec<Value> = c.root.terminals().iter().filter_map(|n| Some(terminal(&n.id, n.terminal()?))).collect();
                        json!({ "id": c.id, "name": Model::tab_name(p, c), "active": Some(&c.id) == active.as_ref(), "settled": c.settled.is_some(), "terminals": terms })
                    })
                    .collect();
                json!({ "id": p.id, "name": m.space_name(p, &home()), "folder": p.folder, "machine": p.machine, "active": m.active.as_deref() == Some(&p.id), "color": doc.space_color(&p.id), "tabs": tabs })
            })
            .collect();
        json!({ "spaces": spaces, "recent": m.recent })
    }

    // ---- mods on disk ----------------------------------------------------

    /// Asks for a housekeeping pass soon. Cheap and idempotent: one ask is already pending.
    fn wake(&self) {
        let _ = self.wake.try_send(());
    }

    /// What used to run on a 400 ms poll and a 500 ms sync tick, now run when a redraw was
    /// requested, a layout changed or the window came forward: the layout documents, where
    /// terminals go, the hidden tabs' sizes. True when it should run again soon (a document
    /// read failed; hidden tabs are still settling).
    fn housekeep(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.flush_documents(false, window, cx);
        self.tend_terminals(false, window, cx);
        let settling = self.fit_hidden_tabs(window, cx);
        let retry = self.documents.values().any(|s| s.connected && !s.available && !s.blocked && s.pending.is_none());
        settling || retry
    }

    /// Looks for edits the watcher missed or, without a watcher, for any edit.
    fn scan_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_config(window, cx);
        self.check_layout_file(window, cx);
        self.sync_folders(window, cx);
    }

    /// The window came forward or went back, or the system's look changed.
    fn window_state_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = window.is_window_active();
        if active != self.window_active {
            self.window_active = active;
            if active {
                // Whatever changed while another app had the focus: files, repos.
                self.folders_stale = true;
                if self.file_events.is_some() { self.scan_disk(window, cx); }
                self.sync(window, cx);
            } else {
                self.hide_key_hints(window, cx);
                self.looked.clear();
                // A key-up lost to another app would leave Space pan stuck on.
                self.canvas_state.space_down = false;
                if self.canvas_state.end_drag() { self.canvas_changed(cx); }
            }
            // Tell mods now: render publishes window() too, but a mod it refreshes
            // waits for another frame, which an idle window that just lost focus
            // may not draw for a long time.
            if mods::publish_window(self.window_json(window)) {
                self.refresh_snapshot_mods(cx);
            }
            self.wake();
        }
        let dark = is_dark(window.appearance());
        if dark != self.system_dark {
            self.system_dark = dark;
            self.apply_look(window, cx);
        }
    }

    /// Runs the clock that closes toasts, if it is not running. A toast under the pointer
    /// is being read: its full time starts again, so it needs a look every so often.
    fn arm_toast_clock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.toast_clock.is_some() { return; }
        self.toast_clock = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(400)).await;
                let more = this.update_in(cx, |this, window, cx| {
                    this.expire_toasts(window.mouse_position(), window, cx);
                    let more = this.overlays.iter().any(|o| o.expires.is_some());
                    if !more { this.toast_clock = None; }
                    more
                });
                if !more.unwrap_or(false) { break; }
            }
        }));
    }

    /// Files people or agents edited: apply what they change.
    fn files_changed(&mut self, changed: Vec<std::path::PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        for path in changed_asset_paths(&mods::app_dir(), &changed) {
            if is_shipped_preview(&path) { continue; }
            invalidate_asset(&path, window, cx);
        }
        let top = |p: &std::path::PathBuf| p.components().next().and_then(|c| c.as_os_str().to_str().map(str::to_owned)).unwrap_or_default();
        if changed.iter().any(|p| matches!(top(p).as_str(), "config.toml" | "programs.json" | "themes")) {
            self.reload_config(window, cx);
        }
        // The theme showing may be the file that changed.
        if changed.iter().any(|p| top(p) == "themes") {
            self.apply_look(window, cx);
        }
        if changed.iter().any(|p| top(p) == "drawings") {
            self.drawings_changed(window, cx);
        }
        if changed.iter().any(|p| top(p) == "layouts") {
            self.check_layout_file(window, cx);
        }
        let edited: BTreeSet<String> = changed.iter().filter_map(|p| crate::files::mod_of(p)).collect();
        if edited.is_empty() {
            return;
        }
        // Copies that load now (a new folder, a fixed failed load) already run the
        // saved code: reloading them too would start them twice.
        let loaded: BTreeSet<u64> = self.copies.values().filter(|c| c.root.is_some()).map(|c| c.id).collect();
        self.sync_folders(window, cx);
        let Some(runtime) = self.runtime.clone() else { return };
        for copy in self.copies.values_mut().filter(|c| edited.contains(&c.inst.name) && loaded.contains(&c.id)) {
            let Some(root) = &copy.root else { continue };
            let error = runtime.reload_now(root, window, cx).err().map(|e| format!("{e:#}"));
            if let Some(e) = &error {
                tracing::warn!("mod reload failed: {e}");
            }
            copy.error = error;
        }
    }

    fn sync_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.runtime.is_none() {
            return;
        }
        let found: BTreeMap<String, Found> = mods::scan().into_iter().map(|f| (f.id.clone(), f)).collect();
        let edited: BTreeSet<String> = found.values().filter(|f| self.folders.get(&f.id).is_some_and(|o| o.stamp != f.stamp)).map(|f| f.id.clone()).collect();
        let added = found.keys().any(|k| !self.folders.contains_key(k));
        let removed = self.folders.keys().any(|k| !found.contains_key(k));
        let fresh: Vec<Found> = found.values().filter(|f| !self.seen.contains(&f.id)).cloned().collect();
        self.folders = found;

        // Copies that failed get another try when their folder changes; loaded ones hot-reload.
        let retry: Vec<String> = self.copies.iter().filter(|(_, c)| c.root.is_none() && (edited.contains(&c.inst.name) || added)).map(|(s, _)| s.clone()).collect();
        for slot in &retry {
            self.copies.remove(slot);
        }
        // A mod seen for the first time goes where it asked (unless the layout already shows it).
        for f in fresh {
            if shipped_layouts().contains(&self.layout_name.as_str()) && f.hint.place.as_deref().unwrap_or("right") != "none" {
                continue;
            }
            self.seen.insert(f.id.clone());
            write_atomic(&file("seen.json"), &serde_json::to_string(&self.seen).unwrap_or_default());
            let shown = self.chrome.walk().iter().any(|n| matches!(n.content(), Some(Content::Mod { name, .. }) if *name == f.id));
            let place = f.hint.place.as_deref().unwrap_or("right");
            if !shown && place != "none" && !shipped_layouts().contains(&self.layout_name.as_str()) {
                let mut block = Node::block(self.model.fresh_id("b"), Content::Mod { name: f.id.clone(), props: Value::Null });
                block.size = Some(Span::Px { px: f.hint.size.unwrap_or(320.0) });
                dock(&mut self.chrome, block, place, self.model.fresh_id("r"));
            }
        }
        if !retry.is_empty() || added || removed {
            self.sync(window, cx);
        }
    }

    // ---- rendering ---------------------------------------------------------

    fn focused_path(&self, window: &Window, cx: &App) -> HashSet<String> {
        let mut out = HashSet::new();
        // A mod block in the layout holding the keyboard: its `focus` looks, not the pane's.
        if let Some(path) = self.focused_block.as_ref().and_then(|b| self.chrome.path_to(b)) {
            out.extend(path);
            return out;
        }
        if let Some(p) = &self.focused_pane {
            // Pane selection survives an input, float or dialog taking the keyboard.
            if self.pane_term(p).is_some_and(|t| !t.view.read(cx).owns_keyboard_focus(window, cx)) {
                return out;
            }
            if let Some(c) = self.model.active_tab()
                && let Some(path) = c.root.path_to(p)
            {
                out.extend(path);
            }
            out.insert(p.clone());
        }
        out
    }

    /// The shown tab block's pane frame, if its panes are framed now: when
    /// the tab is split, or always with `lone`.
    fn pane_frame(&self) -> Option<&PaneFrame> {
        let frame = self.chrome.visible_blocks().into_iter().find_map(|n| match n.content() {
            Some(Content::Context { pane, .. }) => pane.as_ref(),
            _ => None,
        })?;
        let ctx = self.model.active_tab()?;
        (frame.lone || ctx.root.panes().len() > 1).then_some(frame)
    }

    /// A pane in its frame: the look, and the header mod above or below it
    /// (on hover: drawn over the terminal, so it never resizes).
    fn frame_pane(&self, n: &Node, f: &PaneFrame, on: bool, inner: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let line = pane_size::frame_border(f, on);
        let group = SharedString::from(format!("pane-{}", n.id));
        let mut el = div().size_full().relative().flex().flex_col().overflow_hidden().group(group.clone());
        if let Some(r) = f.radius {
            el = el.rounded(settings::z(r));
        }
        if let Some(bg) = &f.background {
            el = paint(el, bg, None);
        }
        if let Some(l) = line {
            el = el.border(settings::z(l.width)).border_color(c(&l.color));
        }
        el = shadow(el, f.shadow.as_deref());
        let body = div().flex_1().min_h_0().flex().child(inner);
        let Some(h) = &f.header else { return el.child(body).into_any_element() };
        let head = div().flex_none().h(settings::z(pane_size::header_height(h))).w_full().flex()
            .child(self.render_slot(&format!("{}#frame", n.id), cx));
        if h.hover() {
            let head = head.absolute().left_0().right_0().opacity(0.).group_hover(group, |s| s.opacity(1.));
            let head = if h.bottom() { head.bottom_0() } else { head.top_0() };
            return el.child(body).child(head).into_any_element();
        }
        if h.bottom() { el.child(body).child(head) } else { el.child(head).child(body) }.into_any_element()
    }

    /// `frame`: how panes are wrapped here (inside a framed tab), else None.
    fn render_node(&self, n: &Node, focused: &HashSet<String>, frame: Option<&PaneFrame>, cx: &mut Context<Self>) -> AnyElement {
        let mut el = div().relative().overflow_hidden().size_full().flex();
        let bounds_map = self.bounds.clone();
        let id = n.id.clone();
        el = el.child(canvas(move |b, _, _| { bounds_map.borrow_mut().insert(id, b); }, |_, _, _, _| {}).absolute().top_0().left_0().size_full());
        let canvas_color = self.canvas_color(cx).filter(|_| n.overlay);
        let canvas_color = canvas_color.as_deref();
        el = apply_look(el, n, focused.contains(&n.id), canvas_color);
        // A layout's own bottom strip must not let tiles show through it.
        if n.overlay && n.id == "status" && self.has_canvas() && self.canvas_state.locked() {
            el = el.bg(c(canvas_color.unwrap_or("canvas")));
        }
        if n.window_drag {
            el = self.window_drag(el, cx);
        }
        let el = match &n.kind {
            Kind::Canvas => el.child(self.render_canvas(n, cx)),
            Kind::Block { content } => {
                let inner = self.render_block(n, content, focused, cx);
                match frame.filter(|_| n.is_pane()) {
                    Some(f) => el.child(self.frame_pane(n, f, focused.contains(&n.id), inner, cx)),
                    None => el.child(inner),
                }
            }
            Kind::Row { children } | Kind::Column { children } => {
                let axis = n.axis().unwrap();
                el = if axis == Axis::Row { el.flex_row() } else { el.flex_col() };
                let shown: Vec<&Node> = children.iter().filter(|c| !c.hidden).collect();
                // Overlays leave the flow: the others share the whole node and the overlay sits on top.
                let (overlays, shown): (Vec<(usize, &Node)>, Vec<(usize, &Node)>) = shown.into_iter().enumerate().partition(|(_, c)| c.overlay);
                let last = overlays.len() + shown.len();
                let shown: Vec<&Node> = shown.into_iter().map(|(_, c)| c).collect();
                let gap = pane_size::gap(n, frame);
                // Weights are shares of what the fixed-size siblings leave, so they always fill it.
                let total: f32 = shown
                    .iter()
                    .map(|c| pane_size::weight(c))
                    .sum::<f32>()
                    .max(f32::EPSILON);
                for (i, child) in shown.iter().enumerate() {
                    if i > 0 {
                        el = el.child(self.separator(n, axis, gap, i - 1, cx));
                    }
                    // No clipping here: a child's shadow may fall outside it (the child clips itself).
                    let mut slot = div().relative().flex().min_w_0().min_h_0();
                    slot = sized(slot, child, axis, total);
                    el = el.child(slot.child(self.render_node(child, focused, frame, cx)));
                }
                for (i, child) in overlays {
                    let span = child.size.and_then(|s| match s { Span::Px { px } => Some(settings::z(px)), Span::Weight { .. } => None });
                    let mut slot = div().absolute().flex().occlude();
                    slot = match (axis, i + 1 == last) {
                        (Axis::Column, true) => slot.bottom_0().left_0().right_0().when_some(span, |d, h| d.h(h)),
                        (Axis::Column, false) => slot.top_0().left_0().right_0().when_some(span, |d, h| d.h(h)),
                        (Axis::Row, true) => slot.right_0().top_0().bottom_0().when_some(span, |d, w| d.w(w)),
                        (Axis::Row, false) => slot.left_0().top_0().bottom_0().when_some(span, |d, w| d.w(w)),
                    };
                    let bounds = self.layout_overlay_bounds.clone();
                    let measure = canvas(
                        move |b, window, _| bounds.borrow_mut().push(b.intersect(&window.content_mask().bounds)),
                        |_, _, _, _| {},
                    ).absolute().inset_0();
                    el = el.relative().child(slot.child(measure).child(self.render_node(child, focused, frame, cx)));
                }
                el
            }
            Kind::Stack { header, .. } => {
                el = el.flex_col();
                let head = header.as_ref().map(|h| {
                    let height = pane_size::header_height(h);
                    let head: AnyElement = match &h.content {
                        HeaderContent::Mod { .. } => self.render_slot(&format!("{}#header", n.id), cx),
                        HeaderContent::Builtin(_) => self.builtin_tabs(n, cx),
                    };
                    (h.bottom(), div().flex_none().h(settings::z(height)).w_full().flex().child(head))
                });
                let body = match n.active_child() {
                    Some(child) => self.render_node(child, focused, frame, cx),
                    None => div().into_any_element(),
                };
                let body = div().flex_1().min_h_0().flex().child(body);
                match head {
                    Some((true, head)) => el.child(body).child(head),
                    Some((false, head)) => el.child(head).child(body),
                    None => el.child(body),
                }
            }
        };
        let row = frame.and_then(|f| f.header.as_ref()).filter(|h| !h.bottom() && !h.hover()).map(pane_size::header_height);
        el.when(!matches!(n.kind, Kind::Canvas), |el| el.children(self.render_floats(n, cx)))
            .children(self.pane_grip(&n.id, row, cx)).into_any_element()
    }

    fn render_block(&self, n: &Node, content: &Content, focused: &HashSet<String>, cx: &mut Context<Self>) -> AnyElement {
        match content {
            Content::Terminal { .. } => match self.pane_term(&n.id) {
                Some(t) => {
                    let id = n.id.clone();
                    div()
                        .size_full()
                        .on_any_mouse_down(cx.listener(move |this, _, _, cx| {
                            // Overlay terminals keep their own focus; chrome blocks share the pane focus API.
                            if this.focused_pane.as_deref() != Some(id.as_str())
                                && (this.model.tab_of(&id).is_some() || terminal_block(&this.chrome, Some(&id)).is_some())
                            {
                                this.model.focus_pane(&id);
                                this.focused_pane = Some(id.clone());
                                this.synced_model_pane = this.model.focused_pane();
                                this.publish(cx);
                                this.save();
                                cx.notify();
                            }
                        }))
                        .child(shown_terminal(&t.view, cx))
                        .into_any_element()
                }
                None => div().into_any_element(),
            },
            Content::Mod { .. } => self.render_slot(&n.id, cx),
            Content::Agent { .. } => match self.shown_agent() {
                Some(addr) => match self.agent_view(&n.id, &addr) {
                    Some(t) => div().size_full().child(shown_terminal(&t.view, cx)).into_any_element(),
                    None => div().into_any_element(),
                },
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(c("dim"))
                    .child("no agents yet. start claude, codex or pi in a terminal")
                    .into_any_element(),
            },
            Content::Context { .. } => match self.model.active_tab() {
                Some(c) => self.render_node(c.shown(), focused, self.pane_frame(), cx),
                None if self.documents.get("").is_some_and(|s| s.layout() == "loading") => div().size_full().into_any_element(),
                None => {
                    let key = crate::keys::listing().into_iter().find(|(_, _, a)| a == "space.new").map(|(_, k, _)| format!(" ({k})"));
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(c("dim"))
                        .child(format!("No space open. Make one{}.", key.unwrap_or_default()))
                        .into_any_element()
                }
            },
        }
    }

    fn render_slot(&self, slot: &str, cx: &mut Context<Self>) -> AnyElement {
        let in_overlay = slot.starts_with("overlay:") || self.overlays.iter().any(|o| o.layout.as_ref().is_some_and(|l| l.find(slot).is_some()));
        // A mod that is a pane in a tab: a click makes it the focused pane, and the
        // keyboard is its own (an editor, a board), like a terminal's.
        let in_pane = self.model.tab_of(slot).is_some();
        // A toast is as wide as its content, not as its overlay.
        let hugs = self.overlays.iter().any(|o| o.kind == OverlayKind::Toast && o.slot == slot);
        match self.copies.get(slot) {
            // A layout block from when the chat was a mod; empty while the surface has the view.
            Some(Copy { inst, .. }) if inst.name == "chat" && !self.canvas_state.doc.orchestrator.open => self.chat_body(),
            Some(Copy { changes: Some(view), .. }) => div().id(SharedString::from(format!("changes-{slot}"))).size_full().child(view.clone()).into_any_element(),
            Some(Copy { inst, .. }) if inst.name == "chat" => div().into_any_element(),
            Some(Copy { root: Some(root), inst, .. }) => div()
                .size_full()
                .key_context(format!("Mod mod = {}", inst.name).as_str())
                .when(in_pane, |d| {
                    let id = slot.to_owned();
                    d.on_any_mouse_down(cx.listener(move |this, _, _, cx| {
                        if this.focused_pane.as_deref() != Some(id.as_str()) {
                            this.model.focus_pane(&id);
                            this.focused_pane = Some(id.clone());
                            this.publish(cx);
                            this.save();
                            cx.notify();
                        }
                    }))
                })
                // Bare layout clicks leave the keyboard with the pane, but an input
                // or other focusable control owns the keyboard once it takes focus.
                .when(!in_overlay && !in_pane, |d| {
                    d.capture_any_mouse_down(cx.listener(|_, _, window, cx| {
                        cx.defer_in(window, |this, window, cx| this.refocus_pane(window, cx));
                    }))
                })
                // Popups size to their content, up to the window: a column, so a mod
                // root with `min_h(0)` can shrink and scroll. Layout mods fill their block.
                // Not cached here: ShellRoot caches the mod's view itself and draws its
                // spinners over it, waking only itself (GPUI rebuilds all under a cached
                // view that changed, so a spinner step would rebuild the mod).
                .map(|d| if in_overlay { d.h_auto().min_h_0().flex().flex_col().child(root.clone()) } else { d.child(root.clone()) })
                .when(hugs, |d| d.w_auto().min_w_0())
                .into_any_element(),
            Some(Copy { error, inst, .. }) => div()
                .id(SharedString::from(format!("err-{slot}")))
                .size_full()
                .p_2()
                .text_xs()
                .text_color(c("blocked"))
                .overflow_y_scroll()
                .child(format!("{} did not load:\n\n{}\n\nFix the files; Canopy retries on save.", inst.name, error.as_deref().unwrap_or("?")))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    /// Plain fallback for `"header": { "content": "tabs" }`.
    fn builtin_tabs(&self, n: &Node, cx: &mut Context<Self>) -> AnyElement {
        let active = n.active_child().map(|c| c.id.clone());
        let stack = n.id.clone();
        let mut row = div().size_full().flex().flex_row().bg(c("surface")).text_xs();
        for (i, ch) in n.children().iter().enumerate() {
            let (s, id) = (stack.clone(), ch.id.clone());
            let on = active.as_deref() == Some(ch.id.as_str());
            row = row.child(
                div()
                    .id(SharedString::from(format!("tab-{}", ch.id)))
                    .px_3()
                    .flex()
                    .items_center()
                    .text_color(if on { c("foreground") } else { c("muted") })
                    .when(on, |d| d.bg(c("raised")))
                    .on_click(cx.listener(move |this, _, w, cx| this.run("layout.select", json!({ "stack": s, "child": id }), w, cx)))
                    .child(ch.title.clone().unwrap_or_else(|| (i + 1).to_string())),
            );
        }
        row.into_any_element()
    }

    fn separator(&self, n: &Node, axis: Axis, gap: f32, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = axis == Axis::Row;
        let zoom = settings::zoom();
        let line = n.divider.as_ref().map(|d| (d.width * zoom, c(&d.color)));
        let width = pane_size::separator_width(n, gap) * zoom;
        let mut sep = div().flex_none().relative().flex().items_center().justify_center();
        sep = if row { sep.w(px(width)).h_full() } else { sep.h(px(width)).w_full() };
        if let Some((w, color)) = line {
            let top = traffic_light_divider_inset(n, axis, index, cfg!(target_os = "macos"), zoom) * zoom;
            if top > 0.0
                && let Some(Paint::Color(background)) = n.children().iter().filter(|child| !child.hidden).nth(index).and_then(|child| child.background.as_ref())
            {
                sep = sep.bg(c(background));
            }
            sep = sep.child(separator_line(row, w, color, top));
        }
        if n.resizable() {
            let container = n.id.clone();
            let hit = HANDLE.max(width);
            sep = sep.child(
                div()
                    .absolute()
                    .when(row, |d| d.top_0().bottom_0().left(px((width - hit) / 2.0)).w(px(hit)).cursor_col_resize())
                    .when(!row, |d| d.left_0().right_0().top(px((width - hit) / 2.0)).h(px(hit)).cursor_row_resize())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            if let Some(space) = this.model.space_of(&container)
                                && this.require_document(space.machine.as_deref()).is_err() { return; }
                            this.drag = Some(Drag { container: container.clone(), index, axis });
                            cx.stop_propagation();
                        }),
                    ),
            );
        }
        sep.into_any_element()
    }

    fn drag_to(&mut self, pos: Point<Pixels>) {
        let Some(d) = &self.drag else { return };
        let (container, index, axis) = (d.container.clone(), d.index, d.axis);
        let Some(node) = self.find_node_mut(&container).map(|n| n.clone()) else { return };
        if !node.resizable() { return; }
        let shown: Vec<&Node> = node.children().iter().filter(|c| !c.hidden && !c.overlay).collect();
        let (Some(a), Some(b)) = (shown.get(index), shown.get(index + 1)) else { return };
        let bounds = self.bounds.borrow();
        let (Some(ba), Some(bb)) = (bounds.get(&a.id).copied(), bounds.get(&b.id).copied()) else { return };
        drop(bounds);
        let (start, p) = match axis {
            Axis::Row => (f32::from(ba.left()), f32::from(pos.x)),
            Axis::Column => (f32::from(ba.top()), f32::from(pos.y)),
        };
        let (la, lb) = match axis {
            Axis::Row => (f32::from(ba.size.width), f32::from(bb.size.width)),
            Axis::Column => (f32::from(ba.size.height), f32::from(bb.size.height)),
        };
        // Measured on screen; sizes are stored as designed (unzoomed).
        let zoom = settings::zoom();
        let (la, lb, start, p) = (la / zoom, lb / zoom, start / zoom, p / zoom);
        let total = la + lb;
        // Squeezed and zero-size siblings cannot both keep the drag minimum.
        if total <= 48.0 { return; }
        let mut new_a = (p - start).clamp(24.0, total - 24.0);
        if let Some(min) = a.min {
            new_a = new_a.max(min);
        }
        if let Some(max) = a.max {
            new_a = new_a.min(max);
        }
        let new_a = new_a.min(total - 24.0);
        let (a_id, b_id) = (a.id.clone(), b.id.clone());
        let (sa, sb) = (a.size, b.size);
        let Some(parent) = self.find_node_mut(&container) else { return };
        let Some(children) = parent.children_mut() else { return };
        let set = |children: &mut Vec<Node>, id: &str, s: Span| {
            if let Some(n) = children.iter_mut().find(|n| n.id == id) {
                n.size = Some(s);
            }
        };
        match (sa, sb) {
            (Some(Span::Px { .. }), _) => set(children, &a_id, Span::Px { px: new_a.round() }),
            (_, Some(Span::Px { .. })) => set(children, &b_id, Span::Px { px: (total - new_a).round() }),
            _ => {
                let wa = match sa { Some(Span::Weight { weight }) => weight, _ => 1.0 };
                let wb = match sb { Some(Span::Weight { weight }) => weight, _ => 1.0 };
                let sum = wa + wb;
                set(children, &a_id, Span::Weight { weight: sum * new_a / total });
                set(children, &b_id, Span::Weight { weight: sum * (total - new_a) / total });
            }
        }
    }

    fn render_overlays(&self, viewport: Size<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        // Above the bar and beside the orchestrator, window px.
        let [toast_x, toast_bottom] = self.shell.toast(canvas_view::scale()).filter(|_| self.has_canvas())
            .unwrap_or([16., 16.].map(|n| n * settings::zoom()));
        let mut toast_y = 0.;
        // Windows under dialogs, popups and toasts; each kind in the order opened
        // (a window pressed last is last: on top).
        let order = self.overlays.iter().filter(|o| o.kind == OverlayKind::Window).chain(self.overlays.iter().filter(|o| o.kind != OverlayKind::Window));
        for o in order {
            let id = o.id.clone();
            // Up to 1: a share of the window (terminals in overlays want room, not px).
            let span = |v: f32, full: Pixels| if v <= 1.0 { full * v } else { settings::z(v) };
            let (mut w, mut h) = (span(o.size.width, viewport.width), span(o.size.height, viewport.height));
            // A menu never outgrows the window it floats in.
            if o.kind == OverlayKind::Popup {
                (w, h) = (w.min(viewport.width - px(16.)), h.min(viewport.height - px(16.)));
            }
            let sized = |v: f32| v > 0.0 || o.kind != OverlayKind::Window;
            // A toast is as wide as its content needs, and wears the raised surface.
            let toast = o.kind == OverlayKind::Toast;
            let raised = ai_elements::Tokens::of(cx).surfaces.raised;
            let content = match &o.layout {
                Some(l) => self.render_node(l, &HashSet::new(), None, cx),
                None => self.render_slot(&o.slot, cx),
            };
            let bounds = self.bounds.clone();
            let cover = format!("cover:overlay:{}", o.id);
            let mut measure = Some(canvas(move |b, _, _| { bounds.borrow_mut().insert(cover, b); }, |_, _, _, _| {})
                .absolute().top_0().left_0().size_full());
            let body = div()
                .id(SharedString::from(format!("ov-{}", o.id)))
                .relative()
                .children(if o.kind == OverlayKind::Dialog { None } else { measure.take() })
                .track_focus(&o.focus)
                // Esc stays with terminals (agents use it to interrupt) and windows.
                .when(o.layout.is_none() && o.kind.modal_keys(), |d| d.key_context("Overlay"))
                .when(sized(o.size.width), |d| if toast { d.max_w(w) } else { d.w(w) })
                .when(sized(o.size.height), |d| if o.fit { d.max_h(h) } else { d.h(h) })
                // Settings is a page of cards: it takes the corners of the raised surface.
                .when(!o.bare && !toast, |d| d.bg(c("popover")).border_1().border_color(c("border")).rounded(settings::z(if o.id == "settings" { settings::get().shell.raised.radius } else { 8.0 })).shadow_lg())
                .when(!o.bare && toast, |d| d.surface(&raised, window.rem_size()))
                .overflow_hidden()
                // A menu taller than the window scrolls instead of being cut off.
                .when(o.kind == OverlayKind::Popup, |d| d.overflow_y_scroll())
                .flex()
                // Scroll, hover and cursor stop here, not on the pane behind.
                .occlude()
                .when(o.kind != OverlayKind::Window, |d| d.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
                .child(content);
            match o.kind {
                OverlayKind::Window => out.push(self.render_window(o, body, viewport, cx)),
                OverlayKind::Dialog => out.push(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(hsla(0.0, 0.0, 0.0, 0.35))
                        .children(measure)
                        .occlude()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(!o.modal, |d| d.on_mouse_down(MouseButton::Left, cx.listener(move |this, _, w, cx| this.close_overlay(&id, w, cx))))
                        // Tab and Shift+Tab go round the dialog's controls and stay in it.
                        .child(body.focus_trap(SharedString::from(format!("trap-{}", o.id)), &o.focus))
                        .into_any_element(),
                ),
                // Stands on the foot of the spaces strip, always as tall. Opened by a click it takes
                // every click until it closes: one on its own button closes it, and none reaches the
                // files under it. Opened by the pointer resting there, it goes when the pointer does.
                OverlayKind::Popup if canvas_view::is_tool(&o.id) && o.above => {
                    let drawn = self.bounds.borrow().get(&format!("cover:overlay:{}", o.id)).map(|_| Bounds::new(o.at, Size::default()));
                    let passes = self.tool_passes(&o.id);
                    let body = div().absolute().left(o.at.x).bottom(viewport.height - o.at.y).child(body
                        .on_hover(cx.listener(|this, over: &bool, window, cx| this.hover_card(*over, window, cx)))
                        .capture_any_mouse_down(cx.listener(|this, _, window, cx| this.keep_tool(window, cx))));
                    let close = cx.listener(move |this, _: &MouseDownEvent, w, cx| this.close_overlay(&id, w, cx));
                    out.push(
                        div().id("tool-backdrop").absolute().inset_0().when(!passes, |d| d.occlude().on_any_mouse_down(close))
                            .child(canvas_view::pop(&o.id, drawn, body, window, cx))
                            .into_any_element(),
                    );
                }
                OverlayKind::Popup => {
                    let at = match o.top {
                        // Centered, hanging from `offset` px below the top (a drop-down from a bar).
                        Some(off) => point((viewport.width - w) / 2.0, settings::z(off)),
                        None => o.at,
                    };
                    out.push(
                        div()
                            .absolute()
                            .inset_0()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, w, cx| this.close_overlay(&id, w, cx)))
                            .on_mouse_down(MouseButton::Right, cx.listener({
                                let id = o.id.clone();
                                move |this, _, w, cx| this.close_overlay(&id, w, cx)
                            }))
                            .child(position_popup(at, o.above, body))
                            .into_any_element(),
                    );
                }
                OverlayKind::Toast => {
                    let drawn = self.bounds.borrow().get(&format!("cover:overlay:{}", o.id)).copied();
                    let at = div().absolute().right(px(toast_x)).bottom(px(toast_bottom) + settings::z(toast_y)).child(body);
                    out.push(canvas_view::pop(&o.id, drawn, at, window, cx).into_any_element());
                    // Its height as last drawn (an expanded toast is taller); 48 before the first frame.
                    toast_y += drawn.map_or(48.0, |b| f32::from(b.size.height) / settings::zoom()) + 8.0;
                }
            }
        }
        out
    }
}

/// A view drawn again only when it changed: a terminal's output then
/// redraws that terminal, not every mod and pane in the window.
pub(crate) fn cached<V: Render>(view: &Entity<V>) -> AnyElement {
    view.clone().cached(StyleRefinement::default().size_full()).into_any_element()
}

pub(crate) fn shown_terminal(view: &Entity<TerminalView>, cx: &App) -> AnyElement {
    view.read(cx).mark_shown();
    cached(view)
}

fn remember_pane(history: &mut Vec<String>, id: &str) {
    if history.last().is_some_and(|last| last == id) {
        return;
    }
    history.retain(|pane| pane != id);
    history.push(id.to_owned());
}

/// Prefer the most recently focused pane along the nearest edge. Unvisited
/// panes fall back to overlap and layout order, ignoring subpixel split noise.
fn nearest(cur: Bounds<Pixels>, dir: &str, candidates: impl IntoIterator<Item = (String, Bounds<Pixels>)>, history: &[String]) -> Option<String> {
    let overlap = |a0: Pixels, a1: Pixels, b0: Pixels, b1: Pixels| f32::from(a1.min(b1) - a0.max(b0)).max(0.0);
    let cmp = |a: f32, b: f32| if (a - b).abs() < 1.0 { std::cmp::Ordering::Equal } else { a.total_cmp(&b) };
    candidates
        .into_iter()
        .filter_map(|(id, r)| {
            let (gap, ov) = match dir {
                "left" => (f32::from(cur.left() - r.right()), overlap(cur.top(), cur.bottom(), r.top(), r.bottom())),
                "right" => (f32::from(r.left() - cur.right()), overlap(cur.top(), cur.bottom(), r.top(), r.bottom())),
                "up" => (f32::from(cur.top() - r.bottom()), overlap(cur.left(), cur.right(), r.left(), r.right())),
                _ => (f32::from(r.top() - cur.bottom()), overlap(cur.left(), cur.right(), r.left(), r.right())),
            };
            let recent = history.iter().position(|pane| pane == &id);
            (gap > -2.0 && ov > 0.0).then_some((gap, recent, ov, id))
        })
        .reduce(|best, next| if cmp(next.0, best.0).then(best.1.cmp(&next.1)).then(cmp(best.2, next.2)).is_lt() { next } else { best })
        .map(|(_, _, _, id)| id)
}

fn position_popup(at: Point<Pixels>, above: bool, body: Stateful<Div>) -> Anchored {
    if above {
        return anchored().anchor(gpui::Anchor::BottomLeft).position(at).snap_to_window_with_margin(px(8.)).child(body);
    }
    anchored()
        .position(point(at.x.max(px(8.0)), at.y.max(px(8.0))))
        .snap_to_window_with_margin(px(8.0))
        .child(body)
}

/// An overlay's blocks get ids of their own (`<overlay>/<id>`), and its mods learn the overlay.
fn overlay_layout(mut n: Node, overlay: &str) -> Node {
    fn walk(n: &mut Node, overlay: &str, seq: &mut usize) {
        *seq += 1;
        n.id = if n.id.is_empty() { format!("ov{overlay}/{seq}") } else { format!("ov{overlay}/{}", n.id) };
        if let Kind::Block { content: Content::Mod { props, .. } } = &mut n.kind {
            if !props.is_object() {
                *props = json!({});
            }
            props["overlay"] = json!(overlay);
        }
        for c in n.children_mut().into_iter().flatten() {
            walk(c, overlay, seq);
        }
    }
    walk(&mut n, overlay, &mut 0);
    n
}

/// What a terminal's folder last said about its repo, and what ran there then.
struct FolderCheck {
    cwd: String,
    busy: bool,
    /// A repo, or git couldn't say (a machine unreachable): worth a look again.
    repo: bool,
}

/// An agent working, or a program other than the shell in front (an agent
/// between turns isn't, even started from a shell).
fn busy(rec: &Value) -> bool {
    let program = |k: &str| rec["program"][k].as_bool() == Some(true);
    rec["status"] == "working" || !(program("shell") || program("agent"))
}

/// Whether to ask a terminal's folder for its repo and branch again: only when
/// the answer could have changed. It moved, a command or an agent's turn just
/// ended there (a checkout, a commit), or the window just came forward after
/// time away (`stale`: a commit in another app), for a repo.
fn recheck(last: Option<&FolderCheck>, cwd: &str, busy: bool, stale: bool) -> bool {
    let Some(last) = last else { return true };
    last.cwd != cwd || (last.busy && !busy) || (stale && last.repo)
}

/// Set once the app starts quitting, the OS ending the session included: the
/// saved layout stays as it was.
pub static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The repo a folder is in (a worktree counts as its main checkout's), else the
/// folder itself, and the branch; and whether it is a repo (or git couldn't say).
fn folder_info(cwd: &str, home: &str, on: Option<&str>) -> (model::FolderInfo, bool) {
    let none = model::FolderInfo { top: cwd.into(), branch: None };
    if on.is_none() && cwd == home {
        return (none, false);
    }
    let args = ["-C", cwd, "rev-parse", "--show-toplevel", "--abbrev-ref", "HEAD"].map(str::to_owned);
    let ran = match on {
        Some(m) => mods::run_remote(m, "git", &args, None).ok().map(|(code, out, err)| (code == 0, out, err)),
        None => crate::spawn::command("git").args(&args).output().ok().map(|o| (o.status.success(), o.stdout, o.stderr)),
    };
    let Some((true, out, _)) = ran else {
        // Only git's own "no" means no repo; a failed run, a repo without commits
        // or one git won't read are asked again.
        let no = ran.is_some_and(|(_, _, err)| String::from_utf8_lossy(&err).to_lowercase().contains("not a git repository"));
        return (none, !no);
    };
    let out: Vec<String> = String::from_utf8_lossy(&out).lines().map(str::to_owned).collect();
    let [top, head] = out.as_slice() else { return (none, true) };
    let branch = (head != "HEAD").then(|| head.clone());
    (model::FolderInfo { top: top.clone(), branch }, true)
}

fn terminal_block<'a>(chrome: &'a Node, focused: Option<&str>) -> Option<&'a Node> {
    let id = focused?;
    chrome.visible_blocks().into_iter().find(|n| n.id == id && n.terminal().is_some())
}

/// The terminal block `id` in a window's layout (an overlay with blocks).
fn overlay_terminal_block<'a>(overlays: &'a [Overlay], id: Option<&str>) -> Option<&'a Node> {
    let id = id?;
    overlays.iter().filter_map(|o| o.layout.as_ref()).find_map(|l| l.visible_blocks().into_iter().find(|n| n.id == id && n.terminal().is_some()))
}

#[derive(Debug, PartialEq)]
enum SwapBy<'a> {
    Direction(&'a str),
    Target(&'a str),
}

fn swap_with_neighbor(model: &mut Model, from: &str, explicit: bool, neighbor: Option<String>) -> Result<(), String> {
    if explicit && model.tab_of(from).and_then(|c| c.root.find(from)).is_none_or(|n| !n.is_pane()) {
        return Err(format!("no pane {from:?}"));
    }
    let shown = model.active_tab().is_some_and(|c| c.shown().visible_blocks().iter().any(|n| n.id == from));
    if explicit && !shown {
        return Err(format!("pane.swap direction needs a pane in the shown tab, not {from:?}"));
    }
    if let Some(to) = neighbor
        && let Some(ctx) = model.tab_of(from).map(|c| c.id.clone())
        && let Some(c) = model.tab_mut(&ctx)
    {
        c.root.swap(from, &to);
    }
    Ok(())
}

fn swap_by(args: &Value) -> Result<SwapBy<'_>, String> {
    if args.get("direction").is_some_and(|d| !d.is_string() && !d.is_null()) {
        return Err("pane.swap direction must be a string (or null to omit it)".into());
    }
    match (AppWindow::arg(args, "direction"), AppWindow::arg(args, "target")) {
        (Some(_), Some(_)) => Err("pane.swap takes direction or target, not both".into()),
        (None, None) => Err("pane.swap needs direction or target".into()),
        (None, Some(target)) => Ok(SwapBy::Target(target)),
        (Some(dir @ ("left" | "right" | "up" | "down")), None) => Ok(SwapBy::Direction(dir)),
        (Some(dir), None) => Err(format!("pane.swap direction is left, right, up or down, not {dir:?}")),
    }
}

fn needs_model_pane(name: &str, args: &Value) -> bool {
    match name {
        "pane.split" | "pane.close" | "pane.zoom" | "pane.swap" | "terminal.show" => AppWindow::arg(args, "pane").is_none(),
        "pane.go" => true,
        "terminal.open" | "terminal.keep" => matches!(AppWindow::arg(args, "place"), Some("right" | "down")),
        _ => false,
    }
}

/// A failed implicit folder gets one retry in the machine's home, without local probes.
fn run_following_folder(mut folder: String, follow: bool, on: Option<&str>, mut run: impl FnMut(Option<String>) -> anyhow::Result<String>) -> anyhow::Result<(String, String)> {
    let result = run(Some(folder.clone()).filter(|f| !f.is_empty()));
    let address = match result {
        // A missing folder and a missing program both report spawn_failed. The holder's
        // timeout may still create a terminal, so never retry that ambiguous outcome.
        Err(e) if follow && !folder.is_empty() && crate::hc::error_kind(&e) == Some("spawn_failed") && !format!("{e:#}").contains("the holder did not answer") => {
            folder = if on.is_some() { String::new() } else { home() };
            run(Some(folder.clone()).filter(|f| !f.is_empty()))?
        }
        result => result?,
    };
    Ok((address, folder))
}

fn new_space_machine(args: &Value, person: bool, model: &Model) -> Option<String> {
    args.get("machine").and_then(Value::as_str)
        .or_else(|| if person { model.active_space().and_then(|s| s.machine.as_deref()) } else { None })
        .filter(|m| !m.is_empty()).map(str::to_owned)
}

fn home() -> String {
    mods::home().to_string_lossy().into_owned()
}

fn mod_overlay(dir: &std::path::Path) -> Value {
    let meta: Value = std::fs::read_to_string(dir.join("mod.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    meta.get("overlay").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}))
}

/// The width of one menu box in defaults/mods/menu/main.js (WIDTH there).
pub(crate) const MENU_BOX: f32 = 220.0;

/// Where a menu frame (`frame` wide, its first box `one` wide) starts when it would run past the
/// right edge at `x`: moved left so the first box stays under the pointer. None when it fits or has no submenu room.
fn menu_flip(x: Pixels, frame: Pixels, one: Pixels, viewport: Pixels) -> Option<Pixels> {
    (frame > one && x + frame + px(8.) > viewport).then(|| (x - (frame - one)).max(px(8.)))
}

fn terminal_menu_spec(name: &str, defaults: &Value, tab: MenuTab, target: Value) -> Value {
    json!({ "mod": name, "kind": "popup",
        "width": defaults.get("width").and_then(Value::as_f64).unwrap_or(220.0),
        "height": defaults.get("height").and_then(Value::as_f64).unwrap_or(260.0),
        "frame": defaults.get("frame").cloned().unwrap_or(Value::Null),
        "props": { "tab": tab.name(), "target": target } })
}

fn num_in(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

/// A floating mod's slot and copy (it's told its float id). `visible` and
/// `owned_mods` must build the same, or a kept copy is dropped.
fn float_mod(id: &str, name: &str, props: &Value) -> (String, Instance) {
    let mut props = if props.is_object() { props.clone() } else { json!({}) };
    props["float"] = json!(id);
    (floats::slot(id), Instance { name: name.to_owned(), props })
}

/// A pane header's slot and copy, told which pane it sits on (a mod pane has no terminal).
fn pane_header_mod(n: &Node, name: &str, props: &Value) -> (String, Instance) {
    let mut props = if props.is_object() { props.clone() } else { json!({}) };
    props["pane"] = json!(n.id);
    props["terminal"] = json!(n.terminal());
    (format!("{}#frame", n.id), Instance { name: name.to_owned(), props })
}

/// Every node shown on screen (hidden ones and inactive stack children skipped).
fn visible_nodes(n: &Node) -> Vec<&Node> {
    if n.hidden {
        return vec![];
    }
    let mut out = vec![n];
    match &n.kind {
        Kind::Stack { .. } => {
            if let Some(c) = n.active_child() {
                out.extend(visible_nodes(c));
            }
        }
        _ => {
            for c in n.children() {
                out.extend(visible_nodes(c));
            }
        }
    }
    out
}

fn fill_ids(n: &mut Node, m: &mut Model) {
    n.fill_ids(&mut || m.fresh_id("n"));
}

/// Puts a block along one side of the chrome.
fn dock(root: &mut Node, block: Node, place: &str, wrapper_id: String) {
    let axis = if matches!(place, "top" | "bottom") { Axis::Column } else { Axis::Row };
    let first = matches!(place, "left" | "top");
    if root.axis() == Some(axis) {
        let c = root.children_mut().unwrap();
        if first { c.insert(0, block) } else { c.push(block) }
        return;
    }
    let mut old = std::mem::replace(root, Node::new("", Kind::Row { children: vec![] }));
    let toast = old.toast.take();
    let terminal_menu = old.terminal_menu.take();
    let children = if first { vec![block, old] } else { vec![old, block] };
    let mut wrapper = Node::container(wrapper_id, axis, children);
    wrapper.toast = toast;
    wrapper.terminal_menu = terminal_menu;
    wrapper.divider = Some(Line { width: 1.0, color: "border".into() });
    *root = wrapper;
}

fn sized(slot: Div, n: &Node, axis: Axis, total_weight: f32) -> Div {
    let mut slot = slot;
    let row = axis == Axis::Row;
    match n.size {
        Some(Span::Px { px: v }) => {
            slot = slot.flex_none();
            slot = if row { slot.w(settings::z(v)).h_full() } else { slot.h(settings::z(v)).w_full() };
        }
        _ => {
            let w = pane_size::weight(n);
            let s = slot.style();
            s.flex_grow = Some(w / total_weight);
            s.flex_shrink = Some(1.0);
            s.flex_basis = Some(relative(0.).into());
            slot = if row { slot.h_full() } else { slot.w_full() };
        }
    }
    if let Some(min) = n.min {
        slot = if row { slot.min_w(settings::z(min)) } else { slot.min_h(settings::z(min)) };
    }
    if let Some(max) = n.max {
        slot = if row { slot.max_w(settings::z(max)) } else { slot.max_h(settings::z(max)) };
    }
    slot
}

/// What a terminal runs now (core's `foreground`), else what it started with.
pub(crate) fn running_argv(rec: &serde_json::Map<String, Value>) -> Option<&Value> {
    rec.get("foreground").and_then(|f| f.get("argv")).filter(|a| a.as_array().is_some_and(|a| !a.is_empty())).or_else(|| rec.get("argv"))
}

/// Whether the core's record still puts a terminal in this space and tab and
/// it still runs. A listing taken just before it ended still shows it running,
/// and labels outlive the program: putting it back would show a dead pane.
fn adoptable(record: &Value, space: &str, tab: Option<&str>, machine: Option<&str>) -> bool {
    let label = record.pointer("/labels/herdr.space").and_then(Value::as_str);
    let labeled_tab = record.pointer("/labels/herdr.tab").and_then(Value::as_str).filter(|s| !s.is_empty());
    record["state"] == "live"
        && label == Some(crate::mirror::local(space, machine))
        && labeled_tab == tab.map(|t| crate::mirror::local(t, machine))
}

fn program_of(report: &Value, argv: Option<&Value>) -> Value {
    let app = report.get("app").and_then(Value::as_str);
    let argv: Vec<String> = argv.and_then(Value::as_array).into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect();
    crate::programs::of(app, &argv)
}

fn apply_look(el: Div, n: &Node, focused: bool, canvas: Option<&str>) -> Div {
    let mut el = el;
    let focus = n.focus.as_ref().filter(|_| focused);
    if let Some(bg) = focus.and_then(|f| f.background.as_ref()) {
        el = el.bg(c(bg));
    } else if let Some(bg) = &n.background {
        el = paint(el, bg, canvas);
    }
    if let Some(line) = pane_size::node_border(n, focused) {
        el = el.border(settings::z(line.width)).border_color(c(&line.color));
    }
    if let Some(r) = n.radius {
        el = el.rounded(settings::z(r));
    }
    if n.padding.is_some() {
        let (y, x) = pane_size::padding(n);
        el = el.py(settings::z(y)).px(settings::z(x));
    }
    shadow(el, n.shadow.as_deref())
}

/// A color or gradient paints the element; an image is a layer behind
/// whatever comes after it. Layout overlays resolve "canvas" to the person's
/// canvas color override so their fades match the canvas.
fn paint(el: Div, bg: &Paint, canvas: Option<&str>) -> Div {
    let c = |name: &str| c(if name == "canvas" { canvas.unwrap_or(name) } else { name });
    match bg {
        Paint::Color(name) => el.bg(c(name)),
        Paint::Gradient { gradient: [a, b], angle } => {
            // "transparent" is the other end at zero opacity, so the fade never passes through black.
            let end = |this: &str, other: &str| if this == "transparent" { c(other).opacity(0.) } else { c(this) };
            el.bg(linear_gradient(*angle, linear_color_stop(end(a, b), 0.), linear_color_stop(end(b, a), 1.)))
        }
        Paint::Image { image, fit } => {
            let fit = match fit {
                Fit::Cover => ObjectFit::Cover,
                Fit::Contain => ObjectFit::Contain,
            };
            el.child(img(mods::app_dir().join(image)).absolute().top_0().left_0().size_full().object_fit(fit))
        }
    }
}

fn shadow(el: Div, s: Option<&str>) -> Div {
    match s {
        Some("sm") => el.shadow_sm(),
        Some("md") => el.shadow_md(),
        Some("lg") => el.shadow_lg(),
        _ => el,
    }
}

impl Render for AppWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        { self.renders += 1; }
        self.sync_browser_inputs(window, cx);
        self.release_pdf_drops(window, cx);
        self.place_shell(window);
        self.move_sides(window, cx);
        self.sync_fields(window, cx);
        self.sync_viewport(window, cx);
        self.sync_drawing(window, cx);
        // Window size and toolbar or status coverage determine the area the split tree fills.
        if self.tile_geometry_changed(window) { cx.defer_in(window, |this, window, cx| this.tile_canvas(false, window, cx)); }
        self.sync_pdf_visibility(window, cx);
        self.sync_panes(cx);
        self.sync_chat(window, cx);
        // Keys on the canvas itself are commands (Space pans), not typing, so the pointer stays.
        let canvas_focused = self.focus.is_focused(window);
        // A pane taking focus can receive the release of Space held on the canvas.
        if !canvas_focused { self.canvas_state.space_down = false; }
        cx.set_cursor_hide_mode(if canvas_focused { gpui::CursorHideMode::Never } else { gpui::CursorHideMode::OnTyping });
        crate::bench::count(&crate::bench::WINDOW);
        let _timed = crate::bench::timed(&crate::bench::WINDOW_US);
        crate::bench::frame_start();
        crate::terminal::next_frame();
        window.set_rem_size(px(settings::ui_font_size()));
        // A terminal the person clicked into becomes the focused pane.
        let clicked = self
            .terms
            .iter()
            .find(|(_, t)| t.focus.is_focused(window))
            .map(|(id, _)| id.clone());
        if clicked.is_some() && self.focused_block.take().is_some() {
            self.publish(cx);
        }
        // A window's terminal with the keyboard is what focused() reports; the pane under it stays.
        let in_window = overlay_terminal_block(&self.overlays, clicked.as_deref()).map(|n| n.id.clone());
        if in_window != self.window_terminal {
            self.window_terminal = in_window;
            self.publish(cx);
        }
        if let Some(id) = clicked
            && self.focused_pane.as_deref() != Some(id.as_str())
            && (self.model.tab_of(&id).is_some() || terminal_block(&self.chrome, Some(&id)).is_some())
        {
            self.model.focus_pane(&id);
            self.focused_pane = Some(id);
            self.synced_model_pane = self.model.focused_pane();
            self.publish(cx);
        }
        self.tick_floats(window);
        self.apply_titlebar(window);
        #[cfg(target_os = "macos")]
        crate::macos::set_view(&self.canvas_state.doc.view, cx);
        if mods::publish_window(self.window_json(window)) {
            self.refresh_snapshot_mods(cx);
        }
        let focused = self.focused_path(window, cx);
        self.layout_overlay_bounds.borrow_mut().clear();
        let tree = self.render_node(&self.chrome, &focused, None, cx);
        // Inside the frame, so a system title bar or strip stays above both.
        let tree = self.with_orchestrator(tree, window, cx);
        let tree = self.window_frame(tree, window, cx);
        let overlays = self.render_overlays(window.viewport_size(), window, cx);
        // Everything on screen is marked by now; the rest gives its drawing back.
        for t in self.terms.values() {
            if !t.view.read(cx).on_screen_this_frame() { t.view.update(cx, |v, cx| v.rest_soon(cx)); }
        }
        let tracker = self.float_tracker(cx);
        let win_tracker = self.window_tracker(cx);
        let pane_drag = self.pane_drag_layer(cx);
        div()
            .id("herdr")
            // Space held while the canvas itself has focus: drag pans.
            // A focused terminal (side panel) still gets its own space.
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let k = &e.keystroke;
                if k.key == "space" && !k.modifiers.modified() && !this.canvas_state.space_down
                    && this.has_canvas() && !this.canvas_state.mode && this.focus.is_focused(window)
                {
                    this.canvas_state.space_down = true;
                    cx.notify();
                }
                // Escape, once whatever is inside has had it, leaves an entered pane that has no
                // use of its own for it (a terminal or a page does).
                if k.key == "escape" && !k.modifiers.modified() && this.escape_leaves_pane() {
                    this.canvas_keyboard("canvas.mode", &json!({}), true, window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, window, cx| {
                if !e.modifiers.modified() { this.voice_release(cx); }
                this.switch_modifiers(e.modifiers, window, cx);
                this.canvas_modifiers(e.modifiers, window, cx)
            }))
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.hide_key_hints(window, cx);
                if ev.keystroke.key == "escape" && this.end_switch(None, window, cx) { return cx.stop_propagation(); }
                if this.pdf_selection_key(&ev.keystroke, window, cx) { cx.stop_propagation(); }
            }))
            .on_key_up(cx.listener(|this, e: &KeyUpEvent, _, cx| {
                this.voice_release(cx);
                if e.keystroke.key == "space" && std::mem::take(&mut this.canvas_state.space_down) {
                    cx.notify();
                }
            }))
            .track_focus(&self.focus)
            // `layout:<name>` key sections apply while that layout shows, `canvas` while one with a
            // canvas does.
            .key_context(format!("Canopy layout = {}{}", self.layout_name, if self.has_canvas() { " CanvasWindow" } else { "" }).as_str())
            .size_full()
            .relative()
            .bg(c("background"))
            .text_color(c("foreground"))
            .font_family(settings::get().ui_font_family.clone())
            .on_action(cx.listener(|this, a: &ShellAction, w, cx| {
                // Canvas-only keys reach a focused terminal untouched.
                if matches!(a.id(), "canvas.close" | "canvas.undo" | "canvas.select_all") && !this.focus.is_focused(w) {
                    cx.propagate();
                    return;
                }
                // Nothing to search here: the chord goes to whoever has the keyboard.
                if a.id() == "file.find" && !this.has_find_target(w, cx) {
                    cx.propagate();
                    return;
                }
                // Nothing selected: the copy chord goes to the program (#216).
                if a.id() == "terminal.copy" {
                    if !this.copy_key(w, cx) {
                        cx.propagate();
                    }
                    return;
                }
                this.run_action(a.id(), w, cx);
            }))
            .on_action(cx.listener(|this, a: &crate::keys::CommandBinding, w, cx| {
                match a.command() {
                    Ok((name, args)) => {
                        if matches!(name.as_str(), "canvas.close" | "canvas.undo" | "canvas.select_all") && args.get("terminal").is_none() && !this.focus.is_focused(w) {
                            cx.propagate();
                            return;
                        }
                        #[cfg(target_os = "macos")]
                        if let Some(action) = crate::macos::action(&name) {
                            w.dispatch_action(action, cx);
                            return;
                        }
                        this.run_key(&name, args, w, cx);
                    }
                    Err(error) => this.command_error("Key binding", &error, w, cx),
                }
            }))
            // Ctrl (Cmd) alone shows links in the pane under the pointer, focused or not.
            .on_modifiers_changed(cx.listener(|this, _: &ModifiersChangedEvent, _, cx| {
                for t in this.terms.values() {
                    if t.view.read(cx).hovered() {
                        t.view.update(cx, |_, cx| cx.notify());
                    }
                }
            }))
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" && this.pane_drag.is_some() {
                    this.cancel_pane_drag(cx);
                    cx.stop_propagation();
                }
            }))
            .capture_any_mouse_down(cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                this.pointer = ev.position;
                if ev.button == MouseButton::Left { this.selection_press(ev.position, cx); }
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.drag.is_none() {
                    return;
                }
                if ev.pressed_button != Some(MouseButton::Left) {
                    this.drag = None;
                    this.save();
                    this.publish(cx);
                    return;
                }
                this.drag_to(ev.position);
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, window, cx| {
                this.drag_from = None;
                if this.drag.take().is_some() {
                    this.save();
                    // Mods see the new sizes (the sidebar picks its rail by width).
                    this.publish(cx);
                    this.flush_documents(false, window, cx);
                }
            }))
            .child(tree)
            .children(overlays)
            .children(self.selection_bar(cx))
            .children(self.pdf_selection_bar(window, cx))
            .child(self.drag_tracker(cx))
            .children(tracker)
            .children(win_tracker)
            .children(self.image_region_tracker(cx))
            .child(pane_drag)
            .child(crate::bench::frame_end())
            .children(self.browser_masks(cx))
    }
}

/// True for a layout preview whose bytes are the shipped ones, like the startup
/// install writes. `invalidate_svg` dirties the window, so an idle canvas would
/// draw once more for nothing. shortcut: an edit reverted to the shipped bytes
/// before its event is handled leaves a stale cached preview, until restart.
fn is_shipped_preview(path: &std::path::Path) -> bool {
    LAYOUT_PREVIEWS.iter().any(|(name, text)| path == std::path::Path::new("layouts").join(name) && std::fs::read(mods::app_dir().join(path)).is_ok_and(|b| b == text.as_bytes()))
}

fn invalidate_asset(path: &std::path::Path, window: &mut Window, cx: &mut gpui::App) {
    let key = gpui_shell::AppAssets::cache_key(&path.to_string_lossy());
    // Dropping a cached image redraws too: a replayed pane must not keep showing it.
    if invalidate_image(&gpui::Resource::Embedded(key.clone()), window, cx) { window.refresh(); }
    // Redraws the window, so only for the files that can be in the SVG atlas.
    if path.extension().is_some_and(|e| e == "svg") { window.invalidate_svg(&key); }
}

/// Whether a decoded image was cached (and so dropped).
fn invalidate_image(resource: &gpui::Resource, window: &mut Window, cx: &mut gpui::App) -> bool {
    let dropped = if let Some(Ok(old)) = cx.cached_asset::<gpui::ImgResourceLoader>(resource) {
        cx.drop_image(old, Some(window));
        true
    } else { false };
    cx.remove_asset::<gpui::ImgResourceLoader>(resource);
    dropped
}

/// The changed paths, plus the files inside changed mod folders (a folder
/// renamed into place arrives as one event). Runs on the UI thread: skips what
/// the watcher ignores (hidden, `node_modules`) and stops at a mod-sized limit.
fn changed_asset_paths(home: &std::path::Path, changed: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    const MAX_FILES: usize = 2000;
    let mut paths: std::collections::BTreeSet<_> = changed.iter().cloned().collect();
    let mut seen = std::collections::HashSet::new();
    let mut pending: Vec<_> = changed.iter().filter(|p| p.starts_with("mods")).cloned().collect();
    while let Some(path) = pending.pop() {
        // Do not follow symlinks out of the mod folder (or into a cycle).
        if !seen.insert(path.clone()) || !home.join(&path).symlink_metadata().is_ok_and(|m| m.is_dir()) { continue; }
        let Ok(entries) = std::fs::read_dir(home.join(&path)) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || name == "node_modules" { continue; }
            let child = path.join(&*name);
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                pending.push(child);
            } else if paths.len() < MAX_FILES {
                paths.insert(child);
            } else {
                return paths.into_iter().collect();
            }
        }
    }
    paths.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use gpui::{div, point, px, size, Context, IntoElement, Render, TestAppContext, Window};
    use gpui::prelude::*;
    use crate::menu::MenuTab;

    /// The suite once spent most of its time loading the user's shell profile, twice per window.
    #[cfg(unix)]
    #[test]
    fn tests_never_ask_the_users_shell_or_apps() {
        assert_eq!(super::shell(), "/bin/sh");
        assert!(crate::programs::installed_apps(&["Finder".into()], None).unwrap().is_empty());
    }

    #[test]
    fn toasts_become_overlay_specs() {
        let full = super::Toast { title: "T".into(), body: Some("B".into()), level: super::Level::Error, action: Some(("pane.focus".into(), serde_json::json!({"pane": "p2"}))) };
        assert_eq!(super::toast_json(&full), serde_json::json!({"kind":"toast","notification":{"title":"T","body":"B","level":"error","action":{"name":"pane.focus","args":{"pane":"p2"}}}}));
        let bare = super::Toast { title: "T".into(), body: None, level: super::Level::Info, action: None };
        assert_eq!(super::toast_json(&bare), serde_json::json!({"kind":"toast","notification":{"title":"T","level":"info"}}));
        let levels = [super::Level::Info, super::Level::Success, super::Level::Error].map(super::Level::name);
        assert_eq!(levels, ["info", "success", "error"]);
    }

    #[test]
    fn going_back_into_a_split_column_takes_its_top_pane_whatever_the_fractions() {
        let r = |x: f32, y: f32, w: f32, h: f32| gpui::Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        // An odd height splits into halves a fraction apart, the bottom one larger.
        let column = || vec![("top".to_owned(), r(0.0, 0.0, 400.0, 300.4)), ("bottom".to_owned(), r(0.0, 300.4, 400.0, 300.6))];
        assert_eq!(super::nearest(r(401.0, 0.0, 399.0, 601.0), "left", column(), &[]).as_deref(), Some("top"));
        // More overlap by a pixel or more still decides.
        assert_eq!(super::nearest(r(401.0, 250.0, 399.0, 351.0), "left", column(), &[]).as_deref(), Some("bottom"));
        // A visited pane wins even when an unvisited pane has more overlap.
        assert_eq!(super::nearest(r(401.0, 250.0, 399.0, 351.0), "left", column(), &["top".to_owned()]).as_deref(), Some("top"));
    }

    #[test]
    fn directional_round_trips_return_to_the_recent_pane_in_either_split() {
        let r = |x: f32, y: f32, w: f32, h: f32| gpui::Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        for (a, b, other, out, back) in [
            (r(0.0, 0.0, 400.0, 300.4), r(0.0, 300.4, 400.0, 300.6), r(401.0, 0.0, 399.0, 601.0), "right", "left"),
            (r(0.0, 0.0, 300.4, 400.0), r(300.4, 0.0, 300.6, 400.0), r(0.0, 401.0, 601.0, 399.0), "down", "up"),
        ] {
            let split = || vec![("a".to_owned(), a), ("b".to_owned(), b)];
            assert_eq!(super::nearest(other, back, split(), &[]).as_deref(), Some("a"));
            let mut history = Vec::new();
            for (id, bounds) in [("a", a), ("b", b), ("a", a)] {
                super::remember_pane(&mut history, id);
                assert_eq!(super::nearest(bounds, out, vec![("other".to_owned(), other)], &history).as_deref(), Some("other"));
                super::remember_pane(&mut history, "other");
                assert_eq!(super::nearest(other, back, split(), &history).as_deref(), Some(id));
                super::remember_pane(&mut history, id);
            }
            assert_eq!(history.len(), 3);
            // Recency cannot select a pane outside the requested direction.
            assert_eq!(super::nearest(other, out, split(), &history), None);
        }
    }

    #[test]
    fn terminal_folders_retry_only_definite_spawn_failures_in_home() {
        let failed = |message| anyhow::Error::new(crate::hc::RpcError(serde_json::json!({"message": message, "data": {"kind": "spawn_failed"}})));
        let mut folders = Vec::new();
        let result = super::run_following_folder("deleted".into(), true, None, |folder| {
            folders.push(folder.clone());
            if folder.as_deref() == Some("deleted") { Err(failed("invalid directory")) } else { Ok("t2".into()) }
        }).unwrap();
        assert_eq!(folders, vec![Some("deleted".into()), Some(super::home())]);
        assert_eq!(result, ("t2".into(), super::home()));
        let result = super::run_following_folder("/remote/deleted".into(), true, Some("remote"), |folder| {
            if folder.is_some() { Err(failed("invalid directory")) } else { Ok("remote/t2".into()) }
        }).unwrap();
        assert_eq!(result, ("remote/t2".into(), String::new()));
        for (follow, folder, message) in [(false, "explicit", "invalid directory"), (true, "", "invalid directory"), (true, "inherited", "the holder did not answer")] {
            let mut calls = 0;
            assert!(super::run_following_folder(folder.into(), follow, None, |_| { calls += 1; Err(failed(message)) }).is_err());
            assert_eq!(calls, 1);
        }
        let mut calls = 0;
        assert!(super::run_following_folder("inherited".into(), true, None, |_| { calls += 1; Err(anyhow::anyhow!("lost the core")) }).is_err());
        assert_eq!(calls, 1);
        let mut calls = 0;
        let result = super::run_following_folder("existing".into(), true, None, |_| { calls += 1; Ok("t1".into()) }).unwrap();
        assert_eq!(calls, 1);
        assert_eq!(result, ("t1".into(), "existing".into()));
        let mut calls = 0;
        let error = super::run_following_folder("deleted".into(), true, None, |_| { calls += 1; Err(failed(if calls == 1 { "first" } else { "second" })) }).unwrap_err();
        assert_eq!(calls, 2);
        assert!(error.to_string().contains("second"));
    }

    #[test]
    fn new_spaces_follow_the_persons_active_machine_but_keep_explicit_targets() {
        use serde_json::json;
        let mut model = crate::model::Model::default();
        assert_eq!(super::new_space_machine(&json!({}), true, &model), None);
        model.add_space("remote", "", "", crate::model::Tab::new("tab", "", "pane", "second/t1"));
        model.space_mut("remote").unwrap().machine = Some("second".into());
        for args in [json!({}), json!({"machine": null})] {
            assert_eq!(super::new_space_machine(&args, true, &model).as_deref(), Some("second"));
            assert_eq!(super::new_space_machine(&args, false, &model), None);
        }
        for person in [true, false] {
            assert_eq!(super::new_space_machine(&json!({"machine": "other"}), person, &model).as_deref(), Some("other"));
            assert_eq!(super::new_space_machine(&json!({"machine": ""}), person, &model), None);
        }
        model.add_space("local", "", "", crate::model::Tab::new("local-tab", "", "local-pane", "t1"));
        assert_eq!(super::new_space_machine(&json!({}), true, &model), None);
        model.active = Some("remote".into());
        assert_eq!(super::new_space_machine(&json!({}), true, &model).as_deref(), Some("second"));
    }

    #[gpui::test]
    fn image_invalidation_drops_cached_atlas_tiles_without_loading_missing_assets(cx: &mut TestAppContext) {
        use gpui::{ImgResourceLoader, Resource};
        let home = test_home("image-atlas-test");
        std::fs::create_dir_all(&home).unwrap();
        let file = home.join("image.gif");
        let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&file).unwrap());
        for color in [[255, 0, 0, 255], [0, 255, 0, 255]] {
            encoder.encode_frame(image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba(color)))).unwrap();
        }
        drop(encoder);
        let resource = Resource::Path(file.into());
        cx.update(|cx| { cx.fetch_asset::<ImgResourceLoader>(&resource); });
        cx.background_executor.run_until_parked();
        let old = cx.update(|cx| cx.cached_asset::<ImgResourceLoader>(&resource)).unwrap().unwrap();
        let context = cx.add_empty_window();
        let displayed = old.clone();
        assert_eq!(old.frame_count(), 1);
        context.draw(point(px(0.0), px(0.0)), size(px(20.0), px(20.0)), move |_, _| {
            gpui::canvas(|_, _, _| (), move |bounds, _, window, _| {
                for frame in 0..displayed.frame_count() {
                    window.paint_image(bounds, bounds, gpui::Corners::default(), displayed.clone(), frame, false).unwrap();
                }
            }).size_full()
        });
        context.update(|window, cx| {
            assert!(window.has_image_atlas_entry(&old));
            super::invalidate_image(&resource, window, cx);
            assert!(!window.has_image_atlas_entry(&old));
            assert!(!cx.has_asset::<ImgResourceLoader>(&resource));
            let missing = Resource::Embedded("mods/missing.png".into());
            super::invalidate_image(&missing, window, cx);
            assert!(!cx.has_asset::<ImgResourceLoader>(&missing));
        });
        std::fs::remove_dir_all(home).unwrap();
    }

    #[gpui::test]
    fn still_image_cache_is_bounded_and_avoids_repeat_downloads(cx: &mut TestAppContext) {
        use gpui::{ImgResourceLoader, Resource, http_client::{AsyncBody, FakeHttpClient, Response}};
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let bytes = bytes.into_inner();
        let requests = Arc::new(AtomicUsize::new(0));
        let count = requests.clone();
        cx.update(|cx| cx.set_http_client(FakeHttpClient::create(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            let bytes = bytes.clone();
            async move { Ok(Response::builder().status(200).body(AsyncBody::from(bytes)).unwrap()) }
        })));
        let context = cx.add_empty_window();
        context.deactivate_window();
        let sources: Vec<_> = (0..130).map(|id| Resource::Uri(format!("http://images.test/{id}.png").into())).collect();
        for source in &sources {
            context.update(|_, cx| { cx.fetch_asset::<ImgResourceLoader>(source); });
            context.run_until_parked();
        }
        context.update(|window, cx| { window.draw(cx).clear(cx); });
        assert_eq!(context.update(|_, cx| sources.iter().filter(|source| cx.has_asset::<ImgResourceLoader>(source)).count()), 128);
        let retained = sources.last().unwrap();
        assert!(context.update(|_, cx| cx.fetch_asset::<ImgResourceLoader>(retained)).unwrap().is_ok());
        assert_eq!(requests.load(Ordering::SeqCst), 130);
        assert!(!context.update(|_, cx| cx.has_asset::<ImgResourceLoader>(&sources[0])));
        context.update(|window, cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            window.remove_window();
        });
    }

    #[gpui::test]
    fn closing_last_window_releases_many_animation_sources_in_one_call(cx: &mut TestAppContext) {
        use gpui::{ImgResourceLoader, Resource, img};
        use std::sync::Arc;
        struct Images(Vec<Resource>);
        impl Render for Images {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().children(self.0.iter().enumerate().map(|(id, source)| {
                    img(gpui::ImageSource::Resource(source.clone())).id(id).size_4()
                }))
            }
        }
        let mut gif = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
            for color in [[255, 0, 0, 255], [0, 255, 0, 255]] {
                encoder.encode_frame(image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba(color)))).unwrap();
            }
        }
        let dir = test_home("many-images");
        std::fs::create_dir_all(&dir).unwrap();
        let sources: Vec<_> = (0..24).map(|id| {
            let path = dir.join(format!("{id}.gif"));
            std::fs::write(&path, &gif).unwrap();
            Resource::Path(path.into())
        }).collect();
        let (_, context) = cx.add_window_view(|_, _| Images(sources.clone()));
        context.deactivate_window();
        context.run_until_parked();
        let mut images = context.update(|window, _| window.displayed_images());
        assert_eq!(images.iter().filter(|image| image.frame_count() == 2).count(), 24);
        images.extend(context.update(|_, cx| sources.iter().map(|source| cx.cached_asset::<ImgResourceLoader>(source).unwrap().unwrap()).collect::<Vec<_>>()));
        let weak: Vec<_> = images.iter().map(Arc::downgrade).collect();
        drop(images);
        context.update(|window, cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            window.remove_window();
        });
        assert!(weak.iter().all(|image| image.upgrade().is_none()), "one close must release every animation and its source regardless of hash order");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[gpui::test]
    fn image_tiles_wait_for_both_scenes_before_retiring(cx: &mut TestAppContext) {
        use std::sync::Arc;
        let context = cx.add_empty_window();
        let image = Arc::new(gpui::RenderImage::new((0..3).map(|red| {
            image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba([red, 0, 0, 255])))
        }).collect::<smallvec::SmallVec<[_; 1]>>()));
        for frame in 0..3 {
            let painted = image.clone();
            context.draw(point(px(0.), px(0.)), size(px(20.), px(20.)), move |_, _| {
                gpui::canvas(|_, _, _| (), move |bounds, _, window, _| {
                    window.paint_image(bounds, bounds, gpui::Corners::default(), painted.clone(), frame, false).unwrap();
                }).size_full()
            });
            for previous in 0..=frame {
                assert_eq!(context.update(|window, _| window.has_image_frame_atlas_entry(&image, previous)), previous + 1 >= frame);
            }
        }
    }

    /// An image that lives on the GPU only: painted, it holds no pixels; painted again after its
    /// texture went, it makes them again.
    #[gpui::test]
    fn released_images_hold_pixels_only_until_painted(cx: &mut TestAppContext) {
        use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
        let context = cx.add_empty_window();
        let pixels = Arc::new(vec![7u8; 2 * 2 * 4]);
        let held = Arc::downgrade(&pixels);
        let restored = Arc::new(AtomicUsize::new(0));
        let count = restored.clone();
        let image = Arc::new(gpui::RenderImage::new_released(size(2.into(), 2.into()), pixels, Box::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
            Some(vec![7; 2 * 2 * 4])
        })));
        assert_eq!((image.frame_count(), image.size(0)), (1, size(2.into(), 2.into())));
        let mut draw = |shown: bool| {
            let painted = image.clone();
            context.draw(point(px(0.), px(0.)), size(px(20.), px(20.)), move |_, _| {
                gpui::canvas(|_, _, _| (), move |bounds, _, window, _| {
                    if shown { window.paint_image(bounds, bounds, gpui::Corners::default(), painted.clone(), 0, false).unwrap(); }
                }).size_full()
            });
        };
        draw(true);
        // Where a texture can't be read back, only quick ones go.
        assert_eq!(held.upgrade().is_none(), cfg!(target_os = "macos"), "uploaded pixels are let go");
        image.restores_quickly();
        assert!(held.upgrade().is_none());
        draw(true);
        assert_eq!(restored.load(Ordering::Relaxed), 0, "still on the GPU");
        draw(false);
        draw(false);
        draw(true);
        assert_eq!(restored.load(Ordering::Relaxed), 1);
    }

    /// `pages` pages that are all one picture of noise, as a scan nearly is to deflate.
    fn scanned_pdf(pages: usize) -> Vec<u8> {
        let mut noise = 1u32;
        let pixels: Vec<u8> = (0..300 * 400)
            .map(|_| {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                noise as u8
            })
            .collect();
        let kids: String = (0..pages).map(|i| format!("{} 0 R ", i + 5)).collect();
        let draw = "300 0 0 400 0 0 cm /I Do";
        let mut objects: Vec<Vec<u8>> = vec![
            b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
            format!("<</Type/Pages/Count {pages}/Kids[{kids}]>>").into(),
            [
                format!("<</Type/XObject/Subtype/Image/Width 300/Height 400/ColorSpace/DeviceGray/BitsPerComponent 8/Length {}>>stream\n", pixels.len()).as_bytes(),
                &pixels,
                b"\nendstream",
            ]
            .concat(),
            format!("<</Length {}>>stream\n{draw}\nendstream", draw.len()).into(),
        ];
        objects.extend((0..pages).map(|_| b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 400]/Contents 4 0 R/Resources<</XObject<</I 3 0 R>>>>>>".to_vec()));
        let count = objects.len() + 1;
        let (mut pdf, mut xref) = (b"%PDF-1.4\n".to_vec(), format!("xref\n0 {count}\n0000000000 65535 f \n"));
        for (i, object) in objects.iter().enumerate() {
            xref += &format!("{:010} 00000 n \n", pdf.len());
            pdf.extend([format!("{} 0 obj\n", i + 1).as_bytes(), object, b"\nendobj\n"].concat());
        }
        let at = pdf.len();
        pdf.extend(format!("{xref}trailer<</Size {count}/Root 1 0 R>>\nstartxref\n{at}\n%%EOF").bytes());
        pdf
    }

    /// A scanned page out of sight waits deflated, and is back before it scrolls into view.
    #[gpui::test]
    fn scanned_pdf_pages_come_back_before_they_show(cx: &mut TestAppContext) {
        use std::rc::Rc;
        let path = std::env::temp_dir().join(format!("canopy-scan-{}.pdf", std::process::id()));
        std::fs::write(&path, scanned_pdf(7)).unwrap();
        let source = path.clone();
        let (view, cx) = cx.add_window_view(|_, cx| gpui_pdf::PdfView::new(source, Rc::new(gpui_pdf::PdfStyle::default), Rc::new(|| 2.0), cx));
        cx.simulate_resize(size(px(900.), px(700.)));
        cx.run_until_parked();
        std::fs::remove_file(&path).unwrap();
        let (here, waits, gone) = ((true, true), (false, true), (false, false));
        assert_eq!(view.read_with(cx, |view, _| view.held_pages()), [here, here, waits, waits, gone, gone, gone]);
        // The second page fills the window: the third, next to it, is ready again.
        view.update(cx, |view, cx| view.go_to_page(1, cx));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.held_pages()), [here, here, here, waits, waits, gone, gone]);
    }

    #[gpui::test]
    fn clipped_images_do_not_upload(cx: &mut TestAppContext) {
        use std::sync::Arc;
        let context = cx.add_empty_window();
        let image = Arc::new(gpui::RenderImage::new(smallvec::smallvec![
            image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255])))
        ]));
        for mask in [
            gpui::Bounds::new(point(px(50.), px(50.)), size(px(10.), px(10.))),
            gpui::Bounds::new(point(px(0.), px(0.)), size(px(0.), px(0.))),
        ] {
            for _ in 0..2 {
                let painted = image.clone();
                context.draw(point(px(0.), px(0.)), size(px(20.), px(20.)), move |_, _| {
                    gpui::canvas(|_, _, _| (), move |bounds, _, window, _| {
                        window.with_content_mask(Some(gpui::ContentMask { bounds: mask }), |window| {
                            window.paint_image(bounds, bounds, gpui::Corners::default(), painted.clone(), 0, false).unwrap();
                        });
                    }).size_full()
                });
                assert!(!context.update(|window, _| window.has_image_frame_atlas_entry(&image, 0)));
            }
        }
        let painted = image.clone();
        context.draw(point(px(0.), px(0.)), size(px(20.), px(20.)), move |_, _| {
            gpui::canvas(|_, _, _| (), move |bounds, _, window, _| {
                window.paint_image(bounds, bounds, gpui::Corners::default(), painted.clone(), 0, false).unwrap();
            }).size_full()
        });
        assert!(context.update(|window, _| window.has_image_frame_atlas_entry(&image, 0)));
    }

    #[gpui::test]
    fn background_images_stay_warm_and_release_animations(cx: &mut TestAppContext) {
        use gpui::{AssetSource as _, ImgResourceLoader, Resource, img};
        use std::sync::Arc;
        struct ImageProbe { source: Option<Resource>, animate: bool }
        impl Render for ImageProbe {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let mut element = div().size_full();
                if let Some(source) = &self.source {
                    element = element.child(img(gpui::ImageSource::Resource(source.clone())).size_4());
                    if self.animate {
                        element = element.child(img(gpui::ImageSource::Resource(source.clone())).id("animated").size_4());
                    }
                }
                element
            }
        }
        let home = test_home("image-release-test");
        std::fs::create_dir_all(&home).unwrap();
        let gif = home.join("animated.gif");
        let png = home.join("still.png");
        let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&gif).unwrap());
        for color in [[255, 0, 0, 255], [0, 255, 0, 255]] {
            encoder.encode_frame(image::Frame::new(image::RgbaImage::from_pixel(2, 2, image::Rgba(color)))).unwrap();
        }
        drop(encoder);
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255])).save(&png).unwrap();
        let assets = gpui_shell::AppAssets::new(home.clone());
        assert_eq!(
            assets.image_resource(&Resource::Path(gif.clone().into())),
            Resource::Path(gif.clone().into())
        );
        let (view, cx) = cx.add_window_view(|_, _| ImageProbe { source: None, animate: false });
        cx.deactivate_window();
        for file in [&gif, &png, &gif] {
            let resource = Resource::Path(file.clone().into());
            view.update(cx, |view, cx| { view.source = Some(resource.clone()); cx.notify(); });
            cx.run_until_parked();
            let image = cx.update(|_, cx| cx.cached_asset::<ImgResourceLoader>(&resource)).unwrap().unwrap();
            assert_eq!(image.frame_count(), 1);
            // A still from a file lives on the GPU only (`RenderImage::new_released`).
            let released = file == &png && cfg!(target_os = "macos");
            assert_eq!(image.as_bytes(0).map(|bytes| &bytes[..4]), (!released).then_some(&[0, 0, 255, 255][..]));
            assert!(cx.update(|window, _| window.has_image_frame_atlas_entry(&image, 0)));
            if file == &gif {
                view.update(cx, |view, cx| { view.animate = true; cx.notify(); });
                cx.run_until_parked();
                let animation = cx.update(|window, _| window.displayed_images().into_iter().find(|image| image.frame_count() == 2)).unwrap();
                assert_eq!(animation.as_bytes(0).unwrap().as_ptr(), image.as_bytes(0).unwrap().as_ptr());
                let weak_animation = Arc::downgrade(&animation);
                drop(animation);
                view.update(cx, |view, cx| { view.animate = false; cx.notify(); });
                cx.run_until_parked();
                assert!(weak_animation.upgrade().is_none(), "a still background must not keep animation pixels");
                assert!(cx.update(|window, _| window.has_image_frame_atlas_entry(&image, 0)));
            }
            let weak = Arc::downgrade(&image);
            drop(image);
            view.update(cx, |view, cx| { view.source = None; cx.notify(); });
            cx.run_until_parked();
            assert!(weak.upgrade().is_some(), "still pixels stay warm for layout switches");
            view.update(cx, |view, cx| { view.source = Some(resource.clone()); cx.notify(); });
            cx.update(|window, cx| { window.draw(cx).clear(cx); });
            let warm = cx.update(|_, cx| cx.cached_asset::<ImgResourceLoader>(&resource)).unwrap().unwrap();
            assert!(Arc::ptr_eq(&warm, &weak.upgrade().unwrap()));
            assert!(cx.update(|window, _| window.has_image_frame_atlas_entry(&warm, 0)));
            drop(warm);
        }
        // Nobody shows it for a minute: it goes.
        let resource = Resource::Path(png.clone().into());
        view.update(cx, |view, cx| { view.source = Some(resource.clone()); cx.notify(); });
        cx.run_until_parked();
        view.update(cx, |view, cx| { view.source = None; cx.notify(); });
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_secs(59));
        cx.run_until_parked();
        assert!(cx.update(|_, cx| cx.cached_asset::<ImgResourceLoader>(&resource)).is_some());
        cx.executor().advance_clock(std::time::Duration::from_secs(62));
        cx.run_until_parked();
        assert!(cx.update(|_, cx| cx.cached_asset::<ImgResourceLoader>(&resource)).is_none());
        // Leave both the source and animation unowned in the same close operation.
        view.update(cx, |view, cx| { view.source = Some(Resource::Path(gif.clone().into())); cx.notify(); });
        cx.run_until_parked();
        view.update(cx, |view, cx| { view.animate = true; cx.notify(); });
        cx.run_until_parked();
        let images = cx.update(|window, _| window.displayed_images());
        let weak: Vec<_> = images.iter().map(Arc::downgrade).collect();
        assert!(images.iter().any(|image| image.frame_count() == 2));
        drop(images);
        cx.update(|window, cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            window.remove_window();
        });
        assert!(weak.iter().all(|image| image.upgrade().is_none()), "closing the last window must prune in dependency order without another draw");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn directory_changes_include_nested_assets() {
        let home = test_home("image-directory-test");
        std::fs::create_dir_all(home.join("mods/probe/nested")).unwrap();
        std::fs::write(home.join("mods/probe/nested/icon.svg"), "svg").unwrap();
        for ignored in ["node_modules/pkg", ".git"] {
            std::fs::create_dir_all(home.join("mods/probe").join(ignored)).unwrap();
            std::fs::write(home.join("mods/probe").join(ignored).join("logo.svg"), "svg").unwrap();
        }
        let changed = vec![std::path::PathBuf::from("mods/probe")];
        // A repeated root and a covered child are walked once.
        let events = [changed[0].clone(), changed[0].clone(), "mods/probe/nested".into()];
        let paths = super::changed_asset_paths(&home, &events);
        assert!(paths.contains(&std::path::PathBuf::from("mods/probe/nested/icon.svg")));
        assert!(paths.contains(&changed[0]));
        assert!(!paths.iter().any(|p| p.to_string_lossy().contains("node_modules") || p.to_string_lossy().contains(".git")));
        assert_eq!(paths.iter().filter(|p| p.ends_with("icon.svg")).count(), 1);
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(super::changed_asset_paths(&home, &changed), changed);
    }

    #[test]
    fn asset_cache_keys_match_file_events_without_requiring_the_file() {
        use gpui_shell::AppAssets;
        let expected = AppAssets::cache_key("mods/probe/icon.svg");
        for alias in ["./mods/probe/icon.svg", "/mods/probe/icon.svg", "mods//probe/./icon.svg"] {
            assert_eq!(AppAssets::cache_key(alias), expected);
        }
        // Traversal remains invalid, rather than becoming a valid cache hit.
        assert_eq!(AppAssets::cache_key("mods/probe/../icon.svg").as_ref(), "mods/probe/../icon.svg");
        #[cfg(windows)]
        assert_eq!(AppAssets::cache_key(r"mods\probe\icon.svg"), expected);
    }

    #[test]
    fn svg_invalidation_removes_every_size_but_preserves_other_assets() {
        use gpui::{AtlasKey, DevicePixels, HeadlessAtlas, PlatformAtlas, RenderSvgParams, Size};
        let atlas = HeadlessAtlas::default();
        let key = |path: &str, size| AtlasKey::Svg(RenderSvgParams {
            path: path.to_owned().into(), size: Size::new(DevicePixels(size), DevicePixels(size)),
        });
        let keys = [key("icons/icon.svg", 16), key("icons/icon.svg", 32), key("icons/nested/icon.svg", 16), key("icons-other/icon.svg", 16), AtlasKey::Image(gpui::RenderImageParams { image_id: gpui::ImageId(1), frame_index: 0 })];
        let mut build = || Ok(Some((Size::new(DevicePixels(1), DevicePixels(1)), std::borrow::Cow::Borrowed(&[255u8][..]))));
        let tiles: Vec<_> = keys.iter().map(|key| atlas.get_or_insert_with(key.clone(), &mut build).unwrap().unwrap()).collect();
        atlas.remove_svg("icons");
        atlas.remove_svg("icons");
        for (index, key) in keys.iter().enumerate() {
            assert_eq!(atlas.contains(key), index >= 3);
            let tile = atlas.get_or_insert_with(key.clone(), &mut build).unwrap().unwrap();
            assert_eq!(tile == tiles[index], index >= 3);
        }
    }

    #[test]
    fn agent_commands_keep_arguments_out_of_shell_source() {
        let cmd = vec!["agent".to_owned(), "a 'quoted' task; $(not-a-command)\nnext line".to_owned(), "".to_owned()];
        for login in [false, true] {
            for sh in ["/bin/bash", "/bin/zsh", "/bin/sh", "/bin/dash", "/bin/fish"] {
                let run = super::unix_agent_argv(sh.into(), cmd.clone(), login);
                assert_eq!(run[0], sh);
                assert_eq!(run[1], if login { "-lic" } else { "-ic" });
                assert_eq!(run[3], sh);
                assert_eq!(run[4..], cmd);
                let expected = match (sh.ends_with("/fish"), login) {
                    (true, true) => "command $argv[2..]; exec $argv[1] -li",
                    (true, false) => "command $argv[2..]; exec $argv[1] -i",
                    (false, true) => "\"$@\"; exec \"$0\" -li",
                    (false, false) => "\"$@\"; exec \"$0\" -i",
                };
                assert_eq!(run[2], expected);
            }
        }
    }

    #[test]
    fn agent_alert_copy_follows_the_current_status_report() {
        use super::{agent_alert_copy, model::{Alert, Model}};
        use serde_json::json;

        let name = "Claude Code";
        let approval = json!({"state": "blocked", "kind": "permission", "msg": "approve Bash: pwd"});
        let alert = Model::alert(Some("working"), approval["state"].as_str(), false).unwrap();
        assert_eq!(agent_alert_copy(alert, name, &approval),
            ("Claude Code needs your permission".into(), "warning", Some("approve Bash: pwd".into())));

        let completed = json!({"state": "done", "app": "claude-code", "title": "Claude needs your permission"});
        let alert = Model::alert(approval["state"].as_str(), completed["state"].as_str(), false).unwrap();
        assert_eq!(agent_alert_copy(alert, name, &completed), ("Claude Code finished".into(), "info", None));

        let question = json!({"state": "blocked", "kind": "question", "msg": "Which folder?\x07"});
        assert_eq!(agent_alert_copy(Alert::Blocked, name, &question),
            ("Claude Code has a question".into(), "warning", Some("Which folder?".into())));
        let unknown = json!({"state": "blocked", "msg": "Claude needs your permission"});
        assert_eq!(agent_alert_copy(Alert::Blocked, name, &unknown), ("Claude Code needs you".into(), "warning", None));
    }

    #[test]
    fn early_launch_failures_show_exit_code_and_last_output_lines() {
        let mut record = serde_json::json!({"reason":"exited", "exit_code":127, "created_ms":1000, "finished_ms":3000});
        assert_eq!(super::launch_failure(&record, "old\none\ntwo\nthree\nfour\nfive\n\n").as_deref(), Some("Exit code 127\none\ntwo\nthree\nfour\nfive"));
        assert_eq!(super::launch_failure(&record, "").as_deref(), Some("Exit code 127"));
        record["exit_code"] = 0.into();
        assert!(super::launch_failure(&record, "").is_none());
        record["exit_code"] = 1.into();
        record["finished_ms"] = 3001.into();
        assert!(super::launch_failure(&record, "").is_none());
        record["finished_ms"] = 999.into();
        assert!(super::launch_failure(&record, "").is_none());
        record["finished_ms"] = 2000.into();
        record["reason"] = "killed".into();
        assert!(super::launch_failure(&record, "").is_none());
        assert!(super::launch_failure(&serde_json::Value::Null, "").is_none());
    }

    #[gpui::test]
    fn traffic_light_dividers_start_below_the_toolbar(cx: &mut TestAppContext) {
        use std::{cell::Cell, rc::Rc};
        // A sidebar whose top block (46 px) and the tab bar beside it (42 px) drag the window.
        let mut layout: crate::layout::Node = serde_json::from_value(serde_json::json!({
            "id": "root", "type": "row", "titlebar": "none", "traffic_lights": [12, 16], "divider": {"width": 1, "color": "border"},
            "children": [
                {"id": "sidebar", "type": "column", "size": {"px": 268}, "children": [
                    {"id": "brand", "type": "block", "size": {"px": 46}, "window_drag": true, "content": {"mod": "toolbar"}}]},
                {"id": "work", "type": "column", "children": [
                    {"id": "tabs", "type": "block", "size": {"px": 42}, "window_drag": true, "content": {"mod": "toolbar"}}]}
            ]
        })).unwrap();
        let context = cx.add_empty_window();
        for (macos, titlebar, width, zoom, expected) in [
            (true, crate::layout::Titlebar::Layout, 44.0, 1.0, 42.0),
            (true, crate::layout::Titlebar::Layout, 90.0, 0.75, 42.0),
            (true, crate::layout::Titlebar::Layout, 60.0, 1.5, 0.0),
            (true, crate::layout::Titlebar::Layout, 60.0, 1.0, 42.0),
            (true, crate::layout::Titlebar::Layout, 76.0, 1.0, 42.0),
            (true, crate::layout::Titlebar::Layout, 268.0, 1.0, 0.0),
            (false, crate::layout::Titlebar::Layout, 44.0, 1.0, 0.0),
            (true, crate::layout::Titlebar::System, 44.0, 1.0, 0.0),
        ] {
            layout.titlebar = Some(titlebar);
            layout.children_mut().unwrap()[0].size = Some(crate::layout::Size::Px { px: width });
            let top = super::traffic_light_divider_inset(&layout, crate::layout::Axis::Row, 0, macos, zoom);
            assert_eq!(top, expected);
            let bounds = Rc::new(Cell::new(gpui::Bounds::default()));
            let observed = bounds.clone();
            context.draw(point(px(0.0), px(0.0)), size(px(1.0), px(100.0)), move |_, _| {
                div().size_full().relative().flex().items_center().justify_center().child(
                    super::separator_line(true, 1.0, gpui::rgb(0xffffff).into(), top).child(
                        gpui::canvas(move |bounds, _, _| observed.set(bounds), |_, _, _, _| {}).size_full()
                    )
                )
            });
            assert_eq!(bounds.get().origin.y, px(expected));
            assert_eq!(bounds.get().size.height, px(100.0 - expected));
        }
        layout.traffic_lights = None;
        assert_eq!(super::traffic_light_divider_inset(&layout, crate::layout::Axis::Row, 0, true, 1.0), 0.0);
    }

    #[gpui::test]
    fn fitted_popups_use_their_rendered_size_at_the_window_edge(cx: &mut TestAppContext) {
        struct Popup {
            height: f32,
            edge: bool,
            above: bool,
        }
        impl Render for Popup {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let viewport = window.viewport_size();
                let at = if self.edge {
                    point(viewport.width - px(40.0), viewport.height - px(40.0))
                } else {
                    point(px(100.0), px(200.0))
                };
                div().size_full().child(super::position_popup(
                    at,
                    self.above,
                    div()
                        .id("popup")
                        .debug_selector(|| "popup".into())
                        .w(px(220.0))
                        .max_h(viewport.height * 0.85)
                        .child(div().h(px(self.height))),
                ))
            }
        }
        let (view, cx) = cx.add_window_view(|_, _| Popup { height: 72.0, edge: false, above: false });
        for (height, edge, above) in [(72.0, false, false), (72.0, true, false), (300.0, true, false), (72.0, false, true)] {
            view.update(cx, |view, cx| {
                view.height = height;
                view.edge = edge;
                view.above = above;
                cx.notify();
            });
            cx.run_until_parked();
            let bounds = cx.debug_bounds("popup").unwrap();
            assert_eq!(bounds.size, size(px(220.0), px(height)));
            if above {
                assert_eq!(bounds.origin, point(px(100.0), px(200.0 - height)));
                assert_eq!(bounds.bottom(), px(200.0));
            } else if edge {
                let viewport = cx.update(|window, _| window.viewport_size());
                assert_eq!(bounds.bottom_right(), point(viewport.width - px(8.0), viewport.height - px(8.0)));
            } else {
                assert_eq!(bounds.origin, point(px(100.0), px(200.0)));
            }
        }
    }

    #[test]
    fn menu_frame_flips_left_only_when_it_would_leave_the_window() {
        let (frame, one, vw) = (px(444.), px(220.), px(1000.));
        assert_eq!(super::menu_flip(px(300.), frame, one, vw), None);
        assert_eq!(super::menu_flip(px(900.), frame, one, vw), Some(px(676.)), "the first box stays under the pointer");
        assert_eq!(super::menu_flip(px(900.), one, one, vw), None, "a menu without submenu room is left to the window snap");
        assert_eq!(super::menu_flip(px(560.), frame, one, vw), Some(px(336.)));
        assert_eq!(super::menu_flip(px(100.), frame, one, px(400.)), Some(px(8.)), "never off the left edge");
    }

    #[test]
    fn terminal_menu_is_a_root_layout_choice_that_roundtrips() {
        let mut root = super::default_layout("docked");
        assert_eq!(root.terminal_menu, None);
        assert!(serde_json::to_value(&root).unwrap().get("terminal_menu").is_none());
        root.terminal_menu = Some("personal-menu".into());
        let restored: super::Node = serde_json::from_value(serde_json::to_value(&root).unwrap()).unwrap();
        assert_eq!(restored.terminal_menu.as_deref(), Some("personal-menu"));
    }

    /// A scratch path `herdr-<label>-<pid>` for one test, under /var/tmp on
    /// Linux and the OS temp dir elsewhere (a "/tmp" literal is not absolute on
    /// Windows). The caller creates and removes it.
    fn test_home(label: &str) -> std::path::PathBuf {
        let temp = if cfg!(target_os = "linux") { std::path::PathBuf::from("/var/tmp") } else { std::env::temp_dir() };
        temp.join(format!("herdr-{label}-{}", std::process::id()))
    }

    /// Runs `window::tests::<name>` alone in a test process of its own, on a
    /// fresh app home: a window takes process-wide things (the app home, the
    /// mods' request channel) that tests beside it would otherwise share.
    pub(super) fn in_own_process(name: &str) { run_alone(name, &[]); }

    /// [`in_own_process`] on a home the window takes for a test home (`caller::test_home`).
    pub(super) fn in_test_home(name: &str) { run_alone(name, &[("CANOPY_TEST_HOME", "1")]); }

    fn run_alone(name: &str, envs: &[(&str, &str)]) {
        // A counter, not the test name: macOS caps socket paths at 104 bytes and
        // the home holds canopy.sock under an already long temp dir.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let home = test_home(&format!("w{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&home);
        // A user's home of its own: tests write files there, and other runs go on at the same time.
        let user = home.join("user");
        std::fs::create_dir_all(&user).unwrap();
        let user = user.canonicalize().unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &if name.contains("::") { name.to_owned() } else { format!("window::tests::{name}") }, "--nocapture", "--test-threads=1"])
            .env("CANOPY_HOME", &home)
            .envs([("HOME", &user), ("USERPROFILE", &user)])
            .env("HERDR_TEST_WINDOW", name)
            .envs(envs.iter().copied())
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&home);
        let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success() && log.contains("1 passed"), "{log}");
    }

    /// In the process `in_own_process` started for `name`: whether to go on.
    pub(super) fn running_alone(name: &str) -> bool {
        std::env::var("HERDR_TEST_WINDOW").as_deref() == Ok(name)
    }

    /// The window on a core that's never there (`hc::offline`), showing
    /// `layout` with `mod_name` (its `main.js`) in the home, past the first-run
    /// welcome (it lists machines through the core). No other mods: the
    /// shipped ones run programs on threads of their own, which the test
    /// executor refuses.
    pub(super) fn open_window<'a>(cx: &'a mut gpui::TestAppContext, mod_name: &str, main_js: &str, layout: serde_json::Value) -> (gpui::Entity<super::AppWindow>, &'a mut gpui::VisualTestContext) {
        write_test_home(mod_name, main_js, layout);
        cx.update(crate::mods::init);
        let requests = crate::mods::install_policy();
        let (view, cx) = cx.add_window_view(|window, cx| super::AppWindow::new(crate::hc::offline(), requests, window, cx));
        assert_eq!(view.update(cx, |this, _| this.layout_name.clone()), "test");
        (view, cx)
    }

    /// The home and the shared values [`open_window`] starts from.
    pub(super) fn write_test_home(mod_name: &str, main_js: &str, layout: serde_json::Value) {
        use serde_json::json;
        let home = crate::mods::app_dir();
        crate::mods::write_workspace().unwrap();
        let folder = home.join("mods").join(mod_name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("mod.json"), r#"{ "place": "none" }"#).unwrap();
        std::fs::write(folder.join("main.js"), main_js).unwrap();
        std::fs::create_dir_all(home.join("layouts")).unwrap();
        std::fs::write(home.join("layouts/test.json"), layout.to_string()).unwrap();
        // Chosen where a user chooses it. One set only in the shared values is moved into config.toml on start.
        let config = home.join("config.toml");
        if !config.exists() { std::fs::write(config, "[app]\nlayout = \"test\"\n").unwrap(); }
        crate::mods::set_shared("layout".into(), json!("test"));
        crate::mods::set_shared("frame.welcomed".into(), json!("test"));
    }

    #[test]
    fn divider_drag_skips_overlays() {
        in_own_process("divider_drag_overlay");
    }

    // A [A, overlay, B] row draws one divider, between A and B: dragging it resizes those two.
    #[gpui::test]
    fn divider_drag_overlay(cx: &mut TestAppContext) {
        use serde_json::json;
        if !running_alone("divider_drag_overlay") { return; }
        let block = |id: &str| json!({"id": id, "type": "block", "size": {"weight": 1.0}, "content": {"mod": "unused"}});
        let overlay = json!({"id": "ov", "type": "block", "overlay": true, "size": {"px": 24.0}, "content": {"mod": "unused"}});
        let (view, cx) = open_window(cx, "unused", "", json!({"id":"root", "type":"row", "children":[block("a"), overlay, block("b")]}));
        cx.run_until_parked();
        view.update(cx, |this, _| {
            let bounds = this.bounds.borrow();
            let (a, b) = (bounds["a"], bounds["b"]);
            let overlay = this.layout_overlay_bounds.borrow()[0];
            assert_eq!(overlay.size.width, crate::settings::z(24.));
            let quarter = point(a.left() + (b.right() - a.left()) / 4.0, a.top());
            drop(bounds);
            this.drag = Some(super::Drag { container: "root".into(), index: 0, axis: crate::layout::Axis::Row });
            this.drag_to(quarter);
            let mut size = |id: &str| this.find_node_mut(id).unwrap().size;
            assert!(matches!(size("a"), Some(crate::layout::Size::Weight { weight }) if weight < 1.0), "a shrinks");
            assert!(matches!(size("b"), Some(crate::layout::Size::Weight { weight }) if weight > 1.0), "b grows");
            assert!(matches!(size("ov"), Some(crate::layout::Size::Px { px }) if px == 24.0), "the overlay keeps its size");
        });
    }

    #[test]
    fn shortcuts_capture_precedes_bound_actions() {
        in_own_process("shortcuts_capture");
    }

    #[gpui::test]
    fn shortcuts_capture(cx: &mut TestAppContext) {
        use serde_json::{json, Value};
        if !running_alone("shortcuts_capture") { return; }
        let (view, cx) = open_window(cx, "shortcuts-probe", "", json!({"id":"root", "type":"row", "children":[]}));
        // A probe replaces only the isolated test home's settings, with no file IO or core calls.
        std::fs::write(crate::mods::frame_dir().join("settings/main.js"), r#"
import { View, div } from 'gpui-kit';
import { nextCommand, setShared } from 'canopy';
export default class Probe extends View {
  init(_, cx) {
    this.handle = cx.focus_handle(); this.handle.focus();
    cx.spawn(async cx => { for (;;) {
      const command = await nextCommand();
      if (command.startsWith('{"shortcut":')) setShared('shortcuts-test.captured', command);
    } });
  }
  render() { return div().id('probe').track_focus(this.handle); }
}
"#).unwrap();
        view.update_in(cx, |this, window, cx| {
            this.open_overlay("shortcuts-test".into(), json!({"mod":"frame-settings", "kind":"dialog"}), window, cx);
            crate::keys::install(crate::keys::parse(r#"{"global":{"ctrl-k":"overlay.close"}}"#).unwrap(), cx);
        });
        cx.run_until_parked();
        crate::mods::set_shared("settings.record-shortcut".into(), json!("shortcuts-test"));
        cx.simulate_keystrokes("ctrl-k");
        cx.run_until_parked();
        assert_eq!(crate::mods::shared("shortcuts-test.captured"), Some(json!(r#"{"shortcut":"ctrl-k"}"#)));
        assert_eq!(crate::mods::shared("settings.record-shortcut"), Some(Value::Null));
        assert!(view.update(cx, |this, _| this.overlays.iter().any(|o| o.id == "shortcuts-test")));
        crate::mods::set_shared("settings.record-shortcut".into(), json!("shortcuts-test"));
        view.update_in(cx, |this, window, cx| this.close_overlay("shortcuts-test", window, cx));
        assert_eq!(crate::mods::shared("settings.record-shortcut"), Some(Value::Null));
    }

    #[test]
    fn closing_a_canvas_space_last_terminals_needs_confirmed() {
        in_own_process("last_terminals_confirm");
    }

    /// On a canvas a space outlives its terminals, but `tab.close` on its last tab still ends
    /// them, so a command must say `confirmed: true`, like `space.close`.
    #[gpui::test]
    fn last_terminals_confirm(cx: &mut TestAppContext) {
        use serde_json::json;
        if !running_alone("last_terminals_confirm") { return; }
        let (view, cx) = open_window(cx, "last-terminals", "", json!({"id":"root", "type":"canvas"}));
        cx.run_until_parked();
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("sp1", "", "/tmp", crate::model::Tab::new("tb1", "", "p1", "t1"));
            this.model.add_tab("sp1", crate::model::Tab::new("tb2", "", "p2", "t2"));
            // As a command from an agent (not the person); tests have no core documents.
            let close = |this: &mut super::AppWindow, args, window: &mut gpui::Window, cx: &mut gpui::Context<super::AppWindow>| {
                this.reply = None;
                this.dispatch("tab.close", &args, false, window, cx);
                this.reply.take()
            };
            // Not the last tab: it closes at once.
            assert_eq!(close(this, json!({"id":"tb2"}), window, cx), None);
            assert!(this.model.tab("tb2").is_none());
            let refused = close(this, json!({"id":"tb1"}), window, cx).unwrap();
            assert!(refused["error"].as_str().is_some_and(|e| e.contains("confirmed: true")), "{refused}");
            assert!(this.model.tab("tb1").is_some());
            assert_eq!(close(this, json!({"id":"tb1", "confirmed": true}), window, cx), None);
            assert!(this.model.tab("tb1").is_none());
            assert!(this.model.space("sp1").is_some_and(|s| s.tabs.is_empty()), "the space stays open");
        }));
    }

    #[test]
    fn canvas_mouse_works_like_figma() {
        in_own_process("figma_mouse");
    }

    /// Real pointer events through hit testing: box select, group drag, double-click to enter,
    /// click out to leave, delayed Cmd/Ctrl hints with terminal focus.
    #[gpui::test]
    fn figma_mouse(cx: &mut TestAppContext) {
        use gpui::{point, px, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
        use serde_json::json;
        if !running_alone("figma_mouse") { return; }
        let (view, cx) = open_window(cx, "canvas-mouse", "", json!({"id":"root", "type":"canvas"}));
        cx.run_until_parked();
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("root", "Canvas", &super::home(), crate::model::Tab::new("tab1", "", "pane1", "t1"));
            this.model.space_mut("root").unwrap().tabs.push(crate::model::Tab::new("tab2", "", "pane2", "t2"));
            this.live.insert("t1".into(), json!({"state":"live", "pid":1}));
            this.live.insert("t2".into(), json!({"state":"live", "pid":2}));
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{}, "rect":[100,200,220,36], "z":0},
                {"id":"t2","kind":"terminal","props":{}, "rect":[500,200,220,36], "z":1}
            ])).unwrap();
            this.sync(window, cx);
            cx.notify();
        }));
        cx.run_until_parked();
        let origin = view.update(cx, |this, _| this.bounds.borrow()["canopy-canvas"].origin);
        let at = |x: f32, y: f32| origin + point(px(x), px(y));
        let none = Modifiers::default();
        let state = |cx: &mut gpui::VisualTestContext| view.update(cx, |this, _| (
            this.canvas_state.selected.clone(), this.canvas_state.mode,
            this.canvas_state.doc.panes.iter().map(|c| [c.rect.x, c.rect.y]).collect::<Vec<_>>()));

        cx.simulate_mouse_down(at(50., 150.), MouseButton::Left, none);
        cx.simulate_mouse_move(at(800., 300.), MouseButton::Left, none);
        cx.simulate_mouse_up(at(800., 300.), MouseButton::Left, none);
        let (mut selected, mode, _) = state(cx);
        selected.sort();
        assert_eq!((selected, mode), (vec!["t1".to_owned(), "t2".to_owned()], true), "a box on empty canvas selects what it touches");

        // Press near the header's left edge: a selected pane shows its header buttons on the right.
        cx.simulate_mouse_down(at(110., 218.), MouseButton::Left, none);
        cx.simulate_mouse_move(at(140., 218.), MouseButton::Left, none);
        assert_eq!(state(cx).2, [[100., 200.], [500., 200.]], "input waits for a frame");
        cx.update(|window, cx| window.simulate_next_frame(cx));
        assert_eq!(state(cx).2, [[130., 200.], [530., 200.]], "the drag follows the pointer over the header itself");
        for (x, y) in [(125., 238.), (180., 282.), (160., 268.)] {
            cx.simulate_mouse_move(at(x, y), MouseButton::Left, none);
        }
        assert_eq!(state(cx).2, [[130., 200.], [530., 200.]], "later input still waits for the next frame");
        cx.simulate_mouse_up(at(160., 268.), MouseButton::Left, none);
        let (_, _, rects) = state(cx);
        assert_eq!(rects, [[150., 250.], [550., 250.]], "the whole selection moves together");
        cx.run_until_parked();

        // Re-entering after a mouse-up outside commits the last position seen while pressed.
        cx.simulate_mouse_down(at(160., 268.), MouseButton::Left, none);
        cx.simulate_mouse_move(at(180., 290.), MouseButton::Left, none);
        cx.simulate_mouse_move(at(160., 268.), None, none);
        assert_eq!(state(cx).2, [[170., 272.], [570., 272.]]);
        cx.run_until_parked();

        let target = at(180., 290.);
        cx.simulate_mouse_move(target, None, none);
        view.update(cx, |this, _| this.canvas_state.settle_for_test());
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.simulate_event(MouseDownEvent { position: target, modifiers: none, button: MouseButton::Left, click_count: 2, first_mouse: false });
        cx.simulate_event(MouseUpEvent { position: target, modifiers: none, button: MouseButton::Left, click_count: 2 });
        cx.run_until_parked();
        let (selected, mode, _) = state(cx);
        assert_eq!(selected, ["t1"]);
        assert!(!mode, "double-click enters the cell");
        assert!(view.update(cx, |this, _| this.canvas_state.doc.panes[0].size().is_some()), "entering expands it");

        cx.simulate_click(at(60., 700.), none);
        cx.run_until_parked();
        assert!(state(cx).1, "a click on empty canvas leaves the cell");
        assert!(cx.update(|window, cx| view.read(cx).focus.is_focused(window)));

        cx.update(|window, _| window.activate_window());
        let hint = if cfg!(target_os = "macos") { Modifiers { platform: true, ..none } } else { Modifiers { control: true, ..none } };
        cx.simulate_modifiers_change(Modifiers { alt: true, ..none });
        assert!(view.update(cx, |this, _| this.canvas_state.hint_timer.is_none()), "Option no longer starts hints");
        cx.simulate_modifiers_change(hint);
        assert!(view.update(cx, |this, _| this.canvas_state.actions.is_none()), "a short press does not show hints");
        cx.run_until_parked();
        cx.simulate_modifiers_change(none);
        cx.executor().advance_clock(std::time::Duration::from_millis(400));
        cx.run_until_parked();
        assert!(view.update(cx, |this, _| this.canvas_state.actions.is_none()), "release cancels the delay");

        // Hints also work with a terminal focused, without swallowing its key down.
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.canvas_state.selected = vec!["t1".into()];
            this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
            this.canvas_state.settle_for_test();
            window.refresh();
        }));
        assert!(!state(cx).1);
        cx.run_until_parked();
        cx.simulate_modifiers_change(hint);
        let held_state = cx.update(|window, cx| view.update(cx, |this, _| (this.canvas_state.hint_timer.is_some(), window.is_window_active(), this.has_canvas(), window.modifiers())));
        assert!(held_state.0, "terminal focus starts the hold delay: {held_state:?}");
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_millis(400));
        cx.run_until_parked();
        assert!(view.update(cx, |this, _| this.canvas_state.actions.is_some()), "a hold shows hints with terminal focus");
        cx.simulate_keystrokes("f13");
        assert!(view.update(cx, |this, _| this.canvas_state.actions.is_none() && this.canvas_state.hint_timer.is_none()), "any key hides hints");
        cx.simulate_modifiers_change(none);
        cx.simulate_click(at(60., 700.), none);
        cx.run_until_parked();

        // The shipped keys: Shift+1 fits everything; the platform's leave key leaves an entered cell.
        let keys = crate::keys::DEFAULTS;
        cx.update(|_, cx| crate::keys::install(crate::keys::parse(keys).unwrap(), cx));
        cx.simulate_keystrokes("shift-1");
        assert!(view.update(cx, |this, _| this.canvas_state.motion_target_for_test().zoom() > 0.), "Shift+1 starts a fit");
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.canvas_state.selected = vec!["t2".into()];
            this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
            this.canvas_state.settle_for_test();
        }));
        assert!(!state(cx).1);
        cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-escape" } else { "ctrl-escape" });
        assert!(state(cx).1, "Cmd+Esc leaves the entered cell");
        assert!(cx.update(|window, cx| view.read(cx).focus.is_focused(window)));
    }

    #[test]
    fn canvas_keyboard_routing_and_geometry() {
        in_own_process("keyboard_routing_and_geometry");
    }

    #[gpui::test]
    fn keyboard_routing_and_geometry(cx: &mut TestAppContext) {
        use serde_json::json;
        if !running_alone("keyboard_routing_and_geometry") { return; }
        let (view, cx) = open_window(cx, "canvas-keys", "", json!({"id":"root", "type":"canvas"}));
        cx.run_until_parked();
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("root", "Canvas", &super::home(), crate::model::Tab::new("tab1", "", "pane1", "t1"));
            this.model.space_mut("root").unwrap().tabs.push(crate::model::Tab::new("tab2", "", "pane2", "t2"));
            this.live.insert("t1".into(), json!({"state":"live", "pid":1}));
            this.live.insert("t2".into(), json!({"state":"live", "pid":2}));
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[220,36]}, "rect":[0,0,220,36], "z":0},
                {"id":"t2","kind":"terminal","props":{"size":[220,36]}, "rect":[500,0,220,36], "z":1}
            ])).unwrap();
            crate::keys::install(crate::keys::parse(r#"{"global":{"l":"canvas.close"},"canvas-mode":{"l":"canvas.go:right","escape":"canvas.leave"}}"#).unwrap(), cx);
            this.canvas_keyboard("canvas.mode", &json!({}), true, window, cx);
            assert!(this.canvas_state.mode);
            assert_eq!(this.canvas_state.selected, ["t1"]);
            assert!(this.canvas_key(&gpui::Keystroke::parse("q").unwrap(), window, cx), "unbound keys are swallowed");
            assert!(!this.canvas_key(&gpui::Keystroke::parse("ctrl-alt-shift-escape").unwrap(), window, cx), "modified keys reach the keymap");
        }));
        // Focus can move before the canvas gets a Space release.
        cx.simulate_keystrokes("space");
        assert!(view.update(cx, |this, _| this.canvas_state.space_down));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
        }));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            assert!(this.focused_cell().unwrap().focus.is_focused(window));
            assert!(!this.canvas_state.space_down, "pan must end when the terminal takes focus");
            this.canvas_keyboard("canvas.mode", &json!({}), true, window, cx);
        }));
        cx.simulate_keystrokes("q l");
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        {
            cx.simulate_keystrokes("f10");
            assert!(view.update(cx, |this, _| this.overlays.iter().any(|o| o.id == "main-menu")));
            cx.simulate_keystrokes("f10");
            assert!(view.update(cx, |this, _| this.overlays.iter().all(|o| o.id != "main-menu")));
            assert!(cx.update(|window, cx| view.read(cx).focus.is_focused(window)));
        }
        cx.update(|window, cx| view.update(cx, |this, cx| {
            assert_eq!(this.canvas_state.selected, ["t2"]);
            assert!(!this.overlays.iter().any(|o| o.kind.modal_keys()), "global close did not take the mode key");
            this.canvas_keyboard("canvas.nudge", &json!({"direction":"right"}), true, window, cx);
            assert_eq!(this.canvas_state.doc.panes[1].rect.x, 500. + this.person.canvas_gap);
            this.undo_canvas(window, cx);
            assert_eq!(this.canvas_state.doc.panes[1].rect.x, 500.);
            this.undo_canvas(window, cx);
            assert_eq!(this.canvas_state.doc.panes[1].rect.x, 500., "only one undo step");
            this.canvas_keyboard("canvas.connect", &json!({}), true, window, cx);
            this.canvas_keyboard("canvas.go", &json!({"direction":"left"}), true, window, cx);
            this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
            assert_eq!(this.canvas_state.doc.wires.len(), 1);
            assert!(this.canvas_state.mode);
            this.canvas_keyboard("canvas.leave", &json!({}), true, window, cx);
            assert!(this.canvas_state.mode && this.canvas_state.selected.is_empty(), "Escape clears the selection; the canvas keeps the keyboard");
            assert!(this.focus.is_focused(window));
            this.canvas_keyboard("canvas.go", &json!({"direction":"left"}), true, window, cx);
            assert_eq!(this.canvas_state.selected, ["t1"]);
            this.canvas_keyboard("canvas.connect", &json!({}), true, window, cx);
            this.canvas_keyboard("canvas.leave", &json!({}), true, window, cx);
            assert!(this.canvas_state.mode, "Escape cancels the connection before leaving mode");
            this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
            assert!(!this.canvas_state.mode);
            assert!(this.focused_cell().unwrap().focus.is_focused(window));
            this.model.focus_pane("pane2");
            this.canvas_keyboard("canvas.mode", &json!({}), true, window, cx);
            this.canvas_keyboard("canvas.enter", &json!({}), true, window, cx);
            assert_eq!(this.model.focused_pane().as_deref(), Some("pane1"));
            this.canvas_keyboard("canvas.mode", &json!({}), true, window, cx);
            this.canvas_keyboard("canvas.leave", &json!({}), true, window, cx);
            this.sync(window, cx);
            assert!(this.focus.is_focused(window), "Escape keeps canvas focus across later syncs");
        }));
        // The file column takes layout width; focus fit uses that measured area, not the window.
        let home = crate::mods::app_dir();
        std::fs::create_dir_all(home.join("mods/files")).unwrap();
        std::fs::write(home.join("mods/files/mod.json"), r#"{"place":"none"}"#).unwrap();
        std::fs::write(home.join("mods/files/main.js"), "").unwrap();
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.spaces.push(crate::model::Space { id:"work".into(), name:"work".into(), folder:"/tmp".into(), machine:None, tabs:vec![], active:None, rest:Default::default() });
            this.canvas_state.doc.panel.tree_width = Some(400.);
            this.canvas_state.doc.spaces = serde_json::from_value(json!([
                {"space":"work", "rect":[0,0,900,600], "color":"blue", "frame":true}
            ])).unwrap();
            this.model.active = Some("work".into());
            // Fit takes the selection: here the space's Home card.
            this.canvas_state.selected = vec!["work".into()];
            this.sync_active_dock();
            this.sync(window, cx);
            cx.notify();
        }));
        cx.run_until_parked();
        cx.update(|window, cx| view.update(cx, |this, cx| {
            let bounds = this.bounds.borrow()["canopy-canvas"];
            let visible = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
            assert!(visible[0] < f32::from(window.viewport_size().width));
            let original = this.canvas_state.doc.camera;
            this.canvas_command("canvas.fit", window, cx);
            let target = this.canvas_state.motion_target_for_test();
            let center = target.to_screen([450., 300.]);
            assert!((center[0] - visible[0] / 2.).abs() < 0.001);
            assert!((center[1] - visible[1] / 2.).abs() < 0.001);
            this.canvas_command("canvas.fit", window, cx);
            assert_eq!(this.canvas_state.motion_target_for_test(), original);
        }));
    }

    #[test]
    fn broken_config_keeps_last_good_values_and_toasts_the_place() {
        in_own_process("config_reload");
    }

    #[gpui::test]
    fn config_reload(cx: &mut TestAppContext) {
        use serde_json::json;
        if !running_alone("config_reload") { return; }
        let (view, cx) = open_window(cx, "probe", "", json!({"id":"root", "type":"row", "children":[]}));
        view.update_in(cx, |this, window, cx| {
            this.listed_once = true;
            this.canvas_state.doc.panes = serde_json::from_value(json!([
                {"id":"t1","kind":"terminal","props":{"size":[200,100]},"rect":[0,0,200,100],"z":0},
                {"id":"t2","kind":"terminal","props":{"size":[200,100]},"rect":[224,0,200,100],"z":1}
            ])).unwrap();
            let settings = crate::settings::path();
            std::fs::write(&settings, "[canvas]\ngap = 60\nspace_fill = 0.08\npush = \"drop\"\n[terminal]\nsize = [140, 45]\n").unwrap();
            this.watched.settings = None;
            this.reload_config(window, cx);
            assert_eq!(this.person.canvas_gap, 60.);
            assert_eq!(this.canvas_state.doc.panes[1].rect.x, 260.);
            assert_eq!(crate::settings::get().canvas_gap, 60.);
            assert_eq!(crate::settings::get().space_fill, 0.08);
            assert_eq!(crate::settings::get().canvas_push, crate::settings::CanvasPush::Drop);
            assert_eq!(crate::settings::get().terminal_size, [140,45]);
            assert_eq!(this.person.space_fill, 0.08);
            assert_eq!(this.person.terminal_size, [140,45]);
            let programs = crate::programs::path();
            std::fs::write(&programs, r#"{"programs":{"phase6":{"name":"Mine"}}}"#).unwrap();
            this.watched.programs = None;
            this.reload_config(window, cx);
            assert_eq!(crate::programs::name("phase6"), "Mine");
            let keys_before: Vec<_> = cx.key_bindings().borrow().bindings()
                .filter(|b| b.action().name() == "gpui_shell::ShellAction")
                .map(|b| b.keystrokes().to_vec()).collect();
            // Settings and keys share config.toml: one broken file reports both.
            for (names, path, broken, diagnostic) in [(&["settings", "keys"][..], settings.clone(), "[canvas\n", "config.toml:1:"),
                (&["programs"][..], programs, "{\n  \"broken\": \n}", "programs.json:3:1:")] {
                std::fs::write(&path, broken).unwrap();
                if names[0] == "settings" {
                    this.watched.settings = None;
                    this.watched.keys = Some(std::time::UNIX_EPOCH);
                } else {
                    this.watched.programs = None;
                }
                this.reload_config(window, cx);
                for name in names {
                    assert!(std::fs::read_to_string(super::file(&format!("{name}.error"))).unwrap().contains(diagnostic), "{name}");
                }
                let toast = this.overlays.last().unwrap();
                let props = &this.copies[&format!("overlay:{}", toast.id)].inst.props;
                assert_eq!(props["level"], "error");
                assert!(props["body"].as_str().unwrap().starts_with(&diagnostic), "{props}");
                assert_eq!(this.person.canvas_gap, 60.);
                assert_eq!(crate::programs::name("phase6"), "Mine");
                let keys_after: Vec<_> = cx.key_bindings().borrow().bindings()
                    .filter(|b| b.action().name() == "gpui_shell::ShellAction")
                .map(|b| b.keystrokes().to_vec()).collect();
                assert_eq!(keys_after, keys_before);
            }
            // A programs.json with one wrong-shaped `model` is applied, and says what it left out.
            std::fs::write(crate::programs::path(), r#"{"programs":{"phase6":{"name":"Kept","model":"opus"}}}"#).unwrap();
            this.watched.programs = None;
            this.reload_config(window, cx);
            assert_eq!(crate::programs::name("phase6"), "Kept");
            assert!(std::fs::read_to_string(super::file("programs.error")).unwrap().contains("programs.phase6.model ignored"));
            let toast = this.overlays.last().unwrap();
            assert_eq!(this.copies[&format!("overlay:{}", toast.id)].inst.props["level"], "warning");
            std::fs::write(settings, "[canvas]\ngab = 24\ngap = 40\n").unwrap();
            this.watched.settings = None;
            this.reload_config(window, cx);
            assert_eq!(this.person.canvas_gap, 40., "the known keys still apply");
            let toast = this.overlays.last().unwrap();
            let props = &this.copies[&format!("overlay:{}", toast.id)].inst.props;
            assert_eq!(props["level"], "warning");
            assert!(props["body"].as_str().unwrap().contains("did you mean `canvas.gap`?"));
        });
    }

    #[test]
    fn panes_and_programs_raise_the_same_notice() {
        in_own_process("pane_notices");
    }

    #[gpui::test]
    fn pane_notices(cx: &mut TestAppContext) {
        use serde_json::json;
        if !running_alone("pane_notices") { return; }
        let (view, cx) = open_window(cx, "neighbor", "", json!({"id":"root", "type":"block", "content":{"mod":"neighbor"}}));
        view.update_in(cx, |this, window, cx| {
            this.listed_once = true;
            this.model.add_space("s1", "", "/tmp", crate::model::Tab::new("a", "", "pa", "t1"));
            this.model.add_space("s2", "", "/tmp", crate::model::Tab::new("c", "", "pc", "t3"));
            this.live.insert("t3".into(), json!({"state": "live", "pid": 3}));
            let note = this.run_as("canvas.pane_new", json!({"kind":"mod:note"}), true, window, cx)["pane"].as_str().unwrap().to_owned();
            // Looked at, nothing would show.
            this.window_active = false;
            let shown = |this: &super::AppWindow| -> Vec<serde_json::Value> {
                this.overlays.iter().filter(|o| o.kind == super::OverlayKind::Toast)
                    .map(|o| this.copies[&format!("overlay:{}", o.id)].inst.props.clone()).collect()
            };
            for (pane, kind, text) in [("pc", "failed", "Build broke"), (note.as_str(), "finished", "")] {
                let reply = this.run_as("pane.notify", json!({"pane": pane, "kind": kind, "text": text}), false, window, cx);
                assert_eq!(reply.get("error"), None, "{reply}");
            }
            let toasts = shown(this);
            assert_eq!((&toasts[0]["title"], &toasts[0]["body"]), (&json!("A command stopped with an error"), &json!("Build broke")));
            assert_eq!(toasts[0]["action"], json!({"name": "agent.focus", "args": {"terminal": "t3"}}));
            assert_eq!(toasts[1]["title"], "Note finished");
            assert_eq!(toasts[1]["action"], json!({"name": "pane.focus", "args": {"pane": note}}));
            assert!(this.run_as("pane.notify", json!({"pane": "nope", "kind": "failed"}), false, window, cx)["error"].is_string());
            assert!(this.run_as("pane.notify", json!({"pane": "pc", "kind": "note"}), false, window, cx)["error"].is_string());
        });
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn notifications_replace_wait_and_carry_a_helpers_note() {
        in_own_process("notification_delivery");
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[gpui::test]
    fn notification_delivery(cx: &mut TestAppContext) {
        use crate::notice::{Kind, Notice};
        use serde_json::json;
        use std::os::unix::fs::PermissionsExt;
        if !running_alone("notification_delivery") { return; }
        // No notify-send yet, and no sound player: only toasts.
        let bin = crate::mods::app_dir().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        unsafe { std::env::set_var("PATH", &bin) };
        let (view, cx) = open_window(cx, "neighbor", "", json!({"id":"root", "type":"block", "content":{"mod":"neighbor"}}));
        let toasts = |this: &super::AppWindow| -> Vec<String> {
            this.overlays.iter().filter(|o| o.kind == super::OverlayKind::Toast)
                .map(|o| this.copies[&format!("overlay:{}", o.id)].inst.props["title"].as_str().unwrap_or_default().to_owned()).collect()
        };
        let notice = |kind, text: Option<&str>| Notice { kind, turn: None, text: text.map(str::to_owned), at: 1, sent: false };
        view.update_in(cx, |this, window, cx| {
            this.listed_once = true;
            this.window_active = false;
            this.model.add_space("s1", "", "/tmp", crate::model::Tab::new("a", "", "pa", "t1"));
            this.model.add_space("s2", "", "/tmp", crate::model::Tab::new("c", "", "pc", "t3"));
            let label = |n: &Notice| json!({ "canopy.notice": serde_json::to_string(n).unwrap() });
            this.live.insert("t1".into(), json!({"state": "live", "pid": 1}));
            this.live.insert("t2".into(), json!({"state": "live", "pid": 2, "parent": "t1", "labels": label(&notice(Kind::Note, Some("Blocked: no key")))}));
            this.live.insert("t4".into(), json!({"state": "live", "pid": 4, "parent": "t1", "labels": label(&notice(Kind::Finished, None))}));
            this.tend_terminals(false, window, cx);
            assert_eq!(toasts(this), ["An agent has a note"], "a helper's note shows, its hooks stay quiet");
            for o in this.overlays.iter().map(|o| o.id.clone()).collect::<Vec<_>>() { this.remove_overlay(&o, window, cx); }

            this.notice("t1", notice(Kind::Finished, None), 1, false, window, cx);
            this.notice("t1", notice(Kind::Note, Some("Login fix done")), 1, false, window, cx);
            assert_eq!(toasts(this), ["An agent has a note"], "one event, one toast");
            for o in this.overlays.iter().map(|o| o.id.clone()).collect::<Vec<_>>() { this.remove_overlay(&o, window, cx); }
        });

        // A notify-send that logs what it is given and prints an id.
        let log = bin.join("sent");
        std::fs::write(bin.join("notify-send"), format!("#!/bin/sh\necho \"$@\" >> {}\necho 7\n", log.display())).unwrap();
        std::fs::set_permissions(bin.join("notify-send"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let banner = view.update_in(cx, |this, window, cx| {
            this.notice("t3", notice(Kind::Finished, None), 1, false, window, cx);
            this.delivered["t3"].banner.clone()
        });
        for _ in 0..500 {
            if banner.get().is_some() { break; }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(banner.get(), Some(&7));
        let replacement = view.update_in(cx, |this, window, cx| {
            this.notice("t3", notice(Kind::Note, Some("Tests pass")), 1, false, window, cx);
            this.delivered["t3"].banner.clone()
        });
        for _ in 0..500 {
            if replacement.get().is_some() { break; }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let sent = std::fs::read_to_string(&log).unwrap();
        assert!(sent.lines().nth(1).unwrap().contains("--replace-id=7"), "{sent}");

        // A problem's banner only says to look: its toast waits for the window.
        cx.deactivate_window();
        view.update_in(cx, |this, window, cx| {
            this.window_active = false;
            let problem = json!({"title": "The brain failed", "body": "No credits", "level": "error", "system_body": "Open Canopy to see why.", "offer": true});
            this.deliver(crate::notice::CHAT, problem, false, window, cx);
            assert!(toasts(this).is_empty());
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        view.update_in(cx, |this, _, _| assert_eq!(toasts(this), ["The brain failed"]));
    }

    #[test]
    fn canvas_pop_out_lifecycle() {
        in_own_process("pop_out_lifecycle");
    }

    #[gpui::test]
    fn pop_out_lifecycle(cx: &mut TestAppContext) {
        use serde_json::json;
        if !running_alone("pop_out_lifecycle") { return; }
        let (view, cx) = open_window(cx, "neighbor", "", json!({"id":"root", "type":"block", "content":{"mod":"neighbor"}}));
        let pop = cx.update(|window, cx| view.update(cx, |this, cx| {
            this.live.insert("t1".into(), json!({"pid":1}));
            this.cwds.insert("t1".into(), "/tmp".into());
            this.pop_canvas("t1".into(), false, window, cx);
            let pop = this.canvas_state.popped["t1"];
            let terminal = pop.read(cx).unwrap().terminal.clone();
            terminal.update(cx, |v, _| v.ended = Some("holder_lost".into()));
            this.tend_terminals(false, window, cx);
            assert!(terminal.read(cx).ended.is_none());
            terminal.update(cx, |v, _| v.ended = Some("holder_lost".into()));
            this.reconnected(crate::hc::offline(), cx);
            assert!(terminal.read(cx).ended.is_none());
            this.pop_canvas("t1".into(), true, window, cx);
            assert!(this.canvas_state.popped.is_empty());
            assert!(pop.read(cx).is_err());
            this.pop_canvas("t1".into(), false, window, cx);
            this.canvas_state.popped["t1"]
        }));
        let mut popped = gpui::VisualTestContext::from_window(pop.into(), &cx.cx);
        assert!(popped.simulate_close());
        // The test platform asks permission to close; the OS removes the window next.
        popped.update(|window, _| window.remove_window());
        cx.update(|window, cx| view.update(cx, |this, cx| {
            assert!(this.canvas_state.popped.is_empty());
            assert!(pop.read(cx).is_err());
            this.pop_canvas("t1".into(), false, window, cx);
        }));
        if cfg!(target_os = "macos") {
            cx.update(|_, cx| view.update(cx, |this, cx| {
                assert_eq!(this.canvas_state.popped.len(), 1);
                let pop = this.canvas_state.popped["t1"];
                this.close_pop_outs(cx);
                assert!(pop.read(cx).is_err());
            }));
        } else {
            assert!(cx.simulate_close());
        }
        cx.update(|_, cx| view.update(cx, |this, _| assert!(this.canvas_state.popped.is_empty())));
    }

    #[test]
    fn layout_terminals_survive_stream_loss_until_confirmed_closed() {
        in_own_process("layout_terminal_stream_loss");
    }

    #[gpui::test]
    fn layout_terminal_stream_loss(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("layout_terminal_stream_loss") {
            return;
        }
        let (view, cx) = open_window(cx, "neighbor", "", json!({
            "id": "root", "type": "row", "children": [
                { "id": "left", "type": "column", "children": [
                    { "id": "terminal", "type": "block", "content": { "terminal": "t1" } }
                ] },
                { "id": "right", "type": "column", "children": [
                    { "id": "neighbor", "type": "block", "content": { "mod": "neighbor" } }
                ] }
            ]
        }));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            let saved = |this: &mut super::AppWindow| -> crate::layout::Node {
                this.save();
                serde_json::from_str(&std::fs::read_to_string(super::layout_path("test")).unwrap()).unwrap()
            };
            let original = this.chrome.clone();
            this.terms["terminal"].view.update(cx, |v, _| v.ended = Some("holder_lost".into()));
            this.terminal_ended("terminal", window, cx);
            assert_eq!(this.chrome, original);
            assert_eq!(saved(this), original, "saving while disconnected must retain the slot");
            this.live.insert("t1".into(), json!({"pid": 1, "state": "live"}));
            this.tend_terminals(false, window, cx);
            assert!(this.terms["terminal"].view.read(cx).ended.is_none(), "recovered terminal reattaches");

            let mut closed = original.clone();
            closed.remove_slot("terminal");
            this.terms["terminal"].view.update(cx, |v, _| v.ended = Some("exited".into()));
            this.terminal_ended("terminal", window, cx);
            assert_eq!(this.chrome, closed, "exit removes only the slot");
            assert_eq!(saved(this), closed);

            let error = |kind| Err(crate::hc::RpcError(json!({"data": {"kind": kind}})).into());
            for (result, stale, removed) in [
                (Ok(json!({"state": "finished", "reason": "holder_lost"})), false, true),
                (error("not_found"), false, false),
                (error("unavailable"), false, false),
                (Ok(json!({"state": "finished", "reason": "holder_lost"})), true, false),
                (Ok(json!({"state": "live", "reason": "holder_lost"})), false, false),
            ] {
                this.chrome = original.clone();
                this.sync(window, cx);
                let generation = this.core_generation;
                if stale { this.core_generation += 1; }
                this.checking_closed = true;
                this.checked_closed(generation, vec![("terminal".into(), "t1".into(), result)], window, cx);
                assert!(!this.checking_closed);
                let expected = if removed { &closed } else { &original };
                assert_eq!(&this.chrome, expected);
                assert_eq!(&saved(this), expected);
            }
        }));
    }

    #[test]
    fn showing_the_tab_again_gives_its_pane_the_keyboard() {
        in_own_process("tab_shown_again");
    }

    /// A home page in a stack beside the tab: a space made while it shows
    /// gets the keyboard once `layout.select` shows the tab again.
    #[gpui::test]
    fn tab_shown_again(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("tab_shown_again") {
            return;
        }
        let (view, cx) = open_window(cx, "home", "", json!({
            "id": "center", "type": "stack", "active": "main", "children": [
                { "id": "main", "type": "block", "content": { "tab": "active" } },
                { "id": "home", "type": "block", "content": { "mod": "home" } }
            ]
        }));
        let select = |child: &str, cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| view.update(cx, |this, cx| this.run("layout.select", json!({ "stack": "center", "child": child }), window, cx)));
            cx.run_until_parked();
        };
        select("home", cx);
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("sp1", "", "/tmp", crate::model::Tab::new("tb1", "", "p1", "t1"));
            this.sync(window, cx);
        }));
        cx.run_until_parked();
        let pane_focused = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| view.read(cx).pane_focus("p1", cx).unwrap().is_focused(window));
        assert!(!pane_focused(cx), "hidden, the pane can't hold the keyboard");
        select("main", cx);
        assert!(pane_focused(cx));
    }

    #[test]
    fn close_keys_dismiss_the_top_dialog_without_closing_the_tab() {
        in_own_process("close_keys_dismiss_dialog");
    }

    #[gpui::test]
    fn close_keys_dismiss_dialog(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("close_keys_dismiss_dialog") {
            return;
        }
        let (view, cx) = open_window(cx, "unused", "", json!({
            "id": "root", "type": "block", "content": { "tab": "active" }
        }));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("sp1", "", "/tmp", crate::model::Tab::new("tb1", "", "p1", "t1"));
            this.sync(window, cx);
            this.open_overlay("bottom".into(), json!({"kind": "dialog"}), window, cx);
            for kind in ["dialog", "popup"] {
                for name in ["tab.close", "pane.close"] {
                    let mut bindings = vec![None, Some(json!({}))];
                    if name == "tab.close" {
                        bindings.extend([Some(json!({"confirmed": true})), Some(json!({"id": null})), Some(json!({"id": null, "confirmed": true}))]);
                    } else {
                        bindings.push(Some(json!({"pane": null})));
                    }
                    for args in bindings {
                        this.open_overlay("top".into(), json!({"kind": kind}), window, cx);
                        if let Some(args) = args {
                            this.run_key(name, args, window, cx);
                        } else {
                            this.run_action(name, window, cx);
                        }
                        assert!(!this.overlays.iter().any(|o| o.id == "top"));
                        assert!(this.overlays.iter().any(|o| o.id == "bottom"));
                        assert_eq!(this.model.focused_pane().as_deref(), Some("p1"));
                        assert!(this.model.tab("tb1").is_some());
                    }
                }
            }
        }));
    }

    #[test]
    fn an_approved_tab_pane_close_keeps_its_target() {
        in_own_process("tab_pane_close_is_pinned");
    }

    #[gpui::test]
    fn tab_pane_close_is_pinned(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("tab_pane_close_is_pinned") {
            return;
        }
        let (view, cx) = open_window(cx, "unused", "", json!({
            "id": "root", "type": "block", "content": { "tab": "active" }
        }));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("sp1", "", "/tmp", crate::model::Tab::new("tb1", "", "p1", "t1"));
            this.live.insert("t1".into(), json!({"state":"live", "pid":1, "program":{"agent":true,"key":"claude"}, "labels":{"canopy.role":"orchestrator"}}));
            this.sync(window, cx);
            this.gate("t1", "pane.close", &json!(null), window, cx).unwrap();
            let card = &this.copies[&this.overlays.last().unwrap().slot].inst.props;
            assert_eq!(card["command"]["args"]["args"], json!({"pane": "p1"}), "{card}");
        }));
    }

    #[test]
    fn a_second_rename_press_closes_the_prompt() {
        in_own_process("rename_prompt_opens_once");
    }

    #[gpui::test]
    fn rename_prompt_opens_once(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("rename_prompt_opens_once") {
            return;
        }
        let (view, cx) = open_window(cx, "unused", "", json!({
            "id": "root", "type": "block", "content": { "tab": "active" }
        }));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("sp1", "", "/tmp", crate::model::Tab::new("tb1", "", "p1", "t1"));
            this.sync(window, cx);
            let prompts = |this: &super::AppWindow| this.overlays.iter().filter(|o| o.id == "rename").count();
            this.run("tab.rename", json!({}), window, cx);
            assert_eq!(prompts(this), 1);
            this.run("tab.rename", json!({}), window, cx);
            assert_eq!(prompts(this), 0, "a second press closes the prompt");
            this.run("tab.rename", json!({}), window, cx);
            assert_eq!(prompts(this), 1, "and a third opens it again");
        }));
    }

    #[test]
    fn pane_ring_follows_keyboard_focus() {
        in_own_process("pane_ring_focus");
    }

    #[gpui::test]
    fn pane_ring_focus(cx: &mut gpui::TestAppContext) {
        if !running_alone("pane_ring_focus") {
            return;
        }
        let (view, cx) = open_window(cx, "unused", "", serde_json::json!({
            "id": "pane", "type": "block", "content": { "terminal": "t1" }
        }));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.focused_pane = Some("pane".into());
            let pane = this.pane_focus("pane", cx).unwrap();
            pane.focus(window, cx);
            assert!(this.focused_path(window, cx).contains("pane"));
            let input = cx.focus_handle();
            input.focus(window, cx);
            assert!(this.focused_path(window, cx).is_empty());
            assert_eq!(this.focused_pane.as_deref(), Some("pane"));
            pane.focus(window, cx);
            assert!(this.focused_path(window, cx).contains("pane"));
        }));
        cx.deactivate_window();
        cx.update(|window, cx| view.update(cx, |this, cx| {
            assert!(this.focused_path(window, cx).contains("pane"));
        }));
    }

    #[test]
    fn find_focus_survives_tab_and_space_switches() {
        in_own_process("find_focus_switches");
    }

    #[gpui::test]
    fn find_focus_switches(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("find_focus_switches") {
            return;
        }
        cx.update(gpui_base::init);
        let (view, cx) = open_window(cx, "unused", "", json!({
            "id": "main", "type": "block", "content": { "tab": "active" }
        }));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            this.model.add_space("s1", "one", "", crate::model::Tab::new("a", "a", "pa", "t1"));
            this.model.add_tab("s1", crate::model::Tab::new("b", "b", "pb", "t2"));
            this.model.add_space("s2", "two", "", crate::model::Tab::new("c", "c", "pc", "t3"));
            this.model.select_tab("a");
            this.sync(window, cx);
            this.dispatch("terminal.search", &json!({}), true, window, cx);
        }));
        cx.run_until_parked();
        cx.simulate_keystrokes("n e e d l e");
        for (action, args) in [
            ("tab.select", json!({"id": "b"})),
            ("tab.select", json!({"id": "a"})),
            ("space.select", json!({"id": "s2"})),
            ("space.select", json!({"id": "s1"})),
        ] {
            cx.update(|window, cx| view.update(cx, |this, cx| {
                this.dispatch(action, &args, true, window, cx);
            }));
            cx.run_until_parked();
            if args["id"] == "a" || args["id"] == "s1" {
                cx.update(|window, cx| view.update(cx, |this, cx| {
                    let term = this.pane_term("pa").unwrap();
                    assert!(!term.focus.is_focused(window), "returning must not send a find query to the program");
                    assert!(this.pane_focus("pa", cx).unwrap().is_focused(window));
                    assert!(this.focused_path(window, cx).contains("pa"), "Find focus must keep the pane ring");
                }));
                cx.simulate_keystrokes("x");
            }
        }
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.update(|window, cx| view.update(cx, |this, _| {
            assert!(this.pane_term("pa").unwrap().focus.is_focused(window));
        }));
    }

    #[test]
    fn the_toast_clock_runs_only_while_a_toast_is_up() {
        in_own_process("toast_clock");
    }

    /// No mod root wakes for toasts it doesn't have: the clock starts with a
    /// toast and stops once the last one has left.
    #[gpui::test]
    fn toast_clock(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("toast_clock") {
            return;
        }
        let (view, cx) = open_window(cx, "probe", "import { View, div } from \"gpui-kit\";\nexport default class P extends View { render() { return div(); } }", json!({ "id": "probe", "type": "block", "content": { "mod": "probe" } }));
        cx.run_until_parked();
        let roots: Vec<_> = view.update(cx, |this, _| this.copies.values().filter_map(|c| c.root.clone()).collect());
        assert!(!roots.is_empty(), "no mod loaded");
        let running = |cx: &mut gpui::VisualTestContext| roots.iter().filter(|r| r.read_with(cx, |r, _| r.toast_clock_running())).count();
        assert_eq!(running(cx), 0, "no toasts, no clock");
        let root = roots[0].clone();
        cx.update(|window, cx| root.update(cx, |r, cx| r.push_toast(gpui_shell::ToastRequest::new("Saved"), window, cx)));
        assert_eq!(running(cx), 1, "a toast starts its root's clock, and only its");
        cx.executor().advance_clock(gpui_shell::ToastRequest::DEFAULT_TIMEOUT / 2);
        cx.run_until_parked();
        assert_eq!((running(cx), root.read_with(cx, |r, _| r.toast_count())), (1, 1), "still up, still ticking");
        cx.executor().advance_clock(gpui_shell::ToastRequest::DEFAULT_TIMEOUT * 2);
        cx.run_until_parked();
        assert_eq!(root.read_with(cx, |r, _| r.toast_count()), 0, "the toast timed out and left");
        assert_eq!(running(cx), 0, "and the clock stopped with it");
    }

    /// Mods see window().active follow the focus, losing it too: a probe mod
    /// notes every value it renders with while the window is focused and
    /// blurred, and the poll that checks the focus runs in between.
    #[test]
    fn mods_see_the_window_lose_and_regain_focus() {
        in_own_process("focus_window");
    }

    #[gpui::test]
    fn focus_window(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("focus_window") {
            return;
        }
        let probe = r#"import { View, div } from "gpui-kit";
import { window, shared, setShared } from "canopy";

export default class Probe extends View {
  render() {
    const active = window().active;
    if (active !== this.last) {
      this.last = active;
      setShared("probe.seen", [...(shared("probe.seen") ?? []), active]);
    }
    return div();
  }
}
"#;
        let layout = json!({ "id": "root", "type": "row", "children": [
            { "id": "probe", "type": "block", "content": { "mod": "active-probe" } }
        ] });
        let (_view, cx) = open_window(cx, "active-probe", probe, layout);
        // What the probe saw last, after the focus poll (every 400 ms) had its turn.
        let seen = |cx: &mut gpui::VisualTestContext| {
            cx.executor().advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
            crate::mods::shared("probe.seen").and_then(|v| v.as_array()?.last().cloned())
        };
        for _ in 0..2 {
            cx.update(|window, _| window.activate_window());
            assert_eq!(seen(cx), Some(json!(true)), "focused: {:?}", crate::mods::shared("probe.seen"));
            cx.deactivate_window();
            assert_eq!(seen(cx), Some(json!(false)), "blurred: {:?}", crate::mods::shared("probe.seen"));
        }
    }

    #[test]
    fn switching_spaces_restores_their_docks() {
        in_own_process("space_dock_switches");
    }

    #[gpui::test]
    fn space_dock_switches(cx: &mut gpui::TestAppContext) {
        use serde_json::json;

        if !running_alone("space_dock_switches") { return; }
        let probe = r#"import { View, div } from "gpui-kit";
import { spaces, setShared } from "canopy";
export default class Probe extends View {
  render() {
    setShared("probe.activeSpace", spaces().find(space => space.active)?.id ?? null);
    return div();
  }
}"#;
        let (view, cx) = open_window(cx, "strip-probe", probe, json!({"id":"root","type":"column","children":[
            {"id":"canvas","type":"canvas"},{"id":"status","type":"block","content":{"mod":"strip-probe"}}
        ]}));
        let keys = crate::keys::DEFAULTS;
        let project = std::path::PathBuf::from(super::home()).join("one");
        cx.update(|window, cx| view.update(cx, |this, cx| {
            for (id, folder) in [("sp1", project.clone()), ("sp2", project.with_file_name("two")), ("sp3", project.with_file_name("three"))] {
                this.model.add_space(id, id, folder.to_str().unwrap(), crate::model::Tab::new(id, "", id, id));
                this.canvas_state.doc.cameras.insert(id.into(), Default::default());
            }
            crate::keys::install(crate::keys::parse(keys).unwrap(), cx);
            let legacy_file = project.with_file_name("two").join("readme.txt");
            this.canvas_state.doc.panel.tabs.push(crate::canvas::PanelTab::doc(legacy_file.to_str().unwrap()));
            this.go_room(Some("sp1".into()), window, cx);
            this.sync(window, cx);
        }));
        cx.run_until_parked();
        assert_eq!(crate::mods::shared("probe.activeSpace"), Some(json!("sp1")));

        let key = |n| if cfg!(target_os = "macos") { format!("cmd-alt-{n}") } else { format!("ctrl-alt-{n}") };
        cx.simulate_keystrokes(&key(2));
        cx.update(|window, cx| view.update(cx, |this, cx| {
            assert!(this.canvas_state.file.is_none(), "a new space opens on its canvas");
            assert_eq!(this.canvas_state.active_dock_space(), Some("sp2"));
            assert_eq!(this.canvas_state.panel_tabs().next().and_then(crate::canvas::PanelTab::file)
                .map(std::path::Path::new), Some(project.with_file_name("two").join("readme.txt").as_path()));
            let sim: crate::canvas::Pane = serde_json::from_value(json!({
                "id":"fixture-sim","kind":"sim","props":{"udid":""},
                "rect":[0,0,350,600],"z":0,"space":"sp2"
            })).unwrap();
            this.canvas_state.doc.panes.push(sim);
            this.canvas_state.doc.dock("fixture-sim");
            this.canvas_state.file = Some(crate::canvas::PanelTab::Pane("fixture-sim".into()));
            this.canvas_command("panel.close", window, cx);
            assert!(this.canvas_state.file.is_none(), "back on the canvas in the current space");
            this.canvas_state.file = Some(crate::canvas::PanelTab::Pane("fixture-sim".into()));
        }));
        cx.run_until_parked();
        assert_eq!(crate::mods::shared("probe.activeSpace"), Some(json!("sp2")));

        for _ in 0..2 {
            let tab = cx.debug_bounds("space-tab-sp1").unwrap();
            cx.simulate_click(tab.center(), gpui::Modifiers::default());
            cx.run_until_parked();
            view.read_with(cx, |this, _| {
                assert!(this.canvas_state.file.is_none());
                assert!(this.canvas_state.panel_tabs().next().is_none());
                let tree = this.panel_mods().into_iter().find(|(slot, _)| slot == "canvas-tree").unwrap().1;
                assert_eq!(tree.props["root"], json!(project));
            });
            assert_eq!(crate::mods::shared("probe.activeSpace"), Some(json!("sp1")));

            cx.simulate_keystrokes(&key(2));
            cx.run_until_parked();
            view.read_with(cx, |this, _| {
                assert_eq!(this.canvas_state.file.as_ref().and_then(crate::canvas::PanelTab::pane).map(String::as_str),
                    Some("fixture-sim"));
            });
            assert_eq!(crate::mods::shared("probe.activeSpace"), Some(json!("sp2")));

            cx.simulate_keystrokes(&key(3));
            cx.run_until_parked();
            view.read_with(cx, |this, _| {
                assert!(this.canvas_state.file.is_none());
                assert!(this.canvas_state.panel_tabs().next().is_none());
            });
            assert_eq!(crate::mods::shared("probe.activeSpace"), Some(json!("sp3")));
        }

        // Closing a space closes the file tabs only it owned, but never an unsaved draft.
        cx.update(|window, cx| view.update(cx, |this, cx| {
            let three = project.with_file_name("three");
            let file = three.join("notes.md").to_str().unwrap().to_owned();
            let tab = crate::canvas::PanelTab::doc(file.clone());
            this.canvas_state.doc.panel.tabs.push(tab.clone());
            this.canvas_state.doc.panel.file_spaces.insert(file.clone(), vec![Some(crate::canvas::SpaceId("sp3".into()))]);
            this.canvas_state.dirty.insert(file.clone(), 1);
            this.dispatch("space.close", &json!({"id":"sp3","confirmed":true}), true, window, cx);
            assert!(this.model.space("sp3").is_some() && this.canvas_state.doc.panel.tabs.contains(&tab), "an unsaved draft keeps its space open");
            this.canvas_state.dirty.remove(&file);
            this.dispatch("space.close", &json!({"id":"sp3","confirmed":true}), true, window, cx);
            assert!(this.model.space("sp3").is_none());
            assert!(!this.canvas_state.doc.panel.tabs.contains(&tab) && !this.canvas_state.doc.panel.file_spaces.contains_key(&file));
            let switched = this.run_as("files.branch_switch", json!({"root":three,"branch":"topic"}), false, window, cx);
            assert_ne!(switched["error"], "Save your edits in this checkout before switching branches", "a closed space's tab no longer blocks");

            // An agent cannot close a space over a note's text; the person can, also by allowing it.
            let document = this.documents.entry("".into()).or_default();
            (document.read_attempted, document.available) = (true, true);
            for (space, pane) in [("sp1", "n1"), ("sp2", "n2")] {
                let note = json!({"id":pane,"kind":"mod:note","props":{"text":"mine"},"rect":[0,0,200,100],"z":1,"space":space});
                this.canvas_state.doc.panes.push(serde_json::from_value(note).unwrap());
            }
            // Undoing an opened space keeps it and says so.
            let kept = crate::orchestrator::Reverse::KeepSpace(crate::orchestrator::SpaceId("sp2".into()));
            let skipped = this.orchestrator_undo(&[kept], window, cx);
            assert!(skipped.len() == 1 && skipped[0].contains("was kept") && this.model.space("sp2").is_some(), "{skipped:?}");
            let close = json!({"id":"sp2","confirmed":true});
            let refused = this.run_as("space.close", close.clone(), false, window, cx);
            assert!(refused["error"].as_str().unwrap().contains("pane n2 holds text"), "{refused}");
            assert!(this.model.space("sp2").is_some() && this.canvas_state.doc.panes.iter().any(|p| p.id == "n2"));
            this.run_as("space.close", close, true, window, cx);
            assert!(this.model.space("sp2").is_none() && !this.canvas_state.doc.panes.iter().any(|p| p.id == "n2"));
            this.run_as("orchestrator.run", json!({"command":"space.close","args":{"id":"sp1","confirmed":true}}), true, window, cx);
            assert!(this.model.space("sp1").is_none() && !this.canvas_state.doc.panes.iter().any(|p| p.id == "n1"));
        }));
    }

    include!("window/pane_size_tests.rs");
    include!("window/drag_tests.rs");

    /// The whole path, in a real window: a layout names the toast mod, a
    /// notification opens it with its props, and it can close itself (as one
    /// that hands notifications to the system does). Unknown: the shipped toast.
    #[test]
    fn a_layout_s_toast_mod_gets_every_notification() {
        in_own_process("toast_window");
    }

    #[gpui::test]
    fn toast_window(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("toast_window") {
            return;
        }
        let forward = r#"import { View, div } from "gpui-kit";
import { props, closeOverlay, shared, setShared } from "canopy";

export default class SystemToast extends View {
  render() {
    const p = props();
    // A real one would exec("notify-send", [p.title, p.body]) here.
    setShared("toast-test.seen", [...(shared("toast-test.seen") ?? []), `${p.title}: ${p.body}`]);
    closeOverlay(p.overlay);
    return div();
  }
}
"#;
        let layout = json!({ "id": "root", "type": "row", "toast": "system-toast", "children": [] });
        let (view, cx) = open_window(cx, "system-toast", forward, layout);
        let notify = |cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |this, window, cx| {
                this.sync_folders(window, cx);
                let note = json!({ "kind": "toast", "notification": { "title": "Build finished", "body": "All green", "level": "success" } });
                let id = crate::mods::new_overlay_id();
                this.open_overlay(id.clone(), note, window, cx);
                (id.clone(), this.copies[&format!("overlay:{id}")].inst.name.clone())
            })
        };
        // Canopy's own notes ("Your edits are in …") may show up too.
        let shown = |id: &str, cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            view.update(cx, |this, _| this.overlays.iter().any(|o| o.id == id))
        };

        let (id, name) = notify(cx);
        assert_eq!(name, "system-toast");
        assert!(!shown(&id, cx), "the layout's mod closed the notification");
        let seen = crate::mods::shared("toast-test.seen").unwrap_or_default();
        assert!(seen.as_array().unwrap().contains(&json!("Build finished: All green")), "the mod got the notification's props: {seen}");

        view.update(cx, |this, _| this.chrome.toast = Some("no-such-mod".into()));
        let (id, name) = notify(cx);
        assert_eq!(name, "toast");
        assert!(shown(&id, cx), "an unknown mod falls back to the shipped toast, which stays");

        // A toast under the pointer waits; one away from it times out; a kept one never does.
        let [read, missed] = [(); 2].map(|_| view.update_in(cx, |this, window, cx| {
            let id = crate::mods::new_overlay_id();
            this.open_overlay(id.clone(), json!({ "kind": "toast", "notification": { "title": "t", "timeout": 1 } }), window, cx);
            id
        }));
        std::thread::sleep(std::time::Duration::from_millis(5));
        let pointer = point(px(10.), px(10.));
        view.update_in(cx, |this, window, cx| {
            this.bounds.borrow_mut().insert(format!("cover:overlay:{read}"), gpui::Bounds::new(point(px(0.), px(0.)), gpui::size(px(340.), px(72.))));
            this.expire_toasts(pointer, window, cx);
            assert!(this.overlays.iter().any(|o| o.id == read), "the toast being read stays");
            assert!(!this.overlays.iter().any(|o| o.id == missed), "the other one timed out");
            this.handle(crate::mods::Request::KeepOverlay { id: read.clone() }, window, cx);
            this.bounds.borrow_mut().clear();
        });
        std::thread::sleep(std::time::Duration::from_millis(5));
        view.update_in(cx, |this, window, cx| {
            this.expire_toasts(pointer, window, cx);
            assert!(this.overlays.iter().any(|o| o.id == read), "a kept toast stays until closed");
        });
    }

    #[test]
    fn docking_keeps_the_layouts_notification_and_menu_mods() {
        in_own_process("dock_root_choices");
    }

    #[gpui::test]
    fn dock_root_choices(cx: &mut gpui::TestAppContext) {
        use serde_json::json;
        if !running_alone("dock_root_choices") {
            return;
        }
        let layout = json!({
            "id": "root", "type": "row", "toast": "chosen", "terminal_menu": "chosen", "children": []
        });
        let (view, cx) = open_window(cx, "chosen", "", layout);
        let check_handlers = |cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |this, window, cx| {
                let id = crate::mods::new_overlay_id();
                this.open_overlay(id.clone(), json!({
                    "kind": "toast", "notification": { "title": "After docking", "body": "Still chosen" }
                }), window, cx);
                assert_eq!(this.copies[&format!("overlay:{id}")].inst.name, "chosen");
                this.close_overlay(&id, window, cx);
                this.open_menu(MenuTab::Tab, json!({}), None, window, cx);
                let id = this.overlays.last().unwrap().id.clone();
                assert_eq!(this.copies[&format!("overlay:{id}")].inst.name, "chosen");
                this.close_overlay(&id, window, cx);
            });
        };
        check_handlers(cx);
        let folder = crate::mods::app_dir().join("mods/new-top");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("mod.json"), r#"{"place":"top"}"#).unwrap();
        std::fs::write(folder.join("main.js"), "").unwrap();
        view.update_in(cx, |this, window, cx| {
            this.sync_folders(window, cx);
            assert_eq!(this.chrome.axis(), Some(crate::layout::Axis::Column));
            assert!(this.chrome.walk().iter().any(|n| matches!(
                n.content(), Some(crate::layout::Content::Mod { name, .. }) if name == "new-top"
            )));
            this.save();
        });
        check_handlers(cx);
        view.update_in(cx, |this, window, cx| {
            this.load_layout("test");
            this.sync(window, cx);
        });
        check_handlers(cx);
    }

    #[test]
    fn toast_is_a_root_layout_choice_that_roundtrips() {
        let mut root = super::default_layout("docked");
        assert_eq!(root.toast, None);
        assert!(serde_json::to_value(&root).unwrap().get("toast").is_none());
        root.toast = Some("system-toast".into());
        let restored: super::Node = serde_json::from_value(serde_json::to_value(&root).unwrap()).unwrap();
        assert_eq!(restored.toast.as_deref(), Some("system-toast"));
    }

    #[test]
    fn terminal_menu_preserves_clicked_target_and_uses_mod_dimensions() {
        use serde_json::json;
        let target = json!({ "pane": "p2", "terminal": "t8" });
        let stock = super::terminal_menu_spec("menu", &json!({}), MenuTab::Pane, target.clone());
        assert_eq!(stock["width"], 220.0);
        assert_eq!(stock["height"], 260.0);
        assert_eq!(super::terminal_menu_spec("menu", &json!({"frame": "none"}), MenuTab::Pane, json!({}))["frame"], "none");
        let custom = super::terminal_menu_spec("personal-menu", &json!({"kind": "dialog", "width": 310, "height": 120}), MenuTab::Pane, target.clone());
        assert_eq!(custom["mod"], "personal-menu");
        assert_eq!(custom["kind"], "popup");
        assert_eq!(custom["width"], 310.0);
        assert_eq!(custom["height"], 120.0);
        assert_eq!(custom["props"], json!({"tab": "pane", "target": target}));
        let partial = super::terminal_menu_spec("personal-menu", &json!({"width": 0.4}), MenuTab::Pane, json!({}));
        assert_eq!(partial["width"], 0.4);
        assert_eq!(partial["height"], 260.0);
    }

    #[test]
    fn composition_focus_only_uses_visible_terminal_blocks() {
        let chrome: super::Node = serde_json::from_value(serde_json::json!({
            "id": "composition", "type": "row", "children": [
                { "id": "left", "type": "block", "content": {"terminal": "t1"} },
                { "id": "right", "type": "block", "content": {"terminal": "other/t2"} },
                { "id": "hidden", "type": "block", "hidden": true, "content": {"terminal": "t3"} },
                { "id": "tabs", "type": "block", "content": {"tab": "active"} }
            ]
        })).unwrap();
        assert_eq!(super::terminal_block(&chrome, Some("left")).and_then(|n| n.terminal()), Some("t1"));
        assert_eq!(super::terminal_block(&chrome, Some("right")).and_then(|n| n.terminal()), Some("other/t2"));
        for id in [None, Some("hidden"), Some("tabs"), Some("source-pane"), Some("overlay:term")] {
            assert!(super::terminal_block(&chrome, id).is_none());
        }
    }

    #[test]
    fn pane_swap_refuses_a_direction_that_is_not_a_string() {
        use serde_json::json;
        for direction in [json!(false), json!(1), json!(["left"]), json!({"to": "left"})] {
            for args in [json!({"direction": direction}), json!({"direction": direction, "target": "p2"})] {
                assert_eq!(super::swap_by(&args), Err("pane.swap direction must be a string (or null to omit it)".into()), "{args}");
            }
        }
        assert_eq!(super::swap_by(&json!({"direction": null, "target": "p2"})), Ok(super::SwapBy::Target("p2")));
    }

    fn swap_model() -> super::Model {
        use crate::layout::Axis;
        let mut m = super::Model::default();
        m.add_space("s1", "api", "/src", super::Tab::new("c1", "", "x1", "t1"));
        m.split("x1", Axis::Row, "x2", "t2");
        m.add_tab("s1", super::Tab::new("c2", "", "x3", "t3"));
        m.select_tab("c1");
        m.focus_pane("x1");
        m
    }

    fn swap_state(m: &super::Model) -> (Vec<String>, Vec<String>, Option<String>) {
        let order = |tab: &str| m.tab(tab).unwrap().root.panes().iter().map(|n| n.id.clone()).collect();
        (order("c1"), order("c2"), m.focused_pane())
    }

    #[test]
    fn an_explicit_pane_swaps_with_its_neighbor_in_the_shown_tab() {
        let mut m = swap_model();
        assert_eq!(super::swap_with_neighbor(&mut m, "x2", true, Some("x1".into())), Ok(()));
        assert_eq!(swap_state(&m), (vec!["x2".into(), "x1".into()], vec!["x3".into()], Some("x1".into())));
        assert_eq!(super::swap_with_neighbor(&mut m, "x2", true, None), Ok(()));
        assert_eq!(swap_state(&m).0, ["x2", "x1"]);
    }

    #[test]
    fn an_explicit_pane_swap_by_direction_refuses_panes_it_cannot_place() {
        let mut m = swap_model();
        let container = m.tab("c1").unwrap().root.id.clone();
        let before = swap_state(&m);
        let cases = [
            ("nope".to_owned(), "no pane \"nope\"".to_owned()),
            (container.clone(), format!("no pane {container:?}")),
            ("x3".to_owned(), "pane.swap direction needs a pane in the shown tab, not \"x3\"".to_owned()),
        ];
        for (pane, error) in cases {
            assert_eq!(super::swap_with_neighbor(&mut m, &pane, true, Some("x1".into())), Err(error), "{pane}");
            assert_eq!(swap_state(&m), before, "{pane}");
        }
    }

    #[test]
    fn pane_swap_takes_exactly_one_of_direction_or_target() {
        use super::SwapBy;
        use serde_json::json;
        for dir in ["left", "right", "up", "down"] {
            assert_eq!(super::swap_by(&json!({"direction": dir})), Ok(SwapBy::Direction(dir)));
        }
        assert_eq!(super::swap_by(&json!({"target": "p2", "pane": "p1"})), Ok(SwapBy::Target("p2")));
        assert_eq!(super::swap_by(&json!({"direction": "left", "target": "p2"})), Err("pane.swap takes direction or target, not both".into()));
        for neither in [json!({}), json!(null), json!({"pane": "p1"}), json!({"direction": null, "target": null})] {
            assert_eq!(super::swap_by(&neither), Err("pane.swap needs direction or target".into()), "{neither}");
        }
        assert_eq!(super::swap_by(&json!({"direction": "sideways"})), Err("pane.swap direction is left, right, up or down, not \"sideways\"".into()));
    }

    #[test]
    fn composition_commands_never_default_to_a_source_pane() {
        use serde_json::json;
        for name in ["pane.split", "pane.close", "pane.zoom", "pane.go", "pane.swap", "terminal.show"] {
            assert!(super::needs_model_pane(name, &json!({})), "{name}");
            assert!(super::needs_model_pane(name, &json!({"pane": null})), "{name}");
        }
        for name in ["pane.split", "pane.close", "pane.zoom", "pane.swap", "terminal.show"] {
            assert!(!super::needs_model_pane(name, &json!({"pane": "explicit-pane"})), "{name}");
        }
        assert!(super::needs_model_pane("pane.go", &json!({"pane": "explicit-pane"})));
        for name in ["terminal.open", "terminal.keep"] {
            for place in ["right", "down"] {
                assert!(super::needs_model_pane(name, &json!({"place": place})), "{name} {place}");
            }
            assert!(!super::needs_model_pane(name, &json!({})), "{name}");
            assert!(!super::needs_model_pane(name, &json!({"place": "tab"})), "{name}");
        }
        for name in ["pane.focus", "terminal.copy", "terminal.paste", "terminal.paste_image"] {
            assert!(!super::needs_model_pane(name, &json!({})), "{name}");
        }
    }

    #[test]
    fn a_folder_is_asked_again_only_when_its_answer_could_have_changed() {
        use super::{FolderCheck, recheck};
        let checked = |busy, repo| FolderCheck { cwd: "/src".into(), busy, repo };
        assert!(recheck(None, "/src", false, false), "never asked");
        assert!(!recheck(Some(&checked(false, true)), "/src", false, false), "nothing happened");
        assert!(recheck(Some(&checked(false, true)), "/elsewhere", false, false), "it moved");
        assert!(recheck(Some(&checked(true, true)), "/src", false, false), "a command or turn ended");
        assert!(!recheck(Some(&checked(false, true)), "/src", true, false), "one started");
        assert!(recheck(Some(&checked(false, true)), "/src", false, true), "a repo, the window just came forward");
        assert!(!recheck(Some(&checked(false, false)), "/src", false, true), "not a repo: the window alone does not ask again");
    }

    #[test]
    fn a_plain_shell_is_not_an_agent_caller() {
        let rec = |status: &str, shell: bool, agent: bool| serde_json::json!({ "status": status, "program": { "shell": shell, "agent": agent } });
        assert!(!super::canvas_view::is_agent(&rec("", true, false)), "a shell the person types in");
        assert!(super::canvas_view::is_agent(&rec("idle", false, true)), "an agent");
    }

    #[test]
    fn busy_is_an_agent_working_or_a_program_in_front_of_the_shell() {
        let rec = |status: &str, shell: bool, agent: bool| {
            serde_json::json!({ "status": status, "program": { "shell": shell, "agent": agent } })
        };
        assert!(super::busy(&rec("working", false, true)), "an agent's turn");
        assert!(!super::busy(&rec("done", false, true)), "an agent started from a shell, its turn over");
        assert!(super::busy(&rec("", false, false)), "vim in front of the shell");
        assert!(!super::busy(&rec("", true, false)), "the shell's prompt");
    }

    #[test]
    fn shipped_layouts_parse_and_show_what_they_promise() {
        use crate::layout::{Shadow, Shell};
        assert_eq!(super::shipped_layouts(), ["docked", "islands"]);
        let [docked, islands] = ["docked", "islands"].map(super::default_layout);
        for layout in [&docked, &islands] {
            assert!(layout.walk().iter().any(|n| matches!(n.kind, super::Kind::Canvas)) && layout.find("toolbar").is_none(), "one canvas, the toolbar floats on it");
            let mut look = layout.look.clone();
            let problems = |look: &crate::layout::Look| crate::settings::Settings::compose(&Default::default(), look, true).problems();
            assert!(problems(&look).is_empty(), "{:?}", problems(&look));
            look.colors.get_or_insert_default().insert("panel".into(), "no-such-color".into());
            assert_eq!(problems(&look).len(), 1, "a name no theme has is reported");
        }
        for gone in ["missing-layout", "main", "classic"] { assert_eq!(super::default_layout(gone), docked, "{gone}"); }
        // The two differ in values only, and a layout that says nothing is docked.
        assert_eq!(docked.look.shell.clone().unwrap(), Shell::default());
        let shell = islands.look.shell.clone().unwrap();
        assert!(shell.floats() && !Shell::default().floats());
        assert_eq!((shell.panel.radius, shell.bar.radius, shell.pane.radius, shell.pane.shadow), (16., 13., 16., Shadow::Glow));
    }

    #[test]
    fn layouts_switch_in_an_open_window() { in_own_process("layout_switch"); }

    /// From Settings and from an edit of config.toml, without a restart.
    #[gpui::test]
    fn layout_switch(cx: &mut TestAppContext) {
        if !running_alone("layout_switch") { return; }
        let (view, cx) = open_window(cx, "unused", "", serde_json::json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| this.switch_layout(Some("islands"), window, cx));
        cx.run_until_parked();
        let canvas = |cx: &gpui::VisualTestContext| view.read_with(cx, |this, _| this.bounds.borrow()["canopy-canvas"]);
        assert_eq!(canvas(cx).origin, gpui::Point::default(), "islands float over a canvas as big as the window");
        assert_eq!(crate::settings::load_person().unwrap().layout, "islands", "the choice is kept");

        std::fs::write(crate::settings::path(), "[app]\nlayout = \"docked\"\n").unwrap();
        view.update_in(cx, |this, window, cx| { this.watched.settings = Some(std::time::UNIX_EPOCH); this.reload_config(window, cx); });
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |this, _| this.layout_name.clone()), "docked");
        assert!(canvas(cx).left() > px(0.), "docked puts the panels beside it");
    }

    #[test]
    fn a_finished_terminal_is_not_put_back_in_its_tab() {
        let record = |state: &str| serde_json::json!({ "state": state, "labels": { "herdr.space": "sp1", "herdr.tab": "tb1" } });
        assert!(super::adoptable(&record("live"), "sp1", Some("tb1"), None));
        assert!(!super::adoptable(&record("finished"), "sp1", Some("tb1"), None));
        assert!(!super::adoptable(&record("live"), "sp2", Some("tb1"), None));
        assert!(!super::adoptable(&record("live"), "sp1", Some("tb2"), None));
    }

}
