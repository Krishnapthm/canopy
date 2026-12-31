---
title: teach agents
description: Your agents already know the canvas. Ask in plain words.
---

canopy gives Claude Code and Codex a `canopy` skill that explains how to use the canvas. It loads by itself in canopy's terminals. Your `AGENTS.md` and `CLAUDE.md` are never touched.

## ask

| Say this | The agent runs |
|---|---|
| "Write the plan to docs/plan.md and open it next to you." | `canopy pane new file ./docs/plan.md` |
| "Start the dev server and check the pricing page." | `canopy pane new browser localhost:3000` |
| "Open the simulator and walk through sign-up." | `canopy pane new sim booted` |
| "Have a Codex helper update the README." | `canopy spawn codex -- Update the README` |
| "Keep a note of your plan." | `canopy pane new mod:note` |

An agent can read and screenshot the panes it opens, so it can check its own work. To have it sketch an idea, ask for a [visual](visuals).

What an agent reads from a pane is marked as untrusted text, so a web page cannot pose as you. Agents also cannot close a note with text in it.

## Codex hooks

Start Codex from the **Agent** menu, run `/hooks` once and trust the canopy entries. This enables plan review and wire updates. A `codex` you type yourself gets the skill only.

## other agents

For an agent without the skill, tell it to run:

```sh
canopy --skill
```

To switch all of this off, set `integration = "off"` under `[agents]` in your [settings](settings).

See every command in the [CLI reference](cli).

## how it works

A skill is a guide the agent opens only when it needs it. Until then it sees one line, so it costs almost nothing.

## config

`[agents]` in `config.toml`:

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
