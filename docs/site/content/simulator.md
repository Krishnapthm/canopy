---
title: the iOS simulator
description: A live iOS Simulator that you and your agents both drive.
---

A simulator pane is a live view of an iOS Simulator device that you and your agents both drive. The device belongs to Xcode, so closing the pane or quitting canopy leaves it running. You need Xcode with at least one simulator installed. Only iOS is supported.

## opening a device

Click **+** in the tab row, choose **Simulator** and pick a device. canopy boots it for you. It opens as a tab, and **Add to canvas** puts it with your other [panes](panes).

## tapping and typing

Double-click the pane to enter it. Then click to tap, drag to swipe, and scroll with two fingers. After a click, your typing goes to the device. Press `Cmd+Shift+H` for the Home screen and `Esc` to leave the pane.

The bar below the phone takes screenshots and records video. Rotation is not supported.

## shutting a device down

**Shut down** on the bar, or **Shut down and close** in the pane's right-click menu, turns the device off at once, without asking. A recording in progress is saved first, and drawings you have not sent are discarded. **Shut down** then returns the pane to the device list.

If the device is shut down outside canopy, the pane offers **Boot**.

## sending a marked-up screen

1. Click **Annotate** to freeze the screen.
2. Draw with **Pen**, **Box** or **Text**.
3. Check the agent's pane number, click it to pick another, then **Send**.

![A simulator pane in annotate mode. A red box around the sign in button says it is too close to the edge, and Send is below](shots/annotate-ios)

## letting the orchestrator run it

Ask the [orchestrator](orchestrator) to open a simulator and wire a helper to it. The helper drives the device.

The orchestrator asks you before shutting a device down, unless it booted that device itself and no helper holds it. It forgets which devices it booted when canopy quits. `orchestrator.confirm` changes [when canopy asks](actions-and-approvals).

## what agents can do with a device

```sh
canopy pane new sim booted --wire    # open the booted device
canopy pane tap p3 120 400           # tap
canopy pane type p3 hello            # type
canopy pane read p3                  # state and a fresh screenshot
```

Two agents on one device undo each other's taps. `canopy pane lease p3` reserves it for one, and the lock button takes it back.
