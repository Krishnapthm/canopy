---
title: simulator
description: iOS simulators and Android phones on your canvas, shared with your agents.
---

A Simulator pane shows a device live: an iOS simulator, or your own Android phone (experimental). You tap it with the mouse, and an agent wired to it can use it too.

## open

Click **Simulator** on the toolbar, or **+** in the tab row, and pick a device. Simulators need Xcode. Phones need adb and scrcpy on your Mac: `brew install scrcpy android-platform-tools`.

Double-click the device to enter it. Click to tap, drag to swipe, scroll with two fingers and type. `Esc` leaves.

## android

Turn on Developer options on the phone, then connect one of two ways:

- **USB.** Turn on **USB debugging**, plug the phone in and tap **Allow** on it.
- **Wi-Fi.** Turn on **Wireless debugging**. In the pane click **Pair over Wi-Fi** and type the six digits the phone shows, or scan the QR code. You can also ask the orchestrator or an agent to connect your phone: it opens the pane with the code showing, and a new code replaces an old one for 15 minutes. Nothing connects until you scan it.

canopy remembers your phones. One that is nearby connects again with a click.

Wi-Fi connections are encrypted, and canopy refuses adb's old unencrypted port. The phone checks your Mac, but adb does not check the phone's certificate, so use USB on a network you do not trust.

## control

The switch in the pane's header says what agents may do with the device.

| Switch | Agents wired to it |
| --- | --- |
| **Look** | See the screen, read its text and an app's log. |
| **Act** | Also tap, type, press buttons, open addresses, and launch, stop or install apps. |

Simulators start in Act and phones in Look. Only you can move the switch: an agent that needs Act asks you in its own pane. A phone goes back to Look when it disconnects or its last agent is unwired.

> **Careful:** Look is enough to read a message or a notification on your phone's screen.

Your hand comes first. Agents wait for two seconds after you touch the device, and take at most five actions a second.

## cut off

The plug beside the switch stops every agent on that device at once. On a phone it also ends the connection and turns debugging off on the phone, so no other program on your Mac can reach it. Turn debugging back on, on the phone, before you click **Unlock**. If the phone does not obey, canopy tells you to unplug it.

A simulator stays on for you. The switch covers canopy's own tools. An agent with a shell can still run `xcrun simctl`, run `adb` while debugging is on, or edit `config.toml`.

## send

Click **Annotate** to freeze the screen, draw with **Pen**, **Box** or **Text**, then **Send** it to an agent.

![A simulator pane with marks drawn on the screen, ready to send](shots/annotate-ios)

## agents

An agent in a mobile project learns about these tools when its session starts.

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

## risky tools

Two more tools exist, and both are experimental: `uninstall` removes an app and `clear` erases an app's data on Android. Agents do not see them until you name them in `config.toml`:

```toml
[simulator]
risky_tools = ["uninstall", "clear"]
```

## limits

An Android picture has no sound, and multi-touch does not reach the phone. Android emulators are not supported. Some phones do not let debugging be turned off from the Mac.

## config

Picture settings apply when the phone reconnects. **Settings > Simulator** has most of these, with a **Reconnect now** button.

`[simulator]` in `config.toml`:

<!-- settings: simulator -->

| Key | Default | What it does |
| --- | --- | --- |
| `actions_per_second` | `5` | Most taps, swipes and other actions agents make on one device each second (1..20). More wait their turn. |
| `risky_tools` | `[]` | Tools that cannot be undone, off unless named here: uninstall (remove an app) and clear (erase an app's data, Android only). Experimental, and only in this file: no agent and no settings page can turn them on. |

<!-- /settings -->

`[simulator.ios]` in `config.toml`:

<!-- settings: simulator.ios -->

| Key | Default | What it does |
| --- | --- | --- |
| `agents` | `"act"` | Where the switch on an iOS simulator starts: act (agents may use every tool below) or look (they only see it). |
| `tools` | `["tap", "swipe", "type", "press", "open", "launch", "stop", "install"]` | Tools agents may use on an iOS simulator in Act: tap, swipe, type, press, open (an address), launch, stop and install (an app). Looking is always allowed. |

<!-- /settings -->

`[simulator.android]` in `config.toml`:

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
