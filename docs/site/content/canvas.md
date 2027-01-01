---
title: moving around the canvas
description: Pan, zoom, select, arrange and fit the panes on a space's canvas.
---

The canvas is the open surface of a [space](spaces), where each [pane](panes) sits where you put it. canopy saves the place and size of every pane, and moving or arranging them never touches what runs inside. To change how it looks, put a [drawing](drawings) under them.

## panning and zooming

- **Pan** with a two-finger scroll, or hold `Space` and drag. The **Hand (pan)** tool drags with a plain click.
- **Zoom** by pinching, or hold `Cmd` and scroll.
- **Fit everything** by double-clicking empty canvas. Double-click again to go back.
- **Fit the selection** by pressing `f` in [canvas mode](concepts#where-your-work-goes), or `Cmd+Shift+F` anywhere.

A scroll over a pane you [have entered](panes#working-inside-and-leaving) moves what is in it, and the canvas stays still. Over any other pane it pans the canvas. A pinch zooms the canvas, except over a browser or simulator you are inside, where it zooms the page or the device.

## selecting, moving and resizing

Click a pane to select it. `Shift`+click, or click the number in a pane's header, to add or remove one. Drag empty canvas to draw a selection box.

Drag a pane to move it, and its neighbors step aside. A pane you have not entered drags from anywhere. Drag an edge or corner to resize.

With two or more panes selected, the toolbar offers [**Grid**](grid) and [**Connect**](wiring).

## arranging panes

Right-click empty canvas, choose **Arrange as**, then one of these.

- **Tidy** is a grid that keeps wired panes together.
- **Row** or **Column**.
- **By wires** puts parents to the left of their helpers.

`Shift+A` in canvas mode repeats your last choice, and moves only the selected panes if you have some. `Cmd+Z` undoes the last move or arrange, one step only. It does not undo resizing a terminal.

## where new panes go

A new pane lands under your mouse. From a menu or the toolbar it lands beside the pane you are using, or in the middle of the view. It takes the nearest free spot, so no other pane moves. A helper lands beside the agent that started it.

Set `canvas.new_pane_at` to `"focus"` or `"view_center"` to ignore the mouse. With `canvas.push` set to `"off"`, a new pane may cover others instead.

`Cmd+D` splits a terminal to the right and `Cmd+Shift+D` splits it down. The two then fill the screen as a [grid](grid). Set `canvas.split` to `"beside"` to put the new one next to it instead.

## fitting one pane

Select a pane and press `Cmd+Shift+F`, or double-click it to [work in it](panes#working-inside-and-leaving). It sits in the middle of the room between the sides, and stays there as you open or resize them. The other panes line up beside it in number order. Press one of them, or the arrows beside the toolbar, to slide the row to it.

Pan or zoom to put every pane back where it was, or press `Cmd+Shift+F` again to go back to your view too. Your arrangement does not change, and a terminal beside the fitted one keeps its size.

## finding a pane from the bottom list

Every pane has a number that stays while it is open. The list at the bottom shows your agents by number, and pressing one fits that pane. A pane that is open as a [tab](tabs) comes to the front instead. Set `bar.panes` to `"all"` to list every pane.

To pick from cards, hold `Ctrl` and press `Tab`. Press `Tab` again to move, add `Shift` to go back, and let go to pick. `Escape` leaves things as they were. This steps through every pane, whatever the list shows.

## config

These settings are under `[canvas]` in `config.toml`.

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

The list at the bottom is configured under `[bar]`.

<!-- settings: bar -->

| Key | Default | What it does |
| --- | --- | --- |
| `panes` | `"agents"` | What the list at the bottom shows: agents, or all (every pane). Switching panes with the keyboard always goes through all of them. |

<!-- /settings -->
