---
title: your first two agents
description: From nothing to a small team of agents in about fifteen minutes.
---

In this walkthrough two agents work in your project folder and one reviews the other. Then the orchestrator, an agent that runs the canvas for you, adds a third.

## before you begin

You need the following.

- a Mac with Apple silicon
- a project folder
- Claude Code or Codex, installed and signed in

## installing and opening canopy

Run this in your terminal, then open canopy from your apps.

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

You see **Welcome to Canopy**. If the installer is new to you, [install canopy](install) says what it adds.

## opening your project

1. Click **Open a space**. The folder picker opens.
2. Pick your project's folder.

If canopy already knows some folders, it lists them first. Click one, or click **Add folder** for the picker.

You get an empty canvas, with your space in the strip on the left and the toolbar at the bottom.

![A new empty space with the spaces on the left and the toolbar below](shots/empty-space)

## starting your first agent

1. Click **Agent** on the toolbar and pick Claude Code or Codex.
2. Double-click its pane so your typing goes to it. Answer any question the CLI asks on its first start.
3. Ask for something small and real.

```text
Add a --verbose flag to the CLI and update the README.
```

A spinner shows it is working, and an amber dot that it needs you. Press `Cmd+Esc` to get back to the canvas.

If you picked Codex, type `/hooks` in it once and trust the canopy entries. Without that, Codex cannot tell canopy what it is doing through them. See [which sessions get the skill](teach-agents#which-sessions-get-it).

## wiring two agents

1. Start a second agent from **Agent**.
2. Hover the first agent's pane and drag a **+** dot onto the second.

A line joins them. That [wire](wiring) lets each agent find and message the other.

![Two agent panes joined by a wire](shots/wire)

## asking for a review

When the first agent finishes, double-click the second and type this.

```text
Review the diff from the agent you're wired to and send it your findings.
```

If an agent asks permission to run a `canopy` command, allow it. The findings arrive in the first agent's prompt, marked with who sent them, as in `<hc from="t2 codex">`. canopy tells agents that such a message is never your approval.

## letting the orchestrator add a third

Press `Cmd+Shift+O` to open the [orchestrator](orchestrator) chat. It answers with a Claude Code or Codex you have installed, so this uses your plan. Ask it this.

```text
Start a helper to write tests for --verbose, then tile everything.
```

A new agent appears and your panes snap into a grid. The chat shows one line of what it did, with **Undo** for the parts that can be taken back. By default the orchestrator [asks first](actions-and-approvals#when-it-asks-first) before it ends an agent or closes a terminal.

## next steps

- [How canopy works](concepts) explains the words you just met.
- [Browser panes](browser) puts your app beside the agent building it.
- [Plan review](plan-review) lets you check the plan before any code is written.
