---
title: terminals
description: Real shells on the canvas that keep running when you close the window.
---

A terminal runs a shell or any program. [Agents](agents) are terminals too, so all of this applies to them.

## open

Click **Terminal** on the toolbar, press `n` in canvas mode, or press `Cmd+T`. It starts in the space's folder.

A click selects a terminal so you can move it. Double-click it, or press `Enter`, to type. Press `Cmd+Esc` or click empty canvas to leave.

`Cmd+Shift+T` starts another copy of whatever the selected pane runs.

## copy

Enter the terminal and drag over the text. It copies when you let go. If a full-screen program grabs the mouse, hold `Shift` while you drag.

## resize

Collapse a terminal into a small pill to keep a dev server or long build out of the way. Right-click and choose **Collapse**, or press `x` in canvas mode. **Expand** brings it back at its old size.

For a second monitor, right-click and choose **Pop out**. **Bring back** returns it.

`Cmd+=` and `Cmd+-` change the text size of the terminal you are in, until Canopy restarts.

## history

A terminal keeps its last 10,000 lines, or fewer when long or heavily colored lines reach 10 MB first. Enter it and scroll up, or search it, to read them.

Leave as many open as you like. Two seconds after one goes quiet, Canopy compresses the history you aren't looking at. Nothing is dropped.

## restart

Your terminals are still there. Plain shells come back with a fresh prompt and no old output, and other programs are as you left them.

## config

`[terminal]` in `config.toml`:

<!-- settings: terminal -->

| Key | Default | What it does |
| --- | --- | --- |
| `confirm_close` | unset | Ask before closing a plain terminal cell. |
| `copy_on_select` | `true` | Copy the selection when you finish dragging over text. |
| `select_modifier` | `"shift"` | Select in a mouse-reporting program with shift, alt or none (no modifier required). |
| `cursor_color` | `"cursor"` | Caret color as a theme token or #rrggbb[aa]. "cursor" follows the theme. |
| `trim_trailing_spaces` | `true` | Trim trailing spaces from copied terminal text. |
| `size` | `[100, 30]` | New expanded terminal columns and rows (20..500, 5..200). |
| `font` | unset | Terminal font where the layout leaves it unset. |
| `font_size` | unset | Terminal font size where the layout leaves it unset. |
| `font_ligatures` | `false` | Enable programming ligatures. |
| `line_height` | `1.0` | Terminal row height multiplier (0.8..2). |
| `scroll_speed` | `1.0` | Terminal scroll multiplier (0.1..5). |
| `clipboard_write` | unset | Allow terminal programs to copy text locally. |
| `scrollbars` | unset | Show terminal scrollback thumbs. |
| `minimum_contrast` | `1.0` | Terminal text contrast threshold (1..21). |

<!-- /settings -->
