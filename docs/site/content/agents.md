---
title: running coding agents
description: Run coding agents on your canvas and see which one needs you.
---

An agent is a coding CLI, such as Claude Code or Codex, running in a terminal pane. It is the same CLI with your own login and settings. canopy adds a way to see them all at once.

![The Agent menu open on the toolbar, listing installed agent CLIs](shots/agent-menu)

## start

1. Click **Agent** on the toolbar, or press `Shift+N` in canvas mode.
2. Click an agent, or press its number (`1` to `9`).

It starts in a new pane in your space's folder. Double-click the pane to type to it. For another of the same kind, press `Cmd+Shift+T`.

The menu lists only the CLIs you have installed. canopy knows Claude Code, Codex, Pi, OpenCode, Cursor, Copilot, Amp, Gemini and more. Claude Code and Codex get the most: canopy teaches them [how to use the canvas](teach-agents) and can open their plans for [review](plan-review).

## status

| State | What it means |
|---|---|
| Working | The agent is busy. A spinner turns next to its name. |
| Needs you | It has a question or wants permission. An amber dot shows. |
| Done | It finished and you have not looked yet. |

The list at the bottom of the window shows the state of each agent. Press one to bring it up. A space where an agent is waiting is marked in the spaces strip.

## filter

| Keys | Shows |
|---|---|
| `Cmd+Shift+1` | Agents only |
| `Cmd+Shift+2` | All terminal panes |
| `Cmd+Shift+3` | Terminals without agents |

## resume

If a pane comes back paused after a restart, click **Resume**. Claude Code and Codex pick up their saved session.

Next, let canopy [tell you](notifications) when an agent needs you.

## how it works

The CLI does the thinking and the tool calls. canopy gives it a terminal and watches its status. Nothing you send to the model changes.
