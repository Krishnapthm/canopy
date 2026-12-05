//! The camera's one motion state. Before it, "has the camera come to rest?" was answered by
//! three separate checks; now `settled` answers it.
//!
//! While the camera moves, panes are laid out at a held zoom, the raster, and drawn as a
//! picture scaled to the live zoom (law 8, `drawn`), the way macOS moves finished window
//! pictures. Nothing is laid out, shaped or rasterized again until the picture would scale
//! past `PICTURE` or the camera rests.
use super::camera::Camera;
use super::units::Point;
use std::time::{Duration, Instant};

/// How long a camera ease takes.
pub const EASE: Duration = Duration::from_millis(180);
/// How long a zoom gesture must be still before it counts as over.
pub const GESTURE_REST: Duration = Duration::from_millis(160);
/// How far a moving picture may scale its laid-out panes: past 1.4 upscaled glyphs go soft,
/// below 0.5 they alias. The wide band is the hysteresis, so a zoom never toggles between rasters.
pub const PICTURE: [f32; 2] = [0.5, 1.4];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    /// Nothing is moving the camera.
    #[default]
    Rested,
    /// A pinch or modified wheel moved the zoom at `since`; it rests `GESTURE_REST` later.
    /// Panes are laid out at zoom `raster` meanwhile.
    Gesture { since: Instant, raster: f32 },
    /// The camera glides from `from` to `to`, keeping screen point `anchor` on its path.
    /// Panes are laid out at zoom `raster` meanwhile.
    Easing { from: Camera, to: Camera, start: Instant, anchor: Point, raster: f32 },
}

impl Motion {
    pub fn ease(from: Camera, to: Camera, anchor: Point, now: Instant) -> Self {
        Self::Easing { from, to, start: now, anchor, raster: from.zoom() }
    }
    /// A zoom gesture moving at `now`. One already moving keeps its raster; a new one starts
    /// at `zoom`, the zoom before its first step.
    pub fn gesture(self, zoom: f32, now: Instant) -> Self {
        let raster = match self { Self::Gesture { raster, .. } => raster, Self::Rested | Self::Easing { .. } => zoom };
        Self::Gesture { since: now, raster }
    }
    /// After the camera moved to `zoom`: lay out again at it once the picture would leave `PICTURE`.
    pub fn hold(&mut self, zoom: f32) {
        if let Self::Gesture { raster, .. } | Self::Easing { raster, .. } = self
            && !(PICTURE[0]..=PICTURE[1]).contains(&(zoom / *raster))
        {
            *raster = zoom;
        }
    }
    /// The zoom panes are laid out at this frame: the camera's own once nothing moves it.
    /// State, not the clock, decides: a gesture holds its raster until the window rests it
    /// (on the gesture's end, or `GESTURE_REST` after its last event), so every reader agrees.
    pub fn raster(&self, zoom: f32) -> f32 {
        match *self {
            Self::Gesture { raster, .. } | Self::Easing { raster, .. } => raster,
            Self::Rested => zoom,
        }
    }
    /// Whether terminal grids and PDF pages may refit to the zoom (nothing is moving it).
    pub fn settled(&self, now: Instant) -> bool {
        match self {
            Self::Rested => true,
            Self::Gesture { since, .. } => now.saturating_duration_since(*since) >= GESTURE_REST,
            Self::Easing { .. } => false,
        }
    }
    /// Where an ease is headed.
    pub fn target(&self) -> Option<Camera> {
        match self { Self::Easing { to, .. } => Some(*to), Self::Rested | Self::Gesture { .. } => None }
    }
    /// The camera for this frame of an ease, and whether the ease goes on. None when not easing.
    pub fn frame(&self, now: Instant) -> Option<(Camera, bool)> {
        let Self::Easing { from, to, start, anchor, .. } = *self else { return None };
        let t = now.saturating_duration_since(start).as_secs_f32() / EASE.as_secs_f32();
        if t >= 1. { return Some((to, false)); }
        let a = ease_out(t);
        // Geometric, so each frame zooms by the same ratio: perceived zoom is logarithmic.
        let zoom = from.zoom() * (to.zoom() / from.zoom()).powf(a);
        let (f, w) = (from.to_world(anchor), to.to_world(anchor));
        Some((Camera::anchored([f[0] + (w[0] - f[0]) * a, f[1] + (w[1] - f[1]) * a], anchor, zoom), true))
    }
}

/// Cubic ease-out over `t` in 0..=1.
pub fn ease_out(t: f32) -> f32 { 1. - (1. - t.clamp(0., 1.)).powi(3) }

/// The camera panes are laid out under this frame: the live camera at the raster zoom, with
/// its origin, so a picture scaled by `live.zoom() / raster` about the canvas's top-left lands
/// each pane where the live camera shows it. The live camera itself once nothing moves.
pub fn drawn(motion: &Motion, live: Camera) -> Camera {
    let [x, y] = live.origin();
    Camera::new(x, y, motion.raster(live.zoom()))
}
