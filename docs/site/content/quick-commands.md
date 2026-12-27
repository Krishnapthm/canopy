---
title: quick commands
description: Save the commands you run all day and start them with one click.
---

Rest the pointer on the bolt at the foot of the spaces strip, or click it, to see your saved commands, each with a **Start** or **Stop** button.

![The quick commands dropdown with global and space commands](shots/quick-commands)

## save a command

Click **New command**, name it, type something like `docker compose up` and press `Enter`.

- **Global** commands are yours. They run in your home folder and also show in the macOS menu bar.
- **Space** commands run in a project's folder. They live in `.canopy/commands.json`, so your team can share them.

## see how it's going

A pulsing dot means running and a red one means failed. Click **Open** on a row to see the output.

Commands keep running if you quit Canopy. They stop when your computer restarts.

For something you always want on, like `caffeinate -dims`, edit a global command and turn on **Start again when Canopy opens**.

## config

`[quick_commands]` in `config.toml`:

<!-- settings: quick_commands -->

| Key | Default | What it does |
| --- | --- | --- |
| `menu_bar` | `"auto"` | macOS menu bar list of global commands: auto (a section up to submenu_after commands, a submenu above), section, submenu or off. |
| `submenu_after` | `2` | With menu_bar auto, the most commands listed directly in the menu before they move into a submenu (0..20). |
| `running_dot` | `"both"` | Where a small dot shows while any command runs: both (the spaces strip's button and the macOS menu bar icon), top_bar, menu_bar or off. A red dot for a failed run always shows. |
| `pulse` | `true` | Slowly pulse the dot of a running command in the dropdown and the menu bar. |
| `finish_toast` | `true` | Show a toast when a command finishes cleanly while its output is out of view. A failure always toasts. |

<!-- /settings -->
