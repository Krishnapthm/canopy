# Benchmarks

Use a fixed scene to compare memory and idle work across builds. Memory depends on the display, window size, terminal history and document, so keep those the same for both runs. Record the machine, OS, display scale, app and core versions, build and whether the window is visible.

## Fixed scene

In an isolated development window, open four idle shell terminal panes, one file pane and one PDF pane. Use the same file, PDF, window size and layout each time. Record the app and core separately at launch, after one minute idle, and after zooming, panning and resizing. Use `HERDR_APP_HOME=<dev-home> <isolated-build> status` for app memory, with the home from the isolated launcher. On macOS, for the app process you started, use `footprint <pid>` and `vmmap -summary <pid>`. Count IOSurfaces and compare the count with the panes. Open and close ten panes, then measure again to check that memory returns.

For allocation attribution, launch the isolated app with `MallocStackLogging=1` and run `malloc_history <pid> -all_by_size` against that app process. Record the setup and tool output with the results. Never inspect another person's app or core process.

Measure marginal memory per terminal on the same build and scene by comparing one idle shell with four idle shells, then divide the change by three. Record idle CPU as a percentage of one core and wakeups per second over the same interval. State whether the core number includes a holder process.

## macOS release memory

Run the same benchmark with each release binary in a desktop session. Keep the
window visible. The script creates a temporary app bundle with its own app home
and core session. It stops both processes when the run ends.

```sh
scripts/bench_memory.py /path/to/canopy --browser --diagnostics
```

It opens one shell, then four shells with a Markdown file and a 30-page PDF.
With `--browser`, it also loads a local HTML page. Each scene settles for 60
seconds, then gets ten samples at one-second intervals. `--pinned-pdf` pins the
PDF and saves a pane screenshot before sampling so you can verify it was drawn.

The total adds macOS physical footprint from `proc_pid_rusage` for the window,
its children, the core, the holder and all processes in the temporary app's
resource coalition. This includes WebKit helpers parented by launchd. The report
records the shell workload processes separately. Multiply MiB by 1,048,576 for
bytes. `--diagnostics` saves allocator and graphics region breakdowns for the
app process after sampling.

### December 2026 release comparison

Both binaries were built with `cargo build --release --locked`. The baseline
was built and measured from `79631ae` before changing the source. The release
comparison sampled that same baseline binary and the revised binary with
`--browser --pinned-pdf --settle 20 --samples 6 --diagnostics`. The MacBook Air
ran macOS 27.2.1 (26B131) and `hc` 0.1.23. The visible window was 1280 by 820
points at 2×. Each PDF run verified that its pinned pane rendered the fixture
before taking memory samples.

The first comparison ran baseline then revised. The repeat reversed the order.
Each number is the median of six samples in MiB.

| Scene | Baseline | Revised | Baseline repeat | Revised repeat |
|---|---:|---:|---:|---:|
| One shell | 150.37 | 159.32 | 148.68 | 140.11 |
| Four shells, Markdown and visible PDF | 189.35 | 143.61 | 154.79 | 179.61 |
| Four shells, Markdown, visible PDF and local browser | 272.99 | 281.48 | 271.01 | 263.27 |

The average of the two PDF medians fell from 172.07 to 161.61 MiB. The first
browser baseline set a quarter-memory target of 68.25 MiB. The browser total
varied between launches and averaged 272.00 MiB before and 272.37 MiB after.
Including shell programs, those browser medians were 287.39 and 285.21 MiB
before, and 295.70 and 277.62 MiB after. The app process's own lifetime peak by
the end of the browser scene fell from 198.67–199.75 MiB to 181.41–182.06 MiB.
Per-process peaks can occur at different times, so the comparison table uses
the sum of simultaneous footprint readings.

At the lowest revised browser median, the app used 152.83 MiB. Its largest
reported regions were 49.03 MiB of IOSurfaces, 35.50 MiB of small malloc
allocations, 29.28 MiB of untagged mappings and 21.25 MiB of other graphics
allocations. The Metal compiler helper used 37.69 MiB. WebKit's content, GPU and
network processes used 40.72 MiB combined. The PDF scene's IOSurfaces varied
between 16.34 and 49.03 MiB across launches. These measurements do not establish a
minimum.

A separate build allowing two Metal drawables reached 245.70 MiB in the
browser scene and captured the PDF after 50 canvas zoom commands. Later runs
with exclusive use of the benchmark window produced blank captures on both
that build and the baseline. The proposed build keeps the three-drawable
configuration that completed both matched comparisons.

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
