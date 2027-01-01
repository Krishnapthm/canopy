---
title: settings and themes
description: Where a setting is saved, which theme wins and what quitting leaves running.
---

Your settings and shortcuts for canopy are in one file, `config.toml`, and **Settings** (`Cmd+,`) is a window onto it. A change applies as soon as it is saved, and a file with a mistake in it never costs you the settings that already work.

![The Settings window with the Look section open](shots/settings)

## where a setting is saved

The file is `~/.config/canopy/config.toml`, or inside [another app home](files-and-folders#where-the-app-home-is) if you set one. Edit it in **Settings**, by hand, or ask an agent to.

```toml
[terminal]
font_size = 14
size = [120, 32]

[updates]
check = false
```

Every change applies on save except `app.core`, which applies at the next start. A broken file keeps your last good values and shows a toast with the line and column. An unknown key shows a warning that suggests the closest real one, and the rest still applies.

To open the file from the app, go to **Config file** under **General** and click **Open in Canopy**. Each feature's page lists its own settings, the [config reference](config-reference) says which page, and `canopy config` prints them all.

| In **Settings** | What it changes |
| --- | --- |
| **Look** | the layout, themes, canvas color and dots, zoom and fonts |
| **Canvas** | [drawings](drawings), pane numbers, the bottom list, where browsers open, fit and grid behavior |
| **General** | diff view, plans, cookies and links, running in the background, the config file |
| **Keyboard** | what the Option key does |
| **Shortcuts** | [keyboard shortcuts](keys) |
| **Voice** | [dictation](voice) |
| **Alerts** | [notifications and sounds](notifications) |

`Esc` closes the window.

## which theme you see

A theme supplies the colors, and **Appearance** decides whether you get the light or the dark one. **System**, the default, follows your Mac. **Light** and **Dark** hold one.

To pick themes, open **Look** and click one under **Dark** and one under **Light**. **Canopy Dark** and **Canopy Light** are the defaults. To add your own, put a `.json` file in `themes/` in the app home, with `background`, `foreground`, `selection` and 16 `ansi` colors.

A theme you click is saved for the [layout](layouts-and-mods#choosing-and-changing-layouts) you are in, not in `config.toml`. From then on it beats `theme.name` for that layout. So does anything else a layout file sets itself, such as a font. To drop the pick on a shipped layout, run **Reset layout** from the command palette (`Cmd+Shift+P`). That also resets its panel sizes and hidden sides.

## what keeps running after you quit

Quitting canopy leaves your terminals and agents running in [herdr-core](https://herdr.dev/core). A chat turn of the [orchestrator](orchestrator) ends. See [what survives a restart](terminals#what-survives-a-restart).

To keep canopy in the Dock while they run, turn on **Run in Background** under **General**. After you quit, a tile shows how many terminals are running. Its menu has **Open Canopy** and **Quit Completely**.

> **Careful:** **Quit Completely** stops herdr-core, along with every terminal and agent in it. It asks first.

## how much of your plan you have used

The canopy icon in the menu bar lists each agent's plan limits and when they reset. The [spaces strip](spaces#usage-and-quick-commands-in-the-strip) has the same list.

Claude Code reports its limits only to its status line. So when canopy starts, it sets `statusLine` in `~/.claude/settings.json` to its own command. A status line you already had still runs. A canopy started with its own app home leaves the file alone.

## config

Settings for the whole app are under `[app]` in `config.toml`.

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

These settings are under `[theme]` in `config.toml`.

<!-- settings: theme -->

| Key | Default | What it does |
| --- | --- | --- |
| `appearance` | `"system"` | Follow system appearance, or force light or dark. |
| `name` | unset | Theme name or light/dark names; unset follows the layout. |
| `colors` | `{}` | Theme color overrides by name. |

<!-- /settings -->
