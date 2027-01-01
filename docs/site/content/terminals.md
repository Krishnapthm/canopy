---
title: terminal sessions
description: What a terminal pane runs, what closing it stops, and what comes back after a restart.
---

A terminal pane shows a shell or another program that [herdr-core](https://herdr.dev/core), a background program, runs for you. It keeps running when you quit canopy, and closing its pane ends it. [Agents](agents) run in terminals too, so all of this applies to them.

## opening a terminal

Click **Terminal** on the toolbar, press `Cmd+T`, or press `n` in canvas mode. With a browser selected, `Cmd+T` opens another page instead. The new terminal starts in the space's folder.

`Cmd+Shift+T` copies the selected pane instead. If it runs an agent that canopy can start, you get a new session of that agent. Otherwise you get a plain terminal.

![A terminal pane running zsh. It opens at an empty prompt, then runs git log and lists three commits](shots/terminal)

A click selects a terminal so you can move it. Double-click it, or press `Enter`, to type. Press `Cmd+Esc` or click empty canvas to leave.

## closing a pane ends its terminal

Closing a pane stops the program in it. canopy asks first for an agent, and by default for a plain terminal. **Don't ask again** in that question turns it off for plain terminals, which is the `confirm_close` setting. Closing the pane of a [saved command](quick-commands) is the exception. The command keeps running.

To move a terminal off the canvas without ending it, give it its own window. Right-click it and choose **Pop out**. **Bring back** returns it.

`hc ls` in a canopy terminal lists the terminals herdr-core is running.

## copying and reading output

Enter the terminal and drag over the text. It copies when you let go. If a full-screen program grabs the mouse, hold `Shift` while you drag.

A terminal keeps its last 10,000 lines, or fewer when long or heavily colored lines reach 10 MB first. Enter it and scroll up, or press `Cmd+F` to search them. Two seconds after a terminal goes quiet, canopy compresses the history you aren't looking at. Nothing is dropped.

## sizing panes and text

Drag any edge or corner of a terminal pane to resize it.

`Cmd+=` and `Cmd+-` change the text size of the terminal you are in, until canopy restarts. In [tile view](grid) they change the text size of every tile.

## what survives a restart

[herdr-core](https://herdr.dev/core) runs your terminals, not the canopy window. What comes back depends on which of the two stopped.

| What stopped | A terminal running a program | A terminal at a shell prompt |
| --- | --- | --- |
| canopy, when you quit or update it | The program keeps running. The window reconnects to it, with its history. | The same shell keeps running. canopy shows a fresh prompt without the old output. |
| herdr-core, when your Mac restarts or you choose **Quit Completely** | The program ends. A new shell opens in the folder it was last in. | A new shell opens in the folder it was last in. The old output is gone. |

In both cases each terminal returns to its place on the canvas. A terminal whose program had already exited does not.

Agents are programs, so a Mac restart ends them too. A pane that was running Claude Code or Codex comes back as **Paused session**, and **Resume** reopens its conversation. If canopy had not saved which conversation it was, you get the latest one in that folder. Resume works for these two agents only.

Some programs tell herdr-core how to start them again, and those come back by themselves. Start any other program or agent again yourself.

## config

These settings are under `[terminal]` in `config.toml`.

<!-- settings: terminal -->

| Key | Default | What it does |
| --- | --- | --- |
| `confirm_close` | `true` | Ask before closing a plain terminal cell. Running agents always ask. |
| `copy_on_select` | `true` | Copy the selection when you finish dragging over text. |
| `select_modifier` | `"shift"` | Select in a mouse-reporting program with shift, alt or none (no modifier required). |
| `cursor_color` | `"cursor"` | Caret color as a theme token or #rrggbb[aa]. "cursor" follows the theme. |
| `trim_trailing_spaces` | `true` | Trim trailing spaces from copied terminal text. |
| `size` | `[100, 30]` | New terminal pane columns and rows (20..500, 5..200). |
| `font` | unset | Terminal font where the layout leaves it unset. |
| `font_size` | unset | Terminal font size where the layout leaves it unset. |
| `font_ligatures` | `false` | Enable programming ligatures. |
| `line_height` | `1.0` | Terminal row height multiplier (0.8..2). |
| `scroll_speed` | `1.0` | Terminal scroll multiplier (0.1..5). |
| `clipboard_write` | `true` | Allow terminal programs to copy text locally (OSC 52, up to 1 MiB). They can never read the clipboard. |
| `scrollbars` | `true` | Show terminal scrollback thumbs. |
| `minimum_contrast` | `1.0` | Terminal text contrast threshold (1..21). Text below it is drawn near-white or near-black; 1 leaves program colors alone. |

<!-- /settings -->
