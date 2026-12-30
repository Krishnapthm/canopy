---
title: working inside a pane
description: Open, enter and close panes, and what closing each kind stops.
---

A pane is one item on a space's [canvas](canvas). It can be a [terminal](terminals), an [agent](agents), a [file or note](files), an [image or PDF](images-and-pdfs), a [browser](browser), a [simulator](simulator) (needs Xcode), a [visual](visuals) or one a [mod](layouts-and-mods#your-own-pane) adds. Panes move, select and wire the same way. What closing one does depends on what is in it.

## opening a pane

- Click a button on the toolbar at the bottom of the canvas.
- Press `Cmd+O` in [canvas mode](concepts#where-your-work-goes) to open a file.
- Drag a file onto the canvas.
- Ask an agent to open one next to itself.

![The toolbar at the bottom of the canvas, with the Agent button's name and shortcut above it](shots/toolbar)

When you open a file on the canvas, canopy brings it into view. When an agent does, your view stays where it is, and a toast points to the pane if it is out of sight. Some things open as [tabs](tabs) in front of the canvas instead.

## working inside and leaving

Double-click a pane, or select it and press `Enter`, to work inside it. It takes the room between the sides, and keeps to it as you open or resize them. Leaving puts the pane and your view back as they were. `Enter` on a file also opens it as a tab. Set `canvas.zoom_on_enter` to `false` to enter a pane where it stands.

While you are inside, clicks, keys and scrolling belong to the pane. The canvas does not move, even when you reach the end of the pane's content. Press `Cmd+Esc` or `Cmd+J`, or click outside, to leave.

`Esc` also leaves a file, image, PDF, note, simulator or mod pane. In a terminal, agent or web page, `Esc` belongs to the program.

A pane you have not entered moves when you drag it, and scrolling over it pans the canvas.

## switching to another pane

Press an agent's number in the list along the bottom, or hold `Ctrl` and press `Tab` to step through every pane. See [finding a pane from the bottom list](canvas#finding-a-pane-from-the-bottom-list).

![The pane switcher over the canvas, with each pane's number](shots/switcher)

## what a pane's header shows

A header shows the pane's number, icon, name, path and status, which is a spinner while an agent works, an amber dot when it needs you. Hover or select the pane for its buttons, and hover a button to see its name and shortcut.

You get **Pane color**, **Open as tab** (where the pane can be one), **Fit pane** and **Close**. A browser has its navigation row there. Right-click the pane for more, such as splitting a terminal, **Connect** to draw a [wire](wiring), or finding text in a file. `button_list` below puts those back in the header. Double-click a terminal's name to rename it.

## what closing a pane stops

Click **Close**, or select the pane and press `Backspace`.

| Pane | What happens |
| --- | --- |
| Agent | canopy asks, then ends the agent |
| Terminal | canopy asks, unless you told it to stop asking, then ends what runs in it |
| Pane wired to others | canopy asks whether to close it alone or them too, for terminals and agents |
| Note with text | canopy asks, then deletes the text |
| File with unsaved edits | It stays open until you save or undo them |
| File, image, PDF, browser or simulator | It closes, and your files stay on disk |

Closing the pane of a [saved command](quick-commands) leaves the command running. An agent cannot close a note that holds text.

## what canopy saves

canopy saves each pane's place, size, color and space, plus note text and PDF highlights. Terminals and agents run in [herdr-core](https://herdr.dev/core), so quitting canopy does not stop them. A restart of your Mac does. See [what survives a restart](terminals#what-survives-a-restart).

## config

The bar on top of a pane is configured under `[pane.header]` in `config.toml`.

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

The small bar of buttons beside a pane is configured under `[pane.helper]` in `config.toml`.

<!-- settings: pane.helper -->

| Key | Default | What it does |
| --- | --- | --- |
| `position` | `"top"` | Preferred helper bar edge: top or bottom. |

<!-- /settings -->

The name shown in the header is configured under `[pane.title]` in `config.toml`.

<!-- settings: pane.title -->

| Key | Default | What it does |
| --- | --- | --- |
| `format` | `"{name}"` | Header name template; tokens: {name}, {program}, {title}, {cwd}, {branch}, {agent}, {status}. |
| `detail` | `"{cwd} · {branch}"` | Header detail template; accepts the same tokens as format. |

<!-- /settings -->
