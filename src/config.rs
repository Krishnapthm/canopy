//! config.toml: the one file users (and their agents) edit to change Canopy.
//!
//! Settings sit in sections: `[tile] gap = 4` is the setting `tile_gap` (see
//! `settings::SPECS`). Shortcuts sit in `[keys.<section>]` tables that override the
//! shipped bindings, where `""` unbinds a key. Reads turn the file into the flat JSON the
//! app's types already deserialize. Writes edit the document in place, so comments and
//! order survive. A fresh install gets a commented template listing every setting with its
//! default; an install from before config.toml has its settings.json and keys.json moved in
//! once (see `ensure`).

use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{Map, Value, json};
use toml_edit::{DocumentMut, Item, Table, TableLike};

use crate::settings::{Person, SPECS, Spec};

pub const FILE: &str = "config.toml";

pub fn path() -> PathBuf {
    crate::mods::app_dir().join(FILE)
}

/// The file as JSON (tables become objects), or where it's broken.
pub fn parse(text: &str) -> Result<Value, String> {
    toml_edit::de::from_str::<Value>(text).map_err(|e| {
        let at = e.span().map(|span| {
            let before = &text[..span.start.min(text.len())];
            format!(":{}:{}", before.matches('\n').count() + 1, before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1)
        });
        format!("{FILE}{}: {}", at.unwrap_or_default(), e.message().trim())
    })
}

fn parse_doc(text: &str) -> Result<DocumentMut, String> {
    parse(text)?;
    text.parse::<DocumentMut>().map_err(|e| format!("{FILE}: {}", e.message().trim()))
}

fn section<'a>(root: &'a Value, section: &str) -> Option<&'a Map<String, Value>> {
    section.split('.').filter(|p| !p.is_empty()).try_fold(root.as_object()?, |t, part| t.get(part)?.as_object())
}

/// The settings the file sets, as `Person`'s flat JSON (`[tile] gap` becomes `tile_gap`).
pub fn settings(root: &Value) -> Map<String, Value> {
    SPECS.iter().filter_map(|s| Some((s.key.to_owned(), section(root, s.section)?.get(&s.name())?.clone()))).collect()
}

/// Dotted names of the entries no setting reads (`[keys]` and `[brains]` have their own readers).
pub fn unknown(root: &Value) -> Vec<String> {
    let mut found = vec![];
    if let Some(table) = root.as_object() { walk(table, "", &mut found); }
    found.sort();
    found
}

fn walk(table: &Map<String, Value>, path: &str, found: &mut Vec<String>) {
    for (key, value) in table {
        if path.is_empty() && (key == "keys" || key == "brains") { continue; }
        if SPECS.iter().any(|s| s.section == path && s.name() == *key) { continue; }
        let dotted = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
        let holds = SPECS.iter().any(|s| s.section == dotted || s.section.starts_with(&format!("{dotted}.")));
        match value {
            Value::Object(inner) if holds => walk(inner, &dotted, found),
            _ => found.push(dotted),
        }
    }
}

/// Numbers compare by value (TOML `24` is the default `24.0`), at f32 precision.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64().map(|x| x as f32) == y.as_f64().map(|y| y as f32),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

/// A JSON value as TOML: nulls dropped (TOML has none), f32 noise trimmed (`1.2`, not
/// `1.2000000476837158`).
fn to_toml(value: &Value) -> Result<toml_edit::Value, String> {
    fn clean(v: &Value) -> Value {
        match v {
            Value::Number(n) if n.is_f64() => n.as_f64().and_then(|f| format!("{}", f as f32).parse::<f64>().ok())
                .and_then(serde_json::Number::from_f64).map_or(v.clone(), Value::Number),
            Value::Array(items) => Value::Array(items.iter().map(clean).collect()),
            Value::Object(map) => Value::Object(map.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), clean(v))).collect()),
            _ => v.clone(),
        }
    }
    serde::Serialize::serialize(&clean(value), toml_edit::ser::ValueSerializer::new()).map_err(|e| e.to_string())
}

fn table_mut<'a>(doc: &'a mut DocumentMut, section: &str) -> Result<&'a mut dyn TableLike, String> {
    let mut table: &mut dyn TableLike = doc.as_table_mut();
    for part in section.split('.').filter(|p| !p.is_empty()) {
        let item = table.entry(part).or_insert_with(|| { let mut t = Table::new(); t.set_implicit(true); Item::Table(t) });
        table = item.as_table_like_mut().ok_or_else(|| format!("{FILE}: `{section}` must be a table"))?;
    }
    Ok(table)
}

fn existing_mut<'a>(doc: &'a mut DocumentMut, section: &str) -> Option<&'a mut dyn TableLike> {
    let mut table: &mut dyn TableLike = doc.as_table_mut();
    for part in section.split('.').filter(|p| !p.is_empty()) {
        table = table.get_mut(part)?.as_table_like_mut()?;
    }
    Some(table)
}

/// Sets one setting (None or its default removes it, so the template's comment shows
/// through), keeping the comments around the line it replaces.
fn put(doc: &mut DocumentMut, spec: &Spec, value: Option<&Value>, defaults: &Value) -> Result<(), String> {
    let name = spec.name();
    let value = value.filter(|v| !v.is_null() && !defaults.get(spec.key).is_some_and(|d| same(v, d)));
    match value {
        Some(value) => {
            let mut new = to_toml(value)?;
            let table = table_mut(doc, spec.section)?;
            match table.get_mut(&name).and_then(Item::as_value_mut) {
                Some(old) => { *new.decor_mut() = old.decor().clone(); *old = new; }
                None => { table.insert(&name, Item::Value(new)); }
            }
        }
        None => if let Some(table) = existing_mut(doc, spec.section) { table.remove(&name); },
    }
    Ok(())
}

/// `text` with every setting in `flat` (`Person`'s JSON) written in. Missing ones, and ones
/// at their default, are removed.
pub fn with_settings(text: &str, flat: &Map<String, Value>) -> Result<String, String> {
    let mut doc = parse_doc(text)?;
    let defaults = serde_json::to_value(Person::default()).map_err(|e| e.to_string())?;
    for spec in SPECS { put(&mut doc, spec, flat.get(spec.key), &defaults)?; }
    Ok(doc.to_string())
}

/// `text` with one setting (by `Person` field) changed, the rest untouched.
pub fn with_setting(text: &str, key: &str, value: &Value) -> Result<String, String> {
    let mut doc = parse_doc(text)?;
    let spec = SPECS.iter().find(|s| s.key == key).ok_or_else(|| format!("no setting {key}"))?;
    let defaults = serde_json::to_value(Person::default()).map_err(|e| e.to_string())?;
    put(&mut doc, spec, Some(value), &defaults)?;
    Ok(doc.to_string())
}

/// Reads config.toml for a change, the template when it's missing.
pub fn read_or_template(path: &std::path::Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(template()),
        r => r.map_err(|e| e.to_string()),
    }
}

const HEADER: &str = "\
# Canopy config. Every setting is listed below with its default, commented out.
# Uncomment a line and change the value; Canopy applies it as soon as you save.
# Every key is explained at https://krishnapthm.github.io/canopy/docs/config-reference/
";

const KEYS_HELP: &str = r#"
# Shortcuts. A [keys.<section>] table overrides the shipped bindings of that section:
# "global", "terminal", "canvas", "canvas-mode", "layout:<name>" or "mod:<name>". A value is an
# action ("pane.split:right") or { command = "...", args = { ... } }; "" unbinds a
# shipped key. The Shortcuts page in Settings writes here too.
#
# [keys.global]
# "cmd-d" = "pane.split:right"
# "cmd-shift-d" = ""
"#;

const BRAINS_HELP: &str = r#"
# Brain profiles. [brain] picks the active one; a [brains.<name>] table defines a profile.
# Without a table, an agent key from programs.json (claude, codex) is a profile of that name.
#
# [brains.fast]
# kind = "cli"          # cli runs an installed agent CLI headless
# program = "claude"    # the programs.json key
# model = "sonnet"      # empty: the CLI's default
# effort = "low"        # empty: the CLI's default
"#;

/// The file a fresh install gets: every section, every setting with its help and default,
/// commented out, so the defaults can change in later versions.
pub fn template() -> String {
    let defaults = serde_json::to_value(Person::default()).unwrap_or_default();
    let mut sections: Vec<&str> = vec![];
    for spec in SPECS { if !sections.contains(&spec.section) { sections.push(spec.section); } }
    // Top-level keys must come before any table.
    sections.sort_by_key(|s| !s.is_empty());
    let mut out = HEADER.to_owned();
    for name in sections {
        if !name.is_empty() { out.push_str(&format!("\n[{name}]\n")); }
        for spec in SPECS.iter().filter(|s| s.section == name) {
            let value = defaults.get(spec.key).filter(|v| !v.is_null()).and_then(|v| to_toml(v).ok())
                .map_or("(unset)".to_owned(), |v| v.to_string().trim().to_owned());
            out.push_str(&format!("\n# {}\n# {} = {}\n", spec.help, toml_edit::Key::new(spec.name()), value));
        }
    }
    out.push_str(KEYS_HELP);
    out.push_str(BRAINS_HELP);
    out
}

#[cfg(test)]
const REFERENCE_INTRO: &str = r#"---
title: config reference
description: How config.toml works, and which page explains each section.
---

All settings live in one file, `~/.config/canopy/config.toml`. Canopy applies a change as soon as you save it, and the Settings window writes the same file.

A new install lists every setting, commented out at its default. Uncomment a line to change it.

```toml
[tile]
gap = 4
toolbar = "tucked"

[terminal]
font_size = 14
```

A mistake never loses your other settings. A broken file keeps the last good values and shows a toast with the line and column. An unknown key shows a warning that suggests the closest real one.

`canopy config` prints every setting with its default in a terminal.

## sections

Each section is explained on the page of the feature it changes.

| Section | Explained in |
| --- | --- |
"#;

/// Which docs page explains each section of config.toml. The page holds the section's table
/// between `<!-- settings: <section> -->` and `<!-- /settings -->`, written by the test below.
#[cfg(test)]
const SETTINGS_PAGES: &[(&str, &str)] = &[
    ("terminal", "terminals"),
    ("pane.header", "panes"),
    ("pane.helper", "panes"),
    ("pane.title", "panes"),
    ("canvas", "canvas"),
    ("window", "layouts-and-mods"),
    ("bar", "canvas"),
    ("changes", "files"),
    ("spaces", "spaces"),
    ("tile", "canvas"),
    ("simulator", "simulator"),
    ("simulator.ios", "simulator"),
    ("simulator.android", "simulator"),
    ("plan", "plan-review"),
    ("browser", "browser"),
    ("visuals", "visuals"),
    ("agents", "teach-agents"),
    ("app", "settings"),
    ("quick_commands", "quick-commands"),
    ("orchestrator", "orchestrator"),
    ("chat", "orchestrator"),
    ("trace", "traces-and-evals"),
    ("verify", "verification"),
    ("updates", "updating"),
    ("memory", "memory"),
    ("thread", "models"),
    ("notify", "notifications"),
    ("run", "cli"),
    ("theme", "settings"),
    ("brain", "models"),
    ("voice", "voice"),
];

/// One section of config.toml as a Markdown table: every setting with its default and meaning.
#[cfg(test)]
fn settings_table(section: &str) -> String {
    let defaults = serde_json::to_value(Person::default()).unwrap_or_default();
    let mut out = "| Key | Default | What it does |\n| --- | --- | --- |\n".to_owned();
    for spec in SPECS.iter().filter(|s| s.section == section) {
        let value = defaults.get(spec.key).filter(|v| !v.is_null()).and_then(|v| to_toml(v).ok())
            .map_or("unset".to_owned(), |v| format!("`{}`", v.to_string().trim().replace('|', "\\|")));
        out.push_str(&format!("| `{}` | {} | {} |\n", spec.name(), value, spec.help.replace('|', "\\|")));
    }
    out
}

/// docs/site/content/config-reference.md: how the file works, and the page that explains each section.
#[cfg(test)]
pub fn reference() -> String {
    let mut out = REFERENCE_INTRO.to_owned();
    for (section, page) in SETTINGS_PAGES {
        out.push_str(&format!("| `[{section}]` | [{}]({page}#config) |\n", page.replace('-', " ")));
    }
    out.push_str("| `[keys.<section>]` | [keys](keys#config) |\n| `[brains.<name>]` | [models](models#profiles) |\n");
    out
}

/// `page` with every settings table between its markers replaced by the current one.
#[cfg(test)]
fn with_settings_tables(page: &str) -> String {
    let mut out = String::new();
    let mut rest = page;
    while let Some((before, after)) = rest.split_once("<!-- settings: ") {
        let (section, after) = after.split_once(" -->").expect("a settings marker ends with -->");
        let (_, after) = after.split_once("<!-- /settings -->").expect("a settings marker is closed by <!-- /settings -->");
        out.push_str(&format!("{before}<!-- settings: {section} -->\n\n{}\n<!-- /settings -->", settings_table(section)));
        rest = after;
    }
    out + rest
}

/// What the `canvas` key section was called while one layout had the canvas.
const OLD_CANVAS_KEYS: &str = "layout:main";

/// The shipped bindings (`defaults`, a keys.json object) with the file's `[keys.*]`
/// overrides on top.
pub fn keys(root: &Value, defaults: &Value) -> Result<Value, String> {
    let mut out = defaults.as_object().cloned().unwrap_or_default();
    let Some(keys) = root.get("keys") else { return Ok(Value::Object(out)) };
    let keys = keys.as_object().ok_or(format!("{FILE}: `keys` must be a table of sections"))?;
    for (name, table) in keys {
        let table = table.as_object().ok_or_else(|| format!("{FILE}: `keys.{name}` must be a table"))?;
        let name = if name == OLD_CANVAS_KEYS { "canvas" } else { name };
        let section = out.entry(name).or_insert_with(|| json!({}));
        let section = section.as_object_mut().ok_or_else(|| format!("{FILE}: shipped `{name}` is not a table"))?;
        for (key, action) in table {
            if action.as_str() == Some("") { section.remove(key); } else { section.insert(key.clone(), action.clone()); }
        }
    }
    Ok(Value::Object(out))
}

/// `text` with one `[keys.<section>]` binding set, or the override removed (`None`).
pub fn with_key(text: &str, section: &str, keys: &str, action: Option<&Value>) -> Result<String, String> {
    let mut doc = parse_doc(text)?;
    let not_table = || format!("{FILE}: `keys.{section}` must be a table");
    let all = table_mut(&mut doc, "keys")?;
    let table = all.entry(section).or_insert_with(|| Item::Table(Table::new())).as_table_like_mut().ok_or_else(not_table)?;
    match action {
        Some(action) => {
            let mut new = to_toml(action)?;
            match table.get_mut(keys).and_then(Item::as_value_mut) {
                Some(old) => { *new.decor_mut() = old.decor().clone(); *old = new; }
                None => { table.insert(keys, Item::Value(new)); }
            }
        }
        None => { table.remove(keys); }
    }
    if table.is_empty() { all.remove(section); }
    if all.is_empty() { doc.remove("keys"); }
    Ok(doc.to_string())
}

/// `text` with `[keys]` holding only how `bindings` differ from `defaults`. Edits the
/// tables in place: unchanged bindings and their comments stay as written.
pub fn with_keys(text: &str, bindings: &Value, defaults: &Value) -> Result<String, String> {
    let current = parse(text)?;
    let mut doc = parse_doc(text)?;
    let empty = Map::new();
    let table = |v: &Value, name: &str| v.get(name).and_then(Value::as_object).cloned().unwrap_or_else(|| empty.clone());
    let mut names: Vec<String> = bindings.as_object().into_iter().chain(defaults.as_object()).flat_map(|o| o.keys().cloned()).collect();
    names.sort();
    names.dedup();
    let keys = table_mut(&mut doc, "keys")?;
    let gone: Vec<String> = keys.iter().map(|(k, _)| k.to_owned()).filter(|k| !names.contains(k)).collect();
    for name in gone { keys.remove(&name); }
    for name in names {
        let (mine, shipped) = (table(bindings, &name), table(defaults, &name));
        let mut want = Map::new();
        for (key, action) in &mine {
            if shipped.get(key) != Some(action) { want.insert(key.clone(), action.clone()); }
        }
        for key in shipped.keys().filter(|k| !mine.contains_key(*k)) { want.insert(key.clone(), json!("")); }
        let written = table(&current["keys"], &name);
        let section = keys.entry(&name).or_insert_with(|| Item::Table(Table::new())).as_table_like_mut()
            .ok_or_else(|| format!("{FILE}: `keys.{name}` must be a table"))?;
        let stale: Vec<String> = section.iter().map(|(k, _)| k.to_owned()).filter(|k| !want.contains_key(k)).collect();
        for key in stale { section.remove(&key); }
        for (key, action) in want {
            if written.get(&key) == Some(&action) { continue; }
            let mut new = to_toml(&action)?;
            match section.get_mut(&key).and_then(Item::as_value_mut) {
                Some(old) => { *new.decor_mut() = old.decor().clone(); *old = new; }
                None => { section.insert(&key, Item::Value(new)); }
            }
        }
        if section.is_empty() { keys.remove(&name); }
    }
    if keys.is_empty() { doc.remove("keys"); }
    Ok(doc.to_string())
}

/// What `ensure` did, shown once as a toast when the window first reads the config.
static NOTE: Mutex<Option<(String, &'static str)>> = Mutex::new(None);

/// The note from `ensure`, once: (message, toast level).
pub fn take_note() -> Option<(String, &'static str)> {
    NOTE.lock().unwrap().take()
}

/// Makes sure config.toml exists. A fresh install gets the template; settings.json and
/// keys.json from before config.toml are moved in once and renamed `*.json.migrated`.
/// A keys.json that is an untouched shipped original has nothing to move.
pub fn ensure() {
    if let Some(note) = migrate(&crate::mods::app_dir()) { *NOTE.lock().unwrap() = Some(note); }
}

/// `ensure` in `dir`: what it did, when worth a toast.
fn migrate(dir: &std::path::Path) -> Option<(String, &'static str)> {
    let config = dir.join(FILE);
    if config.exists() { return None; }
    let (settings, keys) = (dir.join("settings.json"), dir.join("keys.json"));
    let mut text = template();
    let (mut moved, mut problems) = (vec![], vec![]);
    if let Ok(raw) = std::fs::read_to_string(&settings) {
        let flat = serde_json::from_str::<Value>(&raw).map_err(|e| e.to_string())
            .and_then(|v| v.as_object().cloned().ok_or("not an object".to_owned()));
        match flat.and_then(|flat| with_settings(&text, &flat)) {
            Ok(next) => { text = next; moved.push(settings); }
            Err(e) => problems.push(format!("settings.json was kept as it is ({e}); copy its values into config.toml")),
        }
    }
    if let Ok(raw) = std::fs::read_to_string(&keys) {
        let defaults: Value = serde_json::from_str(crate::keys::DEFAULTS).unwrap_or_default();
        let result = if raw == crate::keys::DEFAULTS || crate::keys::originals().contains(&raw.as_str()) {
            Ok(text.clone())
        } else {
            serde_json::from_str::<Value>(&raw).map_err(|e| e.to_string()).and_then(|mut mine| {
                if let Some(sections) = mine.as_object_mut() && let Some(canvas) = sections.remove(OLD_CANVAS_KEYS) { sections.insert("canvas".into(), canvas); }
                with_keys(&text, &mine, &defaults)
            })
        };
        match result {
            Ok(next) => { text = next; moved.push(keys); }
            Err(e) => problems.push(format!("keys.json was kept as it is ({e}); copy its shortcuts into config.toml")),
        }
    }
    if let Err(e) = crate::persist::write_atomic(&config, text) {
        return Some((format!("{FILE} could not be written: {e}"), "error"));
    }
    for old in &moved { let _ = std::fs::rename(old, old.with_extension("json.migrated")); }
    let names: Vec<_> = moved.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
    let mut note = vec![];
    if !names.is_empty() { note.push(format!("Moved {} into config.toml. The old files are kept as .migrated.", names.join(" and "))); }
    note.extend(problems.iter().cloned());
    (!note.is_empty()).then(|| (note.join(" "), if problems.is_empty() { "info" } else { "warning" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(text: &str) -> Value { parse(text).unwrap() }

    #[test]
    fn sections_map_to_settings_and_unknown_keys_are_named() {
        let text = "[app]\nzoom = 1.5\n[tile]\ngap = 4\ngab = 1\n[terminal]\nconfirm_close = false\n[nope]\nx = 1\n";
        let flat = settings(&root(text));
        assert_eq!(flat["zoom"], json!(1.5));
        assert_eq!(flat["tile_gap"], json!(4));
        assert_eq!(flat["confirm_close_terminal"], json!(false));
        assert_eq!(unknown(&root(text)), ["nope", "tile.gab"]);
        // Table-valued settings are whole values, not sections to walk.
        assert!(unknown(&root("[theme.colors]\nforeground = \"#ffffff\"\n[app.sounds]\nenabled = false\n[keys.global]\nx = \"y\"\n")).is_empty());
    }

    #[test]
    fn writes_keep_comments_and_drop_defaults() {
        let text = template();
        let mut flat = Map::new();
        flat.insert("tile_gap".into(), json!(8.0));
        flat.insert("zoom".into(), json!(1.2000000476837158));
        flat.insert("canvas_gap".into(), json!(24.0));
        let out = with_settings(&text, &flat).unwrap();
        assert!(out.contains("# Gap between cells in tile view"), "template comments survive");
        assert!(out.contains("\ngap = 8.0\n") || out.contains("\ngap = 8\n"), "{out}");
        assert!(out.starts_with(HEADER) && out.contains("\nzoom = 1.2\n"), "the header stays first and f32 noise is trimmed");
        assert_eq!(settings(&root(&out)).get("canvas_gap"), None, "a default is not written");
        // Changing it again keeps a comment written beside it.
        let commented = out.replace("\nzoom = 1.2\n", "\nzoom = 1.2 # mine\n");
        flat.insert("zoom".into(), json!(1.5));
        let again = with_settings(&commented, &flat).unwrap();
        assert!(again.contains("zoom = 1.5 # mine"), "{again}");
        // Removing it (back to the default) removes the line.
        flat.remove("zoom");
        assert!(!with_settings(&again, &flat).unwrap().contains("zoom = 1.5"));
        assert_eq!(settings(&root(&with_setting("", "confirm_close_terminal", &json!(false)).unwrap()))["confirm_close_terminal"], json!(false));
        assert!(with_settings("[tile\n", &flat).unwrap_err().starts_with("config.toml:1:"));
    }

    #[test]
    fn the_template_parses_and_lists_every_setting() {
        let text = template();
        let parsed = root(&text);
        assert!(settings(&parsed).is_empty() && unknown(&parsed).is_empty(), "everything is commented out");
        for spec in SPECS {
            assert!(text.contains(&format!("\n# {} = ", toml_edit::Key::new(spec.name()))), "{} is missing", spec.dotted());
        }
    }

    #[test]
    fn keys_override_unbind_and_write_back_only_the_difference() {
        let defaults = json!({"global": {"cmd-d": "pane.split:right", "cmd-t": "tab.new"}});
        let text = "[keys.global]\n\"cmd-d\" = \"\"\n\"cmd-e\" = { command = \"pane.zoom\" }\n[keys.terminal]\n\"ctrl-a\" = \"terminal\"\n";
        let merged = keys(&root(text), &defaults).unwrap();
        assert_eq!(merged, json!({"global": {"cmd-t": "tab.new", "cmd-e": {"command": "pane.zoom"}}, "terminal": {"ctrl-a": "terminal"}}));
        let written = with_keys("[app]\nzoom = 2\n", &merged, &defaults).unwrap();
        assert_eq!(keys(&root(&written), &defaults).unwrap(), merged);
        assert!(written.starts_with("[app]\nzoom = 2\n") && !written.contains("cmd-t"), "{written}");
        assert!(!with_keys(&written, &defaults, &defaults).unwrap().contains("keys"), "back to the defaults leaves no [keys]");
        // Changing one shortcut keeps the comments on the others and on the changed line.
        let commented = "[keys.global]\n# mine\n\"cmd-d\" = \"\" # off\n\"cmd-e\" = \"pane.zoom\" # zoom\n";
        let mut next = keys(&root(commented), &defaults).unwrap();
        next["global"]["cmd-e"] = json!("tab.new");
        let out = with_keys(commented, &next, &defaults).unwrap();
        assert!(out.contains("# mine\n\"cmd-d\" = \"\" # off\n") && out.contains("\"cmd-e\" = \"tab.new\" # zoom"), "{out}");
        assert_eq!(keys(&root(&out), &defaults).unwrap(), next);
        assert!(keys(&root("keys = 1\n"), &defaults).is_err());
        // The canvas's keys under their old name still apply, and move on the next change.
        let old = "[keys.\"layout:main\"]\n\"cmd-w\" = \"tab.close\"\n";
        let canvas = keys(&root(old), &json!({"canvas": {"cmd-w": "canvas.close_focused", "cmd-j": "canvas.mode"}})).unwrap();
        assert_eq!(canvas, json!({"canvas": {"cmd-w": "tab.close", "cmd-j": "canvas.mode"}}));
    }

    /// The settings tables on the docs site are generated: `CANOPY_WRITE_DOCS=1 cargo test reference_page` rewrites them.
    #[test]
    fn reference_page_and_settings_tables_match_the_settings() {
        let content = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/site/content");
        for spec in SPECS {
            assert!(SETTINGS_PAGES.iter().any(|(s, _)| *s == spec.section), "[{}] has no docs page: add it to SETTINGS_PAGES", spec.section);
        }
        let check = |slug: &str, want: String| {
            let path = content.join(format!("{slug}.md"));
            if std::env::var_os("CANOPY_WRITE_DOCS").is_some() { std::fs::write(&path, &want).unwrap(); }
            assert_eq!(std::fs::read_to_string(&path).unwrap_or_default(), want,
                "docs/site/content/{slug}.md is stale: run CANOPY_WRITE_DOCS=1 cargo test reference_page");
        };
        check("config-reference", reference());
        for (section, slug) in SETTINGS_PAGES {
            let page = std::fs::read_to_string(content.join(format!("{slug}.md"))).unwrap();
            assert!(page.contains(&format!("<!-- settings: {section} -->")), "{slug}.md has no table for [{section}]");
            check(slug, with_settings_tables(&page));
        }
    }

    #[test]
    fn old_settings_and_custom_keys_move_in_once() {
        let dir = std::env::temp_dir().join(format!("canopy-config-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"tile_gap":6,"zoom":1.0,"wire_limit":5}"#).unwrap();
        let mut mine: Value = serde_json::from_str(crate::keys::DEFAULTS).unwrap();
        mine["global"]["cmd-alt-y"] = json!("pane.zoom");
        let mut old = mine.clone();
        let canvas = old.as_object_mut().unwrap().remove("canvas").unwrap();
        old[OLD_CANVAS_KEYS] = canvas;
        std::fs::write(dir.join("keys.json"), old.to_string()).unwrap();
        let (note, level) = migrate(&dir).unwrap();
        assert_eq!(level, "info", "{note}");
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        let parsed = root(&text);
        let moved = settings(&parsed);
        assert!(moved.len() == 1 && same(&moved["tile_gap"], &json!(6.0)), "defaults and retired keys are left out: {moved:?}");
        let shipped: Value = serde_json::from_str(crate::keys::DEFAULTS).unwrap();
        assert_eq!(keys(&parsed, &shipped).unwrap(), mine);
        assert!(dir.join("settings.json.migrated").exists() && dir.join("keys.json.migrated").exists());
        assert_eq!(migrate(&dir), None, "only once");
        // An untouched shipped keys.json moves nothing; a broken settings.json stays put.
        std::fs::remove_file(dir.join(FILE)).unwrap();
        std::fs::write(dir.join("keys.json"), crate::keys::originals()[0]).unwrap();
        std::fs::write(dir.join("settings.json"), "{broken").unwrap();
        let (_, level) = migrate(&dir).unwrap();
        assert_eq!(level, "warning");
        assert!(root(&std::fs::read_to_string(dir.join(FILE)).unwrap()).get("keys").is_none(), "an untouched keys.json adds no overrides");
        assert!(dir.join("settings.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
