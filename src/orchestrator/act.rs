//! The actions of `act`: parsed and checked against the canvas before the first one runs, run in
//! order, and each with its own reverse. A list that fails midway stops there; nothing retries.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{PaneKind, Scene};
use crate::programs::ProgramKey;
use crate::tier::{self, Allowed, Confirm, Effect, Tier};

/// Settings the orchestrator never writes: they name a program Canopy runs.
const NEVER_SET: &[&str] = &["app.core"];
/// Sections that change what agents may do or where data goes: setting one asks the user first.
const GUARDED: &[&str] = &["orchestrator", "agents", "brain", "memory", "updates", "trace"];
/// Whether changing `key` always asks the user (see [`GUARDED`]).
pub fn guarded(key: &str) -> bool {
    let key = crate::settings::dotted(key).unwrap_or_else(|| key.to_owned());
    GUARDED.iter().any(|s| key.strip_prefix(s).is_some_and(|k| k.starts_with('.')))
}

/// Whether the orchestrator may not write `key` at all (see [`NEVER_SET`]).
pub fn never_set(key: &str) -> bool {
    NEVER_SET.contains(&crate::settings::dotted(key).as_deref().unwrap_or(key))
}

/// Whether `name` is one of `act`'s actions.
pub fn is_action(name: &str) -> bool { ACTIONS.iter().any(|s| s.name == name) }

/// The longest name an action may give a pane or group.
const NAME_CHARS: usize = 64;

/// The kind of one argument, as the schema and the parser read it.
#[derive(Clone, Copy)]
enum Field {
    Pane,
    Panes,
    Text,
    Kind,
    Layout,
    Any,
}

/// One action of the table: its name, what the model is told, and its arguments
/// (name, kind, required).
struct Spec {
    name: &'static str,
    about: &'static str,
    fields: &'static [(&'static str, Field, bool)],
}

const ACTIONS: &[Spec] = &[
    Spec { name: "open", about: "Open a terminal, file, browser or space. path: for file. url: for browser. folder: for terminal (where it starts) or space, as ~/, absolute or relative; it must exist. A space is shown at once with one terminal in it; an open space of that folder is shown instead.", fields: &[("kind", Field::Kind, true), ("path", Field::Text, false), ("url", Field::Text, false), ("folder", Field::Text, false), ("name", Field::Text, false)] },
    Spec { name: "go", about: "Show a space, by its id, name, or \"$n\".", fields: &[("space", Field::Text, true)] },
    Spec { name: "close", about: "Close a pane.", fields: &[("pane", Field::Pane, true)] },
    Spec { name: "arrange", about: "Lay out the panes.", fields: &[("layout", Field::Layout, true)] },
    Spec { name: "group", about: "Put panes in a named group.", fields: &[("panes", Field::Panes, true), ("name", Field::Text, true)] },
    Spec { name: "wire", about: "Connect two panes.", fields: &[("from", Field::Pane, true), ("to", Field::Pane, true)] },
    Spec { name: "set", about: "Change a setting, by its section.name, for example canvas.color (#rrggbb), theme.appearance (system, light, dark) or terminal.font_size. look setting <word> lists others.", fields: &[("key", Field::Text, true), ("value", Field::Any, true)] },
    Spec { name: "delegate", about: "Start a new helper agent (claude, codex or another installed one) on a piece of work. It starts in the shown space: for another project, go there (or open it) earlier in the same list; never tell a helper to cd. brief says what to do and what done looks like.", fields: &[("agent", Field::Text, true), ("name", Field::Text, true), ("brief", Field::Text, true)] },
    Spec { name: "message", about: "Send a message to a running agent.", fields: &[("pane", Field::Pane, true), ("text", Field::Text, true)] },
    Spec { name: "stop", about: "End an agent.", fields: &[("pane", Field::Pane, true)] },
    Spec { name: "remember", about: "Save a fact the user asked you to remember.", fields: &[("text", Field::Text, true)] },
];

const KINDS: [&str; 4] = ["terminal", "file", "browser", "space"];
const LAYOUTS: [&str; 4] = ["tile", "tidy", "row", "column"];

/// The JSON Schema of `act`, from [`ACTIONS`].
pub(super) fn schema() -> Value {
    let items: Vec<Value> = ACTIONS.iter().map(|spec| {
        let mut props = Map::new();
        props.insert("do".into(), json!({"const": spec.name}));
        for (name, field, _) in spec.fields {
            props.insert((*name).into(), match field {
                Field::Pane | Field::Text => json!({"type": "string"}),
                Field::Panes => json!({"type": "array", "items": {"type": "string"}}),
                Field::Kind => json!({"enum": KINDS}),
                Field::Layout => json!({"enum": LAYOUTS}),
                Field::Any => json!({}),
            });
        }
        let required: Vec<&str> = std::iter::once("do").chain(spec.fields.iter().filter(|f| f.2).map(|f| f.0)).collect();
        json!({"type": "object", "description": spec.about, "additionalProperties": false, "required": required, "properties": props})
    }).collect();
    json!({"type": "object", "additionalProperties": false, "required": ["actions"], "properties": {
        "actions": {"type": "array", "minItems": 1, "items": {"anyOf": items}},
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceId(pub String);

/// A space an action names: one there is, or the one the n-th action of the list opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpaceRef {
    Space(SpaceId),
    Made(usize),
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
    Go { space: SpaceRef },
    Close { pane: Ref },
    Arrange { layout: Layout },
    Group { panes: Vec<Ref>, name: String },
    Wire { from: Ref, to: Ref },
    Set { key: String, value: Value },
    Delegate { agent: ProgramKey, name: String, brief: String },
    Message { pane: Ref, text: String },
    Stop { pane: Ref },
    Remember { text: String },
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
}

/// Plain one-line text for a name.
fn name(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > NAME_CHARS || value.chars().any(char::is_control) || value.starts_with('-') {
        return Err(format!("a name is 1 to {NAME_CHARS} characters on one line and does not start with -"));
    }
    Ok(value.to_owned())
}

/// Text that is typed into a terminal or passed to a program: no control characters but newlines
/// and tabs, and never read as a flag.
fn body(value: &str, what: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() { return Err(format!("{what} is empty")); }
    if value.starts_with('-') { return Err(format!("{what} may not start with -")); }
    if value.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) { return Err(format!("{what} holds control characters")); }
    Ok(value.to_owned())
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
        let good = match field {
            Field::Pane | Field::Text => value.as_str().is_some_and(|s| !s.trim().is_empty()),
            Field::Panes => value.as_array().is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_string)),
            Field::Kind => value.as_str().is_some_and(|s| KINDS.contains(&s)),
            Field::Layout => value.as_str().is_some_and(|s| LAYOUTS.contains(&s)),
            Field::Any => value.is_string() || value.is_number() || value.is_boolean() || value.is_array(),
        };
        if !good {
            let hint = match field { Field::Kind => KINDS.join(", "), Field::Layout => LAYOUTS.join(", "), Field::Panes => "a list of pane ids".into(), Field::Pane | Field::Text => "text".into(), Field::Any => "a value".into() };
            return Err(format!("{verb}: {key} must be {hint}"));
        }
    }
    let a = Args { at, map };
    Ok(match verb {
        "go" => Action::Go { space: space_ref(at, &a.text("space").unwrap_or_default(), scene)? },
        "open" => {
            let kind = a.text("kind").unwrap_or_default();
            let only = |key: &str, want: &[&str]| if a.map.contains_key(key) && !want.contains(&kind.as_str()) { Err(format!("open {kind} takes no {key}")) } else { Ok(()) };
            only("path", &["file"])?;
            only("url", &["browser"])?;
            only("folder", &["terminal", "space"])?;
            let title = a.text("name").map(|n| name(&n)).transpose()?;
            let dir = a.text("folder").map(|f| folder(&f, here, &crate::mods::home())).transpose()?;
            let what = match kind.as_str() {
                "space" => return Ok(Action::OpenSpace { folder: dir.ok_or("open space needs folder")?, name: title }),
                "file" => Open::File(a.text("path").ok_or("open file needs path")?),
                "browser" => Open::Browser(a.text("url").unwrap_or_default()),
                _ => Open::Terminal(dir),
            };
            Action::Open { what, name: title }
        }
        "close" => Action::Close { pane: a.pane("pane")? },
        "arrange" => Action::Arrange { layout: match a.text("layout").as_deref() { Some("tidy") => Layout::Tidy, Some("row") => Layout::Row, Some("column") => Layout::Column, _ => Layout::Tile } },
        "group" => Action::Group {
            panes: a.map["panes"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|p| a.pane_ref(p)).collect::<Result<_, _>>()?,
            name: name(&a.text("name").unwrap_or_default())?,
        },
        "wire" => Action::Wire { from: a.pane("from")?, to: a.pane("to")? },
        "set" => {
            let key = a.text("key").unwrap_or_default();
            // One spelling from here on: the guarded and refused settings go by it.
            Action::Set { key: crate::settings::dotted(&key).unwrap_or(key), value: a.map["value"].clone() }
        }
        "delegate" => Action::Delegate { agent: ProgramKey(a.text("agent").unwrap_or_default()), name: name(&a.text("name").unwrap_or_default())?, brief: body(&a.text("brief").unwrap_or_default(), "brief")? },
        "message" => Action::Message { pane: a.pane("pane")?, text: body(&a.text("text").unwrap_or_default(), "text")? },
        "stop" => Action::Stop { pane: a.pane("pane")? },
        "remember" => Action::Remember { text: body(&a.text("text").unwrap_or_default(), "text")? },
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
            Action::Go { space: SpaceRef::Space(id) } => here = of(&id.0),
            Action::Go { space: SpaceRef::Made(n) } => if let Some(Action::OpenSpace { folder, .. }) = actions.get(*n) { here = Some(folder.clone()) },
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
    let mut helpers = scene.helpers;
    for (i, action) in actions.iter().enumerate() {
        let fail = |e: String| format!("action {}: {e}", i + 1);
        // A `$n` must name an action that makes a pane; an id must be on the canvas.
        let there = |r: &Ref| -> Result<(), String> {
            match r {
                Ref::Made(n) => match actions.get(*n) {
                    Some(Action::Open { .. } | Action::Delegate { .. }) => Ok(()),
                    _ => Err(format!("${} made no pane", n + 1)),
                },
                Ref::Pane(PaneId(id)) => {
                    if scene.row(id).is_none() || gone.contains(&id.as_str()) {
                        return Err(format!("no pane \"{id}\". Panes: {}", scene.rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>().join(", ")));
                    }
                    Ok(())
                }
            }
        };
        // Only an agent already on the canvas can be typed into or ended: a shell would run the text.
        let agent = |r: &Ref, verb: &str| -> Result<(), String> {
            there(r).map_err(&fail)?;
            match scene.of(r).map(|row| (&row.kind, row.status.as_deref())) {
                Some((PaneKind::Agent(_), Some("blocked"))) if verb == "message" => Err(fail("that agent is waiting on a prompt: only the user can answer it".into())),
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
                _ => {}
            },
            Action::Close { pane } => {
                there(pane).map_err(fail)?;
                if scene.of(pane).is_some_and(|r| r.kind == PaneKind::Note) { return Err(fail("that pane holds text the user wrote: only they can close it".into())); }
                if let Ref::Pane(PaneId(id)) = pane { gone.push(id); }
            }
            Action::Arrange { .. } => {}
            Action::OpenSpace { folder: dir, .. } => folder(dir)?,
            Action::Go { space } => match space {
                SpaceRef::Made(n) if !matches!(actions.get(*n), Some(Action::OpenSpace { .. })) => return Err(fail(format!("${} opened no space", n + 1))),
                SpaceRef::Space(id) if !scene.spaces.iter().any(|s| s.id == id.0) => return Err(fail(format!("no space \"{}\"", id.0))),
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
            Action::Delegate { agent, .. } => {
                if !scene.agents.iter().any(|a| *a == agent.0) {
                    return Err(fail(format!("agent \"{}\" is not installed. Installed: {}", agent.0, scene.agents.join(", "))));
                }
                helpers += 1;
                if helpers > scene.max_helpers {
                    return Err(fail(format!("{} helpers are the most that run at once (orchestrator.max_helpers): end one first", scene.max_helpers)));
                }
            }
            Action::Message { pane, .. } => agent(pane, "message")?,
            Action::Stop { pane } => {
                agent(pane, "stop")?;
                if let Ref::Pane(PaneId(id)) = pane { gone.push(id); }
            }
            Action::Remember { .. } => {}
        }
    }
    Ok(())
}

impl Action {
    /// What it does to the world, for the confirm policy.
    pub fn effect(&self, scene: &Scene) -> Effect {
        match self {
            Action::Stop { .. } => Effect::Destroys,
            // A terminal's programs end with it; any other pane can be opened again.
            Action::Close { pane } => match scene.of(pane).map(|r| &r.kind) {
                Some(PaneKind::Note | PaneKind::Other(_)) => Effect::Changes,
                Some(PaneKind::Terminal | PaneKind::Agent(_)) | None => Effect::Destroys,
            },
            Action::Set { .. } if self.guarded() => Effect::Destroys,
            Action::Open { .. } | Action::OpenSpace { .. } | Action::Go { .. } | Action::Arrange { .. } | Action::Group { .. } | Action::Wire { .. } | Action::Set { .. }
                | Action::Delegate { .. } | Action::Message { .. } | Action::Remember { .. } => Effect::Changes,
        }
    }

    /// The action's name, as the model and `orchestrator.allow` spell it.
    pub fn verb(&self) -> &'static str {
        match self {
            Action::Open { .. } | Action::OpenSpace { .. } => "open", Action::Go { .. } => "go", Action::Close { .. } => "close", Action::Arrange { .. } => "arrange", Action::Group { .. } => "group",
            Action::Wire { .. } => "wire", Action::Set { .. } => "set", Action::Delegate { .. } => "delegate", Action::Message { .. } => "message",
            Action::Stop { .. } => "stop", Action::Remember { .. } => "remember",
        }
    }

    /// What "Always allow" would name for it.
    pub fn kind(&self) -> String {
        tier::kind(self.verb(), match self { Action::Set { key, .. } => Some(key), _ => None })
    }

    /// A change to a setting that no allowance covers.
    pub fn guarded(&self) -> bool { matches!(self, Action::Set { key, .. } if guarded(key)) }

    /// Whether the user is asked before this runs.
    pub fn asks(&self, scene: &Scene, policy: Confirm, allow: &[Allowed]) -> bool {
        tier::asks(policy, Tier::Orchestrator, self.effect(scene), &self.kind(), self.guarded(), allow)
    }

    /// The action in the words the approval card shows.
    pub fn describe(&self, scene: &Scene) -> String {
        let pane = |r: &Ref| match r {
            Ref::Pane(PaneId(id)) => scene.row(id).map_or_else(|| id.clone(), |row| format!("{} ({id})", row.name)),
            Ref::Made(n) => format!("${}", n + 1),
        };
        match self {
            Action::Open { what: Open::Terminal(None), .. } => "open a terminal".into(),
            Action::Open { what: Open::Terminal(Some(folder)), .. } => format!("open a terminal in {}", folder.display()),
            Action::OpenSpace { folder, .. } => format!("open a space at {}", folder.display()),
            Action::Go { space: SpaceRef::Space(id) } => format!("show space {}", scene.spaces.iter().find(|s| s.id == id.0).map_or(&id.0, |s| &s.name)),
            Action::Go { space: SpaceRef::Made(n) } => format!("show ${}", n + 1),
            Action::Open { what: Open::File(path), .. } => format!("open {path}"),
            Action::Open { what: Open::Browser(url), .. } => format!("open a browser at {url}"),
            Action::Close { pane: p } => format!("close {}", pane(p)),
            Action::Arrange { layout } => format!("arrange the panes ({})", format!("{layout:?}").to_lowercase()),
            Action::Group { panes, name } => format!("group {} as {name}", panes.iter().map(pane).collect::<Vec<_>>().join(", ")),
            Action::Wire { from, to } => format!("wire {} to {}", pane(from), pane(to)),
            Action::Set { key, value } => format!("set {key} to {value}"),
            Action::Delegate { agent, name, brief } => format!("start {} as {name}: {brief}", agent.0),
            Action::Message { pane: p, text } => format!("message {}: {text}", pane(p)),
            Action::Stop { pane: p } => format!("end {}", pane(p)),
            Action::Remember { text } => format!("remember: {text}"),
        }
    }
}

/// The layout before an `arrange`.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub rest: crate::canvas::Rest,
    pub tiled: bool,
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
    Forget(String),
    /// Show the space that was shown before; `None`: Home.
    Go(Option<SpaceId>),
    /// A space the list made stays: nothing the core reports says whether it was used.
    KeepSpace(SpaceId),
}

/// What running needs of the window. Every method does one thing now, or says why not.
pub trait Canvas {
    fn open(&mut self, what: &Open, name: Option<&str>) -> Result<PaneId, String>;
    /// Returns how to open it again, when it can be.
    fn close(&mut self, pane: &PaneId) -> Result<Option<Open>, String>;
    /// Returns the layout from before.
    fn arrange(&mut self, layout: Layout) -> Result<Geometry, String>;
    fn restore(&mut self, geometry: &Geometry) -> Result<(), String>;
    /// Returns the group the pane was in ("" for none).
    fn group(&mut self, pane: &PaneId, name: &str) -> Result<String, String>;
    /// False when they were wired already.
    fn wire(&mut self, a: &PaneId, b: &PaneId) -> Result<bool, String>;
    fn unwire(&mut self, a: &PaneId, b: &PaneId) -> Result<(), String>;
    /// Returns the value from before.
    fn set(&mut self, key: &str, value: &Value) -> Result<Value, String>;
    fn delegate(&mut self, agent: &ProgramKey, name: &str, brief: &str) -> Result<PaneId, String>;
    /// Whether `text` may be typed into the agent now. It does not type: the caller of
    /// [`Run::go`] does, off the UI thread.
    fn message(&mut self, pane: &PaneId, text: &str) -> Result<(), String>;
    fn stop(&mut self, pane: &PaneId) -> Result<(), String>;
    /// The saved line, or `None` when it was known already.
    fn remember(&mut self, text: &str) -> Result<Option<String>, String>;
    fn forget(&mut self, line: &str) -> Result<(), String>;
    /// The space shown; `None`: Home.
    fn shown(&self) -> Option<SpaceId>;
    /// The open space of this folder, if there is one.
    fn space_at(&self, folder: &Path) -> Option<SpaceId>;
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
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// For the model: what ran, what failed and what did not run.
    pub text: String,
    pub ok: bool,
    /// The muted chat line, "Opened terminal, started Codex on fix-12".
    pub line: String,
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
struct Done {
    made: Option<Made>,
    reverse: Vec<Reverse>,
    words: String,
}

/// What one action came to: done, or a message the caller still has to type.
enum Applied {
    Done(Done),
    Type(PaneId, String),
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

fn apply(action: &Action, made: &[Option<Made>], canvas: &mut dyn Canvas) -> Result<Applied, String> {
    let resolve = |r: &Ref| resolve(r, made);
    let done = |words: String, reverse: Option<Reverse>| Ok(Applied::Done(Done { made: None, reverse: reverse.into_iter().collect(), words }));
    match action {
        Action::Open { what, name } => {
            let pane = canvas.open(what, name.as_deref())?;
            let words = match what { Open::Terminal(_) => "opened a terminal".into(), Open::File(path) => format!("opened {path}"), Open::Browser(_) => "opened a browser".into() };
            Ok(Applied::Done(Done { reverse: vec![Reverse::Close(pane.clone())], made: Some(Made::Pane(pane)), words }))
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
            Ok(Applied::Done(Done { made: Some(Made::Space(space, terminal)), reverse, words }))
        }
        Action::Go { space } => {
            let space = match space {
                SpaceRef::Space(id) => id.clone(),
                SpaceRef::Made(n) => match made.get(*n) {
                    Some(Some(Made::Space(id, _))) => id.clone(),
                    _ => return Err(format!("${} opened no space", n + 1)),
                },
            };
            let from = canvas.shown();
            canvas.go(Some(&space))?;
            done(format!("went to {}", canvas.space_label(&space)), (from.as_ref() != Some(&space)).then(|| Reverse::Go(from)))
        }
        Action::Close { pane } => {
            let id = resolve(pane)?;
            let label = canvas.label(&id);
            let again = canvas.close(&id)?;
            done(format!("closed {label}"), again.map(Reverse::Reopen))
        }
        Action::Arrange { layout } => {
            let before = canvas.arrange(*layout)?;
            done(if *layout == Layout::Tile { "tiled the canvas" } else { "arranged the canvas" }.into(), Some(Reverse::Restore(before)))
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
            Ok(Applied::Done(Done { made: None, reverse, words: format!("grouped {} panes as {name}", ids.len()) }))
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
        Action::Delegate { agent, name, brief } => {
            let pane = canvas.delegate(agent, name, brief)?;
            let label = crate::programs::saved_program(agent)["name"].as_str().unwrap_or(&agent.0).to_owned();
            Ok(Applied::Done(Done { reverse: vec![Reverse::Close(pane.clone())], made: Some(Made::Pane(pane)), words: format!("started {label} on {name}") }))
        }
        Action::Message { pane, text } => {
            let id = resolve(pane)?;
            canvas.message(&id, text)?;
            Ok(Applied::Type(id, text.clone()))
        }
        Action::Stop { pane } => {
            let id = resolve(pane)?;
            let label = canvas.label(&id);
            canvas.stop(&id)?;
            done(format!("ended {label}"), None)
        }
        Action::Remember { text } => {
            let saved = canvas.remember(text)?;
            done("remembered that".into(), saved.map(Reverse::Forget))
        }
    }
}

fn sentence(words: &[String]) -> String {
    let joined = words.join(", ");
    let mut chars = joined.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// A checked list as it runs, in order; the first failure stops it. [`Run::go`] does actions until
/// a message has to be typed, the caller types it and hands the result to [`Run::sent`]: nothing
/// after a message runs before it is known to have arrived.
pub struct Run {
    actions: Vec<Action>,
    /// One per action done: what it made.
    made: Vec<Option<Made>>,
    undo: Vec<Reverse>,
    words: Vec<String>,
    report: Vec<String>,
    failed: bool,
    steps: Vec<Step>,
    /// When the action now running began.
    began: std::time::Instant,
}

impl Run {
    pub fn new(actions: Vec<Action>) -> Self {
        Self { actions, made: vec![], undo: vec![], words: vec![], report: vec![], failed: false, steps: vec![], began: std::time::Instant::now() }
    }

    /// The next message to type, or `None` when the list is over.
    pub fn go(&mut self, canvas: &mut dyn Canvas) -> Option<(PaneId, String)> {
        while !self.failed && self.made.len() < self.actions.len() {
            self.began = std::time::Instant::now();
            match apply(&self.actions[self.made.len()], &self.made, canvas) {
                Ok(Applied::Done(done)) => self.done(done),
                Ok(Applied::Type(pane, text)) => return Some((pane, text)),
                Err(e) => self.fail(&e),
            }
        }
        None
    }

    /// Whether the message [`Run::go`] returned arrived.
    pub fn sent(&mut self, canvas: &dyn Canvas, result: Result<(), String>) {
        let Some(Action::Message { pane, .. }) = self.actions.get(self.made.len()) else { return };
        match result.and_then(|()| resolve(pane, &self.made)) {
            Ok(id) => self.done(Done { made: None, reverse: vec![], words: format!("messaged {}", canvas.label(&id)) }),
            Err(e) => self.fail(&e),
        }
    }

    /// The user stopped the turn: what is left does not run.
    pub fn stop(&mut self) {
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
    }

    fn fail(&mut self, error: &str) {
        self.step(Some(error));
        let i = self.made.len();
        let verb = self.actions[i].verb();
        self.report.push(format!("{}. {verb}: failed: {error}", i + 1));
        let rest: Vec<String> = self.actions.iter().enumerate().skip(i + 1).map(|(n, a)| format!("{}. {}", n + 1, a.verb())).collect();
        if !rest.is_empty() { self.report.push(format!("Not run: {}", rest.join(", "))); }
        self.words.push(format!("{verb} failed"));
        self.failed = true;
    }

    pub fn outcome(self) -> Outcome {
        Outcome { text: self.report.join("\n"), ok: !self.failed, line: sentence(&self.words), undo: self.undo, steps: self.steps }
    }
}

/// Takes a run back, newest first. A reverse whose pane is gone is skipped; the returned lines
/// say what was not undone.
pub fn undo(reverses: &[Reverse], canvas: &mut dyn Canvas) -> Vec<String> {
    let mut skipped = vec![];
    for reverse in reverses.iter().rev() {
        let gone = |pane: &PaneId| Err(format!("{} is gone", pane.0));
        let result = match reverse {
            Reverse::Close(p) if !canvas.exists(p) => gone(p),
            Reverse::Group(p, _) if !canvas.exists(p) => gone(p),
            Reverse::Unwire(a, _) if !canvas.exists(a) => gone(a),
            Reverse::Unwire(_, b) if !canvas.exists(b) => gone(b),
            Reverse::Close(p) => canvas.close(p).map(drop),
            Reverse::Reopen(what) => canvas.open(what, None).map(drop),
            Reverse::Restore(geometry) => canvas.restore(geometry),
            Reverse::Group(p, old) => canvas.group(p, old).map(drop),
            Reverse::Unwire(a, b) => canvas.unwire(a, b),
            Reverse::Set(key, old) => canvas.set(key, old).map(drop),
            Reverse::Forget(line) => canvas.forget(line),
            Reverse::Go(space) => canvas.go(space.as_ref()),
            Reverse::KeepSpace(space) => Err(format!("space {} was kept: close it yourself if you do not need it", canvas.space_label(space))),
        };
        if let Err(e) = result { skipped.push(e); }
    }
    skipped
}

#[cfg(test)]
#[path = "act_tests.rs"]
mod tests;
