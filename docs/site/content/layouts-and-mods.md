---
title: layouts and mods
description: Reshape the window with plain files, or ask an agent to.
---

A **layout** is a JSON file that arranges the window. A **mod** is a small JavaScript program that draws part of it. Both live in `~/.config/canopy`, and saving one reloads it.

## ask

The quickest way is to tell an agent in canopy what you want:

```text
Read ~/.config/canopy/AGENTS.md, then move the toolbar to the top.
```

That file is the guide to layouts and mods, installed with the app.

## proposals

An agent proposes its change to settings, shortcuts, themes, layouts, [drawings](drawings) or mods, and you see it first: each old and new value, or a diff of each file.

- **Apply** writes exactly what you saw, all of it or nothing. If something changed since, nothing is written.
- A toast offers **Undo**. The last 20 can be undone, while what they wrote is unchanged.
- A mod is code that runs in canopy, so a proposal with one asks every time. Undo puts its files back, not what it already did.
- **Always allow** covers only the exact settings, shortcuts, themes and layouts it names, for that agent.

Set `agents.propose = false` to refuse proposals.

## layouts

canopy ships two. **Docked** sets the panels edge to edge around the canvas. **Islands** floats the same panels over it as rounded cards. On the left, islands has one card: the window buttons, the space's name, the spaces and the files. Pick a layout under **Look** in Settings, or in `config.toml`:

```toml
[app]
layout = "islands"
```

It changes at once and your spaces, panes and sizes stay as they are.

![The islands layout, with the panels floating over the canvas as cards](shots/islands)

In islands, a side you hide shrinks into an icon in its top corner. Press the icon to bring it back. An amber dot on the left one means something needs you.

![Islands with both sides hidden, leaving the canvas, the tabs and the toolbar](shots/islands-closed)

Hold the bar along the top of the window to move it, in both layouts. Its buttons, tabs and text fields keep working, and the tab row always leaves some room after the last tab to hold it by. Double-click the bar to maximize the window.

In islands the bar reaches over the canvas between the cards. Scrolling there still pans the canvas. Set `window.drag_strip` to `false` to move it only by the cards.

To make your own:

1. Press `Cmd+Shift+P` and run **Duplicate layout**.
2. Edit `layouts/docked-copy.json` and save.

Change the copy, not the original. Shipped layouts and mods are replaced on every start, and an original you edited is moved aside under a new name.

If a layout locks you out, press `Ctrl+Option+Shift+Esc` to get the default back.

## mods

> **Careful:** a mod has your full access. It can read files and run programs, so read one before you install it.

This one lists your spaces and jumps to the one you click. Create two files in `~/.config/canopy/mods/spaces-list/`.

`mod.json` says where it first appears:

```json
{ "place": "right", "size": 240 }
```

`main.js` draws it:

```js
import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { spaces, theme, run } from "canopy";

export default class SpacesList extends View {
  render() {
    const t = theme();
    return v_flex().size_full().bg(t.surface).p(10).gap(4).children(
      spaces().map((s) =>
        div().id(`space-${s.id}`).text_color(s.active ? t.foreground : t.muted)
          .on_click(() => run("space.select", { id: s.id }))
          .child(s.name)));
  }
}
```

Then check it:

```sh
canopy check ~/.config/canopy/mods/spaces-list
```

If your mod runs a command named in its props, add `"runs_props": true` to `mod.json`. Then agents cannot open it or change its props.

The check loads the mod but does not lay it out, so look at it in the app too. The full API is in `canopy.d.ts` next to the guide. To start from a shipped mod, run **Duplicate mod**.

## your own pane

A mod can also be a new kind of pane, on the canvas beside your agents. Give the one above a `pane` block in `mod.json`:

```json
{ "place": "none", "pane": { "label": "Spaces", "icon": "icons/layers.svg" } }
```

Then run `canopy pane new mod:spaces-list` in a canopy terminal.

## config

`[window]` in `config.toml`:

<!-- settings: window -->

| Key | Default | What it does |
| --- | --- | --- |
| `drag_strip` | `true` | In a layout with floating panels, hold anywhere along the top of the window to move it, canvas included. Off: only the bare parts of the panels do. |

<!-- /settings -->
