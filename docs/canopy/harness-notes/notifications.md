# Notification hooks

Checked on 2026-12-20 against Claude Code 2.1.353 (`/opt/node22/bin/claude`) and Codex CLI 0.179.0
(`@openai/codex`, read from its binary strings and `--help`). No agent session was run.

## Claude Code 2.1.353

Verified (the strings are present in the shipped binary):

- Hook events `Notification`, `Stop`, `StopFailure` and `SubagentStop` exist.
- The `Notification` payload has `notification_type`, with the values `permission_prompt`,
  `idle_prompt`, `auth_success` and `elicitation_dialog`.
- The `Stop` payload has `last_assistant_message` and `stop_hook_active`.

Canopy maps `permission_prompt` to a permission notice, `elicitation_dialog` to a question and
`idle_prompt` to a "waiting for you" notice, and ignores `auth_success`. A `Stop` with `stop_hook_active` true is ignored.

The `PreToolUse` hook for `AskUserQuestion` gives that notice its body from the first
`tool_input.questions[].question`. The fixture uses the same question shape as Canopy's Claude
adapter. The hook delivery was tested with fixture data. Claude Code 2.1.358 was available for
a version check, and no agent session was run.

Not verified (no session run, no documentation in the binary):

- The field of the `StopFailure` payload that names the error. Canopy looks for `rate_limit` or
  `usage_limit` in `error`, `error_type` or `error_code` and treats any other `StopFailure` as a
  failure. The binary lists `rate_limit` and `billing_error` as error names.
- What `idle_prompt` means. It reads as the "waiting for input" prompt, which also fires after a
  finished turn, so Canopy words it as waiting and never as a question. No session was run to
  check when it fires.

## Codex CLI 0.179.0

Verified (strings in the binary):

- Hook events include `Stop`, `PermissionRequest`, `PreToolUse`, `PostToolUse`, `SessionStart`,
  `SessionEnd`, `UserPromptSubmit`, `SubagentStart` and `SubagentStop`.
- `Stop` payloads carry `last_assistant_message`; the legacy `notify` program receives an
  `agent-turn-complete` event with `turn-id`, `input-messages` and `last-assistant-message`.
- `-c hooks.<Event>=[{hooks=[...]}]` takes an array, so a second `Stop` entry sits beside the
  plan hook (Canopy passes both in one `hooks.Stop` array).

Not verified: the exact `PermissionRequest` payload fields (Canopy ignores the payload and treats
the event as a permission notice), and whether Codex runs two `Stop` entries in order or in
parallel (the two do not depend on each other).

Codex has no hook for a question or a usage limit, so those notices come from Claude Code only.
