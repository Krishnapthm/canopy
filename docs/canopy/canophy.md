# canophy

canophy (canopy + physics, always lowercase) is the one place that decides where panes are,
how big they are, and how the canvas is looked at. It lives in `src/canophy/`. Read this page
before you touch pane geometry, zoom, resize or docking, or before you add a pane kind.

## Why it exists

Before canophy, about 90 places in the window code did their own zoom math. A pane's rect was
in canvas pixels but its header was a fixed number of screen pixels, so every content kind
corrected for the header differently, and each fix broke another kind at another zoom. The
history is in [plans/canophy/plan.md](plans/canophy/plan.md). canophy replaces those sites
with three things: each kind declares how it behaves once, every change goes through one
function, and everything draws from one layout.

## The laws

These are product decisions. Code that breaks one is a bug, whatever the test suite says.

**1. Zoom is a picture.** Everything inside a pane, header included, scales with the canvas.
Only overlay chrome keeps its screen size: helper bars, annotation controls, resize grips, the selection outline, wires and the marquee.
The canvas places a horizontal annotation bar below its pane when possible and
uses the shared helper placement to keep it clear of panes and window edges.
A terminal header can move below the body or be hidden. Its configured
height applies in world pixels, and layout takes it out of the terminal grid area.

**2. A pane the person opens eases the camera to 100%.** Panes an agent creates never move
the camera. When one lands out of view, a toast with a jump action says so.

**3. Panels beside the canvas shrink it.** The canvas reveals the entered pane when one covers
it. A panel that floats over the canvas takes no room, and fitting keeps clear of it.

**4. Zoom never changes a terminal's grid.** Resizing reflows it during the drag.

**5. Entering a pane fits it (law 13), whatever its kind.** Leaving puts back the view from
before entry, unless you panned or zoomed while inside. A pane that was fitted already stays
fitted. `canvas.zoom_on_enter = false` leaves everything where it is, and so does an agent.

**6. A new file-backed pane fits its content to the visible canvas at 100%.** Images and
first PDF pages keep their proportions, and a text preview opens as a reading column. The
pane's minimum size takes priority when space runs out.

**7. Content you're working in gets the pinch.** A pane that handles pinch gets it when
entered on the canvas, docked or popped out. Otherwise, the pinch zooms the canvas.

**8. Canvas zoom preserves pane layout.** File, PDF, image, mod and simulator panes lay
out at 100%. Their picture scales to the live camera throughout the gesture and at rest.
The terminal renderer keeps its grid and uses the held raster camera for sharper glyphs.
On macOS, an AppKit container scales the browser's fixed CSS viewport. The Linux CEF
prototype still resizes its page. PDFs keep their bitmaps while the camera moves and
refresh their raster scale after it settles.

**9. Closing the last browser tab closes its pane.** This applies on the canvas, in the
tab and in a pop-out.

**10. Plain scroll moves the content you're working in.** A pane gets the wheel when entered on
the canvas (double-click), docked or popped out, even at the ends of its content, so the canvas
never pans under it. Over any other pane, plain
scroll pans the canvas, and Cmd/Ctrl+wheel always zooms it. Each view of a file (a pane, its
tab) keeps its own scroll.

**11. A press moves a pane until you enter it.** On any pane you have not entered, pressing
anywhere selects it and dragging moves it; its content never sees the press (`press_owner`).
A double-click enters every kind the same way (`enter_pane`), and a pane being annotated takes
its marks without it. `Traits.enter` says what entering gives: a `Program` (terminal, web page,
live visual) keeps Escape and leaves by the leave key or a press outside; `Content` (file,
image, PDF, note and mod, simulator) also leaves by Escape (`escape_leaves`).

**12. Tile view locks the canvas camera and free placement.** `State::step` drops hand
intents for pan, zoom, move and pane edge resize. `glide_to` leaves the camera alone.
The split tree supplies pane rects and divider hit strips. A divider moves size
between its two immediate children, and zoom gives one pane the entire split
area until toggled off. Wheel scroll and presses reach terminal text. Drag a terminal
header grip onto another tiled pane to swap their places. The zoom keys size the text of
every tiled terminal together (`Tile::text`, which starts at the canvas zoom from
before entry clamped to 0.5..1, drawn through each terminal's `tile_zoom`
override), so tiles read alike whatever their canvas text zoom. Zooming out leaves the grid on the
canvas (law 14); ungrouping by hand (`Leave::Gather`) leaves the panes where the grid was, side
by side at their own sizes, and gives each terminal its own text zoom back. When the app ends
the grid (`Leave::Restore`: undo, a plan that was answered, a save) the previous camera and pane
positions return.
Terminals, agents and boxed panes all tile. No wires are drawn. A save made while tiled writes what
leaving would (`tile::put_back`); a pane the grid took in after it began is placed clear of the rest. Cell edges are snapped to device pixels, so one line
stays one line. The toolbar rises over the grid and never resizes a cell. When a side moves the
cells, programs hear of their new size once it rests (`fit::SETTLE`), as in law 13.

**13. A fitted pane sits between the sides.** Fitting one pane puts it at 100%, centered in the
room between the canvas's sides, at most 860 px wide (a simulator 420) with side padding of 6% of
that room and at most `canvas.fit_padding`, 64 px (`open::smart_fit`, `Traits.fit_width`). It follows the sides in the
same frame, so the padding stays equal while one opens, closes or is dragged. The fit is a view,
held by the window and never saved: a pan, a zoom, or anything that places a pane of the row ends
it and puts every saved place and size back. A terminal's program hears of a new size once the
sides rest, not on every frame of a drag.

Every other pane of the place stands in one row with it (`open::fit_row`), in pane-number order,
32 px apart, with the same top and height, so nothing overlaps. Stepping to another pane only moves
the camera, and a press on a neighbour steps to it (a double-click enters the pane its first press stepped to,
whatever slid under the pointer since). Only the fitted terminal's grid is resized: a
neighbour keeps its own grid, drawn in the row's box (`Reflow::Keep`). Panes that float (pinned,
popped out, tabs) are not in the row, and only the pinned ones are drawn over it. A pane that opens or closes joins or leaves the row.

**14. A grid's panes always stand in its cells.** Zooming out of tile view leaves the grid on the
canvas as a `canvas::Grid`: its split tree, its area, its text zoom and where its panes stood before.
The cells follow from the tree and the area, so they keep the size they had while open and no
program hears of a new one. A pane that is put somewhere (`Move`, `Place`, `Restore`, `Adopt`) takes
the whole area with it (`carry_grids`), a single cell cannot be resized, and push, arrange and undo
see one body, held by the first pane (`bodies`). `seat_grids` runs in every step: a pane that closed,
became a tab, was pinned or changed space leaves its grid, and a last pane left takes its own size
back where the grid stood. The open grid is the window's `Tile`; it is taken out of the document while open, and saving
or leaving writes it back (`tile::put_back`).

## The pieces

| Piece | File | What it is |
|---|---|---|
| World and screen px | `units.rs`, `camera.rs` | World px are canvas px at 100% zoom. Screen px are GPUI's. Only `Camera` converts between them, and its fields are private. |
| `Traits` | `traits.rs` | What a pane kind is: default size, min, header height, whether it pushes neighbours or docks, how it is entered, and what its body draws. |
| `open_size`, `Fit` | `open.rs`, `traits.rs` | Size a new pane at 100% from its fit mode and the uncovered viewport. Natural content shrinks uniformly, with room for chrome and a 32 px gap at each canvas edge. |
| `pinch_owner`, `wheel_owner` | `input.rs` | Choose whether the canvas or pane content handles a pinch or a plain wheel, from the pane kind's traits (`zooms`, `scrolls`) and its current placement. |
| `step(doc, Intent, &Viewport)` | `step.rs` | The only way to change pane geometry or the camera. Applies the intent, then the size law, the camera law and (debug builds) the invariants, in that order. |
| `Layout` | `layout.rs` | `layout(camera, pane)` gives the pane's screen rect, header height, body rect, scale, and body size in world px. Render reads this and nothing else. |
| `pane_camera` | `layout.rs` | Pick the layout camera for the pane kind. Boxed panes use 100% and terminals keep their raster camera. |
| `drawn`, `picture`, `Picture` | `motion.rs`, `src/window/canvas_view/scaled.rs` | Law 8. `Motion` holds the raster camera while the camera moves, and `drawn` returns it. Render reads `pane_camera` and wraps each pane in `Picture`, which scales and moves it onto the live camera (`picture`) through GPUI's `Window::with_picture` (a vendored patch). Laid-out bounds stay still during a pan, so GPUI's view cache reuses each idle terminal. |
| `ScaledPane`, `wpx` | `src/window/canvas_view/scaled.rs` | Draws one pane subtree at its layout scale by changing the rem size, so chrome written in `wpx(n)` is `n` px at 100%. |
| `Motion` | `motion.rs` | Camera eases and momentum. Time is passed in; each frame is an `Intent::Camera`. Eases zoom geometrically, by the same ratio each frame. |
| `check` | `check.rs` | The invariants (no bad rects, nothing below its min, zoom in range, the camera round trip, camera actions leaving panes where they are). |

A frame goes like this. Input becomes an `Intent`, `step` applies it, the window runs push
(`solve_layout`), and render calls `layout` for each
pane and wraps its subtree in `ScaledPane::new(layout.scale, ...)`. `sync_panes` then hands
each live view what it needs from the layout: a terminal its scale and `body_world` (its
grid comes from `body_world`, so zoom cannot change it), and a PDF its world body size
and the settled raster scale.

Canvas pane bodies are drawn only in the current place and when they intersect the viewport.
`sync_panes` still computes layout for panes in the current place, including off-screen panes.
Terminal views use GPUI's view cache, so output in one visible terminal redraws that terminal
without re-rendering the other unchanged terminals. Terminal views stay attached while hidden
and ingest output into their grids. A terminal has one view: its canvas cell's, which its tab's
pane uses too (`AppWindow::tab_term`), and which moves to the pane when the layout has no canvas.
It takes the keyboard only once entered (`AppWindow::pane_focus`). Beside an agent block each
pane keeps a second view of its own. Two seconds after its output settles, a terminal packs the
history out of view (Ghostty's LZ4 pages, `Vt::pack_some`), and one that is off screen lets go of
its drawing state (`TerminalView::rest_soon`). Output requests a
redraw only when the view was drawn in the latest window frame. After typing, the first changed
output requests a frame immediately and further chunks wait for that terminal's next render.
Other output shares a 33 ms clock.

An idle window has no timer ticking. Work that used to run on a 400 ms poll and a 500 ms core
sync now runs when something asks for it. The core loop sleeps on the core's event stream (events are taken at most twice a second; a
burst is one pass). Housekeeping (`AppWindow::housekeep`: layout documents, where
terminals go, hidden-tab sizes) runs 150 ms after a redraw request, a `publish`, or the window
coming forward, and again only while a document read keeps failing or hidden tabs are settling. The window's bounds observer asks too, since a resize notifies nothing else. It runs on every redraw request, debounced to at most two passes a second, so while an agent's status keeps redrawing the window it keeps running at that pace: this is fewer passes than the old fixed ticks, not zero work.
Toasts have a 400 ms clock only while one has a deadline. The window's activation and appearance
come from GPUI observers. Without a file watcher the disk is scanned once a second; with one, it
is scanned when the window comes forward. A timer may exist only while work is pending, and an
unchanged pass must not request a redraw (`idle_canvas_does_not_render`).

Who asked matters for laws 2 and 5. Commands carry `person`: true for clicks, keys and mods, false
for the control socket (agents and scripts). Paths that open panes take it and call
`show_full_size` for the person or `toast_out_of_view` for an agent.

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
`min`, which `mods::pane_shape` feeds into `traits()` (see docs/site/content/layouts-and-mods.md).

## Add or change a law

1. Write the law as one sentence a person would notice, and agree it with the maintainer first.
2. Put it in `step` at its place in the order (apply, size, camera, check), or, if it is an
   ease over time, in the window with `Motion`, landing each frame as an `Intent`.
3. Add the invariant to `check::document` (or a `Violation` for the step that breaks it) so
   debug builds catch any path that skips it.
4. Add a unit test for the law and an `Op` to the property test in `tests.rs` that exercises
   it in random sequences.
5. Update the laws above, the module docs in `mod.rs`, and the user-facing page
   (docs/site/content/canvas.md).

## Testing

`cargo test --locked` runs the unit laws, the property test (set `PROPTEST_CASES=5000` for a
deeper local run), a `canvas.json` round trip, and the scale-equivalence test, which renders
real pane chrome at 100% and 50% and checks every part is exactly half. A debug build panics
on a broken invariant with the violation, the intent that broke it and the last 256 intents,
so feeding those intents to `step` in a test reproduces the bug. Delete any
`proptest-regressions/` folder a failing run leaves behind once the bug has its own test.
