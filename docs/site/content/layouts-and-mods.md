---
title: layouts and mods
description: Rearrange the window with a JSON file, or draw part of it with your own JavaScript.
---

A **layout** is a JSON file that arranges canopy's window, and a **mod** is a JavaScript program that draws part of it or adds a kind of [pane](panes). Both are plain files in the [app home](files-and-folders), `~/.config/canopy`. canopy applies them when you save, and it does not overwrite your edits without keeping them.

The quickest way to make one is to ask an agent in canopy.

```text
Read ~/.config/canopy/AGENTS.md, then make a pane that lists my spaces.
```

That file is the guide to layouts and mods, installed with the app.

## approving an agent's change

An agent proposes a change to settings, shortcuts, themes, layouts, [drawings](drawings) or mods, and you see it first, as each old and new value or a diff of each file.

- **Apply** writes exactly what you saw, all of it or nothing. If something changed since, nothing is written.
- **Undo** is on the toast that follows. The last 20 changes can be undone, while what they wrote is unchanged.
- **Always allow** covers only the exact settings, shortcuts, themes, layouts and drawings it names, for that agent. A mod is code that runs in canopy, so a proposal with one asks every time. Undo puts its files back, not what it already did.

Set `agents.propose` to `false` to refuse proposals.

## what a mod can do on your Mac

A mod is not sandboxed. It acts with your permissions, and it can do the following.

- read and write your files,
- run any program,
- fetch any URL,
- read and change the clipboard,
- run canopy commands as you, including ones an agent is refused.

canopy does not review or sign a mod, and does not ask before running one. A mod runs when a layout, pane or dialog shows it. In a layout of your own, a new mod folder is added to the window and run as soon as it appears, unless its `mod.json` says `"place": "none"`.

> **Careful:** read every file of a mod or layout you got from someone else before you copy it into the app home.

A dialog that runs whatever command it is given, such as the shipped `confirm`, has `"runs_props": true` in its `mod.json`. Set it on your own mod if it does the same. Then only you can open it or set what it is given, and an agent's `canopy` command is refused.

## choosing and changing layouts

canopy ships two layouts with the same panels. **docked**, the default, sets them edge to edge around the canvas. **islands** floats them over it as rounded cards, and on the left has one card for the window buttons, the space's name, the spaces and the files.

Pick one under **Look** in Settings, press `Cmd+Shift+L` for the next, or set it in `config.toml`.

```toml
[app]
layout = "islands"
```

Your spaces and panes stay as they are.

![The islands layout, with the panels floating over the canvas as cards](shots/islands)

In islands, a side you hide shrinks into an icon in its top corner. Press the icon to bring it back. An amber dot on the left one means something needs you.

![Islands with both sides hidden, leaving the canvas, the tabs and the toolbar](shots/islands-closed)

Hold the bar along the top of the window to move it, in both layouts. Its buttons, tabs and text fields keep working, and the tab row always leaves some room after the last tab to hold it by. Double-click the bar to maximize the window.

In islands the bar reaches over the canvas between the cards. Scrolling there still pans the canvas. Set `window.drag_strip` to `false` to move it only by the cards.

## making a copy you can change

The shipped layouts and mods belong to canopy, so change a copy. In the command palette (`Cmd+Shift+P`), run **Duplicate layout** or **Duplicate mod**. A copy is named `<name>-copy`, is yours, and is never updated. Or name it yourself.

```sh
canopy do layout.clone '{"name":"docked","as":"my-layout"}'
canopy do mod.clone '{"name":"files","as":"my-files"}'
```

A copied layout still uses the shipped mods. To change one of them, copy the mod too and point the layout's `"mod"` at your copy.

If you edit a shipped file anyway, the next start moves your version to `<name>-edited`, puts canopy's back and tells you in a toast. Adding a file to a shipped mod counts as an edit. Panel sizes, hidden sides and the theme you picked by clicking are stored separately and carry over.

## when a layout or mod is broken

A layout file that doesn't parse is not applied. canopy keeps showing the last good version and writes the reason to `layout.error` in the app home.

A mod that fails to load shows its error where it would be. If you save a mistake into a running mod, the old version keeps running and `canopy status` shows the error. A layout that names a mod you don't have starts as **docked**, with a toast.

If a layout locks you out, press `Ctrl+Option+Shift+Esc`, which can't be rebound. canopy renames the shown layout file to end in `.reset-<time>`, forgets its panel sizes and theme pick, and switches to **docked**. Your shortcuts stay.

## writing a mod

A mod is a folder in `mods/` with a `main.js`, and usually a `mod.json`. This one lists your spaces and jumps to the one you click. Put both files in `~/.config/canopy/mods/spaces-list/`.

`mod.json` makes it a kind of pane.

```json
{ "place": "none", "pane": { "label": "Spaces", "icon": "icons/layers.svg" } }
```

`main.js` draws it.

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

Then check it.

```sh
canopy check ~/.config/canopy/mods/spaces-list
```

The check loads the mod once but does not lay it out, so look at it in the app too. The full API is in `canopy.d.ts` next to the guide.

## your own pane

The `pane` block above puts the mod on the canvas beside your agents. Open it from a terminal in canopy.

```sh
canopy pane new mod:spaces-list
```

Without a `pane` block, a mod can be a part of a layout or a dialog. `place` (`right`, `left`, `top`, `bottom` or `none`) and `size`, in pixels, say where a layout of your own adds it. The two shipped layouts never add one.

## config

These settings are under `[window]` in `config.toml`.

<!-- settings: window -->

| Key | Default | What it does |
| --- | --- | --- |
| `drag_strip` | `true` | In a layout with floating panels, hold anywhere along the top of the window to move it, canvas included. Off: only the bare parts of the panels do. |

<!-- /settings -->
