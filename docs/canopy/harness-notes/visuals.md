# Drawing in agent harnesses

Checked 2026-12-20 against Claude Code 2.1.345 and Codex CLI 0.177.3, from
their `--help` output, `codex features list` and the strings in the Codex
binary. No paid session was run. This records what each harness can draw with,
and the hooks and resume commands the visual pane relies on.

## What each harness draws with

Neither CLI has a built-in canvas or artifact view. Both write files with their
normal tools, so the visual pane takes a file, not a harness API.

- **Claude Code.** `claude --help` documents no design, image or visualization
  tool. Drawing comes from the skills and plugins a user installs, and from
  writing SVG or HTML directly. `--chrome` turns on Claude in Chrome.
- **Codex.** `codex features list` reports `image_generation` (stable, on),
  `view_image` (stable, on), `in_app_browser` and `browser_annotation_api`
  (stable, on). `artifact` and `terminal_visualization_instructions` exist but
  are under development and off. Generated images are files Codex can save into
  `.canopy/visuals/<name>/index.png`.

## Hooks

- **Claude Code** takes `PostToolUse` hooks from the session plugin in the same
  format as Canopy's other hooks. That a `PostToolUse` hook with no `matcher`
  fires after every tool is not yet observed in a session: verify it in the
  first paid run.
- **Codex** lists `PostToolUse` among its hook events in the binary (beside
  `PreToolUse`, `PermissionRequest`, `SessionStart`, `SessionEnd`,
  `UserPromptSubmit`, `SubagentStart`, `SubagentStop`, `Stop`). The tool names
  it passes to hooks could not be read from the binary, so Canopy's visual hook
  uses no matcher and reads only the payload's `cwd`.
- Codex asks the user to trust new hooks in `/hooks` (or
  `agents.hook_trust = "bypass"`), so the visual hook needs that trust once.

## Resume with a first prompt

- `claude --help`: `-r, --resume [value]` resumes a conversation by session ID,
  and the positional `prompt` starts the session with that message.
- `codex resume --help`: `codex resume [OPTIONS] [SESSION_ID] [PROMPT]`, where
  the prompt is an "optional user prompt to start the session".

Canopy appends the comments as that prompt, so nothing is pasted into an agent
that is still starting.
