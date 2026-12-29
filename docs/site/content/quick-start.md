---
title: your first two agents
description: From nothing to a small team of agents in about fifteen minutes.
---

You end with two wired agents, then let the orchestrator add a third.

## before you begin

You need:

- a Mac with Apple silicon
- a project folder
- Claude Code or Codex, installed and signed in

## install

Run this in your terminal, then open canopy from your apps.

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

You see **Welcome to Canopy**.

## open

1. Click **Open a space**. The folder picker opens.
2. Pick your project's folder.

If canopy already knows some folders, it lists them first. Click one, or click **Add folder** for the picker.

You get an empty canvas, with your space in the strip on the left and the toolbar at the bottom.

![A new empty space with the spaces on the left and the toolbar below](shots/empty-space)

## start

1. Click **Agent** on the toolbar and pick one.
2. Double-click its pane so your typing goes to it.
3. Ask for something small and real:

```text
Add a --verbose flag to the CLI and update the README.
```

A spinner shows it is working. If it needs you, you see an amber dot. Press `Cmd+Esc` to get back to the canvas.

## wire

1. Start a second agent from **Agent**.
2. Hover the first agent's pane and drag a **+** handle onto the second.

A line joins them. That [wire](wiring) lets each agent find and message the other.

![Two agent panes joined by a wire](shots/wire)

## review

When the first agent finishes, double-click the second and type:

```text
Review the diff from the agent you're wired to and send it your findings.
```

The findings arrive in the first agent's prompt, marked as coming from its peer. A peer's message never counts as your approval.

## orchestrate

Press `Cmd+Shift+O` to open the [orchestrator](orchestrator) chat, and ask:

```text
Start a helper to write tests for --verbose, then tile everything.
```

A new agent appears and your panes snap into a grid. The chat shows one line of what it did, with **Undo**. The orchestrator asks before it ends an agent or closes a running terminal.

## next steps

That's the whole loop. Keep going:

- [How canopy works](concepts): the words you just met.
- [Browser](browser): put your app beside the agent building it.
- [Plan review](plan-review): check the plan before any code is written.
