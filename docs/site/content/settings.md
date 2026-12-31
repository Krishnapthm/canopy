---
title: settings
description: Change how canopy looks, sounds and behaves.
---

Press `Cmd+,` to open **Settings**. Your changes save as you make them.

`Tab` moves between controls and `Esc` closes.

![The Settings window with the Look section open](shots/settings)

## pages

| Page | What it changes |
| --- | --- |
| **Look** | the layout, themes, canvas color and dots, zoom and fonts |
| **Canvas** | pane numbers, where browsers open, fit and grid behavior |
| **General** | diff view, plans, the browser, running in the background, the config file |
| **Keyboard** | what the Option key does |
| **Shortcuts** | [keys](keys) |
| **Voice** | [dictation](voice) |
| **Alerts** | [notifications and sounds](notifications) |

## themes

1. Open **Look**.
2. Choose **System**, **Light** or **Dark** under **Appearance**.
3. Click a theme under **Dark** or **Light**.

**Canopy Dark** and **Canopy Light** are the defaults. To remap keys, open **Shortcuts** or read [keys](keys).

## config.toml

Everything you can change lives in `~/.config/canopy/config.toml`. You can edit it yourself or ask an agent to.

```toml
[terminal]
font_size = 14
size = [120, 32]

[updates]
check = false
```

Save the file and canopy applies it. `app.core` is the exception: it applies at the next start.

To open the file from the app, go to **Config file** under **General** and click **Open in Canopy**. Each feature's page lists its own settings, the [config reference](config-reference) says which page, and `canopy config` prints them all.

## errors

A broken file keeps your last good settings and shows a toast with the line and column. An unknown key shows a warning that suggests the closest real one, and the rest still applies.

## background

Your terminals and agents keep running when you quit. To see them in the Dock too, turn on **Run in Background** under **General**. The tile shows how many are running.

> **Careful:** **Quit Completely** in that tile's menu stops the core, along with every terminal and agent in it.

## usage

The canopy icon in the menu bar shows how much of each plan limit your agents have used. To read Claude's limits, canopy sets the status line in `~/.claude/settings.json`. Your previous status line still runs.

## config

`[app]` in `config.toml`, the whole app:

<!-- settings: app -->

| Key | Default | What it does |
| --- | --- | --- |
| `zoom` | `1.0` | Whole app scale (0.5..3). |
| `run_in_background` | `false` | On macOS, keep a Canopy Dock tile after Quit while terminals run. The menu bar icon shows whenever Canopy is open. |
| `desktop_notifications` | `true` | Show desktop notifications (macOS, and Linux through notify-send) for agent alerts when Canopy is in the background. |
| `sounds` | `{ enabled = true }` | Attention sounds: enabled, done and blocked file overrides. |
| `layout` | `"docked"` | The window's layout: docked (panels beside the canvas), islands (panels float over it), or the name of your own in layouts/. |
| `core` | unset | Core binary override, read at startup. Unset: PATH, the login shell's PATH, then the usual install folders. |
| `ui_font` | unset | Panel font where the layout leaves it unset. |
| `option_as_alt` | `"auto"` | macOS Option key in terminals: auto (Alt on US, US International, ABC and ABC-India layouts, else types characters), on, off, or only the left or right key. |

<!-- /settings -->

`[theme]` in `config.toml`:

<!-- settings: theme -->

| Key | Default | What it does |
| --- | --- | --- |
| `appearance` | `"system"` | Follow system appearance, or force light or dark. |
| `name` | unset | Theme name or light/dark names; unset follows the layout. |
| `colors` | `{}` | Theme color overrides by name. |

<!-- /settings -->
