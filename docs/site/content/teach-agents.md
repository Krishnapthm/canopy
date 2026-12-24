---
title: teach agents
description: Your agents already know the canvas. Ask in plain words.
---

Canopy gives Claude Code and Codex a `canopy` skill that explains how to use the canvas. It loads by itself in Canopy's terminals. Your `AGENTS.md` and `CLAUDE.md` are never touched.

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

Start Codex from the **Agent** menu, run `/hooks` once and trust the Canopy entries. This enables plan review and wire updates. A `codex` you type yourself gets the skill only.

## other agents

For an agent without the skill, tell it to run:

```sh
canopy --skill
```

To switch all of this off, set `integration = "off"` under `[agents]` in your [settings](settings).

See every command in the [CLI reference](cli).
