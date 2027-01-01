---
title: simulators and phones
description: An iOS simulator or your Android phone, live on the canvas for you and your agents.
---

A simulator pane shows a device live. It can be an iOS simulator, or your own Android phone, which is experimental. You use it with the mouse and keyboard, and an agent [wired](wiring) to it can use it too.

A simulator belongs to Xcode, so closing the pane or quitting canopy leaves it running.

## opening a device

Click **Simulator** in the toolbar to open it on the canvas, or **+** in the tab row to open it as a [tab](tabs), then pick a device. canopy boots a simulator for you. Simulators need Xcode with at least one simulator installed. Phones need adb and scrcpy on your Mac.

```sh
brew install scrcpy android-platform-tools
```

## tapping and typing

Double-click the device to enter it. Click to tap, drag to swipe, scroll with two fingers and type. `Escape` leaves.

The bar below the device takes screenshots and records video. An Android picture has no sound, and multi-touch does not reach the phone.

## connecting an Android phone

Turn on Developer options on the phone, then connect it in one of two ways.

- **USB.** Turn on **USB debugging**, plug the phone in and tap **Allow** on it.
- **Wi-Fi.** Turn on **Wireless debugging**. In the pane click **Pair over Wi-Fi**, then type the six digits the phone shows or scan the QR code.

You can also ask the orchestrator or an agent to connect your phone. It opens the pane with the code showing, and a new code replaces an old one for 15 minutes. Nothing connects until you scan it. canopy remembers your phones, and one that is nearby connects again with a click.

Wi-Fi connections are encrypted, and canopy refuses adb's old unencrypted port. The phone checks your Mac, but adb does not check the phone's certificate, so use USB on a network you do not trust. Android emulators are not supported.

## what agents may do

The switch in the pane's header says what agents may do with the device.

| Switch | Agents wired to it can |
| --- | --- |
| **Look** | See the screen, read its text and an app's log. |
| **Act** | Also tap, type, press buttons, open addresses, and launch, stop or install apps. |

Simulators start in **Act** and phones in **Look**. Only you can move the switch, and an agent that needs **Act** asks you in its own pane. A phone goes back to **Look** when it disconnects or its last agent is unwired.

> **Careful:** Look is enough to read a message or a notification on your phone's screen.

Your hand comes first. Agents wait for two seconds after you touch the device, and take at most five actions a second.

An agent in a mobile project learns about these commands when its session starts.

```sh
canopy device list
canopy device tools
canopy device see
canopy device tap "Sign in"
canopy device type hello
canopy device launch com.example.app
```

`see` saves a screenshot. On Android it also lists what is on the screen by name, so `tap` can take the text. Password fields stay hidden.

Two agents on one device undo each other's taps. `canopy pane lease p3` reserves it for one, and the lock button takes it back.

Two more tools are experimental, and agents do not see them until you name them. `uninstall` removes an app, and `clear` erases an app's data on Android.

```toml
[simulator]
risky_tools = ["uninstall", "clear"]
```

## cutting agents off

The plug beside the switch stops every agent on that device at once. On a phone it also ends the connection and turns debugging off, so no other program on your Mac can reach it. Turn debugging back on, on the phone, before you click **Unlock**. Some phones do not let debugging be turned off from the Mac, and then canopy tells you to unplug it.

A simulator stays on for you. The switch covers canopy's own tools. An agent with a shell can still run `xcrun simctl`, run `adb` while debugging is on, or edit `config.toml`.

## sending a marked-up screen

Click **Annotate** to freeze the screen, draw with **Pen**, **Box** or **Text**, then **Send** it to an agent.

![A simulator pane in annotate mode. A red box around the sign in button says it is too close to the edge, and Send is below](shots/annotate-ios)

## shutting a simulator down

**Shut down** on the bar, or **Shut down and close** in the pane's right-click menu, turns the simulator off at once, without asking. A recording in progress is saved first, and drawings you have not sent are discarded. **Shut down** then returns the pane to the device list. If the simulator is shut down outside canopy, the pane offers **Boot**.

## letting the orchestrator run it

Ask the [orchestrator](orchestrator) to open a simulator and wire a helper to it. The helper drives the device.

The orchestrator asks you before shutting a simulator down, unless it booted it itself and no helper holds it. It forgets which ones it booted when canopy quits. `orchestrator.confirm` changes [when canopy asks](actions-and-approvals).

## config

Settings for every device are under `[simulator]` in `config.toml`. Picture settings apply when the phone reconnects. **Simulator** in Settings has most of these, with a **Reconnect now** button.

<!-- settings: simulator -->

| Key | Default | What it does |
| --- | --- | --- |
| `actions_per_second` | `5` | Most taps, swipes and other actions agents make on one device each second (1..20). More wait their turn. |
| `risky_tools` | `[]` | Tools that cannot be undone, off unless named here: uninstall (remove an app) and clear (erase an app's data, Android only). Experimental, and only in this file: no agent and no settings page can turn them on. |

<!-- /settings -->

`[simulator.ios]` is for iOS simulators.

<!-- settings: simulator.ios -->

| Key | Default | What it does |
| --- | --- | --- |
| `agents` | `"act"` | Where the switch on an iOS simulator starts: act (agents may use every tool below) or look (they only see it). |
| `tools` | `["tap", "swipe", "type", "press", "open", "launch", "stop", "install"]` | Tools agents may use on an iOS simulator in Act: tap, swipe, type, press, open (an address), launch, stop and install (an app). Looking is always allowed. |

<!-- /settings -->

`[simulator.android]` is for Android phones.

<!-- settings: simulator.android -->

| Key | Default | What it does |
| --- | --- | --- |
| `agents` | `"look"` | Where the switch on an Android phone starts: look (agents only see it) or act. The phone goes back to this when it disconnects or its last agent is unwired. |
| `tools` | `["tap", "swipe", "type", "press", "open", "launch", "stop", "install"]` | Tools agents may use on an Android phone in Act: tap, swipe, type, press, open (an address), launch, stop and install (an app). Looking is always allowed. |
| `kill` | `"phone"` | What the cut off button does to a phone: phone (disconnect it and turn debugging off on the phone, which stops every other adb user too) or connection (only disconnect Canopy). |
| `wireless` | `true` | Offer pairing over Wi-Fi and use phones connected that way. Only encrypted connections are used. |
| `reconnect` | `true` | Reconnect by itself once when a phone drops off. |
| `max_size` | `1600` | Longest side of the picture in pixels (320..4096). Applies when the phone reconnects. |
| `max_fps` | `60` | Most frames a second (1..120). Applies when the phone reconnects. |
| `mbps` | `8` | Video quality in megabits a second (1..64). Applies when the phone reconnects. |
| `rotation` | `"follow"` | follow (the picture turns with the phone) or locked (it stays as it was when mirroring started). Applies when the phone reconnects. |
| `keep_awake` | `true` | Keep a charging phone awake while it is shown. The phone's own setting comes back after. Applies when the phone reconnects. |
| `screen_off` | `false` | Turn the phone's own display off while it is shown here. Applies when the phone reconnects. |
| `show_touches` | `false` | Show a dot on the phone where it is touched. Applies when the phone reconnects. |
| `adb` | `""` | Full path of adb. Empty finds it in PATH and the Android SDK. |
| `scrcpy` | `""` | Full path of scrcpy (3, 4 or 5). Empty finds it in PATH. |

<!-- /settings -->
