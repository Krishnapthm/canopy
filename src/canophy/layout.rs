//! Layout: where a pane is drawn on screen and at what scale. Render, hit tests, browser masks
//! and wires all read this one answer instead of doing their own zoom math.
//!
//! A pane is a picture of its world rect: the header and the body scale together by `scale`,
//! which is the camera zoom on the canvas and 1 for a pinned pane (it keeps its screen size).
//! The pane border is one pixel at 100%. Overlay chrome uses screen pixels.
use super::camera::Camera;
use super::motion::Motion;
use super::traits::traits;
use super::units::{Point, Rect};
use crate::canvas::{Kind, Pane, TermView};
use crate::settings::{self, HeaderPosition};

/// The pane frame at 100% zoom.
pub const BORDER: f32 = 1.;

/// One pane as drawn: everything in screen px relative to the canvas's top-left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The whole pane, frame included.
    pub screen: Rect,
    /// The header strip's height (0 for a pane without one).
    pub header: f32,
    /// Inside the frame, beside the header: where the content draws.
    pub body: Rect,
    /// Screen px per world px for everything inside the pane.
    pub scale: f32,
    /// The body in world px (frame and header taken off in world px): the same at every zoom,
    /// so content sized from it (a terminal's grid, a page's CSS size) never depends on it.
    pub body_world: Point,
}

impl Layout {
    /// A pane docked as a tab: its body fills the tab (`size`, screen px) at
    /// scale 1, with the panel drawing the header.
    pub fn docked(size: Point) -> Self {
        let body = [0., 0., size[0], size[1]];
        Self { screen: body, header: 0., body, scale: 1., body_world: size }
    }
    /// The body's size on screen.
    pub fn body_size(&self) -> Point { [self.body[2], self.body[3]] }
    /// The radius (world px) of the body's corners inside a frame rounded by `outer` world px:
    /// the frame's border is `BORDER` world px (scaled with the pane, like `body`), so the
    /// body's curve sits that much inside it. Content that fills its body rounds to this so it
    /// never covers the frame.
    pub fn inner_radius(&self, outer: f32) -> f32 {
        (outer - BORDER).max(0.)
    }
}

/// Where `pane` draws under `camera`. A pinned pane's world rect is derived from its screen
/// rect (`Document::pin`), so its origin comes from the camera, its size from the pin, and
/// its scale is 1.
pub fn layout(camera: Camera, pane: &Pane) -> Layout {
    let [x, y, ..] = screen(camera, pane, pane.rect.array());
    // The pane's own size, in the units its scale draws: world px, or screen px when pinned.
    let (scale, [w, h]) = match pane.pinned { Some([_, _, w, h]) => (1., [w, h]), None => (camera.zoom(), [pane.rect.w, pane.rect.h]) };
    let (header, bottom) = header_of(pane, h);
    let body_world = body_world(pane, [w, h]);
    let [sw, sh, header] = [w * scale, h * scale, header * scale];
    let inset = BORDER * scale;
    let body = [x + inset, y + if bottom { inset } else { header + inset }, body_world[0] * scale, body_world[1] * scale];
    Layout { screen: [x, y, sw, sh], header, body, scale, body_world }
}

/// The header's height in a pane `h` px tall, and whether it follows the body.
fn header_of(pane: &Pane, h: f32) -> (f32, bool) {
    let (height, bottom) = match pane.kind {
        Kind::Terminal { view: TermView::Open, .. } => terminal_header(),
        _ => (traits(&pane.kind).header.unwrap_or(0.), false),
    };
    (height.min(h), bottom)
}

/// The body of `pane` in world px when the pane is `size`: what its content is sized from.
pub fn body_world(pane: &Pane, [w, h]: Point) -> Point {
    [(w - 2. * BORDER).max(0.), (h - header_of(pane, h).0 - 2. * BORDER).max(0.)]
}

/// Expanded terminal header height in world pixels and whether it follows the body.
pub fn terminal_header() -> (f32, bool) {
    let settings = settings::get();
    match settings.pane_header_position {
        HeaderPosition::Top => (settings.pane_header_height, false),
        HeaderPosition::Bottom => (settings.pane_header_height, true),
        HeaderPosition::Hidden => (0., false),
    }
}

/// The camera used for a pane's layout and its picture. The terminal renderer already
/// preserves its grid and draws sharper glyphs at the held raster scale. Boxed panes
/// lay out at 100%, even at rest.
pub fn pane_camera(motion: &Motion, live: Camera, pane: &Pane) -> Camera {
    use super::traits::Content;
    if pane.pinned.is_some() { return live; }
    let held = super::motion::drawn(motion, live);
    match traits(&pane.kind).content {
        Content::Grid => held,
        // shortcut: CEF uses the drawn viewport, switch once it supports scaling its output at fixed size.
        Content::Page if cfg!(all(target_os = "linux", feature = "cef-prototype")) => live,
        Content::Page | Content::Document | Content::Device | Content::Picture | Content::Text | Content::Mod => {
            let [x, y] = held.origin();
            Camera::new(x, y, 1.)
        }
    }
}

/// Where world rect `rect` of `pane` (its own, or as drawn: a pill's measured size) lands on
/// screen: under the camera, or at its pinned screen size.
pub fn screen(camera: Camera, pane: &Pane, rect: Rect) -> Rect {
    let [x, y, w, h] = camera.rect_to_screen(rect);
    let [w, h] = pane.pinned.map_or([w, h], |[_, _, w, h]| [w, h]);
    [x, y, w, h]
}

/// A canvas surface that is not a pane (a space card on Home): its screen rect and the scale
/// its contents draw at.
pub fn surface(camera: Camera, rect: Rect) -> (Rect, f32) { (camera.rect_to_screen(rect), camera.zoom()) }
