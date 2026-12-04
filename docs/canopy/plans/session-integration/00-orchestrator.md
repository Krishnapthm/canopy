# Canopy session integration: skill, native plan review, manual launches

## Context

Canopy hosts agent TUIs (Claude Code, Codex) in core terminals. Today it gives
them a launch note, a few Claude hooks and a globally installed skill. Plans only
reach Canopy's plan pane when the agent chooses to run `canopy pane new plan`.
A Claude plan-mode session declined to do that, because opening a pane is not
read-only, and Ctrl+G opens VS Code instead. The goal is one automatic,
session-scoped integration. It should give every supported agent the Canopy
skill and send its plans to Canopy's plan pane when "Open plans in Canopy" is on
(the default). It must not touch global config, must not claim a session is in
Canopy when it is not, and must never treat a pane opening as approval.

Evidence labels: **[src]** repo source, **[bin]** installed binary inspected
2026-11-30, **[help]** CLI help, **[doc]** official docs (current, not pinned),
**[live-old]** earlier live check recorded in harness notes, **[?]** unverified.
Installed: Claude Code **2.1.332**, Codex CLI **0.172.0**.

## 1. Current behavior (exact references)

- Catalog: `defaults/programs.json:10-11` holds the Claude entry (`--settings`
  hooks for SubagentStart/Stop, SessionEnd, SessionStart and UserPromptSubmit,
  plus `--append-system-prompt {note}`) and the Codex entry
  (`-c developer_instructions={note_json}`). `skills` folders are `~/.claude/skills`
  and `~/.agents/skills`. The person's `programs.json` overrides entries whole
  (`src/programs.rs:17,59`).
- Flag application: `append_flags` (`src/programs.rs:119-137`) expands
  `{canopy}`, `{note}` and `{note_json}`. **It skips the whole list if the first
  flag is already in argv**, so a person's own `--settings` drops all Canopy
  integration (test at `src/programs.rs:598`).
- Launch paths: menu launches go through `agent_argv` (`src/window.rs:2590-2642`)
  and get flags **only locally on non-Windows** (`on.is_none()`). Remote/SSH and
  Windows menu launches get none. `canopy spawn` (`src/wire.rs:235-273`) always
  appends flags.
- Typed commands: generated zsh `.zshenv` (through `ZDOTDIR`) and fish
  `vendor_conf.d` functions named after the bare command, which run
  `command <cmd> <flags> "$@"` (`src/programs.rs:167-206`). These cover only
  **local zsh/fish shells that Canopy starts**. Not covered: bash, sh, nu, pwsh,
  Windows, remote shells, absolute paths, `env claude`, `command claude`,
  `npx`/scripts, shells started outside the integration (tmux server, `env -i`),
  and an alias that resolves to a path (`src/remote_shell.rs:8`). User dotfiles
  are not edited.
- Hooks: `canopy hook sub-start|sub-stop|session-end` call `hc label` and
  `hc get` and need `HC_TERMINAL_ID` and `HC_SOCKET` (`src/subs.rs:37-61`).
  `canopy hook wire` reads app-home `canvas.json` and returns context
  (`src/wire.rs:329-364`). `idle` is a no-op (`src/wire.rs:227`). Every hook
  silently does nothing when its inputs are missing.
- Skill: `src/skill.rs` installs `src/skill/SKILL.md` plus 5 references into
  each installed agent's **global** folder on window start
  (`src/window.rs:652-661`), owner-marked. The description says "the canvas
  ... you are running in. Use whenever HC_TERMINAL_ID is set..." That is wrong
  outside Canopy.
- Plan pane: `canopy pane new plan <path>` (`src/panes.rs:31-61`) opens a
  `FileRole::Plan` file pane (`src/window/canvas_view/pane_commands.rs:87`,
  `canvas_view.rs:1759-1922`). It has **Markdown Preview with text-anchored
  comments** and an editable Source mode (`src/comments.rs:43-269`,
  `src/window/canvas_view/file_view.rs:75-98`). A new revision clears
  the comments. Sending pastes the comments into the opener terminal and presses
  Enter, but refuses while the agent awaits approval (`annotate.rs:947`,
  `canvas_view.rs:3098-3175`). There is **no approve or request-changes
  action**. Paths outside the project are allowed. The same canonical path
  reuses its pane (`canvas_view.rs:2053`). The Files panel already opens the
  plan tab and records its originating terminal through `open_plan_tab`
  (`canvas_view.rs:1759-1810`). The checked-out baseline has neither a
  `canopy hook plan` handler nor a `plan.review` command. Reuse the existing
  opener when connecting these entry points.
- Settings and toasts: `person_settings!` (`src/settings.rs:350-371`),
  `settings.json` in the app home, the UI row in
  `defaults/frame/settings/main.js:617`, and `Toast` (`src/window.rs:323,1974`).
- Process lifetime: core terminals use `keep: true` (`src/hc.rs:494`). Agents
  **survive window and app restarts**, and the app reattaches
  (`src/window.rs:804`). They keep their launch-time argv and environment.
  `TERM_PROGRAM=herdr`, and the local Unix PATH includes `<app home>/bin`
  (`src/hc.rs:484`, `src/core_bin.rs:53`). The selected core binary's
  directory can precede it. `HC_TERMINAL_ID`/`HC_SOCKET` come from the core.
  The scratch core also inherited the explicitly exported `HERDR_APP_HOME`.

## 2. Capability matrix

| | Claude Code 2.1.332 | Codex 0.172.0 | Other catalog agents |
|---|---|---|---|
| Detection | catalog `run`/`match`, OSC 7501 `app: claude-code` [src] | catalog `run` [src] | catalog [src] |
| Session skill | Session plugin `--plugin-dir <dir>` discovers `canopy:canopy` and executes its SessionStart command [isolated print mode and TUI] | The selected project root contributes `.agents/skills` [isolated CLI]. `skills.config` selects discovered skills and did not add a scratch skill outside the discovery roots [isolated CLI][release source]. No verified session-only skill directory flag | none; `canopy --skill` fallback |
| Session note | `--append-system-prompt` **ignored on resume** [live-old 2.1.322]; SessionStart `additionalContext` reaches the model, also on resume [live-old 2.1.322] | The `developer_instructions` sentinel reached `resume` requests with and without the override [isolated TUI with synthetic response]; hook context does **not** reach the model [live-old 0.167.2] | none |
| Plan event | PreToolUse/PermissionRequest matcher `ExitPlanMode`. Input carries injected `plan` and `planFilePath` [doc][bin: schema `plan`/`planFilePath` "injected by normalizeToolInput"] | Stop runs before "Implement this plan?". `last_assistant_message` was null while the TUI rendered a Proposed Plan item [isolated TUI with synthetic response] | none |
| Request changes | PreToolUse `deny` + reason blocks the tool; Claude stays in plan mode and revises [doc]. A `plan` string in the tool input is written back to the plan file, `planWasEdited` [bin] | Stop `{"decision":"block","reason":…}` continues the turn in Plan Mode with the reason [isolated TUI with synthetic response] | n/a |
| Approval | TUI "Ready to code?" chooser [bin]. Docs describe `allow` with `updatedInput`. Direct approval in the interactive CLI needs verification [doc][?] | TUI "Implement this plan?". Stop `{}` releases the chooser. No direct Stop approval response [isolated TUI with synthetic response][release source] | n/a |
| Ctrl+G | In the plan chooser, hardcoded Ctrl+G opens **the plan file itself**, waits (spawnSync), rereads it and marks it edited [bin]. Editor = attached client (IDE/desktop) editor ?? `$VISUAL` ?? `$EDITOR` ?? first of `code`,`vi`,`nano` on PATH; `code`→`code -w`, `subl`→`subl --wait`. Non-GUI editors get the alternate screen [bin]. The maintainer’s VS Code editor source is unconfirmed | `open_external_editor` edits **only the composer draft** [bin]. Needs VISUAL/EDITOR. Not a plan editor | n/a |
| Hook trust/policy | No trust prompt. `disableAllHooks`/`allowManagedHooksOnly` block non-managed and plugin hooks [doc]. Hooks merge across sources; identical settings handlers dedupe, plugin copies stay separate [doc]. Default command timeout 600 s; timeout discards output and the tool proceeds [doc] | Non-managed hooks need review; trust stored as a hash in the person's `config.toml` by Codex itself [live-old 0.167.2][bin "Hooks need review"]. `--dangerously-bypass-hook-trust` exists; **never use it** | n/a |

## 3. Recommended architecture

**One Canopy session bundle, one launch adapter, one setting.**

1. **Session bundle on disk** (shared, rewritten on start by `src/skill.rs`):
   `<app home>/agents/canopy/` holds the canonical `skills/canopy/SKILL.md`
   and its references. The same folder is a Claude plugin: an optional
   `.claude-plugin/plugin.json` `{name:"canopy"}` plus `hooks/hooks.json`.
   Claude hooks move from `--settings` into the plugin, which removes the
   hook collision with user `--settings`. The optional `permissions.allow`
   for `canopy wire` remains a separate settings concern. Claude 2.1.332
   takes the last `--settings` document. Preserve a user's `--settings`
   and omit Canopy's permission override when that flag is present.
2. **Launch adapter** (`src/programs.rs`): `append_flags` becomes
   `session_launch(program, argv) -> (argv, env)`. It is idempotent **per
   Canopy item** (skips only its own exact `--plugin-dir <bundle>`), so the
   person's flags, `--settings` and `--plugin-dir` are kept. A new optional
   catalog field `env` (data, not code) carries per-agent environment, used for
   Claude's editor. It is applied identically by menu, spawn, the zsh/fish
   functions and (new) bash. Remote and Windows stay uncovered and are
   documented.
3. **Setting** `open_plans_in_canopy: bool = true` in `person_settings!` plus a
   Settings toggle. It is read **at event time** by the hook and the editor
   command, never baked into argv. A change applies to running sessions at
   their next plan.
4. **Liveness check**: a new `canopy ping` is read-only. It exits 0 only when
   this terminal’s app control socket answers and the window’s live terminal
   inventory contains `$HC_TERMINAL_ID`, including when parked. Otherwise it
   exits 3. It never opens the window. The skill's first rule: run `canopy ping` once; if it fails, do not use panes, say
   Canopy is not reachable, and continue normally.
5. **Skill text**: the description becomes conditional ("Use only inside a
   Canopy session: `$HC_TERMINAL_ID` set and `canopy ping` succeeds..."). The
   note shrinks to 2-3 lines naming the skill. For Claude it is delivered by
   SessionStart `additionalContext` (survives resume). Codex keeps
   `developer_instructions`.

### Lifecycle

- **Start/resume**: every Canopy-driven launch (menu, spawn, typed in an
  integrated shell) gets the bundle again. Resume after an app restart is a
  fresh launch, so it is reapplied, including `developer_instructions` on
  Canopy-driven Codex resume. An agent that survived an app restart keeps
  its old argv and environment. Existing `{canopy}` expands to the launch-time
  executable path. If the new plugin uses the app-home link for restart
  continuity, use the known link path rather than assuming it wins PATH
  lookup. An isolated Claude 2.1.332 process called the explicit link
  successfully before and after an app-only restart. While the app is
  down, review hooks pass through.
- **Claude plan review** (`canopy hook plan claude`, plugin
  PermissionRequest matcher `ExitPlanMode`):
  1. Setting off, socket missing, or no `HC_TERMINAL_ID`: exit 0 with no output,
     and the normal TUI chooser appears.
  2. Otherwise the hook sends `plan.review {terminal, session_id, path, sha256}`
     to the app through the existing control action envelope and **blocks**
     on its held reply. Give review a bounded socket wait that expires before
     the harness hook timeout so pass-through can finish. The app opens or
     refreshes the plan pane (dedupe key: terminal + canonical path + hash), wires it to the terminal and adds
     helper-bar actions for the supported review responses.
  3. **Request changes** sends the formatted comments (as text, never markup)
     back as `deny` + message. Claude stays in plan mode and revises; the next
     ExitPlanMode starts a new revision.
  4. Support direct **Approve** in the plan pane and the native terminal
     approval. The installed interactive CLI showed its chooser while
     PermissionRequest waited. Explicit panel approval returns `allow`
     with `updatedInput` echoing that event's tool input. Clear the pending
     Canopy review when native approval ends the hook.
     Never translate a click into an unverified terminal keystroke or report
     approval without a harness action that accepts it.
  5. Pane closed, window quit, or timeout: the socket closes, the hook passes
     through and the chooser appears. A restored pane shows "review ended,
     answer in the terminal".
- **Ctrl+G in Claude**: the catalog `env` sets
  `VISUAL="<canopy> edit"` and saves the originals as
  `CANOPY_USER_VISUAL`/`CANOPY_USER_EDITOR`. `canopy edit <path> [args]`
  checks, at run time, whether the setting is on, the app is reachable, and the
  path is this terminal's recorded `planFilePath`.
  - If all hold, it opens the plan pane and waits for Done, then exits so Claude
    rereads the file.
  - Otherwise it **execs the person's own resolution**
    (`CANOPY_USER_VISUAL` ?? `CANOPY_USER_EDITOR` ?? `code -w`/`vi`/`nano`), so
    prompt drafts, `git commit` editors and the setting-off case behave
    exactly as before.
  - The alternate screen Claude shows meanwhile displays "Editing in Canopy...".
  - An attached IDE editor overrides VISUAL; that is a documented limitation.
  - Reuse the plan pane’s existing editable Source mode. Done releases the
    waiting editor only after any pending save succeeds (decision 5).
- **Codex plan review** (gated on P0): the isolated Codex 0.172.0 TUI
  registered `-c 'hooks.Stop=[{hooks=[{type="command",command="..."}]}]'`
  and retained trust across relaunch with the same declaration. Keep the
  event, matcher and handler definition stable across launches. If the person
  has not trusted it, Codex shows its own review prompt; untrusted means no
  review and the normal TUI. Stop runs before the chooser. The Plan Mode
  fixture had a null `last_assistant_message`, and its `transcript_path`
  contained the current turn's tagged assistant message before the hook
  replied. Read the active turn from that transcript. Write the extracted plan to
  `<app home>/plans/<terminal>-<turn_id>.md`, then follows the same app flow.
  Request changes returns `{"decision":"block","reason":…}`, which the
  fixture confirmed continues in Plan Mode. A no-output Stop reply releases
  the chooser. Direct approval is unavailable through Stop, so the Codex
  approval experience needs a decision before P3. When `stop_hook_active`
  is set, the same hash passes
  through to avoid loops. Codex Ctrl+G is not touched.
- **Plan written without ExitPlanMode**: the existing file watcher already
  refreshes an open Markdown plan on a disk write. Reuse it for preview
  updates. An updated file does not open a review. Check the pending plan
  revision again before sending an approval.
- **Duplicates and other plugins**: the app dedupes by key. With another
  ExitPlanMode reviewer installed, both run, `deny` wins, and docs tell the
  person to turn one off.
- **Missed integration**: show a toast when a review event reaches Canopy but
  the app cannot open it. A detection event alone cannot distinguish a
  missing SessionStart hook from one that has yet to run, including while
  Claude waits for project trust. Defer the startup toast until a reliable
  event establishes that startup completed without the hook.
- **Cleanup**: no per-session files except Codex plan copies, which are deleted
  when their review ends. Uninstall removes the bundle.

## 4. Shared vs agent-specific

Use the existing program catalog and detection to select each agent’s declared
integration capabilities. Claude and Codex are the initial entries. Launch,
liveness, review state and UI consume the same capabilities and review request
for every agent. A program without plan-review support keeps its normal launch
and review behavior. Put flags, environment and hook declarations in program
data. Use a small capability function only where an agent’s payload or reply
format requires code. Future entries use the same catalog and review flow.

- **Shared**:
  - bundle writer (`src/skill.rs`)
  - `session_launch` and catalog `env` (`src/programs.rs`, `defaults/programs.json`)
  - setting, `canopy ping`, the `plan.review` socket request (`src/control.rs`)
  - plan pane review state and the two helper actions (existing comments and
    helper-bar component), toasts
  - `canopy edit` fallthrough
- **Claude-specific (data)**: plugin hooks JSON, `--plugin-dir` flag,
  `VISUAL` env.
- **Code**: one capability function to map the ExitPlanMode payload and the
  deny/no-output reply.
- **Codex-specific**: the verified Stop hook declaration (data) and one
  function to extract the plan from the verified input and map the Stop reply.

## 5. Phases

- **P0 Verify (isolated, no tokens unless marked)**: record every result in
  `docs/canopy/harness-notes/`.
  - Claude: in an isolated `CLAUDE_CONFIG_DIR`/HOME, check that `--plugin-dir`
    lists `canopy:canopy` and runs its SessionStart hook; whether `--settings`
    is repeatable; whether plugin `permissions` work.
  - Claude, **paid Haiku, ask the maintainer first**: ExitPlanMode payload; deny
    reason keeps plan mode; no-output passthrough shows the chooser; the
    `VISUAL` route opens `canopy edit` with the plan path.
  - Codex: isolated `debug prompt-input` and normal TUI with a loopback
    fixture verified discovery, Stop trust, resume, plan transcript content
    and chooser ordering. Use a paid turn only for remaining live evidence
    and ask the maintainer separately first.
  - Hand the Plannotator, IPE and umputun source read to a Codex research task:
    hook event, outputs, Codex Stop extraction, limits.
- **P1 Shared plumbing**: `session_launch` (per-item idempotency, tests for a
  user `--settings`/`--plugin-dir`), catalog `env`, bundle writer and plugin
  layout, setting + toggle, `canopy ping`, conditional skill description,
  shorter note via SessionStart. Files: `src/programs.rs`, `src/skill.rs`,
  `src/skill/SKILL.md`, `defaults/programs.json`, `src/settings.rs`,
  `defaults/frame/settings/main.js`, `src/control.rs`, `src/main.rs`,
  `defaults/AGENTS.md`.
- **P2 Claude review**: `canopy hook plan`, `plan.review` request, pane review
  state, approval and Request changes helpers, `canopy edit`,
  missed-integration toast. Files: new `src/plan_review.rs`,
  `src/window/canvas_view/*`, `src/comments.rs`, `src/wire.rs`. Run
  ponytail-audit after this phase.
- **P3 Codex review**: gated on P0 trust results.
- **P4 Manual launches**: for an explicit local `bash` or `bash -i`, add an
  `--rcfile` that sources `~/.bashrc` and defines the functions. herdr-core
  0.1.22 can override the shell for an empty launch command and exposes no
  effective-shell query. Preserve that choice and leave core-selected Bash
  without a wrapper. Document gaps for remote and Windows terminals, absolute
  agent paths, `env`, and scripts.
- **Docs in each phase**: `docs/wiki/Agent-Setup.md`,
  `docs/wiki/File-and-Note-Panes.md`, a new wiki "Plan review" page plus
  `_Sidebar.md`, `src/skill/references/*`, harness notes,
  `docs/canopy/doc-owners.md` placement.
- **Tests**:
  - unit: `session_launch` idempotency and preservation; hook decision mapping
    (off, no socket, deny reason, passthrough, timeout); `<proposed_plan>`
    extraction (none, several, nested text); dedupe key; `canopy edit`
    fallthrough order
  - isolated E2E with `scripts/dev` on macOS and `scripts/sandbox` on Ubuntu
    GNOME Wayland, with a fake agent script that feeds hook JSON (no tokens)
  - one paid live round trip per agent after the maintainer approves
- **Checks**: `cargo test --locked` (with the shared `CARGO_TARGET_DIR`),
  `just test`; ponytail-review each phase; report ponytail-debt.

## 5b. Research gaps the Codex orchestrator must close first

This plan was cut short. Close these gaps, record each fact with its CLI
version and evidence type in `docs/canopy/harness-notes/`, then **polish this
plan** (change the design where the evidence says so, and note what changed)
before P1 starts.

Claude Code 2.1.332:
- G1 `--plugin-dir`: does it load `skills/canopy/SKILL.md` (listed as
  `canopy:canopy`?) and run `hooks/hooks.json` in interactive TUI mode, with no
  enablement step? Can a plugin carry `permissions.allow`? Are plugin hooks
  blocked by `disableAllHooks` or `allowManagedHooksOnly`?
- G2 Closed. Repeating `--settings` uses the last document in Claude
  2.1.332. Preserve the user's flag.
- G3 ExitPlanMode hook payload live: `plan`/`planFilePath` present? Does PreToolUse
  `deny` with a reason keep plan mode and show the model the reason? Does no
  output leave the "Ready to code?" chooser intact? What happens to a hook that
  blocks for minutes (UI state, Esc, 3600 s timeout)? PreToolUse vs
  PermissionRequest: which fires first, and does either fire when the person
  is in auto or bypass mode?
- G4 Ctrl+G with `VISUAL="<canopy> edit"`: confirm argv (plan path, `+line`?),
  the alternate screen, that it waits and rereads, and that an attached
  IDE/desktop client (`attachedClientCapabilities().editor`) overrides
  `VISUAL`. Find out which source gives the maintainer VS Code (the `code` fallback,
  `VISUAL`, or an IDE attachment) without reading his config: ask him.
- G5 Is `--append-system-prompt` still ignored on `--resume`/`--continue` in
  2.1.332? Does SessionStart `additionalContext` still reach the model?
- G6 Closed for print mode with a synthetic provider. The hook inherited
  `HC_TERMINAL_ID`, `HC_SOCKET` and PATH. The same running Claude session
  reached the new app through the app-home CLI link after restart.
- G7 The existing file watcher refreshes a plan pane after a write.
  Prefer the path in the review event over inferring it from the session slug.

Codex 0.172.0:
- G8 Closed. `--cd` selects the project skill root. `skills.config` does
  not discover an arbitrary path.
- G9 Closed for effective requests with a synthetic provider. The
  `developer_instructions` sentinel reached a resumed turn.
- G10 Closed for the nested override, normal trust UI and relaunch with
  the same declaration. Keep the hash inputs stable. Cross-path trust and
  managed policy were not exercised.
- G11 The installed TUI with a synthetic provider confirmed the transcript
  location, blocking in Plan Mode, the retry guard and chooser ordering.
  Direct approval through Stop is unavailable.
- G12 External editor: default key, confirm it edits only the composer draft,
  VISUAL/EDITOR order.

Canopy repo:
- G13 Is there any editable text surface (note pane?) that could serve Ctrl+G
  editing (decision 5)?
- G14 Exact control-socket request shape for adding `plan.review` (a blocking
  request and its reply), and how `canopy ping` can check that the window lists
  `$HC_TERMINAL_ID` read-only.
- G15 How `{canopy}` expands (absolute path to app binary or `<app home>/bin`)
  in dev vs installed builds.

Open source (hand to a Codex research task):
- G16 Plannotator: the Claude hook event, matcher, timeout and JSON outputs for
  approve and request changes; the Codex Stop-hook plan extraction and feedback
  path; installer merge logic; known limits. Also IPE's and the umputun gist's
  outputs. Pin commit SHAs.

Late research results (openai/codex `main` and reference source, not pinned):
- `skills.config` **only enables or disables** discovered skills by path or
  name; it cannot add one (`codex-rs/config/src/skills_config.rs`). G8 is now
  about finding any other session root, and it is likely there is none. Then
  Codex keeps the global skill with the conditional description.
- Codex session-flag hooks are read, but registered only when trusted. The
  hash covers event, matcher and the normalized handler (command, timeout,
  ...), not the source path (`codex-rs/hooks/src/engine/discovery.rs`). A
  fixed command string therefore keeps trust once given.
- Codex external editor: VISUAL, then EDITOR; it edits a temp copy of the
  composer draft (`tui/src/external_editor.rs`). "Implement this plan?" sends
  "Implement the plan." in Default mode (`plan_implementation.rs`).
- Plannotator (Claude): `PermissionRequest` matcher `ExitPlanMode`, timeout
  345600. It prefers `tool_input.planFilePath`. Plannotator (Codex): a Stop
  hook that reads the rollout transcript (Plan items, else `<proposed_plan>`),
  not `last_assistant_message`, and returns a Stop continuation reason.
  IPE: `PermissionRequest`, allow `{decision:{behavior:"allow"}}`, deny with
  `message`. G3/G11 must compare PreToolUse vs PermissionRequest and
  `last_assistant_message` vs rollout on the installed versions, and pin SHAs.

The [research results](../../harness-notes/session-integration.md) record
G1-G16 by CLI version and evidence type. The Codex TUI confirms Stop
registration and repeat-launch trust. Claude's effective-config probe
confirms that the last `--settings` document wins. Live model turns
require the maintainer’s approval.

## 6. Decisions

1. **Skill scope.** Move Claude's skill into the session plugin once
   discovery is verified. Remove only the global copy Canopy owns. Update
   the AGENTS.md "Our skill, automatic" rule. Keep Codex's global copy with
   the conditional description.
2. **Approval.** A click on **Approve** in the right-side plan viewer must
   approve the plan directly. The native terminal approval must also work.
   Verify both against each installed harness before shipping an approval
   action. The Claude docs describe `allow` with `updatedInput`. An
   Anthropic maintainer verified this reply with PermissionRequest on 2.1.233.
   [Claude hooks](https://code.claude.com/docs/en/hooks#tools-that-require-user-interaction)
   [Claude issue 74256](https://github.com/anthropics/claude-code/issues/74256)
3. **Codex hooks.** Use Codex's own trust prompt. The user's approval
   persists through Codex itself.
4. **Paid verification.** Obtain separate approval for each harness. Claude
   is limited to Claude Haiku 5.5 at low effort.
5. **Ctrl+G.** Reuse the plan pane's Source editor. Done releases Claude
   after a successful save. Record editing directly in Markdown Preview
   as a follow-up in the PR, outside this change.
6. **Docked plan layout.** A selected plan tab uses the full panel body
   like a docked browser tab. Keep the plan controls and hide the file
   tree. Switching back to Files restores the user's tree preference.

## Verification (end to end)

`cargo build --locked`, then `scripts/dev`. Use a fake supported hook event
from a terminal in the isolated core. Assert that the dock selects the plan
without a file tree, its text matches the fixture, and the originating
terminal is its review target. Do this before any manual pane command.
Exercise the review reply, window close and setting-off paths. Check the
chosen editor behavior.
Repeat on Ubuntu GNOME Wayland with `scripts/sandbox`.

Use an approved live model turn only for harness behavior the fake event
cannot establish. Claude verification requires the installed CLI to select
Claude Haiku 5.5 at low effort. Codex verification requires separate approval.

## Execution after approval

Shared plumbing and Claude review can proceed on the verified contracts.
Resolve the Codex approval decision before implementing P3. Integrate on
`integration/session-integration` from `main`, with one `feat/` branch and
worktree per implementation task and a shared `CARGO_TARGET_DIR`. The
orchestrator owns plan, harness notes, wiki and agent-facing documentation.
Ask the maintainer before pushing or opening a pull request.
