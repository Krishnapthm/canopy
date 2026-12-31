# Modified for Canopy.
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# One build folder for every worktree, and the Zig that ghostty needs, unless you set your own.
export CARGO_TARGET_DIR := env("CARGO_TARGET_DIR", if os_family() == "unix" { `d=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && dirname "$d" || pwd` / "target" } else { justfile_directory() / "target" })
export PATH := if os() == "macos" { `brew --prefix zig@0.16 2>/dev/null || true` / "bin:" + env("PATH") } else { env("PATH") }
app := CARGO_TARGET_DIR / "debug" / if os_family() == "windows" { "canopy.exe" } else { "canopy" }

default:
    @just --list

check: test

# The repository's rules (scripts/rules.ts), without a build.
lint:
    bun scripts/rules.ts

# A new worktree has no ghostty source. The file protocol is for a submodule URL set to a local clone.
[private, unix]
prepare:
    @[ -e vendor/ghostty/build.zig ] || git -c protocol.file.allow=always submodule update --init --depth 1

[private, windows]
prepare:
    @if (-not (Test-Path vendor/ghostty/build.zig)) { git submodule update --init --depth 1 }

notices:
    bun scripts/notices.ts

# Before a release: tests, docs, the next version's changelog entry, then what
# changed since the last release, to review by hand.
[unix]
pre-release: test docs-check
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
    last=$(git describe --tags --abbrev=0 --match 'v*')
    bun scripts/changelog.ts "$version" >/dev/null
    echo; echo "Since $last:"; git log --oneline "$last"..HEAD
    echo
    if git diff --quiet "$last"..HEAD -- src/skill; then
      echo "review: the agent manual (canopy --skill, src/skill/) is unchanged since $last. Does it still match the changes above?"
    else
      echo "review: the agent manual (canopy --skill) changed since $last. Read it once more."
    fi
    echo "review: the mod guide (defaults/AGENTS.md), README.md and docs/ describe the changes above."

build: prepare
    cargo build --locked

# Low priority (nice), so the machine stays usable. Pass a filter to run fewer: just test chat::
test *filter: lint mod-test prepare
    {{ if os_family() == "unix" { "nice -n 10 " } else { "" } }}cargo test --locked {{ filter }}

mod-test:
    bun test scripts/

# The isolated development window. Close it yourself.
[unix]
dev: build
    CANOPY_BIN="{{ app }}" scripts/dev

docs-generate: build
    CANOPY_WRITE_DOCS=1 cargo test --locked reference_page
    bun scripts/docs.ts generate "{{ app }}"

docs-check: build
    bun scripts/docs.ts check "{{ app }}"

[linux]
install:
    bash scripts/install-linux

[macos]
install:
    bash scripts/install-macos

[windows]
install:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/install-windows.ps1
