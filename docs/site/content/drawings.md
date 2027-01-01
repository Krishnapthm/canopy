---
title: putting artwork under your panes
description: Pick a drawing for the canvas, add your own picture, or have the orchestrator draw one.
---

A drawing is artwork on the [canvas](canvas), under your panes, that you can show everywhere or in one space. It is only a backdrop, so changing it leaves your panes and what runs in them alone. canopy ships six, all line patterns, and you can add a picture or have the [orchestrator](orchestrator) draw one.

While a drawing shows, it takes the place of the dot grid, and its color, if it has one, takes the place of the canvas color.

<!-- gap: picture of the drawings gallery and a canvas with a drawing -->

## asking the orchestrator for one

Ask in the chat.

```text
Make the canvas look like a green cutting mat.
```

With the default [`orchestrator.confirm`](actions-and-approvals#when-it-asks-first), it draws at once. With `"always"`, you get a card first. [**Undo**](actions-and-approvals#what-undo-takes-back) in the chat shows what you had before and takes back the change to the drawing's file. If the file was edited since, canopy keeps the file.

An agent without the [orchestrator role](orchestrator#giving-a-terminal-agent-the-role) cannot draw directly. It [proposes](layouts-and-mods#approving-an-agents-change) the drawing, and nothing is written until you apply it, unless you chose **Always allow** for that file.

## choosing one in Settings

Open **Settings**, go to **Canvas** and click a drawing.

- **Everywhere** or **This space** sets where your choice applies. A space with its own drawing keeps it when you change the one everywhere. **Same as everywhere** makes it follow again, and **None** gives a plain canvas.
- **Add picture** copies an image of yours into canopy and shows it. With that picture chosen, pick **Fill**, **Fit** or **Tile**. A tiled picture is at least 64 px on each side.
- **Yours** lists your own drawings, including added pictures and the ones the orchestrator made. Choose one to **Rename**, **Edit file** or **Delete** it.
- **Scenes and pictures** is **Move** by default. They fill the view you first see them in, then pan and zoom with your panes, so you can move past their edges. **Stay still** keeps them filling the canvas. Patterns and tiled pictures always move.
- **Strength** fades the artwork, down to 10%. A drawing's background color stays.

> **Careful:** **Delete** removes the drawing's file, and its pictures unless another drawing shows them. There is no undo.

## writing a drawing file

Each drawing of yours is one file, `drawings/<name>.json` in the [app home](files-and-folders). A name is up to 64 letters, digits, `-` or `_`, and cannot be `none`, `default` or the name of a shipped drawing. One that you add or ask for without naming it gets a name such as `quiet-harbor`.

When you save the file of the drawing on screen, the canvas follows. A save with a mistake leaves the last good drawing there, and a toast says what is wrong.

```json
{
  "title": "Cutting mat",
  "color": "#1d6350",
  "wires": "#bfe6d2",
  "layers": [
    { "kind": "grid", "every": 40, "color": "#d9f0e2", "opacity": 0.2 },
    { "kind": "path", "d": "M0 0 C40 0 40 80 80 80", "stroke": "#d9f0e2" }
  ]
}
```

`color` is the canvas behind the layers, and `wires` colors the [wires](wiring) that have no color of their own. Layers draw in order, the first at the back. A color is `#rrggbb`, `#rrggbbaa`, or a theme color such as `foreground`, which follows light and dark.

Without `size`, layers are placed in canvas pixels and move with the canvas. For a scene, add `size`, such as `[1600, 1000]`, with each side from 500 to 20000. That sheet is scaled to cover the whole canvas in any window, so draw from `0, 0` to its far corner. Its edges may be cropped, and `color` carries on past them.

A layer is one of these kinds. `*` marks a field it needs.

| Layer | Fields |
| --- | --- |
| `grid` | `every`\*, `color`\*, `width` |
| `dots` | `every`\*, `color`\*, `radius` |
| `line` | `from`\*, `to`\*, `color`\*, `width`, `dash` |
| `rect` | `at`\*, `size`\*, `radius`, `fill`, `stroke`, `width` |
| `ellipse` | `at`\* (its center), `radius`\*, `fill`, `stroke`, `width` |
| `path` | `d`\* (SVG path data), `at`, `scale`, `fill`, `stroke`, `width`, `dash` |
| `text` | `at`\*, `text`\* (one line), `color`\*, `size`, `align` (`start`, `center` or `end`), `bold` |
| `image` | `file`\* (in `drawings/`), `fit` (`fill`, `contain` or `tile`) |

A `rect`, `ellipse` or `path` needs a `fill` or a `stroke`. Every layer takes `opacity`, from 0 to 1. Every layer but `image` takes `every`, a number or `[across, down]`, which repeats it over the whole canvas. A repeat fades out as you zoom out, before its copies crowd together.

A file holds up to 256 KB, 200 layers and 20,000 path points.

## config

`canvas.drawing` names the drawing shown everywhere, `canvas.drawing_moves` is **Scenes and pictures**, and `canvas.drawing_opacity` is **Strength**.

```toml
[canvas]
drawing = "cutting-mat"
drawing_moves = false
drawing_opacity = 0.6
```

Their defaults are in the [canvas settings](canvas#config). A space's own choice is saved with its canvas, not in `config.toml`.
