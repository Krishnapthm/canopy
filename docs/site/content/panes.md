---
title: panes
description: Everything on the canvas is a pane, and they all work alike.
---

Panes move, select, wire and close the same way. The kinds are [terminal](terminals), [agent](agents), [file and note](files), [image and PDF](images-and-pdfs), [browser](browser), [simulator](simulator) (needs Xcode) and [visual](visuals). [Mods](layouts-and-mods#your-own-pane) can add more.

## open

- Click a button on the toolbar at the bottom of the canvas.
- Press `Cmd+O` in canvas mode to open a file.
- Drag a file onto the canvas.
- Ask an agent to open one next to itself.

![The toolbar at the bottom of the canvas](shots/toolbar)

**Browser** and **Simulator** on the toolbar open on the canvas. From the tab row's **+** menu they open as tabs, and so does **Open file** on the canvas. **Add to canvas** or **Move to canvas** pulls a tab out, and **Open as tab** puts it back. A terminal or agent tab keeps the pane's header and right-click menu, and **Fit pane** there brings it back to the canvas, fitted.

Every pane can be a tab, terminals and agents too. A terminal keeps running and takes your typing while its tab shows. Closing the tab closes the pane, the same as **Close**.

The tab row starts with **Canvas**. The arrow at its end lists every tab and holds Tile view and the orchestrator.

## enter and leave

Double-click a pane, or select it and press `Enter`, to work inside it. It takes the room between the sides, and keeps to it as you open or resize them. Leaving puts the pane and your view back as they were. A file opens as a tab with `Enter`.

Set `canvas.zoom_on_enter` to `false` to enter a pane where it stands.

While you are inside, clicks, keys and scrolling belong to the pane. The canvas does not move, even when you reach the end of the pane's content. Press `Cmd+Esc` or `Cmd+J`, or click outside, to leave.

`Esc` also leaves a file, image, PDF, note, simulator or mod pane. In a terminal, agent or web page `Esc` belongs to the program.

A pane you have not entered moves when you drag it, and scrolling over it pans the canvas.

## switch

The list along the bottom names every agent by its number, with a spinner or an amber dot for the agents. Press one to bring it up, or hold `Ctrl` and press `Tab` to step through them.

![The pane switcher over the canvas, with each pane's number](shots/switcher)

## header

A header shows the pane's number, icon, name, path and status: a spinner while an agent works, an amber dot when it needs you. Hover or select the pane for its buttons. Hover a button to see its name and shortcut.

You get **Pane color**, **Open as tab**, **Fit pane** and **Close**. Right-click the pane for everything else it can do, such as splitting a terminal, **Connect** to draw a [wire](wiring), or finding text in a file. `button_list` below puts any of those back in the header. Double-click a terminal's name to rename it.

## close

Select it and press `Backspace`, or click **Close**.

Terminals and agents ask first, because closing stops what is running. Notes with text ask too, since the text is deleted. Files, images, PDFs, browsers and simulators just close, and your files stay on disk.

## memory

canopy saves each pane's place, size, color and space, plus things like note text and PDF highlights. Terminals and agents live in [herdr-core](concepts#herdr-core), so they are still running when you reopen the window.

## config

`[pane.header]` in `config.toml`, the bar on top of a pane:

<!-- settings: pane.header -->

| Key | Default | What it does |
| --- | --- | --- |
| `position` | `"top"` | Terminal pane header edge: top, bottom or hidden. |
| `buttons` | `"hover"` | Header controls: on hover, always or never. |
| `button_list` | `["color", "open_as_tab", "fit", "close"]` | Header buttons in order: color, open_as_tab, fit, close, split_right, split_down, zoom, connect, orchestrator, source, search. Each shows only where it applies. |
| `show_grip` | `true` | Show the grip for swapping panes in tile view. |
| `show_status` | `true` | Show agent activity in the header. |
| `show_number` | `true` | Show each pane's number at the start of its header. |
| `height` | `40.0` | Header height at 100% canvas zoom (20..48 px). |

<!-- /settings -->

`[pane.helper]` in `config.toml`, the small bar of buttons beside a pane:

<!-- settings: pane.helper -->

| Key | Default | What it does |
| --- | --- | --- |
| `position` | `"top"` | Preferred helper bar edge: top or bottom. |

<!-- /settings -->

`[pane.title]` in `config.toml`, the name shown in the header:

<!-- settings: pane.title -->

| Key | Default | What it does |
| --- | --- | --- |
| `format` | `"{name}"` | Header name template; tokens: {name}, {program}, {title}, {cwd}, {branch}, {agent}, {status}. |
| `detail` | `"{cwd} · {branch}"` | Header detail template; accepts the same tokens as format. |

<!-- /settings -->
