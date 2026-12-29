---
title: building from source
description: Build canopy on macOS and run it without touching your setup.
---

Build canopy yourself to try a change or the newest code. You need:

- [Rust](https://rustup.rs) 1.95 or newer
- Zig 0.16
- [herdr-core](https://github.com/herdrdev/herdr-core)
- Xcode 26 command line tools or later (`xcode-select --install`)

[just](https://github.com/casey/just) and [Bun](https://bun.sh) are only needed for the full test suite.

## build

```sh
brew install zig@0.16
export PATH="$(brew --prefix zig@0.16)/bin:$PATH"
git clone https://github.com/Krishnapthm/canopy.git
cd canopy
cargo build --locked
scripts/dev
```

`scripts/dev` opens a development window with its own home and core. Close the window, then run `scripts/dev-stop`.

> **Careful:** don't run a bare debug binary. It can touch your everyday setup.

## test

| Command | What it does |
| --- | --- |
| `cargo test --locked` | Runs the Rust tests. |
| `just test` | Runs the Rust and Bun tests. |
| `just docs-check` | Checks generated commands and CLI examples. |

Read [CONTRIBUTING.md](https://github.com/Krishnapthm/canopy/blob/main/CONTRIBUTING.md) before a pull request.
