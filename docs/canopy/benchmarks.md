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

## Other apps, empty window

2026-12-27, the same MacBook Air (M2, 16 GB, macOS 27.2.1). VS Code 1.148.0: 665 MB in 9 processes. Cursor 3.34.23: 1,531 MB in 10 processes. One run each, both at the same time, four readings a second apart after 35 seconds, steady to 3 MB.

Each app's binary was started with an empty `HOME`, `--user-data-dir`, `--extensions-dir`, `--disable-telemetry`, `--disable-updates` and `--use-mock-keychain`. The number is the sum of `phys_footprint` from `footprint <pid>` over the process and all its descendants. An earlier run that kept the real `HOME` read 1,055 and 2,085 to 2,099 MB: Cursor also started the user's MCP servers there. It was discarded.

## Ten panes, one spinner

Run `scripts/bench.py --bin <isolated-build> --set panes --seconds 20` with the window visible. It opens ten shells on the canvas, enters the space and fits them, measures them idle, then adds one more that is a free spinner (one character redrawn in place, no agent state) and measures again. Compare the `ten-shells-one-spinner` row before and after a change to how panes draw. A pane replays its last frame while nothing it shows changed, so only the pane with the spinner should paint: `bench::PANE_PAINTS` counts the panes whose children were painted, and the `panes_repaint_only_when_changed` test asserts it (an idle canvas paints 0 panes, one terminal's output paints 1, a selection change or a camera move paints all 5).

CPU for this scenario is not measured yet: the runs so far drew no frames. Take it with the command above in a session where the window draws, on the base commit and on the change; the issue's profile was 95% CPU for ten terminals with one spinner, 31% of it in `ScaledPane::paint`.

## Agent calls

How long an agent waits for Canopy. Use a release build, and run the build before the change and the build after on the same Mac:

```sh
scripts/bench.py --bin <isolated-build> --set run
```

It opens one, then 6, then 12 idle shells and prints p50 and p95 in milliseconds (also in `results.json`). The `canopy run` rows are skipped when the binary has no `canopy run`. The 25-step run repeats one rename.

| Call | p50 ms | p95 ms |
|---|---|---|
| Raw socket `status` | not measured yet | not measured yet |
| One `canopy status` process | not measured yet | not measured yet |
| 25 `canopy status` processes in a row | not measured yet | not measured yet |
| `canopy pane list`, 1 terminal | not measured yet | not measured yet |
| `canopy pane list --lines 0`, 1 terminal | not measured yet | not measured yet |
| `canopy pane list`, 6 terminals | not measured yet | not measured yet |
| `canopy pane list --lines 0`, 6 terminals | not measured yet | not measured yet |
| `canopy pane list`, 12 terminals | not measured yet | not measured yet |
| `canopy pane list --lines 0`, 12 terminals | not measured yet | not measured yet |
| Empty `canopy run` | not measured yet | not measured yet |
| 25-step `canopy run` | not measured yet | not measured yet |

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

Each stage reports physical footprint (the number Activity Monitor shows) for the app, its helpers, and the core with its holders. It also reports the app's **dirty** memory from `vmmap`: the pages it really keeps in memory or swap. That is the stricter number. The footprint can read up to 16 MB lower, because pages the allocator marked reusable and then used again stay out of it. The headline is the mean of their total, sampled once a second, because memory moves with every frame. A single reading taken while a frame is in flight can be 15 MB off.

`--set memory-long` is a day of use in short, for what builds up:

- `memory-still`: four shells, the note, the file and the PDF, with nothing moving.
- `memory-zoomed`: after zooming in and out six times.
- `memory-history`: eight more terminals that each printed 30,000 lines, so their histories are full.
- `memory-closed`: after closing the terminals and the panes.

How it counts:

- **Helpers** are the processes macOS holds the app responsible for: its children and the WebKit services a browser pane starts. The bench starts the app the way the Dock does, responsible for itself (`posix_spawn` with responsibility disclaimed), then activates it so its window draws. Started from a terminal instead, those services would count against the terminal.
- **Programs in terminals** are not counted. They belong to the core's holders, and they are your work, not Canopy.
- **The app's environment** is the one its bundle gives it (`LSEnvironment` in `scripts/package`), which a bare binary lacks. Pass `--bare` for a build from before it.
- **The home** starts with `browser-store-clean`, as after a clean quit. A first ever start still clears the browser store once, which loads WebKit.

Run each build twice and use the second run, or run a short warm-up first (`--seconds 2`). The first run of a new binary compiles Metal shaders and starts `MTLCompilerService`, a helper that later runs skip. Discard any run whose scene draws fewer than 5 frames a second: a covered window or a locked Mac draws nothing, and an undrawn window holds less memory. Run one benchmark window at a time, since another app's window in front stops yours from drawing.

### Results

2026-12-24, MacBook Air (M2, 16 GB), macOS 27.2.1, built-in display, window 2560x1640 pixels, core `hc` 0.1.23, release builds. Total of app, helpers and core in MB, with the lowest and highest: the mean of four runs before and three after, `--seconds 10`. Runs that drew no frames, because the window was covered, were discarded.

| Stage | Before (`eb73b3eb`) | After (`perf/memory-footprint`) | App alone, dirty |
|---|---|---|---|
| Launch | 95 (94 to 96) | 54 (53 to 56) | 72 to 46 |
| Scene, an agent streaming | 150 (144 to 162) | 85 (80 to 88) | 127 to 82 |
| Scene with a browser pane | 217 (208 to 238) | 151 (149 to 153) | 147 to 102 |
| Still window | 125 (124 to 126) | 64 (60 to 71) | 100 to 58 |
| After zooming | 140 (136 to 145) | 75 (70 to 78) | 114 to 70 |
| Eight full histories | 366 (357 to 382) | 149 (143 to 159) | 276 to 76 |
| Everything closed again | 222 (176 to 245) | 105 (100 to 114) | 175 to 66 |

What each pane adds to the app (dirty MB without the window's own buffers, one run, a few seconds after opening):

| Pane | Before | After |
|---|---|---|
| Five idle shells | 7.6 | 0.7 |
| Five notes | 4.2 | 3.2 |
| A Python file | 9.0 | 1.2 |
| A 30 page PDF | 68 | 21 |

One run each, so read them to within a few MB; the new build with the bundle's malloc setting. Before, a PDF pane read anywhere from 42 to 169 MB, because the allocator held on to what rendering had freed.

A frame of the scene takes 12.8 million instructions before and after. The bundle's malloc setting makes it 13.2 million, 3% more (12 seconds each). Compare instructions, not milliseconds: the same frame took 1.3 or 6.6 ms depending on the core macOS ran it on.

To compare two builds yourself, use this branch's script for both. The build from before needs `--bare`:

```sh
scripts/bench.py --bin <old-build> --bare --set memory --seconds 10
scripts/bench.py --bin <new-build> --set memory --seconds 10
scripts/bench.py --bin <old-build> --bare --set memory-long --seconds 10
scripts/bench.py --bin <new-build> --set memory-long --seconds 10
```

### What changed

| Cause | Fix |
|---|---|
| Every canvas terminal was attached twice, through its cell and its tab's pane, with two copies of its screen and history. | One view for both. It moves along when the layout changes between canvas and tabs. A layout with an agent block beside the canvas still keeps two. |
| History stayed unpacked: 9.4 MB per copy when full. | Ghostty's own LZ4 pages, two seconds after output settles, a millisecond at a time. |
| Terminals off screen kept their drawing state, 1 to 2 MB each. | Let go, and read again when shown. |
| A still window kept its second buffer, 16 MB. | Dropped after a second without a frame. |
| Password autofill started `SafariPlatformSupport.Helper`, 10 to 12 MB, for the first text field focused. | Turned off by the switch macOS 26 and later read. |
| A shown picture or PDF page was held in memory and on the GPU. | On the GPU only. PDF pages out of sight wait deflated. One of up to 900 KB deflated (a page of text: 4 ms) unpacks while drawing. Larger ones, such as scans at up to 50 ms, unpack in the background one page ahead. |
| Decoded images nobody shows stayed, up to 128 MB. | Gone after a minute. |
| Syntax highlighting kept its compiled regular expressions, 11 MB or more. | Gone 5 seconds after opening a file, a minute after typing. |
| Each zoom level left its glyphs in the atlas, in CoreGraphics' cache and in two of GPUI's. | All trimmed together after a megabyte of new glyphs. |
| The system allocator kept freed memory. | The bundle asks for the space efficient mode. |

### What is left, and why

**The floor.** A bare AppKit app with one empty Metal window of 2940x1716 pixels holds 39 MB: 20 MB for the buffer on screen, 10 MB of AppKit's own heap, 9 MB of system libraries and driver memory. Canopy at launch is at 46 MB with a slightly smaller buffer (16 MB).

- **One window buffer, 16 MB; two while drawing.** `CAMetalLayer` accepts two or three, and the one on screen has to exist. It follows the window's size alone.
- **About 17 MB of heap at launch.** Some 80,000 small allocations with no owner above 0.4 MB, apart from GPUI's frame arenas: AppKit and CoreFoundation 6 MB, the mod runtime 2 MB, GPUI's scene, layout and text caches.
- **System libraries, 11 MB.** dyld data, stacks, Core Animation. The bare app has 7 MB of it.
- **A shown picture is its pixels.** A 2560x1640 image is 16.7 MB on the GPU, once. Less means a lower resolution than the pane may show at the next zoom.
- **WebKit, 37 MB for the first browser pane.** Its content, GPU and network processes are Apple's. Pages at rest stay loaded on purpose, so a video can keep playing.
- **The core, 11 MB, and about 7 MB per full history.** `hc` is a separate program. With eight full histories its server holds 38 MB of the same Ghostty pages, unpacked, and its holder 22 MB. It could pack them with the same call.

Tried and not kept:

- `malloc_zone_pressure_relief` returns 0 bytes here.
- Precompiled shaders would avoid `MTLCompilerService` (27 MB, only on the first start of a new build), but need Xcode's Metal toolchain at build time.

The first frame after a still second makes the second buffer again: 1.1 ms on the CPU instead of 0.15, and 4 ms until the GPU is done instead of 1.

## Canvas drawings

What a [drawing](../site/content/drawings.md) under the panes costs. One app, one agent streaming (a script of the bench, no real CLI), switched from drawing to drawing:

```sh
scripts/bench.py --bin <isolated-build> --set drawings --seconds 8
```

Keep your hands off: it brings its window in front before each stage. Discard a run that draws fewer than 5 frames a second.

2026-12-31, MacBook Air (M2, 16 GB), macOS 27.2.1, 2940x1912 at 2x, debug build of `96f8068c`. The app's dirty memory, mean of three runs that agree to 2 MB. A debug build: read the differences, not the totals.

| On the canvas | Dirty MB | Against none | Million instructions a frame |
|---|---|---|---|
| None (dots) | 82 | | 32 to 41 |
| Cutting mat (two grids) | 79 | -3 | 32 to 37 |
| One curve across the window | 96 | +14 | 34 to 36 |
| A 4K picture | 104 | +22 | 33 |
| None again | 86 | +4 | 32 to 35 |

Lines, boxes and circles need no texture. A curve needs the full window texture that wires use too, and a picture is held once on the graphics card at screen size. The 4 MB that stay after both are not traced.
