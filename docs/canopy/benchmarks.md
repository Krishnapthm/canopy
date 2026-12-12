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

## Release memory comparison, December 12, 2026

The target is 25% of the original summed physical footprint for the same scene. All sizes below are MiB (1,048,576 bytes). Use the same display, home setup, release profile and sampling window for both binaries.

### Desktop

On an Apple silicon MacBook Air running macOS 27.2.1 with hc 0.1.23, main at `79631ae` measured **129.00 MiB** with one shell (129.00 to 129.35 across six samples). The target for that scene is 32.25 MiB. The first sample included 80.6 MiB for Canopy, 10.7 for the core and holder, 2.0 for the core client, 20.5 for the Metal compiler service, 12.9 for Safari platform support and 2.7 for the store update service. Inside Canopy, `footprint` attributed 32.7 MiB to IOSurface and 26.6 MiB to small heap allocations. These are observations from one launch. The compiler service can exit and graphics allocations vary between frames.

The pinned PDF capture on main was blank, so that run stopped before the document and browser measurements. For the ordinary canvas comparison, use the [benchmark from PR 144](https://github.com/Krishnapthm/canopy/blob/08006cc1e846c27e84c50002da122b9ffdd948a9/scripts/bench_memory.py) in a desktop Terminal with the window visible. Run each binary twice, reversing the order for the second pair.

```sh
git show 08006cc1e846c27e84c50002da122b9ffdd948a9:scripts/bench_memory.py > /tmp/canopy-memory.py
PYTHONPATH=scripts python3 /tmp/canopy-memory.py /path/to/release/canopy --browser --diagnostics --settle 10 --samples 6
```

The script uses a fresh app bundle, home, core socket and session for each launch. It requests a 1280 by 820 point window. Each second it sums `proc_pid_rusage` physical footprint for the app, its descendants, the rest of its macOS resource coalition, the core and its holders, counting each PID once. The shell programs themselves are listed separately and excluded. Each scene reports the median of six totals after ten seconds to settle.

### PDF component

A separate optimized Rust driver retained pages 0 through 3 of the benchmark's 30-page fixture at 2x (1224 by 1584 pixels each). It measured its own process half a second after rendering. There were no helper processes. Three fresh processes per version gave these results.

| Cached representation | Median MiB | Range MiB |
|---|---:|---:|
| Main, full pages | 39.83 | 39.83 to 39.94 |
| In-place conversion, full pages | 32.39 | 32.38 to 32.47 |
| In-place conversion, viewer strips | 11.05 | 11.03 to 11.05 |

The fixture has a single line per page. Restoring the omitted white rows gave the same byte sum on every page. The strip test also compares reconstructed bytes for blank pages, faint marks and marks at page edges. Dense pages save less because the viewer keeps the full bitmap when trimming would save less than one eighth. This experiment excludes the window, GPU, core and browser and cannot establish a desktop memory floor.

### Five-pane canvas replay

The unchanged `window::canvas_view::tile_tests::panes_repaint_only_when_changed` test runs an offline GPUI window with five terminal panes, writes to one terminal, changes selection, then pans and zooms. Each release test binary ran seven times in each of two batches, in main, branch, branch, main order after compilation finished. Each invocation had a fresh temporary home and ran the test directly with `HERDR_TEST_WINDOW` set to its full name. All 28 invocations passed.

Sample the test process and its descendants using `proc_pid_rusage` with a 1 ms sleep between samples. Compare the largest observed sum in each run. Main had a median of **22.29 MiB** (22.20 to 22.42). The branch measured **18.41 MiB** (18.27 to 18.58), down **17.4%**. The 5.57 MiB target was missed. Short-lived processes can fall between samples. This test uses an offline core and test renderer, so it cannot measure desktop graphics, the actual core or WebKit.

The desktop comparison is incomplete. Launch Services rejected the new build in the sandbox with error -10827, and direct launch of the baseline aborted during AppKit registration. The one-shell desktop number above came from a regular Terminal. No minimum for a working desktop session has been established.
