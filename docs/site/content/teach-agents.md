---
title: what agents know about canopy
description: Claude Code and Codex get a canopy skill, so you can ask for panes in plain words.
---

canopy gives Claude Code and Codex a `canopy` skill, a guide to its panes, wiring and helpers that the agent loads when a task calls for it. You can then ask for things in plain words. canopy never writes to your `AGENTS.md` or `CLAUDE.md`.

## what you can ask for

| Say this | The agent runs |
|---|---|
| "Write the plan to docs/plan.md and open it next to you." | `canopy pane new file ./docs/plan.md` |
| "Start the dev server and check the pricing page." | `canopy pane new browser localhost:3000` |
| "Open the simulator and walk through sign-up." | `canopy pane new sim booted` |
| "Have a Codex helper update the README." | `canopy spawn codex -- Update the README` |
| "Keep a note of your plan." | `canopy pane new mod:note` |

An agent can read and screenshot these panes to check its own work. What it reads from a pane is marked as untrusted text, and it can't close a note that has text in it. To have it sketch an idea, ask for a [visual](visuals).

## which sessions get it

With `integration` on, the default, a `claude` session in a local canopy terminal gets the skill and canopy's hooks, however you start it. The hooks are commands the agent runs at set moments, for [plan review](plan-review), [wire](wiring) updates and [notifications](notifications). canopy adds them for that session through a Claude Code plugin in its own app folder.

Codex loads the skill from `~/.agents/skills/canopy`, which canopy writes and rewrites when it starts. It gets the hooks only when canopy starts it. Start it from the **Agent** menu, run `/hooks` once and trust the canopy entries. A `codex` you type yourself gets the skill only.

Claude Code sessions that canopy starts may also run `canopy wire` commands without asking you.

canopy updates only skill files that carry its own mark. If you already have your own `canopy` skill there, canopy leaves it alone.

For an agent without the skill, tell it to run this, which prints the whole guide.

```sh
canopy --skill
```

The [command reference](cli) lists every command.

## switching it off

Set `integration = "off"` under `[agents]` to remove the skill and hooks, plan review included. canopy deletes the skill files it installed. To do that for one agent, list it in `integration_off_for`.

`canopy skill remove` deletes the files once. With `integration` still on, canopy writes them again the next time it starts.

## config

These settings are under `[agents]` in `config.toml`.

<!-- settings: agents -->

| Key | Default | What it does |
| --- | --- | --- |
| `open_plans` | `true` | Open supported agents' plan reviews in Canopy. |
| `plan_approve` | `"auto"` | Mode Claude continues in after Approve or Approve with comments in a Canopy plan review: auto, accept_edits or manual. Codex keeps its own chooser. |
| `plan_view` | `"grid"` | Where a session's plan opens: grid (on the canvas, beside its session, both filling the space between the sides) or tab. While you work in something else a toast opens the grid. |
| `plan_revision` | `"show"` | When an agent revises an open plan: show (bring its tab forward at the first change and mark what changed), toast (a toast with a jump, changes marked) or off (only reload the text). |
| `integration` | `"auto"` | Put Canopy's skill and hooks into agent sessions started in Canopy terminals: auto or off. |
| `integration_off_for` | `[]` | Agents (programs.json keys such as "codex") that get no Canopy skill or hooks while integration is auto. |
| `missing_integration_toast` | `true` | Tell you when an agent started in a Canopy terminal is not linked to Canopy, such as codex typed without --no-daemon, and offer to open a linked one beside it. |
| `propose` | `true` | Agents may propose changes to settings, keys, themes, layouts and mods (app.propose). Each is shown to you and applied only when you say so: true or false. |
| `unknown_callers` | `"refuse"` | A canopy command from a process outside Canopy's terminals, or detached from them: refuse (only ping, status and commands answer) or ask (you approve each one). |
| `hook_trust` | `"review"` | review: the agent asks you to trust Canopy's hooks (Codex: /hooks). bypass: Canopy passes the agent's trust-bypass flag to sessions it starts, for Codex --dangerously-bypass-hook-trust, so Codex runs Canopy's hooks without asking. |
| `confirm` | `"outside"` | When an agent's canopy command asks you first: outside (anything past its own and wired panes and terminals), destructive (that, and closing or ending anything, its own too) or always (every change). The orchestrator follows orchestrator.confirm instead. |
| `allow` | `[]` | What agents do without asking, added by Always allow: one agent (program@folder), one command and what it acts on, such as "claude@/work/app: canvas.pane_read p4". Only you can change it here. Remove an entry to be asked again. |

<!-- /settings -->
