# Benchmarks

Use a fixed scene to compare memory and idle work across builds. Memory depends on the display, window size, terminal history and document, so keep those the same for both runs. Record the machine, OS, display scale, app and core versions, build and whether the window is visible.

## Fixed scene

In an isolated development window, open four idle shell terminal panes, one file pane and one PDF pane. Use the same file, PDF, window size and layout each time. Record the app and core separately at launch, after one minute idle, and after zooming, panning and resizing. Use `HERDR_APP_HOME=<dev-home> <isolated-build> status` for app memory, with the home from the isolated launcher. On macOS, for the app process you started, use `footprint <pid>` and `vmmap -summary <pid>`. Count IOSurfaces and compare the count with the panes. Open and close ten panes, then measure again to check that memory returns.

For allocation attribution, launch the isolated app with `MallocStackLogging=1` and run `malloc_history <pid> -all_by_size` against that app process. Record the setup and tool output with the results. Never inspect another person's app or core process.

Measure marginal memory per terminal on the same build and scene by comparing one idle shell with four idle shells, then divide the change by three. Record idle CPU as a percentage of one core and wakeups per second over the same interval. State whether the core number includes a holder process.

## Results

| Date | Machine | Versions | App footprint | Core footprint | Marginal per terminal | Idle CPU | Wakeups/s |
|---|---|---|---|---|---|---|---|
| Pending | Pending | Before: pending | Pending | Pending | Pending | Pending | Pending |
| Pending | Pending | After: pending | Pending | Pending | Pending | Pending | Pending |

The issue reported approximately 405 MB of app footprint, but its scene was not established as the fixed scene above. It is not a comparable before measurement.

## Scripted scenarios

Run `scripts/bench.py --bin <isolated-build> --seconds 20` with the window visible. It creates a temporary app home and core session, uses fixture programs, prints the artifact directory, and reports app footprint, core plus holder footprint, CPU and macOS wakeups for each scenario. These scripted scenes differ from the fixed six-pane scene, so report their numbers separately. See `scripts/bench.py --help` for options.

The Ghostty comparison is `scripts/bench_compare.py ghostty --root <artifact-directory>`. The Herdr comparison remains disabled until session ownership and config isolation can be verified against the installed CLI. Do not use the daily Herdr session for a benchmark.

## Ten panes, one spinner

Run `scripts/bench.py --bin <isolated-build> --set panes --seconds 20` with the window visible. It opens ten shells on the canvas, measures them idle, then replaces the tenth with a free spinner (one character redrawn in place, no agent state) and measures again. Compare the `ten-shells-one-spinner` row before and after a change to how panes draw. A pane replays its last frame while nothing it shows changed, so only the pane with the spinner should paint: `bench::PANE_PAINTS` counts the panes whose children were painted, and the `panes_repaint_only_when_changed` test asserts it (an idle canvas paints 0 panes, one terminal's output paints 1, a selection change or a camera move paints all 5).

| Date | Build | App CPU, ten idle shells | App CPU, ten shells and one spinner |
|---|---|---|---|
| 2026-12-09 | Before (debug, `origin/integration/lean-round`) | Not measured | Not measured |
| 2026-12-09 | After (debug, this change) | Not measured | Not measured |

Both builds drew no frames in the run (`draws/s window 0.0` throughout), so the CPU the script printed (0.5 to 0.9%) is an unrendered window and says nothing about painting. The window never reported visibility on this Mac session, so the numbers must be taken again in a session where the window draws. The issue's profile, which these rows should reproduce, was 95% CPU for ten terminals with one spinner, 31% of it in `ScaledPane::paint`.
