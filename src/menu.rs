//! Context menus: the one typed way to ask for one. `AppWindow::open_menu` is the only opener;
//! Rust callers pass a `MenuTab`, mods call `openMenu` and the request is parsed into a
//! `MenuRequest` here, once, so an unknown tab is an error toast and never a blank popup.

use gpui::{Pixels, Point};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// One row of a list menu. Every Rust menu builds these; both renderers (the `menu` mod in the
/// main window, `pop_menu` in a pop-out) read the same `[label, command, args, meta?]` array it
/// serializes to. A row without a command is a section heading, never chosen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub label: String,
    pub command: Option<String>,
    pub args: Value,
    /// The current choice: drawn as a check on the right.
    pub checked: bool,
    /// A graphic shown in place of the label, which stays as the accessible name.
    pub preview: Option<ChoicePreview>,
    /// A leading icon: a command's glyph, or an agent's or editor's own logo.
    pub icon: Option<Icon>,
}

/// A menu row's leading icon. A tinted icon is a one-color glyph drawn in the text color;
/// otherwise it is a brand image drawn in its own colors (`program_icon` decides which).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Icon {
    pub path: String,
    pub tint: bool,
}

impl Item {
    pub(crate) fn new(label: impl Into<String>, command: &str, args: Value) -> Self {
        Self { label: label.into(), command: Some(command.to_owned()), args, checked: false, preview: None, icon: None }
    }

    pub(crate) fn heading(label: impl Into<String>) -> Self {
        Self { label: label.into(), command: None, args: json!({"label": true}), checked: false, preview: None, icon: None }
    }

    pub(crate) fn checked(self, checked: bool) -> Self { Self { checked, ..self } }

    pub(crate) fn icon(self, path: impl Into<String>, tint: bool) -> Self { Self { icon: Some(Icon { path: path.into(), tint }), ..self } }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn preview(self, preview: ChoicePreview) -> Self { Self { preview: Some(preview), ..self } }

    /// A row as a mod or the app wrote it; None for anything that is not one.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(crate) fn parse(row: &Value) -> Option<Self> {
        let label = row.get(0)?.as_str()?.to_owned();
        let command = match row.get(1)? {
            Value::Null => None,
            Value::String(command) => Some(command.clone()),
            _ => return None,
        };
        let meta = row.get(3);
        Some(Self {
            label,
            command,
            args: row.get(2).cloned().unwrap_or_else(|| json!({})),
            checked: meta.is_some_and(|m| m["checked"] == true),
            preview: meta.and_then(|m| serde_json::from_value(m["preview"].clone()).ok()),
            icon: meta.and_then(|m| Some(Icon { path: m["icon"].as_str()?.to_owned(), tint: m["tint"].as_bool().unwrap_or(true) })),
        })
    }
}

impl Serialize for Item {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut row = json!([self.label, self.command, self.args]);
        if self.checked || self.preview.is_some() || self.icon.is_some() {
            let mut meta = json!({"checked": self.checked, "preview": self.preview});
            if let Some(icon) = &self.icon {
                meta["icon"] = json!(icon.path);
                meta["tint"] = json!(icon.tint);
            }
            row.as_array_mut().expect("a row is an array").push(meta);
        }
        row.serialize(s)
    }
}

/// The graphic a choice displays in place of its accessible label.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub(crate) enum ChoicePreview {
    Swatch([u8; 4]),
    Stroke(f32),
}

/// Graphic-only menus need room for a sample and a selection check.
pub(crate) fn preview_width(items: &[Item]) -> Option<f32> {
    (!items.is_empty() && items.iter().all(|item| item.preview.is_some())).then_some(84.)
}

/// Which page of the `menu` mod to show (its `props().tab`). Keep in step with `case` in
/// defaults/mods/menu/main.js and `MenuTab` in defaults/canopy.d.ts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MenuTab {
    /// Rows given by the caller in `target.items`, or the app menu's pages.
    Primary,
    Pane,
    Tab,
    Space,
    CanvasCard,
    CanvasColors,
    CanvasPane,
    CanvasSpace,
    CanvasEditors,
    CanvasAgents,
    CanvasEmpty,
    CanvasArrange,
    CanvasWire,
}

impl MenuTab {
    /// The mod's `props().tab` string.
    pub fn name(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Pane => "pane",
            Self::Tab => "tab",
            Self::Space => "space",
            Self::CanvasCard => "canvas-card",
            Self::CanvasColors => "canvas-colors",
            Self::CanvasPane => "canvas-pane",
            Self::CanvasSpace => "canvas-space",
            Self::CanvasEditors => "canvas-editors",
            Self::CanvasAgents => "canvas-agents",
            Self::CanvasEmpty => "canvas-empty",
            Self::CanvasArrange => "canvas-arrange",
            Self::CanvasWire => "canvas-wire",
        }
    }

    /// Opens a submenu box beside itself, so its frame is two boxes wide and flips left at the
    /// right edge. `Primary` pages swap in place instead.
    pub fn has_submenus(self) -> bool {
        match self {
            Self::Primary => false,
            Self::Pane | Self::Tab | Self::Space | Self::CanvasCard | Self::CanvasColors | Self::CanvasPane
            | Self::CanvasSpace | Self::CanvasEditors | Self::CanvasAgents | Self::CanvasEmpty
            | Self::CanvasArrange | Self::CanvasWire => true,
        }
    }

    /// The width of the stock `menu` mod's frame: one box when it has no submenus, else the mod.json width.
    pub fn width(self, frame: f32) -> f32 {
        if self.has_submenus() { frame } else { crate::window::MENU_BOX }
    }

    /// Opening it again while it is open closes it (the app menu button toggles).
    pub fn toggles(self) -> bool {
        match self {
            Self::Primary => true,
            Self::Pane | Self::Tab | Self::Space | Self::CanvasCard | Self::CanvasColors | Self::CanvasPane
            | Self::CanvasSpace | Self::CanvasEditors | Self::CanvasAgents | Self::CanvasEmpty
            | Self::CanvasArrange | Self::CanvasWire => false,
        }
    }
}

/// Where a menu opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuAt {
    /// Where the pointer last went down.
    Pointer,
    /// Over the floating block under the pointer (the toolbar), see `OverlaySpec.at`.
    Above,
    At(Point<Pixels>),
}

impl From<Option<Point<Pixels>>> for MenuAt {
    fn from(p: Option<Point<Pixels>>) -> Self {
        p.map_or(Self::Pointer, Self::At)
    }
}

/// What a mod's `openMenu({ tab, target?, at? })` asks for.
#[derive(Debug, Deserialize)]
pub struct MenuRequest {
    pub tab: MenuTab,
    #[serde(default)]
    pub target: Value,
    #[serde(default)]
    pub at: ModAt,
}

/// `at` as a mod writes it.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModAt {
    #[default]
    Pointer,
    Above,
}

impl From<ModAt> for MenuAt {
    fn from(at: ModAt) -> Self {
        match at {
            ModAt::Pointer => Self::Pointer,
            ModAt::Above => Self::Above,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tab_names_round_trip() {
        for tab in [MenuTab::Primary, MenuTab::CanvasCard, MenuTab::CanvasAgents, MenuTab::Tab] {
            assert_eq!(serde_json::from_value::<MenuTab>(json!(tab.name())).unwrap(), tab);
        }
    }

    #[test]
    fn request_rejects_unknown_tab_and_defaults_at() {
        assert!(serde_json::from_value::<MenuRequest>(json!({ "tab": "nope" })).is_err());
        let r: MenuRequest = serde_json::from_value(json!({ "tab": "tab", "target": { "id": "t1" } })).unwrap();
        assert_eq!((r.tab, r.at), (MenuTab::Tab, ModAt::Pointer));
        let r: MenuRequest = serde_json::from_value(json!({ "tab": "canvas-agents", "at": "above" })).unwrap();
        assert_eq!(MenuAt::from(r.at), MenuAt::Above);
    }

    #[test]
    fn items_round_trip_through_the_row_array_the_menu_mod_reads() {
        let plain = Item::new("Copy link", "canvas.browser_copy", json!({"pane": "p1"}));
        assert_eq!(serde_json::to_value(&plain).unwrap(), json!(["Copy link", "canvas.browser_copy", {"pane": "p1"}]));
        let swatch = Item::new("Red", "canvas.annotate_action", json!({})).preview(ChoicePreview::Swatch([1, 2, 3, 255])).checked(true);
        let row = serde_json::to_value(&swatch).unwrap();
        assert_eq!(row[3], json!({"checked": true, "preview": {"kind": "swatch", "value": [1, 2, 3, 255]}}));
        let logo = Item::new("Claude Code", "canvas.pane_comment_target", json!({})).icon("icons/claude.svg", false);
        assert_eq!(serde_json::to_value(&logo).unwrap()[3], json!({"checked": false, "preview": null, "icon": "icons/claude.svg", "tint": false}));
        for item in [plain, swatch, logo, Item::heading("Viewport")] {
            assert_eq!(Item::parse(&serde_json::to_value(&item).unwrap()), Some(item));
        }
        assert_eq!(Item::parse(&json!([3, "x"])), None);
        assert_eq!(preview_width(&[Item::heading("x")]), None);
    }

    #[test]
    fn primary_is_one_box_wide() {
        assert_eq!(MenuTab::Primary.width(444.0), crate::window::MENU_BOX);
        assert_eq!(MenuTab::Pane.width(444.0), 444.0);
    }
}
