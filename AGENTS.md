@~/.agents/AGENTS.md

# Canopy

Canopy is a native Rust/GPUI control room for agents and terminals, based on
herdr-app. Read docs/canopy/herdr-map.md before work.
Read AGENTS.local.md too when present.

## Rules

- Never touch the daily herdr app, core session, config or user data.
- Never stop, signal or restart processes you did not start.
- Launch only with an isolated app home and core session/socket. The
  orchestrator owns app launches after review, except the dev window (see
  Build and checks). Never run a bare app binary.
- Never leave an app or core you started running after a step, except the dev
  window.
- No telemetry, feedback uploads or app-owned network requests, with three exceptions.
  First, the update check (src/update.rs): a single request to github.com for the newest
  release when the app starts, off with `updates.check = false`. It never repeats,
  never sends anything but the request, and never installs unasked. Second, the model
  endpoint the user wrote as `base_url` in a `[brains.<name>]` `kind = "api"` table
  (src/brain/api.rs): requests go only to that URL, only while a turn runs, through
  the system `curl`, and its key lives only in the system keychain (src/secret.rs),
  never in config.toml, argv, logs or Canopy's files. Third, dictation (src/voice/):
  with Apple's engine audio stays on the Mac, and macOS downloads its speech model only when
  the user presses Download. Otherwise audio goes only to the speech provider the user set
  up in `[voice]`, only while the
  microphone button is on, over that provider's own WebSocket or file endpoint, with the
  key kept as above. Audio is never written to disk or logged.
- Every feature PR reports before and after memory and benchmark numbers.
- No push, repo creation, publishing or release without the maintainer's instruction.
- No em dashes. Commit as type(scope): description, lowercase, imperative,
  without agent attribution.
- Never run paid agent sessions without asking. While developing, never edit
  real harness config (the app's own setup, below, is tested only in an
  isolated home).
- Verify harness behavior against the installed CLI, not memory.
- Use Ponytail full. Review each phase with ponytail-review, fix findings, and
  report ponytail-debt. Use ponytail-audit after phase 2.
- Agent features stay agent agnostic. Reuse programs.json/detect manifests.
  Vendor-specific code belongs in a small capability function only when data
  cannot express it. Use CLI files, editor integration, flags and hooks, never
  vendor APIs or credentials. One purpose-built exception: the orchestrator's
  chat pane runs the real, unmodified CLI in its headless JSON mode
  (`claude -p` stream-json, `codex app-server`) with Canopy's hooks, so the
  person's own login applies. Each such contract is data in programs.json
  (`headless`), with one event parser per wire format. Helpers stay real
  terminal panes. Canopy never reads or forwards the CLI's credentials.
- Preserve released data and APIs unless the task explicitly changes them.
- Keep defaults/AGENTS.md and src/skill/ (SKILL.md and its references) current with agent-facing behavior.
  The generated .d.ts files describe the full mod API.
- CHANGELOG.md is written at release prep only; feature PRs leave it alone.
  See Changelog below. Preserve LICENSE and THIRD-PARTY-NOTICES.
- Docs travel with the change. Whoever touches a feature updates its page in
  docs/site/content/ (and docs/site/content/meta.json when adding one) and the
  doc comments in the same change. Every feature gets the same treatment, written
  from the code and not from other docs: what it is, why someone wants it, how to
  use it with how it works explained inside the steps, and a picture framed from the approved designs (the `canopy-photos` skill) when
  words can't show it. Use the `canopy-docs` skill (.agents/skills/canopy-docs) to write them. The docs cover macOS only until Linux is tested. Follow
  docs/canopy/doc-style.md, which holds the vision and the voice, and put each fact on the page
  docs/canopy/doc-owners.md names. The site is published from main to
  https://krishnapthm.github.io/canopy/docs/. The orchestrator reviews docs for
  accuracy and clarity before a phase is done and fixes what falls short.
  Document what you touch, not the whole app.
- All documentation lives on that site. Nothing goes to the GitHub wiki.
- Docs are for people and for any AI. A page must make sense when copied alone
  into an LLM, and explain how the feature behaves in the text itself, never in a
  separate "how it works" section. The site serves every page as Markdown and lists
  them in `/llms.txt`; doc-style.md has the rules.

## Changelog

One entry per release, `## [x.y.z] - yyyy-mm-dd`, then `### new`, `### changed`,
`### fixed`, `### performance` (only those with items). The release fails
without it, and the docs page is built from it.

- One short line per change, what a user notices, in plain words. No bold,
  links, PR numbers or internals.
- All lowercase; only names keep capitals (Canopy, Codex, PDF, `Cmd+D`).
- Performance is high level ("uses about 20% less memory"), and only with a
  number that is written down.
- Leave out CI, tests, refactors, dependencies, the website, docs and release chores.

## Principles

- Priorities: correctness of agent control (a message, approval or stop does
  exactly what it says), then smoothness, then the smallest design that works.
- Idle costs nothing: no polling, periodic timers or token spend while nothing
  happens. A timer may exist only while work is pending.
- Mouse and trackpad behave the same on every OS: wheel/two-finger pans,
  pinch and Cmd/Ctrl+wheel zoom, over empty canvas and over any pane that is
  not entered. Platform code may differ only in the modifier key (Cmd on macOS,
  Ctrl elsewhere).
- Agent output is untrusted. Render it as text, never as markup or commands.
- Every error a user causes or can see reaches them as a toast
  (defaults/mods/toast), never only in a log. See Toasts below.
- UIs list only installed agent CLIs and never name a missing one.
- Write each verified harness fact, with the CLI version, into
  docs/canopy/harness-notes/.
- Every dependency is a cost: say what it replaces, its size and its license
  (MIT, Apache-2.0, BSD, ISC or public domain) before adding it.

## Desktop integration

- Share commands, state, labels, settings, toasts and GPUI components across
  platforms. Keep native menus, window decorations, shortcuts and launcher
  identity at the platform boundary. Use GPUI and system capabilities first.
- macOS and Linux are the primary desktops. Verify native UI changes on both.
  Use Ubuntu GNOME Wayland as the Linux reference and check X11 when changing
  window or launcher behavior. Keep shared code usable by Windows so it can
  add its own desktop integration later.

## How agents learn Canopy

Skills are not fetched by running a command: a harness discovers an
installed skill by its name and description and loads it into context when
the task fits. So the installed skill is how agents learn Canopy.
`canopy --skill` only prints the same text, as a fallback for harnesses
without skill support.

- **Our skill, automatic.** Claude Code loads Canopy's skill through a
  session plugin. For other supported harnesses, Canopy installs or
  updates only its own skill folder. Remove only Canopy-owned files when
  changing how a harness discovers the skill. Verify discovery against
  the installed CLI.
- **Instruction files, never.** Canopy never writes project or global
  `AGENTS.md` or `CLAUDE.md` files. Agents it does not start can run
  `canopy --skill`. Never touch a `<!-- canopy:begin -->` block an earlier
  version wrote into someone's file.

## Panes and floating helpers

- Canvas geometry lives in src/canophy. Render reads Layout. New pane kinds
  declare Traits. Read docs/canopy/canophy.md before touching zoom, resize or
  dock.

- Everything on the canvas is a **pane**: terminal, agent, browser, PDF,
  image, note, or a community pane from a mod. Say "pane" in UI, CLI, APIs
  and docs.
- Every pane and every canvas surface gets a **floating helper bar**: a
  small pill of icon buttons for its common actions (a browser pane: home,
  reload, screenshot, record, annotate). Each button has a tooltip with its
  name and shortcut. The bar shows on hover or selection, never covers the
  content being worked on, and is drawn by the one shared helper-bar
  component, never hand-built per feature.
- Mods and community panes declare their actions through the pane API; the
  app draws the bar. A feature without its helpers is not done.

## Types

Lauren Tan's type-system discipline, applied only to code a change touches.
No sweeping rewrites.

- Make illegal states unrepresentable: one enum, not two booleans that must
  stay in sync.
- Ids and other semantic strings that cross files get their own newtype.
- Parse untyped input (JSON, args, socket, hook payloads) into domain types
  once, at the boundary. A bad input becomes a toast.
- Match domain enums exhaustively, with no `_ =>` catch-all.
- Derive types from the authoritative schema; never hand-copy one.
- Prefer a typed, shared solution over a one-off fix when behavior repeats
  across panes, kinds or places: declare it once (a Traits field, an enum,
  one function) and let every caller read it.
- Don't force it. Keep boring code when the shape is local and won't grow.

## Toasts

Toast:

- every error the user caused or can see;
- something that keeps happening out of sight (a page playing in the
  background, an agent needing you or finishing while you are elsewhere);
- the result of an action that lands outside where the user is looking (a
  screenshot saved, a link copied, a file written elsewhere).

Don't toast what is already visible in place, the routine success of a
visible action, progress, or anything that repeats. Every toast that refers
to something gets a jump action. One toast per event.

## Core vs mods

The core (model, layout documents, commands, shared mod APIs) stays small;
everything else is a mod. Before growing the core, check: does the app itself
act on it, can only the app see it, and can mods not do it correctly? If all
three are no, it belongs in a mod. Otherwise ask the maintainer first.

## Shipped defaults

defaults/ is built into the app. Shipped layouts and mods are replaced on
start; edited ones move to personal copies. Default keys ship in
defaults/keys.json (keys.macos.json on Mac) and are always current; the
user's `[keys.*]` tables in config.toml only override them. Keep the earlier
shipped originals in src/keys/shipped/: migration uses them to tell an
untouched old keys.json from a personal one.

## Config and variants (must)

config.toml is the one place a user changes Canopy, and it should let them
change more than herdr does. These rules apply to every change, no exceptions.

- **Ask before you build.** Before implementing a feature or touching a
  module, ask the maintainer which variants and options they want. Propose
  concrete ones (what the knob is, its values, the default you recommend and
  why). Do not write code or delegate until they answer. Planning and reading
  code are fine meanwhile.
- **Everything you touch is configurable.** Every behavior, look or limit a
  change touches gets a config.toml setting with a sensible default: a
  `person_settings!` entry in src/settings.rs with its section and help text,
  validated where it is parsed. Prefer typed enums over free strings.
- **Documented in the same change.** The settings tables on each feature's docs
  page are generated from that table; regenerate them with
  `CANOPY_WRITE_DOCS=1 cargo test reference_page`. A new section also names its
  page in `SETTINGS_PAGES` (src/config.rs). Explain each new key in
  defaults/AGENTS.md (## The person).
- **Never finish without the config answer.** Do not end a task, hand off,
  open a PR or report done before you have asked about the config.toml
  surface and got an answer. Without an answer, stop with `needs input`.
  Never assume, skip or defer it.

## Build and checks

Disk is tight. Never create a per-worktree `target/`: builds in a worktree
use the one shared `CARGO_TARGET_DIR` the orchestrator gives you. No extra
profiles or flags unless needed. Prune a worktree once its branch merges.

Zig 0.16 is required. On macOS:

```sh
export PATH="$(brew --prefix zig@0.16)/bin:$PATH"
cargo build --locked
cargo test --locked
```

just build builds; just test also runs Bun mod tests; just check aliases test.
CI tests Linux on PRs; pushes to main add macOS. Windows CI is off for now.
Test OS behavior on its actual OS.

Keep tests quick and light, on CI and on the maintainer's machine:

- Run tests with `just test`, or `just test <filter>` while you iterate. It runs
  at low priority; a bare `cargo test` can make the whole machine lag. Run the
  full suite once, when the change is done.
- A test never loads the user's shell profile, looks up installed apps or agents,
  or waits out a real timeout. Get the shell from `window::shell()`, never from
  `$SHELL`: tests get plain `sh` there. A fake CLI answers or exits at once.
- `window::tests::in_own_process` starts a process per test. Use it only for a
  test that opens a real `AppWindow`.
- Only main and manual runs save CI's build cache; PRs read it. Do not add a CI
  step that compiles the crate again unless it runs only when its files change.
- A PR that changes the workflow, build profiles or test setup reports before and
  after times.
just install installs the app and affects the user's installation, so leave
that to the orchestrator.

scripts/dev opens the isolated development window; close it before
scripts/dev-stop stops only its reserved core. Do not run either during
source-only work (docs, tests, refactors with nothing visible to check).

When a change is ready for the maintainer to see working (anything visible in the
app), start the dev window yourself; do not ask them to. Run
`cargo build --locked` first (scripts/dev needs the debug app), then
`scripts/dev` in the background, and say what to look at. The window is theirs
to close: never stop or restart it, and if a scratch core is still reserved,
ask before running scripts/dev-stop.

Once the change works and the checks pass, ask the maintainer what to do next: build
locally (`just build`), push the branch, open a PR, or keep iterating. Do none
of them before they answer. `just install` stays with the orchestrator.

On Linux use scripts/sandbox up, do <command> [json], status, shot,
move|click|drag, type, key, hc, restart and down for isolated UI checks.
It uses a private Weston/Xwayland display, home and core under
/var/tmp/canopy-sandbox. Never fake input on a real display.
Run scripts/sandbox down when finished.

<!-- canopy:begin -->
## Canopy

This project is open in Canopy, a canvas of terminals, agents and panes (files, notes). When the person mentions panes, the canvas, wiring, quotes or peers, use the `canopy` skill.
<!-- canopy:end -->
