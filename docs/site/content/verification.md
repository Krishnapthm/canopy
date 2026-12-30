---
title: checking an agent's work
description: Have a helper try your app on a simulator or browser and report what it saw.
---

A verification helper is an agent that gets a simulator or a browser pane, tries your app there and reports each check as passed or failed. While it holds that device, other agents can't drive it through canopy.

![A report in the chat marked Completed, with its steps and two screenshot buttons](shots/verification)

## asking for a check

Tell the [orchestrator](orchestrator) this.

```text
Check that sign-in works on a simulator and show me.
```

Or start the helper yourself.

```sh
canopy spawn claude --name login-check --device sim -- Check that sign-in works
canopy spawn codex --device browser:http://localhost:3000 -- Check the pricing page
```

A simulator needs Xcode. In a browser pane, a helper can load and look at pages but can't click or type, so ask for a simulator when the check needs a tap.

## what a report proves

The helper reports with `canopy verify report`, giving the check's name, pass or fail, and optionally screenshots and the steps to reproduce it. Each report is a card in the chat, marked **Completed** for a pass and **Error** for a fail. A screenshot is a button that opens the image in a pane. A fail also raises a toast.

A report for a helper the orchestrator started goes to the chat that started it, even while you're in another space, and stays in that chat's history. A helper with no such chat reports to the one you have open.

> **Careful:** **Completed** is the helper's own verdict, which canopy doesn't check. A report without a screenshot can still say **Completed**, and the card then reads **No screenshot attached: no evidence**. Open the screenshots before you trust a pass.

A helper that ends a turn of work, or exits, without reporting is marked **unverified** in the chat and in a toast.

## who can drive the device

A helper holds a lease on its device from the moment the pane is picked, so two helpers started together get different panes. A helper that fails to start gives it back. While the lease lasts, other agents can't drive the pane, though they can read and screenshot it. You and the orchestrator can always drive it.

The lease covers canopy's commands only. A tool that reaches the simulator some other way, such as `xcrun simctl`, is not stopped.

To take a device back, click the lock button on the pane, **Held by … : Release**. The lease also ends when the helper's terminal exits, when the pane closes, when canopy restarts, or after 5 minutes without the holder driving it.

A booted simulator uses over a gigabyte. With less than 1.5 GB of memory free, canopy warns you before it opens a new one and refuses an agent's request to start a helper on one. To have helpers reuse free devices, set `verify.devices = "shared"`.

## config

These settings are under `[verify]` in `config.toml`.

<!-- settings: verify -->

| Key | Default | What it does |
| --- | --- | --- |
| `devices` | `"per-helper"` | How `canopy spawn --device` gets a helper its device: per-helper (a fresh simulator or browser pane each) or shared (reuse a wired one nobody holds, else open one). |
| `lease_timeout` | `300` | Seconds a helper may hold a simulator or browser pane without driving it before the lease ends (30..86400). |
| `memory_warning` | `true` | Before a new simulator boots, warn when free memory is low (under 1.5 GB) with a way to share devices instead. While low, an agent's `--device sim` spawn is refused. |

<!-- /settings -->
