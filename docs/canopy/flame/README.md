# Where Canopy spends time and memory

This folder holds the measurements of one build, so later builds can be compared with it.

- **baseline**: commit `4eaf5773` (the redesign). Optimization work starts from these numbers.
- **before**: commit `f42b3bac` (main before the redesign).

## How to read a flame graph

Each box is a piece of work, and the boxes under it are what it is made of. A wider box costs more (time or memory), and left to right order means nothing. Open an `.svg` in a browser, click a box to zoom in, and hover for the number.

## The graphs

| File in `data/baseline/svg/` | Shows |
|---|---|
| `overview.svg` | Every layer side by side. Sections have equal width, so compare only inside one section. |
| `cpu-ten-shells-one-spinner.svg` | The app's CPU with ten shells, one busy. |
| `cpu-pan-zoom-ten-panes.svg` | The app's CPU while the canvas pans and zooms. |
| `cpu-spinners*.svg` | The app's CPU while agents work: spinners alone, then with a full-screen terminal app, streaming output or a changing title added. |
| `mem-memory-*.svg` | Megabytes by process and kind. |
| `mem-heap-memory-*.svg` | The app's heap by the code that asked for it. |
| `build-release.svg` | Compile time per crate in a release build from nothing. |
| `ci-ci-pull_request-*.svg` | A pull request CI run. |
| `ci-ci-push-*.svg` | A CI run on main (Linux and macOS). |
| `ci-release-push-*.svg` | A release run. |

`data/before/svg/cpu-ten-shells-one-spinner.svg` is the same scene in the older build. It is the only graph of that build.

Boxes under 0.25% of a graph are left out. The full stacks are in `data/<name>/folded.tgz`. Unpack them before a `diff`: `tar xzf data/baseline/folded.tgz -C data/baseline`.

The memory graphs are recorded with malloc logging on, which adds memory of its own. Read shares from them, and take totals from `numbers.md`.

## Before and after the redesign

Only scenes that are identical in both builds are here. Both ran on an Apple M2, 16 GB, macOS 27.2.1, a 4096x2304 display at 2x, a 1280x820 window, core hc 0.1.23, 3 runs of 10 seconds (pan: 4 before). "Above noise" means the two ranges do not overlap and the change is larger than the run to run spread.

"Instr" is instructions the processor ran. It is steadier than CPU percent.

| Scene and metric | Before | After | Change | Above noise |
|---|---|---|---|---|
| Launch, app dirty MB | 45.0 | 53.3 | +19% | yes |
| Ten idle shells, app dirty MB | 52.0 | 62.7 | +21% | yes |
| Ten shells, one spinner, app dirty MB | 78.0 | 88.7 | +14% | yes |
| **Ten shells, one spinner, Minstr per frame** | 13.37 | 18.45 | **+38%** | yes |
| Ten shells, one spinner, Minstr per second | 153.8 | 213.5 | +39% | yes |
| Ten shells, one spinner, frames per second | 11.5 | 11.6 | +1% | no |
| Pan and zoom, Minstr per frame | 26.15 | 23.30 | -11% | yes |
| Pan and zoom, frames per second | 90.2 | 90.4 | 0% | no |
| Pan and zoom, app dirty MB | 97.0 | 105.0 | +8% | yes |
| Home with an agent working, Minstr per second | 126.7 | 7.1 | -94% | yes |
| Home with an agent working, frames per second | 10.1 | 0.2 | -98% | yes |
| Home with an agent working, app dirty MB | 85.3 | 67.7 | -21% | yes |
| Many idle spaces, app Minstr per second | 28.5 | 53.8 | +89% | no (this scene is noisy) |

The full table is `data/baseline/against-before.md`.

Home now draws nothing while an agent works. That saves a lot. Check that nothing on Home was meant to keep moving.

## Bottlenecks, ranked

Gains are estimates, not measurements. "Cause not found" means there is no CPU graph yet.

| # | What costs | Evidence | Likely fix | Estimated gain |
|---|---|---|---|---|
| 1 | Drawing a frame got dearer in the redesign. | One spinner among ten shells: 13.4 to 18.5 Minstr per frame, spread about 1%. The CPU graphs show 398 ms more per 10 s: 189 ms is layout, 76 ms painting, the rest is spread out. The panes themselves account for about 40 ms of it. Strip, tabs, panels and buttons are built and laid out again on every frame. | Keep the parts around the canvas as cached views, so a busy pane redraws alone. | Up to 27% of app work while terminals change. |
| 2 | Redraws while agents work. | Spinners plus streaming: 651 Minstr/s, 30% of a core. Add one animating title: 805 Minstr/s (+154). | Draw title changes on the same frame as other changes. Redraw only what changed. | 10 to 20% in busy scenes. |
| 3 | Panning and zooming. | 2107 Minstr/s, 44% of a core, 90 frames per second. In the CPU graph, 14% is memory copies, the largest single function. | Find what is copied on each frame first. | 10 to 25% while panning. |
| 4 | Full terminal histories. | Eight histories of 30,000 lines: total 145 MB against 65 MB still. The core goes from 12 to 78 MB. | Compress history in the core, as the app already does. | 30 to 40 MB. |
| 5 | Memory stays after closing. | After closing terminals and panes: total 111 MB against 65 MB before opening. Core 46 MB against 12 MB. This scene is noisy (spread 20 to 40%). | Give freed pages back in the core and the app. | 20 to 30 MB. |
| 6 | The redesign's higher memory floor. | +8 MB at launch, +11 MB with ten shells. | Cause not found. Compare `vmmap -summary` of both builds. | 8 to 11 MB. |
| 7 | Release build from nothing: 10 min 25 s. | Compile time (summed across 5 jobs, 2278 s): `gpui-base` 169 s, `canopy` 157 s, `gpui-pre` 144 s, the Ghostty build script 137 s, `cranelift-codegen` 105 s, `quickjs-jit-runtime` 79 s. | Check whether mods need the JIT compiler. Without it the last two could go. | About 3 min of compile time, less in wall time. |
| 8 | macOS test job on main: 668 s. | "Build tests" is 544 s of it. One run, and the cache state is not known. | Check the cache is restored on macOS. | Several minutes per push to main. |
| 9 | Release run: the longest job is 1119 s. | Linux arm64: setting up Zig took 443 s. One run. | Cache Zig, or fetch it from a faster mirror. | About 7 min off that job. |
| 10 | Pull request CI: 277 s. | Build tests 84 s, restore cache 50 s, tests 47 s (one test binary is 45 s of it), CEF prototype check 45 s. | Run the CEF check only when its files change (check why it ran). Time single tests. | Up to 45 s. |

A browser pane also adds about 40 MB (130 MB against 90 MB). Most of it is Apple's WebKit processes.

## Measure a later build

Needs: an unlocked Mac, `hc` on PATH, Xcode command line tools, the same display as the baseline, and nobody touching the Mac for about 25 minutes. The script opens its own app on a temporary home and core. It never touches your own.

```sh
CARGO_PROFILE_RELEASE_DEBUG=line-tables-only cargo build --release --locked
python3 flame.py all <path/to/canopy> mybuild --commit $(git rev-parse --short=8 HEAD) && python3 flame.py diff baseline mybuild
```

The diff prints a table and writes red and blue graphs (red grew, blue shrank) to `data/mybuild/svg/`.

Build and CI graphs:

```sh
python3 flame.py build-times target/cargo-timings/cargo-timing.html mybuild   # after cargo build --timings
python3 flame.py ci mybuild <run id>...
python3 flame.py overview mybuild
```

## The scenes

`harness/bench.py` is a fixed copy of `scripts/bench.py`, so a change in the repo does not move the measure. It differs in these ways:

- It goes into the space before measuring, because a new space now stays behind Home.
- `memory-scene-home` is the old scene at Home. `memory-scene` is the same scene seen on the canvas.
- The browser opens as a tab in front of the canvas, so `memory-browser` draws 0 frames by design.
- A run is thrown away if the window is covered or off screen.

## What was not measured

- CPU with an agent, a note, a file and a PDF (`memory-scene`): the window was covered on each try. `cpu-spinners+stream.svg` is the closest.
- The older build beyond the one CPU graph, so why the app holds 8 to 11 MB more is not known.
- The pan and zoom CPU graph caught the camera moving only part of the time (23 frames per second against 90). Read shares from it, and take totals from `numbers.md`.
- A red and blue comparison of the two builds: their function names differ, so it would show nearly everything as new.
- Single test durations. CI logs only give one time per test binary.
- GPU time, input latency, a real trackpad, Linux and Windows app performance.
- Memory-long, spinner and browser scenes before and after: the old runs had them at Home, so they are not the same scene. Their after numbers are in `data/baseline/numbers.md`.
- `flame.py all` was not run end to end. Its steps were run one by one.

