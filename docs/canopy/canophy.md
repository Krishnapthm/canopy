# canophy

canophy (canopy + physics, always lowercase) is the one place that decides where panes are,
how big they are, and how the canvas is looked at. It lives in `src/canophy/`. Read this page
before you touch pane geometry, zoom, resize or docking, or before you add a pane kind.

## Why it exists

Before canophy, about 90 places in the window code did their own zoom math. A pane's rect was
in canvas pixels but its header was a fixed number of screen pixels, so every content kind
corrected for the header differently, and each fix broke another kind at another zoom. canophy replaces those sites
with three things: each kind declares how it behaves once, every change goes through one
function, and everything draws from one layout.

## The laws

These are product decisions. Code that breaks one is a bug, whatever the test suite says.

**1. Zoom is a picture.** Everything inside a pane, header included, scales with the canvas.
Only overlay chrome keeps its screen size: the helper bar, resize grips, the selection
outline, wires and the marquee.

**2. A pane the person opens eases the camera to 100%.** Panes an agent creates never move
the camera. When one lands out of view, a toast with a jump action says so.

**3. The Files panel shrinks the canvas.** The canvas keeps its left edge and reveals the
entered pane when the panel covers it.

**4. Zoom and collapse never change a terminal's grid.** Resizing reflows it once, on release.
Collapsing hides the grid but keeps its last open size for expansion.

**5. With Zoom on pane entry enabled, entering a pane eases the camera to 100%.** Leaving
restores the view from before entry unless you pan or zoom while inside.

**6. A new file-backed pane fits its content to the visible canvas at 100%.** Images and
first PDF pages keep their proportions, and a text preview opens as a reading column. The
pane's minimum size takes priority when space runs out.

**7. Content you're working in gets the pinch.** A pane that handles pinch gets it when
entered on the canvas, docked or popped out. Otherwise, the pinch zooms the canvas.

**8. Rasterized content draws for its resting scale.** A PDF rasterizes for the ease's
destination from its first bitmap and keeps its current raster during a gesture.

**9. Closing the last browser tab closes its pane.** This applies on the canvas, in the
Files panel and in a pop-out.

**10. Plain scroll moves the content you're working in.** A pane that scrolls gets the wheel
when entered on the canvas (double-click), docked or popped out. Over any other pane, plain
scroll pans the canvas, and Cmd/Ctrl+wheel always zooms it.

## How it works

The [canophy module](../../src/canophy/mod.rs) owns camera conversion, pane
traits, and layout. Input becomes an intent. The layout step applies the
intent and runs the geometry laws. Render consumes the resulting layout.

A terminal uses the pane's world size for its grid. A PDF uses the world
size, display scale, and raster scale separately. These distinctions keep
zoom from reflowing content or rasterizing PDFs on every gesture frame.

Commands carry their origin. A person opening a pane moves the camera to it.
A control-socket caller leaves the camera alone and gets an out-of-view
toast when needed.

## Add a pane kind

1. Add the variant to `canvas::Kind`. The match in `traits()` has no catch-all, so the build
   fails until you declare the kind's `Traits`.
2. Draw its body inside the pane frame the canvas already draws, from `Layout`. Size chrome
   with `wpx(n)`, never `px(n * zoom)`. Size content from `layout.body_world` when it must not
   change with zoom, and from `layout.body` when it fills the screen rect.
3. Declare its `fit` in `Traits` and use `open_size` to choose its initial size. Open it
   with an `Intent` (`Place` for a new rect). If the person can open it, call `show_full_size`
   after it lands.
4. Give it helper bar actions through the shared helper bar.
5. Add its parts to the scale-equivalence test if it draws its own chrome.

A mod pane kind needs no Rust: its `mod.json` `"pane"` block declares `header`, `size` and
`min`, which `mods::pane_shape` feeds into `traits()` (see the Layouts and Mods wiki page).

## Add or change a law

1. Write the law as one sentence a person would notice, and agree it with the maintainer first.
2. Put it in `step` at its place in the order (apply, size, camera, check), or, if it is an
   ease over time, in the window with `Motion`, landing each frame as an `Intent`.
3. Add the invariant to `check::document` (or a `Violation` for the step that breaks it) so
   debug builds catch any path that skips it.
4. Add a unit test for the law and an `Op` to the property test in `tests.rs` that exercises
   it in random sequences.
5. Update the laws above, the module docs in `mod.rs`, and the user-facing page (Canvas in
   the wiki).

## Testing

The [geometry tests](../../src/canophy/tests.rs) exercise the laws and random
intent sequences. The native render test compares the same pane chrome at
two scales. If a debug invariant fails, replay the recorded intents as a
focused test.
