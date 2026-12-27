//! The size a new pane opens at, before the camera moves.
use super::layout::BORDER;
use super::step::Viewport;
use super::traits::{Fit, TEXT_COLUMN, Traits};
use super::units::{Point, Rect, WorldSize};

/// Natural content and its fixed extra chrome, both in world px at 100%.
pub struct Natural {
    pub content: WorldSize,
    pub chrome: WorldSize,
}

/// Margin per side between a new pane and the uncovered canvas edge, in px at 100%.
pub const OPEN_MARGIN: f32 = 32.;

/// The widest a fitted pane gets, px at 100%; a simulator is a phone and stops at `FIT_PHONE`.
pub const FIT_WIDTH: f32 = 860.;
pub const FIT_PHONE: f32 = 420.;
/// A fitted pane's side padding: this share of the room between the sides, up to the user's most.
const FIT_SHARE: f32 = 0.06;
/// Above a fitted pane: at least this far from the canvas's top, and this far under what
/// covers the top. Below: the room the toolbar stands in.
const FIT_TOP: f32 = 24.;
const FIT_UNDER: f32 = 20.;
const FIT_BOTTOM: f32 = 78.;

/// Between the panes of a fitted row.
const ROW_GAP: f32 = 32.;

/// How wide a fitted pane of at most `cap` px is in `room`.
fn fit_width(cap: f32, room: f32, most_side: f32) -> f32 {
    (room - 2. * (room * FIT_SHARE).min(most_side)).min(cap)
}

/// The fitted row (law 13): every pane side by side in the order given, the same top, each
/// centered in a slot `ROW_GAP` from the next one, so none overlap. The first stands where
/// [`smart_fit`] puts a lone pane; the camera brings any other one there.
pub fn fit_row(row: &[Traits], canvas: Point, free: [f32; 4], most_side: f32) -> Vec<Rect> {
    let room = (canvas[0] - free[0] - free[2]).max(0.);
    // A narrow kind (a phone) still takes a whole slot.
    let slot = fit_width(FIT_WIDTH, room, most_side);
    let (mut shift, mut last) = (0., None);
    row.iter().map(|t| {
        let [x, y, w, h] = smart_fit(t, canvas, free, most_side);
        let own = w.max(slot);
        if let Some(last) = last { shift += (last + own) / 2. + ROW_GAP; }
        last = Some(own);
        [x + shift, y, w, h]
    }).collect()
}

/// Where a fitted pane goes (law 13), as canvas-local screen px at 100%. `canvas` is the canvas's
/// size and `free` what its sides cover of it (left, top, right, bottom). The pane is centered in
/// the room between the sides, so its left and right padding are always equal, and at most
/// `most_side` (`canvas.fit_padding`).
pub fn smart_fit(t: &Traits, canvas: Point, free: [f32; 4], most_side: f32) -> Rect {
    let [left, top, right, _] = free;
    let room = (canvas[0] - left - right).max(0.);
    let width = fit_width(t.fit_width, room, most_side).max(t.min.w);
    let y = (top + FIT_UNDER).max(FIT_TOP);
    [left + (room - width) / 2., y, width, (canvas[1] - FIT_BOTTOM - y).max(t.min.h)]
}

/// Size a new pane at 100% (law 6). Shrink natural content uniformly, then add its
/// chrome, the header and the frame. The kind's minimum takes priority if space runs out.
/// Fixed panes and natural panes without dimensions use the kind's default.
pub fn open_size(t: &Traits, natural: Option<Natural>, view: &Viewport) -> WorldSize {
    let [_, _, w, h] = view.open;
    let (w, h) = (w - 2. * OPEN_MARGIN, h - 2. * OPEN_MARGIN);
    let (w, h) = match t.fit {
        Fit::Fixed => return t.default,
        Fit::Column => (TEXT_COLUMN.min(w), h),
        Fit::Natural => {
            let Some(Natural { content, chrome }) = natural else {
                return t.default;
            };
            let chrome_w = chrome.w + 2. * BORDER;
            let chrome_h = chrome.h + 2. * BORDER + t.header.unwrap_or(0.);
            let scale = ((w - chrome_w) / content.w)
                .min((h - chrome_h) / content.h)
                .clamp(0., 1.);
            (content.w * scale + chrome_w, content.h * scale + chrome_h)
        }
    };
    WorldSize::new(w.max(t.min.w), h.max(t.min.h))
}
