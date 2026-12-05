# Smooth canvas zoom, steady cursor, clean pane corners

One PR. Branch `fix/canvas-zoom-smoothness` from `main`, in its own worktree (the current
branch `feat/canopy-theme-refresh` has uncommitted theme work we must not touch).

## Context

Three things feel wrong on the canvas:

1. **Zoom jitters.** Pinching or Cmd+wheel zooming makes terminal text wobble and step in
   size, and big canvases stutter.
2. **The pointer flickers while keys are held.** This is worst when holding Space to pan or
   holding a key in a terminal while the trackpad moves.
3. **Terminal pane corners poke out.** The pane outline is rounded, but the terminal's dark
   body is a sharp square drawn over it, and the outline looks cut along the edge
   (screenshot).

### How macOS does it (research, sources in the reports)

Stage Manager, Mission Control and the Dock genie never ask the app to lay itself out again
at every animation frame. The app hands over a finished picture (its backing store). The
window server moves, scales and warps that picture on the GPU with one floating-point
transform. When the motion ends, the app redraws crisp at the final size. Raphael Salaja's
disassembly of the Dock found it: Dock computes a mesh per frame and calls
`SLSTransactionSetWindowWarp`, and WindowServer draws the window image through it. Apple's
Core Animation docs describe the same split: content cached as bitmaps, geometry animated
separately, re-render on settle. No jitter comes from this because nothing inside the picture
is re-measured or re-rounded mid-motion. Sources: [the genie effect](https://www.raphaelsalaja.com/work/genie),
[Core Animation basics](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/CoreAnimationBasics/CoreAnimationBasics.html),
[UI responsiveness](https://developer.apple.com/documentation/Xcode/understanding-user-interface-responsiveness),
[CGSInternal headers](https://github.com/NUIKit/CGSInternal/blob/master/CGSWindow.h),
[setHiddenUntilMouseMoves](https://developer.apple.com/documentation/appkit/nscursor/sethiddenuntilmousemoves(_:)).

### Why Canopy jitters today (root causes, from the code)

Canopy does the opposite of macOS. Each frame of a zoom, the whole pane is laid out again at
the new size:

- `ScaledPane` (`src/window/canvas_view/scaled.rs`) changes the rem size to `font × zoom`, so
  every header, label and title is re-measured and re-shaped at a new font size every frame.
- Terminals draw at `font_size × zoom` (`src/terminal.rs` `font_px`, `Scaled`), and
  `font_cell_metrics` **rounds the cell to whole device pixels** (`width = face_width.round()`,
  `height = face_height.round()`). With 80 columns, a rounding error of up to 0.5 px per cell
  becomes up to 40 px of grid width that jumps back and forth as the zoom changes, while the
  pane frame scales smoothly. That is the wobble. `paint_grid` also floors the centering gap
  and snaps the origin.
- GPUI snaps glyph y to whole device pixels (`SUBPIXEL_VARIANTS_Y = 1`), so each row's
  baseline jumps independently. That causes shimmer.
- Every new font size misses GPUI's shaping cache and **rasterizes every visible glyph again**
  into the sprite atlas, which never evicts glyphs. A long pinch rasterizes the screen dozens
  of times and keeps them all. The terminal's per-row draw cache is also invalidated every
  frame.
- Each pinch event also serializes every pane to JSON for mods (`canvas_changed` →
  `publish_canvas_panes`), even though zoom never changes pane data.
- Eases interpolate zoom linearly (`motion.rs`), so zooming out feels faster than zooming
  in. Perceived zoom is logarithmic.

### Why the pointer flickers

GPUI's default `CursorHideMode::OnTypingAndAction` calls
`NSCursor.setHiddenUntilMouseMoves(YES)` on **every** key-down that produces a character,
key repeats included (`vendor/gpui-pre/src/window.rs` ~6040). Holding Space (canvas pan, shows
`OpenHand`) or any key in a terminal fires that roughly 30 times a second. Each trackpad
movement un-hides the pointer and the next repeat hides it again, so it blinks. GPUI's style
setter is already guarded against setting the same style twice (confirmed in
`gpui-pre-macos/src/window.rs` `set_active_window_cursor_style` and in the research), so the
hide calls are the cause, not style churn. Apple's guidance is to make hide-on-type
edge-triggered: hide once when typing starts and let mouse movement restore it.

### Why the corners poke out

The pane frame (`canvas_view.rs` ~4636) is `.rounded().border_1/2().overflow_hidden()`, but
GPUI clips children to a **rectangle**, and children paint after the parent's border. The
terminal paints a square background over its whole body (`paint_grid`:
`paint_quad(fill(bounds, …))`), covering the rounded corners and the border. Synced panes use
`border_2`, but `canophy::layout` insets the body by `BORDER = 1`, so the body also covers the
inner pixel of a 2 px outline. That is the "cut" edge.

## Approach

### 1. Zoom is a picture while it moves (the macOS model)

Generalize law 8 to every pane: **a pane is laid out and rasterized at its resting scale; while
the camera moves, that finished picture is scaled on the GPU; when the camera rests, it is
drawn crisp again.** This is better than a bitmap snapshot: everything stays vector (quads,
borders, paths), only glyph bitmaps get scaled, and live output keeps updating during the
gesture.

**a. GPUI: a picture transform (vendor patch, `vendor/gpui-pre/src/window.rs`, `scene.rs`).**
Add `Window::with_picture(origin, scale, f)`: a stack of uniform scale-about-origin maps.
Every primitive already funnels through `Scene::insert_primitive`. There, map bounds,
content masks, corner radii, border widths, shadow blur and underline thickness, and path
vertices. Map `insert_hitbox` bounds too, so hover and clicks land on what is drawn.
Monochrome and polychrome sprites just get mapped bounds, so the GPU samples the existing
glyph bitmap at the new size. No new raster happens and nothing is snapped.

Primitives are recorded at rest scale and mapped only as they enter the frame's draw lists.
GPUI replays a cached view's recorded primitives (Canopy caches terminals, so an idle one is
not redrawn), and a replay must take the current frame's transform, not the one it was first
drawn with. Reused hitboxes are mapped the same way. Live content is never frozen, since a
terminal with new output still redraws every frame. Only its layout scale is held. Scale 1 is a
no-op fast path, so a resting canvas costs nothing. Shaders are untouched, and the scene is
shared by Metal, wgpu (Linux) and DirectX, so all three get it. Check the atlas samplers use
linear filtering.

**b. canophy: rest scale vs picture scale (`src/canophy/layout.rs`, `motion.rs`).**
`Layout` gains `raster` (the scale content is laid out at) and `picture = scale / raster`.
`rest_scale` already holds this rule for PDFs. Make it the one source for every pane:
- Rested: `raster = scale`, `picture = 1`. This is exactly today's crisp path.
- Easing and gesture: `raster` starts at the zoom when the motion began. If the picture
  drifts past `[0.5, 1.4]`, it is re-rasterized at the current scale. The wide band is
  hysteresis, so it never toggles. Past 1.4 an upscaled bitmap gets soft, and below 0.5
  minification aliases. (Laying an ease out at its destination was dropped: a zoom-out ease
  would start with tiny text blown up 4x.)
- State, not the clock, rests a gesture: on the gesture's end event, else `GESTURE_REST`
  after its last event.

Store the gesture's raster in `Motion::Gesture`, so it stays one state and needs no extra
flags.

**c. Draw through it (`scaled.rs`, `canvas_view.rs` pill push, `terminal.rs`).**
`ScaledPane::new(layout, child)` takes the layout. It lays the child out at
`screen size / picture` with rem `font × raster`, then paints inside
`with_picture(screen origin, picture)`. Pane call sites pass `layout` instead of `scale`.
`sync_panes` hands terminals `raster` instead of `scale`. Cell metrics, glyph sizes, the
row-draw cache and the atlas then stay fixed for the whole gesture. Whole-pixel cell rounding
stays as it is (it is Ghostty-correct at rest), and the picture transform moves the grid as
one rigid block, so the wobble is gone. Native views (browser, simulator) are outside the
GPUI scene and keep their current path.

**d. Smaller fixes on the same path.**
- `Motion::frame`: interpolate zoom geometrically (`from × (to/from)^a`) for constant
  perceived speed.
- Camera-only changes (pinch, wheel zoom, pan) skip `publish_canvas_panes` and the pane JSON
  in `canvas_changed`. The camera save stays debounced as now.

### 2. Cursor: hide once, only when typing into text

- GPUI patch (`window.rs` ~6040): hide-on-typing skips `is_held` repeats (edge-triggered, as
  Apple recommends).
- Canopy: set `cx.set_cursor_hide_mode` from focus. Use `OnTyping` while a text target has
  focus (terminal, inputs, editor) and `Never` while the canvas itself has focus, where keys
  are commands and Space pans.
- **First**, reproduce it E2E in the dev window with a temporary log of hide calls and cursor
  style changes, to confirm this is the path the person sees. Holding Cmd (key hints after
  400 ms) is checked in the same run.

### 3. Pane corners and outline

(On `main` every frame is `border_1` with thicker rings drawn as an outer shadow, so the
`BORDER` mismatch below no longer applies. The fix that shipped is `Layout::inner_radius`:
the terminal rounds its background fills, root and grid, to the frame's inner bottom radius.)

- `Layout` gets the frame width (1, or 2 when synced) instead of the `BORDER` constant, so
  the body never covers the outline. Callers that pass synced state go through `layout()`.
- `Layout` exposes `body_radius` (the outer radius × scale minus the frame width). The
  terminal's background quad uses it for its bottom corners (`paint_grid`'s
  `paint_quad(fill(…).corner_radii(…))`), and square body fills (terminal placeholder, image,
  PDF backdrop) use `.rounded_b(…)` from the same value. One typed value, every body reads it.
- If anything still shows over the outline, paint the outline as an overlay after the body
  (the same frame div with no background). The E2E check decides this.

## Files

- `vendor/gpui-pre/src/window.rs`, `vendor/gpui-pre/src/scene.rs`: picture transform, hitbox
  mapping, edge-triggered cursor hide
- `src/canophy/layout.rs`, `motion.rs`, `tests.rs`, `check.rs`: `raster`, `picture`,
  `body_radius`, frame width, geometric ease
- `src/window/canvas_view/scaled.rs`, `src/window/canvas_view.rs` (pill push, `sync_panes`,
  `zoom_gesture`, `canvas_changed`, pane frame)
- `src/terminal.rs`: draw at `raster`, rounded body background
- `src/window.rs`: cursor hide mode from focus
- Docs: `docs/canopy/canophy.md` (law 8 rewritten, `Layout` table row), wiki Canvas page

## Tests (focused)

- Zoom with one terminal streaming and one idle. Both follow the zoom exactly, and only the
  streaming one redraws (bench `TERMINAL` count).
- canophy unit tests: raster during rest, ease and gesture; band re-raster with hysteresis;
  geometric ease midpoint; the property test checks `picture × raster == scale`.
- The scale-equivalence test in `scaled.rs` is extended: a pane at raster 1 with picture 0.5
  draws exactly the 50% bounds, hitboxes included.
- GPUI unit test: a quad and a sprite inserted under `with_picture` land at mapped bounds.
- `cargo test --locked` and `just test`.

## Verification (E2E, as the person sees it)

1. Before any fix: `cargo build --locked`, then `scripts/dev` (isolated home and core). Record
   a pinch and a Cmd+wheel zoom over 3 to 4 busy terminals, holding Space plus a trackpad
   move, holding a key in a terminal, and a synced and an unsynced terminal's corners at 100%
   and 200%. That is the baseline.
2. Run with `HERDR_APP_BENCH=<file>` and `scripts/bench.py` during a pinch. Expect `ROWS`
   (rows rebuilt) near 0 and lower `FRAME_US` after the change.
3. Same recordings after: no wobble or step in terminal text, crisp within one frame of
   settle, steady pointer, rounded corners with an unbroken outline.
4. Linux: `scripts/sandbox` (Weston) for the wgpu path, the same pinch/wheel and corners.
5. Leave the dev window running for Krishna and say what to look at.

## Commits

`fix(gpui): scale a subtree as one picture` · `perf(canvas): zoom panes as a picture until the
camera rests` · `fix(input): hide the pointer once per typing run, never on the canvas` ·
`fix(panes): round pane bodies inside the frame` · `docs(canophy): every pane draws for its
resting scale`

## Review follow-up: pans are pictures too

Zoom held the raster zoom but laid panes out at the live camera's origin, so every pan step
moved each pane's laid-out bounds. GPUI's view cache compares bounds (origin included), so an
idle terminal ran `render` and `paint_grid` again on every pan frame. Now `Motion` holds the
whole raster camera, `canophy::picture` turns raster and live camera into a scale plus a
screen shift, and `Window::with_picture` takes that shift. Wheel pans, Space and middle drags
and their momentum are gestures (`camera_gesture`), so laid-out bounds stay still while they
move. Drag pans save through `camera_changed` and no longer serialize every pane per move;
`rest_camera` shows mods the panes once when a gesture rests, so pinned panes' world rects
are current.

Still costs a redraw: a terminal crossing the canvas edge, whose clip changes each frame.
Check with `HERDR_APP_BENCH=<file>` and `scripts/bench.py`: `GRID` should stay near 0 while
panning over idle terminals.

## Not doing

- No offscreen per-pane textures or private SkyLight APIs. The picture transform gets the
  same result inside GPUI on every OS.
- No glyph-atlas eviction. It is unnecessary once rasters only happen at rest scales.
- Native browser and simulator views keep their current zoom path.
