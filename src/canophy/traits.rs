//! How each pane kind behaves, declared once. The match in `traits` has no catch-all, so a new
//! kind does not compile until it says what it is.
use super::units::WorldSize;
use crate::canvas::{HEADER, Kind, MIGRATED_TERMINAL_SIZE};

/// What a pane's body draws, which decides how it follows zoom and resize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    /// A terminal grid of cells: resizing reflows it.
    Grid,
    /// A web page.
    Page,
    /// PDF pages.
    Document,
    /// A device screen (sim).
    Device,
    /// An image.
    Picture,
    /// Plain text or a status line (file previews).
    Text,
    /// Whatever a mod draws.
    Mod,
}

/// What entering a pane gives it, and so what leaves it (laws 10 and 11). Every pane is entered
/// the same way, by a double-click (or Enter in canvas mode); until then a press moves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enter {
    /// A program that needs Escape for itself (a terminal, a web page) takes the keyboard, presses
    /// and wheel. The leave key, or a press outside, leaves it.
    Program,
    /// The content takes the keyboard, presses and wheel. Escape leaves it too.
    Content,
}

/// How a pane kind lives as a tab in front of the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabUse {
    /// Opens as a tab unless told otherwise, and moves between the tab and the canvas.
    Default,
    /// Opens on the canvas; the person can make it a tab (`canvas.pane_dock`).
    OnRequest,
    /// A file: its own file tab (`preview.open`), not a docked pane.
    File,
}

/// How a new pane gets its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// Use the kind's default size.
    Fixed,
    /// Use the content's own size, passed by the caller.
    Natural,
    /// Fit a text column to the visible canvas.
    Column,
}

/// A pane kind's declared behavior.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traits {
    /// The default or fallback world size (a new terminal takes the `terminal.size` grid instead).
    pub default: WorldSize,
    /// How a new pane of this kind gets its size (see `open::open_size`).
    pub fit: Fit,
    /// The smallest size a resize leaves it.
    pub min: WorldSize,
    /// The header strip's height in world px. None when there is no header.
    pub header: Option<f32>,
    /// Whether it pushes and is pushed by neighbours (see `rules::solve`).
    pub pushable: bool,
    pub tabs: TabUse,
    /// Whether the content handles pinch when the person is working in it.
    pub zooms: bool,
    /// What entering it gives it (see `input::escape_leaves`).
    pub enter: Enter,
    pub content: Content,
    /// How wide it gets when fitted (law 13).
    pub fit_width: f32,
}

/// The standard minimum resize size.
pub(crate) const MIN: WorldSize = WorldSize::new(240., 120.);
/// The fallback preview size.
pub const PREVIEW: WorldSize = WorldSize::new(560., 420.);
/// The file preview's horizontal padding per side, in world px.
pub(crate) const FILE_PAD_X: f32 = 16.;
/// The width of 80 monospace columns including the preview's horizontal padding.
// Glyphs advance about 0.6 × 13 px. Add the preview padding, code block padding and both frames.
pub const TEXT_COLUMN: f32 = 80. * (0.6 * 13.) + 2. * (FILE_PAD_X + 13. + 1. + super::layout::BORDER);
/// Where a browser pane opens, and the size Web Inspector grows it to.
pub const BROWSER: WorldSize = WorldSize::new(960., 680.);
/// A phone in its bezel (about 1:2) under the header.
pub const SIM: WorldSize = WorldSize::new(340., 700.);


/// The declared behavior of a pane of `kind`.
pub fn traits(kind: &Kind) -> Traits {
    let base = Traits { default: PREVIEW, fit: Fit::Fixed, min: MIN, header: Some(HEADER), pushable: true, tabs: TabUse::OnRequest, zooms: false, enter: Enter::Content, content: Content::Text, fit_width: super::open::FIT_WIDTH };
    match kind {
        Kind::Terminal { .. } => Traits { default: WorldSize::new(MIGRATED_TERMINAL_SIZE[0], MIGRATED_TERMINAL_SIZE[1]), min: WorldSize::new(330., HEADER * 3.), enter: Enter::Program, content: Content::Grid, ..base },
        Kind::File { .. } => Traits { fit: Fit::Column, tabs: TabUse::File, ..base },
        Kind::Image { .. } => Traits { fit: Fit::Natural, tabs: TabUse::Default, content: Content::Picture, ..base },
        Kind::Pdf { .. } => Traits { default: WorldSize::new(560., 720.), fit: Fit::Natural, tabs: TabUse::Default, content: Content::Document, ..base },
        Kind::Mod { kind, .. } => {
            let shape = crate::mods::pane_shape(kind).unwrap_or_default();
            Traits { default: shape.size, min: shape.min, header: shape.header.then_some(HEADER), tabs: if shape.dock { TabUse::Default } else { TabUse::OnRequest }, content: Content::Mod, ..base }
        }
        Kind::Browser { .. } => Traits { default: BROWSER, tabs: TabUse::Default, zooms: true, enter: Enter::Program, content: Content::Page, ..base },
        // An HTML visual rests as a still and goes live once entered, like a page after that.
        Kind::Visual { page: Some(_), .. } => Traits { default: BROWSER, tabs: TabUse::Default, zooms: true, enter: Enter::Program, content: Content::Page, ..base },
        // SVG and images draw like an image (the body takes region drags); an HTML visual's still
        // where pages go live outside Canopy too, at page size.
        Kind::Visual { path, page: None } => match crate::visual::Format::of(std::path::Path::new(path)) {
            Some(crate::visual::Format::Html) => Traits { default: BROWSER, tabs: TabUse::Default, content: Content::Picture, ..base },
            _ => Traits { fit: Fit::Natural, tabs: TabUse::Default, content: Content::Picture, ..base },
        },
        Kind::Sim { .. } => Traits { default: SIM, tabs: TabUse::Default, content: Content::Device, fit_width: super::open::FIT_PHONE, ..base },
    }
}
