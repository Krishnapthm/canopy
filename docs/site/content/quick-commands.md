---
title: saved commands
description: Save a shell command once, start it with one click and check on it from anywhere.
---

A saved command is a named, one-line shell command that canopy runs in a terminal of its own, off the canvas. It keeps running when you quit canopy, and when it ends its output stays there in an open shell.

Rest the pointer on the bolt at the foot of the spaces strip, or click it, to see your commands. Without the strip, **Quick commands** is in the **All tabs and tools** menu at the end of the tab row.

![The quick commands dropdown with global and space commands](shots/quick-commands)

## where a command is kept and runs

| Kind | Runs in | Saved in | Use it for |
| --- | --- | --- | --- |
| **Global** | your home folder | `quick-commands.json` in the [app home](files-and-folders) | your own commands, from any space |
| **Space** | the space's folder | `.canopy/commands.json` in that folder | a project's commands, which you can commit for your team |

Space commands need a space with a folder on this Mac. Global commands also show in the macOS menu bar.

A `.canopy/commands.json` that comes with a project cannot start anything by itself. Its commands run when you start them, so read one before you do.

## saving a command

Click **New command** under **Global** or your space, give it a name and a command such as `docker compose up`, and press `Enter`. This saves it without running it. A name takes up to 40 characters and a command up to 1,000. Click a command's name to edit it.

## starting, checking and stopping

Click **Start**. A pulsing dot means the command is running, a red one means it failed and shows the exit code. Interrupting it with `Ctrl+C` does not count as a failure. canopy shows a toast when a command fails, or finishes while you aren't looking at its output.

**Open** on a row shows the output. **Stop** ends the command and its terminal, output included. Closing a pane that shows the command only puts it back in the list.

After a command finishes, its shell stays open, and **Start** runs it again there. **Remove** waits until that terminal is gone. **Open** it, choose **keep** if it opened over your current view, then press **Stop** on the pane.

## after a restart

Restarting your Mac or choosing **Quit Completely** stops your commands. For one you want back, such as `caffeinate -dims`, edit a global command and turn on **Start again when Canopy opens**. canopy then starts it at launch if it has no terminal. Space commands have no such option.

## config

These settings are under `[quick_commands]` in `config.toml`.

<!-- settings: quick_commands -->

| Key | Default | What it does |
| --- | --- | --- |
| `menu_bar` | `"auto"` | macOS menu bar list of global commands: auto (a section up to submenu_after commands, a submenu above), section, submenu or off. |
| `submenu_after` | `2` | With menu_bar auto, the most commands listed directly in the menu before they move into a submenu (0..20). |
| `running_dot` | `"both"` | Where a small dot shows while any command runs: both (the spaces strip's button and the macOS menu bar icon), top_bar, menu_bar or off. A red dot for a failed run always shows. |
| `pulse` | `true` | Slowly pulse the dot of a running command in the dropdown and the menu bar. |
| `finish_toast` | `true` | Show a toast when a command finishes cleanly while its output is out of view. A failure always toasts. |

<!-- /settings -->
