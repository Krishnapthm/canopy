---
title: canvas
description: Move around, select panes and put them in order.
---

The canvas has no fixed grid. Put panes where they make sense, zoom out to see everything, and zoom in to work.

## move

- **Pan:** two-finger scroll, or hold `Space` and drag. The **Hand (pan)** tool drags with a plain click.
- **Zoom:** pinch, or hold `Cmd` and scroll.
- **Fit everything:** double-click empty canvas. Double-click again to go back.
- **Fit the selection:** press `f` in [canvas mode](concepts#canvas), or `Cmd+Shift+F` anywhere.

Inside a terminal, scrolling moves its output. Pinch still zooms the canvas.

## select

Click a pane to select it, and `Shift`+click to add more. Drag empty canvas to draw a selection box.

Drag a pane to move it, and its neighbors step aside. Terminal, file and PDF panes drag from anywhere until you double-click inside them. Drag an edge or corner to resize.

## arrange

Right-click empty canvas, choose **Arrange as**, then:

- **Tidy:** a grid that keeps wired panes together.
- **Row** or **Column**.
- **By wires:** parents to the left of their helpers.

`Shift+A` repeats your last choice. `Cmd+Z` undoes the last move or arrange, one step only.

## tile view

Press `Cmd+Shift+G` to see your agents and terminals as a grid at full size. Select two or more first to tile only those. Press it again and your canvas comes back.

![Four panes in a grid in tile view](shots/tile-view)

Drag a pane's dotted grip onto another to swap or split, and drag dividers to resize. `Cmd+Shift+Enter` gives one pane the whole area.

## sync typing

Select two or more terminals and press `Cmd+Enter` in canvas mode. What you type in one goes to all, until you press the keys again.

> **Careful:** synced agents receive everything you type, including `Enter`.
