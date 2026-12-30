---
title: speed and memory use
description: How much memory canopy holds, how it was measured and what was not measured.
---

canopy held 80 to 88 MB with four shells, a streaming agent, a note, a file and a 30-page PDF open, counting the app, its helpers and [herdr-core](https://herdr.dev/core). Programs you run inside terminals are not counted.

## how much memory it holds

Measured on 2026-12-24 with release builds on a MacBook Air (M2, 16 GB), macOS 27.2.1, window 2560x1640, herdr-core 0.1.23. Each figure is physical footprint, the number Activity Monitor shows. It is the mean of the runs, with the lowest and highest. "Before" is the build ahead of the memory work.

| Stage | Before | After |
| --- | --- | --- |
| Launch, nothing open | 95 MB (94 to 96) | 54 MB (53 to 56) |
| The scene above | 150 MB (144 to 162) | 85 MB (80 to 88) |
| The scene plus a browser pane | 217 MB (208 to 238) | 151 MB (149 to 153) |
| Still window with four shells, note, file, PDF | 125 MB (124 to 126) | 64 MB (60 to 71) |
| After zooming in and out | 140 MB (136 to 145) | 75 MB (70 to 78) |
| Eight more terminals with full history | 366 MB (357 to 382) | 149 MB (143 to 159) |
| Everything closed again | 222 MB (176 to 245) | 105 MB (100 to 114) |

## what it does while idle

On a debug build measured on 2026-12-09, an idle window woke the Mac 6.8 times a second, down from 10.1 after two timers were removed.

## how it compares with editors

Memory with an empty window open, on the same Mac.

| App | Memory |
| --- | --- |
| canopy | 53 to 56 MB |
| VS Code 1.148 | 665 MB |
| Cursor 3.34 | 1,531 MB |

VS Code and Cursor were read on 2026-12-27 with a new profile, one run each, 35 seconds after launch. Each number adds up every process the app started. These are editors, and they do things canopy does not, so read this as the cost of keeping each one open.

## what keeps memory low

- The app is native Rust, drawn on the GPU.
- A pane is painted again only when something it shows changed.
- Terminals off screen let go of their drawing state, and history is compressed once output settles.
- A shown picture is held on the GPU only.
- A still window drops its second frame buffer.

## what was not measured

Linux, frame time, CPU use of a release build and other apps while they work.

## measuring it yourself

Build a release binary, keep the window visible and your Mac unlocked, then run this.

```sh
cargo build --release --locked
scripts/bench.py --set memory --seconds 10 --bin target/release/canopy
scripts/bench.py --set memory-long --seconds 10 --bin target/release/canopy
```

The script uses a temporary app home and core session, so it leaves your setup alone. The method is in [benchmarks.md](https://github.com/Krishnapthm/canopy/blob/main/docs/canopy/benchmarks.md).
