---
title: canvas
description: Move around, select panes and put them in order.
---

The canvas has no fixed grid. Put panes where they make sense, zoom out to see everything, and zoom in to work. To change how it looks, put a [drawing](drawings) under your panes.

## move

- **Pan:** two-finger scroll, or hold `Space` and drag. The **Hand (pan)** tool drags with a plain click.
- **Zoom:** pinch, or hold `Cmd` and scroll.
- **Fit everything:** double-click empty canvas. Double-click again to go back.
- **Fit the selection:** press `f` in [canvas mode](concepts#canvas), or `Cmd+Shift+F` anywhere.

Inside a terminal, scrolling moves its output. Pinch still zooms the canvas.

## bottom bar

Every pane has a number that stays while it is open. The list at the bottom shows the numbers of your agents, and pressing one fits that pane. In the docked layout, a pane open as a tab comes to the front. Set `bar.panes` to `"all"` to list every pane.

The toolbar in the middle follows what you are doing. With two or more panes selected it offers **Grid** and **Connect**. The arrows beside it step through the panes.

## fit a pane

Double-click a pane to [work in it](panes#enter-and-leave), or select it and press `Cmd+Shift+F`. It sits in the middle of the room between the sides, and stays there as you open or resize them. The other panes line up beside it in number order. Press one of them, or the toolbar's arrows, to slide the row to it.

Pan or zoom to put every pane back where it was, or press `Cmd+Shift+F` again to go back to your view too. Nothing about your arrangement changes, and a terminal beside the fitted one keeps its size.

## switch

Hold `Ctrl` and press `Tab` to see your panes as cards. Press `Tab` again to move, add `Shift` to go back, and let go to pick. `Escape` leaves things as they were.

## select

Click a pane to select it, and `Shift`+click or click another pane's number to add more. Drag empty canvas to draw a selection box.

Drag a pane to move it, and its neighbors step aside. A pane drags from anywhere until you [double-click into it](panes#enter-and-leave). Drag an edge or corner to resize.

## arrange

Right-click empty canvas, choose **Arrange as**, then:

- **Tidy:** a grid that keeps wired panes together.
- **Row** or **Column**.
- **By wires:** parents to the left of their helpers.

`Shift+A` repeats your last choice. `Cmd+Z` undoes the last move or arrange, one step only.

## where new panes go

A new pane lands under your mouse. From a menu or the toolbar it lands beside the pane you are using, or in the middle of the view. It takes the nearest free spot, so no other pane moves. A helper lands beside the agent that started it.

Set `canvas.new_pane_at` to `"focus"` or `"view_center"` to ignore the mouse. With `canvas.push` set to `"off"`, a new pane may cover others instead.

## tile view

Press `Cmd+Shift+G` to see the panes on your canvas as one grid at full size. Select two or more first to tile only those. Popped out and pinned panes stay out of the grid. Wires are hidden while it is up.

![Four panes in a grid in tile view](shots/tile-view)

The grid fills the space between the two sides, with one line between cells. The cell you are in is lighter. Cells show no pane color unless you set `tile.pane_color` to `border` or `haze`.

The toolbar tucks away below the grid, with its top edge showing. Move the pointer to the bottom edge or reach it with the keyboard to bring it up. It never resizes a cell. Set `tile.toolbar` to `"shown"` to keep it up.

Drag a pane's dotted grip onto another to swap or split, and drag dividers to resize. `Cmd+Option+=`, or the button beside **Grid** in the toolbar, splits it evenly again. `Cmd+Shift+Enter` gives one pane the whole area. A pane's number on the bottom list puts you in its cell.

In the grid, `Cmd+Option+Left` and `Right` (or the toolbar's arrows) take you to the next pane outside it, fitted as usual, and the grid stays on your canvas. Step back onto one of its panes to open it again. `Up` and `Down` move between cells, and so do all the arrows when nothing is outside. Set `tile.arrows` to `"stay"` to keep them inside.

`Cmd+D` splits to the right and `Cmd+Shift+D` splits down. From a pane on the canvas, it and the new terminal fill the screen as a grid. Set `canvas.split` to `"beside"` to put the new one next to it instead.

## leave a grid on the canvas

Zoom out and the grid stays on your canvas as one block, next to your other panes. Pinch, hold `Cmd` and scroll, press `Cmd+Esc`, or use the button beside **Grid** in the toolbar. You can leave as many as you like, and they are still there after a restart.

- **Open it again:** click any of its panes. Set `tile.open_on` to `"double_click"` to need two.
- **Move it:** drag any of its panes. The block moves whole and the others make room.
- **Add to it:** select one of its panes with others, or with another grid, then press `Cmd+Shift+G`. They become one grid, split evenly. A pane you open while the grid is up joins it too.
- **Take it apart:** press `Cmd+Shift+G` in the open grid, or pick **Ungroup** in a pane's right-click menu. The panes stay where the grid was, side by side, each at its own size.

If you would rather have zooming locked in a grid, set `tile.zoom_out` to `"ungroup"`. Then only **Grid** leaves it.

## sync typing

Select two or more terminals and press `Cmd+Enter` in canvas mode. What you type in one goes to all, until you press the keys again.

> **Careful:** synced agents receive everything you type, including `Enter`.

## config

`[canvas]` in `config.toml`:

<!-- settings: canvas -->

| Key | Default | What it does |
| --- | --- | --- |
| `color` | unset | Canvas background; unset follows the theme. |
| `dots` | `true` | Show the dot grid on the canvas. A drawing takes its place. |
| `drawing` | unset | The drawing under the panes: crosses, graph, charcoal-mat, cutting-mat, blueprint, drafting-paper or one of your own in drawings/. Unset is the plain canvas. A space can have its own. |
| `drawing_opacity` | `1.0` | How strongly a drawing's lines and shapes show (0.1..1). Its background color stays. |
| `drawing_moves` | `true` | A scene or picture fills the view, then pans and zooms with the panes. Off: it stays still and always fills the canvas. Patterns always move. |
| `fit_padding` | `64.0` | Most side padding of a fitted pane, in px (0..256). The padding is 6% of the room between the sides, up to this. |
| `gap` | `24.0` | Cell and space gap in world pixels (0..1024). |
| `pane_color` | `"auto"` | How a pane's color shows on the free canvas: auto (each layout's own), border (a solid line) or haze (light). |
| `new_pane_at` | `"cursor"` | Where a new pane lands: cursor (under the mouse), focus (beside the pane in use) or view_center. Without a mouse on the canvas it is focus, without a pane in view the view's middle. With canvas.push = off it may cover panes, else it takes the nearest free spot. |
| `split` | `"grid"` | What splitting a pane on the canvas does (pane.split by the user): grid (the two fill the screen as a grid) or beside (the new one opens next to it). |
| `new_browser` | `"tab"` | Where a new browser or simulator opens when nothing says where: tab, or canvas. |
| `focus_border_color` | unset | Color of the selected or entered pane on the free canvas, as a theme token or #rrggbb[aa]; unset follows the pane's own. |
| `random_pane_colors` | `false` | Give each new space a random unused color, which its panes inherit. Off: new spaces are gray and panes have no color until you pick one. |
| `animate_layout` | `true` | Glide panes to their new places (tile view, splits, expanding) instead of jumping. |
| `corner_radius` | unset | Pane corner radius on the free canvas in px (0..32); unset follows the layout. |
| `zoom_on_enter` | `true` | Fit a pane between the sides when you enter it, then restore the previous view when you leave. |
| `push` | `"live"` | Move neighbours live, only on drop, or never so cells overlap (live, drop, off). |
| `space_fill` | `0.04` | Space card tint on Home (0..1). |

<!-- /settings -->

`[bar]`, the list at the bottom:

<!-- settings: bar -->

| Key | Default | What it does |
| --- | --- | --- |
| `panes` | `"agents"` | What the list at the bottom shows: agents, or all (every pane). Switching panes with the keyboard always goes through all of them. |

<!-- /settings -->

`[tile]` in `config.toml`, for tile view:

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
