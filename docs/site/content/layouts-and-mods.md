---
title: layouts and mods
description: Reshape the window with plain files, or ask an agent to.
---

A **layout** is a JSON file that arranges the window. A **mod** is a small JavaScript program that draws part of it. Both live in `~/.config/canopy`, and saving one reloads it.

## ask

The quickest way is to tell an agent in Canopy what you want:

```text
Read ~/.config/canopy/AGENTS.md, then move the toolbar to the top.
```

That file is the guide to layouts and mods, installed with the app.

## layouts

Canopy ships two. **Docked** sets the panels edge to edge around the canvas. **Islands** floats the same panels over it as rounded cards. On the left, islands has one card: the window buttons, the space's name, the spaces and the files. Pick a layout under **Look** in Settings, or in `config.toml`:

```toml
[app]
layout = "islands"
```

It changes at once and your spaces, panes and sizes stay as they are.

![The islands layout, with the panels floating over the canvas as cards](shots/islands)

In islands, a side you hide shrinks into an icon in its top corner, and a press on the icon grows it back. The left icon has an amber dot when something needs you. With both sides hidden, only the canvas, the tabs and the toolbar stay. Under a pane's number, a line pulses while that pane works and an amber dot means it needs you.

![Islands with both sides hidden, leaving the canvas, the tabs and the toolbar](shots/islands-closed)

Hold anywhere along the top of the window to move it, even over the canvas between the cards. Scrolling there still pans the canvas. Set `window.drag_strip` to `false` to move it only by the cards.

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

## config

`[window]` in `config.toml`:

<!-- settings: window -->

| Key | Default | What it does |
| --- | --- | --- |
| `drag_strip` | `true` | In a layout with floating panels, hold anywhere along the top of the window to move it, canvas included. Off: only the bare parts of the panels do. |

<!-- /settings -->
