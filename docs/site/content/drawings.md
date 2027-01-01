---
title: drawings
description: Put artwork under your panes, from a cutting mat to anything the orchestrator can draw.
---

A drawing is artwork on the canvas, under your panes, sharp at every zoom. A pattern repeats without end, and a scene fills the whole canvas. canopy comes with six, and the [orchestrator](orchestrator) can draw you more.

```text
Make the canvas look like a green cutting mat.
```

It draws at once. Press **Undo** in the chat to put the old canvas back.

## gallery

Open **Settings** and go to **Canvas**. Click a drawing to use it.

- **Everywhere** or **This space:** give one space its own look and leave the rest.
- **Add picture:** copies an image of yours into canopy and shows it. Choose **Fill**, **Fit** or **Tile** under the gallery.
- **Yours:** the pictures you added and everything the orchestrator drew. Each can be renamed, edited or deleted.
- **Scenes and pictures:** **Move** pans and zooms them with your panes. **Stay still** keeps them filling the canvas like a wallpaper.
- **Strength:** turn the artwork down until your terminals are easy to read.

A new drawing gets a short name such as `quiet-harbor`, unless you or the orchestrator pick one. While a drawing shows, it takes the place of the dot grid, and its color takes the place of the canvas color.

## files

Each drawing of yours is one file, `drawings/<name>.json` in the [app home](files-and-folders). Save it and the canvas follows. A mistake keeps the last good one and tells you what is wrong.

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

`color` is the canvas and `wires` colors the wires that have none of their own. Layers draw in order, the first at the back. A color is `#rrggbb`, `#rrggbbaa`, or a theme color such as `foreground`, which follows light and dark.

For a scene, add `size`, such as `[1600, 1000]`. That sheet is scaled to cover the whole canvas in any window, so draw from `0, 0` to its far corner. Its edges may be cropped, and `color` carries on past them. Without `size`, layers sit on the canvas itself and move with it.

Lengths are canvas pixels, or the sheet's with `size`, and `*` marks what a layer needs:

| Layer | Fields |
| --- | --- |
| `grid` | `every`\*, `color`\*, `width` |
| `dots` | `every`\*, `color`\*, `radius` |
| `line` | `from`\*, `to`\*, `color`\*, `width`, `dash` |
| `rect` | `at`\*, `size`\*, `radius`, `fill`, `stroke`, `width` |
| `ellipse` | `at`\* (its center), `radius`\*, `fill`, `stroke`, `width` |
| `path` | `d`\* (SVG path data), `at`, `scale`, `fill`, `stroke`, `width`, `dash` |
| `text` | `at`\*, `text`\*, `color`\*, `size`, `align`, `bold` |
| `image` | `file`\* (in `drawings/`), `fit`: `fill`, `contain` or `tile` |

Every layer takes `opacity`. Every layer but `image` takes `every`, a number or `[across, down]`, which repeats it over the whole canvas.

A file holds up to 256 KB and 200 layers. For an intricate pattern, have a script write the file.

## config

`canvas.drawing` names the drawing shown everywhere, `canvas.drawing_moves` lets scenes move with your panes, and `canvas.drawing_opacity` is the strength. They are in the [canvas settings](canvas#config). Agents other than the orchestrator [propose a drawing](layouts-and-mods) and you approve it first.
