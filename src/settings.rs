// Modified for Canopy.
//! Live settings and the resolved layout look, including persisted app zoom.
//!
//! A theme is a palette plus optional color overrides: a built-in preset
//! (Canopy Vivid Dark/Light, Canopy Dark/Light, graphite, paper, ink, moss) or
//! `themes/<name>.json`. Chrome colors follow the palette and its background.
//! A theme can override individual colors.

use crate::vt::Rgb;
use gpui::{Hsla, Pixels, Rgba, px};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;

/// Terminal colors before chrome derivation and overrides.
#[derive(Clone)]
struct Palette {
    background: u32,
    foreground: u32,
    selection: u32,
    cursor: Option<u32>,
    ansi: [u32; 16],
    /// working, blocked, done: the presets pick their own; theme files take
    /// them from ansi (yellow, red, blue). Idle is grey: it needs nobody.
    status: Option<[u32; 3]>,
}

const DARK_STATUS: Option<[u32; 3]> = Some([0xe5c07b, 0xf0705f, 0x76a8ff]);

const INK: Palette = Palette {
    background: 0x111720,
    foreground: 0xcdd6e4,
    selection: 0x344861,
    cursor: None,
    status: DARK_STATUS,
    ansi: [
        0x414b5a, 0xe58c9a, 0x89c5aa, 0xd9be82, 0x91b6ee, 0xb9a0e2, 0x85c4d0, 0xcdd6e4, 0x7f91a7, 0xf5a5b2, 0xa5dec3, 0xedd39c, 0xaccbfa,
        0xd0b7f4, 0xa0dce5, 0xf0f5fc,
    ],
};
const MOSS: Palette = Palette {
    background: 0x151c19,
    foreground: 0xcdd7ce,
    selection: 0x354a40,
    cursor: None,
    status: DARK_STATUS,
    ansi: [
        0x435248, 0xdf978d, 0xa0c4a2, 0xd4bc8b, 0x99b9cd, 0xbba4c8, 0x8bbdb5, 0xcdd7ce, 0x82968a, 0xf1afa3, 0xb8dab9, 0xe9d2a5, 0xb1d0e2,
        0xd1bddc, 0xa4d6ca, 0xeff5ee,
    ],
};

pub const PRESETS: &[&str] = &[DEFAULT_DARK, DEFAULT_LIGHT, "canopy-vivid-dark", "canopy-vivid-light", "graphite", "paper", "ink", "moss"];

/// The theme a layout without one shows, by appearance.
pub const DEFAULT_DARK: &str = "canopy-dark";
pub const DEFAULT_LIGHT: &str = "canopy-light";

fn preset(name: &str) -> Option<&'static Palette> {
    match name {
        "ink" => Some(&INK),
        "moss" => Some(&MOSS),
        _ => None,
    }
}

/// The shipped theme files (defaults/themes), written to `themes/` when missing.
const THEMES: &[(&str, &str)] = &[
    ("atom-one-dark", include_str!("../defaults/themes/atom-one-dark.json")),
];
#[cfg(test)]
pub const SHIPPED_THEMES: &[&str] = &["atom-one-dark"];

/// `themes/<name>.json`: a palette, plus `colors` overrides like config.toml's [theme.colors].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    background: String,
    foreground: String,
    selection: String,
    cursor: Option<String>,
    ansi: [String; 16],
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

fn theme_path(name: &str) -> std::path::PathBuf {
    crate::mods::app_dir().join("themes").join(format!("{name}.json"))
}

// Only these exact shipped versions may be replaced; personal themes stay intact.
const PREVIOUS_THEMES: &[(&str, &str)] = &[
    ("atom-one-dark", r##"{
  "background": "#21252b",
  "foreground": "#abb2bf",
  "selection": "#323844",
  "cursor": "#abb2bf",
  "ansi": [
    "#21252b", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
    "#767676", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf"
  ]
}
"##),
];

pub fn install_themes() {
    let dir = crate::mods::app_dir().join("themes");
    let _ = std::fs::create_dir_all(&dir);
    crate::mods::remove_retired_asset(
        &dir,
        "win98.json",
        &[
            "8cc91a0c04b04c33a984848843257138d4c4d91d16128114185ea442c21f1dd0",
            "bc20e7639c9ade1a905fcdde89bb4a57b47ced8d5f84ba10277bb50527f65959",
        ],
    );
    for (name, text) in THEMES {
        install_theme(&theme_path(name), name, text);
    }
}

fn install_theme(path: &std::path::Path, name: &str, text: &str) {
    let previous = PREVIOUS_THEMES.iter().find(|(n, _)| *n == name).map(|(_, s)| *s);
    if !path.exists() || std::fs::read_to_string(path).ok().as_deref().is_some_and(|s| Some(s) == previous) {
        let _ = crate::persist::write_atomic(path, text.as_bytes());
    }
}

/// A theme by name: a preset, or `themes/<name>.json`.
fn palette(name: &str) -> Result<(Palette, BTreeMap<String, String>), String> {
    let builtin = match name {
        DEFAULT_DARK => Some(include_str!("../defaults/themes/canopy-dark.json")),
        DEFAULT_LIGHT => Some(include_str!("../defaults/themes/canopy-light.json")),
        "canopy-vivid-dark" => Some(include_str!("../defaults/themes/canopy-vivid-dark.json")),
        "canopy-vivid-light" => Some(include_str!("../defaults/themes/canopy-vivid-light.json")),
        // herdr-dark and herdr-light are their names from before the rename, kept for saved settings.
        "graphite" | "herdr-dark" => Some(include_str!("../defaults/themes/graphite.json")),
        "paper" | "herdr-light" => Some(include_str!("../defaults/themes/paper.json")),
        _ => None,
    };
    if let Some(text) = builtin {
        return parse_theme_file(name, text);
    }
    if let Some(p) = preset(name) {
        return Ok((p.clone(), BTreeMap::new()));
    }
    let path = theme_path(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("theme {name:?} is not one of {} and there is no themes/{name}.json", PRESETS.join(", ")))?;
    parse_theme_file(name, &text)
}

/// What is wrong with `text` as `themes/<name>.json`, if anything.
pub(crate) fn check_theme(name: &str, text: &str) -> Result<(), String> { parse_theme_file(name, text).map(drop) }

fn parse_theme_file(name: &str, text: &str) -> Result<(Palette, BTreeMap<String, String>), String> {
    let f: ThemeFile = serde_json::from_str(text).map_err(|e| format!("themes/{name}.json: {e}"))?;
    let c = |k: &str, v: &str| {
        let h = v.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().ok_or(format!("themes/{name}.json: {k} {v:?} is not #rrggbb"))
    };
    let mut ansi = [0; 16];
    for (i, v) in f.ansi.iter().enumerate() {
        ansi[i] = c(&format!("ansi[{i}]"), v)?;
    }
    for (k, v) in &f.colors {
        if parse_hex(v).is_none() {
            return Err(format!("themes/{name}.json: colors.{k}: {v:?} is not #rrggbb or #rrggbbaa"));
        }
    }
    let cursor = f.cursor.as_deref().map(|v| c("cursor", v)).transpose()?;
    let p = Palette {
        background: c("background", &f.background)?,
        foreground: c("foreground", &f.foreground)?,
        selection: c("selection", &f.selection)?,
        cursor,
        ansi,
        status: None,
    };
    Ok((p, f.colors))
}

#[test]
fn shipped_theme_upgrades_preserve_personal_edits() {
    let root = std::env::temp_dir().join(format!("canopy-theme-upgrades-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for (name, previous) in PREVIOUS_THEMES {
        let path = root.join(format!("{name}.json"));
        let current = THEMES.iter().find(|(n, _)| n == name).unwrap().1;
        install_theme(&path, name, current);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), current);
        std::fs::write(&path, previous).unwrap();
        install_theme(&path, name, current);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), current);
        let edited = previous.replace("#abb2bf", "#abcdef").replace("#c0c0c0", "#abcdef");
        std::fs::write(&path, &edited).unwrap();
        install_theme(&path, name, current);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
        std::fs::remove_file(&path).unwrap();
    }
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn shipped_theme_files() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("defaults/themes");
    let mut found = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") { continue; }
        let name = path.file_stem().unwrap().to_str().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        parse_theme_file(name, &text).unwrap_or_else(|e| panic!("{e}"));
        // Built-in presets are compiled in (see `palette`), not installed into themes/.
        if PRESETS.contains(&name) { continue; }
        assert_eq!(THEMES.iter().find(|(n, _)| *n == name).unwrap().1, text);
        found.insert(name.to_owned());
    }
    assert_eq!(found, THEMES.iter().map(|(n, _)| n.to_string()).collect());
    assert_eq!(found, SHIPPED_THEMES.iter().map(|n| n.to_string()).collect());
}

/// Whether `name` is a theme that can be shown.
pub fn theme_exists(name: &str) -> bool {
    palette(name).is_ok()
}

/// Whether a theme is light (by its background), for picking its half of a pair.
pub fn theme_is_light(name: &str) -> bool {
    palette(name).map(|(p, _)| is_light(p.background)).unwrap_or(false)
}

fn is_light(c: u32) -> bool {
    is_light_luma(c) > 0.5
}

/// Relative brightness of a color, 0 to 1.
fn is_light_luma(c: u32) -> f32 {
    let ch = |s: u32| ((c >> s) & 255) as f32 / 255.0;
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

/// Every theme that can be shown, presets first, each with its colors
/// (the settings screen draws them as swatches).
pub fn themes() -> Vec<(String, Theme)> {
    let mut files: Vec<String> = std::fs::read_dir(crate::mods::app_dir().join("themes"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_owned))
        .filter(|n| !PRESETS.contains(&n.as_str()))
        .collect();
    files.sort();
    PRESETS
        .iter()
        .map(|n| n.to_string())
        .chain(files)
        .filter_map(|n| palette(&n).ok().map(|(p, o)| (n, resolve(&p, &o))))
        .collect()
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |acc, s| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        acc | (((x * (1.0 - t) + y * t).round() as u32) << s)
    })
}

/// Every color the app and mods use, resolved. Values are `#rrggbb` or `#rrggbbaa`.
pub type Theme = BTreeMap<String, String>;

/// The panel colors around a palette. `chrome` (sidebars, bars) and
/// `canvas` (behind cards) step away from the terminal's background:
/// darker on a dark theme, toward warm grey on a light one.
fn resolve(p: &Palette, overrides: &BTreeMap<String, String>) -> Theme {
    let bg = p.background;
    let light = is_light(bg);
    let fg = if light { 0x1b1b1e } else { 0xeeeeef };
    let [working, blocked, done] = p.status.unwrap_or([p.ansi[3], p.ansi[1], p.ansi[4]]);
    let (popover, raised, hover, selected, border, input, canvas, chrome) = if light {
        let warm = 0xe8e8e2;
        (hex(bg), hex(mix(bg, 0, 0.035)), "#0000000c".into(), "#00000012".into(), "#00000017".into(), "#00000026".into(), mix(bg, warm, 0.2), mix(bg, warm, 0.6))
    } else {
        (
            hex(mix(bg, 0xffffff, 0.06)),
            hex(mix(bg, 0xffffff, 0.09)),
            "#ffffff0e".into(),
            "#ffffff17".into(),
            "#ffffff18".into(),
            "#ffffff24".into(),
            mix(bg, 0, 0.16),
            mix(bg, 0, 0.32),
        )
    };
    let mut t: Theme = [
        ("background", hex(bg)),
        ("terminal_foreground", hex(p.foreground)),
        ("foreground", hex(fg)),
        ("surface", hex(bg)),
        ("ring", hex(p.ansi[4])),
        ("muted-foreground", hex(mix(bg, fg, if light { 0.66 } else { 0.6 }))),
        ("blue", hex(p.ansi[4])),
        ("gray", hex(mix(bg, fg, 0.65))),
        ("red", hex(p.ansi[1])),
        ("orange", hex(mix(p.ansi[1], p.ansi[3], 0.5))),
        ("yellow", hex(p.ansi[3])),
        ("green", hex(p.ansi[2])),
        ("teal", hex(p.ansi[6])),
        ("purple", hex(p.ansi[5])),
        ("canvas", hex(canvas)),
        ("chrome", hex(chrome)),
        ("popover", popover),
        ("raised", raised),
        ("hover", hover),
        ("selected", selected),
        ("border", border),
        ("input", input),
        ("muted", hex(mix(bg, fg, if light { 0.66 } else { 0.6 }))),
        ("dim", hex(mix(bg, fg, if light { 0.46 } else { 0.38 }))),
        ("accent", hex(p.ansi[4])),
        ("accent_foreground", hex(bg)),
        ("solid", hex(fg)),
        ("solid_foreground", hex(if light { 0xffffff } else { mix(bg, 0, 0.28) })),
        ("ring", hex(mix(bg, fg, 0.7))),
        ("selection", hex(p.selection)),
        ("cursor", hex(p.cursor.unwrap_or(p.foreground))),
        ("working", hex(working)),
        ("blocked", hex(blocked)),
        ("done", hex(done)),
        ("idle", hex(mix(bg, fg, 0.38))),
        ("unknown", hex(mix(bg, fg, 0.38))),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    for (i, c) in p.ansi.iter().enumerate() {
        t.insert(format!("ansi{i}"), hex(*c));
    }
    // Code editor colors. A theme sets vivid ones in `colors`; otherwise they follow its ANSI palette.
    let dim = t["dim"].clone();
    for (token, color) in [("keyword", hex(p.ansi[5])), ("string", hex(p.ansi[2])), ("comment", dim),
        ("function", hex(p.ansi[4])), ("type", hex(p.ansi[3])), ("number", hex(p.ansi[1])), ("constant", hex(p.ansi[6]))]
    {
        t.insert(format!("syntax-{token}"), color);
    }
    let (named, literal): (Vec<_>, Vec<_>) = overrides.iter().partition(|(_, v)| !v.starts_with('#') && parse_hex(v).is_none());
    for (k, v) in literal {
        t.insert(k.clone(), v.clone());
    }
    // The frame's colors, for a theme that does not name them.
    for (key, like) in [("panel", "chrome"), ("pane", "background"), ("backdrop", "canvas"), ("island", "chrome"), ("island-pane", "background"),
        ("island-raised", "popover"), ("island-border", "border"), ("attention", "working"), ("added", "ansi2"), ("removed", "ansi1")]
    {
        if !t.contains_key(key) { t.insert(key.into(), t[like].clone()); }
    }
    // A layout may give one color another's value: `"canvas": "backdrop"`.
    let named: Vec<_> = named.into_iter().filter_map(|(k, v)| Some((k.clone(), t.get(v)?.clone()))).collect();
    t.extend(named);
    // Keep each legacy diff tint tied to its ANSI color, including overrides.
    for (key, ansi) in [("diff-added", "ansi2"), ("diff-removed", "ansi1")] {
        if !t.contains_key(key) {
            let Rgb(r, g, b) = rgb(&t[ansi]);
            t.insert(key.into(), format!("#{r:02x}{g:02x}{b:02x}18"));
        }
    }
    let plan = if parse_hex(&t["foreground"]).map_or(!light, |color| color.l > 0.5) {
        [0x2b5079, 0x274765, 0x4e9cf7]
    } else {
        [0xbad9ff, 0xd8e9ff, 0x2369b2]
    };
    for (key, color) in ["plan-selection", "plan-comment", "plan-underline"].into_iter().zip(plan) {
        t.entry(key.into()).or_insert_with(|| hex(color));
    }
    // Open tabs and the file column. Unset, it is the lighter of canvas and surface so a document
    // never sits on a darker grey than the panes around it.
    if !t.contains_key("page") {
        let valid = |key: &str, fallback| {
            let value = &t[key];
            if parse_hex(value).is_some() {
                value.clone()
            } else {
                hex(fallback)
            }
        };
        let canvas = valid("canvas", canvas);
        let surface = valid("surface", bg);
        let lum = |color: &str| {
            let Rgb(r, g, b) = rgb(color);
            is_light_luma(u32::from_be_bytes([0, r, g, b]))
        };
        let page = if lum(&canvas) >= lum(&surface) { canvas } else { surface };
        t.insert("page".into(), page);
    }
    let (toward, amount) = if light { (0, 0.12) } else { (0xffffff, 0.45) };
    for hue in crate::canvas::Hue::ALL {
        let key = hue.tint_token();
        if !t.contains_key(&key) {
            let Rgb(r, g, b) = rgb(&t[&hue.name()]);
            let base = u32::from_be_bytes([0, r, g, b]);
            t.insert(key, hex(mix(base, toward, amount)));
        }
    }
    t
}

// One table drives defaults, config.toml's sections, its commented template, the CLI
// reference and docs/site/content/config-reference.md. Each entry names its config.toml section
// ("" for the top level) and, when the name there isn't the key minus the section prefix,
// that name (`as "confirm_close"`).
macro_rules! person_settings {
    ($( $(#[$attr:meta])* $key:ident: $ty:ty = $default:expr, $section:literal $(as $name:literal)? => $help:literal; )*) => {
        /// Preferences from config.toml, used where a layout leaves its look unset.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Person { $( #[doc = $help] $(#[$attr])* pub $key: $ty, )* }
        impl Default for Person {
            fn default() -> Self { Self { $( $key: $default, )* } }
        }
        /// Where each setting lives in config.toml, in table order.
        pub const SPECS: &[Spec] = &[$( Spec { key: stringify!($key), section: $section, name: person_settings!(@name $($name)?), help: $help } ),*];
        /// Every setting's default by its key. `Person::default()` as JSON leaves some out.
        pub fn defaults() -> serde_json::Value {
            serde_json::Value::Object([$( (stringify!($key).to_owned(), serde_json::to_value::<$ty>($default).unwrap_or_default()) ),*].into_iter().collect())
        }
    };
    (@name $name:literal) => { Some($name) };
    (@name) => { None };
}

/// One setting's place in config.toml: `[section] name = value`.
#[derive(Debug)]
pub struct Spec {
    /// The `Person` field.
    pub key: &'static str,
    /// The dotted table it sits in, "" for the top level.
    pub section: &'static str,
    name: Option<&'static str>,
    pub help: &'static str,
}

impl Spec {
    /// Its name inside the section: given, else the key without the section's prefix.
    pub fn name(&self) -> String {
        if let Some(name) = self.name { return name.into(); }
        let prefix = format!("{}_", self.section.replace('.', "_"));
        self.key.strip_prefix(&prefix).filter(|_| !self.section.is_empty()).unwrap_or(self.key).into()
    }
    /// `section.name`, as people read it in messages.
    pub fn dotted(&self) -> String {
        if self.section.is_empty() { self.name() } else { format!("{}.{}", self.section, self.name()) }
    }
}

/// Every setting's default and explanation, without reading the person's files.
pub fn config() -> String {
    let defaults = defaults();
    SPECS.iter().map(|spec| format!("{} = {}  {}\n", spec.dotted(),
        defaults.get(spec.key).filter(|v| !v.is_null()).map_or("unset".into(), |v| v.to_string()), spec.help)).collect()
}

person_settings! {
    #[serde(skip_serializing_if = "is_true")]
    confirm_close_terminal: bool = true, "terminal" as "confirm_close" => "Ask before closing a plain terminal cell. Running agents always ask.";
    pane_header_position: HeaderPosition = HeaderPosition::Top, "pane.header" => "Terminal pane header edge: top, bottom or hidden.";
    pane_header_buttons: HeaderButtons = HeaderButtons::Hover, "pane.header" => "Header controls: on hover, always or never.";
    pane_header_button_list: Vec<HeaderButton> = vec![HeaderButton::Color, HeaderButton::OpenAsTab, HeaderButton::Fit, HeaderButton::Close], "pane.header" => "Header buttons in order: color, open_as_tab, fit, close, split_right, split_down, zoom, connect, orchestrator, source, search. Each shows only where it applies.";
    pane_header_show_grip: bool = true, "pane.header" => "Show the grip for swapping panes in tile view.";
    pane_header_show_status: bool = true, "pane.header" => "Show agent activity in the header.";
    pane_header_show_number: bool = true, "pane.header" => "Show each pane's number at the start of its header.";
    pane_header_height: f32 = crate::canvas::HEADER, "pane.header" => "Header height at 100% canvas zoom (20..48 px).";
    pane_helper_position: HelperPosition = HelperPosition::Top, "pane.helper" => "Preferred helper bar edge: top or bottom.";
    pane_title_format: String = "{name}".into(), "pane.title" => "Header name template; tokens: {name}, {program}, {title}, {cwd}, {branch}, {agent}, {status}.";
    pane_title_detail: String = "{cwd} · {branch}".into(), "pane.title" => "Header detail template; accepts the same tokens as format.";
    terminal_copy_on_select: bool = true, "terminal" => "Copy the selection when you finish dragging over text.";
    terminal_select_modifier: SelectModifier = SelectModifier::Shift, "terminal" => "Select in a mouse-reporting program with shift, alt or none (no modifier required).";
    terminal_cursor_color: String = "cursor".into(), "terminal" => "Caret color as a theme token or #rrggbb[aa]. \"cursor\" follows the theme.";
    terminal_trim_trailing_spaces: bool = true, "terminal" => "Trim trailing spaces from copied terminal text.";
    changes_view: DiffView = DiffView::Unified, "changes" => "How the Changes tab draws a diff: unified (one column) or split (old left, new right). The tab's own Unified and Split write it.";
    canvas_color: Option<String> = None, "canvas" => "Canvas background; unset follows the theme.";
    canvas_dots: bool = true, "canvas" => "Show the dot grid on the canvas. A drawing takes its place.";
    canvas_drawing: Option<crate::drawing::Name> = None, "canvas" => "The drawing under the panes: crosses, graph, charcoal-mat, cutting-mat, blueprint, drafting-paper or one of your own in drawings/. Unset is the plain canvas. A space can have its own.";
    canvas_drawing_opacity: f32 = 1.0, "canvas" => "How strongly a drawing's lines and shapes show (0.1..1). Its background color stays.";
    canvas_drawing_moves: bool = true, "canvas" => "A scene or picture fills the view, then pans and zooms with the panes. Off: it stays still and always fills the canvas. Patterns always move.";
    canvas_fit_padding: f32 = 64., "canvas" => "Most side padding of a fitted pane, in px (0..256). The padding is 6% of the room between the sides, up to this.";
    canvas_gap: f32 = 24., "canvas" => "Cell and space gap in world pixels (0..1024).";
    canvas_pane_color: CanvasPaneColor = CanvasPaneColor::Auto, "canvas" => "How a pane's color shows on the free canvas: auto (each layout's own), border (a solid line) or haze (light).";
    plan_side: Side = Side::Right, "plan" => "Which side of its session a plan opens on: right or left.";
    plan_pulse_seconds: u32 = 3, "plan" => "Seconds the changed lines of a revised plan stand out, when first seen and on its Changes button (0..30; 0 keeps them in their resting color).";
    canvas_new_pane_at: NewPaneAt = NewPaneAt::Cursor, "canvas" => "Where a new pane lands: cursor (under the mouse), focus (beside the pane in use) or view_center. Without a mouse on the canvas it is focus, without a pane in view the view's middle. With canvas.push = off it may cover panes, else it takes the nearest free spot.";
    canvas_split: CanvasSplit = CanvasSplit::Grid, "canvas" => "What splitting a pane on the canvas does (pane.split by the user): grid (the two fill the screen as a grid) or beside (the new one opens next to it).";
    canvas_new_browser: NewBrowser = NewBrowser::Tab, "canvas" => "Where a new browser or simulator opens when nothing says where: tab, or canvas.";
    canvas_focus_border_color: Option<String> = None, "canvas" => "Color of the selected or entered pane on the free canvas, as a theme token or #rrggbb[aa]; unset follows the pane's own.";
    canvas_random_pane_colors: bool = false, "canvas" => "Give each new space a random unused color, which its panes inherit. Off: new spaces are gray and panes have no color until you pick one.";
    canvas_animate_layout: bool = true, "canvas" => "Glide panes to their new places (tile view, splits, expanding) instead of jumping.";
    canvas_corner_radius: Option<f32> = None, "canvas" => "Pane corner radius on the free canvas in px (0..32); unset follows the layout.";
    window_drag_strip: bool = true, "window" => "In a layout with floating panels, hold anywhere along the top of the window to move it, canvas included. Off: only the bare parts of the panels do.";
    bar_panes: BarPanes = BarPanes::Agents, "bar" => "What the list at the bottom shows: agents, or all (every pane). Switching panes with the keyboard always goes through all of them.";
    tile_arrangement: crate::canophy::Arrangement = crate::canophy::Arrangement::Grid, "tile" => "Initial split arrangement: grid, columns (side by side), or rows (stacked).";
    tile_close_dock: bool = false, "tile" => "Hide the file tree, and go back from an open tab, when entering tile view.";
    tile_pane_color: TilePaneColor = TilePaneColor::Off, "tile" => "How a pane's color shows in the grid: off, border (a solid line inside the cell) or haze (light along its bottom).";
    tile_restore_dock: bool = true, "tile" => "Bring back the file tree and the tab that were open when leaving tile view.";
    tile_toolbar: TileToolbar = TileToolbar::Tucked, "tile" => "Toolbar in grid mode: tucked away (it comes up at the bottom edge) or always shown.";
    tile_arrows: TileArrows = TileArrows::Leave, "tile" => "What Left and Right (pane.go, the carousel's arrows) do in a grid: leave (go to the next pane outside it) or stay (walk its cells). With no pane outside, they walk the cells.";
    tile_zoom_out: TileZoomOut = TileZoomOut::Keep, "tile" => "What zooming out of a grid does: keep (it stays on the canvas as one block) or ungroup (only the Grid button leaves a grid).";
    tile_open_on: TileOpenOn = TileOpenOn::Click, "tile" => "What opens a grid that was left on the canvas: a click on any of its panes, or a double_click.";
    tile_divider_width: f32 = 1., "tile" => "Divider line width in px at zero gap (0..32).";
    tile_divider_color: String = "border".into(), "tile" => "Divider line color as a theme token or #rrggbb[aa].";
    tile_focus_border_color: String = "#3b82f6".into(), "tile" => "Ring around the selected tiled pane, as a theme token or #rrggbb[aa].";
    tile_focus_border_width: f32 = 2., "tile" => "Width of that ring in px (0..8); 0 draws none.";
    tile_text_zoom: f32 = 0.85, "tile" => "Text zoom of the tiles when tile view opens (0.5..4, 1 is full size). Cmd+= and Cmd+- change it until you leave, Cmd+0 comes back to it.";
    tile_animate_drop: bool = true, "tile" => "Slide the drop preview from one target to the next instead of jumping.";
    tile_drop_color: String = "#3b82f6".into(), "tile" => "Color of the preview while dragging a pane over another, or a tab along its row, as a theme token or #rrggbb[aa].";
    tile_dim_inactive: f32 = 1., "tile" => "Opacity of unselected tiled panes (0.3..1).";
    tile_min_pane: f32 = 80., "tile" => "Minimum split size when resizing in px (1..1024).";
    tile_split_ratio: f32 = 0.5, "tile" => "Share given to a new split pane (0.05..0.95).";
    tile_new_pane_cwd: SplitCwd = SplitCwd::Follow, "tile" => "Directory for a split terminal: follow the source pane or start at home.";
    tile_resize_step: f32 = 40., "tile" => "Distance moved by a pane resize shortcut in px (1..1024).";
    tile_focus_follows_mouse: bool = false, "tile" => "Select and focus a tiled pane when the pointer enters it.";
    tile_gap: f32 = 0., "tile" => "Gap between cells in tile view in world pixels (0..1024).";
    tile_focus_grows: bool = false, "tile" => "Give the selected pane more room when entering tile view with the grid arrangement.";
    #[serde(skip_serializing_if = "is_true")]
    zoom_on_enter: bool = true, "canvas" => "Fit a pane between the sides when you enter it, then restore the previous view when you leave.";
    canvas_push: CanvasPush = CanvasPush::Live, "canvas" => "Move neighbours live, only on drop, or never so cells overlap (live, drop, off).";
    simulator_actions_per_second: u32 = 5, "simulator" => "Most taps, swipes and other actions agents make on one device each second (1..20). More wait their turn.";
    simulator_risky_tools: Vec<crate::device::Risky> = Vec::new(), "simulator" => "Tools that cannot be undone, off unless named here: uninstall (remove an app) and clear (erase an app's data, Android only). Experimental, and only in this file: no agent and no settings page can turn them on.";
    simulator_ios_agents: crate::device::Start = crate::device::Start::Act, "simulator.ios" => "Where the switch on an iOS simulator starts: act (agents may use every tool below) or look (they only see it).";
    simulator_ios_tools: Vec<crate::device::Tool> = crate::device::TOOLS.to_vec(), "simulator.ios" => "Tools agents may use on an iOS simulator in Act: tap, swipe, type, press, open (an address), launch, stop and install (an app). Looking is always allowed.";
    simulator_android_agents: crate::device::Start = crate::device::Start::Look, "simulator.android" => "Where the switch on an Android phone starts: look (agents only see it) or act. The phone goes back to this when it disconnects or its last agent is unwired.";
    simulator_android_tools: Vec<crate::device::Tool> = crate::device::TOOLS.to_vec(), "simulator.android" => "Tools agents may use on an Android phone in Act: tap, swipe, type, press, open (an address), launch, stop and install (an app). Looking is always allowed.";
    simulator_android_kill: crate::device::Kill = crate::device::Kill::Phone, "simulator.android" => "What the cut off button does to a phone: phone (disconnect it and turn debugging off on the phone, which stops every other adb user too) or connection (only disconnect Canopy).";
    simulator_android_wireless: bool = true, "simulator.android" => "Offer pairing over Wi-Fi and use phones connected that way. Only encrypted connections are used.";
    simulator_android_reconnect: bool = true, "simulator.android" => "Reconnect by itself once when a phone drops off.";
    simulator_android_max_size: u32 = 1600, "simulator.android" => "Longest side of the picture in pixels (320..4096). Applies when the phone reconnects.";
    simulator_android_max_fps: u32 = 60, "simulator.android" => "Most frames a second (1..120). Applies when the phone reconnects.";
    simulator_android_mbps: u32 = 8, "simulator.android" => "Video quality in megabits a second (1..64). Applies when the phone reconnects.";
    simulator_android_rotation: crate::device::Rotation = crate::device::Rotation::Follow, "simulator.android" => "follow (the picture turns with the phone) or locked (it stays as it was when mirroring started). Applies when the phone reconnects.";
    simulator_android_keep_awake: bool = true, "simulator.android" => "Keep a charging phone awake while it is shown. The phone's own setting comes back after. Applies when the phone reconnects.";
    simulator_android_screen_off: bool = false, "simulator.android" => "Turn the phone's own display off while it is shown here. Applies when the phone reconnects.";
    simulator_android_show_touches: bool = false, "simulator.android" => "Show a dot on the phone where it is touched. Applies when the phone reconnects.";
    simulator_android_adb: String = String::new(), "simulator.android" => "Full path of adb. Empty finds it in PATH and the Android SDK.";
    simulator_android_scrcpy: String = String::new(), "simulator.android" => "Full path of scrcpy (3, 4 or 5). Empty finds it in PATH.";
    #[serde(skip_serializing_if = "KeepCookies::is_until_quit")]
    browser_keep_cookies: KeepCookies = KeepCookies::UntilQuit, "browser" => "Browser pane cookies and site data: until_quit (deleted when Canopy quits or starts) or forever.";
    #[serde(skip_serializing_if = "OpenLinks::is_built_in")]
    browser_open_links: OpenLinks = OpenLinks::BuiltIn, "browser" => "Where HTTP and HTTPS links clicked in terminals open: built_in (a new browser tab) or default (the system browser).";
    spaces_width: f32 = 60., "spaces" => "Width of the closed spaces strip in px (52..160).";
    spaces_text_size: f32 = 11., "spaces" => "Size of the space names in the closed strip in px (9..16).";
    spaces_tools: Vec<SpacesTool> = vec![SpacesTool::Usage, SpacesTool::QuickCommands], "spaces" => "The tools at the foot of the spaces strip, top to bottom: usage (the percent used, per agent) and quick_commands. One left out moves to the tab row's menu.";
    spaces_tools_open: ToolsOpen = ToolsOpen::Hover, "spaces" => "What opens a tool's card: hover (resting the pointer on it, or a click) or click. A click keeps the card open until you click elsewhere.";
    browser_show_comments: bool = true, "browser" => "Keep your comments drawn on a page after annotating stops. The comments button beside Annotate writes it.";
    visuals_version_on: VisualVersionOn = VisualVersionOn::Turn, "visuals" => "When a visual's working file (index.svg, .png, .html and so on) is kept as a new version: turn (when an agent's turn ends, and before a restore) or save (on every saved change Canopy sees).";
    visuals_keep: u32 = 50, "visuals" => "Versions kept per visual; the oldest are deleted after each new one (0 keeps all).";
    visuals_gitignore: bool = true, "visuals" => "Write .canopy/visuals/.gitignore when Canopy first opens a project's visuals, so they stay out of git. An existing one is left alone.";
    visuals_open_live: OpenLive = OpenLive::Pane, "visuals" => "Where an HTML visual goes live when you enter it: pane (inside its pane; Linux has no embedded web view and uses the system browser) or external (the system browser).";
    visuals_new_version_toast: VersionToast = VersionToast::Away, "visuals" => "Toast a visual's new version: away (only when its pane is not on screen), always or off.";
    open_plans_in_canopy: bool = true, "agents" as "open_plans" => "Open supported agents' plan reviews in Canopy.";
    plan_approve: PlanApprove = PlanApprove::Auto, "agents" => "Mode Claude continues in after Approve or Approve with comments in a Canopy plan review: auto, accept_edits or manual. Codex keeps its own chooser.";
    agents_plan_view: PlanView = PlanView::Grid, "agents" => "Where a session's plan opens: grid (on the canvas, beside its session, both filling the space between the sides) or tab. While you work in something else a toast opens the grid.";
    agents_plan_revision: PlanRevision = PlanRevision::Show, "agents" => "When an agent revises an open plan: show (bring its tab forward at the first change and mark what changed), toast (a toast with a jump, changes marked) or off (only reload the text).";
    agents_integration: Integration = Integration::Auto, "agents" => "Put Canopy's skill and hooks into agent sessions started in Canopy terminals: auto or off.";
    agents_integration_off_for: Vec<String> = Vec::new(), "agents" => "Agents (programs.json keys such as \"codex\") that get no Canopy skill or hooks while integration is auto.";
    agents_missing_integration_toast: bool = true, "agents" => "Tell you when an agent started in a Canopy terminal is not linked to Canopy, such as codex typed without --no-daemon, and offer to open a linked one beside it.";
    agents_propose: bool = true, "agents" => "Agents may propose changes to settings, keys, themes, layouts and mods (app.propose). Each is shown to you and applied only when you say so: true or false.";
    agents_unknown_callers: UnknownCallers = UnknownCallers::Refuse, "agents" => "A canopy command from a process outside Canopy's terminals, or detached from them: refuse (only ping, status and commands answer) or ask (you approve each one).";
    agents_hook_trust: HookTrust = HookTrust::Review, "agents" => "review: the agent asks you to trust Canopy's hooks (Codex: /hooks). bypass: Canopy passes the agent's trust-bypass flag to sessions it starts, for Codex --dangerously-bypass-hook-trust, so Codex runs Canopy's hooks without asking.";
    agents_confirm: crate::tier::AgentConfirm = crate::tier::AgentConfirm::Outside, "agents" as "confirm" => "When an agent's canopy command asks you first: outside (anything past its own and wired panes and terminals), destructive (that, and closing or ending anything, its own too) or always (every change). The orchestrator follows orchestrator.confirm instead.";
    agents_allow: Vec<crate::tier::AgentAllowed> = Vec::new(), "agents" as "allow" => "What agents do without asking, added by Always allow: one agent (program@folder), one command and what it acts on, such as \"claude@/work/app: canvas.pane_read p4\". Only you can change it here. Remove an entry to be asked again.";
    space_fill: f32 = 0.04, "canvas" => "Space card tint on Home (0..1).";
    terminal_size: [u16; 2] = [100, 30], "terminal" => "New terminal pane columns and rows (20..500, 5..200).";
    zoom: f32 = 1.0, "app" => "Whole app scale (0.5..3).";
    #[serde(skip_serializing_if = "is_false")]
    run_in_background: bool = false, "app" => "On macOS, keep a Canopy Dock tile after Quit while terminals run. The menu bar icon shows whenever Canopy is open.";
    quick_commands_menu_bar: QuickMenu = QuickMenu::Auto, "quick_commands" => "macOS menu bar list of global commands: auto (a section up to submenu_after commands, a submenu above), section, submenu or off.";
    quick_commands_submenu_after: u8 = 2, "quick_commands" => "With menu_bar auto, the most commands listed directly in the menu before they move into a submenu (0..20).";
    quick_commands_running_dot: RunningDot = RunningDot::Both, "quick_commands" => "Where a small dot shows while any command runs: both (the spaces strip's button and the macOS menu bar icon), top_bar, menu_bar or off. A red dot for a failed run always shows.";
    quick_commands_pulse: bool = true, "quick_commands" => "Slowly pulse the dot of a running command in the dropdown and the menu bar.";
    quick_commands_finish_toast: bool = true, "quick_commands" => "Show a toast when a command finishes cleanly while its output is out of view. A failure always toasts.";
    orchestrator_enabled: bool = true, "orchestrator" as "enabled" => "Let an orchestrator agent control the canvas: the orchestrator role and pane list. Off: the role cannot be set, and every agent keeps to the rules in agents.confirm.";
    orchestrator_confirm: crate::tier::Confirm = crate::tier::Confirm::Destructive, "orchestrator" as "confirm" => "When the orchestrator's actions ask you first: destructive (close, stop and exit), always (every change) or never, which covers ending agents and terminals. Guarded settings (the orchestrator, agents, brain, memory, updates, trace and voice sections, and browser.keep_cookies) and writes to rules, instructions and memory always ask.";
    orchestrator_allow: Vec<crate::tier::Allowed> = Vec::new(), "orchestrator" as "allow" => "Kinds of thing the orchestrator does without asking, added by Always allow: command names such as \"agent.stop\", chat actions such as \"stop\", or one setting's changes such as \"config.set:canvas.gap\". Remove an entry to be asked again.";
    orchestrator_ask_wait: u32 = 90, "orchestrator" as "ask_wait" => "Seconds the command of an agent that asked for your approval waits for the answer (0..600). After that the answer is typed into its terminal. Keep it under the agent's own command timeout. Also how long the orchestrator has to answer an agent's question (agent.ask) before you are asked instead.";
    orchestrator_relay: RelayWhen = RelayWhen::Running, "orchestrator" as "relay" => "Who is first asked an agent's question (agent.ask): running (the orchestrator chat, when its agent already runs and is idle, and inherit is none) or off (always you).";
    orchestrator_relay_limit: u32 = 5, "orchestrator" as "relay_limit" => "Most agent questions the orchestrator is given between two of your messages (0..50).";
    orchestrator_recent_lines: u32 = 20, "orchestrator" as "recent_lines" => "Lines of recent output `canopy pane list` shows for each terminal (0..200).";
    orchestrator_max_helpers: u32 = 4, "orchestrator" as "max_helpers" => "Most helper agents the orchestrator may keep running at once (1..32). Past it, delegating is refused.";
    orchestrator_follow_space: bool = true, "orchestrator" as "follow_space" => "The orchestrator chat follows the active space's project thread. Off: it stays on the project you pick.";
    orchestrator_width: f32 = 356.0, "orchestrator" as "width" => "Width of the orchestrator in pixels until you drag its edge (320..900).";
    orchestrator_notify: NotifyWhen = NotifyWhen::Away, "orchestrator" as "notify" => "When the orchestrator notifies you that it finished, asks something, needs your approval or failed: away (only while you are not looking at it), always or never.";
    orchestrator_after_action: AfterAction = AfterAction::Quiet, "orchestrator" as "after_action" => "What happens after the orchestrator changes the canvas: quiet (the turn ends and the chat shows one line) or reply (the model says something too, which costs one more model call). It always replies when something failed.";
    orchestrator_warm: Warm = Warm::Chat, "orchestrator" as "warm" => "When the orchestrator's agent process runs: chat (from the time the chat opens until a few minutes after it closes), app (as long as Canopy runs) or message (started by your first message). No tokens are used before you write.";
    orchestrator_helper_mode: HelperMode = HelperMode::Auto, "orchestrator" as "helper_mode" => "How helpers the orchestrator starts handle permissions: auto (the agent's own automatic mode), ask (it asks in its terminal) or bypass (it never asks). Agents without such a flag in programs.json keep their own default.";
    orchestrator_instructions: bool = true, "orchestrator" as "instructions" => "Give the orchestrator your own instructions from the orchestrator folder in Canopy's home: rules.md, and the files in instructions/. Off: it reads neither.";
    orchestrator_inherit: Inherit = Inherit::None, "orchestrator" as "inherit" => "What the orchestrator's agent loads besides Canopy's own tools: none, project (the project's instructions and settings) or all (your personal MCP servers, plugins and skills too). More of it makes every step slower and use more tokens.";
    chat_trace: Fold = Fold::Collapsed, "chat" => "The steps of a turn in the orchestrator chat: collapsed (one line you can open), expanded or hidden. Failures and approvals always show.";
    chat_reasoning: Fold = Fold::Collapsed, "chat" => "The model's reasoning in the orchestrator chat: collapsed, expanded or hidden.";
    trace_enabled: bool = false, "trace" => "Write a local trace file of each orchestrator turn: its model calls and tool calls with their time, tokens and errors. Canopy never sends it anywhere.";
    trace_content: bool = false, "trace" => "Also save the text of messages and tool calls in the trace files.";
    trace_keep_days: u32 = 14, "trace" => "Days a trace file is kept (1..365).";
    #[serde(skip_serializing_if = "Option::is_none")]
    voice_provider: Option<VoiceProvider> = None, "voice" => "Who turns your speech into text: apple (on this Mac, macOS 26 or later, no key), openai, elevenlabs or local (any OpenAI compatible API at base_url). Unset: apple where it is supported, else dictation is off until you pick one in Settings, Voice. A key is in the system keychain, never here.";
    voice_model: String = String::new(), "voice" => "Speech to text model for openai, elevenlabs or local. Empty uses the provider's live model (gpt-live-transcribe, scribe_v3_live).";
    voice_base_url: String = String::new(), "voice" => "Address of any OpenAI compatible speech API, on this Mac or elsewhere, for provider = \"local\" only, such as http://localhost:8000/v1. Plain http works only for this machine.";
    voice_language: String = String::new(), "voice" => "Language you speak, as a code such as en or hi. Empty: apple uses the system language, the others detect it.";
    voice_microphone: String = String::new(), "voice" => "Id of the microphone to use, as Settings, Voice writes it. Empty follows the system's default input.";
    voice_delay: VoiceDelay = VoiceDelay::Low, "voice" => "How long OpenAI's live model listens before it writes a word: minimal, low, medium, high or xhigh. Lower shows words sooner, higher gets more of them right. Other providers ignore it.";
    voice_hints: bool = true, "voice" => "Give the speech model the names of open panes, spaces and agents, so they are spelled right. ElevenLabs charges extra for it.";
    voice_stop_after: u32 = 60, "voice" => "Seconds without a new word after which the microphone turns itself off (5..3600), the same as pressing stop. 0 never does.";
    voice_key_mode: KeyMode = KeyMode::Toggle, "voice" => "What the dictation shortcut does: toggle (press to start, press to stop) or hold (dictate while it is held).";
    voice_send: VoiceSend = VoiceSend::Review, "voice" => "What happens to a dictated message when you stop: review (it stays in the box until you send it) or auto (it is sent). Comments always wait for you.";
    voice_sounds: bool = true, "voice" => "Play a short sound when dictation starts listening and when it stops, whatever stopped it.";
    voice_button: bool = true, "voice" => "Show the microphone button. The shortcut works either way.";
    chat_markdown: bool = true, "chat" => "Draw the agent's markdown formatting in the orchestrator chat. Off shows the plain text.";
    verify_devices: crate::lease::Devices = crate::lease::Devices::PerHelper, "verify" as "devices" => "How `canopy spawn --device` gets a helper its device: per-helper (a fresh simulator or browser pane each) or shared (reuse a wired one nobody holds, else open one).";
    verify_lease_timeout: u32 = 300, "verify" as "lease_timeout" => "Seconds a helper may hold a simulator or browser pane without driving it before the lease ends (30..86400).";
    verify_memory_warning: bool = true, "verify" as "memory_warning" => "Before a new simulator boots, warn when free memory is low (under 1.5 GB) with a way to share devices instead. While low, an agent's `--device sim` spawn is refused.";
    updates_check: bool = true, "updates" => "Once at start, ask github.com whether a newer Canopy release exists and offer it in a toast: one request, no timer, nothing sent but the request. Check for Updates in the Help menu works either way.";
    run_enabled: bool = true, "run" => "Let `canopy run` run a list of steps. Each step is permission checked as if run alone.";
    run_timeout: u32 = 60, "run" => "Seconds one `canopy run` may work before it stops (1..600). Time you take to answer it does not count.";
    run_js: bool = true, "run" => "Let `canopy run --js` run a script that makes steps. Each step is permission checked as if run alone.";
    run_activity: RunActivity = RunActivity::Pill, "run" => "What shows when an agent's run ends: pill (on its pane, a click lists the steps), toast (only while you are not looking at that pane) or off.";
    memory_enabled: bool = true, "memory" => "Keep the orchestrator's local memory (profile, project cards, notes, journal) and load a short summary of it at session start. Off: nothing is read or written.";
    memory_boot_budget: u32 = 1500, "memory" => "Most tokens (estimated as characters / 4) of memory loaded at every session start (100..20000). Lowest priority parts are trimmed first.";
    memory_boot: MemoryBoot = MemoryBoot::Index, "memory" => "What the orchestrator reads of its memory at session start: index (the profile and one line per note; it looks up the rest when needed) or full (the project card and the latest journal too).";
    memory_review: ReviewMode = ReviewMode::Ask, "memory" => "What happens to memory changes the tidy or a helper proposes: ask (list them in review.md for you to accept or reject), auto (apply and log them) or off (drop them).";
    memory_tidy_model: String = String::new(), "memory" => "Model for the memory tidy. Empty uses the active brain's model; a cheaper model of the same provider is allowed.";
    memory_profile_cap: u32 = 2000, "memory" => "Most characters in profile.md (200..20000). A longer write is refused: condense first.";
    memory_project_cap: u32 = 3000, "memory" => "Most characters in one project card (200..20000). A longer write is refused: condense first.";
    thread_compact_at: f32 = 0.7, "thread" => "Share of the brain's context a thread may fill before older turns are folded into the running summary (0.1..0.95). Read by the orchestrator chat.";
    thread_keep_turns: u32 = 20, "thread" => "Most recent turns kept word for word when a thread is compacted (1..1000). Read by the orchestrator chat.";
    desktop_notifications: bool = true, "app" => "Show desktop notifications (macOS, and Linux through notify-send) for agent alerts when Canopy is in the background.";
    notify_templated: bool = true, "notify" => "Show the typed notifications (a question, a permission request, a finished turn, a usage limit, a failure) from agents' own hooks, canopy notify --kind and panes. Hook ones cost no tokens.";
    notify_written: bool = true, "notify" => "Show the short notes sent with canopy notify and by panes.";
    notify_max_words: u8 = 15, "notify" => "Most words a canopy notify note may have (1..50); a longer one is refused. Also bounds the text of the other kinds, except a question.";
    notify_question_max_words: u8 = 20, "notify" => "Most words of a question shown in its notification (1..50).";
    notify_min_interval: u32 = 30, "notify" => "Seconds a pane must wait between two notifications (0..3600); one for the same event never repeats.";
    notify_question: bool = true, "notify" => "Notify when an agent has a question for you, or sits idle waiting for you.";
    notify_permission: bool = true, "notify" => "Notify when an agent asks for your permission.";
    notify_finished: bool = true, "notify" => "Notify when an agent finishes a turn while you are elsewhere.";
    notify_usage: bool = true, "notify" => "Notify when an agent hits its usage limit.";
    notify_failed: bool = true, "notify" => "Notify when an agent stops with an error.";
    sounds: Sounds = Sounds::default(), "app" => "Attention sounds: enabled, done and blocked file overrides.";
    layout: String = "docked".into(), "app" => "The window's layout: docked (panels beside the canvas), islands (panels float over it), or the name of your own in layouts/.";
    #[serde(skip_serializing_if = "Option::is_none")]
    core: Option<String> = None, "app" => "Core binary override, read at startup. Unset: PATH, the login shell's PATH, then the usual install folders.";
    #[serde(skip_serializing_if = "Option::is_none")]
    font: Option<String> = None, "terminal" => "Terminal font where the layout leaves it unset.";
    #[serde(skip_serializing_if = "Option::is_none")]
    font_size: Option<f32> = None, "terminal" => "Terminal font size where the layout leaves it unset.";
    font_ligatures: bool = false, "terminal" => "Enable programming ligatures.";
    terminal_line_height: f32 = 1.0, "terminal" => "Terminal row height multiplier (0.8..2).";
    terminal_scroll_speed: f32 = 1.0, "terminal" => "Terminal scroll multiplier (0.1..5).";
    #[serde(skip_serializing_if = "Option::is_none")]
    ui_font: Option<String> = None, "app" => "Panel font where the layout leaves it unset.";
    #[serde(skip_serializing_if = "is_true")]
    clipboard_write: bool = true, "terminal" => "Allow terminal programs to copy text locally (OSC 52, up to 1 MiB). They can never read the clipboard.";
    #[serde(skip_serializing_if = "is_true")]
    pane_scrollbars: bool = true, "terminal" as "scrollbars" => "Show terminal scrollback thumbs.";
    minimum_contrast: f32 = 1.0, "terminal" => "Terminal text contrast threshold (1..21). Text below it is drawn near-white or near-black; 1 leaves program colors alone.";
    #[serde(skip_serializing_if = "OptionAsAlt::is_auto")]
    option_as_alt: OptionAsAlt = OptionAsAlt::Auto, "app" => "macOS Option key in terminals: auto (Alt on US, US International, ABC and ABC-India layouts, else types characters), on, off, or only the left or right key.";
    #[serde(skip_serializing_if = "Appearance::is_system")]
    appearance: Appearance = Appearance::System, "theme" => "Follow system appearance, or force light or dark.";
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<crate::layout::ThemeChoice> = None, "theme" as "name" => "Theme name or light/dark names; unset follows the layout.";
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    colors: BTreeMap<String, String> = BTreeMap::new(), "theme" => "Theme color overrides by name.";
    brain_active: String = "claude".into(), "brain" as "active" => "The brain the orchestrator chat starts with: a profile defined under [brains], or an agent key from programs.json (claude, codex) that can run headless. A change applies on the next turn.";
    brain_fallback: Vec<String> = vec!["codex".into()], "brain" as "fallback" => "Brains offered, in order, when the active one fails or hits its limit. The active brain is skipped if listed.";
    brain_switch: BrainSwitch = BrainSwitch::Ask, "brain" as "switch" => "When the active brain fails or hits its limit: ask (offer the fallback), auto (switch to the first fallback and say so) or off (only report it).";
    brain_models_last: Vec<String> = vec!["fable".into()], "brain" as "models_last" => "Models listed at the bottom of the chat's model menu, below every brain's: any whose id or name contains one of these words. The default keeps Fable last, as it runs on usage credits only. [] keeps the lists' own order.";
    brain_list_models: bool = true, "brain" as "list_models" => "Ask each API brain's endpoint (the base_url you configured) for its models when the chat opens, when the brain changes and after a key is saved or removed. Off lists only the profile's model.";
}

/// What the chat pane does when the active brain fails or reaches its limit (`[brain] switch`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrainSwitch {
    /// Offer the fallback brains and wait for the person.
    #[default]
    Ask,
    /// Switch to the first fallback and tell the person.
    Auto,
    /// Only report the failure.
    Off,
}

/// When the orchestrator notifies (`[orchestrator] notify`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyWhen {
    /// Only while the person is not looking at the chat.
    #[default]
    Away,
    Always,
    Never,
}

/// Who turns speech into text (`[voice] provider`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceProvider {
    /// The speech recognition of macOS, on this machine.
    Apple,
    Openai,
    Elevenlabs,
    /// Any OpenAI compatible API at `voice.base_url`.
    Local,
}

/// How much audio OpenAI's live model hears before it writes (`[voice] delay`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceDelay {
    Minimal,
    #[default]
    Low,
    Medium,
    High,
    Xhigh,
}

/// How a running `canopy run` shows (`[run] activity`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunActivity {
    #[default]
    Pill,
    Toast,
    Off,
}

/// What the dictation shortcut does (`[voice] key_mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyMode {
    #[default]
    Toggle,
    Hold,
}

/// What stopping dictation does with a chat message (`[voice] send`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSend {
    #[default]
    Review,
    Auto,
}

/// What the orchestrator's agent CLI loads of the person's own setup (`[orchestrator] inherit`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inherit {
    #[default]
    None,
    Project,
    All,
}

/// What follows a successful change by the orchestrator (`[orchestrator] after_action`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterAction {
    #[default]
    Quiet,
    Reply,
}

/// Whether the orchestrator is first asked an agent's question (`[orchestrator] relay`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayWhen {
    Off,
    #[default]
    Running,
}

/// When the orchestrator's agent process runs (`[orchestrator] warm`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Warm {
    #[default]
    Chat,
    App,
    Message,
}

/// The permission mode of helpers the orchestrator starts (`[orchestrator] helper_mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperMode {
    #[default]
    Auto,
    Ask,
    Bypass,
}

/// How a part of the chat that is not the answer shows (`[chat] trace` and `reasoning`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fold {
    #[default]
    Collapsed,
    Expanded,
    Hidden,
}

/// What is loaded of the memory at session start (`[memory] boot`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryBoot {
    #[default]
    Index,
    Full,
}

/// What happens to a proposed memory change (`[memory] review`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewMode {
    #[default]
    Ask,
    Auto,
    Off,
}

/// Whether Canopy puts its skill and hooks into agent sessions (`[agents] integration`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Integration {
    #[default]
    Auto,
    Off,
}

/// What a command from a process Canopy cannot place gets (`[agents] unknown_callers`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownCallers {
    #[default]
    Refuse,
    /// The user approves each command.
    Ask,
}

/// How an agent that reviews hooks before running them treats Canopy's (`[agents] hook_trust`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookTrust {
    /// The agent's own review, such as Codex's /hooks.
    #[default]
    Review,
    /// Sessions Canopy starts get the agent's `trust_bypass` arguments.
    Bypass,
}

impl Person {
    /// What programs.rs needs from `[agents]` to launch sessions and fill terminal environments.
    pub fn integration(&self) -> crate::programs::Integration {
        crate::programs::Integration {
            off: match self.agents_integration { Integration::Auto => false, Integration::Off => true },
            off_for: self.agents_integration_off_for.clone(),
            bypass_trust: match self.agents_hook_trust { HookTrust::Review => false, HookTrust::Bypass => true },
        }
    }
}

/// When a visual's working copy becomes a new version (`[visuals] version_on`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualVersionOn {
    /// When an agent's turn ends: one version per turn, however many edits it made.
    #[default]
    Turn,
    /// On every saved change Canopy sees to an open visual.
    Save,
}

/// Where an HTML visual goes live (`[visuals] open_live`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenLive {
    /// Inside its pane, where the platform embeds a web view (macOS); else the system browser.
    #[default]
    Pane,
    /// The system browser.
    External,
}

/// When a visual's new version toasts (`[visuals] new_version_toast`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionToast {
    /// Only when no pane showing it is on screen.
    #[default]
    Away,
    Always,
    Off,
}

/// The permission mode an approved plan continues in. Claude only: Codex has no hook for it.
/// The setting defaults to Auto; Manual here is what a reply that names no mode means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanApprove {
    /// Ask before each edit, like Claude's "Yes, manually approve edits".
    #[default]
    Manual,
    AcceptEdits,
    Auto,
}

/// Where a session's plan opens (`[agents] plan_view`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanView {
    #[default]
    Grid,
    Tab,
}

/// What happens when an agent rewrites an open plan (`[agents] plan_revision`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanRevision {
    /// Bring the plan's tab forward at the first change and mark the changes.
    #[default]
    Show,
    /// Toast with a jump; the changes are marked.
    Toast,
    /// Only reload the text.
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderPosition {
    Top,
    Bottom,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderButtons {
    Hover,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderButton {
    Color,
    OpenAsTab,
    Fit,
    Close,
    SplitRight,
    SplitDown,
    Zoom,
    Connect,
    Orchestrator,
    Source,
    Search,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperPosition {
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectModifier {
    Shift,
    Alt,
    None,
}

/// How the Changes tab draws a diff (`[changes] view`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffView {
    #[default]
    Unified,
    Split,
}

/// Where the canvas toolbar is in tile view (`[tile] toolbar`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileToolbar {
    #[default]
    Tucked,
    Shown,
}

/// What zooming out of an open grid does (`[tile] zoom_out`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileZoomOut {
    #[default]
    Keep,
    Ungroup,
}

/// What Left and Right do in an open grid (`[tile] arrows`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileArrows {
    #[default]
    Leave,
    Stay,
}

/// What the user's split of a canvas pane does (`[canvas] split`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasSplit {
    #[default]
    Grid,
    Beside,
}

/// The press that opens a grid left on the canvas (`[tile] open_on`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileOpenOn {
    #[default]
    Click,
    DoubleClick,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitCwd {
    Follow,
    Home,
}

/// Where quick commands appear in the macOS menu bar menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickMenu {
    /// A section, or a submenu once there are more than `submenu_after` commands.
    #[default]
    Auto,
    Section,
    Submenu,
    Off,
}

/// What opens the card of a tool at the foot of the spaces strip (`[spaces] tools_open`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolsOpen {
    #[default]
    Hover,
    Click,
}

/// A tool at the foot of the spaces strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpacesTool {
    Usage,
    QuickCommands,
}

/// Where the "a quick command is running" dot shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunningDot {
    #[default]
    Both,
    TopBar,
    MenuBar,
    Off,
}

impl RunningDot {
    /// On the quick commands button in the spaces strip.
    pub fn top_bar(self) -> bool {
        match self { Self::Both | Self::TopBar => true, Self::MenuBar | Self::Off => false }
    }
    /// On the Canopy icon in the macOS menu bar.
    pub fn menu_bar(self) -> bool {
        match self { Self::Both | Self::MenuBar => true, Self::TopBar | Self::Off => false }
    }
}

/// When neighbours move while a canvas cell is manipulated (`[canvas] push`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CanvasPush {
    #[default]
    Live,
    Drop,
    Off,
}

/// How long browser panes keep cookies and website data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeepCookies {
    #[default]
    UntilQuit,
    Forever,
}

impl KeepCookies {
    fn is_until_quit(&self) -> bool {
        *self == Self::UntilQuit
    }
}

/// `bar.panes`: what the pane list at the bottom shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarPanes {
    #[default]
    Agents,
    All,
}

/// `canvas.pane_color`: how a free pane shows its color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasPaneColor {
    #[default]
    Auto,
    Border,
    Haze,
}

impl CanvasPaneColor {
    pub fn tint(self) -> Option<ai_elements::Tint> {
        match self { Self::Auto => None, Self::Border => Some(ai_elements::Tint::Border), Self::Haze => Some(ai_elements::Tint::Haze) }
    }
}

/// `tile.pane_color`: how a cell of the grid shows its pane's color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TilePaneColor {
    #[default]
    Off,
    Border,
    Haze,
}

impl TilePaneColor {
    pub fn tint(self) -> Option<ai_elements::Tint> {
        match self { Self::Off => None, Self::Border => Some(ai_elements::Tint::Border), Self::Haze => Some(ai_elements::Tint::Haze) }
    }
}

/// Where a new pane lands (`canvas.new_pane_at`). Each falls back to the next one down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewPaneAt {
    /// Under the mouse.
    #[default]
    Cursor,
    /// Beside the pane in use.
    Focus,
    /// The middle of the view.
    ViewCenter,
}

/// Which side of its agent a plan stands on (`plan.side`); also the side one pane opens on
/// beside another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Right,
    Left,
}

/// Where a new browser or simulator opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewBrowser {
    #[default]
    Tab,
    Canvas,
}

/// Where Canopy opens links.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenLinks {
    #[default]
    BuiltIn,
    Default,
}

impl OpenLinks {
    fn is_built_in(&self) -> bool {
        *self == Self::BuiltIn
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    fn is_system(&self) -> bool {
        *self == Appearance::System
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OptionAsAlt {
    #[default]
    Auto,
    Off,
    On,
    Left,
    Right,
}

impl OptionAsAlt {
    fn is_auto(&self) -> bool {
        *self == Self::Auto
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_true(b: &bool) -> bool {
    *b
}

/// What the app runs with: the shown layout's look over the defaults, at
/// the person's zoom. Everything reads this one value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub pane_header_position: HeaderPosition,
    pub pane_header_height: f32,
    pub pane_helper_position: HelperPosition,
    pub terminal_copy_on_select: bool,
    pub terminal_select_modifier: SelectModifier,
    pub terminal_cursor_color: String,
    pub terminal_trim_trailing_spaces: bool,
    /// Cell and space gap in world pixels.
    pub canvas_gap: f32,
    /// Whether neighbours move during a drag or on release.
    pub canvas_push: CanvasPush,
    pub browser_keep_cookies: KeepCookies,
    pub browser_open_links: OpenLinks,
    /// Space background opacity.
    pub space_fill: f32,
    /// Columns and rows of a new terminal pane.
    pub terminal_size: [u16; 2],
    pub font_family: String,
    pub font_size: f32,
    pub font_ligatures: bool,
    /// Cell height multiplier, 0.8..2.
    pub terminal_line_height: f32,
    /// Wheel and trackpad scroll multiplier, 0.1..5.
    pub terminal_scroll_speed: f32,
    pub ui_font_family: String,
    pub ui_font_size: f32,
    /// How big the whole app is drawn (1 = as designed). The zoom keys change it.
    pub zoom: f32,
    /// The theme showing: a preset or a file in themes/.
    pub theme: String,
    /// The layout's theme for each appearance (the same one twice when it names one).
    pub theme_light: String,
    pub theme_dark: String,
    /// Whether the window is dark now (the person's `appearance`, else the system's).
    pub dark: bool,
    /// Any theme color by name (see `theme()` in canopy.d.ts), `#rrggbb` or `#rrggbbaa`.
    pub colors: BTreeMap<String, String>,
    /// A draggable scroll position thumb at a terminal pane's right edge.
    pub pane_scrollbars: bool,
    /// Space between a terminal's edge and its text, in px: [x, y].
    pub terminal_padding: [f32; 2],
    /// 0..1: below 1, what's behind a terminal shows through.
    pub terminal_opacity: f32,
    pub clipboard_write: bool,
    pub minimum_contrast: f32,
    pub option_as_alt: OptionAsAlt,
    /// The layout's frame values.
    pub shell: crate::layout::Shell,
    pub sounds: Sounds,
    pub desktop_notifications: bool,
    #[serde(skip)]
    pub notify: Notify,
}

/// How notifications are shaped (`[notify]`), read where an event arrives.
#[derive(Clone, Debug, PartialEq)]
pub struct Notify {
    pub templated: bool,
    pub written: bool,
    pub max_words: usize,
    pub question_max_words: usize,
    pub min_interval_ms: u64,
    pub question: bool,
    pub permission: bool,
    pub finished: bool,
    pub usage: bool,
    pub failed: bool,
}

impl Default for Notify {
    fn default() -> Self {
        Notify { templated: true, written: true, max_words: 15, question_max_words: 20, min_interval_ms: 30_000, question: true, permission: true, finished: true, usage: true, failed: true }
    }
}

impl Notify {
    pub fn of(person: &Person) -> Notify {
        Notify {
            templated: person.notify_templated, written: person.notify_written,
            max_words: person.notify_max_words as usize, question_max_words: person.notify_question_max_words as usize, min_interval_ms: u64::from(person.notify_min_interval) * 1000,
            question: person.notify_question, permission: person.notify_permission, finished: person.notify_finished,
            usage: person.notify_usage, failed: person.notify_failed,
        }
    }
}

/// Attention sounds: when an agent needs you, and when one finished while you
/// weren't looking. `done` / `blocked`: an MP3 file instead of the bundled one
/// (absolute, or relative to ~/.config/canopy).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sounds {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
}

impl Default for Sounds {
    fn default() -> Self {
        Sounds { enabled: true, done: None, blocked: None }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let person = Person::default();
        Settings {
            pane_header_position: person.pane_header_position,
            pane_header_height: person.pane_header_height,
            pane_helper_position: person.pane_helper_position,
            terminal_copy_on_select: person.terminal_copy_on_select,
            terminal_select_modifier: person.terminal_select_modifier,
            terminal_cursor_color: person.terminal_cursor_color.clone(),
            terminal_trim_trailing_spaces: person.terminal_trim_trailing_spaces,
            canvas_gap: person.canvas_gap,
            canvas_push: person.canvas_push,
            browser_keep_cookies: person.browser_keep_cookies,
            browser_open_links: person.browser_open_links,
            space_fill: person.space_fill,
            terminal_size: person.terminal_size,
            font_family: DEFAULT_FONT.into(),
            font_size: 14.0,
            font_ligatures: false,
            terminal_line_height: 1.0,
            terminal_scroll_speed: 1.0,
            ui_font_family: "Geist".into(),
            ui_font_size: 13.0,
            zoom: 1.0,
            theme: DEFAULT_DARK.into(),
            theme_light: DEFAULT_LIGHT.into(),
            theme_dark: DEFAULT_DARK.into(),
            dark: true,
            colors: BTreeMap::new(),
            pane_scrollbars: true,
            terminal_padding: [5.0, 3.0],
            terminal_opacity: 1.0,
            clipboard_write: true,
            minimum_contrast: 1.0,
            option_as_alt: OptionAsAlt::Auto,
            shell: crate::layout::Shell::default(),
            sounds: Sounds::default(),
            desktop_notifications: true,
            notify: Notify::default(),
        }
    }
}

impl Settings {
    pub fn compose(person: &Person, look: &crate::layout::Look, system_dark: bool) -> Settings {
        let d = Settings::default();
        let mut colors = person.colors.clone();
        for (name, value) in look.colors.iter().flatten() {
            // A color the layout points at another one is a default: the user's own value stands.
            if value.starts_with('#') || !colors.contains_key(name) { colors.insert(name.clone(), value.clone()); }
        }
        let dark = match person.appearance {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        };
        let (theme_light, theme_dark) = match look.theme.as_ref().or(person.theme.as_ref()) {
            Some(c) => (c.pick(false).to_owned(), c.pick(true).to_owned()),
            None => (DEFAULT_LIGHT.to_owned(), DEFAULT_DARK.to_owned()),
        };
        Settings {
            pane_header_position: person.pane_header_position,
            pane_header_height: person.pane_header_height,
            pane_helper_position: person.pane_helper_position,
            terminal_copy_on_select: person.terminal_copy_on_select,
            terminal_select_modifier: person.terminal_select_modifier,
            terminal_cursor_color: person.terminal_cursor_color.clone(),
            terminal_trim_trailing_spaces: person.terminal_trim_trailing_spaces,
            canvas_gap: person.canvas_gap,
            canvas_push: person.canvas_push,
            browser_keep_cookies: person.browser_keep_cookies,
            browser_open_links: person.browser_open_links,
            space_fill: person.space_fill,
            terminal_size: person.terminal_size,
            // The layout's own, else the person's, else Canopy's.
            font_family: look.font.clone().or(person.font.clone()).unwrap_or(d.font_family),
            font_size: look.font_size.or(person.font_size).unwrap_or(d.font_size),
            font_ligatures: person.font_ligatures,
            terminal_line_height: look.terminal_line_height.unwrap_or(person.terminal_line_height).clamp(0.8, 2.0),
            terminal_scroll_speed: look.terminal_scroll_speed.unwrap_or(person.terminal_scroll_speed).clamp(0.1, 5.0),
            ui_font_family: look.ui_font.clone().or(person.ui_font.clone()).unwrap_or(d.ui_font_family),
            ui_font_size: d.ui_font_size,
            zoom: person.zoom,
            theme: if dark { theme_dark.clone() } else { theme_light.clone() },
            theme_light,
            theme_dark,
            dark,
            colors,
            pane_scrollbars: person.pane_scrollbars,
            terminal_padding: look.terminal_padding.unwrap_or(d.terminal_padding),
            terminal_opacity: look.terminal_opacity.unwrap_or(1.0).clamp(0.0, 1.0),
            sounds: person.sounds.clone(),
            desktop_notifications: person.desktop_notifications,
            notify: Notify::of(person),
            clipboard_write: person.clipboard_write,
            minimum_contrast: person.minimum_contrast,
            option_as_alt: person.option_as_alt,
            shell: look.shell.clone().unwrap_or_default(),
        }
    }
}

pub fn parse_hex(s: &str) -> Option<Hsla> {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok()?;
    let (rgb, a) = match h.len() {
        6 => (v, 255),
        8 => (v >> 8, v & 255),
        _ => return None,
    };
    Some(
        Rgba {
            r: ((rgb >> 16) & 255) as f32 / 255.0,
            g: ((rgb >> 8) & 255) as f32 / 255.0,
            b: (rgb & 255) as f32 / 255.0,
            a: a as f32 / 255.0,
        }
        .into(),
    )
}

pub fn rgb(s: &str) -> Rgb {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h.get(..6).unwrap_or(h), 16).unwrap_or(0xff00ff);
    Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Flattens a terminal color onto its opaque background.
pub fn rgb_on(s: &str, background: Rgb) -> Rgb {
    let Some(color) = parse_hex(s) else { return rgb(s); };
    let color: Rgba = color.into();
    let blend = |foreground: f32, background: u8| (foreground * 255.0 * color.a + background as f32 * (1.0 - color.a)).round() as u8;
    Rgb(blend(color.r, background.0), blend(color.g, background.1), blend(color.b, background.2))
}

impl Settings {
    /// Problems an agent should hear about before the file is applied.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for name in [&self.theme_light, &self.theme_dark] {
            if let Err(e) = palette(name) {
                out.push(e);
            }
        }
        out.dedup();
        let theme = std::cell::LazyCell::new(|| palette(&self.theme).map(|(p, colors)| resolve(&p, &colors)).unwrap_or_default());
        for (k, v) in &self.colors {
            if parse_hex(v).is_none() && !theme.contains_key(v) {
                out.push(format!("colors.{k}: {v:?} is not #rrggbb, #rrggbbaa or the name of a theme color"));
            }
        }
        if !(1.0..=21.0).contains(&self.minimum_contrast) {
            out.push(format!("minimum_contrast {} is outside 1..21", self.minimum_contrast));
        }
        if !(6.0..=72.0).contains(&self.font_size) {
            out.push(format!("font_size {} is outside 6..72", self.font_size));
        }
        out
    }
}

pub fn path() -> std::path::PathBuf {
    crate::config::path()
}

thread_local! {
    static CURRENT: RefCell<(Rc<Settings>, Rc<Theme>)> =
        RefCell::new((Rc::new(Settings::default()), Rc::new({ let (p, o) = palette(DEFAULT_DARK).expect("built-in dark theme"); resolve(&p, &o) })));
}

const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 3.0;

pub fn get() -> Rc<Settings> {
    CURRENT.with(|c| c.borrow().0.clone())
}

/// The resolved theme: every color by name.
pub fn theme() -> Rc<Theme> {
    CURRENT.with(|c| c.borrow().1.clone())
}

/// A theme color as GPUI paint (magenta if missing, so mistakes show).
pub fn color(name: &str) -> Hsla {
    theme().get(name).and_then(|v| parse_hex(v)).unwrap_or(gpui::hsla(0.83, 1.0, 0.5, 1.0))
}

/// Whether [`color_or_literal`] knows it.
pub fn is_color(v: &str) -> bool { if v.starts_with('#') { parse_hex(v).is_some() } else { theme().contains_key(v) } }

/// A theme color name, or a literal `#rrggbb[aa]`.
pub fn color_or_literal(v: &str) -> Hsla {
    parse_hex(v).unwrap_or_else(|| color(v))
}

/// Reads config.toml (creating or migrating it first), or says why it can't be used.
/// The settings as the file says, with no side effects: defaults when it is missing or broken.
/// For CLI entry points that must not write config.toml (`canopy memory`, hooks).
pub fn read_person() -> Person {
    std::fs::read_to_string(path()).ok().and_then(|text| parse_person(&text).ok()).unwrap_or_default()
}

pub fn load_person() -> Result<Person, String> {
    crate::config::ensure();
    let text = std::fs::read_to_string(path()).map_err(|e| e.to_string())?;
    parse_person(&text)
}

pub(crate) fn parse_person(text: &str) -> Result<Person, String> {
    let root = crate::config::parse(text)?;
    let mut person = person_from(crate::config::settings(&root))?;
    crate::brain::profile::Profiles::from_root(&root)?.check(&person)?;
    // The active brain is no fallback for itself. Not an error: `active = "codex"` alone meets the
    // default list.
    person.brain_fallback.retain(|name| *name != person.brain_active);
    Ok(person)
}

/// `Person` from its flat JSON (config.toml's sections already flattened), checked.
fn person_from(flat: serde_json::Map<String, serde_json::Value>) -> Result<Person, String> {
    let person: Person = serde_json::from_value(flat.into()).map_err(|e| format!("config.toml: {e}"))?;
    let valid_color = |value: &str| {
        if value.starts_with('#') { parse_hex(value).is_some() }
        else { !value.is_empty() && value.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')) }
    };
    for (valid, problem) in [
        ((ZOOM_MIN..=ZOOM_MAX).contains(&person.zoom), "app.zoom must be in 0.5..3"),
        (crate::mods::valid_name(&person.layout), "app.layout must be docked, islands or the name of a layout in layouts/"),
        ((0.0..=256.0).contains(&person.canvas_fit_padding), "canvas.fit_padding must be in 0..256"),
        ((0.0..=1024.0).contains(&person.canvas_gap), "canvas.gap must be in 0..1024"),
        ((0.1..=1.0).contains(&person.canvas_drawing_opacity), "canvas.drawing_opacity must be in 0.1..1"),
        ((20.0..=48.0).contains(&person.pane_header_height), "pane.header.height must be in 20..48"),
        (person.canvas_corner_radius.is_none_or(|radius| (0.0..=32.0).contains(&radius)), "canvas.corner_radius must be in 0..32"),
        ((0.0..=32.0).contains(&person.tile_divider_width), "tile.divider_width must be in 0..32"),
        ((0.3..=1.0).contains(&person.tile_dim_inactive), "tile.dim_inactive must be in 0.3..1"),
        ((1.0..=1024.0).contains(&person.tile_min_pane), "tile.min_pane must be in 1..1024"),
        ((0.05..=0.95).contains(&person.tile_split_ratio), "tile.split_ratio must be in 0.05..0.95"),
        ((1.0..=1024.0).contains(&person.tile_resize_step), "tile.resize_step must be in 1..1024"),
        (valid_color(&person.tile_divider_color), "tile.divider_color must be a theme token or #rrggbb[aa]"),
        ((0.0..=8.0).contains(&person.tile_focus_border_width), "tile.focus_border_width must be in 0..8"),
        ((0.5..=4.0).contains(&person.tile_text_zoom), "tile.text_zoom must be in 0.5..4"),
        ((52.0..=160.0).contains(&person.spaces_width), "spaces.width must be in 52..160"),
        ((9.0..=16.0).contains(&person.spaces_text_size), "spaces.text_size must be in 9..16"),
        (valid_color(&person.tile_focus_border_color), "tile.focus_border_color must be a theme token or #rrggbb[aa]"),
        (valid_color(&person.tile_drop_color), "tile.drop_color must be a theme token or #rrggbb[aa]"),
        (person.canvas_focus_border_color.as_deref().is_none_or(valid_color), "canvas.focus_border_color must be a theme token or #rrggbb[aa]"),
        (valid_color(&person.terminal_cursor_color), "terminal.cursor_color must be a theme token or #rrggbb[aa]"),
        ((0.0..=1024.0).contains(&person.tile_gap), "tile.gap must be in 0..1024"),
        ((100..=20000).contains(&person.memory_boot_budget), "memory.boot_budget must be in 100..20000"),
        ((200..=20000).contains(&person.memory_profile_cap), "memory.profile_cap must be in 200..20000"),
        ((200..=20000).contains(&person.memory_project_cap), "memory.project_cap must be in 200..20000"),
        ((0.1..=0.95).contains(&person.thread_compact_at), "thread.compact_at must be in 0.1..0.95"),
        ((1..=1000).contains(&person.thread_keep_turns), "thread.keep_turns must be in 1..1000"),
        ((0.0..=1.0).contains(&person.space_fill), "canvas.space_fill must be in 0..1"),
        ((0..=200).contains(&person.orchestrator_recent_lines), "orchestrator.recent_lines must be in 0..200"),
        ((320.0..=900.0).contains(&person.orchestrator_width), "orchestrator.width must be in 320..900"),
        (u64::from(person.orchestrator_ask_wait) <= crate::control::MAX_ASK_WAIT, "orchestrator.ask_wait must be in 0..600"),
        (person.orchestrator_relay_limit <= 50, "orchestrator.relay_limit must be in 0..50"),
        ((1..=365).contains(&person.trace_keep_days), "trace.keep_days must be in 1..365"),
        (person.plan_pulse_seconds <= 30, "plan.pulse_seconds must be in 0..30"),
        ((1..=32).contains(&person.orchestrator_max_helpers), "orchestrator.max_helpers must be in 1..32"),
        (person.voice_base_url.is_empty() || ["http://", "https://"].iter().any(|p| person.voice_base_url.starts_with(p)), "voice.base_url must start with http:// or https://"),
        (person.voice_stop_after == 0 || (5..=3600).contains(&person.voice_stop_after), "voice.stop_after must be 0 or in 5..3600"),
        ((1..=20).contains(&person.simulator_actions_per_second), "simulator.actions_per_second must be in 1..20"),
        ((320..=4096).contains(&person.simulator_android_max_size), "simulator.android.max_size must be in 320..4096"),
        ((1..=120).contains(&person.simulator_android_max_fps), "simulator.android.max_fps must be in 1..120"),
        ((1..=64).contains(&person.simulator_android_mbps), "simulator.android.mbps must be in 1..64"),
        ([&person.simulator_android_adb, &person.simulator_android_scrcpy].iter().all(|s| s.is_empty() || std::path::Path::new(s).is_absolute() && !s.contains('\0')), "simulator.android.adb and simulator.android.scrcpy must be full paths"),
        ((30..=86400).contains(&person.verify_lease_timeout), "verify.lease_timeout must be in 30..86400"),
        ((1..=50).contains(&person.notify_max_words), "notify.max_words must be in 1..50"),
        ((1..=50).contains(&person.notify_question_max_words), "notify.question_max_words must be in 1..50"),
        ((1..=600).contains(&person.run_timeout), "run.timeout must be in 1..600"),
        ((0..=3600).contains(&person.notify_min_interval), "notify.min_interval must be in 0..3600"),
        ((20..=500).contains(&person.terminal_size[0]) && (5..=200).contains(&person.terminal_size[1]), "terminal.size must be [columns 20..500, rows 5..200]"),
    ] {
        if !valid { return Err(format!("config.toml: {problem}")); }
    }
    for (key, template) in [("format", &person.pane_title_format), ("detail", &person.pane_title_detail)] {
        format_pane_title(template, [""; 7]).map_err(|error| format!("config.toml: pane.title.{key}: {error}"))?;
    }
    Ok(person)
}

/// Expand a header template once. Text from a terminal is never interpreted as a template.
pub fn format_pane_title(mut template: &str, values: [&str; 7]) -> Result<String, String> {
    const TOKENS: [&str; 7] = ["name", "program", "title", "cwd", "branch", "agent", "status"];
    let mut text = String::new();
    while let Some((literal, token)) = template.split_once('{') {
        let (token, rest) = token.split_once('}').ok_or("unclosed token")?;
        let index = TOKENS.iter().position(|known| *known == token)
            .ok_or_else(|| format!("unknown token {{{token}}}"))?;
        let value = values[index];
        let literal = if token == "branch" && value.is_empty() {
            literal.strip_suffix(" · ").unwrap_or(literal)
        } else {
            literal
        };
        text.push_str(literal);
        text.push_str(value);
        template = rest;
    }
    text.push_str(template);
    Ok(text)
}

/// The entries of config.toml that no setting reads, each with a close spelling when there
/// is exactly one. A warning only: the rest of the file still applies.
pub fn unknown_keys(text: &str) -> Option<String> {
    let root = crate::config::parse(text).ok()?;
    let known: Vec<String> = SPECS.iter().map(Spec::dotted).collect();
    // Gone with the old look (the orchestrator is on the right, tiles are square, `tile.toolbar`
    // replaced `tile.hide_toolbar`, the status strip went with `main`). An old one is no mistake.
    let gone = ["orchestrator.side", "tile.hide_toolbar", "tile.corner_radius", "tile.above_status", "status", "status.background", "status.tile_background"];
    let found: Vec<String> = crate::config::unknown(&root).into_iter().filter(|key| !gone.contains(&key.as_str())).map(|key| {
        let mut close: Vec<_> = known.iter().map(|k| (distance(&key, k), k)).filter(|(d, _)| *d <= 2).collect();
        close.sort();
        match close.as_slice() {
            [(d, k), rest @ ..] if rest.first().is_none_or(|(next, _)| next > d) => format!("unknown key `{key}`, did you mean `{k}`?"),
            _ => format!("unknown key `{key}`"),
        }
    }).collect();
    (!found.is_empty()).then(|| format!("config.toml: {}", found.join("; ")))
}

/// JSON diagnostics shared by the hand-edited JSON files (programs.json, layouts).
pub fn json_error(file: &str, error: serde_json::Error) -> String {
    format!("{file}:{}:{}: {error}", error.line(), error.column())
}

fn distance(a: &str, b: &str) -> usize {
    let mut row: Vec<_> = (0..=b.chars().count()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.chars().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(x != y)).min(row[j] + 1).min(above + 1);
            diagonal = above;
        }
    }
    *row.last().unwrap()
}

/// One setting's value as `canopy config get` shows it: the value now, from the file and the defaults.
pub fn get_setting(key: &str) -> Result<serde_json::Value, String> {
    let spec = find_spec(key)?;
    let person = serde_json::to_value(load_person()?).map_err(|e| e.to_string())?;
    Ok(person.get(spec.key).cloned().unwrap_or(serde_json::Value::Null))
}

/// Changes one setting in config.toml, checked against the same parser the app starts with, so a
/// bad value is refused and the file is left alone.
pub fn set_setting(key: &str, value: &serde_json::Value) -> Result<(), String> {
    let text = crate::config::read_or_template(&path())?;
    crate::persist::write_atomic(&path(), with_checked(&text, key, value)?).map_err(|e| e.to_string())
}

/// The `section.name` of a setting named either way, so a rule about a name cannot be passed by
/// using its other one.
pub fn dotted(key: &str) -> Option<String> { find_spec(key).ok().map(Spec::dotted) }

/// Whether [`set_setting`] would take `value`, without reading or writing config.toml.
pub fn check_setting(key: &str, value: &serde_json::Value) -> Result<(), String> {
    with_checked(&crate::config::template(), key, value).map(drop)
}

fn with_checked(text: &str, key: &str, value: &serde_json::Value) -> Result<String, String> {
    let spec = find_spec(key)?;
    let next = crate::config::with_setting(text, spec.key, value)?;
    parse_person(&next).map_err(|e| format!("{} does not accept {value}: {e}", spec.dotted()))?;
    Ok(next)
}

/// A setting by its `section.name` or its field name, else an error that lists the sections.
pub(crate) fn find_spec(key: &str) -> Result<&'static Spec, String> {
    SPECS.iter().find(|s| s.dotted() == key || s.key == key)
        .ok_or_else(|| format!("no setting {key:?}: use section.name as in config.toml (canopy config lists them), for example orchestrator.confirm"))
}

/// Disables terminal-close prompts, leaving the rest of the file (and its comments) alone.
pub fn skip_terminal_confirmation(path: &std::path::Path) -> Result<(), String> {
    let text = crate::config::read_or_template(path)?;
    let next = crate::config::with_setting(&text, "confirm_close_terminal", &serde_json::json!(false))?;
    crate::persist::write_atomic(path, next).map_err(|e| e.to_string())
}

/// Writes every setting of `person` into config.toml, keeping its comments.
pub fn write_person(person: &Person) -> Result<(), String> {
    let text = crate::config::read_or_template(&path())?;
    let flat = serde_json::to_value(person).map_err(|e| e.to_string())?;
    let next = crate::config::with_settings(&text, flat.as_object().ok_or("settings are not an object")?)?;
    crate::persist::write_atomic(&path(), next).map_err(|e| e.to_string())
}

/// Installs new settings; returns whether anything changed.
pub fn set(s: Settings) -> bool {
    #[cfg(target_os = "macos")]
    gpui_macos::set_option_as_alt(match s.option_as_alt {
        OptionAsAlt::Auto => None,
        OptionAsAlt::Off => Some(gpui_macos::OptionAsAlt::None),
        OptionAsAlt::On => Some(gpui_macos::OptionAsAlt::Both),
        OptionAsAlt::Left => Some(gpui_macos::OptionAsAlt::Left),
        OptionAsAlt::Right => Some(gpui_macos::OptionAsAlt::Right),
    });
    CURRENT.with(|c| {
        // Read the theme even when the settings are the same: its file may
        // have new colors under the same name.
        let (p, mut colors) = palette(&s.theme).unwrap_or_else(|_| palette(DEFAULT_DARK).expect("built-in dark theme"));
        colors.extend(s.colors.clone());
        let theme = resolve(&p, &colors);
        if *c.borrow().0 == s && *c.borrow().1 == theme {
            return false;
        }
        gpui_shell::set_pixel_scale(s.zoom);
        *c.borrow_mut() = (Rc::new(s), Rc::new(theme));
        true
    })
}

/// The zoom a first start picks: the system's text size (GNOME's large text,
/// Windows' "make text bigger"), a little more on a big screen at 100%
/// (logical px: a scaled screen already draws bigger), in tenths.
pub fn first_zoom(display_width: Option<f32>) -> f32 {
    let text = system_text_scale().clamp(1.0, 2.0);
    let screen = if display_width.is_some_and(|w| w >= 2400.0) { 1.15 } else { 1.0 };
    ((text * screen * 10.0).round() / 10.0).clamp(ZOOM_MIN, ZOOM_MAX)
}

fn system_text_scale() -> f32 {
    let run = |cmd: &str, args: &[&str]| -> Option<String> {
        let out = crate::spawn::command(cmd).args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    if cfg!(windows) {
        // Percent, 100..225, as REG_DWORD hex.
        return run("reg", &["query", r"HKCU\Software\Microsoft\Accessibility", "/v", "TextScaleFactor"])
            .and_then(|o| o.split_whitespace().last().and_then(|h| u32::from_str_radix(h.trim_start_matches("0x"), 16).ok()))
            .map_or(1.0, |p| p as f32 / 100.0);
    }
    if cfg!(target_os = "linux") {
        return run("gsettings", &["get", "org.gnome.desktop.interface", "text-scaling-factor"]).and_then(|o| o.trim().parse().ok()).unwrap_or(1.0);
    }
    1.0
}

/// The next zoom level in `steps` tenths (0 resets).
pub fn next_zoom(steps: i32) -> f32 {
    if steps == 0 {
        return 1.0;
    }
    ((zoom() * 10.0).round() + steps as f32).clamp(ZOOM_MIN * 10.0, ZOOM_MAX * 10.0) / 10.0
}

pub fn zoom() -> f32 {
    get().zoom
}

/// A designed size in px, at the current zoom.
pub fn z(v: f32) -> Pixels {
    px(v * zoom())
}

pub fn font_size() -> f32 {
    get().font_size * zoom()
}

pub fn ui_font_size() -> f32 {
    get().ui_font_size * zoom()
}

/// Font families on this machine (the bundled ones and the home's included).
static FONTS: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

pub fn note_fonts(names: Vec<String>) {
    *FONTS.lock().unwrap() = Some(names.into_iter().map(|n| n.to_lowercase()).collect());
}

/// Font files the home brings: `fonts/` and each mod's `fonts/` (a layout's
/// look travels with its mod). Loads the ones not loaded
/// yet; true when any was.
pub fn load_home_fonts(cx: &mut gpui::App) -> bool {
    static LOADED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let home = crate::mods::app_dir();
    let mut dirs = vec![home.join("fonts")];
    dirs.extend(std::fs::read_dir(home.join("mods")).into_iter().flatten().flatten().map(|e| e.path().join("fonts")));
    let mut new = Vec::new();
    let mut loaded = LOADED.lock().unwrap();
    for dir in dirs {
        for path in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let font = path.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_lowercase().as_str(), "ttf" | "otf" | "ttc"));
            if font && !loaded.contains(&path) && let Ok(bytes) = std::fs::read(&path) {
                new.push(std::borrow::Cow::Owned(bytes));
                loaded.push(path);
            }
        }
    }
    if new.is_empty() {
        return false;
    }
    if let Err(e) = cx.text_system().add_fonts(new) {
        tracing::warn!("fonts in {} not loaded: {e:#}", home.display());
    }
    FONTS_ADDED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    note_fonts(cx.text_system().all_font_names());
    true
}

static FONTS_ADDED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many times fonts were added while running: text shaped before may now
/// fall back to other glyphs.
pub fn fonts_added() -> u64 {
    FONTS_ADDED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The terminal font, or the bundled default when this machine lacks it:
/// the platform's own fallback is proportional and breaks the grid.
pub fn terminal_font() -> String {
    let family = get().font_family.clone();
    match FONTS.lock().unwrap().as_ref() {
        Some(have) if !have.contains(&family.to_lowercase()) => DEFAULT_FONT.into(),
        _ => family,
    }
}

/// Fonts Canopy ships, so the defaults look the same everywhere.
pub const BUNDLED_FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/GeistMono-Variable.ttf"),
    include_bytes!("../assets/fonts/GeistMono-Italic-Variable.ttf"),
    GEIST_FONT,
    // The weights and slant the interface asks for: Geist.ttf holds Regular only.
    include_bytes!("../assets/fonts/Geist-Medium.ttf"),
    include_bytes!("../assets/fonts/Geist-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Geist-Italic.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Variable.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Italic-Variable.ttf"),
    SYMBOLS_FONT_FILE,
];

/// The UI font, also read directly (annotation labels are drawn from its outlines).
pub const GEIST_FONT: &[u8] = include_bytes!("../assets/fonts/Geist.ttf");
/// The symbols font itself: terminals read icons' glyphs from it directly.
pub const SYMBOLS_FONT_FILE: &[u8] = include_bytes!("../assets/fonts/SymbolsNerdFont-Regular.ttf");

/// Nerd Font icons for terminals, under any font (MIT, nerd-fonts).
pub const SYMBOLS_FONT: &str = "Symbols Nerd Font";

/// Terminals' font unless a layout or config.toml picks another.
pub const DEFAULT_FONT: &str = "JetBrains Mono";

#[cfg(test)]
mod tests {
    #[test]
    fn rgb_survives_non_ascii_input() {
        // Byte six falls inside "é": slicing there used to panic.
        assert_eq!(super::rgb("12345é"), super::Rgb(0xff, 0x00, 0xff));
        assert_eq!(super::rgb("#abc"), super::Rgb(0, 0x0a, 0xbc));
    }

    #[test]
    fn page_fallback_uses_palette_when_overrides_are_invalid() {
        let (palette, mut overrides) = super::palette("herdr-dark").unwrap();
        let expected = super::resolve(&palette, &overrides)["page"].clone();
        overrides.insert("canvas".into(), "12345é".into());
        overrides.insert("surface".into(), "ffffffzz".into());
        assert_eq!(super::resolve(&palette, &overrides)["page"], expected);
    }

    #[test]
    fn terminal_alpha_color_uses_its_background() {
        assert_eq!(super::rgb_on("#ededed1f", crate::vt::Rgb(12, 12, 12)), crate::vt::Rgb(39, 39, 39));
        assert_eq!(super::rgb_on("#11111112", crate::vt::Rgb(239, 239, 239)), crate::vt::Rgb(223, 223, 223));
    }

    #[test]
    fn canopy_is_the_default_and_saved_theme_pairs_still_apply() {
        let look = crate::layout::Look::default();
        let person = Person::default();
        assert_eq!(Settings::compose(&person, &look, true).theme, "canopy-dark");
        assert_eq!(Settings::compose(&person, &look, false).theme, "canopy-light");

        let person: Person = serde_json::from_value(serde_json::json!({
            "theme": { "dark": "canopy-vivid-dark", "light": "canopy-vivid-light" }
        })).unwrap();
        assert_eq!(Settings::compose(&person, &look, true).theme, "canopy-vivid-dark");
        assert_eq!(Settings::compose(&person, &look, false).theme, "canopy-vivid-light");
    }

    #[test]
    fn a_layout_points_colors_at_each_other_and_the_users_own_stand() {
        let look = crate::layout::Look { colors: Some([("canvas", "backdrop"), ("chrome", "island"), ("raised", "nonsense")].map(|(k, v)| (k.into(), v.into())).into()), ..Default::default() };
        let person: Person = serde_json::from_value(serde_json::json!({ "colors": { "chrome": "#102030" } })).unwrap();
        let theme = |name: &str| {
            let (p, mut colors) = palette(name).unwrap();
            let plain = resolve(&p, &colors);
            colors.extend(Settings::compose(&person, &look, true).colors);
            (plain, resolve(&p, &colors))
        };
        // Canopy's own theme names the frame's colors; another falls back to its nearest ones.
        for name in ["canopy-dark", "moss"] {
            let (plain, t) = theme(name);
            assert_eq!((&t["canvas"], &t["chrome"]), (&plain["backdrop"], &"#102030".to_owned()), "{name}");
            assert!(t["raised"].starts_with('#'), "{name}: an unknown name is dropped, not shown");
        }
        assert_eq!(theme("moss").0["island-pane"], theme("moss").0["background"]);
    }

    #[test]
    fn builtin_contrast() {
        fn rgb(value: &str, bg: [f64; 3]) -> [f64; 3] {
            let hex = value.trim_start_matches('#');
            let alpha = if hex.len() == 8 { u8::from_str_radix(&hex[6..8], 16).unwrap() as f64 / 255.0 } else { 1.0 };
            std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap() as f64 / 255.0 * alpha + bg[i] * (1.0 - alpha))
        }
        fn luminance(rgb: [f64; 3]) -> f64 {
            rgb.into_iter().zip([0.2126, 0.7152, 0.0722]).map(|(c, w)| w * if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }).sum()
        }
        for (old, new) in [("herdr-dark", "graphite"), ("herdr-light", "paper")] {
            let (p, o) = palette(old).unwrap();
            let (q, r) = palette(new).unwrap();
            assert_eq!(resolve(&p, &o), resolve(&q, &r));
        }
        for name in [DEFAULT_DARK, DEFAULT_LIGHT, "canopy-dark", "canopy-light", "graphite", "paper"] {
            let (p, o) = palette(name).unwrap();
            let t = resolve(&p, &o);
            if name.starts_with("herdr") {
                let lighter = if luminance(rgb(&t["canvas"], [0.0; 3])) >= luminance(rgb(&t["surface"], [0.0; 3])) { &t["canvas"] } else { &t["surface"] };
                assert_eq!(&t["page"], lighter, "{name}: an unset page is the lighter of canvas and surface");
            }
            let mut pairs = vec![];
            for bg in ["canvas", "surface", "raised", "page"] { pairs.push(("foreground".to_string(), bg, 4.5)); }
            for bg in ["canvas", "surface", "page"] {
                pairs.push(("muted".to_string(), bg, 4.5));
                pairs.push(("accent".to_string(), bg, 3.0));
            }
            if [DEFAULT_DARK, DEFAULT_LIGHT].contains(&name) {
                pairs.extend(crate::canvas::Hue::ALL.map(|hue| (hue.tint_token(), "canvas", 3.0)));
                for bg in ["plan-selection", "plan-comment"] {
                    for fg in ["foreground", "muted", "accent"] {
                        pairs.push((fg.into(), bg, 4.5));
                    }
                }
                pairs.push(("plan-underline".into(), "plan-comment", 3.0));
                for (bg, marker) in [("diff-added", "ansi2"), ("diff-removed", "ansi1")] {
                    pairs.push(("foreground".into(), bg, 4.5));
                    pairs.push((marker.into(), bg, 4.5));
                }
                for token in ["keyword", "string", "comment", "function", "type", "number", "constant"] {
                    pairs.push((format!("syntax-{token}"), "page", 4.5));
                }
            }
            for i in 0..16 { pairs.push((format!("ansi{i}"), "background", if [4,5,12,13].contains(&i) { 3.0 } else { 4.5 })); }
            for (fg, bg, min) in pairs {
                let background = rgb(&t[bg], rgb(&t["background"], [0.0; 3]));
                let a = luminance(rgb(&t[&fg], background));
                let b = luminance(background);
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                println!("{name} {fg}/{bg}: {ratio:.3}");
                assert!(ratio >= min, "{name} {fg}/{bg}: {ratio:.3} < {min}");
            }
        }
    }

    #[test]
    fn terminal_ligatures_default_off_and_can_be_enabled() {
        use super::*;
        let person: Person = serde_json::from_str("{}").unwrap();
        assert!(!Settings::compose(&person, &crate::layout::Look::default(), true).font_ligatures);
        assert!(!Settings::default().font_ligatures);
        let person: Person = serde_json::from_str(r#"{"font_ligatures":true}"#).unwrap();
        let saved = serde_json::to_string(&person).unwrap();
        let restored: Person = serde_json::from_str(&saved).unwrap();
        assert!(Settings::compose(&restored, &crate::layout::Look::default(), true).font_ligatures);
        assert!(serde_json::from_str::<Person>(r#"{"font_ligatures":"yes"}"#).is_err());
    }

    use super::*;

    #[test]
    fn terminal_multipliers_default_inherit_override_and_clamp() {
        let default: Person = serde_json::from_str("{}").unwrap();
        let look = crate::layout::Look::default();
        let s = Settings::compose(&default, &look, true);
        assert_eq!((s.terminal_line_height, s.terminal_scroll_speed), (1.0, 1.0));
        let person: Person = serde_json::from_str(r#"{"terminal_line_height":1.3,"terminal_scroll_speed":0.5}"#).unwrap();
        let roundtrip: Person = serde_json::from_value(serde_json::to_value(&person).unwrap()).unwrap();
        let s = Settings::compose(&roundtrip, &look, true);
        assert_eq!((s.terminal_line_height, s.terminal_scroll_speed), (1.3, 0.5));
        let look: crate::layout::Look = serde_json::from_str(r#"{"terminal_line_height":0.1,"terminal_scroll_speed":10}"#).unwrap();
        let s = Settings::compose(&person, &look, true);
        assert_eq!((s.terminal_line_height, s.terminal_scroll_speed), (0.8, 5.0));
        let person = Person { terminal_line_height: 5.0, terminal_scroll_speed: 0.0, ..default };
        let s = Settings::compose(&person, &crate::layout::Look::default(), true);
        assert_eq!((s.terminal_line_height, s.terminal_scroll_speed), (2.0, 0.1));
    }

    #[test]
    fn layout_look_wins_and_settings_fill_what_it_leaves_unset() {
        let person = Person {
            font: Some("person".into()), font_size: Some(19.0), ui_font: Some("person-ui".into()),
            theme: Some(crate::layout::ThemeChoice::One("paper".into())),
            colors: [("accent".into(), "#123456".into())].into(),
            ..Person::default()
        };
        let look = crate::layout::Look {
            font: Some("layout".into()), font_size: Some(14.0), ui_font: Some("layout-ui".into()),
            theme: Some(crate::layout::ThemeChoice::One("ink".into())),
            colors: Some([("accent".into(), "#abcdef".into()), ("text".into(), "#ffffff".into())].into()),
            ..Default::default()
        };
        let inherited = Settings::compose(&person, &crate::layout::Look::default(), true);
        assert_eq!((inherited.font_family.as_str(), inherited.font_size, inherited.ui_font_family.as_str(), inherited.theme.as_str()), ("person", 19.0, "person-ui", "paper"));
        assert_eq!(inherited.colors["accent"], "#123456");
        let own = Settings::compose(&person, &look, true);
        assert_eq!((own.font_family.as_str(), own.font_size, own.ui_font_family.as_str(), own.theme.as_str()), ("layout", 14.0, "layout-ui", "ink"));
        assert_eq!(own.colors["accent"], "#abcdef");
        assert_eq!(own.colors["text"], "#ffffff");
    }

    #[test]
    fn option_as_alt_defaults_to_auto_and_round_trips() {
        let default: Person = serde_json::from_str("{}").unwrap();
        assert_eq!(default.option_as_alt, OptionAsAlt::Auto);
        for (value, expected) in [("auto", OptionAsAlt::Auto), ("off", OptionAsAlt::Off), ("on", OptionAsAlt::On), ("left", OptionAsAlt::Left), ("right", OptionAsAlt::Right)] {
            let person: Person = serde_json::from_value(serde_json::json!({"option_as_alt": value})).unwrap();
            let settings = Settings::compose(&person, &crate::layout::Look::default(), true);
            assert_eq!(settings.option_as_alt, expected);
            assert_eq!(serde_json::to_value(settings).unwrap()["option_as_alt"], value);
        }
        assert!(serde_json::from_value::<Person>(serde_json::json!({"option_as_alt": "invalid"})).is_err());
    }

    #[test]
    fn minimum_contrast_defaults_off_and_validates_the_ratio() {
        let default: Person = serde_json::from_str("{}").unwrap();
        assert_eq!(default.minimum_contrast, 1.0);
        assert_eq!(Settings::default().minimum_contrast, 1.0);
        for ratio in [1.0, 1.6, 21.0, 0.0, 21.1] {
            let person: Person = serde_json::from_value(serde_json::json!({"minimum_contrast": ratio})).unwrap();
            let settings = Settings::compose(&person, &crate::layout::Look::default(), true);
            assert_eq!(settings.minimum_contrast, ratio);
            assert_eq!(serde_json::to_value(person).unwrap()["minimum_contrast"], serde_json::json!(ratio));
            assert_eq!(settings.problems().is_empty(), (1.0..=21.0).contains(&ratio));
        }
    }

    #[test]
    fn program_clipboard_writes_default_on_and_can_be_disabled() {
        let default: Person = serde_json::from_str("{}").unwrap();
        assert!(default.clipboard_write);
        let off: Person = serde_json::from_str(r#"{"clipboard_write":false}"#).unwrap();
        assert!(!Settings::compose(&off, &crate::layout::Look::default(), true).clipboard_write);
        assert_eq!(serde_json::to_value(off).unwrap()["clipboard_write"], false);
    }

    #[test]
    fn shipped_looks_and_theme_clicks_have_the_same_precedence() {
        use crate::layout::{Node, ThemeChoice};
        let person = Person { font_size: Some(19.0), theme: Some(ThemeChoice::One("moss".into())), ..Person::default() };
        let main: Node = serde_json::from_str(include_str!("../defaults/layouts/docked.json")).unwrap();
        assert!(main.look.theme.is_none() && main.look.colors.is_none() && main.look.font.is_none() && main.look.font_size.is_none() && main.look.ui_font.is_none());
        assert_eq!(Settings::compose(&Person::default(), &main.look, true).font_size, 14.0);
        assert_eq!(main.look.terminal_padding, Some([16.0, 4.0]));
        let mut terminals: Node = serde_json::from_str(r#"{"id":"root","type":"column","theme":"graphite","font_size":15,"children":[]}"#).unwrap();
        assert_eq!(Settings::compose(&person, &terminals.look, true).font_size, 15.0);
        let main_settings = Settings::compose(&person, &main.look, true);
        assert_eq!((main_settings.font_size, main_settings.theme.as_str()), (19.0, "moss"));
        assert_eq!(Settings::compose(&person, &terminals.look, true).theme, "graphite");
        let clicks = crate::layout_sync::State { theme: Some(ThemeChoice::One("ink".into())), ..Default::default() };
        clicks.apply(&mut terminals);
        assert_eq!(Settings::compose(&person, &terminals.look, true).theme, "ink");
    }

    #[test]
    fn tile_settings_that_are_gone_still_load() {
        let old = "[tile]\nhide_toolbar = false\ncorner_radius = 8\n";
        assert_eq!(unknown_keys(old), None);
        assert_eq!(parse_person(old).unwrap().tile_toolbar, TileToolbar::Tucked);
        assert_eq!(parse_person("[tile]\ntoolbar = \"shown\"").unwrap().tile_toolbar, TileToolbar::Shown);
    }

    #[test]
    fn browser_preferences_validate_and_omit_defaults() {
        let defaults = parse_person("").unwrap();
        assert_eq!(defaults.browser_keep_cookies, KeepCookies::UntilQuit);
        assert_eq!(defaults.browser_open_links, OpenLinks::BuiltIn);
        let serialized = serde_json::to_value(defaults).unwrap();
        assert!(serialized.get("browser_keep_cookies").is_none());
        assert!(serialized.get("browser_open_links").is_none());

        let file = "[browser]\nkeep_cookies = \"forever\"\nopen_links = \"default\"\n";
        assert_eq!(unknown_keys(file), None);
        let person = parse_person(file).unwrap();
        assert_eq!(person.browser_keep_cookies, KeepCookies::Forever);
        assert_eq!(person.browser_open_links, OpenLinks::Default);
        assert!(parse_person("[browser]\nkeep_cookies = \"session\"\n").is_err());
        assert!(parse_person("[browser]\nopen_links = \"external\"\n").is_err());
    }

    #[test]
    fn the_active_brain_is_dropped_from_the_fallback_list() {
        let person = parse_person("[brain]\nactive = \"codex\"").unwrap();
        assert_eq!((person.brain_active.as_str(), person.brain_fallback.len()), ("codex", 0));
        let person = parse_person("[brain]\nactive = \"codex\"\nfallback = [\"codex\", \"claude\"]").unwrap();
        assert_eq!(person.brain_fallback, ["claude"]);
        assert!(parse_person("[brain]\nfallback = [\"claude\", \"claude\"]").unwrap_err().contains("listed twice"));
    }

    #[test]
    fn verify_settings_validate() {
        let defaults = parse_person("").unwrap();
        assert_eq!((defaults.verify_devices, defaults.verify_lease_timeout, defaults.verify_memory_warning), (crate::lease::Devices::PerHelper, 300, true));
        assert_eq!(parse_person("[verify]\ndevices = \"shared\"\nlease_timeout = 30").unwrap().verify_devices, crate::lease::Devices::Shared);
        assert!(parse_person("[verify]\ndevices = \"pooled\"").is_err());
        assert!(parse_person("[verify]\nlease_timeout = 29").unwrap_err().contains("verify.lease_timeout"));
        assert!(parse_person("[verify]\nlease_timeout = 86401").is_err());
    }

    #[test]
    fn canvas_settings_validate_and_reference_every_default() {
        let defaults = parse_person("").unwrap();
        assert_eq!(defaults.canvas_gap, 24.);
        assert_eq!(defaults.canvas_push, CanvasPush::Live);
        assert_eq!(defaults.space_fill, 0.04);
        assert!(!defaults.canvas_random_pane_colors, "new spaces are gray unless the user opts in");
        assert_eq!((defaults.canvas_focus_border_color, defaults.canvas_corner_radius), (None, None));
        assert_eq!(defaults.terminal_size, [100, 30]);
        for invalid in ["[canvas]\ngap = -1", "[canvas]\ngap = 1025", "[canvas]\npush = \"later\"", "[canvas]\nspace_fill = 1.1",
            "[canvas]\nspace_fill = -0.1", "[terminal]\nsize = [0, 30]", "[terminal]\nsize = [100, 201]", "[canvas\n"] {
            assert!(parse_person(invalid).unwrap_err().starts_with("config.toml"), "{invalid}");
        }
        assert_eq!(parse_person("[canvas]\npush = \"drop\"").unwrap().canvas_push, CanvasPush::Drop);
        assert_eq!((defaults.canvas_pane_color, defaults.tile_pane_color), (CanvasPaneColor::Auto, TilePaneColor::Off));
        let colors = parse_person("[canvas]\npane_color = \"haze\"\n[tile]\npane_color = \"border\"").unwrap();
        assert_eq!((colors.canvas_pane_color, colors.tile_pane_color), (CanvasPaneColor::Haze, TilePaneColor::Border));
        assert!(parse_person("[tile]\npane_color = \"auto\"").is_err());
        assert_eq!(parse_person("[canvas]\ngab = 24\n[app]\nzoom = 2").unwrap().zoom, 2., "an unknown key never drops the rest");
        assert_eq!(unknown_keys("[canvas]\ngab = 24").unwrap(), "config.toml: unknown key `canvas.gab`, did you mean `canvas.gap`?");
        assert_eq!(unknown_keys("unrelated = 24").unwrap(), "config.toml: unknown key `unrelated`");
        assert_eq!(unknown_keys("[app]\nzoom = 1"), None);
        assert_eq!(distance("", "font"), 4);
        assert_eq!(distance("fönt", "font"), 1);
        let reference = config();
        assert_eq!(reference.lines().count(), SPECS.len());
        let names: std::collections::HashSet<_> = SPECS.iter().map(Spec::dotted).collect();
        assert_eq!(names.len(), SPECS.len(), "every setting has its own name in config.toml");
        // Every default, written into its section, reads back as the default.
        let all = super::defaults();
        let text = crate::config::with_settings("", &serde_json::Map::new()).unwrap();
        assert_eq!(parse_person(&text).unwrap(), Person::default());
        for spec in SPECS {
            assert!(!spec.help.is_empty());
            if let Some(value) = all.get(spec.key).filter(|v| !v.is_null()) {
                let mut doc = toml_edit::DocumentMut::new();
                let mut table = toml_edit::Table::new();
                table.insert(&spec.name(), toml_edit::Item::Value(serde::Serialize::serialize(value, toml_edit::ser::ValueSerializer::new()).unwrap()));
                if spec.section.is_empty() { doc.insert(&spec.name(), table.remove(&spec.name()).unwrap()); } else { doc.insert(spec.section, toml_edit::Item::Table(table)); }
                assert_eq!(parse_person(&doc.to_string()).unwrap(), Person::default(), "{}", spec.dotted());
            }
        }
    }

    #[test]
    fn background_mode_defaults_off_and_preserves_opt_in() {
        assert!(!parse_person("[app]\nzoom = 1.5").unwrap().run_in_background);
        let enabled = parse_person("[app]\nrun_in_background = true").unwrap();
        assert!(enabled.run_in_background);
        assert_eq!(serde_json::to_value(enabled).unwrap()["run_in_background"], true);
        assert!(parse_person("[app]\nrun_in_background = \"true\"").is_err());
    }

    /// Quick commands: defaults, and a bad value is an error, not a silent fallback.
    #[test]
    fn quick_commands_parse_and_reject_bad_values() {
        let defaults = Person::default();
        assert_eq!((defaults.quick_commands_menu_bar, defaults.quick_commands_submenu_after), (QuickMenu::Auto, 2));
        let tuned = parse_person("[quick_commands]\nmenu_bar = \"submenu\"\npulse = false").unwrap();
        assert_eq!((tuned.quick_commands_menu_bar, tuned.quick_commands_pulse), (QuickMenu::Submenu, false));
        assert!(parse_person("[quick_commands]\nmenu_bar = \"popup\"").is_err());
        assert_eq!(defaults.quick_commands_running_dot, RunningDot::Both);
        assert_eq!(parse_person("").unwrap().agents_plan_revision, PlanRevision::Show);
        for (word, expected) in [("show", PlanRevision::Show), ("toast", PlanRevision::Toast), ("off", PlanRevision::Off)] {
            assert_eq!(parse_person(&format!("[agents]\nplan_revision = \"{word}\"")).unwrap().agents_plan_revision, expected);
        }
        assert!(parse_person("[agents]\nplan_revision = true").is_err());
        let dot = parse_person("[quick_commands]\nrunning_dot = \"top_bar\"").unwrap().quick_commands_running_dot;
        assert!(dot.top_bar() && !dot.menu_bar());
        assert!(parse_person("[quick_commands]\nrunning_dot = \"yes\"").is_err());
    }
}

#[cfg(test)]
mod close_tests {
    use super::*;
    #[test]
    fn disabling_close_prompts_keeps_the_rest_and_rejects_bad_files() {
        let path = std::env::temp_dir().join(format!("canopy-close-settings-{}.toml", std::process::id()));
        std::fs::write(&path, "# mine\n[future]\nsetting = 42\n[terminal]\nconfirm_close = true\n").unwrap();
        skip_terminal_confirmation(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n[future]\nsetting = 42\n"), "{text}");
        assert!(!parse_person(&text).unwrap().confirm_close_terminal);
        std::fs::write(&path, "broken = ").unwrap();
        assert!(skip_terminal_confirmation(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken = ");
        std::fs::remove_file(&path).unwrap();
        skip_terminal_confirmation(&path).unwrap();
        let fresh = std::fs::read_to_string(&path).unwrap();
        assert!(fresh.contains("# Ask before closing") && !parse_person(&fresh).unwrap().confirm_close_terminal, "a missing file starts from the template");
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
mod pane_title_tests {
    use super::*;

    #[test]
    fn title_templates_validate_and_expand_without_reinterpreting_values() {
        let config = parse_person("[pane.title]\nformat = \"{x}\"").unwrap_err();
        assert_eq!(config, "config.toml: pane.title.format: unknown token {x}");
        let values = ["{agent}", "zsh", "", "~/projects/canopy", "", "", ""];
        assert_eq!(format_pane_title("{name} {cwd} · {branch}", values).unwrap(), "{agent} ~/projects/canopy");
        assert_eq!(format_pane_title("{title} · {branch}", ["zsh", "zsh", "Build", "", "feat/x", "", ""]).unwrap(), "Build · feat/x");
    }
}
