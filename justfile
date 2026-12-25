# Modified for Canopy.
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

default:
    @just --list

check: test

notices:
    bun scripts/notices.ts

# Before a release: tests, docs, the next version's notes, then what
# changed since the last release, to review by hand.
[unix]
pre-release: test docs-check
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
    last=$(git describe --tags --abbrev=0 --match 'v*')
    grep -q "^## \[$version\]" CHANGELOG.md ||
      echo "note: CHANGELOG.md has no [$version] entry yet: write the release notes before tagging."
    echo; echo "Since $last:"; git log --oneline "$last"..HEAD
    echo
    if git diff --quiet "$last"..HEAD -- src/skill; then
      echo "review: the agent manual (canopy --skill, src/skill/) is unchanged since $last. Does it still match the changes above?"
    else
      echo "review: the agent manual (canopy --skill) changed since $last. Read it once more."
    fi
    echo "review: the mod guide (defaults/AGENTS.md), README.md and docs/ describe the changes above."

build:
    cargo build --locked

# Low priority (nice), so the machine stays usable. Pass a filter to run fewer: just test chat::
test *filter: mod-test
    {{ if os_family() == "unix" { "nice -n 10 " } else { "" } }}cargo test --locked {{ filter }}

mod-test:
    bun test scripts/files.test.ts scripts/machine-add.test.ts scripts/picker.test.ts scripts/palette.test.ts scripts/shortcuts.test.ts scripts/worktree.test.ts scripts/toolbar.test.ts scripts/workspace-status.test.ts scripts/menu.test.ts scripts/toast.test.ts scripts/quick-commands.test.ts scripts/memory.test.ts scripts/orchestrator-eval.test.ts scripts/trace-view.test.ts scripts/note.test.ts scripts/icons.test.ts

docs-generate: build
    bun scripts/docs.ts generate

docs-check: build
    bun test scripts/docs.test.ts
    bun scripts/docs.ts check

[linux]
install:
    bash scripts/install-linux

[macos]
install:
    bash scripts/install-macos

[windows]
install:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/install-windows.ps1
