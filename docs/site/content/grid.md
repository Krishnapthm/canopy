---
title: arranging panes in a grid
description: Tile view, grids that stay on the canvas, and typing into several terminals at once.
---

Tile view lays the panes on your canvas out as one grid of cells that fills the room between the two sides. You can keep the grid on the canvas as one block, or take it apart again.

![Claude Code, Codex, a terminal and a browser in a grid in tile view](shots/tile-view)

## opening a grid

Press `Cmd+Shift+G`, click **Grid** in the toolbar, or choose **Tile view** from **All tabs and tools** at the end of the tab row.

`Cmd+D` on a terminal opens one too, with the terminal and a new one beside it, and `Cmd+Shift+D` puts the new one below. If you select two or more panes first, the grid holds those. Otherwise it holds the panes on the canvas, apart from popped out and pinned ones. A pane you open while the grid is up joins it. The canvas is locked while the grid is open, and wires are hidden.

## working in the cells

A grid's cells take your clicks and scrolling without being entered first. The cell you are in is lighter. Cells show no pane color unless you set `tile.pane_color` to `border` or `haze`.

- **Swap or split** by dragging a pane's dotted grip onto another. The middle swaps the two, and an edge puts the pane on that side.
- **Resize** by dragging a divider. `Cmd+Option+=`, or **Even out the grid** in the toolbar, splits it evenly again.
- **Fill the grid with one pane** by pressing `Cmd+Shift+Enter`, and again to go back.
- **Go to a pane** by pressing its number in the bottom list.
- **Step out** with `Cmd+Option+Left` and `Right`, or the arrows beside the toolbar. They fit the next pane outside the grid, and the grid stays on the canvas. Step back onto one of its panes to open it again.

`Cmd+Option+Up` and `Down` move between cells, and so do all four when no pane is outside. Set `tile.arrows` to `"stay"` to keep them inside the grid.

The toolbar tucks away below the grid, with its top edge showing. Move the pointer to the bottom edge, or reach it with the keyboard, to bring it up over the cells. Set `tile.toolbar` to `"shown"` to keep it up.

## leaving a grid

How you leave decides where the panes end up.

| To | Do this |
| --- | --- |
| Keep the grid on the canvas as one block | Pinch, hold `Cmd` and scroll, press `Cmd+Esc`, or click **Zoom out, keep the grid** in the toolbar |
| Take it apart, with the panes side by side where the grid was | Press `Cmd+Shift+G`, click **Grid**, or pick **Ungroup** in a pane's right-click menu |

Switching to another space keeps the grid, as zooming out does. Quitting canopy with a grid open saves it that way too.

If you want zooming locked while in a grid, set `tile.zoom_out` to `"ungroup"`. Then only **Grid** leaves it.

## a grid that stays on the canvas

A kept grid sits next to your other panes, and is still there after a restart. You can keep as many as you like.

- **Open it again** by clicking any of its panes. Set `tile.open_on` to `"double_click"` to need two.
- **Move it** by dragging any of its panes. The block moves whole and the others make room.
- **Add to it** by selecting one of its panes together with others, or with another grid, then press `Cmd+Shift+G`. They become one grid, split evenly.
- **Take it apart** by picking **Ungroup** in a pane's right-click menu, or open it and press `Cmd+Shift+G`. The panes stay where the grid was, side by side, each at its own size.

## typing into several terminals at once

Select two or more terminals and press `Cmd+Enter` in [canvas mode](concepts#where-your-work-goes). What you type in one goes to all of them, and they are outlined while this is on. It ends when you press the keys again, press `Escape` in canvas mode, or fewer than two of them stay selected.

> **Careful:** synced agents receive everything you type, including `Enter`.

## config

Tile view is configured under `[tile]` in `config.toml`.

<!-- settings: tile -->

| Key | Default | What it does |
| --- | --- | --- |
| `arrangement` | `"grid"` | Initial split arrangement: grid, columns (side by side), or rows (stacked). |
| `close_dock` | `false` | Hide the file tree, and go back from an open tab, when entering tile view. |
| `pane_color` | `"off"` | How a pane's color shows in the grid: off, border (a solid line inside the cell) or haze (light along its bottom). |
| `restore_dock` | `true` | Bring back the file tree and the tab that were open when leaving tile view. |
| `toolbar` | `"tucked"` | Toolbar in grid mode: tucked away (it comes up at the bottom edge) or always shown. |
| `arrows` | `"leave"` | What Left and Right (pane.go, the carousel's arrows) do in a grid: leave (go to the next pane outside it) or stay (walk its cells). With no pane outside, they walk the cells. |
| `zoom_out` | `"keep"` | What zooming out of a grid does: keep (it stays on the canvas as one block) or ungroup (only the Grid button leaves a grid). |
| `open_on` | `"click"` | What opens a grid that was left on the canvas: a click on any of its panes, or a double_click. |
| `divider_width` | `1.0` | Divider line width in px at zero gap (0..32). |
| `divider_color` | `"border"` | Divider line color as a theme token or #rrggbb[aa]. |
| `focus_border_color` | `"#3b82f6"` | Ring around the selected tiled pane, as a theme token or #rrggbb[aa]. |
| `focus_border_width` | `2.0` | Width of that ring in px (0..8); 0 draws none. |
| `text_zoom` | `0.85` | Text zoom of the tiles when tile view opens (0.5..4, 1 is full size). Cmd+= and Cmd+- change it until you leave, Cmd+0 comes back to it. |
| `animate_drop` | `true` | Slide the drop preview from one target to the next instead of jumping. |
| `drop_color` | `"#3b82f6"` | Color of the preview while dragging a pane over another, or a tab along its row, as a theme token or #rrggbb[aa]. |
| `dim_inactive` | `1.0` | Opacity of unselected tiled panes (0.3..1). |
| `min_pane` | `80.0` | Minimum split size when resizing in px (1..1024). |
| `split_ratio` | `0.5` | Share given to a new split pane (0.05..0.95). |
| `new_pane_cwd` | `"follow"` | Directory for a split terminal: follow the source pane or start at home. |
| `resize_step` | `40.0` | Distance moved by a pane resize shortcut in px (1..1024). |
| `focus_follows_mouse` | `false` | Select and focus a tiled pane when the pointer enters it. |
| `gap` | `0.0` | Gap between cells in tile view in world pixels (0..1024). |
| `focus_grows` | `false` | Give the selected pane more room when entering tile view with the grid arrangement. |

<!-- /settings -->
