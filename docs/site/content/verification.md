---
title: verification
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

While a helper holds a device, other agents cannot drive it or reuse it with `canopy pane new`, though they can look. You and the orchestrator always can. The device is held from the moment it is picked, so two helpers started together get different ones; a helper that fails to start gives it back. Click the lock on the pane's helper bar to take it back. It frees itself after 5 idle minutes.

A booted simulator uses over a gigabyte, so Canopy warns you when memory runs low. To reuse free simulators instead of opening new ones, set `verify.devices = "shared"`.

Codex helpers may ask permission before driving the device.
