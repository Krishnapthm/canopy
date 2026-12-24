---
title: panes
description: Everything on the canvas is a pane, and they all work alike.
---

Panes move, select, wire and close the same way. The kinds are [terminal](terminals), [agent](agents), [file and note](files), [image and PDF](images-and-pdfs), [browser](browser), [simulator](simulator) (needs Xcode) and [visual](visuals). [Mods](layouts-and-mods) can add more.

## open

- Click a button on the toolbar at the bottom of the canvas.
- Press `Cmd+O` in canvas mode to open a file.
- Drag a file onto the canvas.
- Ask an agent to open one next to itself.

![The toolbar with tools, Terminal, Agent, Open file and Connect](shots/toolbar)

**Browser** and **Simulator** are at the top right and open in the [files panel](files). Use **Move to canvas** to pull one out.

## header

Each pane has its own buttons. Hover one to see its name and shortcut.

On a terminal or agent you get **Split right**, **Split down**, **Zoom** and **Close**. Double-click the name to rename it. **Connect** draws a [wire](wiring).

To color a terminal, right-click it and choose **Color**. Other panes have a color swatch.

## close

Select it and press `Backspace`, or click **Close**.

Terminals and agents ask first, because closing stops what is running. Notes with text ask too, since the text is deleted. Files, images, PDFs, browsers and simulators just close, and your files stay on disk.

## memory

Canopy saves each pane's place, size, color and space, plus things like note text and PDF highlights. Terminals and agents live in [herdr-core](concepts#herdr-core), so they are still running when you reopen the window.
