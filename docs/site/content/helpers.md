---
title: helpers
description: Let one agent start others, where you can see and steer them.
---

A helper is a full agent that another agent starts. It gets its own pane, wired to its parent, so you can watch it, talk to it or stop it.

![An agent with helper panes wired to it](shots/helpers)

## ask

Say how many, what each one does and how to finish:

```text
Start three helpers, one per package (api, web, cli). Each fixes the
failing tests in its package and reports back. When all are done,
run the full suite and summarize.
```

The agent starts each one like this:

```sh
canopy spawn claude --name api-tests -- Fix the failing tests in packages/api.
```

Any agent can start any other, so Claude Code can run Codex helpers. Add `--model` to pick a model. Each helper reports to its parent when it is done or stuck.

## steer

- **Watch.** A spinner means working, an amber dot means it needs you. Press `Cmd+Shift+G` to tile them.
- **Steer.** Double-click a helper and type.
- **Check.** Right-click it and choose **Show changes** to see what changed in the repository since it started, by anyone.
- **Stop.** Use the agent's own interrupt key, or close the pane.

Helpers share their parent's folder, so give them separate files. Each one is a full session that uses tokens.

## sub-agents

Claude Code's built-in sub-agents show up too, as small panes beside their parent. Click one to follow its transcript. You cannot type to it, so talk to the parent instead.

To tidy up finished ones, right-click the parent and choose **Clear finished**.

To have helpers test your app on a device, see [verification](verification).

## how it works

An agent gets worse as its [context](concepts#agents) fills up. A helper starts fresh with one job and hands back a short report, so the parent stays sharp.
