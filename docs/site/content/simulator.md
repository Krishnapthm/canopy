---
title: simulator
description: Use a physical Android phone or an iOS Simulator on your Canopy canvas.
---

Watch your agent tap through your app, and take over with the mouse whenever you like. Canopy shows your phone inside the canvas.

## Android

Choose **+** then **Android**. Install and manage [Android SDK Platform Tools](https://developer.android.com/tools/releases/platform-tools) and [scrcpy](https://github.com/Genymobile/scrcpy) on your Mac. Canopy finds them locally and copies the scrcpy server to your phone temporarily when you start mirroring.

- **USB**. Enable USB debugging, connect your phone and click **Find devices**. Approve your Mac on the phone and refresh the list.
- **Wi-Fi**. Turn on **Wireless debugging** on a trusted network. Choose **Pair with QR code** if available, or type the pairing IP and port, a space and the six-digit code. Click **Pair with code**. Enter the separate debugging IP and port and click **Connect**.

Select the phone to mirror it. Close the pane to stop mirroring. To revoke the computer’s pairing, forget it in Wireless debugging on the phone.

## how it works

A wired agent asks to read your phone or control it. You approve each permission in the pane and confirm each app installation, removal or data reset. Choose the device again to clear permissions.

## open an iOS simulator

Install Xcode and add a simulator.

Click **+** in the tab row, choose **Simulator** and pick a device. canopy boots it for you. It opens as a tab, and **Add to canvas** puts it with your other panes.

## use

Double-click the pane to enter it. Then click to tap, drag to swipe, and scroll with two fingers. After a click, your typing goes to the device. Press `Cmd+Shift+H` for the Home screen and `Esc` to leave the pane.

The bar below the phone takes screenshots. On iOS it also records video and shuts down the simulator.

## send

1. Click **Annotate** to freeze the screen.
2. Draw with **Pen**, **Box** or **Text**.
3. Check the agent's pane number, click it to pick another, then **Send**.

![A simulator pane with marks drawn on the screen, ready to send](shots/annotate-ios)

## orchestrator

Ask the [orchestrator](orchestrator) to open a simulator and wire a helper to it. The helper drives the device. It asks before shutting down one that was already running or that a helper holds.

## agents

Use `canopy pane new android` for a physical phone. For iOS, use these commands.

```sh
canopy pane new sim booted --wire    # open the booted device
canopy pane tap p3 120 400           # tap
canopy pane type p3 hello            # type
canopy pane read p3                  # state and a fresh screenshot
```

Two agents on one device undo each other's taps. `canopy pane lease p3` reserves it for one, and the lock button takes it back.

## config

<!-- settings: android -->

| Key | Default | What it does |
| --- | --- | --- |
| `adb` | `""` | Absolute adb path. Leave empty to search PATH and Android SDK locations. |
| `scrcpy` | `""` | Absolute scrcpy path. Leave empty to find scrcpy and its matching server. |
| `max_size` | `1600` | Longest video edge in pixels (320 to 4096). |
| `max_fps` | `60` | Video frame rate limit (1 to 120). |
| `mbps` | `8` | H.264 target bitrate in Mbps (1 to 64). |
| `wireless` | `true` | Offer wireless pairing in Android panes. |
| `reconnect` | `true` | Retry a lost stream on the same authorized transport. |
| `agents` | `true` | Allow wired agents to request access. Each pane starts private. |

<!-- /settings -->
