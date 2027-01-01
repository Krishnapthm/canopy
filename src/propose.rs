//! `app.propose`: changes an agent asks the user to make to Canopy (settings, keys, themes,
//! layouts, mods). This file parses and checks a proposal, shows it as rows and writes it;
//! src/window/canvas_view/propose.rs asks the user. Only the bytes that were shown are written, and
//! only while everything they replace is unchanged.

use crate::settings;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const MAX_CHANGES: usize = 20;
/// The most a whole proposal may hold.
pub const MAX_BYTES: usize = 256 * 1024;
const MAX_LINE: usize = 4000;
// shortcut: the card draws every diff row, so a proposal shows at most this many. Virtualize the
// list to raise it.
const MAX_ROWS: usize = 4000;
/// How many applied proposals can still be undone.
const KEEP: usize = 20;
/// The manifest that would give a mod's files more than a check allows.
const MANIFEST: &str = "gpui-shell.json";

/// Characters that hide or reorder what is around them: never shown as they are.
pub fn hidden(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t')
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

/// Canopy's own folder and config.toml.
pub struct Home {
    pub dir: PathBuf,
    pub config: PathBuf,
}

impl Home {
    pub fn app() -> Self { Self { dir: crate::mods::app_dir(), config: settings::path() } }
}

/// A file a proposal may write, relative to Canopy's folder: `themes/x.json`, `layouts/x.json`,
/// `drawings/x.json` or `mods/<name>/<file>`, never a shipped one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProposedFile(String);

impl TryFrom<String> for ProposedFile {
    type Error = String;
    fn try_from(path: String) -> Result<Self, String> {
        let refuse = |why: &str| Err(format!("{path:?}: {why}"));
        let parts: Vec<&str> = path.split('/').collect();
        let plain = |p: &&str| !p.is_empty() && !p.starts_with('.') && p.len() <= 100 && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if !parts.iter().all(plain) {
            return refuse("a path is relative to Canopy's folder, its names letters, digits, . _ or -, none starting with a dot");
        }
        match parts.as_slice() {
            [folder @ ("themes" | "layouts" | "drawings"), file] => {
                let Some(name) = file.strip_suffix(".json").filter(|n| crate::mods::valid_name(n)) else { return refuse("a theme, layout or drawing is <name>.json") };
                if *folder == "themes" && settings::PRESETS.iter().any(|p| p.eq_ignore_ascii_case(name)) { return refuse("that is a built-in theme: use another name"); }
                if *folder == "drawings" && crate::drawing::Name::try_from(name.to_owned())?.shipped() { return refuse("that is a shipped drawing: use another name"); }
                if *folder == "layouts" && crate::window::shipped_layouts().iter().any(|l| l.eq_ignore_ascii_case(name)) { return refuse("that is a shipped layout, replaced on start: use another name"); }
            }
            ["mods", name, file, rest @ ..] => {
                if !crate::mods::valid_name(name) { return refuse("a mod's name uses letters, digits, - or _"); }
                if crate::mods::shipped(name) { return refuse("that is a shipped mod, replaced on start: use another name (canopy do mod.clone copies it)"); }
                if std::iter::once(file).chain(rest).any(|p| p.eq_ignore_ascii_case(MANIFEST)) { return refuse("a proposal may not hold that manifest"); }
            }
            _ => return refuse("only themes/<name>.json, layouts/<name>.json, drawings/<name>.json and mods/<name>/<file> can be proposed"),
        }
        Ok(Self(path))
    }
}

impl From<ProposedFile> for String {
    fn from(file: ProposedFile) -> String { file.0 }
}

impl ProposedFile {
    pub fn path(&self) -> &str { &self.0 }
    pub fn mod_name(&self) -> Option<&str> { self.0.strip_prefix("mods/")?.split('/').next() }

    /// Where it is, refused when a symlink stands anywhere below Canopy's folder.
    fn under(&self, dir: &Path) -> Result<PathBuf, String> {
        let mut at = dir.to_owned();
        for part in self.0.split('/') {
            at.push(part);
            if at.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
                return Err(format!("{}: a symlink is in the way, and a proposal does not write through one", self.0));
            }
        }
        Ok(at)
    }
}

/// One change as asked for.
#[derive(Debug)]
enum Change {
    /// A setting by `section.name`; `null` puts its default back.
    Set { key: String, value: Value },
    /// One key in a `[keys.<section>]` table; `None` removes the user's override.
    Key { section: String, keys: String, action: Option<Value> },
    /// A file's new text; `None` deletes it.
    File { file: ProposedFile, text: Option<String> },
}

#[derive(Debug)]
pub struct Proposal {
    pub title: String,
    pub why: String,
    changes: Vec<Change>,
}

/// What one step writes to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Setting(String),
    Key { section: String, keys: String },
    File(ProposedFile),
}

impl Target {
    /// What the card and Always allow call it.
    pub fn name(&self) -> String {
        match self {
            Self::Setting(key) => key.clone(),
            Self::Key { section, keys } => format!("keys.{section}.{keys}"),
            Self::File(file) => file.path().to_owned(),
        }
    }
}

/// One thing to change: what it holds now and what it will hold, `None` where it is not there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub target: Target,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

/// config.toml's text before and after, `None` when there is no file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigTexts {
    pub before: Option<String>,
    pub after: Option<String>,
}

/// `args` of `app.propose` as a proposal, or everything that is wrong with it.
pub fn parse(args: &Value, mods: &Path) -> Result<Proposal, Vec<String>> {
    let mut problems = vec![];
    let mut text = |name: &str, max: usize| {
        let given = args[name].as_str().unwrap_or_default().trim();
        if given.is_empty() { problems.push(format!("{name} is missing")); }
        if given.chars().count() > max { problems.push(format!("{name} is over {max} characters")); }
        given.chars().map(|c| if hidden(c) { ' ' } else { c }).collect::<String>()
    };
    let (title, why) = (text("title", 80), text("why", 600));
    let list = args["changes"].as_array().map(Vec::as_slice).unwrap_or_default();
    if list.is_empty() || list.len() > MAX_CHANGES { problems.push(format!("changes holds 1 to {MAX_CHANGES} changes, not {}", list.len())); }
    let size = args.to_string().len();
    if size > MAX_BYTES { return Err(vec![format!("the proposal is {size} bytes, over the {MAX_BYTES} allowed")]); }
    // Mods this proposal writes: a key may name their commands.
    let proposed: Vec<&str> = list.iter().filter_map(|c| c["file"].as_str()?.strip_prefix("mods/")?.split('/').next()).collect();
    let has_mod = |name: &str| proposed.contains(&name) || mods.join(name).is_dir();
    let mut changes = vec![];
    for (i, change) in list.iter().take(MAX_CHANGES).enumerate() {
        match parse_change(change, &has_mod) {
            Ok(change) => changes.push(change),
            Err(e) => problems.push(format!("change {}: {e}", i + 1)),
        }
    }
    if problems.is_empty() { Ok(Proposal { title, why, changes }) } else { Err(problems) }
}

fn parse_change(change: &Value, has_mod: &dyn Fn(&str) -> bool) -> Result<Change, String> {
    let fields = change.as_object().ok_or("a change is an object")?;
    let only = |allowed: &[&str]| match fields.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("unknown field {k:?}; this change takes {}", allowed.join(", "))),
        None => Ok(()),
    };
    if fields.contains_key("set") {
        only(&["set", "value"])?;
        let name = change["set"].as_str().ok_or("set is a setting's section.name")?;
        let key = settings::dotted(name).ok_or_else(|| format!("no setting {name:?} (canopy config lists them)"))?;
        if crate::orchestrator::never_set(&key) { return Err(format!("only the user can change {key}")); }
        let value = fields.get("value").ok_or("set needs value (null puts the default back)")?.clone();
        if !value.is_null() { settings::check_setting(&key, &value)?; }
        return Ok(Change::Set { key, value });
    }
    if fields.contains_key("key") {
        only(&["key", "command", "args", "section"])?;
        let keys = stroke(change["key"].as_str().unwrap_or_default())?;
        let section = change["section"].as_str().unwrap_or("global").to_owned();
        crate::keys::section(&section)?;
        let command = fields.get("command").ok_or("key needs command (\"\" unbinds it, null puts the shipped binding back)")?;
        let action = action(command, &change["args"], has_mod)?;
        return Ok(Change::Key { section, keys, action });
    }
    if fields.contains_key("file") {
        only(&["file", "text", "delete"])?;
        let file = ProposedFile::try_from(change["file"].as_str().unwrap_or_default().to_owned())?;
        let text = match (change["text"].as_str(), change["delete"] == true) {
            (Some(text), false) => Some(text.to_owned()),
            (None, true) => None,
            _ => return Err(format!("{}: give text, or delete: true", file.path())),
        };
        if let Some(text) = &text { check_text(&file, text)?; }
        return Ok(Change::File { file, text });
    }
    Err("a change is {set, value}, {key, command} or {file, text}".into())
}

fn check_text(file: &ProposedFile, text: &str) -> Result<(), String> {
    let path = file.path();
    if let Some(c) = text.chars().find(|c| hidden(*c)) {
        return Err(format!("{path}: the text holds U+{:04X}, which the user could not see (use \\n line endings, and escapes for such characters)", u32::from(c)));
    }
    if text.split('\n').any(|l| l.chars().count() > MAX_LINE) { return Err(format!("{path}: a line is over {MAX_LINE} characters, more than the user can be shown")); }
    if let Some(name) = path.strip_prefix("themes/").and_then(|p| p.strip_suffix(".json")) {
        settings::check_theme(name, text)?;
    } else if path.starts_with("drawings/") {
        crate::drawing::parse(text).map_err(|problems| format!("{path}: {}", problems.join("; ")))?;
    } else if path.starts_with("layouts/") {
        serde_json::from_str::<crate::layout::Node>(text).map_err(|e| format!("{path}: {e}"))?;
    } else if path.ends_with(".json") {
        serde_json::from_str::<Value>(text).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(())
}

/// `Cmd+Shift+J` or `ctrl-b c` as keys are written in config.toml.
fn stroke(written: &str) -> Result<String, String> {
    let bad = || format!("{written:?} is not a key: write it as cmd-shift-j, chords separated by a space");
    let chords: Vec<String> = written.split_whitespace().map(|chord| {
        let chord = chord.to_lowercase();
        let dashed = match chord.strip_suffix("++") { Some(rest) => format!("{}-+", rest.replace('+', "-")), None if chord == "+" => chord, None => chord.replace('+', "-") };
        let parsed = gpui::Keystroke::parse(&dashed).map_err(|_| bad())?;
        let key = parsed.key.as_str();
        let named = matches!(key, "enter" | "escape" | "space" | "tab" | "backspace" | "delete" | "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" | "insert")
            || key.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=35).contains(&n)));
        if key.chars().count() != 1 && !named { return Err(bad()); }
        let canonical = parsed.unparse();
        if canonical == crate::keys::ESCAPE_HATCH { return Err(format!("{canonical} is reserved for resetting Canopy")); }
        Ok(canonical)
    }).collect::<Result<_, String>>()?;
    if chords.is_empty() { return Err(bad()); }
    Ok(chords.join(" "))
}

/// What a key is bound to, as config.toml holds it.
fn action(command: &Value, args: &Value, has_mod: &dyn Fn(&str) -> bool) -> Result<Option<Value>, String> {
    if command.is_null() { return Ok(None); }
    let command = command.as_str().ok_or("command is a text")?;
    if !args.is_null() {
        let value = json!({"command": command, "args": args});
        let map = value.as_object().cloned().unwrap_or_default();
        let (name, _) = crate::keys::CommandBinding { value: map }.command()?;
        return runs_nothing_else(&name).map(|()| Some(value));
    }
    if command.is_empty() || command == "terminal" || command.starts_with("send:") { return Ok(Some(json!(command))); }
    let name = command.split_once(':').map_or(command, |(n, _)| n);
    runs_nothing_else(name)?;
    let known = crate::commands::find(name).is_some() || name.split_once('.').is_some_and(|(m, c)| !c.is_empty() && crate::mods::valid_name(m) && has_mod(m));
    if known { Ok(Some(json!(command))) } else { Err(format!("unknown command {command:?} (canopy commands lists them)")) }
}

fn runs_nothing_else(name: &str) -> Result<(), String> {
    if name == "orchestrator.run" { Err("orchestrator.run answers the user's questions and cannot be bound".into()) } else { Ok(()) }
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| format!("{}: it is not text", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// A setting or key as config.toml's `text` holds it, `None` when the file does not set it.
fn in_config(text: Option<&str>, target: &Target) -> Result<Option<Value>, String> {
    let root = crate::config::parse(text.unwrap_or_default())?;
    Ok(match target {
        Target::Setting(key) => crate::config::settings(&root).get(settings::find_spec(key)?.key).cloned(),
        Target::Key { section, keys } => root.get("keys").and_then(|k| k.get(section)).and_then(|s| s.get(keys)).cloned(),
        Target::File(_) => None,
    })
}

/// `text` with one setting or key holding `value`.
fn put_config(text: &str, target: &Target, value: Option<&Value>) -> Result<String, String> {
    match target {
        Target::Setting(key) => crate::config::with_setting(text, settings::find_spec(key)?.key, value.unwrap_or(&Value::Null)),
        Target::Key { section, keys } => crate::config::with_key(text, section, keys, value),
        Target::File(_) => Ok(text.to_owned()),
    }
}

impl Proposal {
    /// The mods whose files it writes.
    pub fn mods(&self) -> Vec<String> {
        let mut out: Vec<String> = self.changes.iter().filter_map(|c| match c { Change::File { file, .. } => file.mod_name().map(str::to_owned), Change::Set { .. } | Change::Key { .. } => None }).collect();
        out.sort();
        out.dedup();
        out
    }

    /// The commands its key changes bind, with their arguments.
    pub fn bound(&self) -> Vec<(String, Value)> {
        self.changes.iter().filter_map(|c| {
            let Change::Key { action: Some(action), .. } = c else { return None };
            match action.as_str() {
                Some(text) => text.split_once(':').map(|(name, arg)| {
                    let first = crate::commands::find(name).and_then(|c| c.args.first()).map_or("name", |a| a.name);
                    (name.to_owned(), json!({ first: arg }))
                }),
                None => Some((action["command"].as_str()?.to_owned(), action["args"].clone())),
            }
        }).collect()
    }

    /// The layout files it writes.
    pub fn layouts(&self) -> Vec<Value> {
        self.changes.iter().filter_map(|c| match c {
            Change::File { file, text: Some(text) } if file.path().starts_with("layouts/") => serde_json::from_str(text).ok(),
            Change::File { .. } | Change::Set { .. } | Change::Key { .. } => None,
        }).collect()
    }

    /// Writes each changed mod whole, as it would be, under `proposals/check` and hands it to
    /// `check`: what `canopy check` says about it, before the user sees anything.
    pub fn check_mods(&self, home: &Home, check: &dyn Fn(&Path) -> Result<(), String>) -> Result<(), Vec<String>> {
        let mut problems = vec![];
        for name in self.mods() {
            if let Err(e) = self.check_mod(home, &name, check) { problems.push(format!("mods/{name}: {e}")); }
        }
        if problems.is_empty() { Ok(()) } else { Err(problems) }
    }

    fn check_mod(&self, home: &Home, name: &str, check: &dyn Fn(&Path) -> Result<(), String>) -> Result<(), String> {
        let io = |e: std::io::Error| e.to_string();
        let scratch = home.dir.join("proposals/check");
        std::fs::create_dir_all(&scratch).map_err(io)?;
        // A few fixed places: the runtime keeps a store per folder it checks.
        let slot = (0..16).map(|i| scratch.join(i.to_string())).find(|p| std::fs::create_dir(p).is_ok()).ok_or("too many checks at once")?;
        let dir = slot.join(name);
        let result = (|| {
            copy_files(&home.dir.join("mods").join(name), &dir).map_err(io)?;
            for change in &self.changes {
                let Change::File { file, text } = change else { continue };
                if file.mod_name() != Some(name) { continue; }
                let path = slot.join(file.path().strip_prefix("mods/").unwrap_or_default());
                match text {
                    Some(text) => {
                        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(io)?; }
                        std::fs::write(path, text).map_err(io)?;
                    }
                    None => { let _ = std::fs::remove_file(path); }
                }
            }
            // Deleted whole: nothing to load.
            if !has_files(&dir) { return Ok(()); }
            if !dir.join("main.js").is_file() { return Err("a mod needs main.js".into()); }
            check(&dir)
        })();
        let _ = std::fs::remove_dir_all(&slot);
        result
    }

    /// Reads what each change replaces and works out what it will hold.
    pub fn prepare(&self, home: &Home) -> Result<Prepared, Vec<String>> {
        let mut problems = vec![];
        let config = read(&home.config).map_err(|e| vec![e])?;
        let base = config.clone().unwrap_or_else(crate::config::template);
        let mut next = base.clone();
        let mut steps = vec![];
        let mut seen = std::collections::HashSet::new();
        for change in &self.changes {
            let target = match change {
                Change::Set { key, .. } => Target::Setting(key.clone()),
                // The same key may be written another way in the file already.
                Change::Key { section, keys, .. } => Target::Key { section: section.clone(), keys: existing_key(&base, section, keys) },
                Change::File { file, .. } => Target::File(file.clone()),
            };
            if !seen.insert(target.name().to_lowercase()) {
                problems.push(format!("{} is changed twice", target.name()));
                continue;
            }
            let step = (|| -> Result<Step, String> {
                let (before, after) = match change {
                    Change::Set { value, .. } => {
                        next = put_config(&next, &target, Some(value))?;
                        (in_config(config.as_deref(), &target)?, in_config(Some(&next), &target)?)
                    }
                    Change::Key { action, .. } => {
                        next = put_config(&next, &target, action.as_ref())?;
                        (in_config(config.as_deref(), &target)?, in_config(Some(&next), &target)?)
                    }
                    Change::File { file, text } => (read(&file.under(&home.dir)?)?.map(Value::String), text.clone().map(Value::String)),
                };
                if before == after { return Err(format!("{} already is that: it changes nothing", target.name())); }
                Ok(Step { target: target.clone(), before, after })
            })();
            match step {
                Ok(step) => steps.push(step),
                Err(e) => problems.push(e),
            }
        }
        if next != base && let Err(e) = settings::parse_person(&next) { problems.push(e); }
        let config = (next != base).then(|| ConfigTexts { before: config, after: Some(next) });
        let prepared = Prepared { steps, config };
        let rows: usize = prepared.steps.iter().filter(|s| matches!(s.target, Target::File(_))).map(|s| diff(s).1).sum();
        if rows > MAX_ROWS { problems.push(format!("the diffs come to {rows} lines, over the {MAX_ROWS} the user can be shown: propose it in parts")); }
        if problems.is_empty() { Ok(prepared) } else { Err(problems) }
    }
}

/// The spelling `[keys.<section>]` already uses for the same keys, else `keys`.
fn existing_key(text: &str, section: &str, keys: &str) -> String {
    let written = crate::config::parse(text).ok().and_then(|root| root.get("keys")?.get(section)?.as_object().cloned());
    written.and_then(|table| table.keys().find(|k| stroke(k).is_ok_and(|s| s == keys)).cloned()).unwrap_or_else(|| keys.to_owned())
}

fn copy_files(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    let entries = match std::fs::read_dir(from) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        let to = to.join(entry.file_name());
        if entry.file_name().eq_ignore_ascii_case(MANIFEST) { continue; }
        if kind.is_dir() { copy_files(&entry.path(), &to)?; } else if kind.is_file() { std::fs::copy(entry.path(), to)?; }
    }
    Ok(())
}

fn has_files(dir: &Path) -> bool {
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| !e.path().is_dir() || has_files(&e.path()))
}

/// A checked proposal and everything it will write.
pub struct Prepared {
    pub steps: Vec<Step>,
    config: Option<ConfigTexts>,
}

impl Prepared {
    pub fn has_mod(&self) -> bool {
        self.steps.iter().any(|s| matches!(&s.target, Target::File(f) if f.mod_name().is_some()))
    }

    /// What Always allow would remember for it: none when it holds a mod, a guarded setting or a
    /// key the user set, which are asked about every time.
    pub fn allowable(&self) -> Option<Vec<String>> {
        let shipped: Value = serde_json::from_str(crate::keys::DEFAULTS).unwrap_or_default();
        self.steps.iter().map(|step| match &step.target {
            Target::Setting(key) => (!crate::orchestrator::guarded(key)).then(|| key.clone()),
            Target::Key { section, keys } => {
                let users = step.before.as_ref().is_some_and(|b| shipped[section].get(keys) != Some(b));
                // With the action, so another one on the same key asks again.
                let action = step.after.as_ref().map_or_else(|| "default".to_owned(), Value::to_string);
                (!users).then(|| format!("{}={action}", step.target.name()))
            }
            Target::File(file) => file.mod_name().is_none().then(|| file.path().to_owned()),
        }).collect()
    }

    /// One row of the card per change: its name, then the old and new value or a line diff.
    pub fn rows(&self) -> Vec<Value> {
        let shipped: Value = serde_json::from_str(crate::keys::DEFAULTS).unwrap_or_default();
        let defaults = serde_json::to_value(settings::Person::default()).unwrap_or_default();
        self.steps.iter().map(|step| match &step.target {
            Target::Setting(key) => {
                let default = settings::find_spec(key).ok().and_then(|spec| defaults.get(spec.key)).cloned().unwrap_or_default();
                let said = |v: &Option<Value>| v.as_ref().map_or_else(|| format!("{} (default)", shown(&default)), shown);
                json!({"title": key, "note": format!("{} \u{2192} {}", said(&step.before), said(&step.after))})
            }
            Target::Key { section, keys } => {
                let said = |mine: &Option<Value>| match mine.as_ref().or_else(|| shipped[section].get(keys)) {
                    None => "not bound".to_owned(),
                    Some(v) if v == "" => "unbound".to_owned(),
                    Some(v) => shown(v),
                };
                json!({"title": format!("key {} ({section})", crate::keys::pretty(keys)), "note": format!("{} \u{2192} {}", said(&step.before), said(&step.after))})
            }
            Target::File(file) => {
                let what = match (&step.before, &step.after) { (None, _) => "new file", (_, None) => "deleted", _ => "changed" };
                let mut row = json!({"title": format!("{} ({what})", file.path()), "diff": diff(step).0});
                let text = |v: &Option<Value>| v.as_ref().and_then(Value::as_str).map(str::to_owned);
                if let (Some(old), Some(new)) = (text(&step.before), text(&step.after)) {
                    if old.trim_end_matches('\n') == new.trim_end_matches('\n') { row["note"] = json!("only the newlines at the end change"); }
                    if old.contains('\r') { row["note"] = json!("the file now has Windows line endings; the new text does not"); }
                }
                row
            }
        }).collect()
    }

    /// Writes it all, and returns what undoes it.
    pub fn apply(self, home: &Home) -> Result<(Vec<Step>, Option<ConfigTexts>), String> {
        let config = swap(home, &self.steps, self.config.as_ref())?;
        Ok((self.steps, config))
    }
}

/// A value as the card shows it: JSON, with anything invisible spelled out.
fn shown(value: &Value) -> String {
    // A whole number is `24` in config.toml, not `24.0`.
    let text = match value.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 1e15) { Some(n) => n.to_string(), None => value.to_string() };
    text.chars().map(|c| if hidden(c) { c.escape_unicode().to_string() } else { c.to_string() }).collect()
}

fn diff(step: &Step) -> (String, usize) {
    let text = |v: &Option<Value>| v.as_ref().and_then(Value::as_str).unwrap_or_default().to_owned();
    unified(&text(&step.before), &text(&step.after))
}

/// A unified diff with three lines of context, and how many lines it shows.
fn unified(old: &str, new: &str) -> (String, usize) {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (am, bm) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut ops: Vec<(char, &str)> = a[..head].iter().map(|l| (' ', *l)).collect();
    // shortcut: past this the middle is shown as all old lines, then all new ones.
    if (am.len() + 1).saturating_mul(bm.len() + 1) <= 4_000_000 {
        let width = bm.len() + 1;
        // The longest common run of lines from (i, j) to the end.
        let mut common = vec![0u32; (am.len() + 1) * width];
        for i in (0..am.len()).rev() {
            for j in (0..bm.len()).rev() {
                common[i * width + j] = if am[i] == bm[j] { common[(i + 1) * width + j + 1] + 1 } else { common[(i + 1) * width + j].max(common[i * width + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < am.len() || j < bm.len() {
            if i < am.len() && j < bm.len() && am[i] == bm[j] {
                ops.push((' ', am[i]));
                (i, j) = (i + 1, j + 1);
            } else if i < am.len() && (j == bm.len() || common[(i + 1) * width + j] >= common[i * width + j + 1]) {
                ops.push(('-', am[i]));
                i += 1;
            } else {
                ops.push(('+', bm[j]));
                j += 1;
            }
        }
    } else {
        ops.extend(am.iter().map(|l| ('-', *l)));
        ops.extend(bm.iter().map(|l| ('+', *l)));
    }
    ops.extend(a[a.len() - tail..].iter().map(|l| (' ', *l)));
    let mut hunks: Vec<std::ops::Range<usize>> = vec![];
    for (at, _) in ops.iter().enumerate().filter(|(_, (mark, _))| *mark != ' ') {
        let (from, to) = (at.saturating_sub(3), (at + 4).min(ops.len()));
        match hunks.last_mut() {
            Some(last) if from <= last.end => last.end = to,
            _ => hunks.push(from..to),
        }
    }
    let (mut out, mut rows) = (String::new(), 0);
    for hunk in hunks {
        let at = |skip: char| 1 + ops[..hunk.start].iter().filter(|(m, _)| *m != skip).count();
        let count = |skip: char| ops[hunk.clone()].iter().filter(|(m, _)| *m != skip).count();
        out.push_str(&format!("@@ -{},{} +{},{} @@\n", at('+'), count('+'), at('-'), count('-')));
        for (mark, line) in &ops[hunk] {
            out.push(*mark);
            out.push_str(line.strip_suffix('\n').unwrap_or(line));
            out.push('\n');
            rows += 1;
        }
    }
    (out, rows)
}

/// Writes one file, or removes it with the folders that leaves empty, below `dir`.
fn write(home: &Home, path: &Path, text: Option<&str>) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    match text {
        Some(text) => {
            if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(failed)?; }
            crate::persist::write_atomic(path, text).map_err(failed)
        }
        None => {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(failed(e)),
                _ => {}
            }
            let top = |dir: &Path| dir.parent() == Some(home.dir.as_path()) || dir == home.dir;
            let mut at = path.parent();
            while let Some(dir) = at.filter(|d| d.starts_with(&home.dir) && !top(d) && std::fs::remove_dir(d).is_ok()) { at = dir.parent(); }
            Ok(())
        }
    }
}

/// Makes every step hold its `after`, only while each still holds its `before`; a failed write puts
/// back what was written. `exact` is config.toml's whole text to write instead of an edit, when the
/// file still is its `before`.
fn swap(home: &Home, steps: &[Step], exact: Option<&ConfigTexts>) -> Result<Option<ConfigTexts>, String> {
    let changed = |target: &Target| format!("{} changed since this was proposed, so nothing was written: propose it again", target.name());
    let config = read(&home.config)?;
    let mut next = config.clone().unwrap_or_else(crate::config::template);
    let mut configured = false;
    // What to write, what is there now (to put back) and where.
    let mut writes: Vec<(PathBuf, Option<String>, Option<String>)> = vec![];
    for step in steps {
        match &step.target {
            Target::Setting(_) | Target::Key { .. } => {
                if in_config(config.as_deref(), &step.target)? != step.before { return Err(changed(&step.target)); }
                next = put_config(&next, &step.target, step.after.as_ref())?;
                configured = true;
            }
            Target::File(file) => {
                let path = file.under(&home.dir)?;
                let now = read(&path)?;
                if now.as_deref() != step.before.as_ref().and_then(Value::as_str) { return Err(changed(&step.target)); }
                writes.push((path, now, step.after.as_ref().and_then(Value::as_str).map(str::to_owned)));
            }
        }
    }
    let mut texts = None;
    if configured {
        let after = match exact.filter(|e| e.before == config) {
            Some(exact) => exact.after.clone(),
            None => Some(next),
        };
        settings::parse_person(after.as_deref().unwrap_or_default())?;
        texts = Some(ConfigTexts { before: config.clone(), after: after.clone() });
        writes.insert(0, (home.config.clone(), config, after));
    }
    for (i, (path, _, new)) in writes.iter().enumerate() {
        if let Err(error) = write(home, path, new.as_deref()) {
            let stuck: Vec<String> = writes[..i].iter().rev().filter_map(|(path, old, _)| write(home, path, old.as_deref()).err()).collect();
            return Err(match stuck.is_empty() {
                true => format!("{error}; nothing was changed"),
                false => format!("{error}; and putting back failed: {}", stuck.join("; ")),
            });
        }
    }
    Ok(texts)
}

/// One applied proposal, kept in `proposals/` so it can be undone, after a restart too.
#[derive(Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    /// `program@folder` of the agent that proposed it.
    pub agent: Option<String>,
    pub title: String,
    pub steps: Vec<Step>,
    pub config: Option<ConfigTexts>,
}

impl Record {
    pub fn has_mod(&self) -> bool {
        self.steps.iter().any(|s| matches!(&s.target, Target::File(f) if f.mod_name().is_some()))
    }

    fn file(home: &Home, id: &str) -> Result<PathBuf, String> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) { return Err(format!("no proposal {id:?} to undo")); }
        Ok(home.dir.join("proposals").join(format!("{id}.json")))
    }

    /// An id no kept record has: the time in milliseconds.
    pub fn new_id(home: &Home) -> String {
        let mut at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        while Self::file(home, &at.to_string()).is_ok_and(|p| p.exists()) { at += 1; }
        at.to_string()
    }

    pub fn save(&self, home: &Home) -> Result<(), String> {
        let path = Self::file(home, &self.id)?;
        let dir = home.dir.join("proposals");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        crate::persist::write_atomic(&path, serde_json::to_vec(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let mut kept: Vec<PathBuf> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
        kept.sort();
        for old in kept.iter().take(kept.len().saturating_sub(KEEP)) { let _ = std::fs::remove_file(old); }
        Ok(())
    }

    pub fn load(home: &Home, id: &str) -> Result<Self, String> {
        let text = read(&Self::file(home, id)?)?.ok_or_else(|| format!("no proposal {id:?} to undo: the last {KEEP} are kept"))?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    /// Puts back what was there, only while everything still is what was applied.
    pub fn undo(&self, home: &Home) -> Result<(), String> {
        let back: Vec<Step> = self.steps.iter().map(|s| Step { target: s.target.clone(), before: s.after.clone(), after: s.before.clone() }).collect();
        let exact = self.config.as_ref().map(|c| ConfigTexts { before: c.after.clone(), after: c.before.clone() });
        swap(home, &back, exact.as_ref()).map_err(|e| e.replace("since this was proposed, so nothing was written: propose it again", "since it was applied, so nothing was undone"))?;
        let _ = std::fs::remove_file(Self::file(home, &self.id)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
