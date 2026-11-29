# Canopy round: agent reach, canvas entry, plans and comments

## Context
Krishna wants five improvements in one round, run with Codex as the orchestrator and
Codex `gpt-6-luna` ("Luna") subagents as implementers. Codex verifies everything.
Maximum parallelism, but grouped into a few PRs instead of one per bullet. Work starts
from a freshly pulled `main`.

Facts below were re-checked on main `f75972c` (2026-11-29). Line numbers drift: find code by
the function or type name given, the number is only a hint.

## Grouping (3 PRs, all into `integration/agent-reach`)

| PR | Branch | Bullets | Main files (main) | Parallel inside |
|---|---|---|---|---|
| A agent reach | `feat/agent-reach` | 1 skill and browser, 2 auto-wiring | `src/skill/SKILL.md` and `src/skill/references/`, `defaults/AGENTS.md`, `src/panes.rs`, `src/window/canvas_view/pane_commands.rs`, `src/wire.rs`, `src/canvas.rs` `connect` | A1 skill research+text, A2 auto-wire |
| B canvas entry | `feat/canvas-entry` | 3 collapse, 4 zoom on entry | `src/canvas.rs` `Kind::Terminal`, `src/canophy/{traits,step,camera}.rs`, `src/window/canvas_view.rs` `set_expanded`/`sync_panes`, `keyboard.rs` enter/leave, `src/settings.rs`, `defaults/frame/settings/main.js` | B1 collapse, B2 zoom (B2 rebases on B1's `step.rs` intents) |
| C plans and comments | `feat/plan-comments` | 5 all sub-bullets | new `src/comments.rs`, `annotate.rs`, `browser.rs`, `pdf.rs`, sim, `defaults/mods/files`, `defaults/mods/quote`, new plan preview pane | C0 core first, then C1..C4 fan out |

A, B and C run fully in parallel. Expected conflicts: `src/skill/` and
`defaults/AGENTS.md` (A owns the browser/wiring sections, C adds a "Plans and comments"
section only), and `src/settings.rs` (B adds one setting; C may add none).

## Decisions made for the implementers (no design questions back)

### A1 browser and skill
- Investigate first and write findings to `docs/canopy/harness-notes/browser-choice.md`
  with CLI versions: run `claude --version`, `codex --version`; read how each harness
  lists the chrome-devtools MCP and its own browser tools; read our `src/skill/SKILL.md`
  frontmatter, its "Show the person a site" section and `src/skill/references/browser.md`.
  The skill is split: `src/skill/SKILL.md` plus `references/*.md`, installed by `src/skill.rs`.
  Known gap on main: nothing tells agents to prefer Canopy's browser, and the skill is only
  loaded when its description matches the task.
- Fix by data, not vendor code: (a) widen the skill `description` so it triggers on "open a
  page / check the UI / screenshot / localhost / devtools / browser"; (b) add a short top
  section "Show and check things in Canopy" that maps intent to command: page -> `canopy
  pane new browser <url>`, check it -> `pane read`/`pane shot`, iOS -> sim pane, file ->
  file pane, plan -> plan pane (C); state plainly "inside Canopy, use these instead of
  opening an external Chrome window or a Chrome DevTools MCP page; use DevTools MCP only when
  the person asks for it or for a capability the pane lacks (performance traces, heap)";
  (c) put the same one-liner in the per-session `note` in `defaults/programs.json` so it is
  in context without the skill loading. Never edit real harness config.
- Test: extend the skill tests (`tests/skill.rs` / `src/skill.rs`) for the new frontmatter
  words and section.

### A2 auto-wiring
- Rule: a pane opened by a terminal or agent (`HC_TERMINAL_ID` set) is wired to that pane
  whenever `Document::connect` allows it (browser, sim, file, plan, image, pdf, mod). No
  flag needed; `--no-wire` opts out. The person's own shell counts too (accepted).
- Do it CLI side in `src/panes.rs` (`request`, the `["new", ...]` arms that read `caller`):
  default `wire` to the caller for every `new` verb; `--wire` stays accepted as a no-op.
  Placement beside the caller then follows (`pane_new` in `pane_commands.rs`).
- Also route terminal link clicks that open a browser tab (`src/terminal.rs` link path,
  `src/links.rs` `open`) through the same wire-to-origin rule.
- Fix the existing bug: `pane_new` (`pane_commands.rs` ~:145-149) ignores `connect()`'s
  result and replies `wired: a["wire"].is_string()` even when refused. Reply with the real
  result and update the tests that assert it.
- Docs: Wiring, Let-Agents-Show-You, Agent-Pane-Commands wiki pages; skill text says
  panes are wired automatically.

### B1 terminal collapse (typed)
- Today: `Kind::Terminal { size: Option<Point> }` (`canvas.rs:321`, and the
  serde `Builtin::Terminal` at :374), `None` = pill; collapse throws the size
  away and expand rebuilds it from `settings.terminal_size`.
- Replace with one typed view state on the terminal pane, e.g.
  `Kind::Terminal { size: Point, view: TermView }` with `enum TermView { Open, Collapsed }`.
  `size` is always the last open size, including the person's resizes. Collapse draws the
  pill and hides the body; it never changes `size` and never resizes the PTY/grid. Expand
  restores `size` and redraws the grid at that size (check `sync_panes`
  in `canvas_view.rs` and Law 4: grid changes only on resize release).
- Migrate canvas.json: old `size: null` loads as `Collapsed` with the default size; old
  `size: [w,h]` loads as `Open`. Keep reading the old shape; write the new one.
- Every new terminal opens `Open`, including server/helper terminals (`canopy spawn`,
  `terminal.open`, layouts). Find and remove any path that opens collapsed (the explorer
  found none on main; verify `canopy spawn`, `hc run`, layouts and mods).
- Traits: the collapsed pill size comes from `canophy/traits.rs`, not stored.
- Tests: collapse/expand round trip keeps a resized size; grid size unchanged by collapse;
  migration of both old shapes.

### B2 zoom on pane entry
- New setting `zoom_on_enter: bool = true` in `person_settings!` (`src/settings.rs:371`),
  default-on pattern like `confirm_close_terminal` (`is_true` skip), toggle row in
  `defaults/frame/settings/main.js` next to `tile_focus_grows`.
- On `canvas.enter` (`keyboard.rs` ~:115), when on: save the camera, then ease to the
  pane at zoom 1 (`Camera::default` zoom) via a new `Intent::EnterZoom`/`glide_to`
  (`canvas_view.rs`). On `canvas.leave`, ease back to the saved camera and clear it.
  Store the saved camera per place, like `focus_fit`'s `(before, fitted)`
  (`canophy/camera.rs:121`). If the person pans or zooms while entered, leave drops the
  saved camera (no snap back to a stale view).
- When off: entering never moves the camera.
- This adds a canvas law: Krishna's request is the sign-off. Write it as Law 5 in
  `docs/canopy/canophy.md`, go through `step()`, no inline zoom math.
- Tests in `src/canophy/tests.rs`: enter then leave restores camera exactly; pan while
  entered then leave keeps the new camera; setting off never moves it.

### C plans and comments
Reference: `docs/canopy/plans/agent-reach/img/inline-comment.png` (Krishna's screenshot,
he places it there). It shows a "Plan" preview: a dim hint line at the top ("Select any
text to leave a comment for <agent>" with a speech icon), the rendered markdown (headings,
lists, a table, checkboxes), a selected phrase with both an accent-tinted highlight and
an accent-colored underline, and right
under it a lean dark rounded card holding the comment text with two icon buttons: delete
(trash) and send (speech bubble). No avatar, no title, no agent picker in the card. Header
icons: reveal in folder, copy, expand, close. Draw it with Canopy theme tokens.

What main has today (reuse, then delete duplicates):
- Quotes are untyped `serde_json::Value` (kinds: text, browser, pdf, image, image-region,
  annotation). Annotate (browser and sim) already has typed `Anchor`, `Comment`, `Mark`,
  `Annotate`, `Outgoing` at the top of `annotate.rs`. PDF highlights are a separate persisted
  `canvas::PdfMark` (`canvas.rs:363`). Annotation sessions are in memory only
  (`canvas_state.annotations`) and are lost on quit.
- Three `@ref` formatters: `format_quote` (`canvas_view.rs`), `browser::format_quote`
  (`browser.rs`), `element_reference` (`annotate.rs`), plus annotate's `message()`.
  Two paste loops with the same 30 s wait: `paste_agent` and `paste_annotation`
  (`canvas_view.rs`).
- Two agent pickers: the quote popover mod (`defaults/mods/quote/main.js`, "Send quote to
  an agent", picks inside the menu) and annotate's `annotation_agent_menu`
  (`annotate.rs`), shown by the browser's agent button (now in `browser_navigation.rs`)
  and the sim bar (`sim.rs`). Both rank with `ranked_agents` (`canvas_view.rs`).
  Recipient rule: `annotation_recipient` (`annotate.rs`),
  the sole wired agent, else the picked one, else an error toast.
- Selection paths: Rust `quote_selection` (`canvas_view.rs`) for markdown/TextView, and in
  `defaults/mods/files/main.js` the editor's mouse-up selection and its `gutter_quote`
  event, both running `quote.menu`.
- Markdown already renders: `file_view.rs` decides `Previewable::Markdown` once from the
  extension and shows it in a read-only `gpui_base::TextView`, opened by `open_preview`
  (`canvas_view.rs`) as a
  `PanelTab::File` in the Files panel (the "docked view"), kept fresh by a file watcher.
  Only browser and sim panes dock (`dock.rs`); the panel is document-wide and
  `Panel.space` picks the folder it shows.

**C0 core (first, alone).** Move annotate's types into one module `src/comments.rs` and widen
them, so every surface shares one typed model:
- `CommentId` newtype; `struct Comment { id, anchor: Anchor, text, created }`.
- `enum Anchor { Text { start, end, quote }, Region { rect }, Element { selector, rect },
  Page { page, rect } }`: text for files and plans, region for sim and image stills, element
  for browser, page for PDF. Exhaustive matches, no `_ =>`. Replace the untyped quote
  `Value` with this at the boundary (parse once).
- `struct CommentSet { target: Target, revision: Revision, comments: Vec<Comment> }`,
  `enum Target { File(path), Plan(path), Browser(url), Pdf(path), Image(path), Sim(device) }`;
  `Revision` is the content hash for file-backed targets.
- Store: one JSON per target under the app home (`mods::app_dir()/comments/<hash>.json`),
  loaded lazily, written with `persist::write_atomic`. Unsent comments survive restarts.
  Annotation stills move from `temp_dir()` into the same folder so a restored comment still
  has its picture; delete a still when its comment is sent or deleted.
- Revision rule: when a `Plan` target's hash changes, drop its comments with one toast
  ("Comments cleared: the plan changed", jump action to the plan). Other files keep comments
  and re-anchor by quote text; drop only those whose quote is gone.
- One formatter `fn format(comments) -> String` replacing all four, and one delivery
  `fn send(comments, to: AgentAddr)` replacing `paste_agent`/`paste_annotation` (keep the
  settle wait and Enter behavior of `paste_annotation`). Recipient rule from
  `annotation_recipient`, moved here. Sent comments leave the set.
- Unit tests: anchor parse round trip, plan revision drop, re-anchor, store load/save,
  formatter output for each anchor.

**Then in parallel (each its own Luna, disjoint files):**
- C1 plan preview: a plan is a markdown file with a typed role, not a guess from its path.
  Add `enum FileRole { Doc, Plan }` (serde default `Doc`) to `PanelTab::File` and
  `Kind::File`. `canopy pane new plan <path>` opens it with `role: Plan` as a panel tab in
  the window the person is using, with `Panel.space` set to that window's current space,
  and focuses that tab. The plan preview shows the hint line, uses the existing `rendered()`
  `file_view.rs` markdown view, and re-renders on file change (existing watcher). It records its opener (the
  calling agent, via A2's caller) as its default comment target. Agent-agnostic: the skill
  tells every agent to open plans this way. Verify against the installed CLIs whether Claude
  Code or Codex exposes a hook carrying the plan file or text (Claude plan mode, Codex
  `<proposed_plan>`); if one exists, use it through `programs.json` data, else skill only.
  Write the finding to `docs/canopy/harness-notes/`.
- C2 comment UI: one shared GPUI component, the inline card from the reference (text field,
  Enter adds, Shift+Enter new line, delete, send this one). One shared header strip per
  pane: agent target picker plus "Send all (n)". The picker lists wired agents first, then
  other running agents (`ranked_agents`), defaulting to the originating agent (the wire or
  the plan opener); with exactly one candidate it shows the name only. Any agent can be
  chosen, so a Codex plan can go to Claude. Selection menus say "Add comment" and carry no
  agent choice; the quote popover's agent list goes away.
- C3 surfaces: move browser and sim annotate (`annotate.rs`, keep the pen, box and text
  tools), browser element pick, PDF (`pdf.rs`, PdfMark becomes a comment anchor; migrate
  existing highlights), image regions (`image_pane.rs`), the markdown TextView selection and
  the files-panel code editor (`defaults/mods/files`, `defaults/mods/quote`) onto C0 and C2.
  Delete what they replace: the old comment editor, `send_annotation` (`annotate.rs`),
  the quote popover's send path, the second annotate picker widget.
- C4 mods API and agent text: expose comments to mods (list, add, send) in the pane API and
  regenerate the `.d.ts`; add a short "Plans and comments" section to `src/skill/SKILL.md` and
  `defaults/AGENTS.md` (how to open a plan, what a comment message looks like, that a new
  plan revision clears old comments).
- Docs: new wiki page `Comments.md` (owns anchors, sending, persistence) listed in
  `_Sidebar.md` and `doc-owners.md`; a plan section in File-and-Note-Panes; update Quotes,
  Point-Agents-at-Things, Browser-Pane, Images-and-PDFs and Simulator-Devices.

## Orchestrator prompt (paste into Codex)

> You are the orchestrator for the Canopy "agent reach" round. Implementers are Codex
> subagents on model `gpt-6-luna` ("Luna"). You verify everything yourself and merge
> nothing into main.
>
> Setup
> 1. In `/Users/krishna/projects/canopy`: `git switch main && git pull`. Read the full plan at
>    `/Users/krishna/.claude/plans/i-want-to-implement-moonlit-quasar-of-b3411062-a458-4f9f-9ed2-ad6a8278a0a4.md`
>    and copy it into the repo (step below). Create and push
>    `integration/agent-reach` from main, then `feat/agent-reach`, `feat/canvas-entry` and
>    `feat/plan-comments` from it. Commit this plan as
>    `docs/canopy/plans/agent-reach/00-orchestrator.md` and the reference screenshot (Krishna
>    places it at `docs/canopy/plans/agent-reach/img/inline-comment.png` before you start;
>    if it is missing, ask) on the integration branch first, so every branch carries them.
> 2. Each subagent works in its own git worktree on its branch. Two subagents on the same
>    branch only when their files are disjoint (listed below); each commits only its files.
>    Export one shared `CARGO_TARGET_DIR=/Users/krishna/projects/canopy/target` in every
>    cargo/just command. On macOS also `export PATH="$(brew --prefix zig@0.16)/bin:$PATH"`.
>    Init `vendor/ghostty` in each worktree if missing.
> 3. Every brief starts with: read `AGENTS.md`, `AGENTS.local.md`,
>    `docs/canopy/herdr-map.md` and (for B) `docs/canopy/canophy.md`; work in ponytail full
>    mode (read `~/.claude/plugins/**/ponytail/SKILL.md`); the plan makes every design call,
>    so on an ambiguity stop and report instead of guessing; never launch the app, a bare
>    binary, `scripts/dev` or `just install`; checks are `cargo test --locked` scoped while
>    iterating, then full, plus `just test` when mods change; no em dashes; commits
>    `type(scope): description`, a few logical commits, no attribution; push the branch;
>    end with: what changed, how to see it, what was not verified.
>
> Spawn now, all at once (max parallel)
> - Luna A1 on `feat/agent-reach`: section "A1 browser and skill". Files: `src/skill/`,
>   `defaults/AGENTS.md`, `defaults/programs.json` note, `tests/skill.rs`, harness notes.
> - Luna A2 on `feat/agent-reach`: section "A2 auto-wiring". Files: `src/panes.rs`,
>   `pane_commands.rs`, `src/terminal.rs`/`src/links.rs` link path, wiki Wiring pages.
> - Luna B1 on `feat/canvas-entry`: "B1 terminal collapse". Files: `src/canvas.rs` Kind,
>   `canophy/traits.rs`, `canvas_view.rs` expand/sync, migration tests.
> - Luna B2 on `feat/canvas-entry` after B1 pushes its `Kind`/`step.rs` change (start it on
>   settings and the camera save/restore immediately; rebase onto B1 before touching
>   `step.rs`): "B2 zoom on pane entry".
> - Luna C0 on `feat/plan-comments`: "C0 core". Small; when it pushes, spawn C1, C2, C3 and
>   C4 in parallel on the same branch with the file splits in the plan. C3 waits for C2's
>   component API (C2 pushes the component skeleton first).
>
> Verify each branch when its subagents report done
> - Read the diff against the plan; run ponytail-review on it and send findings back to the
>   same subagent until clean. Check docs against `docs/canopy/doc-style.md` and
>   `doc-owners.md` and fix what falls short.
> - `cargo test --locked` and `just test` on the branch.
> - Build, copy the binary into your own scratch root and `strings`-check it for a string
>   only this branch has, run `scripts/dev` with `TMPDIR=<root>` (isolated home, core and
>   socket), and check by hand:
>   A: inside an agent pane run `canopy pane new browser localhost:<port>` and a file and a
>      sim pane: each lands wired to the agent; `--no-wire` does not wire; a refused wire
>      replies `wired: false`. Read the skill text an agent receives (`canopy --skill`).
>   B: new terminal and a `canopy spawn` helper open in regular view; resize, collapse,
>      expand restores the resized size and the text is intact; restart keeps it; enter
>      zooms to 100% and leave restores the exact camera; pan while entered then leave
>      stays; setting off never moves the camera.
>   C: an agent runs `canopy pane new plan <file>`: it opens docked in the current window
>      and space as a rendered preview; select text, "Add comment", and check the accent
>      highlight, underline, and card against `img/inline-comment.png`; send one, send all;
>      switch the target to another agent;
>      quit and relaunch: unsent comments return; edit the plan file: comments clear with a
>      toast. Repeat comment add/send on a browser, PDF, sim and plain file pane.
>   Close the window, then `scripts/dev-stop`. Never leave a core running.
> - Linux: `scripts/sandbox` for B (gestures, enter/leave) and C (plan pane, comment card),
>   then `scripts/sandbox down`.
> - Never run paid agent sessions for the hands-on checks without asking Krishna; use plain
>   terminals that call `canopy` with `HC_TERMINAL_ID` set, or ask first.
>
> Merge
> - Open a PR per branch into `integration/agent-reach`. Merge order: B, A, C (C rebases and
>   resolves the `src/skill/`/`AGENTS.md` section conflict with A). Run `cargo test --locked`
>   and `just test` on the integration branch after each merge.
> - Then run ponytail-audit and ponytail-debt, open one PR from `integration/agent-reach`
>   into main, and report to Krishna: what shipped per PR, what was not verified (real
>   Claude/Codex sessions picking Canopy's browser over Chrome, Linux hardware trackpad),
>   and leftover `shortcut:` debt.
> - Never touch the daily app or core, never push to main, never run paid agent sessions
>   without asking.

## Verification summary
- Unit tests: skill frontmatter (A1), wire default and reply (A2), collapse round trip and
  migration (B1), camera save/restore laws (B2), comments core (C0).
- Hands-on in the isolated dev window by the orchestrator per the lists above; Linux
  sandbox for B and C.
- Not verifiable by tests: whether real agents now choose Canopy's browser. Checked by
  Krishna in a real session after merge.
