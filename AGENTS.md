# Canopy

A native Rust/GPUI control room for agents and terminals. `just lint` holds the rules a machine can
check, and each finding says what to do instead. This file is the rest: what only judgment can hold.
Read `AGENTS.local.md` too when present.

## Commands

Use `just`, not plain `cargo`: it prepares a fresh checkout (Zig, the submodule), shares one build folder
between worktrees and runs at low priority.

| Command | Use |
|---|---|
| `just lint` | the rules, in about a second |
| `just test chat::` | lint, script tests and the Rust tests that match; without a filter, all of them, once when done |
| `just docs-generate` | rewrite the command page and settings tables from the code, then check every example |
| `just dev` | build and open the isolated window, for changes someone can see |

## Where things are declared

Each fact has one typed home. Change it there; help, docs and checks follow.

| To add | Declare it in |
|---|---|
| a command | `COMMANDS` in `src/commands.rs`, with who may run it and its effect; clicks, keys and agents all run it |
| a setting | `person_settings!` in `src/settings.rs`, with its help; validate it in `person_from`. A new section also names its page in `SETTINGS_PAGES` (`src/config.rs`) |
| a pane kind, or anything about zoom, size or docking | `Traits` in `src/canophy/`; read `docs/canopy/canophy.md` first |
| an agent CLI | `defaults/programs.json`; code only for what data cannot say |
| a mod API | `src/mods.rs` and `defaults/canopy.d.ts` |
| a default key | `defaults/keys.json` and `keys.macos.json`; keep the last released copy in `src/keys/shipped/` |
| what agents are taught | `src/skill/` for using Canopy, `defaults/AGENTS.md` for changing it |

`src/window/` draws; everything else runs without a window. New logic goes outside it, as a function
from data to data with a test.

## Ask first

- Before building a feature, ask the maintainer which variants they want: the setting, its values, the
  default you recommend and why. Every behavior, look or limit a change adds gets a setting. Do not
  report done before the settings are agreed.
- Before growing the core, check: does the app itself act on it, can only the app see it, can mods not
  do it correctly? Three times no makes it a mod.
- Before a dependency: say what it replaces, its size and its license (MIT, Apache-2.0, BSD, ISC).
- Before a paid agent session, a push to `main`, a release or `just install`.

## Never

- Touch the user's running app, core, config or data, or a process you did not start. Never run a bare
  app binary: use `just dev` or `scripts/sandbox` (Linux), which bring their own home and core. The dev
  window is the maintainer's to close; ask before `scripts/dev-stop`.
- Edit real harness config, write someone's `AGENTS.md` or `CLAUDE.md`, or read or forward a CLI's
  credentials. Agents are reached through CLI flags, files and hooks, never vendor APIs.
- Add telemetry or a network request. The three that exist are in
  `docs/site/content/security-and-privacy.md`. Keys live in the system keychain only.
- Break released data or APIs unless the task says so.

## Judgment

Correct agent control first (a message, approval or stop does exactly what it says), then smoothness,
then the smallest design that works.

- Idle costs nothing: no polling, and a timer only while work is pending.
- Agent output, page text and hook payloads are untrusted: parse them once at the boundary, render them
  as text.
- Make illegal states unrepresentable, in the code you touch: one enum over two booleans, a newtype for
  an id that crosses files. Behavior that repeats is declared once.
- A toast is for an error the user can see or caused, something that needs them out of sight, or a
  result that landed elsewhere. One per event, with a jump when it refers to something. Never for
  what is already visible.
- A pane's actions go in its header, helper bar and menu through the shared components. Menus list only
  installed agents.
- Mouse, keys and commands behave alike on macOS and Linux, except Cmd or Ctrl. Test OS behavior on that OS.
- Tests are few and quick: rules and edge cases, no real timeout, no installed app, no
  shell profile. `window::tests::in_own_process` is only for a test that opens a real window.

## Done

- A bug is reproduced as the user sees it, then fixed at its cause.
- The feature's page in `docs/site/content/` changed with it (`docs/canopy/doc-owners.md` names it,
  `docs/canopy/doc-style.md` says how), and `src/skill/` if agents use it.
- Facts about another CLI were checked against the installed one and noted with its version in
  `docs/canopy/harness-notes/`.
- A feature PR reports memory and `scripts/bench.py` numbers before and after (`docs/canopy/benchmarks.md`).
- You say what you did not check. Only a release writes `CHANGELOG.md`.
