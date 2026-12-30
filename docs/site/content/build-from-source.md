---
title: building from source
description: Build canopy on macOS and run it without touching your setup.
---

Building canopy yourself lets you try a change or the newest code. The development window it opens has its own home and herdr-core, so your installed canopy is left alone. You need the following.

- [Rust](https://rustup.rs) 1.95 or newer
- Zig 0.16
- [herdr-core](https://github.com/herdrdev/herdr-core)
- Xcode 26 command line tools or later (`xcode-select --install`)

[just](https://github.com/casey/just) and [Bun](https://bun.sh) are only needed for the `just` commands and the docs checks.

## building and opening the dev window

```sh
brew install zig@0.16
export PATH="$(brew --prefix zig@0.16)/bin:$PATH"
git clone https://github.com/Krishnapthm/canopy.git
cd canopy
cargo build --locked
scripts/dev
```

`--locked` builds the dependency versions pinned in `Cargo.lock`. `scripts/dev` opens the window on a scratch home under `$TMPDIR/canopy-dev`. Close the window, then run `scripts/dev-stop` to stop its core. If you only close the window, the next `scripts/dev` reconnects to the same terminals.

If `TMPDIR` makes the socket path too long, run it with `TMPDIR=/tmp`.

> **Careful:** don't run a bare debug binary. It can touch your everyday setup.

## running the tests

| Command | What it does |
| --- | --- |
| `cargo test --locked` | Runs the Rust tests. |
| `just test` | Runs the Rust and Bun tests. |
| `just docs-check` | Checks generated commands and CLI examples. |

Read [CONTRIBUTING.md](https://github.com/Krishnapthm/canopy/blob/main/CONTRIBUTING.md) before a pull request.
