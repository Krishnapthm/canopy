---
title: keyboard shortcuts
description: The shortcuts you use most, and how to change them.
---

Press `?` in canvas mode for the full list, or hold `Cmd` to see each button's key.

## anywhere

| Key | Action |
|---|---|
| `Cmd+Esc` or `Cmd+J` | Leave the pane you are typing in |
| `Cmd+K` or `Cmd+P` | Go to a space, terminal or file |
| `Cmd+Shift+P` | Command palette |
| `Cmd+B` | Show or hide the files and spaces on the left |
| `Cmd+Option+B` or `Cmd+Shift+O` | Show or hide the orchestrator on the right |
| `Cmd+,` | Settings |
| `Cmd+N` | New space |
| `Cmd+1` to `Cmd+9` | Go to a tab, `Cmd+1` is the canvas |
| `Cmd+Option+1` to `Cmd+Option+9` | Go to a space |
| `Cmd+Shift+H` | Home |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Switch panes |
| `Cmd+T` | New terminal, or another page next to a selected browser |
| `Cmd+Shift+T` | New terminal like the selected one |
| `Cmd+D` / `Cmd+Shift+D` | Split right / down |
| `Cmd+W` | Close the open tab, or on the canvas the selected pane |
| `Cmd+Shift+W` | Close the selected pane |
| `Cmd+Shift+F` | Fit the selection |
| `Cmd+Shift+G` | Tile view |
| `Cmd+Shift+Enter` | Zoom one split |
| `Cmd+Option+=` | Split a grid evenly |
| `Cmd+Option` + arrows | Focus the pane in that direction |
| `Cmd+Shift+A` / `Cmd+Z` | Arrange / undo layout |
| `Cmd+=` / `Cmd+-` / `Cmd+0` | Zoom in / out / 100% |

## canvas mode

These work when you are not typing in a pane.

| Key | Action |
|---|---|
| `Enter` | Enter the selected pane or space |
| `n` / `Shift+N` | New terminal / agent menu |
| `t` | New note |
| `Cmd+O` | Open a file |
| `c` | Wire the selected pane, then `Enter` on the other |
| `h` `j` `k` `l` | Select the pane left, down, up, right |
| Arrow keys | Move the selected pane |
| `f` | Fit the selection, press again to go back |
| `Shift+1` / `Shift+0` | Fit everything / 100% |
| `Shift+A` / `a` | Arrange again / choose an arrangement |
| `Cmd+Enter` | Sync input across selected terminals |
| `Backspace` | Close the selection |
| `Esc` | Step back: stop sync, cancel, deselect, then Home |

## change

Open **Settings**, then **Shortcuts**. Click a key and press the new one. `Esc` cancels, `Backspace` clears, and **Reset to default** restores it.

## config

Shortcuts live in `[keys.<section>]` tables. Each table changes only the keys you name and keeps every other shipped binding, so an update can still add new shortcuts for you. Settings > Shortcuts edits this part of the file for you.

```toml
[keys.global]
"cmd-d" = "pane.split:right"        # bind a key to a command
"cmd-shift-d" = ""                  # unbind a shipped key
"cmd-alt-r" = { command = "pane.split", args = { direction = "right" } }

[keys.terminal]
"ctrl-left" = "send:\u001bb"        # type text into the terminal
"cmd-k" = "terminal"                # let the program have the key
```

| Section | Where its keys apply |
| --- | --- |
| `global` | the whole window |
| `terminal` | a focused terminal |
| `canvas-mode` | the canvas when no pane is entered, single keys only (no sequences) |
| `canvas` | any layout with the canvas, which both of canopy's have |
| `"layout:<name>"` | while that layout is shown, for example `"layout:islands"` |
| `"mod:<name>"` | while that mod has focus |

An action is a command with its first argument after a colon (`pane.split:right`), a table with `command` and `args`, `send:<text>`, a mod command (`<mod>.<command>`), or `terminal`. Run `canopy commands` to list every command.
