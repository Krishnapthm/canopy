# Benchmarks

Use a fixed scene to compare memory and idle work across builds. Memory depends on the display, window size, terminal history and document, so keep those the same for both runs. Record the machine, OS, display scale, app and core versions, build and whether the window is visible.

## Fixed scene

In an isolated development window, open four idle shell terminal panes, one file pane and one PDF pane. Use the same file, PDF, window size and layout each time. Record the app and core separately at launch, after one minute idle, and after zooming, panning and resizing. Use `HERDR_APP_HOME=<dev-home> <isolated-build> status` for app memory, with the home from the isolated launcher. On macOS, for the app process you started, use `footprint <pid>` and `vmmap -summary <pid>`. Count IOSurfaces and compare the count with the panes. Open and close ten panes, then measure again to check that memory returns.

For allocation attribution, launch the isolated app with `MallocStackLogging=1` and run `malloc_history <pid> -all_by_size` against that app process. Record the setup and tool output with the results. Never inspect another person's app or core process.

Measure marginal memory per terminal on the same build and scene by comparing one idle shell with four idle shells, then divide the change by three. Record idle CPU as a percentage of one core and wakeups per second over the same interval. State whether the core number includes a holder process.

## Results

| Date | Machine | Versions | App footprint | Core footprint | Marginal per terminal | Idle CPU | Wakeups/s |
|---|---|---|---|---|---|---|---|
| 2026-12-09 | MacBook Air, macOS 27.2.1, 2560x1640 at 2x, window visible | Before: debug build of `ec5d81e` (the 400 ms and 500 ms ticks), core 0.1.23 | 104-122 MB, 4 shells, a note, a 30 page PDF | Not measured | About 1.4 MB (103 to 117 MB for 10 more shells); 8 MB stays after closing them | 4.4 Minstr/s | 10.1 (10.3, 10.2, 9.9) |
| 2026-12-09 | Same | After: debug build of `perf/idle-and-resource-debt`, core 0.1.23 | 86-99 MB, same scene | Not measured | About 1.3 MB (87 to 100 MB); 12 MB stays after closing | 0.4 Minstr/s | 6.8 (6.8, 6.8, 6.8) |

Method: `scripts/dev` with `TMPDIR=/tmp/lr130b`, scene built by `canopy do space.new`, `tab.new` and `canvas.pane_new`, window raised, then 3 x 40 s of `proc_pid_rusage` (interrupt plus package idle wakeups and instructions) with nothing typed. The Mac was also running other builds (load average 27 to 74), so read instructions as an upper bound and wakeups as stable but not lab grade. Debug builds, so footprints are larger than a release build. The footprint ranges are the same build at different moments of the run, which is why the two rows overlap: the memory difference is not a result of this change.

### What the idle wakeups were

The 400 ms window poll and 500 ms core sync are gone: they now run only when asked (see [canophy.md](canophy.md), "when the canvas redraws"). That removed about 3.3 wakeups per second and 90% of the idle instructions. The remaining 6.8 per second come from outside those two loops (AppKit, the display link and the core's own events); `sample` shows every Canopy thread blocked, so they are not Canopy timers. They are not attributed further.

### Memory attribution (after build, `MallocStackLogging=1`, `malloc_history -allBySize`)

The largest allocations are system file mappings, not Canopy data: CoreUI asset stores (`CUIStructuredThemeStore`, several of 7 to 118 MB virtual, mostly clean), ICU data, CoreServices store, font files. The dirty IOSurface regions are `CAIOSurfaceCreate` buffers of 17 MB each, the window's swap chain at this window size, so they follow the window size and not the pane count: 8 to 11 regions for the 6 panes, and 49 MB (before) against 33 MB (after) is the swap chain depth at that moment. `footprint` shows IOSurface 33 to 49 MB, Malloc Small 30 to 34 MB, Malloc Large 4 to 20 MB. Nothing here is a per-pane leak, so no source fix was made. The reported 330 MB in the daily app was not reproduced by the fixed scene (86 to 122 MB); the scene has no browser, simulator or long agent history.

Open and close ten PDF panes: 100 to 102 MB, back to 102 MB (the PDFs are off screen and render nothing). Ten shells: +14 MB open, 8 to 12 MB left after closing (allocator pages not returned to the OS, no growth on a second round was checked).

The issue reported approximately 405 MB of app footprint, but its scene was not established as the fixed scene above. It is not a comparable before measurement.

## Scripted scenarios

Run `scripts/bench.py --bin <isolated-build> --seconds 20` with the window visible. It creates a temporary app home and core session, uses fixture programs, prints the artifact directory, and reports app footprint, core plus holder footprint, CPU and macOS wakeups for each scenario. These scripted scenes differ from the fixed six-pane scene, so report their numbers separately. See `scripts/bench.py --help` for options.

The Ghostty comparison is `scripts/bench_compare.py ghostty --root <artifact-directory>`. The Herdr comparison remains disabled until session ownership and config isolation can be verified against the installed CLI. Do not use the daily Herdr session for a benchmark.

## Ten panes, one spinner

Run `scripts/bench.py --bin <isolated-build> --set panes --seconds 20` with the window visible. It opens ten shells on the canvas, measures them idle, then replaces the tenth with a free spinner (one character redrawn in place, no agent state) and measures again. Compare the `ten-shells-one-spinner` row before and after a change to how panes draw. A pane replays its last frame while nothing it shows changed, so only the pane with the spinner should paint: `bench::PANE_PAINTS` counts the panes whose children were painted, and the `panes_repaint_only_when_changed` test asserts it (an idle canvas paints 0 panes, one terminal's output paints 1, a selection change or a camera move paints all 5).

CPU for this scenario is not measured yet: the runs so far drew no frames. Take it with the command above in a session where the window draws, on the base commit and on the change; the issue's profile was 95% CPU for ten terminals with one spinner, 31% of it in `ScaledPane::paint`.

## Memory scene

The memory scene answers one question: how much memory does Canopy hold while you work? It counts everything Canopy owns, not only the app process, because a helper that Canopy starts costs the same memory as the app itself.

Run it with the window visible and the Mac unlocked:

```sh
scripts/bench.py --bin <isolated-build> --set memory --seconds 20
```

It measures three stages, each over 20 seconds:

- `memory-launch`: a fresh space with nothing open.
- `memory-scene`: four idle shells, an agent streaming output (the bench's `agent.py`), a note, `scripts/bench_compare.py` in a file pane and a generated 30 page PDF.
- `memory-browser`: the scene plus a browser pane on a local page.

Each stage reports physical footprint (the number Activity Monitor shows) for the app, its helpers, and the core with its holders. The headline is the mean of their total, sampled once a second, because memory moves with every frame. A single reading taken while a frame is in flight can be 15 MB off.

How it counts:

- **Helpers** are the processes macOS holds the app responsible for: its children and the WebKit services a browser pane starts. The bench starts the app the way the Dock does, responsible for itself (`posix_spawn` with responsibility disclaimed), then activates it so its window draws. Started from a terminal instead, those services would count against the terminal.
- **Programs in terminals** are not counted. They belong to the core's holders, and they are your work, not Canopy.
- **The home** starts with `browser-store-clean`, as after a clean quit. A first ever start still clears the browser store once, which loads WebKit.

Run each build twice and use the second run, or run a short warm-up first (`--seconds 2`). The first run of a new binary compiles Metal shaders and starts `MTLCompilerService`, a helper that later runs skip. Discard any run whose scene draws fewer than 5 frames a second: a covered window or a locked Mac draws nothing, and an undrawn window holds less memory. Run one benchmark window at a time, since another app's window in front stops yours from drawing.

### Results

2026-12-11, MacBook Air (Apple silicon), macOS 27.2.1, built-in display 2560x1664 at 2x, window 2560x1640 pixels, core `hc` 0.1.23, release builds, window drawing about 20 frames a second. Mean total footprint over each stage, two runs per build, alternating.

| Stage | Before (`79631ae`) | After (`claude-perf/quarter-memory`) |
|---|---|---|
| Launch | 123, 126 MB | 99, 99 MB |
| Scene | 209, 210 MB | 164, 173 MB |
| Scene with a browser pane | 279, 279 MB | 238, 247 MB |

Render to paint stayed at about 4.0 ms a draw in both builds.

Where the app's scene memory went (`footprint`, one run each):

| Category | Before | After | What changed |
|---|---|---|---|
| IOSurface | 49 MB | 33 MB | The window keeps two drawables instead of three. Each is 2560x1640x4 bytes, 16 MB. |
| Owned physical footprint, graphics | 19 MB | 1.5 MB | The texture paths are drawn into fits the largest group of paths in a frame (corner notches, wires), not the whole window, and is purgeable between frames. |
| Malloc Large | 28 to 31 MB | 24 MB | The unused hang monitor journal no longer touches its 4 MB ring. PDF pages two or more away from the visible ones wait deflated. |
| IOAccelerator, graphics | 13 to 15 MB | 11 MB | Pooled instance buffers are purgeable between frames. |

A start whose browser store is known to be empty no longer loads WebKit for the startup removal.

### What is left, and the floor

What the after build still holds in the scene (139 MB app):

- 33 MB of drawables. Two window sized buffers are the minimum `CAMetalLayer` allows.
- 51 MB of small allocations. About half is live data: syntect's compiled regular expressions for highlighting the Python file (about 15 MB, mostly the NFAs every match needs), GPUI's text and layout caches, terminal render rows (about 1 MB a terminal in ghostty's render state) and AppKit. The rest is allocator slack, free space inside partly used pages. `malloc_zone_pressure_relief` returns none of it, and mimalloc for Rust's allocations measured no better (79 MB of heap against 78 MB), so neither shipped.
- 24 MB of large allocations, mostly the PDF's visible page bitmaps at Retina resolution.
- 11 MB of GPU atlas: glyphs and the PDF pages shown.
- About 15 MB of system memory: dyld data, stacks, Core Animation and driver command storage.

Outside the app, 25 MB:

- The core and its holder, 11 to 13 MB. `hc` is a separate binary, not built from this repository.
- `com.apple.SafariPlatformSupport.Helper`, 10 to 13 MB. macOS starts it on the app's behalf at launch. Its cause was not found. Loading WebKit, an Edit menu, a Services menu and the startup store removal were each ruled out, and a bare Metal window started the same way has no helpers.
- An `hc` client, 2 MB.

The floor: a bare AppKit app that shows one double buffered Metal window of the same size and draws a cleared frame (no text, no panes) holds 49 MB, in three of three runs. Add the core and the floor for a GPU drawn window of this size is about 60 MB, before Canopy draws anything. A quarter of the before scene is 52 MB, so it is below that floor. The 33 MB of drawables follow from the window size alone: a smaller window lowers every number in the table.
