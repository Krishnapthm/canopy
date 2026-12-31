//! The actions of `act`: parsed and checked against the canvas before the first one runs, run in
//! order, and each with its own reverse. A list that fails midway stops there; nothing retries.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{FileWrite, PaneKind, Scene, changed_lines, plan_instructions};
use crate::canvas::Hue;
use crate::commands::Type;
use crate::programs::ProgramKey;
use crate::sim::Device;
use crate::tier::{self, Confirm, Effect, Gate, Origin, Tier};

/// Settings the orchestrator never writes: they name a program Canopy runs.
const NEVER_SET: &[&str] = &["app.core", "agents.allow"];
/// Sections it never writes: `simulator` decides what agents may do to a real phone.
const NEVER_SET_SECTIONS: &[&str] = &["simulator"];
/// Sections that change what agents may do or where data goes: setting one asks the user first.
const GUARDED: &[&str] = &["orchestrator", "agents", "brain", "memory", "updates", "trace", "voice"];
/// Settings outside those sections that ask too: each weakens what keeps pages apart.
const GUARDED_KEYS: &[&str] = &["browser.keep_cookies"];
/// Whether changing `key` always asks the user (see [`GUARDED`]).
pub fn guarded(key: &str) -> bool {
    let key = crate::settings::dotted(key).unwrap_or_else(|| key.to_owned());
    GUARDED_KEYS.contains(&key.as_str()) || GUARDED.iter().any(|s| key.strip_prefix(s).is_some_and(|k| k.starts_with('.')))
}

/// Whether the orchestrator may not write `key` at all (see [`NEVER_SET`]).
pub fn never_set(key: &str) -> bool {
    let key = crate::settings::dotted(key).unwrap_or_else(|| key.to_owned());
    NEVER_SET.contains(&key.as_str()) || NEVER_SET_SECTIONS.iter().any(|s| key.strip_prefix(s).is_some_and(|k| k.starts_with('.')))
}

/// Whether `name` is one of `act`'s actions.
pub fn is_action(name: &str) -> bool { ACTIONS.iter().any(|s| s.name == name) }

/// The longest of one changed line the chat line shows.
const SHOWN_CHARS: usize = 60;

/// The longest name an action may give a pane or group.
const NAME_CHARS: usize = 64;

/// A dictated message to this many agents asks first.
pub(super) const MANY: usize = 3;

/// The most instruction files one helper is given.
const MOST_USED: usize = 3;

/// One action of the table: its name, what the model is told, and its arguments
/// (name, kind, required).
struct Spec {
    name: &'static str,
    about: &'static str,
    fields: &'static [(&'static str, Type, bool)],
}

const ACTIONS: &[Spec] = &[
    Spec { name: "open", about: "Open a pane or a space, or voice: the user's form to set up dictation. path: file. url: browser. mod: mod. phone: the user's Android phone, live, or the QR code that pairs one. For a phone, open and wire only this, no sim. device: a sim or phone name, usually left out. folder: for terminal or space (~/, absolute or relative), must exist. A new space shows one terminal; a folder's open space is shown instead.", fields: &[("kind", Type::OneOf(&KINDS), true), ("path", Type::Text, false), ("url", Type::Text, false), ("folder", Type::Text, false), ("name", Type::Text, false), ("device", Type::Text, false), ("mod", Type::Text, false)] },
    Spec { name: "go", about: "Take the user to a pane (any space) or a space (id, name or \"$n\"). One of the two.", fields: &[("pane", Type::Pane, false), ("space", Type::Text, false)] },
    Spec { name: "close", about: "Close a pane, or a space with all in it. A tab is its terminal pane.", fields: &[("pane", Type::Pane, false), ("space", Type::Text, false)] },
    Spec { name: "arrange", about: "Lay out the panes.", fields: &[("layout", Type::OneOf(&LAYOUTS), true)] },
    Spec { name: "group", about: "Put panes in a named group.", fields: &[("panes", Type::List(&Type::Pane), true), ("name", Type::Text, true)] },
    Spec { name: "wire", about: "Connect two panes. A sim wired to an agent is the one it drives.", fields: &[("from", Type::Pane, true), ("to", Type::Pane, true)] },
    Spec { name: "set", about: "Change a setting by section.name, e.g. canvas.color (#rrggbb), theme.appearance (system, light, dark), terminal.font_size. look setting <word> lists others.", fields: &[("key", Type::Text, true), ("value", Type::Any, true)] },
    Spec { name: "draw", about: "Draw under the panes, in canvas px that move with them: a look (grid, cutting mat, paper) or shapes around panes. drawing: a saved name (crosses, graph, charcoal-mat, cutting-mat, blueprint, drafting-paper, the user's own), none, default, or {color?, wires?, layers: [layer]}, back to front. Colors: #rrggbb[aa], or a theme color such as foreground, muted-foreground, which follow light and dark. Every layer takes opacity 0..1 and every: n or [x, y], which repeats it endlessly. Layers: {kind: grid, every, color, width}; {kind: dots, every, color, radius}; {kind: line, from: [x, y], to, color, width, dash: [n]}; {kind: rect, at, size: [w, h], radius, fill, stroke, width}; {kind: ellipse, at: center, radius: n or [x, y], fill, stroke, width}; {kind: path, d: SVG path data, at, scale, fill, stroke, width, dash}; {kind: text, at, text, size, color, align: start|center|end, bold}. Keep it quiet behind text: lines at opacity 0.05 to 0.4. space: only there, else everywhere. replace: true changes the drawing called name.", fields: &[("drawing", Type::TextOrObject, true), ("name", Type::Text, false), ("space", Type::Text, false), ("replace", Type::Flag, false)] },
    Spec { name: "delegate", about: "Start a helper agent in the shown space: for another project go there earlier in the list, never tell a helper to cd. brief: the work and what done looks like; omit if the user gave no task, never invent one. model: only if the user names one. use: instruction files for it.", fields: &[("agent", Type::Text, true), ("name", Type::Text, true), ("brief", Type::Text, false), ("model", Type::Text, false), ("use", Type::List(&Type::Text), false)] },
    Spec { name: "message", about: "Send a running agent a message: pane, or panes for several. Models are delegate's model, never a slash command.", fields: &[("pane", Type::Pane, false), ("panes", Type::List(&Type::Pane), false), ("text", Type::Text, true)] },
    Spec { name: "interrupt", about: "Cancel the turn a working agent is on. The agent keeps running.", fields: &[("pane", Type::Pane, true)] },
    Spec { name: "stop", about: "End an agent and close its pane. To cancel only its turn: interrupt.", fields: &[("pane", Type::Pane, true)] },
    Spec { name: "sync", about: "Sync input: the user's typing goes to all the panes (2+ terminals in the shown space), or off: true.", fields: &[("panes", Type::List(&Type::Pane), false), ("off", Type::Flag, false)] },
    Spec { name: "unwire", about: "Remove the wire between two panes.", fields: &[("from", Type::Pane, true), ("to", Type::Pane, true)] },
    Spec { name: "note", about: "Write in a note: add keeps its text, replace overwrites. look reads it.", fields: &[("pane", Type::Pane, true), ("text", Type::Text, true), ("mode", Type::OneOf(&MODES), true)] },
    Spec { name: "remember", about: "Save a fact the user asked you to remember.", fields: &[("text", Type::Text, true)] },
    Spec { name: "memory", about: "Change a remembered fact; an empty new forgets it. old: words of that fact.", fields: &[("old", Type::Text, true), ("new", Type::Name, true)] },
    Spec { name: "rules", about: "Change how you behave (\"always\", \"from now on\", \"call me X\"; facts go to remember). file: rules or an instruction's name. old: exact text to replace, else new is added. Empty new removes (no old: deletes the file). description: new files only.", fields: &[("file", Type::Text, true), ("old", Type::Text, false), ("new", Type::Name, true), ("description", Type::Text, false)] },
    Spec { name: "rename", about: "Name a terminal pane (its tab) or a space; an empty name is automatic.", fields: &[("target", Type::Text, true), ("name", Type::Name, true)] },
    Spec { name: "pane", about: "Change how a pane shows. color (with change color): a name, #rrggbb or none. shutdown: a sim's device off.", fields: &[("pane", Type::Pane, true), ("change", Type::OneOf(&CHANGES), true), ("color", Type::Text, false)] },
    Spec { name: "propose", about: "Ask the user to change keys, themes, layouts, mods or a guarded setting (others: set). They see the diff and apply or cancel. changes: {set, value}, {key, command}, {file: themes/x.json|layouts/x.json|mods/<name>/<file>, text: the whole file} or {file, delete: true}.", fields: &[("title", Type::Text, true), ("why", Type::Text, true), ("changes", Type::List(&Type::Object), true)] },
];

/// `open`'s kinds; `sim`, the last, only on a Mac with Xcode.
const KINDS: [&str; 9] = ["terminal", "file", "browser", "space", "note", "mod", "voice", "phone", "sim"];
const CHANGES: [&str; 8] = ["color", "pin", "unpin", "dock", "undock", "pop_out", "bring_back", "shutdown"];
const LAYOUTS: [&str; 4] = ["tile", "tidy", "row", "column"];
const MODES: [&str; 2] = ["add", "replace"];

/// The JSON Schema of `act`, from [`ACTIONS`]. `sims`: whether this computer has simulators.
/// The actions repeat no `type` or `additionalProperties`: [`parse`] refuses extras itself.
pub(super) fn schema(sims: bool) -> Value {
    let items: Vec<Value> = ACTIONS.iter().map(|spec| {
        let mut props = Map::new();
        props.insert("do".into(), json!({"const": spec.name}));
        for (name, field, _) in spec.fields {
            if *name == "device" && !sims { continue; }
            props.insert((*name).into(), match field {
                Type::Pane | Type::Text | Type::Name => json!({"type": "string"}),
                Type::List(Type::Object) => json!({"type": "array", "items": {"type": "object"}}),
                Type::List(_) => json!({"type": "array", "items": {"type": "string"}}),
                // Without simulators, their kind and change are not offered.
                Type::OneOf(words) => json!({"enum": words.iter().filter(|w| sims || !matches!(**w, "sim" | "shutdown")).collect::<Vec<_>>()}),
                Type::Flag => json!({"type": "boolean"}),
                Type::Any => json!({}),
                Type::TextOrObject => json!({"type": ["string", "object"]}),
                Type::Terminal | Type::Space | Type::Id | Type::Path | Type::Url | Type::Whole | Type::Number | Type::Point | Type::Object | Type::TextOrWhole => unreachable!("no action has such a field"),
            });
        }
        let required: Vec<&str> = std::iter::once("do").chain(spec.fields.iter().filter(|f| f.2).map(|f| f.0)).collect();
        json!({"description": spec.about, "required": required, "properties": props})
    }).collect();
    json!({"type": "object", "additionalProperties": false, "required": ["actions"], "properties": {
        "actions": {"type": "array", "minItems": 1, "items": {"type": "object", "anyOf": items}},
        "then": {"enum": ["end", "continue"]}}})
}

/// A pane an action names: one on the canvas, or the one an earlier action of the list made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ref {
    Pane(PaneId),
    /// `$n`: the pane of the n-th action, counted from 0 here.
    Made(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneId(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    /// In this folder; `None`: the space's own.
    Terminal(Option<PathBuf>),
    File(String),
    Browser(String),
    Note,
    /// An installed pane mod, without `mod:`.
    Mod(String),
    /// A simulator by name or udid; `None`: the one [`pick_sim`] picks.
    Sim(Option<String>),
    /// An Android phone by name or id; `None`: the one connected, else a pane showing the code
    /// that pairs one ([`pick_phone`]).
    Phone(Option<String>),
}

/// What `rename` names. A `$n` may turn out to be a space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    Pane(Ref),
    Space(SpaceId),
}

/// One change to how a pane shows, and the reverse of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// `None`: the space's colour.
    Color(Option<Hue>),
    Pin(bool),
    Dock(bool),
    Pop(bool),
    /// Turns off a simulator pane's device.
    Shutdown,
}

/// The device `asked` names in `devices` (booted first), by udid or name. None asked: the booted
/// one, else the one used last, else the first. "iPhone" or "iPad" alone asks for any of that kind.
pub fn pick_sim<'a>(devices: &'a [Device], asked: Option<&str>) -> Result<&'a Device, String> {
    // `max_by_key` takes the last of equals: reversed, so none used means the first.
    let usual = |kind: &str| {
        let of_kind = || devices.iter().filter(|d| d.name.starts_with(kind));
        of_kind().find(|d| d.booted).or_else(|| of_kind().rev().max_by_key(|d| &d.last_used))
    };
    let found = match asked.map(str::trim) {
        None | Some("booted") => usual(""),
        Some(word) if word.eq_ignore_ascii_case("iphone") => usual("iPhone"),
        Some(word) if word.eq_ignore_ascii_case("ipad") => usual("iPad"),
        Some(word) => devices.iter().find(|d| d.udid == word).or_else(|| devices.iter().find(|d| d.name.eq_ignore_ascii_case(word))),
    };
    found.ok_or_else(|| {
        let names = devices.iter().take(12).map(|d| format!("{} ({})", d.name, d.runtime)).collect::<Vec<_>>().join(", ");
        match asked {
            Some(word) if !devices.is_empty() => format!("no simulator \"{word}\". Simulators: {names}"),
            Some(_) | None => "there are no simulators: add one in Xcode".into(),
        }
    })
}

/// A connected Android phone Canopy may show now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadyPhone { pub id: String, pub name: String }

/// The phone `asked` names, else the only one. `Ok(None)`: none is connected, so one is to be paired.
fn pick_phone<'a>(phones: &'a [ReadyPhone], asked: Option<&str>) -> Result<Option<&'a ReadyPhone>, String> {
    let names = || phones.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
    match (phones, asked.map(str::trim).filter(|w| !w.is_empty())) {
        ([], _) => Ok(None),
        ([phone], None) => Ok(Some(phone)),
        (_, None) => Err(format!("several phones are connected: name one in device: {}", names())),
        // Never another phone than the one asked for.
        (_, Some(word)) => phones.iter().find(|p| p.id == word || p.name.to_lowercase().contains(&word.to_lowercase())).map(Some)
            .ok_or_else(|| format!("no phone \"{word}\" is connected. Connected: {}", names())),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceId(pub String);

/// A space an action names: one there is, or the one the n-th action of the list opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpaceRef {
    Space(SpaceId),
    Made(usize),
}

/// What `go` shows the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoTo {
    Space(SpaceRef),
    /// Its space is shown first.
    Pane(Ref),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteMode {
    Add,
    Replace,
}

/// A note pane's text, and whether it holds words the user wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub by_user: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Tile,
    Tidy,
    Row,
    Column,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open { what: Open, name: Option<String> },
    /// `open` kind space: an existing folder.
    OpenSpace { folder: PathBuf, name: Option<String> },
    /// The voice setup form. Only the user fills it in, so no key passes through a model.
    VoiceSetup,
    /// `app.propose`'s arguments: the user applies or cancels it on a card of its own.
    Propose(Value),
    Go { to: GoTo },
    Close { pane: Ref },
    CloseSpace { space: SpaceId },
    Rename { what: Named, name: String },
    Pane { pane: Ref, change: Change },
    Arrange { layout: Layout },
    Group { panes: Vec<Ref>, name: String },
    Wire { from: Ref, to: Ref },
    Set { key: String, value: Value },
    /// `drawing`: a new one, or a saved one's name. `space`: only there.
    Draw { drawing: Value, name: Option<String>, space: Option<SpaceId>, replace: bool },
    /// No `brief`: the agent starts with no first message, unless `uses` gives it one.
    Delegate { agent: ProgramKey, name: String, brief: Option<String>, model: Option<String>, uses: Vec<String> },
    /// One or more agents, each named once, in the order they get it.
    Message { panes: Vec<Ref>, text: String },
    Interrupt { pane: Ref },
    Stop { pane: Ref },
    /// Sync input across these panes; `None` turns it off.
    Sync { panes: Option<Vec<Ref>> },
    Unwire { from: Ref, to: Ref },
    Note { pane: Ref, text: String, mode: NoteMode },
    Remember { text: String },
    /// An empty `new` forgets.
    Memory { old: String, new: String },
    /// See [`plan_instructions`].
    Rules { file: String, old: Option<String>, new: String, description: Option<String> },
}

/// A change to what is remembered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemoryEdit {
    Remember(String),
    Revise { old: String, new: String },
}

/// The whole call: its actions, and whether the model asked to go on after them.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub actions: Vec<Action>,
    pub go_on: bool,
}

/// The arguments of one action, already known to be the table's.
struct Args<'a> {
    at: usize,
    map: &'a Map<String, Value>,
}

impl Args<'_> {
    fn text(&self, key: &str) -> Option<String> { self.map.get(key).and_then(Value::as_str).map(str::to_owned) }

    fn pane_ref(&self, value: &str) -> Result<Ref, String> {
        let Some(n) = value.strip_prefix('$') else { return Ok(Ref::Pane(PaneId(value.to_owned()))) };
        match n.parse::<usize>() {
            Ok(n) if n >= 1 && n <= self.at => Ok(Ref::Made(n - 1)),
            _ => Err(format!("\"{value}\" must name an earlier action of this list")),
        }
    }

    fn pane(&self, key: &str) -> Result<Ref, String> { self.pane_ref(&self.text(key).unwrap_or_default()) }

    fn panes(&self, key: &str) -> Result<Vec<Ref>, String> {
        self.map.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(|p| self.pane_ref(p)).collect()
    }
}

/// Plain one-line text for a name.
fn name(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > NAME_CHARS || value.chars().any(char::is_control) || value.starts_with('-') {
        return Err(format!("a name is 1 to {NAME_CHARS} characters on one line and does not start with -"));
    }
    Ok(value.to_owned())
}

/// Text kept or shown: not empty, and no control characters but newlines and tabs.
fn plain(value: &str, what: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() { return Err(format!("{what} is empty")); }
    if value.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) { return Err(format!("{what} holds control characters")); }
    Ok(value.to_owned())
}

/// Text that is typed into a terminal or passed to a program: [`plain`], and never read as a flag.
fn body(value: &str, what: &str) -> Result<String, String> {
    let value = plain(value, what)?;
    if value.starts_with('-') { return Err(format!("{what} may not start with -")); }
    Ok(value)
}

/// An existing folder from what the model wrote: `~`, absolute, or relative to `here` (the
/// shown space's folder) and then `home`. Nothing is created.
fn folder(text: &str, here: Option<&Path>, home: &Path) -> Result<PathBuf, String> {
    let text = text.trim();
    let path = Path::new(text);
    let mut tries: Vec<PathBuf> = match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => vec![home.join(rest.trim_start_matches('/'))],
        _ if path.is_absolute() => vec![path.to_owned()],
        _ => here.into_iter().chain([home]).map(|base| base.join(path)).collect(),
    };
    tries.dedup();
    if let Some(found) = tries.iter().filter(|p| p.is_dir()).find_map(|p| p.canonicalize().ok()) { return Ok(found); }
    let tried = tries.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
    Err(format!("no folder \"{text}\" (tried {tried}). Canopy creates no folders: ask the user which they mean"))
}

/// The space `text` names, by id or name, or the `$n` of an earlier action.
fn space_ref(at: usize, text: &str, scene: &Scene) -> Result<SpaceRef, String> {
    if text.starts_with('$') {
        return match (Args { at, map: &Map::new() }).pane_ref(text)? { Ref::Made(n) => Ok(SpaceRef::Made(n)), Ref::Pane(_) => Err("not a space".into()) };
    }
    let named: Vec<&super::SpaceRow> = match scene.spaces.iter().find(|s| s.id == text) {
        Some(found) => vec![found],
        None => scene.spaces.iter().filter(|s| s.name.eq_ignore_ascii_case(text.trim())).collect(),
    };
    match named.as_slice() {
        [one] => Ok(SpaceRef::Space(SpaceId(one.id.clone()))),
        [] => Err(format!("no space \"{text}\". Spaces: {}", scene.spaces.iter().take(super::scene::SPACES).map(super::SpaceRow::line).collect::<Vec<_>>().join(", "))),
        many => Err(format!("several spaces are called \"{text}\": use the id, {}", many.iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(" or "))),
    }
}

/// Reads one action. `at` is its place in the list; `here` is the folder of the space shown when
/// it runs.
fn parse_one(at: usize, value: &Value, scene: &Scene, here: Option<&Path>) -> Result<Action, String> {
    let map = value.as_object().ok_or("an action is an object with \"do\"")?;
    let verb = map.get("do").and_then(Value::as_str).unwrap_or_default();
    let names = || ACTIONS.iter().map(|s| s.name).collect::<Vec<_>>().join(", ");
    let spec = ACTIONS.iter().find(|s| s.name == verb).ok_or_else(|| format!("unknown action \"{verb}\". Actions: {}", names()))?;
    if let Some(extra) = map.keys().find(|k| *k != "do" && !spec.fields.iter().any(|f| f.0 == k.as_str())) {
        return Err(format!("{verb} takes no \"{extra}\""));
    }
    for (key, field, required) in spec.fields {
        let Some(value) = map.get(*key).filter(|v| !v.is_null()) else {
            if *required { return Err(format!("{verb} needs {key}")); }
            continue;
        };
        // Stricter than a command's arguments: a model's blank text or empty pane list is refused,
        // and `value` takes no object.
        let good = match field {
            Type::Pane | Type::Text => value.as_str().is_some_and(|s| !s.trim().is_empty()),
            Type::List(Type::Pane) => field.accepts(value) && value.as_array().is_some_and(|a| !a.is_empty()),
            Type::Any => !value.is_object(),
            Type::Name | Type::Terminal | Type::Space | Type::Id | Type::Path | Type::Url | Type::Whole | Type::Number | Type::Flag | Type::List(_) | Type::Point | Type::OneOf(_) | Type::Object | Type::TextOrWhole | Type::TextOrObject => field.accepts(value),
        };
        if !good {
            let hint = match field {
                Type::List(Type::Pane) => "a list of pane ids".into(),
                Type::List(Type::Object) => "a list of changes".into(),
                Type::List(_) => "a list of names".into(),
                Type::OneOf(words) => words.join(", "),
                Type::Flag => "true or false".into(),
                Type::Any => "a value".into(),
                Type::TextOrObject => "text or an object".into(),
                Type::Pane | Type::Text | Type::Name | Type::Terminal | Type::Space | Type::Id | Type::Path | Type::Url | Type::Whole | Type::Number | Type::Point | Type::Object | Type::TextOrWhole => "text".into(),
            };
            return Err(format!("{verb}: {key} must be {hint}"));
        }
    }
    let a = Args { at, map };
    Ok(match verb {
        "propose" => {
            let mut args = a.map.clone();
            args.remove("do");
            Action::Propose(args.into())
        }
        "go" => Action::Go { to: match (a.text("pane"), a.text("space")) {
            (Some(_), None) => GoTo::Pane(a.pane("pane")?),
            (None, Some(space)) => GoTo::Space(space_ref(at, &space, scene)?),
            _ => return Err("go takes pane or space, one of them".into()),
        } },
        "open" => {
            let kind = a.text("kind").unwrap_or_default();
            let only = |key: &str, want: &[&str]| if a.map.contains_key(key) && !want.contains(&kind.as_str()) { Err(format!("open {kind} takes no {key}")) } else { Ok(()) };
            only("path", &["file"])?;
            only("url", &["browser"])?;
            only("folder", &["terminal", "space"])?;
            only("device", &["sim", "phone"])?;
            only("mod", &["mod"])?;
            let title = a.text("name").map(|n| name(&n)).transpose()?;
            let dir = a.text("folder").map(|f| folder(&f, here, &crate::mods::home())).transpose()?;
            let what = match kind.as_str() {
                "voice" if title.is_some() => return Err("open voice takes no name".into()),
                "voice" => return Ok(Action::VoiceSetup),
                "space" => return Ok(Action::OpenSpace { folder: dir.ok_or("open space needs folder")?, name: title }),
                "file" => Open::File(a.text("path").ok_or("open file needs path")?),
                "browser" => Open::Browser(a.text("url").unwrap_or_default()),
                "note" => Open::Note,
                "mod" => Open::Mod(a.text("mod").map(|m| m.trim_start_matches("mod:").to_owned()).ok_or("open mod needs mod")?),
                "sim" => Open::Sim(a.text("device")),
                "phone" => Open::Phone(a.text("device")),
                _ => Open::Terminal(dir),
            };
            Action::Open { what, name: title }
        }
        "close" => match (a.text("pane"), a.text("space")) {
            (Some(_), None) => Action::Close { pane: a.pane("pane")? },
            (None, Some(space)) => match space_ref(at, &space, scene)? {
                SpaceRef::Space(space) => Action::CloseSpace { space },
                SpaceRef::Made(_) => return Err("close takes a space that is open now".into()),
            },
            _ => return Err("close takes pane or space, one of them".into()),
        },
        "rename" => {
            let target = a.text("target").unwrap_or_default();
            let what = if target.starts_with('$') || scene.row(&target).is_some() {
                Named::Pane(a.pane_ref(&target)?)
            } else {
                match space_ref(at, &target, scene).map_err(|e| format!("no pane or space \"{target}\". {e}"))? {
                    SpaceRef::Space(id) => Named::Space(id),
                    SpaceRef::Made(n) => Named::Pane(Ref::Made(n)),
                }
            };
            let new = a.text("name").unwrap_or_default();
            Action::Rename { what, name: if new.trim().is_empty() { String::new() } else { name(&new)? } }
        }
        "pane" => {
            let change = a.text("change").unwrap_or_default();
            let color = a.text("color");
            if color.is_some() != (change == "color") { return Err("color goes with change color, and only with it".into()); }
            let change = match change.as_str() {
                "color" => Change::Color(match color.as_deref().map(str::trim) {
                    Some("none") => None,
                    color => Some(color.and_then(Hue::parse).ok_or_else(|| format!("color is none, #rrggbb or one of {}", Hue::ALL.map(Hue::name).join(", ")))?),
                }),
                "pin" => Change::Pin(true),
                "unpin" => Change::Pin(false),
                "dock" => Change::Dock(true),
                "undock" => Change::Dock(false),
                "pop_out" => Change::Pop(true),
                "bring_back" => Change::Pop(false),
                _ => Change::Shutdown,
            };
            Action::Pane { pane: a.pane("pane")?, change }
        }
        "arrange" => Action::Arrange { layout: match a.text("layout").as_deref() { Some("tidy") => Layout::Tidy, Some("row") => Layout::Row, Some("column") => Layout::Column, _ => Layout::Tile } },
        "group" => Action::Group {
            panes: a.panes("panes")?,
            name: name(&a.text("name").unwrap_or_default())?,
        },
        "wire" => Action::Wire { from: a.pane("from")?, to: a.pane("to")? },
        "set" => {
            let key = a.text("key").unwrap_or_default();
            // One spelling from here on: the guarded and refused settings go by it.
            Action::Set { key: crate::settings::dotted(&key).unwrap_or(key), value: a.map["value"].clone() }
        }
        "draw" => Action::Draw {
            drawing: a.map["drawing"].clone(), name: a.text("name"), replace: a.map.get("replace") == Some(&json!(true)),
            space: match a.text("space").map(|s| space_ref(at, &s, scene)).transpose()? {
                Some(SpaceRef::Space(id)) => Some(id),
                Some(SpaceRef::Made(_)) => return Err("draw takes a space that is open now".into()),
                None => None,
            },
        },
        "delegate" => Action::Delegate {
            agent: ProgramKey(a.text("agent").unwrap_or_default()), name: name(&a.text("name").unwrap_or_default())?, brief: a.text("brief").map(|b| body(&b, "brief")).transpose()?,
            model: a.text("model").map(|m| m.trim().to_owned()),
            uses: a.map.get("use").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
        },
        "message" => {
            let named = match (a.map.contains_key("pane"), a.map.contains_key("panes")) {
                (true, false) => vec![a.pane("pane")?],
                (false, true) => a.panes("panes")?,
                _ => return Err("message takes pane or panes, one of them".into()),
            };
            let mut panes: Vec<Ref> = vec![];
            for pane in named { if !panes.contains(&pane) { panes.push(pane); } }
            Action::Message { panes, text: body(&a.text("text").unwrap_or_default(), "text")? }
        }
        "interrupt" => Action::Interrupt { pane: a.pane("pane")? },
        "sync" => {
            let off = a.map.get("off").and_then(Value::as_bool) == Some(true);
            let panes = match (a.map.contains_key("panes"), off) {
                (true, false) => {
                    let mut panes: Vec<Ref> = vec![];
                    for pane in a.panes("panes")? { if !panes.contains(&pane) { panes.push(pane); } }
                    Some(panes)
                }
                (false, true) => None,
                _ => return Err("sync takes panes or off: true, one of them".into()),
            };
            Action::Sync { panes }
        }
        "unwire" => Action::Unwire { from: a.pane("from")?, to: a.pane("to")? },
        "note" => Action::Note {
            pane: a.pane("pane")?, text: plain(&a.text("text").unwrap_or_default(), "text")?,
            mode: if a.text("mode").as_deref() == Some("replace") { NoteMode::Replace } else { NoteMode::Add },
        },
        "stop" => Action::Stop { pane: a.pane("pane")? },
        "remember" => Action::Remember { text: body(&a.text("text").unwrap_or_default(), "text")? },
        "memory" => Action::Memory { old: body(&a.text("old").unwrap_or_default(), "old")?, new: a.text("new").unwrap_or_default().trim().to_owned() },
        "rules" => Action::Rules { file: a.text("file").unwrap_or_default(), old: a.text("old"), new: a.text("new").unwrap_or_default(), description: a.text("description") },
        other => return Err(format!("unknown action \"{other}\"")),
    })
}

/// Reads the whole call and checks it against the canvas, before anything runs. Err: what the
/// model is told; nothing has changed.
pub fn parse(args: &Value, scene: &Scene) -> Result<Call, String> {
    let list = args["actions"].as_array().filter(|a| !a.is_empty())
        .ok_or("act needs at least one action. To answer the user, just write your reply; to ask them something, use your question tool (ask or AskUserQuestion)")?;
    // The folder a relative path starts from follows the list from space to space.
    let of = |id: &str| scene.spaces.iter().find(|s| s.id == id).map(|s| PathBuf::from(&s.folder)).filter(|f| !f.as_os_str().is_empty());
    let mut here = scene.spaces.iter().find(|s| s.shown).and_then(|s| of(&s.id));
    let mut actions: Vec<Action> = vec![];
    for (i, value) in list.iter().enumerate() {
        let action = parse_one(i, value, scene, here.as_deref()).map_err(|e| format!("action {}: {e}", i + 1))?;
        match &action {
            Action::OpenSpace { folder, .. } => here = Some(folder.clone()),
            Action::Go { to: GoTo::Space(SpaceRef::Space(id)) } => here = of(&id.0),
            Action::Go { to: GoTo::Space(SpaceRef::Made(n)) } => if let Some(Action::OpenSpace { folder, .. }) = actions.get(*n) { here = Some(folder.clone()) },
            Action::Go { to: GoTo::Pane(Ref::Pane(PaneId(id))) } => if let Some(space) = scene.row(id).and_then(|r| r.space.as_deref()) { here = of(space) },
            _ => {}
        }
        actions.push(action);
    }
    check(&actions, scene)?;
    Ok(Call { actions, go_on: args["then"] == "continue" })
}

/// The checks that need the canvas. Panes an earlier action closes are gone for the later ones.
pub fn check(actions: &[Action], scene: &Scene) -> Result<(), String> {
    let mut gone: Vec<&str> = vec![];
    let mut closed: Vec<&str> = vec![];
    let mut helpers = scene.helpers;
    let mut synced = false;
    for (i, action) in actions.iter().enumerate() {
        let fail = |e: String| format!("action {}: {e}", i + 1);
        // Sync input lasts only while its panes are the selection.
        if synced && action.reselects() { return Err(fail("it would end sync input: put sync after it".into())); }
        // A `$n` must name an action that makes a pane; an id must be on the canvas.
        let there = |r: &Ref| -> Result<(), String> {
            match r {
                Ref::Made(n) => match actions.get(*n) {
                    Some(Action::Open { .. } | Action::Delegate { .. }) => Ok(()),
                    _ => Err(format!("${} made no pane", n + 1)),
                },
                Ref::Pane(PaneId(id)) => {
                    if gone.contains(&id.as_str()) {
                        return Err(format!("an earlier action already closes \"{id}\" (stop closes the pane too, and so does closing its space): leave this one out"));
                    }
                    if scene.row(id).is_none() {
                        return Err(format!("no pane \"{id}\". Panes: {}", scene.rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>().join(", ")));
                    }
                    Ok(())
                }
            }
        };
        // Only an agent already on the canvas can be typed into or ended: a shell would run the text.
        let agent = |r: &Ref, verb: &str, not_blocked: bool| -> Result<(), String> {
            there(r).map_err(&fail)?;
            match scene.of(r).map(|row| (&row.kind, row.status.as_deref())) {
                Some((PaneKind::Agent(_), Some("blocked"))) if not_blocked => Err(fail("that agent is waiting on a prompt: only the user can answer it".into())),
                Some((PaneKind::Agent(_), _)) => Ok(()),
                Some(_) => Err(fail(format!("{verb} needs an agent pane"))),
                None => Err(fail(format!("{verb} needs an agent that is already running; put it in the brief"))),
            }
        };
        // A folder was there when the list was read; a card may have waited since.
        let folder = |f: &Path| if f.is_dir() { Ok(()) } else { Err(fail(format!("no folder {}", f.display()))) };
        match action {
            Action::Open { what, .. } => match what {
                Open::Browser(url) if !(url.is_empty() || ["http://", "https://", "localhost", "/"].iter().any(|p| url.starts_with(p))) => {
                    return Err(fail("url is an http(s) address".into()));
                }
                Open::Terminal(Some(dir)) => folder(dir)?,
                Open::Sim(_) if !scene.simulators => return Err(fail("simulators need a Mac with Xcode".into())),
                Open::Mod(name) if !scene.mods.contains(name) => return Err(fail(format!("no pane mod \"{name}\". Installed: {}", scene.mods.join(", ")))),
                Open::Terminal(None) | Open::File(_) | Open::Browser(_) | Open::Note | Open::Mod(_) | Open::Sim(_) | Open::Phone(_) => {}
            },
            Action::CloseSpace { space } => {
                let Some(found) = scene.spaces.iter().find(|s| s.id == space.0) else { return Err(fail(format!("no space \"{}\"", space.0))) };
                if let Some(why) = &found.blocked { return Err(fail(format!("{} stays open: {why}", found.name))); }
                if closed.contains(&space.0.as_str()) { return Err(fail(format!("an earlier action already closes {}: leave this one out", found.name))); }
                closed.push(&space.0);
                gone.extend(scene.rows.iter().filter(|r| r.space.as_deref() == Some(space.0.as_str())).map(|r| r.id.as_str()));
            }
            Action::Rename { what: Named::Space(space), .. } => {
                if closed.contains(&space.0.as_str()) || !scene.spaces.iter().any(|s| s.id == space.0) { return Err(fail(format!("no space \"{}\"", space.0))); }
            }
            Action::Rename { what: Named::Pane(pane), .. } => match pane {
                Ref::Made(n) if matches!(actions.get(*n), Some(Action::OpenSpace { .. } | Action::Delegate { .. } | Action::Open { what: Open::Terminal(_), .. })) => {}
                Ref::Made(n) => return Err(fail(format!("${} made no terminal or space", n + 1))),
                Ref::Pane(_) => {
                    there(pane).map_err(&fail)?;
                    if !scene.of(pane).is_some_and(|r| matches!(r.kind, PaneKind::Terminal | PaneKind::Agent(_))) { return Err(fail("only terminal panes and spaces have names".into())); }
                }
            },
            Action::Pane { pane, change } => {
                there(pane).map_err(&fail)?;
                if *change == Change::Shutdown {
                    let sim = match pane {
                        Ref::Made(n) => matches!(actions.get(*n), Some(Action::Open { what: Open::Sim(_), .. })),
                        Ref::Pane(_) => scene.of(pane).is_some_and(|r| matches!(&r.kind, PaneKind::Other(kind) if kind == "sim")),
                    };
                    if !sim { return Err(fail("shutdown needs a simulator pane".into())); }
                }
            }
            Action::Close { pane } => {
                there(pane).map_err(fail)?;
                if scene.of(pane).is_some_and(|r| r.kind == PaneKind::Note) { return Err(fail("that pane holds text the user wrote: only they can close it".into())); }
                if let Ref::Pane(PaneId(id)) = pane { gone.push(id); }
            }
            Action::Arrange { .. } => {}
            Action::OpenSpace { folder: dir, .. } => folder(dir)?,
            Action::Go { to: GoTo::Pane(pane) } => there(pane).map_err(&fail)?,
            Action::Go { to: GoTo::Space(space) } => match space {
                SpaceRef::Made(n) if !matches!(actions.get(*n), Some(Action::OpenSpace { .. })) => return Err(fail(format!("${} opened no space", n + 1))),
                SpaceRef::Space(id) if closed.contains(&id.0.as_str()) || !scene.spaces.iter().any(|s| s.id == id.0) => return Err(fail(format!("no space \"{}\"", id.0))),
                SpaceRef::Made(_) | SpaceRef::Space(_) => {}
            },
            Action::Group { panes, .. } => for p in panes { there(p).map_err(&fail)?; },
            Action::Wire { from, to } => {
                there(from).map_err(&fail)?;
                there(to).map_err(&fail)?;
                if from == to { return Err(fail("a pane cannot be wired to itself".into())); }
            }
            Action::Set { key, value } => {
                if never_set(key) { return Err(fail(format!("only the user can change {key}"))); }
                crate::settings::check_setting(key, value).map_err(fail)?;
            }
            Action::Draw { drawing, .. } => match drawing {
                Value::Object(_) => { crate::drawing::from_value(drawing.clone()).map_err(|problems| fail(problems.join("; ")))?; }
                Value::String(_) => {}
                _ => return Err(fail("drawing is a drawing or a saved one's name".into())),
            },
            Action::Delegate { agent, uses, model, .. } => {
                if uses.len() > MOST_USED { return Err(fail(format!("use takes {MOST_USED} instruction files at most"))); }
                if let Some(name) = uses.iter().find(|n| !scene.instructions.contains(n)) {
                    return Err(fail(format!("no instruction file \"{name}\". There are: {}", scene.instructions.join(", "))));
                }
                if !scene.agents.iter().any(|a| *a == agent.0) {
                    return Err(fail(format!("agent \"{}\" is not installed. Installed: {}", agent.0, scene.agents.join(", "))));
                }
                if let Some(model) = model { crate::programs::model_args(agent, model).map_err(fail)?; }
                helpers += 1;
                if helpers > scene.max_helpers {
                    return Err(fail(format!("{} helpers are the most that run at once (orchestrator.max_helpers). Tell the user: ending one or raising the limit is their call", scene.max_helpers)));
                }
            }
            // Of several, a blocked one is reported when its turn comes and the rest still get it.
            Action::Message { panes, .. } => for pane in panes { agent(pane, "message", panes.len() == 1)?; },
            Action::Interrupt { pane } => {
                agent(pane, "interrupt", true)?;
                if scene.of(pane).is_some_and(|row| row.status.as_deref() != Some("working")) { return Err(fail("that agent is not working: there is no turn to interrupt".into())); }
            }
            Action::Sync { panes: None } | Action::VoiceSetup | Action::Propose(_) => {}
            Action::Sync { panes: Some(panes) } => {
                if panes.len() < 2 { return Err(fail("sync needs 2 or more different panes".into())); }
                for pane in panes {
                    let terminal = match pane {
                        Ref::Made(n) => matches!(actions.get(*n), Some(Action::Delegate { .. } | Action::Open { what: Open::Terminal(_), .. })),
                        Ref::Pane(_) => { there(pane).map_err(&fail)?; scene.of(pane).is_some_and(|r| matches!(r.kind, PaneKind::Terminal | PaneKind::Agent(_))) }
                    };
                    if !terminal { return Err(fail("sync takes terminals and agents only".into())); }
                }
                synced = true;
            }
            Action::Unwire { from, to } => {
                there(from).map_err(&fail)?;
                there(to).map_err(&fail)?;
            }
            Action::Note { pane, .. } => {
                let note = match pane {
                    Ref::Made(n) => matches!(actions.get(*n), Some(Action::Open { what: Open::Note, .. })),
                    Ref::Pane(_) => {
                        there(pane).map_err(&fail)?;
                        scene.of(pane).is_some_and(|r| r.kind == PaneKind::Note || matches!(&r.kind, PaneKind::Other(kind) if kind == "mod:note"))
                    }
                };
                if !note { return Err(fail("note needs a note pane".into())); }
            }
            Action::Stop { pane } => {
                agent(pane, "stop", false)?;
                if let Ref::Pane(PaneId(id)) = pane { gone.push(id); }
            }
            Action::Remember { .. } | Action::Memory { .. } | Action::Rules { .. } => {}
        }
    }
    Ok(())
}

impl Action {
    /// Whether it may change which panes are selected, which ends sync input.
    fn reselects(&self) -> bool {
        match self {
            Action::Open { .. } | Action::OpenSpace { .. } | Action::VoiceSetup | Action::Go { .. } | Action::Close { .. } | Action::CloseSpace { .. } | Action::Pane { .. } | Action::Arrange { .. } | Action::Delegate { .. } | Action::Stop { .. } => true,
            Action::Rename { .. } | Action::Group { .. } | Action::Wire { .. } | Action::Unwire { .. } | Action::Set { .. } | Action::Draw { .. } | Action::Message { .. } | Action::Interrupt { .. } | Action::Sync { .. } | Action::Note { .. } | Action::Remember { .. } | Action::Memory { .. } | Action::Rules { .. } | Action::Propose(_) => false,
        }
    }

    /// Whether it overwrites words the user wrote in a note.
    fn replaces_words(&self, scene: &Scene) -> bool {
        matches!(self, Action::Note { pane: Ref::Pane(PaneId(id)), mode: NoteMode::Replace, .. } if scene.user_notes.contains(id))
    }

    /// What it does to the world, for the confirm policy.
    pub fn effect(&self, scene: &Scene) -> Effect {
        match self {
            Action::Stop { .. } | Action::CloseSpace { .. } => Effect::Destroys,
            // A device somebody else booted, or that a helper holds: they may be using it.
            Action::Pane { pane, change: Change::Shutdown } => match pane {
                Ref::Pane(PaneId(id)) if scene.own_sims.contains(id) => Effect::Changes,
                Ref::Pane(_) | Ref::Made(_) => Effect::Destroys,
            },
            // A terminal's programs end with it, and much of what other panes hold is gone too.
            Action::Close { pane } => match pane {
                Ref::Pane(PaneId(id)) if scene.reopens.contains(id) => Effect::Changes,
                Ref::Pane(_) | Ref::Made(_) => Effect::Destroys,
            },
            Action::Set { .. } if self.guarded() => Effect::Destroys,
            Action::Note { .. } if self.replaces_words(scene) => Effect::Destroys,
            Action::Interrupt { .. } | Action::Sync { .. } | Action::Unwire { .. } | Action::Note { .. } => Effect::Changes,
            Action::Open { .. } | Action::OpenSpace { .. } | Action::VoiceSetup | Action::Go { .. } | Action::Rename { .. } | Action::Pane { .. } | Action::Arrange { .. } | Action::Group { .. } | Action::Wire { .. } | Action::Set { .. } | Action::Draw { .. }
                | Action::Delegate { .. } | Action::Message { .. } | Action::Remember { .. } | Action::Memory { .. } | Action::Rules { .. } | Action::Propose(_) => Effect::Changes,
        }
    }

    /// The action's name, as the model and `orchestrator.allow` spell it.
    pub fn verb(&self) -> &'static str {
        match self {
            Action::Open { .. } | Action::OpenSpace { .. } | Action::VoiceSetup => "open", Action::Go { .. } => "go", Action::Close { .. } | Action::CloseSpace { .. } => "close", Action::Rename { .. } => "rename", Action::Pane { .. } => "pane", Action::Arrange { .. } => "arrange", Action::Group { .. } => "group",
            Action::Wire { .. } => "wire", Action::Set { .. } => "set", Action::Draw { .. } => "draw", Action::Delegate { .. } => "delegate", Action::Message { .. } => "message",
            Action::Stop { .. } => "stop", Action::Interrupt { .. } => "interrupt", Action::Sync { .. } => "sync", Action::Unwire { .. } => "unwire", Action::Note { .. } => "note", Action::Remember { .. } => "remember", Action::Memory { .. } => "memory", Action::Rules { .. } => "rules", Action::Propose(_) => "propose",
        }
    }

    /// Text an agent would read as a command and not a message: `/` its own commands, `!` a shell
    /// line. Its first message or one typed to it.
    pub fn slash(&self) -> bool {
        let text = match self { Action::Message { text, .. } => Some(text), Action::Delegate { brief, .. } => brief.as_ref(), _ => None };
        text.is_some_and(|t| t.trim_start_matches(|c: char| c.is_whitespace() || c.is_control()).starts_with(['/', '!']))
    }

    /// What "Always allow" would name for it.
    pub fn kind(&self) -> String {
        if self.slash() { return "agent.slash".into(); }
        // Names of their own, so an allowance for "close" or "pane" covers neither.
        match self {
            Action::CloseSpace { .. } => return "space.close".into(),
            Action::Pane { change: Change::Shutdown, .. } => return "canvas.sim_shutdown".into(),
            _ => {}
        }
        tier::kind(self.verb(), match self { Action::Set { key, .. } => Some(key), _ => None })
    }

    /// What no allowance and no `confirm = never` covers: a change to a guarded setting, and
    /// anything written to the rules, instruction files or memory. Those are the user's to ask
    /// for, and nothing here can tell whether the model took the words from their message or
    /// from a pane.
    pub fn guarded(&self) -> bool {
        match self {
            Action::Set { key, .. } => guarded(key),
            Action::Remember { .. } | Action::Memory { .. } | Action::Rules { .. } => true,
            Action::Open { .. } | Action::OpenSpace { .. } | Action::VoiceSetup | Action::Go { .. } | Action::Close { .. } | Action::CloseSpace { .. } | Action::Rename { .. } | Action::Pane { .. }
                | Action::Arrange { .. } | Action::Group { .. } | Action::Wire { .. } | Action::Draw { .. } | Action::Delegate { .. } | Action::Message { .. } | Action::Stop { .. }
                | Action::Interrupt { .. } | Action::Sync { .. } | Action::Unwire { .. } | Action::Note { .. } | Action::Propose(_) => false,
        }
    }

    /// What always asks because of who started the turn, whatever the user allowed before:
    /// a dictated word can be misheard, and an agent's words are not the user's.
    fn origin_asks(&self, scene: &Scene, origin: Origin) -> bool {
        let destroys = self.effect(scene) == Effect::Destroys || self.slash();
        match origin {
            Origin::Typed => false,
            Origin::Spoken => destroys || self.recipients() >= MANY,
            // No tool runs in a relayed question's turn.
            Origin::Relay => true,
            Origin::Report => destroys || !matches!(self, Action::Message { .. } | Action::Wire { .. }),
        }
    }

    /// How many agents a message goes to.
    pub(super) fn recipients(&self) -> usize { if let Action::Message { panes, .. } = self { panes.len() } else { 0 } }

    /// Whether "Always allow" can stop the question: never for anything `guarded`, a space, the
    /// user's words in a note, a slash command or what the turn's origin asks about.
    pub fn allowable(&self, scene: &Scene, origin: Origin) -> bool {
        !self.guarded() && !self.slash() && !matches!(self, Action::CloseSpace { .. }) && !self.replaces_words(scene) && !self.origin_asks(scene, origin)
    }

    /// Whether the user is asked before this runs.
    pub fn asks(&self, scene: &Scene, gate: Gate) -> bool {
        let Gate { origin, policy, allow } = gate;
        // Its card is the question, whoever started the turn.
        if matches!(self, Action::Propose(_)) { return false; }
        if self.origin_asks(scene, origin) { return true; }
        // A closed space does not come back, a slash command can change the agent's own settings,
        // and an allowance for notes is not one for the user's words: only confirm = never.
        if self.slash() || matches!(self, Action::CloseSpace { .. }) || self.replaces_words(scene) { return policy != Confirm::Never; }
        tier::asks(policy, Tier::Orchestrator, self.effect(scene), &self.kind(), self.guarded(), allow)
    }

    /// The action in the words the approval card shows.
    pub fn describe(&self, scene: &Scene) -> String {
        let pane = |r: &Ref| match r {
            Ref::Pane(PaneId(id)) => scene.row(id).map_or_else(|| id.clone(), |row| format!("{} ({id})", row.name)),
            Ref::Made(n) => format!("${}", n + 1),
        };
        let space = |id: &SpaceId| scene.spaces.iter().find(|s| s.id == id.0).map_or_else(|| id.0.clone(), |s| s.name.clone());
        match self {
            Action::Open { what: Open::Note, .. } => "open a note".into(),
            Action::VoiceSetup => "open voice setup".into(),
            Action::Propose(args) => format!("propose a change: {}", args["title"].as_str().unwrap_or_default()),
            Action::Open { what: Open::Mod(name), .. } => format!("open a {name} pane"),
            Action::Open { what: Open::Phone(_), .. } => "open the Android phone".into(),
            Action::Open { what: Open::Sim(device), .. } => format!("open the simulator {}", device.as_deref().unwrap_or("that is booted")),
            Action::CloseSpace { space: id } => format!("close space {} and everything in it", space(id)),
            Action::Rename { what, name } => {
                let what = match what { Named::Pane(r) => pane(r), Named::Space(id) => format!("space {}", space(id)) };
                if name.is_empty() { format!("reset the name of {what}") } else { format!("rename {what} to {name}") }
            }
            Action::Pane { pane: p, change } => match change {
                Change::Color(color) => format!("color {} {}", pane(p), color.map_or_else(|| "like its space".into(), Hue::name)),
                Change::Pin(on) => format!("{} {}", if *on { "pin" } else { "unpin" }, pane(p)),
                Change::Dock(on) => format!("{} {}", if *on { "dock" } else { "undock" }, pane(p)),
                Change::Pop(true) => format!("pop out {}", pane(p)),
                Change::Pop(false) => format!("bring {} back", pane(p)),
                Change::Shutdown => format!("shut down the simulator in {}", pane(p)),
            },
            Action::Open { what: Open::Terminal(None), .. } => "open a terminal".into(),
            Action::Open { what: Open::Terminal(Some(folder)), .. } => format!("open a terminal in {}", folder.display()),
            Action::OpenSpace { folder, .. } => format!("open a space at {}", folder.display()),
            Action::Go { to: GoTo::Space(SpaceRef::Space(id)) } => format!("show space {}", space(id)),
            Action::Go { to: GoTo::Space(SpaceRef::Made(n)) } => format!("show ${}", n + 1),
            Action::Go { to: GoTo::Pane(p) } => format!("go to {}", pane(p)),
            Action::Open { what: Open::File(path), .. } => format!("open {path}"),
            Action::Open { what: Open::Browser(url), .. } => format!("open a browser at {url}"),
            Action::Close { pane: p } => format!("close {}", pane(p)),
            Action::Arrange { layout } => format!("arrange the panes ({})", format!("{layout:?}").to_lowercase()),
            Action::Group { panes, name } => format!("group {} as {name}", panes.iter().map(pane).collect::<Vec<_>>().join(", ")),
            Action::Wire { from, to } => format!("wire {} to {}", pane(from), pane(to)),
            Action::Set { key, value } => format!("set {key} to {value}"),
            Action::Draw { drawing, name, space: at, .. } => {
                let what = drawing.as_str().or(name.as_deref()).unwrap_or("a new drawing");
                format!("draw {what} on {}", at.as_ref().map_or_else(|| "the canvas".into(), |id| format!("space {}", space(id))))
            }
            Action::Delegate { agent, name, brief, model, uses } => {
                let model = model.as_ref().map_or_else(String::new, |m| format!(" on {m}"));
                let with = if uses.is_empty() { String::new() } else { format!(" (with {})", uses.join(", ")) };
                let task = brief.as_ref().map_or_else(|| if uses.is_empty() { ", with no task".into() } else { String::new() }, |b| format!(": {b}"));
                format!("start {}{model} as {name}{with}{task}", agent.0)
            }
            Action::Message { panes, text } => format!("message {}: {text}", panes.iter().map(pane).collect::<Vec<_>>().join(", ")),
            Action::Stop { pane: p } => format!("end {}", pane(p)),
            Action::Interrupt { pane: p } => format!("interrupt the turn of {}", pane(p)),
            Action::Sync { panes: Some(panes) } => format!("sync input across {}", panes.iter().map(pane).collect::<Vec<_>>().join(", ")),
            Action::Sync { panes: None } => "turn sync input off".into(),
            Action::Unwire { from, to } => format!("unwire {} from {}", pane(from), pane(to)),
            Action::Note { pane: p, text, mode: NoteMode::Add } => format!("add to note {}: {text}", pane(p)),
            Action::Note { pane: p, text, .. } if self.replaces_words(scene) => format!("replace your words in note {} with: {text}", pane(p)),
            Action::Note { pane: p, text, .. } => format!("replace the text of note {}: {text}", pane(p)),
            Action::Remember { text } => format!("remember: {text}"),
            Action::Memory { old, new } if new.is_empty() => format!("forget: {old}"),
            Action::Memory { old, new } => format!("change the memory \"{old}\" to: {new}"),
            Action::Rules { file, old, new, .. } => match old {
                Some(old) if new.trim().is_empty() => format!("remove from {file}: {old}"),
                Some(old) => format!("change in {file}: {old} -> {new}"),
                None if new.trim().is_empty() => format!("delete {file}"),
                None => format!("add to {file}: {new}"),
            },
        }
    }
}

/// The layout before an `arrange`.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    /// The free layout: what shows outside tile view.
    pub rest: crate::canvas::Rest,
    /// The grids standing in it.
    pub grids: Vec<crate::canvas::Grid>,
    /// The panes tile view held (empty: all of them); `None`: it was off.
    pub tiled: Option<Vec<String>>,
}

/// How to take one action back.
#[derive(Clone, Debug, PartialEq)]
pub enum Reverse {
    Close(PaneId),
    Reopen(Open),
    Restore(Geometry),
    Group(PaneId, String),
    Unwire(PaneId, PaneId),
    Set(String, Value),
    Draw(crate::drawing::Undo),
    /// The change that puts a memory, rule or instruction file back.
    File(FileWrite),
    /// Show the space that was shown before; `None`: Home.
    Go(Option<SpaceId>),
    /// Go to the pane that was selected before.
    Focus(PaneId),
    /// The panes sync input held before (empty: it was off).
    Sync(Vec<PaneId>),
    /// In the direction the wire had.
    Wire(PaneId, PaneId),
    /// Put a note's text back, only while it still says what was written.
    Note { pane: PaneId, wrote: String, before: Note },
    /// A space the list made stays: nothing the core reports says whether it was used.
    KeepSpace(SpaceId),
    Change(PaneId, Change),
    RenamePane(PaneId, String),
    RenameSpace(SpaceId, String),
    /// Boot the device (udid) again in the pane that showed it. `ours`: the orchestrator had
    /// booted it, so it may shut it down again unasked. One the user booted stays theirs.
    Boot { pane: PaneId, udid: String, ours: bool },
}

/// What running needs of the window. Every method does one thing now, or says why not.
pub trait Canvas {
    /// Returns the pane, and whether it was there already (a file that is open is shown in its
    /// pane): that one is not the list's to close.
    fn open(&mut self, what: &Open, name: Option<&str>) -> Result<(PaneId, bool), String>;
    /// A pane showing `device`; a shut down one boots behind it, and a failure reaches the user.
    fn open_sim(&mut self, device: &Device) -> Result<PaneId, String>;
    /// Boots the device in the pane. `ours` as in [`Reverse::Boot`].
    fn boot(&mut self, pane: &PaneId, udid: &str, ours: bool) -> Result<(), String>;
    /// Applies one change (never [`Change::Shutdown`], see [`Wait`]). Returns the change that
    /// takes it back; `None` when the pane was like that already.
    fn change(&mut self, pane: &PaneId, change: Change) -> Result<Option<Change>, String>;
    /// Names a terminal's tab ("": automatic). Returns the name from before.
    fn rename_pane(&mut self, pane: &PaneId, name: &str) -> Result<String, String>;
    fn rename_space(&mut self, space: &SpaceId, name: &str) -> Result<String, String>;
    fn close_space(&mut self, space: &SpaceId) -> Result<(), String>;
    /// The folder of the user's rules and instruction files. Err: they are off.
    fn instruction_root(&self) -> Result<PathBuf, String>;
    /// [`FileWrite::apply`], unless an open editor holds unsaved text of that file.
    fn write(&mut self, write: &FileWrite) -> Result<(), String>;
    /// Makes the change and returns what it wrote.
    fn memory(&mut self, edit: &MemoryEdit) -> Result<Vec<FileWrite>, String>;
    /// The text of one of the user's instruction files.
    fn instruction(&self, name: &str) -> Result<String, String>;
    /// Returns how to open it again, when it can be.
    fn close(&mut self, pane: &PaneId) -> Result<Option<Open>, String>;
    /// Returns the layout from before; `None` when nothing was to change.
    fn arrange(&mut self, layout: Layout) -> Result<Option<Geometry>, String>;
    fn restore(&mut self, geometry: &Geometry) -> Result<(), String>;
    /// Returns the group the pane was in ("" for none).
    fn group(&mut self, pane: &PaneId, name: &str) -> Result<String, String>;
    /// False when they were wired already.
    fn wire(&mut self, a: &PaneId, b: &PaneId) -> Result<bool, String>;
    /// Returns the wire's ends as they were. Err: they are not wired.
    fn unwire(&mut self, a: &PaneId, b: &PaneId) -> Result<(PaneId, PaneId), String>;
    /// The selected pane of the place shown.
    fn focused(&self) -> Option<PaneId>;
    /// Shows the pane's space, brings the pane into view and focuses it.
    fn focus(&mut self, pane: &PaneId) -> Result<(), String>;
    /// Sync input across `panes` (empty: off). Returns the panes it held before.
    fn sync(&mut self, panes: &[PaneId]) -> Result<Vec<PaneId>, String>;
    /// Whether the pane's agent has a turn to cancel now. The caller of [`Run::go`] cancels it.
    fn interrupt(&mut self, pane: &PaneId) -> Result<(), String>;
    fn note(&self, pane: &PaneId) -> Result<Note, String>;
    fn write_note(&mut self, pane: &PaneId, note: &Note) -> Result<(), String>;
    /// Returns the value from before.
    fn set(&mut self, key: &str, value: &Value) -> Result<Value, String>;
    /// Draws as `canvas.draw` does. Returns how to take it back.
    fn draw(&mut self, args: Value) -> Result<crate::drawing::Undo, String>;
    fn undo_draw(&mut self, drawn: &crate::drawing::Undo) -> Result<(), String>;
    /// `brief` empty: no first message.
    fn delegate(&mut self, agent: &ProgramKey, name: &str, brief: &str, model: Option<&str>) -> Result<PaneId, String>;
    /// Whether `text` may be typed into the agent now. It does not type: the caller of
    /// [`Run::go`] does, off the UI thread.
    fn message(&mut self, pane: &PaneId, text: &str) -> Result<(), String>;
    fn stop(&mut self, pane: &PaneId) -> Result<(), String>;
    /// The space shown; `None`: Home.
    fn shown(&self) -> Option<SpaceId>;
    /// The open space of this folder, if there is one.
    fn space_at(&self, folder: &Path) -> Option<SpaceId>;
    /// Shows the user the voice setup form.
    fn voice_setup(&mut self) -> Result<(), String>;
    fn new_space(&mut self, folder: &Path, name: Option<&str>) -> Result<SpaceId, String>;
    fn go(&mut self, space: Option<&SpaceId>) -> Result<(), String>;
    /// The first terminal of the space.
    fn terminal_of(&self, space: &SpaceId) -> Option<PaneId>;
    fn space_label(&self, space: &SpaceId) -> String;
    fn exists(&self, pane: &PaneId) -> bool;
    /// What the chat line calls a pane.
    fn label(&self, pane: &PaneId) -> String;
}

/// One action as it ran, for the trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub verb: &'static str,
    /// When it began; `ms` includes the typing of a message.
    pub start: std::time::Instant,
    pub ms: u64,
    pub error: Option<String>,
}

/// What a run came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// For the model: what ran, what failed and what did not run.
    pub text: String,
    pub ok: bool,
    /// The muted chat line, "Opened terminal, started Codex on fix-12".
    pub line: String,
    /// The exact text added to and removed from rules, instructions and memory; the line may
    /// only show the start of it.
    pub detail: String,
    /// Newest last.
    pub undo: Vec<Reverse>,
    /// The actions that ran, the failed one last.
    pub steps: Vec<Step>,
}

/// What a later action of the list can name as `$n`.
#[derive(Clone)]
enum Made {
    Pane(PaneId),
    /// With its first terminal, which the model is told.
    Space(SpaceId, Option<PaneId>),
}

/// One action: what it made, its reverse and its words.
#[derive(Default)]
struct Done {
    made: Option<Made>,
    reverse: Vec<Reverse>,
    words: String,
    detail: String,
}

/// What a change to files says in the line and in full, and its reverses. `what`: "rules" or
/// "memory", or the instruction file.
fn wrote(what: &str, writes: &[FileWrite]) -> Done {
    let (removed, added) = changed_lines(writes);
    let short = |lines: &[String]| {
        let text = lines.iter().map(|l| l.trim().trim_start_matches("- ")).collect::<Vec<_>>().join(" / ");
        match text.char_indices().nth(SHOWN_CHARS) { Some((at, _)) => format!("{}…", &text[..at]), None => text }
    };
    let words = match (removed.is_empty(), added.is_empty()) {
        (true, true) => format!("{what} already says that"),
        (true, false) => format!("added to {what}: {}", short(&added)),
        (false, true) => format!("removed from {what}: {}", short(&removed)),
        (false, false) => format!("changed {what}: {} -> {}", short(&removed), short(&added)),
    };
    let detail = removed.iter().map(|l| format!("- {l}")).chain(added.iter().map(|l| format!("+ {l}"))).collect::<Vec<_>>().join("\n");
    Done { words, detail, reverse: writes.iter().map(|w| Reverse::File(w.back())).collect(), made: None }
}

/// What the caller of [`Run::go`] does off the UI thread before the list goes on.
#[derive(Clone, Debug, PartialEq)]
pub enum Wait {
    /// Type the text into the agent's pane.
    Type(PaneId, String),
    /// Cancel the turn of the pane's agent.
    Interrupt(PaneId),
    /// List the Android phones that are ready.
    Phones,
    /// List the simulators.
    Devices,
    /// Shut down the device in the simulator pane.
    Shutdown(PaneId),
    /// Check an `app.propose` and ask the user.
    Propose(Value),
}

/// What a [`Wait`] came back with.
#[derive(Debug)]
pub enum Answer {
    Typed,
    Interrupted,
    Devices(Vec<Device>),
    Phones(Vec<ReadyPhone>),
    /// The device that was shut down, and whether the orchestrator had booted it (`ours`).
    Shutdown { udid: String, ours: bool },
    /// What the proposal was told first: its problems, or that the user is asked.
    Proposed(Value),
}

/// What one action came to: done, or something the caller has to wait for first.
enum Applied {
    Done(Done),
    Wait(Wait),
}

fn resolve(r: &Ref, made: &[Option<Made>]) -> Result<PaneId, String> {
    match r {
        Ref::Pane(id) => Ok(id.clone()),
        Ref::Made(n) => match made.get(*n) {
            Some(Some(Made::Pane(id))) => Ok(id.clone()),
            _ => Err(format!("${} made no pane", n + 1)),
        },
    }
}

/// One recipient of a message: its pane, what the chat calls it, and why it was not reached.
struct Sent {
    pane: String,
    name: String,
    error: Option<String>,
}

fn apply(action: &Action, made: &[Option<Made>], canvas: &mut dyn Canvas) -> Result<Applied, String> {
    let resolve = |r: &Ref| resolve(r, made);
    let done = |words: String, reverse: Option<Reverse>| Ok(Applied::Done(Done { reverse: reverse.into_iter().collect(), words, ..Done::default() }));
    match action {
        Action::Open { what: Open::Sim(_), .. } => Ok(Applied::Wait(Wait::Devices)),
        Action::Open { what: Open::Phone(_), .. } => Ok(Applied::Wait(Wait::Phones)),
        Action::Open { what, name } => {
            let (pane, was_open) = canvas.open(what, name.as_deref())?;
            let words = match what {
                Open::Terminal(_) => "opened a terminal".into(), Open::File(path) => format!("opened {path}"), Open::Browser(_) => "opened a browser".into(),
                Open::Note => "opened a note".into(), Open::Mod(name) => format!("opened a {name} pane"), Open::Sim(_) => "opened a simulator".into(), Open::Phone(_) => "opened the phone".into(),
            };
            let reverse = (!was_open).then(|| Reverse::Close(pane.clone())).into_iter().collect();
            Ok(Applied::Done(Done { reverse, made: Some(Made::Pane(pane)), words, ..Done::default() }))
        }
        Action::OpenSpace { folder, name } => {
            let from = canvas.shown();
            let (space, new) = match canvas.space_at(folder) {
                Some(space) => (space, false),
                None => (canvas.new_space(folder, name.as_deref())?, true),
            };
            canvas.go(Some(&space))?;
            // Undo runs newest first: go back, then say the space stays.
            let mut reverse = vec![];
            if new { reverse.push(Reverse::KeepSpace(space.clone())); }
            if from.as_ref() != Some(&space) { reverse.push(Reverse::Go(from)); }
            let words = if new { format!("opened a space at {}", folder.display()) } else { format!("went to {}", canvas.space_label(&space)) };
            let terminal = canvas.terminal_of(&space);
            Ok(Applied::Done(Done { made: Some(Made::Space(space, terminal)), reverse, words, ..Done::default() }))
        }
        Action::Propose(args) => Ok(Applied::Wait(Wait::Propose(args.clone()))),
        Action::VoiceSetup => {
            canvas.voice_setup()?;
            done("opened voice setup".into(), None)
        }
        Action::Go { to } => {
            let (from, selected) = (canvas.shown(), canvas.focused());
            let (words, there) = match to {
                GoTo::Space(space) => {
                    let space = match space {
                        SpaceRef::Space(id) => id.clone(),
                        SpaceRef::Made(n) => match made.get(*n) {
                            Some(Some(Made::Space(id, _))) => id.clone(),
                            _ => return Err(format!("${} opened no space", n + 1)),
                        },
                    };
                    canvas.go(Some(&space))?;
                    (format!("went to {}", canvas.space_label(&space)), None)
                }
                GoTo::Pane(pane) => {
                    let id = resolve(pane)?;
                    canvas.focus(&id)?;
                    (format!("went to {}", canvas.label(&id)), Some(id))
                }
            };
            let moved = canvas.shown() != from;
            // Undo runs newest first: back to the space, then to the pane in it.
            let mut reverse: Vec<Reverse> = selected.filter(|s| (moved || there.is_some()) && there.as_ref() != Some(s)).map(Reverse::Focus).into_iter().collect();
            if moved { reverse.push(Reverse::Go(from)); }
            Ok(Applied::Done(Done { reverse, words, ..Done::default() }))
        }
        Action::Close { pane } => {
            let id = resolve(pane)?;
            let label = canvas.label(&id);
            let again = canvas.close(&id)?;
            done(format!("closed {label}"), again.map(Reverse::Reopen))
        }
        Action::Arrange { layout } => {
            let before = canvas.arrange(*layout)?;
            done(if *layout == Layout::Tile { "tiled the canvas" } else { "arranged the canvas" }.into(), before.map(Reverse::Restore))
        }
        Action::Group { panes, name } => {
            let ids = panes.iter().map(resolve).collect::<Result<Vec<_>, _>>()?;
            let mut reverse = vec![];
            for id in &ids {
                match canvas.group(id, name) {
                    Ok(old) => reverse.push(Reverse::Group(id.clone(), old)),
                    Err(e) => {
                        // All of a group or none of it.
                        undo(&reverse, canvas);
                        return Err(e);
                    }
                }
            }
            Ok(Applied::Done(Done { reverse, words: format!("grouped {} panes as {name}", ids.len()), ..Done::default() }))
        }
        Action::Wire { from, to } => {
            let (a, b) = (resolve(from)?, resolve(to)?);
            let words = format!("wired {} to {}", canvas.label(&a), canvas.label(&b));
            let new = canvas.wire(&a, &b)?;
            done(words, new.then(|| Reverse::Unwire(a, b)))
        }
        Action::Set { key, value } => {
            let old = canvas.set(key, value)?;
            done(format!("set {key} to {}", value.as_str().map_or_else(|| value.to_string(), str::to_owned)), Some(Reverse::Set(key.clone(), old)))
        }
        Action::Draw { drawing, name, space, replace } => {
            let undo = canvas.draw(json!({"drawing": drawing, "name": name, "space": space.as_ref().map(|s| &s.0), "replace": replace}))?;
            done(format!("drew {} on {}", undo.shows, space.as_ref().map_or_else(|| "the canvas".into(), |s| canvas.space_label(s))), Some(Reverse::Draw(undo)))
        }
        Action::Delegate { agent, name, brief, model, uses } => {
            // Canopy adds the files itself: the model never copies them, and no pane text can.
            let mut full = brief.clone().into_iter().collect::<Vec<_>>();
            for used in uses { full.push(format!("Instructions from the user ({used}):\n{}", canvas.instruction(used)?)); }
            let pane = canvas.delegate(agent, name, &full.join("\n\n"), model.as_deref())?;
            let label = crate::programs::saved_program(agent)["name"].as_str().unwrap_or(&agent.0).to_owned();
            let model = model.as_ref().map_or_else(String::new, |m| format!(" ({m})"));
            let with = if uses.is_empty() { String::new() } else { format!(" with {}", uses.join(", ")) };
            Ok(Applied::Done(Done { reverse: vec![Reverse::Close(pane.clone())], made: Some(Made::Pane(pane)), words: format!("started {label}{model} on {name}{with}"), ..Done::default() }))
        }
        // One recipient at a time: see [`Run::recipient`].
        Action::Message { .. } => Err("a message is sent by the run".into()),
        Action::Interrupt { pane } => {
            let id = resolve(pane)?;
            canvas.interrupt(&id)?;
            Ok(Applied::Wait(Wait::Interrupt(id)))
        }
        Action::Sync { panes } => {
            let ids = panes.iter().flatten().map(resolve).collect::<Result<Vec<_>, _>>()?;
            let before = canvas.sync(&ids)?;
            let words = match (ids.is_empty(), before.is_empty()) {
                (false, _) => format!("synced input across {}", ids.iter().map(|id| canvas.label(id)).collect::<Vec<_>>().join(", ")),
                (true, false) => "turned sync input off".into(),
                (true, true) => "sync input was off already".into(),
            };
            done(words, (before != ids).then_some(Reverse::Sync(before)))
        }
        Action::Unwire { from, to } => {
            let (a, b) = (resolve(from)?, resolve(to)?);
            let words = format!("unwired {} from {}", canvas.label(&a), canvas.label(&b));
            let (a, b) = canvas.unwire(&a, &b)?;
            done(words, Some(Reverse::Wire(a, b)))
        }
        Action::Note { pane, text, mode } => {
            let id = resolve(pane)?;
            let before = canvas.note(&id)?;
            let after = match mode {
                NoteMode::Add if before.text.is_empty() => Note { text: text.clone(), by_user: false },
                NoteMode::Add => {
                    let gap = if before.text.ends_with('\n') { "" } else { "\n" };
                    Note { text: format!("{}{gap}{text}", before.text), by_user: before.by_user }
                }
                NoteMode::Replace => Note { text: text.clone(), by_user: false },
            };
            let words = if *mode == NoteMode::Add { "added to a note" } else { "replaced a note's text" };
            if after.text == before.text { return done("the note already says that".into(), None); }
            canvas.write_note(&id, &after)?;
            done(words.into(), Some(Reverse::Note { pane: id, wrote: after.text, before }))
        }
        Action::Stop { pane } => {
            let id = resolve(pane)?;
            let label = canvas.label(&id);
            canvas.stop(&id)?;
            done(format!("ended {label}"), None)
        }
        Action::CloseSpace { space } => {
            let label = canvas.space_label(space);
            canvas.close_space(space)?;
            done(format!("closed space {label}"), None)
        }
        Action::Rename { what, name } => {
            let (space, pane) = match what {
                Named::Space(id) => (Some(id.clone()), None),
                Named::Pane(Ref::Made(n)) if matches!(made.get(*n), Some(Some(Made::Space(..)))) => match &made[*n] { Some(Made::Space(id, _)) => (Some(id.clone()), None), _ => (None, None) },
                Named::Pane(r) => (None, Some(resolve(r)?)),
            };
            let words = if name.is_empty() { "reset a name".to_owned() } else { format!("renamed to {name}") };
            let reverse = match (space, pane) {
                (Some(space), _) => Reverse::RenameSpace(space.clone(), canvas.rename_space(&space, name)?),
                (None, Some(pane)) => Reverse::RenamePane(pane.clone(), canvas.rename_pane(&pane, name)?),
                (None, None) => return Err("nothing to rename".into()),
            };
            done(words, Some(reverse))
        }
        Action::Pane { pane, change } => {
            let id = resolve(pane)?;
            if *change == Change::Shutdown { return Ok(Applied::Wait(Wait::Shutdown(id))); }
            let label = canvas.label(&id);
            let back = canvas.change(&id, *change)?;
            let words = match change {
                Change::Color(_) => format!("colored {label}"),
                Change::Pin(on) => format!("{} {label}", if *on { "pinned" } else { "unpinned" }),
                Change::Dock(on) => format!("{} {label}", if *on { "docked" } else { "undocked" }),
                Change::Pop(true) => format!("popped out {label}"),
                Change::Pop(false) => format!("brought {label} back"),
                Change::Shutdown => String::new(),
            };
            done(words, back.map(|back| Reverse::Change(id, back)))
        }
        Action::Remember { text } => Ok(Applied::Done(wrote("memory", &canvas.memory(&MemoryEdit::Remember(text.clone()))?))),
        Action::Memory { old, new } => Ok(Applied::Done(wrote("memory", &canvas.memory(&MemoryEdit::Revise { old: old.clone(), new: new.clone() })?))),
        Action::Rules { file, old, new, description } => {
            let write = plan_instructions(&canvas.instruction_root()?, file, old.as_deref(), new, description.as_deref())?;
            canvas.write(&write)?;
            Ok(Applied::Done(wrote(&write.name().replace("rules.md", "rules"), &[write])))
        }
    }
}

fn sentence(words: &[String]) -> String {
    let joined = words.join(", ");
    let mut chars = joined.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// A checked list as it runs, in order; the first failure stops it. [`Run::go`] does actions until
/// something has to happen off the UI thread, the caller does it and hands the result to
/// [`Run::answered`]: nothing after a message runs before it is known to have arrived. A message
/// to several agents goes to each in turn, and one that fails does not stop the others.
pub struct Run {
    actions: Vec<Action>,
    /// One per action done: what it made.
    made: Vec<Option<Made>>,
    undo: Vec<Reverse>,
    words: Vec<String>,
    detail: Vec<String>,
    report: Vec<String>,
    failed: bool,
    /// The recipients of the message now being sent that were tried.
    sent: Vec<Sent>,
    steps: Vec<Step>,
    /// When the action now running began.
    began: std::time::Instant,
}

impl Run {
    pub fn new(actions: Vec<Action>) -> Self {
        Self { actions, made: vec![], undo: vec![], words: vec![], detail: vec![], report: vec![], failed: false, sent: vec![], steps: vec![], began: std::time::Instant::now() }
    }

    /// What to wait for next, or `None` when the list is over.
    pub fn go(&mut self, canvas: &mut dyn Canvas) -> Option<Wait> {
        while !self.failed && self.made.len() < self.actions.len() {
            if self.sent.is_empty() { self.began = std::time::Instant::now(); }
            if matches!(self.actions[self.made.len()], Action::Message { .. }) {
                if let Some(wait) = self.recipient(canvas) { return Some(wait); }
                self.delivered();
                continue;
            }
            match apply(&self.actions[self.made.len()], &self.made, canvas) {
                Ok(Applied::Done(done)) => self.done(done),
                Ok(Applied::Wait(wait)) => return Some(wait),
                Err(e) => self.fail(&e),
            }
        }
        None
    }

    /// The next agent the message can be typed to; those it cannot are noted on the way. `None`:
    /// every one was tried.
    fn recipient(&mut self, canvas: &mut dyn Canvas) -> Option<Wait> {
        let Action::Message { panes, text } = &self.actions[self.made.len()] else { return None };
        while let Some(to) = panes.get(self.sent.len()) {
            let missed = match resolve(to, &self.made) {
                Ok(id) => match canvas.message(&id, text) {
                    Ok(()) => return Some(Wait::Type(id, text.clone())),
                    Err(e) => Sent { name: canvas.label(&id), pane: id.0, error: Some(e) },
                },
                Err(e) => Sent { pane: String::new(), name: "?".into(), error: Some(e) },
            };
            self.sent.push(missed);
        }
        None
    }

    /// Finishes the message once every recipient was tried: one report line each when there are
    /// several, and the action failed if any was not reached.
    fn delivered(&mut self) {
        let sent = std::mem::take(&mut self.sent);
        let names = |ok: bool| sent.iter().filter(|s| s.error.is_none() == ok).map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ");
        let (reached, missed) = (names(true), names(false));
        let lines: String = if sent.len() < 2 { String::new() } else {
            sent.iter().map(|s| format!("\n   {} ({}): {}", s.name, s.pane, s.error.as_deref().unwrap_or("delivered"))).collect()
        };
        if missed.is_empty() {
            self.done(Done { words: format!("messaged {reached}"), ..Done::default() });
            if let Some(line) = self.report.last_mut() { line.push_str(&lines); }
        } else if sent.len() == 1 {
            self.fail(sent[0].error.as_deref().unwrap_or_default());
        } else {
            let words = if reached.is_empty() { format!("message to {missed} failed") } else { format!("messaged {reached}, message to {missed} failed") };
            let count = sent.iter().filter(|s| s.error.is_some()).count();
            self.fail_with(&format!("{count} of {} not reached{lines}", sent.len()), words);
        }
    }

    /// What the wait [`Run::go`] returned came to: finishes the action that asked for it, or for a
    /// message notes one recipient.
    pub fn answered(&mut self, canvas: &mut dyn Canvas, result: Result<Answer, String>) {
        let Some(action) = self.actions.get(self.made.len()) else { return };
        if let Action::Message { panes, .. } = action {
            let Some(Ok(id)) = panes.get(self.sent.len()).map(|to| resolve(to, &self.made)) else { return };
            let error = match result {
                Ok(Answer::Typed) => None,
                Ok(Answer::Interrupted | Answer::Devices(_) | Answer::Phones(_) | Answer::Shutdown { .. } | Answer::Proposed(_)) => Some("that answer is not for this action".to_owned()),
                Err(e) => Some(e),
            };
            self.sent.push(Sent { name: canvas.label(&id), pane: id.0, error });
            return;
        }
        let done = result.and_then(|answer| match (action, answer) {
            (Action::Interrupt { pane }, Answer::Interrupted) => {
                let id = resolve(pane, &self.made)?;
                Ok(Done { words: format!("interrupted {}", canvas.label(&id)), ..Done::default() })
            }
            (Action::Open { what: Open::Sim(asked), .. }, Answer::Devices(devices)) => {
                let device = pick_sim(&devices, asked.as_deref())?;
                let pane = canvas.open_sim(device)?;
                Ok(Done { words: format!("opened {}", device.name), reverse: vec![Reverse::Close(pane.clone())], made: Some(Made::Pane(pane)), ..Done::default() })
            }
            (Action::Open { what: Open::Phone(asked), .. }, Answer::Phones(phones)) => {
                let phone = pick_phone(&phones, asked.as_deref())?;
                let (pane, was_open) = canvas.open(&Open::Phone(phone.map(|p| p.id.clone())), None)?;
                let words = phone.map_or_else(|| "opened a pane with the QR code that pairs a phone".to_owned(), |p| format!("opened {}", p.name));
                Ok(Done { words, reverse: (!was_open).then(|| Reverse::Close(pane.clone())).into_iter().collect(), made: Some(Made::Pane(pane)), ..Done::default() })
            }
            (Action::Pane { pane, .. }, Answer::Shutdown { udid, ours }) => {
                let id = resolve(pane, &self.made)?;
                Ok(Done { words: format!("shut down {}", canvas.label(&id)), reverse: vec![Reverse::Boot { pane: id, udid, ours }], ..Done::default() })
            }
            (Action::Propose(args), Answer::Proposed(reply)) => {
                if let Some(error) = reply["error"].as_str() { return Err(error.to_owned()); }
                let title = args["title"].as_str().unwrap_or_default();
                let words = if reply["applied"] == true { format!("applied {title}") } else { format!("asked the user to apply {title}; nothing changes unless they do") };
                Ok(Done { words, ..Done::default() })
            }
            _ => Err("that answer is not for this action".into()),
        });
        match done {
            Ok(done) => self.done(done),
            Err(e) => self.fail(&e),
        }
    }

    /// The user stopped the turn: what is left does not run.
    pub fn stop(&mut self) {
        // A message part way through still says who got it.
        if !self.sent.is_empty()
            && let Some(Action::Message { panes, .. }) = self.actions.get(self.made.len())
        {
            for to in panes.iter().skip(self.sent.len()) {
                let pane = resolve(to, &self.made).map_or_else(|_| "?".to_owned(), |id| id.0);
                self.sent.push(Sent { name: pane.clone(), pane, error: Some("the user stopped the turn".into()) });
            }
            self.delivered();
        }
        if !self.failed && self.made.len() < self.actions.len() {
            self.began = std::time::Instant::now();
            self.fail("the user stopped the turn");
        }
    }

    fn step(&mut self, error: Option<&str>) {
        let verb = self.actions[self.made.len()].verb();
        self.steps.push(Step { verb, start: self.began, ms: self.began.elapsed().as_millis() as u64, error: error.map(str::to_owned) });
    }

    fn done(&mut self, done: Done) {
        self.step(None);
        let i = self.made.len();
        let pane = match &done.made { Some(Made::Pane(p)) => format!(" (pane {})", p.0), Some(Made::Space(s, t)) => format!(" (space {}{})", s.0, t.as_ref().map_or_else(String::new, |t| format!(", terminal {}", t.0))), None => String::new() };
        self.report.push(format!("{}. {}: done{pane}", i + 1, self.actions[i].verb()));
        self.made.push(done.made);
        self.undo.extend(done.reverse);
        self.words.push(done.words);
        if !done.detail.is_empty() { self.detail.push(done.detail); }
    }

    fn fail(&mut self, error: &str) {
        let words = format!("{} failed", self.actions[self.made.len()].verb());
        self.fail_with(error, words);
    }

    /// `words`: what the chat line says of the failed action.
    fn fail_with(&mut self, error: &str, words: String) {
        self.step(Some(error));
        let i = self.made.len();
        let verb = self.actions[i].verb();
        self.report.push(format!("{}. {verb}: failed: {error}", i + 1));
        let rest: Vec<String> = self.actions.iter().enumerate().skip(i + 1).map(|(n, a)| format!("{}. {}", n + 1, a.verb())).collect();
        // Without this a model tries the step again and carries on with the list.
        if !rest.is_empty() { self.report.push(format!("Not run: {}. Tell the user what failed and let them choose: do not retry it or run the rest unasked.", rest.join(", "))); }
        self.words.push(words);
        self.failed = true;
    }

    pub fn outcome(self) -> Outcome {
        Outcome { text: self.report.join("\n"), ok: !self.failed, line: sentence(&self.words), detail: self.detail.join("\n"), undo: self.undo, steps: self.steps }
    }
}

/// Takes a run back, newest first. A reverse whose pane is gone is skipped; the returned lines
/// say what was not undone.
pub fn undo(reverses: &[Reverse], canvas: &mut dyn Canvas) -> Vec<String> {
    let mut skipped = vec![];
    for reverse in reverses.iter().rev() {
        let gone = |pane: &PaneId| Err(format!("{} is gone", pane.0));
        let result = match reverse {
            Reverse::Close(p) | Reverse::Change(p, _) | Reverse::RenamePane(p, _) | Reverse::Boot { pane: p, .. } if !canvas.exists(p) => gone(p),
            Reverse::Group(p, _) if !canvas.exists(p) => gone(p),
            Reverse::Unwire(a, _) if !canvas.exists(a) => gone(a),
            Reverse::Unwire(_, b) if !canvas.exists(b) => gone(b),
            Reverse::Focus(p) | Reverse::Note { pane: p, .. } if !canvas.exists(p) => gone(p),
            Reverse::Wire(a, _) if !canvas.exists(a) => gone(a),
            Reverse::Wire(_, b) if !canvas.exists(b) => gone(b),
            Reverse::Focus(p) => canvas.focus(p),
            Reverse::Sync(panes) => canvas.sync(panes).map(drop),
            Reverse::Wire(a, b) => canvas.wire(a, b).map(drop),
            // Words added since then are not undone away.
            Reverse::Note { pane, wrote, before } => canvas.note(pane).and_then(|now| {
                if now.text == *wrote { canvas.write_note(pane, before) } else { Err(format!("the note {} changed since: kept as it is", pane.0)) }
            }),
            Reverse::Close(p) => canvas.close(p).map(drop),
            Reverse::Reopen(what) => canvas.open(what, None).map(drop),
            Reverse::Restore(geometry) => canvas.restore(geometry),
            Reverse::Group(p, old) => canvas.group(p, old).map(drop),
            Reverse::Unwire(a, b) => canvas.unwire(a, b).map(drop),
            Reverse::Set(key, old) => canvas.set(key, old).map(drop),
            Reverse::Draw(drawn) => canvas.undo_draw(drawn),
            Reverse::File(write) => canvas.write(write),
            Reverse::Go(space) => canvas.go(space.as_ref()),
            Reverse::Change(p, change) => canvas.change(p, *change).map(drop),
            Reverse::RenamePane(p, old) => canvas.rename_pane(p, old).map(drop),
            Reverse::RenameSpace(space, old) => canvas.rename_space(space, old).map(drop),
            Reverse::Boot { pane, udid, ours } => canvas.boot(pane, udid, *ours),
            Reverse::KeepSpace(space) => Err(format!("space {} was kept: close it yourself if you do not need it", canvas.space_label(space))),
        };
        if let Err(e) = result { skipped.push(e); }
    }
    skipped
}

#[cfg(test)]
#[path = "act_tests.rs"]
mod tests;
