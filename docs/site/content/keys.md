---
title: keyboard shortcuts
description: The default shortcuts on macOS, where each one works and how to change it.
---

A shortcut runs a canopy command, types text into a terminal or passes the key to the program in it. You can change or remove any of them but the [layout reset](layouts-and-mods#when-a-layout-or-mod-is-broken), and the ones you leave alone keep their defaults across updates.

Which shortcut a key runs depends on where the keyboard is. The tables give the defaults in **docked** and **islands**. Press `Cmd+/` for the list in the app, or hold `Cmd` to see each button's key. For mouse and trackpad gestures, see [moving around the canvas](canvas).

## keys that work anywhere

These work on the canvas and inside a pane.

| Key | Action |
| --- | --- |
| `Cmd+K` or `Cmd+P` | Go to a space, terminal or file |
| `Cmd+Shift+P` | Command palette |
| `Cmd+/` or `Cmd+Shift+/` | List of shortcuts |
| `Cmd+,` | Settings |
| `Cmd+N` | New space |
| `Cmd+Q` | Quit |
| `Cmd+H` / `Cmd+Option+H` | Hide canopy / hide other apps |
| `Cmd+Shift+L` | Next layout |
| `Cmd+B` | Show or hide the files on the left |
| `Cmd+Option+B` or `Cmd+Shift+O` | Show or hide the orchestrator |
| `Cmd+Shift+Space` | Start or stop dictation |
| `Cmd+F` | Find in the open file, or search the terminal you are in |
| `Cmd+1` to `Cmd+9` | Go to a tab, `Cmd+1` is the canvas |
| `Cmd+Shift+[` / `Cmd+Shift+]` | Previous / next tab |
| `Ctrl+1` to `Ctrl+9` or `Cmd+Option+1` to `Cmd+Option+9` | Go to a space |
| `Cmd+Option+[` / `Cmd+Option+]` | Previous / next space |
| `Cmd+[` / `Cmd+]` | Previous / next agent |
| `F2` / `Shift+F2` | Rename the tab / space |

## panes and the canvas

| Key | Action |
| --- | --- |
| `Cmd+Esc` or `Cmd+J` | Leave the pane you are typing in |
| `Cmd+Enter` | Open the selected terminal and type in it |
| `Cmd+Shift+Enter` | Zoom the terminal pane, or fill the grid with it |
| `Cmd+T` | New terminal, or another page beside a selected browser |
| `Cmd+Shift+T` | New terminal running what the selected one runs |
| `Cmd+D` / `Cmd+Shift+D` | New terminal to the right / below |
| `Cmd+Option+N` | New note |
| `Cmd+W` | Close the tab in front, or on the canvas the selected pane |
| `Cmd+Shift+W` | Close the pane |
| `Cmd+A` | Select all terminals, or all text in the terminal you are in |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Switch panes |
| `Cmd+Option` + arrows | Focus the pane in that direction |
| `Cmd+Option+Shift` + arrows | Swap with the pane in that direction |
| `Cmd+Ctrl` + arrows | Resize the pane in a grid |
| `Cmd+Option+=` | Split a grid evenly |
| `Cmd+Shift+G` | [Tile view](grid) |
| `Cmd+Shift+F` | Fit the selection |
| `Cmd+Shift+A` | Arrange |
| `Cmd+Z` | Undo the last move or arrange |
| `Cmd+Shift+H` | Home |
| `Cmd+Shift+1` / `2` / `3` | Show agents / everything / plain terminals |
| `Cmd+=` / `Cmd+-` / `Cmd+0` | Zoom in / out / 100% (`Ctrl` works too) |
| `Cmd+Option+I` or `Ctrl+Shift+I` | Inspect the browser pane |

## canvas mode

These work when the canvas has the keyboard, not a pane. Here a plain key with no shortcut does nothing.

| Key | Action |
| --- | --- |
| `Enter` | Enter the selected pane or space |
| `Esc` | Step back through stop sync, cancel, deselect, then Home |
| `h` `j` `k` `l` | Select the pane left, down, up, right |
| `Tab` / `Shift+Tab` | Select the pane right / left |
| Arrow keys | Move the selected pane |
| `n` / `Shift+N` | New terminal / agent menu |
| `t` | New note |
| `Cmd+O` | Open a file |
| `c` | Wire the selected pane, then `Enter` on the other |
| `Cmd+Enter` | Type into all selected terminals at once, or stop |
| `f` or `Shift+2` | Fit the selection, press again to go back |
| `Shift+1` / `Shift+0` | Fit everything / 100% |
| `Shift+A` / `a` | Arrange again / choose an arrangement |
| `=` | Give the selected panes the standard size |
| `v` | Turn the hand tool off |
| `Cmd+A` | Select all terminals |
| `Backspace` or `Delete` | Close the selection |
| `?` | List of shortcuts |
| `q` | Quote selected PDF text, or comment on the image |
| `/` | Find in the PDF |
| `m` / `Shift+M` | Highlight in the PDF / clear highlights |
| `[` / `]` | Previous / next PDF page |

## inside a terminal

| Key | Action |
| --- | --- |
| `Cmd+C` / `Cmd+V` | Copy / paste |
| `Cmd+F` | Search the screen and history |
| `Cmd+A` | Select everything |
| `Option+Left` / `Option+Right` | Back / forward one word |
| `Cmd+Left` / `Cmd+Right` | Start / end of the line |
| `Option+Backspace` | Delete the word before the cursor |
| `Cmd+Backspace` | Delete to the start of the line |

## changing a shortcut

Open **Settings**, then **Shortcuts**. Click a key and press the new one. `Esc` cancels and `Backspace` clears. canopy refuses a key that another action in the same section already has. **Reset** restores one action, and **Reset all shortcuts** restores the shipped keys.

## config

Shortcuts are saved in `[keys.<section>]` tables in `config.toml`. Each table changes only the keys you name. **Shortcuts** in Settings edits these tables for you.

```toml
[keys.global]
"cmd-alt-r" = { command = "pane.split", args = { direction = "right" } }
"cmd-n" = ""                        # unbind a shipped key

[keys.canvas]
"cmd-d" = "pane.split:down"

[keys.terminal]
"ctrl-left" = "send:\u001bb"        # type text into the terminal
"cmd-k" = "terminal"                # let the program have the key
```

| Section | Where its keys apply |
| --- | --- |
| `global` | the whole window |
| `canvas` | a layout with the canvas, which both of canopy's have |
| `canvas-mode` | the canvas when no pane is entered, single keys only |
| `terminal` | a focused terminal |
| `"layout:<name>"` | while that layout is shown, for example `"layout:islands"` |
| `"mod:<name>"` | while that mod has focus |

The more specific section wins over `global`. So to change `Cmd+W`, `Cmd+T` or `Cmd+1` in the shipped layouts, set it under `canvas`.

An action is a command with its first argument after a colon (`pane.split:right`), a table with `command` and `args`, `send:<text>`, a mod command (`<mod>.<command>`), or `terminal`. Run `canopy commands` to list every command.
