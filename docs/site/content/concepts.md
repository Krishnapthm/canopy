---
title: concepts
description: The few words that make up Canopy.
---

Learn these first and the rest of the docs make sense.

## canvas

**Space.** A home for one project: a folder, a name, a color and its own canvas. See [spaces](spaces).

**Canvas.** The open, zoomable surface where everything in a space lives. See [canvas](canvas).

**Pane.** Anything on the canvas: a terminal, agent, file, note, image, PDF, browser or simulator. See [panes](panes).

**Canvas mode.** The canvas has the keyboard, so single keys act on panes. A click selects a pane.

**Typing in a pane.** Double-click a terminal and every key goes to it. Press `Cmd+Esc` to come back to canvas mode.

## agents

**Agent.** An AI model that can do things, not only talk. It reads your task, uses a tool, looks at the result and goes again until it is done. That whole trip is a **turn**.

**Context.** Everything the model can see at once. Space is limited, so short and exact beats long.

**Agent states.** Working (spinner), blocked and waiting for you (amber dot), done (finished, not seen yet) or idle. See [agents](agents).

**Wire.** A line between two panes that tells agents who they can reach. It carries no text by itself. See [wiring](wiring).

**Quote.** A selection, such as lines or a page element, that you send to an agent with a note. See [quotes and comments](quotes-and-comments).

**Helper.** A full agent that another agent starts. It sits beside its parent and reports back. See [helpers](helpers).

**Orchestrator.** The one agent that runs the others for you, through a chat at the edge of the window. See [orchestrator](orchestrator).

## herdr-core

A small background program, with the command `hc`, that runs your terminals and agents. The window is only a view onto it, so closing or updating Canopy leaves your work running. Shutting down your Mac does stop it.
