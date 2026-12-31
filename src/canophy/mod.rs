//! canophy (canopy + physics): the one authority on where panes are, how big they are and how
//! the canvas is looked at. Pure Rust: no GPUI, no clock, no settings beyond what callers pass.
//! docs/canopy/canophy.md explains the laws and how to extend them.
//!
//! # The laws
//!
//! - Law 1. Zoom scales pane content and its header together.
//! - Law 2. Panes the person opens ease the camera to 100%. Panes agents open leave it in place.
//! - Law 3. Panels beside the canvas shrink it.
//! - Law 4. Terminal grids reflow during resize.
//! - Law 5. Entering with zoom-on-enter enabled fits the pane (law 13); leaving restores the prior view unless it changed.
//! - Law 6. New file-backed panes use `open_size` to fit their content to the visible canvas at 100%.
//! - Law 7. Content with its own zoom gets the pinch when entered, docked or popped out (`input::pinch_owner`).
//! - Law 8. Panes use `pane_camera` to keep layout independent of camera zoom.
//! - Law 9. Closing a browser pane's last tab closes the pane.
//! - Law 10. A plain wheel scrolls the pane the person has entered, at its ends too, and pans the canvas elsewhere (`input::wheel_owner`).
//! - Law 11. A press moves a pane until a double-click enters it (`input::press_owner`). Escape leaves it, unless a program needs Escape (`input::escape_leaves`).
//! - Law 12. Tile view locks the canvas camera and free placement (`Intent::by_hand`). Split dividers still resize adjacent panes.
//! - Law 13. A fitted pane sits at 100% centered between the canvas's sides (`open::smart_fit`) and
//!   follows them, the others in one row beside it (`open::fit_row`). The fit is a view: it ends
//!   on a pan or zoom, and every pane's saved place and size come back.
//! - Law 14. A grid's panes always stand in its cells (`canvas::Grid`): they move as one body and keep
//!   their open size (`Document::seat_grids`, `carry_grids`).
//!
//! # Step order
//!
//! Every change to the canvas runs these steps in this order, and no step writes something an
//! earlier step read:
//!
//! 1. **apply**: the change itself (a move, a resize, a pan, an opened pane).
//! 2. **size laws**: a pane never shrinks below its kind's `min` on resize. A simulator's drag resize snaps to its
//!    device (`snap_sim_size`).
//! 3. **push**: pushable neighbours make room (`rules::solve`, the canvas push setting).
//! 4. **camera laws**: the zoom stays inside `ZOOMS` and the place's `zoom_range`, and a
//!    viewport change brings the entered pane back into the uncovered part
//!    (`Intent::ViewportChanged`). The `Open` law (a pane the person opens eases the camera to
//!    100%; an agent's pane never moves it) and Law 5 are eases over time, so the window starts
//!    them with an intent and `Motion`, and each frame lands as an `Intent::Camera`.
//! 5. **check**: debug builds run `check::document` after every step. A broken invariant
//!    panics with the violation, the intent that broke it and the last 256 intents (the
//!    replay ring), so the bug can be reproduced by feeding those intents to `step`. Release
//!    builds skip the check and the ring.
//!
//! Every camera and pane-geometry change goes through `step(doc, Intent, &Viewport)`, which runs
//! steps 1, 2, 4 and 5 in that order. Push (step 3) depends on the window's settings, so the
//! window runs it right after `step` (`solve_layout`), before anything reads the result.
//! Camera motion over time (eases, gestures) is one `Motion` value; time is passed in.
//!
//! # Spaces
//!
//! World px are canvas px at 100% (`units`); screen px are GPUI's `Pixels`. Only `Camera`
//! converts between them, and its fields are private so no caller does zoom math by hand.

pub mod camera;
#[cfg(any(test, debug_assertions))]
pub mod check;
pub mod input;
pub mod layout;
pub mod motion;
pub mod open;
pub mod rules;
pub mod split;
pub mod step;
pub mod traits;
pub mod units;
#[cfg(test)]
mod tests;

pub use camera::{Camera, focus_fit, keep_in_view, reveal, visible, widen, zoom_range};
pub use input::{Placement, Owner, escape_leaves, pinch_owner, press_owner, wheel_owner};
pub use layout::{Layout, body_world, layout, pane_camera};
pub use open::{Natural, fit_row, open_size};
pub use rules::{arrange, nearest_spot, solve, tile_cards};
#[cfg(test)]
pub use rules::tile;
pub use split::{Arrangement, Direction, Divider, Split, drop_zone};
pub use motion::{Motion, picture};
pub use step::{Effects, Intent, Viewport, derive_pinned, step};
pub use traits::{Enter, TabUse, traits};
pub use units::{Point, Rect, WorldRect, WorldSize, intersects, union};
