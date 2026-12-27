# Session integration research

2026-11-30. Isolated CLI probes used Claude Code **2.1.332** and Codex CLI
**0.172.0**. The Canopy baseline used an isolated Canopy **0.1.6** debug build
and herdr-core **0.1.22** on macOS. No authenticated turns or daily
configuration were used. Interactive behavior has its own verification gates.

## Claude Code 2.1.332

- **G1 (isolated validator, help, current docs).** A temporary bundle passed
  structural parsing in `claude plugin validate --strict`, which listed the
  skill as `canopy:canopy` and reported the SessionStart command. Strict
  validation also reported missing quality metadata and assets. Help describes
  `--plugin-dir` as repeatable and scoped to a session. An isolated interactive
  launch logged loading the inline plugin, reading its `hooks.json` and
  registering its one hook. Startup then failed to resolve Anthropic's API
  host before the SessionStart command ran. A later scratch interactive
  launch with a loopback provider accepted the disposable workspace in the
  normal trust prompt and ran the plugin's SessionStart command before any
  prompt. The TUI debug log showed one plugin skill loaded after workspace
  trust. The validator listed no plugin permissions component. Current docs
  say `disableAllHooks` blocks
  non-managed hooks and `allowManagedHooksOnly` blocks ordinary plugin hooks,
  with an exception for force-enabled managed plugins.
  [Plugins](https://code.claude.com/docs/en/plugins/overview)
  [Hooks](https://code.claude.com/docs/en/hooks)
- **G2 (isolated CLI effective-config probe).** Ran
  `claude --settings A.json --settings B.json auto-mode config` and the
  reverse order, then compared each output with single-flag controls. Each
  scratch file set a different `autoMode.allow` sentinel and a distinct
  other key (`soft_deny` or `hard_deny`). Each two-flag output matched its
  last file's single-flag output byte for byte. The earlier file's disjoint
  key was discarded along with its conflicting value.
- **G1/G2/G6 (isolated print mode, synthetic Messages provider).** Ran
  `claude --print --output-format stream-json --verbose --include-hook-events`
  with the session plugin and two settings files. The `system/init` event
  listed `canopy:canopy` and plugin source `canopy@inline`. The plugin's
  SessionStart command ran and received the probe's `HC_TERMINAL_ID`,
  `HC_SOCKET` and PATH. The second settings file's hook ran, and its
  environment sentinel reached the plugin hook. The first file's hook and
  sentinel were absent. The provider was a local fixture. These checks
  establish print-mode behavior. See the restart probe below for evidence
  from a real Canopy terminal.
- **G3 (current docs).** ExitPlanMode documents `plan` and `planFilePath`.
  PreToolUse supports `deny` with a reason shown to Claude. The docs
  require `updatedInput` with an allow decision for ExitPlanMode. An
  Anthropic maintainer confirmed on 2.1.233 that echoing the original
  `tool_input` in the PermissionRequest decision lets explicit approval
  proceed. The interactive 2.1.332 payload, revision after deny, chooser
  passthrough, blocking UI, Esc, timeout and event ordering remain open.
  [Hooks](https://code.claude.com/docs/en/hooks)
  [Maintainer reproduction](https://github.com/anthropics/claude-code/issues/74256)
- **G3 (isolated interactive TUI, synthetic Messages provider).** The
  first fixture response called `ToolSearch` with
  `select:ExitPlanMode`. The second called the discovered
  `ExitPlanMode` with empty tool input and a scratch plan on disk. The
  installed CLI emitted PreToolUse and then PermissionRequest with
  `permission_mode: "plan"` and the exact plan text and absolute path
  injected into `tool_input`. The hooks returned no output and the
  native **Ready to code?** chooser displayed the correct text.
  In a separate run, the chooser was visible while PermissionRequest
  waited. Returning `decision.behavior: "allow"` with the original
  `tool_input` as `updatedInput` approved it and continued the turn
  without a terminal key. The next request contained Claude's plan
  approval result.
  In another run, selecting **Yes, manually approve edits** in the
  terminal while the hook was held also produced that approval result.
  The hook was never released with an allow response. Returning
  `decision.behavior: "deny"` with a `message` sent that feedback to
  the next request and left Plan Mode active.
- **G4 (isolated interactive TUI, synthetic Messages provider and installed
  binary).** `hc keys t2 ctrl+g` from the native plan chooser invoked the
  scratch `VISUAL` executable with the same absolute `planFilePath`
  from the hook as its sole argument. The chooser displayed the edit
  after the executable returned. Attached IDE precedence remains binary
  evidence. The probe used no real editor configuration.
- **G5 (isolated print mode, synthetic Messages provider).** A saved
  session was resumed with a different `--append-system-prompt` sentinel.
  The old sentinel remained and the new one did not appear in the
  request. A separate `SessionStart.additionalContext` sentinel for the
  resume event reached the resumed request. This verifies the delivery
  mechanism on 2.1.332 without an authenticated model turn.
- **G6 (Canopy source and isolated runtime).** See the plugin probe above
  and the macOS restart probe below for inherited variables and socket
  reachability. G15 records why to use an explicit app CLI path.
- **G7 (installed binary and current docs).** The embedded schema gives
  `~/.claude/plans/` as the default and resolves custom relative paths
  from the project root. Older 2.1.322 evidence located plans by session slug.
  The 2.1.332 session-to-slug mapping still needs an observation if a
  feature uses it. Canopy's existing plan view refreshes from the file
  watcher, so preview updates do not depend on which hooks native writes emit.
  [Settings](https://code.claude.com/docs/en/settings)
  [Hooks](https://code.claude.com/docs/en/hooks)
- **Paid verification prerequisite (installed CLI and Anthropic docs).**
  The installed binary contains the exact model ID `claude-haiku-5-5`.
  An isolated print-mode run with `--model claude-haiku-5-5 --effort low`
  sent that model and `output_config.effort: "low"` to a loopback
  Messages fixture. Anthropic documents the fixed model ID for Claude Code
  and the model's effort support. The probe used no real service and did
  not verify account access.
  [Claude Code model selection](https://support.claude.com/en/articles/11940350-claude-code-model-configuration)
  [Model effort support](https://platform.claude.com/docs/en/models/haiku-5-5/overview)

## Codex CLI 0.172.0

- **G8 (isolated probe, help, release source).** An arbitrary skill path
  supplied with `skills.config` did not appear in `debug prompt-input`.
  With an isolated `HOME` and `CODEX_HOME`, the global option
  `codex --cd <project> debug prompt-input` included a sentinel skill in the
  project's `.agents/skills`. Adding an external path via
  `-c 'skills.config=[{path="<scratch>/extra-skill",enabled=true}]'` still
  showed the project skill and omitted the external one. The release source
  configures discovered skills. Launch help has no `--plugin-dir`.
  [Release source](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/config/src/skills_config.rs)
- **G9 (isolated debug and interactive TUI, synthetic Responses provider).**
  A sentinel passed through `-c developer_instructions=...` appeared in
  `debug prompt-input` and in the original turn to the loopback fixture.
  It was present after `codex resume <id>` both with and without the
  explicit override. This establishes that the instruction reached the
  resumed request. It does not identify whether the CLI restored context
  or reapplied a stored override.
- **G10 (isolated interactive TUI and release source).** With a disposable
  `HOME` and `CODEX_HOME`, a custom Responses provider at the unused
  `http://127.0.0.1:9/v1` endpoint allowed the normal UI to open without
  a login or a model turn. Launching with
  `-c 'hooks.Stop=[{hooks=[{type="command",command="/usr/bin/true"}]}]'`
  showed **Hooks need review**. The `/hooks` detail named Stop, source
  `/<session-flags>/config.toml`, sync mode and a 600-second timeout. It
  showed one installed hook and zero active hooks before approval. Selecting
  the UI's trust action made it active and wrote `trusted_hash` under
  `hooks.state."/<session-flags>/config.toml:stop:0:0"` in the scratch home.
  The same declaration stayed active on relaunch. No Stop event ran.
  Release source hashes the normalized event, matcher and handler
  definition. Keep those fields stable. Managed policy and moving the
  hook executable to another path remain unverified.
  [Override schema](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/protocol/src/hooks.rs)
  [Release source](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/hooks/src/engine/discovery.rs)
- **G10/G11 (isolated interactive TUI, synthetic Responses provider).** A
  fixture on loopback returned a fixed assistant text response. The trusted
  sync Stop hook logged that text in `last_assistant_message` and
  `stop_hook_active: false`. Its `{"decision":"block","reason":"…"}` reply
  displayed the reason in the terminal and triggered another request to
  the fixture, after which Stop saw `stop_hook_active: true` and returned
  `{}`. `codex resume <id>` with the same provider and Stop settings
  retained trust and ran the hook again. This used ordinary text in Default
  mode.
- **G11 (isolated interactive Plan Mode, synthetic Responses provider and
  release source).** Entered `/plan` and supplied a fixed
  `<proposed_plan>` response over loopback. Codex rendered a Proposed Plan
  item. Both Plan Mode Stop inputs had `last_assistant_message: null`.
  The hook's populated `transcript_path` already contained the current
  tagged assistant message before the first reply. In that rollout the plan
  was a completed assistant message with a `<proposed_plan>` block. A task
  start marked the turn. A block with a reason continued the same Plan Mode
  turn and withheld the chooser. The follow-up Stop
  had `stop_hook_active: true`. Only after its `{}` reply did
  **Implement this plan?** appear. Approving in the native chooser changed
  to Default and sent `Implement the plan.`. The installed release's Stop
  contract can block and continue, stop, or pass through. It has no direct
  approval response. No real model generated the fixture plan.
  [Stop output source](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/hooks/src/events/stop.rs)
  [Chooser source](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/tui/src/chatwidget/plan_implementation.rs)
- **G12 (prior source evidence).** The external editor uses VISUAL then EDITOR
  and edits a temporary composer draft. Default binding and behavior were
  not exercised on 0.172.0. Keep the integration off this editor path.
  [Editor source](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/tui/src/external_editor.rs)

## Canopy source

- **G13.** A plan pane already supports editable Markdown Source mode
  (`src/window/canvas_view/file_view.rs:75-98,224-243`). The Files mod
  autosaves with original-content conflict checks
  (`defaults/mods/files/main.js:390-402,434-465`). Ctrl+G still needs a Done
  acknowledgment that waits for a successful save before returning.
- **G14.** The socket exchanges one newline-delimited JSON request and reply
  (`src/control.rs:40-59`). The proposed review command can use the existing
  action envelope and held reply (`src/window.rs:4217-4229`). Its wait needs
  a dedicated bound because the socket currently waits 5 seconds normally
  or 30 for listed commands. Ping should ask the window for exact membership
  in its live terminal inventory (`src/window.rs:467,2176,2323-2331`).
  The serialized `ls` layout omits parked terminals.

- **G15.** The generated shells expand `{canopy}` from `current_exe()`
  (`src/programs.rs:130-145,186-189`). The dev launcher uses
  `target/debug/canopy` (`scripts/dev:27`). The app-home `bin/canopy`
  link on PATH is installed separately (`src/core_bin.rs:53-76`).
  See the macOS restart probe for observed path precedence.

### Automatic plan opening baseline

**Canopy 0.1.6 and herdr-core 0.1.22 (isolated macOS app and core, synthetic
Claude 2.1.332 event shape).** Opened a scratch space and a second terminal
with `canopy do space.new --folder <project>` and
`canopy do terminal.open --folder <project> --argv '["/bin/bash","--noprofile","--norc"]'`.
Used `hc send t2` to run `canopy hook plan <event.json` in that terminal with
a fake `PreToolUse`/`ExitPlanMode` payload carrying `tool_input.plan` and
`tool_input.planFilePath`. The core supplied `HC_TERMINAL_ID=t2`. The hook
exited 0 with empty stdout and stderr, and neither `canopy status` nor
`canopy ls` showed the fixture path. A direct `canopy do plan.review` to the
same app socket returned an unknown-command error.

The checked-out hook dispatch falls through to `subs::hook`, which handles
sub-agent bookkeeping (`src/main.rs:120-126`, `src/subs.rs`). A separate
positive control after the fake event ran
`canopy do canvas.pane_new --kind plan --path <plan> --opener t2 --wire t2`.
It opened a Files panel plan tab and reported a successful wire.
`canopy pane read p1` returned the fixture text, and `canopy shot` showed the
docked `review.md` tab. This confirms the shared baseline can open that plan
once it reaches the dock opener. The earlier implementation was not found
in the local checkouts, refs, reflog, or tested binary.

**Canopy 0.1.6 development build and herdr-core 0.1.22 (isolated macOS
processes, synthetic Claude Code 2.1.332 event).** From `t2`, ran
`canopy hook plan claude <event.json` with the supported `PermissionRequest`
for `ExitPlanMode`. The app wrote a `role: "plan"` tab with `opener: "t2"`
and the fixture path. `canopy pane read p1` returned the fixture text.
The hook was still waiting when the plan appeared. `canopy do panel.close`
released it with exit 0 and empty stdout. This check used no manual pane
command. The GPUI socket regression also asserts that the app selects the
plan and renders the expected Markdown. A separate GPUI check verifies
that selecting a plan hides the tree without changing the Files preference.

**Canopy 0.1.6 and herdr-core 0.1.22 (isolated macOS app restart, G6/G15).**
From the same running terminal, recorded `HC_TERMINAL_ID`, `HC_SOCKET`,
`HERDR_APP_HOME` and `command -v canopy`, then ran `canopy status`.
All four values stayed stable across an app-only restart. The command
exited 0 before restart, 2 with connection refused while the app was down,
and 0 after restart. The app-home link pointed to the scratch debug
executable, but `command -v canopy` selected the CLI in the core binary's
directory first. `core_bin::use_core` prepends that directory after
`put_cli_on_path`, and the bare CLI can hand off to the app-home link
(`src/main.rs:172,188`, `src/core_bin.rs:40-101`). This explains why relying
only on PATH ordering does not pin the hook to the owning app. The private
core inherited the explicitly exported `HERDR_APP_HOME`.

**Claude Code 2.1.332, Canopy 0.1.6 and herdr-core 0.1.22 (isolated macOS
restart, print mode with synthetic Messages provider).** In a private core
terminal, kept one `claude --print --input-format stream-json` process open
and sent one fixture prompt before closing the scratch window, one while
it was down, and one after relaunch. Its SessionStart and UserPromptSubmit
hooks inherited the terminal address, core socket and PATH. The hook called
`"$HERDR_APP_HOME/bin/canopy" status` and got exit codes 0, 2 and 0 across
the three stages. The Claude session ID stayed the same. Its startup
output listed the inline plugin skill. The local server confirmed the
exact Haiku model and low effort on all three requests. This verifies
reconnection for the installed hook runtime. The plan review hook does
not exist in the tested Canopy build.

**Canopy 0.1.6 (isolated macOS screenshot and source, G7).** With the
fixture plan open in the Files panel, replaced it on disk with
`mv review.md.new review.md`. The next screenshot showed the revised heading
and body in the same tab without another command to open or refresh it. The
shared Markdown preview updates from filesystem events
(`src/window/canvas_view.rs:2115-2231`).

## G16. Current CLI handoff probes

- **Claude Code 2.1.332 (isolated core terminal and synthetic Messages
  provider).** Set `CLAUDE_CONFIG_DIR` to a disposable directory with
  `plansDirectory` configured. Plan Mode wrote a Markdown plan under that
  directory. The TUI footer displayed `ctrl+g to edit in Canopy` and the
  plan's absolute path. With `VISUAL='canopy edit'` and a mock `canopy`
  executable first on PATH, Ctrl+G invoked `canopy edit <plan-path>` and the
  mock changed that exact file. In a second run, Escape dismissed the native
  ExitPlanMode chooser and returned to the prompt while preserving the plan
  file on disk. Running exact `/plan open` with no argument then invoked the
  mock `canopy edit <plan-path>` through `VISUAL` and edited the same file.
  `/plan open <absolute-path>` instead replied `Already in plan mode.` and did
  not invoke the editor. These results are specific to the installed 2.1.332
  CLI. No authenticated or paid model session was used.
- **Codex CLI 0.172.0 (isolated CODEX_HOME, project and synthetic Responses
  provider).** Installed one inline Stop command in user `config.toml`, one
  in project `.codex/config.toml`, and a third with session `-c`. In Plan
  Mode, all three ran on the actual Stop event. The session command was
  `canopy hook plan codex`. The event had valid `session_id`, `turn_id`,
  `transcript_path`, `hook_event_name: "Stop"`,
  `stop_hook_active: false`, and `last_assistant_message: null`. The JSONL
  transcript contained a matching `task_started` turn followed by an
  assistant `response_item` with `<proposed_plan>`. This confirms that current
  Plan Mode proposals must be read from the current turn in the transcript.
  All model responses came from the local fixture; no paid model session was
  used.

## G17. Reference implementations

- **Plannotator (pinned source).** Claude uses `PermissionRequest` with
  `ExitPlanMode` and a 345600-second timeout. Replies wrap the decision in
  `hookSpecificOutput` with `hookEventName: "PermissionRequest"`. Approve
  sends `behavior: "allow"` and echoes `tool_input` as `updatedInput`, with
  optional session permission updates. Request Changes sends
  `behavior: "deny"` and a feedback `message`. Codex Stop replies with
  `{}` for approval or `{"decision":"block","reason":...}` for changes.
  It reads the current event transcript, using the thread rollout only when
  the transcript path is absent. Within the current turn it prefers completed
  Plan items, then assistant messages with a nonempty `<proposed_plan>`.
  With `stop_hook_active`, it looks for a plan after the latest hook prompt
  and suppresses unchanged plans. It avoids older-rollout fallback because
  stale plans can reopen. The installer uses Node to merge an existing Codex
  hooks file, or leaves it alone and prints manual setup. It preserves Claude
  marketplace hook files except for recognized legacy repairs. Automatic
  Codex hook setup covers macOS, Linux and WSL. The public guide describes
  next-turn Inbox replies on Codex 0.149+ and one-shot exec ending before a reply.
  [Handler](https://github.com/backnotprop/plannotator/blob/d74c289d890f0af5db70a1b064cd8aec8df7a753/apps/hook/server/index.ts)
  [Extractor](https://github.com/backnotprop/plannotator/blob/d74c289d890f0af5db70a1b064cd8aec8df7a753/apps/hook/server/codex-session.ts)
  [Installer](https://github.com/backnotprop/plannotator/blob/d74c289d890f0af5db70a1b064cd8aec8df7a753/scripts/install.sh)
  [Codex guide](https://plannotator.ai/inbox/agents/codex/)
- **IPE (pinned README and installer).** Uses `PermissionRequest` with
  `ExitPlanMode` and a 345600-second timeout. Request Changes sends inline
  and general comments. Its installer replaces IPE hook entries and falls
  back to an empty object when settings JSON is malformed. Exact handler
  JSON remains unverified at this revision.
  [README](https://github.com/EduardMaghakyan/ipe/blob/94845d815a20126c5f8edd2e05bf0fc8e337716e/README.md)
  [Installer](https://github.com/EduardMaghakyan/ipe/blob/94845d815a20126c5f8edd2e05bf0fc8e337716e/install.sh)
- **Umputun (gist source, one revision listed).** The PreToolUse hook
  matches ExitPlanMode, reads `tool_input.plan` and opens an editor in a
  Kitty overlay. It returns `hookSpecificOutput` with
  `hookEventName: "PreToolUse"`. Edits return `permissionDecision: "deny"`
  with a unified diff in `permissionDecisionReason`. No edits or missing
  Kitty returns `"ask"` so the native chooser still appears.
  [Hook source](https://gist.github.com/umputun/acab5de55bbe9babe0fc6ae06f0bdbc8)

Canopy hashes the plan file bytes at hook time because `tool_input.plan` is not guaranteed byte-identical to `planFilePath`. CLI byte-identity: not verified against the installed CLI.


## Wired panes and development services

Installed help was checked for Codex CLI 0.174.0, Claude Code 2.1.332 and
herdr-core 0.1.23. Codex lists session config overrides and hook trust
controls. Claude Code lists session plugins. The installed `hc run --help`
lists argv, `--bg`, `--cwd` and the current caller as the default parent.

The shell hook sends the same `PreToolUse` denial with a retry command to
both harnesses. The retry is a regular tool call and keeps the harness's
approval flow. Codex applies the injected hook after the person trusts its
definition in `/hooks`. No hook trust override is injected.
[Codex hooks](https://learn.chatgpt.com/docs/hooks#pretooluse)
[Claude Code hooks](https://code.claude.com/docs/en/hooks#pretooluse)

A loopback model fixture exercised these events on both installed harnesses
with disposable configuration. The next model request received the ID of a
manually wired simulator. A synthetic Bash call to `npm run dev` was denied
before the stub executable ran, and the denial told the model to retry in a
wired terminal. The Codex fixture used its one-invocation hook trust override
and Claude loaded the same handlers through session settings. Neither test
used credentials or a paid model.

## Environment-carried integration (2026-12-14)

Probes used Claude Code **2.1.345** and Codex CLI **0.177.3** with scratch
config homes, a dead loopback API address and no model turn.

- **Claude Code 2.1.345, `CLAUDE_CODE_PLUGIN_DIRS`.** With only this variable
  set to the session bundle (no `--plugin-dir`), `--print --output-format
  stream-json --verbose --include-hook-events` listed `canopy@inline` in
  `system/init.plugins` and `canopy:canopy` in its skills, and ran the
  plugin's SessionStart and UserPromptSubmit hooks. Documented: "each loaded
  the way a `--plugin-dir` flag loads it".
  [Environment variables](https://code.claude.com/docs/en/env-vars)
- **Claude Code 2.1.345, variable and flag together.** Setting the variable
  and passing `--plugin-dir` for the same folder listed the plugin once and
  ran each hook once.
- **Claude Code 2.1.345, subcommands.** `claude --plugin-dir X --settings Y
  remote-control` refuses to start ("`--settings` before `remote-control` is
  not carried over"). With only the variable set, `claude remote-control
  --help` runs. This is why Canopy no longer adds arguments to typed commands.
- **Claude Code 2.1.345, plugin settings.** The plugin reference lists no
  plugin-root `settings.json`, so the status line and the `canopy wire`
  permission stay in `--settings` on sessions Canopy starts. The usage
  feature installs its status line in the user's Claude settings separately.
- **Codex CLI 0.177.3, `-c`.** Help now marks `-c` "Deprecated. Override a
  legacy configuration key." `-c developer_instructions=...` still reached
  `codex debug prompt-input`, and `-c hooks.Stop=[...]` parsed without error.
  `--dangerously-bypass-hook-trust` is accepted as a root option ("Run enabled
  hooks without requiring persisted hook trust for this invocation").
- **Codex CLI 0.177.3, hook trust.** Docs: "new or changed hooks are marked
  for review and skipped until trusted". The user's config held trusted
  hashes for `/<session-flags>/config.toml` hooks, so a change in hook text
  silently disables them again. Hook commands now run the app-home link
  `<app home>/bin/canopy`, whose path does not change across updates.
  [Codex hooks](https://learn.chatgpt.com/docs/hooks)
- **Codex CLI 0.177.3, no environment hook.** Only `CODEX_HOME` relocates the
  whole config; no variable adds hooks or config overrides. A typed `codex`
  therefore gets the global skill but not Canopy's hooks.
- **Claude Code 2.1.358, plan mode before approval.** `claude -p
  --permission-mode plan` with a throwaway config and a local endpoint that
  refuses every request: the UserPromptSubmit hook input carries
  `permission_mode: "plan"`, SessionStart's does not. So a hook can tell that a
  session is planning before ExitPlanMode asks. Not checked: the interactive
  TUI, switching modes mid-session, and the hooks around writing the plan file.
