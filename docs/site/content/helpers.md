---
title: agents that start helpers
description: Let one agent start others, see them on the canvas, and know what closing the parent stops.
---

A helper is a full agent session that another agent, its parent, starts with `canopy spawn`. It gets its own pane in the parent's space, wired to the parent, so you can watch it, talk to it or stop it.

![An agent with helper panes wired to it](shots/helpers)

## asking for helpers

Say how many, what each one does and how to finish.

```text
Start three helpers, one per package (api, web, cli). Each fixes the
failing tests in its package and reports back. When all are done,
run the full suite and summarize.
```

The agent starts each one like this.

```sh
canopy spawn claude --name api-tests -- Fix the failing tests in packages/api.
```

The program can be `claude`, `codex` or another agent canopy knows how to start, so Claude Code can run Codex helpers. `--model` picks a model. A helper starts in the folder its parent ran the command from, so give helpers separate files. Each one uses tokens of its own.

## how a helper reports back

When the command has a task after `--`, canopy adds one sentence to it, asking the helper to report to its parent with `canopy send` when it is done or stuck. That is an instruction to the helper, not something canopy enforces. A helper started without a task does not get that sentence.

[herdr-core](https://herdr.dev/core), the program that runs the terminals, also tells the parent when a helper is blocked, hits an error or exits. The parent can wait for its helpers with `hc wait --children any`.

> **Note:** a helper that waits for your permission sends you no [notification](notifications). Look for the amber dot.

## watching and steering a helper

- **Watch.** A spinner means working, an amber dot means it needs you. `Cmd+Shift+G` [tiles the canvas](grid).
- **Steer.** Double-click a helper and type.
- **Check.** Right-click it and choose **Show changes** to see what changed in the repository since it started, by anyone.
- **Stop.** Use the agent's own interrupt key, or close the pane.

## what closing the parent stops

Quitting canopy leaves helpers running. A helper does end with its parent. When the parent's terminal closes or exits, herdr-core stops its helpers, and their helpers too. Closing a parent in canopy lists what would end and asks first. Those sessions may not be recoverable.
