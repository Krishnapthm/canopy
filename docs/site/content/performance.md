---
title: performance
description: How fast Canopy is, how we measured it, and what we didn't.
---

About 4 ms from render to paint per draw, on a busy canvas. A 120 Hz frame is 8.3 ms.

## numbers

Release builds on a MacBook Air (Apple silicon), macOS 27.2.1, window 2560x1640. The busy scene is 4 shells, a streaming agent, a note, a file and a 30-page PDF.

| What | Result |
| --- | --- |
| Render to paint, busy scene | About 4 ms per draw, before GPU presentation |
| Memory at launch | 53 to 56 MB |
| Memory, busy scene | 80 to 88 MB |
| Memory with a browser pane added | 149 to 153 MB |
| Memory, eight more terminals with full history | 143 to 159 MB |
| Idle CPU, orchestrator in (debug build) | 0.1% |

<!-- gap: idle CPU is measured on a debug build only; no release-build figure -->

Memory counts the app, its helpers and herdr-core together. It is 30 to 59% lower than the build before it. Adding the orchestrator left idle CPU unchanged.

## why

- The app is native Rust, drawn on the GPU.
- Nothing polls while you are idle.
- Only panes that changed repaint.
- What you aren't looking at gives its memory back: terminal history is compressed, and pictures stay on the GPU only.
- Terminals run in a separate core, so the window only has to draw them.

## not measured

Linux, frame pacing at 120 Hz, and other apps. These numbers say nothing about how Canopy compares with anything else. Programs you run inside terminals are not counted in memory.

## run it

Build a release binary, keep the window visible and your Mac unlocked, then run:

```sh
cargo build --release --locked
scripts/bench.py --set memory --seconds 20 --bin target/release/canopy
```

The script uses a temporary app home and core session, so it leaves your setup alone. The method is in [benchmarks.md](https://github.com/Krishnapthm/canopy/blob/main/docs/canopy/benchmarks.md).
