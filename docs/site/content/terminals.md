---
title: terminals
description: Real shells on the canvas that keep running when you close the window.
---

A terminal runs a shell or any program. [Agents](agents) are terminals too, so all of this applies to them.

## open

Click **Terminal** on the toolbar, press `n` in canvas mode, or press `Cmd+T`. It starts in the space's folder.

A click selects a terminal so you can move it. Double-click it, or press `Enter`, to type. Press `Cmd+Esc` or click empty canvas to leave.

`Cmd+Shift+T` starts another copy of whatever the selected pane runs.

## copy

Enter the terminal and drag over the text. It copies when you let go. If a full-screen program grabs the mouse, hold `Shift` while you drag.

## resize

Collapse a terminal into a small pill to keep a dev server or long build out of the way. Right-click and choose **Collapse**, or press `x` in canvas mode. **Expand** brings it back at its old size.

For a second monitor, right-click and choose **Pop out**. **Bring back** returns it.

`Cmd+=` and `Cmd+-` change the text size of the terminal you are in, until Canopy restarts.

## history

A terminal keeps its last 10,000 lines, or fewer when long or heavily colored lines reach 10 MB first. Enter it and scroll up, or search it, to read them.

Leave as many open as you like. Two seconds after one goes quiet, Canopy compresses the history you aren't looking at. Nothing is dropped.

## restart

Your terminals are still there. Plain shells come back with a fresh prompt and no old output, and other programs are as you left them.
