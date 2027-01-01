---
title: tabs and side panels
description: What opens in front of the canvas, how to move it there and back, and the side panels.
---

The tab row switches what fills the middle of the window. That is your [canvas](canvas), which is the first tab, or something opened in front of it. A tab covers the canvas without moving or stopping anything on it. Each [space](spaces) has its own tabs.

## what opens as a tab

| Opens as a tab | Opens on the canvas |
| --- | --- |
| A file you click in the [file column](files) | **Terminal**, **Agent** or **Open file** from the **+** menu |
| **Browser** or **Simulator** from the **+** menu | **Browser** or **Simulator** from the toolbar |
| **Changes** from the **+** menu | A file you drag in, or open with `Cmd+O` in canvas mode |

The **+** is **New tab**, at the end of the tabs. To open new browsers and simulators on the canvas instead, set `canvas.new_browser` to `"canvas"`.

## moving a pane between a tab and the canvas

A terminal, agent, browser, simulator, image, PDF or [mod](layouts-and-mods) pane such as **Changes** is either on the canvas or in a tab. **Open as tab** on the pane moves it into the tab row. In the tab, **Move to canvas** puts it back where it stood. On a browser or simulator tab the button is **Add to canvas**. A terminal keeps running and takes your typing while its tab shows. Its tab keeps the pane's header and right-click menu, and **Fit pane** there brings it back to the canvas, fitted.

A text file can be in both places. **Open as tab** on its pane opens a tab and leaves the pane. **Move to canvas** under **⋯** on a file tab puts a pane on the canvas and keeps the tab.

## switching and closing tabs

Click a tab, or press `Cmd+1` to `Cmd+9`, where `Cmd+1` is **Canvas**. Drag a tab to change the order. **All tabs and tools**, the arrow at the end of the row, lists every tab.

`Cmd+W`, or the close button on a tab, closes it. Closing the tab of a terminal, browser, simulator or other pane closes the pane itself, so move it to the canvas first if you want to keep it. A file stays on disk, and canopy asks before discarding unsaved changes.

A browser pane you expand also gets a tab. Closing that one puts the page back in its pane.

## the side panels

The spaces strip and the [file column](files) are on the left, and the [orchestrator](orchestrator) is on the right. They are not tabs, so they stay while you switch between tabs.

- `Cmd+B` shows or hides the files.
- `Cmd+Shift+O` or `Cmd+Option+B` shows or hides the orchestrator.
- Drag the inner edge of the file column or the orchestrator to resize it.

In a narrow window the orchestrator covers the window instead of standing beside the canvas, and canopy tells you when there is no room to show the files.

## docked and islands

The two shipped layouts hold the same tabs and panels. **docked** sets the panels edge to edge around the canvas, and **islands** floats them over it as rounded cards. In islands, hiding the left side takes the spaces strip with the files, and a corner icon brings it back. See [layouts](layouts-and-mods#choosing-and-changing-layouts).
