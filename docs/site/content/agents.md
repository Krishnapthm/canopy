---
title: running coding agents
description: Start coding agents on the canvas, see which one needs you, and know what survives a quit.
---

An agent is a coding CLI, such as Claude Code or Codex, running in a terminal pane. [herdr-core](https://herdr.dev/core), a background program, runs it, so it keeps working when you quit canopy.

It is the CLI you installed, with its own login and configuration. The CLI does the thinking and the tool calls. canopy gives it a terminal and shows its status, and it gives Claude Code and Codex [hooks and a skill](teach-agents) about the canvas. The [orchestrator](orchestrator) is a separate chat that can run agents for you.

![The Agent menu open on the toolbar, listing installed agent CLIs](shots/agent-menu)

## starting an agent

1. Click **Agent** on the toolbar, or press `Shift+N` in canvas mode.
2. Click an agent, or press its number (`1` to `9`).

It starts in a new pane in your space's folder. Double-click the pane to type to it. For another of the same kind, press `Cmd+Shift+T`.

The menu lists only the CLIs you have installed. canopy knows Claude Code, Codex, Pi, OpenCode, Cursor, Copilot, Amp, Gemini and more. Claude Code and Codex get the most. canopy teaches them how to use the canvas and can open their plans for [review](plan-review).

## telling which agent needs you

| State | What it means |
|---|---|
| Working | The agent is busy. A spinner turns next to its name. |
| Needs you | It has a question, wants permission or reports an error. An amber dot shows. |
| Done | It finished and you have not looked yet. |

The status comes from what the agent reports to herdr-core. The list at the bottom of the window shows your agents, and pressing one brings it up. `Cmd+]` and `Cmd+[` go to the next and previous agent. A space where an agent needs you is marked in the spaces strip. To be told while you look elsewhere, see [notifications](notifications).

## showing only agents or terminals

| Keys | Shows |
|---|---|
| `Cmd+Shift+1` | Agents only |
| `Cmd+Shift+2` | All terminal panes |
| `Cmd+Shift+3` | Terminals without agents |

## what a restart does to an agent

Quitting canopy leaves your agents running. Restarting your Mac or choosing **Quit Completely** ends them. A Claude Code or Codex pane then comes back as **Paused session**, and **Resume** reopens its conversation. Start any other agent again yourself. See [what survives a restart](terminals#what-survives-a-restart).
