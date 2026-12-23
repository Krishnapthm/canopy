//! How each pane kind behaves, declared once. The match in `traits` has no catch-all, so a new
//! kind does not compile until it says what it is.
use super::units::WorldSize;
use crate::canvas::{BROWSER_HEADER, HEADER, Kind, PILL_WIDTH};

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
    /// Plain text or a status line (file previews, sub-agent cells).
    Text,
    /// Whatever a mod draws.
    Mod,
}

/// How the person enters a pane on the canvas to work in it (laws 10 and 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enter {
    /// A double-click (or Enter): until then a press on the body moves the pane.
    DoubleClick,
    /// A click on its content enters it at once (a browser page).
    Click,
    /// Its body takes presses as they come (an image draws a comment region, a mod its own UI).
    Never,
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
    /// The default or fallback world size (a terminal pill uses the shared pill dimensions).
    pub default: WorldSize,
    /// How a new pane of this kind gets its size (see `open::open_size`).
    pub fit: Fit,
    /// The smallest size a resize leaves it (a terminal: its expanded size).
    pub min: WorldSize,
    /// The header strip's height in world px. None when there is no header.
    pub header: Option<f32>,
    /// Whether it pushes and is pushed by neighbours (see `rules::solve`).
    pub pushable: bool,
    /// Whether it opens in the Files panel by default (`canvas.pane_new` without a place) and can
    /// move between the panel and the canvas.
    pub dockable: bool,
    /// Whether the content handles pinch when the person is working in it.
    pub zooms: bool,
    /// Whether the content scrolls with the wheel when the person is working in it.
    pub scrolls: bool,
    /// How the person enters it (see `input::press_owner`).
    pub enter: Enter,
    pub content: Content,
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

/// The orchestrator chat: its opening size, and the smallest that keeps its composer usable.
pub const CHAT: WorldSize = WorldSize::new(460., 680.);
pub const CHAT_MIN: WorldSize = WorldSize::new(240., 280.);

/// The declared behavior of a pane of `kind`.
pub fn traits(kind: &Kind) -> Traits {
    let base = Traits { default: PREVIEW, fit: Fit::Fixed, min: MIN, header: Some(HEADER), pushable: true, dockable: false, zooms: false, scrolls: false, enter: Enter::Never, content: Content::Text };
    match kind {
        // An expanded terminal keeps at least a 1.5-pill-wide, three-header-tall body.
        Kind::Terminal { .. } => Traits { default: WorldSize::new(PILL_WIDTH, HEADER), min: WorldSize::new(PILL_WIDTH * 1.5, HEADER * 3.), scrolls: true, enter: Enter::DoubleClick, content: Content::Grid, ..base },
        Kind::Sub { .. } => Traits { default: WorldSize::new(PILL_WIDTH, HEADER), ..base },
        Kind::File { .. } => Traits { fit: Fit::Column, scrolls: true, enter: Enter::DoubleClick, ..base },
        Kind::Image { .. } => Traits { fit: Fit::Natural, content: Content::Picture, ..base },
        Kind::Pdf { .. } => Traits { default: WorldSize::new(560., 720.), fit: Fit::Natural, scrolls: true, enter: Enter::DoubleClick, content: Content::Document, ..base },
        Kind::Mod { kind, .. } => {
            let shape = crate::mods::pane_shape(kind).unwrap_or_default();
            Traits { default: shape.size, min: shape.min, header: shape.header.then_some(HEADER), dockable: shape.dock, scrolls: shape.scroll, content: Content::Mod, ..base }
        }
        Kind::Browser { .. } => Traits { default: BROWSER, header: Some(BROWSER_HEADER), dockable: true, zooms: true, scrolls: true, enter: Enter::Click, content: Content::Page, ..base },
        // An HTML visual rests as a still and goes live on double-click, like a page after that.
        Kind::Visual { page: Some(_), .. } => Traits { default: BROWSER, dockable: true, zooms: true, scrolls: true, enter: Enter::DoubleClick, content: Content::Page, ..base },
        // SVG and images draw like an image (the body takes region drags); an HTML visual's still
        // where pages go live outside Canopy too, at page size.
        Kind::Visual { path, page: None } => match crate::visual::Format::of(std::path::Path::new(path)) {
            Some(crate::visual::Format::Html) => Traits { default: BROWSER, dockable: true, content: Content::Picture, ..base },
            _ => Traits { fit: Fit::Natural, dockable: true, content: Content::Picture, ..base },
        },
        Kind::Chat => Traits { default: CHAT, min: CHAT_MIN, dockable: true, scrolls: true, ..base },
        Kind::Sim { .. } => Traits { default: SIM, dockable: true, content: Content::Device, ..base },
    }
}
