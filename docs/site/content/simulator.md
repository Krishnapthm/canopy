---
title: the iOS simulator
description: A live iOS Simulator on your canvas, shared with your agents.
---

Watch your agent tap through your app, and take over with the mouse whenever you like. You need Xcode with at least one simulator installed. Only iOS is supported.

## open

Click **+** in the tab row, choose **Simulator** and pick a device. canopy boots it for you. It opens as a tab, and **Add to canvas** puts it with your other panes.

## use

Double-click the pane to enter it. Then click to tap, drag to swipe, and scroll with two fingers. After a click, your typing goes to the device. Press `Cmd+Shift+H` for the Home screen and `Esc` to leave the pane.

The bar below the phone takes screenshots, records video and shuts the device down. Rotation is not supported.

## send

1. Click **Annotate** to freeze the screen.
2. Draw with **Pen**, **Box** or **Text**.
3. Check the agent's pane number, click it to pick another, then **Send**.

![A simulator pane with marks drawn on the screen, ready to send](shots/annotate-ios)

## orchestrator

Ask the [orchestrator](orchestrator) to open a simulator and wire a helper to it. The helper drives the device. It asks before shutting down one that was already running or that a helper holds.

## agents

```sh
canopy pane new sim booted --wire    # open the booted device
canopy pane tap p3 120 400           # tap
canopy pane type p3 hello            # type
canopy pane read p3                  # state and a fresh screenshot
```

Two agents on one device undo each other's taps. `canopy pane lease p3` reserves it for one, and the lock button takes it back.
