---
title: checking an agent's work
description: Have an agent tap through your app and show you the proof.
---

A verification helper gets its own simulator or browser, tries your app and reports back with screenshots. You get evidence instead of "it should work".

![A report in the chat marked Completed, with screenshots and the steps taken](shots/verification)

## ask

Tell the orchestrator:

```text
Check that sign-in works on a simulator and show me.
```

Or start the helper yourself:

```sh
canopy spawn claude --name login-check --device sim -- Check that sign-in works
canopy spawn codex --device browser:http://localhost:3000 -- Check the pricing page
```

A simulator needs Xcode. In a browser, agents can load pages but not click or type.

<!-- gap: browser panes have no click or type command for agents -->

## report

Each report is a card in the chat that started the helper, even while another project is showing, marked **Completed** when the check passed and as an error when it didn't. Open it for the steps and screenshots. A failure also raises a toast. A helper that finishes without reporting is marked **unverified**.

## devices

While a helper holds a device, other agents cannot drive it or reuse it with `canopy pane new`, though they can look. You and the orchestrator always can. The device is held from the moment it is picked, so two helpers started together get different ones; a helper that fails to start gives it back. Right-click the pane and choose **Release** to take it back. It frees itself after 5 idle minutes.

A booted simulator uses over a gigabyte, so canopy warns you when memory runs low. To reuse free simulators instead of opening new ones, set `verify.devices = "shared"`.

Codex helpers may ask permission before driving the device.

## how it works

The agent that wrote the code is a poor judge of it. A second one opens the real app and brings back a screenshot, which is harder to get wrong than a promise.

## config

`[verify]` in `config.toml`:

<!-- settings: verify -->

| Key | Default | What it does |
| --- | --- | --- |
| `devices` | `"per-helper"` | How `canopy spawn --device` gets a helper its device: per-helper (a fresh simulator or browser pane each) or shared (reuse a wired one nobody holds, else open one). |
| `lease_timeout` | `300` | Seconds a helper may hold a simulator or browser pane without driving it before the lease ends (30..86400). |
| `memory_warning` | `true` | Before a new simulator boots, warn when free memory is low (under 1.5 GB) with a way to share devices instead. While low, an agent's `--device sim` spawn is refused. |

<!-- /settings -->
