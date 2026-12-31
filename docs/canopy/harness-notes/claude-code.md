# Claude Code: verified behavior

Each section names the version it was checked against.

## Live checks for Wire, 2026-11-13 (2.1.322, Haiku, scratch core, hc 0.1.20)

Launched as `claude --model haiku --setting-sources '' --strict-mcp-config --settings <file>`
through `hc run` in a separate core session, with hooks that log their payload and print
`hookSpecificOutput.additionalContext`. Clean environment (`env -i`); a launch that inherits
another Claude session's `CLAUDE_CODE_*` variables turns transcript saving off.

1. **Hook context reaches the model - verified.** `SessionStart` and `UserPromptSubmit`
   `additionalContext` were both quoted back by the model on a fresh start.
2. **Resume gets fresh hook context - verified.** After `--resume <id>` with a changed
   marker the model saw the new value; `SessionStart` payload has `source: "resume"`
   (`"startup"` on a new session).
3. **A system prompt passed on resume is ignored - verified.** `--append-system-prompt`
   added on the resumed launch was not visible to the model. Dynamic facts must come
   from hooks or commands, never the launch note.
4. **Typed line while idle - verified.** `hc send <t> '<wire from=... kind="ask">...</wire>'`
   is taken as a prompt and answered. The model answered in its reply, as it had not been
   told about `canopy wire reply`.
5. **Typed line mid-turn is queued, not an interrupt - verified.** Sent 9 s into a 25 s
   tool call: the TUI showed it as a queued message ("Press up to edit queued messages",
   "ctrl+enter to send now"), the running tool finished, then the model handled both.
   `hc send` returned `status: "working"`.
6. **Core status works without any installed integration - verified.** `hc get` showed
   `status.state` `working` then `done`, with `app: "claude-code"`.
7. **Sub-agent hook payloads - verified.** `SubagentStart`: `agent_id`, `agent_type`,
   `session_id`, `transcript_path`, `cwd`, `prompt_id`; no description. `SubagentStop`
   adds `agent_transcript_path`, `last_assistant_message` and `background_tasks`
   (id, description, agent_type). Resuming a finished sub-agent fires `SubagentStart`
   again with the same `agent_id`.
8. **A parent relays to a finished sub-agent - verified.** Asked to pass a message to
   "the same sub-agent", the parent used `SendMessage`; the sub-agent resumed and
   answered with its earlier context.
9. **Standalone `sleep` is refused by the Bash tool** in this version; use another
   long command when a test needs a long turn.

10. **Typed line during a permission dialog is refused - verified.** With a Bash
    approval up, core status was `blocked` (`kind: permission`, `msg: "approve Bash:
    ..."`) and `hc send` exited 9: "typing would answer its dialog". Needs `USER` in the
    `env -i` launch, or Claude reports "Not logged in".

Not checked: the live pill repro in the app (folded into the phase 1 hand check).

## Live checks for agent teams, 2026-11-13 (2.1.322, Haiku, dev app, hc 0.1.20)

- **`Stop` hook carries the last answer - verified.** A `Stop` command hook got
  `last_assistant_message` on stdin ("Hello there, friend!" for "Say hi in five
  words."); `canopy hook idle` turned it into the parent's idle line.
- **A plain header line is read as a peer message - verified.** `Message from "Claude Code"
  (#1, reply with: canopy wire reply 1 "...")` plus the body: the receiver answered with
  `canopy wire reply 1 "4"` and the sender got the reply as a new turn.
- **An inherited Claude Code environment hides status - verified.** A core started from
  inside a Claude Code session passes `CLAUDE_CODE_*` (including
  `CLAUDE_CODE_DISABLE_TERMINAL_TITLE`) to agents: hc then reports no status (`null`) for
  them, even mid-turn. Start dev cores with `env -i HOME USER SHELL LANG TERM PATH`.
- **The inherited environment includes the parent session's secrets - verified
  2026-11-16 (2.1.322, dev app, hc 0.1.20).** A dev window launched from a Claude Code
  desktop session gave its agents `CLAUDE_CODE_CHILD_SESSION=1` (Claude then shows
  "Transcript saving is off - inherited CLAUDE_CODE_CHILD_SESSION marker"),
  `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1`, the parent's `CLAUDE_CODE_SESSION_ID` and
  `CLAUDE_CODE_MESSAGING_TOKEN`. `hc get` showed `status: null` for both live agents.
  `scripts/dev` now starts from `env -i` with a short allowlist.
- **A login shell's profile decides which `canopy` an agent runs - verified 2026-11-16
  (2.1.322).** macOS agent cells start under `zsh -lic`; a `~/.zshrc` that prepends
  `~/.local/bin` put the installed 0.1.0 CLI ahead of `<app home>/bin` in the agent's
  PATH, and the agent ran its retired `canopy wire tell`. A `canopy` run by name in a
  terminal now hands off to `<app home>/bin/canopy`.
- A spawned Claude in an untrusted folder stops at the folder trust dialog; `canopy spawn`
  passes the caller's folder (`--cwd`) so the child starts where its parent works.

## Global skills, 2026-11-17 (2.1.322)

- **Personal skills live in `<config dir>/skills/<name>/SKILL.md` - binary strings only,
  not run.** The bundled JS joins the config directory (`$CLAUDE_CONFIG_DIR`, else
  `~/.claude`) with `skills`, and lists `~/.claude/skills/` beside the project's
  `.claude/skills/`. Canopy writes `~/.claude/skills/canopy/SKILL.md` (programs.json
  `skills`); a person who sets `CLAUDE_CONFIG_DIR` gets no skill from Canopy yet.
- Listing and loading it in a live session is not checked here (that needs a paid session).

## Terminal notifications, 2026-11-24 (2.1.322)

The installed executable's embedded JavaScript maps `preferredNotifChannel`
values `iterm2` and `iterm2_with_bell` to iTerm2 notifications (OSC 9).
`ghostty` maps to Ghostty notifications (OSC 777). The embedded settings
screen labels both OSC values explicitly. `auto` picks the corresponding
channel for a detected iTerm2 or Ghostty terminal. Canopy's launch environment
advertises `TERM_PROGRAM=herdr`, so use an explicit OSC channel when checking
message capture in Canopy. The terminal bell, Kitty OSC 99 and disabled
channels supply no OSC 9/777 text.

Checked with `claude --version` and the installed binary's strings. Live PTY
output at turn completion or a permission prompt still needs a session.

## Notification evidence, 2026-11-24

- Installed `claude --version` reports 2.1.322 and `claude --help` lists
  `auto` under `--permission-mode`. The installed executable contains
  `Claude needs your permission` and `AskUserQuestion` strings. This is
  static evidence of the wording and tool, separate from the live approval
  and completion status observations above (scratch hc 0.1.20).
- Installed `hc --version` reports 0.1.22. The pinned core source documents
  permission and question kinds on a blocked root OSC 7501 report. Canopy
  uses the current report for alert copy. OSC 9/777 notifications and
  terminal titles have no status event identifier linking them to that report.
- The reported Auto-mode screenshot showed a finished alert with permission
  text in its body. Live Auto-mode desktop delivery and the exact
  AskUserQuestion report kind on hc 0.1.22 still need isolated verification.

## Usage help, 2026-11-24 (2.1.322)

`claude --help` does not document a read-only non-interactive `/usage` interface. Its `--bare` mode explicitly excludes OAuth and keychain reads. No session or authenticated request was started, so a safe isolated way to read usage remains unverified.

## Auto mode, 2026-11-28

Claude Code 2.1.332 lists `auto` as a `--permission-mode` choice in CLI help.

## Background daemon environment, 2026-12-21 (2.1.353)

Observed on a live machine with `ps eww`. `claude daemon run` takes the
environment of the `claude` process that starts it (`--spawned-by` names that
pid), and its spare processes and every hosted background session inherit it.
The requesting client forwarded `CLAUDE_CODE_PLUGIN_DIRS` but not `HC_*`,
`CANOPY_*`, `XDG_*` or `TMPDIR`. A `claude` left running in a closed dev window
started the daemon, so later background sessions carried that window's
`HC_TERMINAL_ID`, `HC_SOCKET`, `CANOPY_HOME` and `XDG_CONFIG_HOME` (which hid
`gh`'s login). The dev core was still answering for that terminal. Canopy
therefore proves a caller by process ancestry (`src/caller.rs`), not by
variables.

Seen again on 2026-12-25 (2.1.358): a session dispatched from `claude agents`
ran as `claude bg-spare` under the daemon with a closed terminal's
`HC_TERMINAL_ID`. Its plan hook has no terminal to prove, so plan review sends
the hook payload's `cwd` instead and the window picks the space by folder. The
decision returns through the hook, which needs no terminal. Sessions dispatched
by a `claude` that was started without Canopy's plugin do not load the hook at
all, so their plans stay in Claude's own chooser.

## Pre-allowed commands for helpers, 2026-12-21 (2.1.353)

`claude --help` documents `--settings <file-or-json>` and `--allowedTools, --allowed-tools <tools...>`.
`--allowedTools` is variadic, so a prompt placed after it would be read as a tool name. Every
Canopy-started session gets only `Bash(canopy wire:*)`, through the `--settings` JSON
(`launch_settings.permissions.allow`). A helper started with `canopy spawn --device` also gets the
entry's `device_flags`: `--allowedTools "Bash(canopy pane:*)" "Bash(canopy verify:*)"`, placed
right after `claude` so the options Canopy adds after it (`--settings`) end the list before the
prompt. Sessions the user starts keep asking for pane and verify commands. Checked against
`claude --help` only; no session was started, so the flags taking effect live are unverified here.

## Model of an interactive session, 2026-12-24 (claude 2.1.357)

`claude --help` documents `--model <model>`: the model for the current session, as an alias
(`sonnet`, `opus`, `fable`) or a full name. It is the `model` entry in `programs.json`, which
`delegate` and `canopy spawn` add to a helper's command line. The `/model` command typed into a
session also rewrites the user's default for new sessions, so Canopy never picks a model that way.
Checked against `--help` only; no session was started.

## Held plan hooks, 2026-12-25 (2.1.358)

Isolated interactive TUI, local Messages fixture, `PermissionRequest` hook on `ExitPlanMode` held open:

- Approving in Claude's own chooser continues the turn and does not stop the hook, which keeps running
  to its own end. `PostToolUse` for `ExitPlanMode` does fire, with the same `session_id`, so Canopy ends
  the review from there.
- Esc in the chooser stops the hook with SIGTERM.
- An allow whose `updatedInput.plan` has text added gives the model `## Approved Plan (edited by user):`
  and that text word for word. `setMode` `auto` in `updatedPermissions` switched the session to auto mode.
- Rejecting with feedback in the chooser was not checked.
