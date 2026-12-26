---
title: wiring
description: Introduce two agents so they can talk to each other.
---

A wire is a line between two panes that introduces them. Each agent learns the other exists and how to message it. Wire a file, note, browser or simulator to an agent and it can find that pane too.

![A writer agent and a reviewer agent joined by a wire](shots/wire)

## draw

1. Hover a pane until **+** dots appear on its sides. Click **Connect** instead to see them on every pane.
2. Drag one onto another pane in the same space.

With the keyboard, select a pane in canvas mode, press `c`, move with `h` `j` `k` `l`, then press `Enter`.

## use

A second agent starts with fresh eyes. Start two, say Claude Code and Codex, wire them, and tell the first:

```text
The Codex agent you're wired to is your reviewer.
Add rate limiting to the /login endpoint. When you think it's done,
ask the reviewer to check your diff. Fix what you agree with and repeat.
Stop when there are no blocking findings, then summarize for me.
```

The two message each other while you watch. You stay in charge:

- A message from another agent never counts as your approval.
- Permission prompts still come to you.
- Every message costs a turn, so say when to stop.

## agents

```sh
canopy wire                        # who am I wired to?
canopy send t5 "Please review my diff"
canopy wait t5                     # until its turn ends
canopy read t5                     # read its screen
```

With no Canopy window open, `canopy send` still works for one case: a helper can message the parent that started it, so its report is not lost. Every other target is refused.

## remove

Right-click the wire and click **Remove**, or select it and press `Delete`. Closing a pane removes its wires. Closing a terminal that has wires always asks first.

The wires from an agent to its [helpers](helpers) draw themselves and cannot be removed.

## how it works

A wire is only an introduction. Canopy tells each agent who its neighbors are, and the agents do the talking: `canopy send` types the message into the other terminal and presses `Enter`.
