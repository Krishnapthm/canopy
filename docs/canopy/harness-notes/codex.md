# Codex: verified behavior

Each section names the version it was checked against.

## Live checks for Wire, 2026-11-13 (0.167.2, gpt-6-luna low, scratch core, hc 0.1.20)

Launched through `hc run` in a separate core with `env -i`, per-run `-c` overrides only
(project trust, hooks, approvals), so `~/.codex/config.toml` was never written.

- **Hooks can be passed per session - verified.**
  `-c 'hooks.SessionStart=[{hooks=[{type="command",command="..."}]}]'` is accepted.
- **New hooks need the person's trust - verified.** On start the TUI shows "Hooks need
  review: 2 hooks are new or changed", with Review, Trust all, or Continue without
  trusting (hooks will not run). Trust is stored as `hooks.state.<key>.trusted_hash` in
  `config.toml` (binary strings), so it persists, but only by writing the person's config.
  `--dangerously-bypass-hook-trust` runs all enabled hooks for one launch without review.
- **Hook context does not reach the model - verified, fails.** `SessionStart`
  (`source: "startup"`, and `"resume"` after `codex resume <id>`) and `UserPromptSubmit`
  ran, and their output (JSON `additionalContext` or plain stdout) was stored in the
  rollout as a developer message (`hooks.additional_context`). Asked five ways, fresh and
  resumed, the model answered NONE/UNKNOWN every time. So Codex gets the static note and
  the pull path (`canopy wire`) only, no hooks.
- **Typed line while idle - verified.** A `<wire ...>` line is taken as a prompt and
  answered.
- **Typed line mid-turn steers, it does not queue - verified.** Sent 9 s into a 25 s
  command: Codex added it to the running turn as a user message after the current tool
  call yielded; the command kept running and finished. `hc send` returned `working`.
  Unlike Claude, the line enters the current turn, so Codex is not a `"wire": "queue"`
  CLI.
- **Typed line during a dialog is refused - verified.** With an approval dialog up, core
  status was `blocked` (`kind: permission`) and `hc send` exited 9: "typing would
  answer its dialog".
- **Allow rule for one prefix - verified.** `~/.codex/rules/*.rules` with
  `prefix_rule(pattern=["canopy", "wire"], decision="allow")` matches
  `canopy wire tell x "hi"` and not `canopy wired` (`codex execpolicy check`). Rules live
  in the person's Codex home; there is no per-launch flag, so Canopy cannot add one. The
  approval dialog's "don't ask again for commands that start with" option writes the
  same kind of rule.
- `codex queue --thread <id> --message <text>` exists (help); needs the daemon.
- Feature flags: `hooks` stable; `agent_message_board` and `wake_on_agent_messages`
  under development, off.

Not checked: whether `canopy wire` (app home and core socket outside the workspace)
runs inside Codex's `workspace-write` sandbox without escalation.

## Agent teams, 2026-11-13 (0.169.0)

- **Turn-end payload exists - binary strings only, not run.** The binary ships
  `legacy_notify` with `agent-turn-complete`, `thread-id`, `turn-id`, `cwd`, `client`,
  `input-messages`, `last-assistant-message`, and a `stop` hook event with
  `last_assistant_message`. Canopy does not use either yet: `-c notify=[...]` replaces the
  person's own `notify` (this machine's config uses it for another tool's `turn-ended`),
  and hooks need the person's trust (see above). So a Codex child's idle line comes from
  the app and ends `canopy wire read <t>`.
- **`canopy wire tell` from Codex - verified, dev home only.** With the person's
  `sandbox_mode = "workspace-write"` and `approval_policy = "never"`, a spawned Codex ran
  `canopy wire tell t1 "hi from nova"` and it was delivered. The dev app home and core
  socket sit under `$TMPDIR`, which the sandbox allows; a real `~/.config/canopy` home is
  not checked.
- A Codex child's status goes `working` then `idle` in the core, which the app's
  fallback idle line relies on - verified.

## Global skills, 2026-11-17 (0.169.0)

- **Codex reads skills from both `$CODEX_HOME/skills` and `~/.agents/skills` - verified,
  isolated `HOME` and `CODEX_HOME`, no model call.** With a test `SKILL.md` (`name`,
  `description` frontmatter) in each, `codex debug prompt-input "hi"` listed both under
  "Available skills" with aliased roots `r0` (`$CODEX_HOME/skills`) and `r1`
  (`~/.agents/skills`). Canopy writes `~/.agents/skills/canopy/SKILL.md`, which does not
  depend on `CODEX_HOME` and is the shared folder other harnesses may read too.

## Terminal notifications, 2026-11-24 (0.171.0)

The installed executable contains `tui.notifications`,
`tui.notification_method` variants `auto`, `osc9`, `osc777` and `bel`, and
`tui.notification_condition` variants `unfocused` and `always`. Enable
`tui.notifications` and choose `osc9` or `osc777` explicitly to check message
capture in Canopy. `tui.notification_condition = "always"` removes the
terminal-focus condition when checking. The top-level `notify` setting runs a
command and is separate from terminal notifications.

Checked with `codex --version` and the installed binary's strings. Live PTY
output and this version's automatic method selection were not exercised.

## Usage schema, 2026-11-24 (0.171.0)

`codex app-server generate-json-schema --out <scratch>` generated the local protocol schema without starting an app server. It describes `account/rateLimits/read` with a `rateLimits` response containing optional `primary` and `secondary` windows. Each window has `usedPercent`, optional `windowDurationMins`, and optional integer `resetsAt`. The schema also describes optional `rateLimitsByLimitId` buckets. No authenticated request was made, so available accounts and actual response values remain unverified.

An isolated `codex app-server --stdio` with empty `HOME` and `CODEX_HOME` accepted `initialize` and returned an error to `account/rateLimits/read` without sign-in. No agent turn or authenticated request was made.

## Automatic approval review, 2026-11-28

Codex CLI 0.172.0 documents `--approve-for-me` in CLI help. It routes approval
requests through automatic review with the workspace-write sandbox.

## Plan review hook plumbing (codex-cli 0.172.0)

An isolated synthetic-provider TUI fixture confirmed the installed Stop hook
contract: Plan Mode sends `session_id`, `turn_id` and `transcript_path`; the
current turn's completed assistant transcript entry contains the
`<proposed_plan>` text even when `last_assistant_message` is null. A Stop
reply of `{"decision":"block","reason":"..."}` keeps Plan Mode open and
shows the reason. An empty object passes through to Codex's own
**Implement this plan?** chooser. Stop does not provide a direct approval
reply. The fixture used no real model response or paid session.

Codex `--help` documents per-invocation `-c key=value` overrides and
`--enable <FEATURE>`. Canopy uses them to declare a Stop handler for one
session. Codex asks the person to review and trust this hook; Canopy does not
bypass that prompt or write Codex configuration. Trust survives relaunch when
the event, matcher and handler declaration stay unchanged.

Canopy's parser and snapshot behavior are covered by a synthetic transcript
fixture: it selects only the proposal after the matching `task_started` event,
writes a mode-0600 Markdown snapshot under the app home, and skips an identical
proposal on a repeated Stop event. No live Codex TUI, trust prompt, or review
window was started for this source change.

## No per-command allow flag, 2026-12-21 (codex-cli 0.177.3)

`codex --help` and `codex exec --help` list `--sandbox`, an automatic-review approval switch, a
full approval bypass and `--ignore-rules`, but no flag that pre-allows one command such as
`canopy pane`. Per-command rules live in the user's execpolicy `.rules` files, which Canopy never
writes. Canopy therefore pre-allows nothing for Codex helpers; a Codex helper may ask the person
before a `canopy pane` or `canopy verify` command. Checked against `--help` only.

## Model of an interactive session, 2026-12-24 (codex-cli 0.177.3)

`codex --help` documents `-m, --model <MODEL>`. `programs.json` gives codex the `model` entry
`--model {model}`, which `delegate` and `canopy spawn` add to a helper's command line. Checked
against `--help` only; no session was started.

## Which window a command came from, 2026-12-30 (codex-cli 0.180.0)

Tried live with short turns on gpt-6-luna: two windows in one folder, each running one shell command.

- `codex` typed plainly joins the shared app-server daemon. Both windows' commands ran as children of the
  daemon, with no window in their process tree, and both carried the same old `HC_TERMINAL_ID`, the one the
  daemon was started with. Neither the process nor its environment says which window asked.
- `codex --no-daemon` runs commands under its own window, with the right `HC_TERMINAL_ID`. So did a start
  with `-c` overrides and no `--no-daemon`.
- Each session has its own `CODEX_THREAD_ID` in both modes. The window prints no session id on exit, so a
  terminal cannot be matched to a session for sure.
