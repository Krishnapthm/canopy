---
title: concepts
description: The few words that make up canopy, and how the pieces connect.
---

Learn these first and the rest of the docs make sense.

## canvas

**Space.** A home for one project: a folder, a name, a color and its own canvas. See [spaces](spaces).

**Canvas.** The open, zoomable surface where everything in a space lives. See [canvas](canvas).

**Pane.** Anything on the canvas: a terminal, agent, file, note, image, PDF, browser, simulator, visual or one a [mod](layouts-and-mods#your-own-pane) adds. See [panes](panes).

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

A small background program, with the command `hc`, that runs your terminals and agents. The window is only a view onto it, so closing or updating canopy leaves your work running. Shutting down your Mac does stop it.

```text
you
 └─ canopy             the window you see
     ├─ herdr-core     runs the terminals
     │   ├─ claude     an agent
     │   ├─ codex      another agent
     │   └─ zsh        a plain shell
     └─ brain          the model behind the orchestrator
```

Agents talk to canopy with the `canopy` command. canopy has no model of its own: your agents use your login, and you pick the orchestrator's [brain](models).

## built with

canopy is a native app written in Rust, with no Electron and no canopy server. It is open source.

| Piece | What it does for you |
|---|---|
| GPUI | Draws the window on the graphics chip. It comes from the Zed editor |
| [herdr-core](https://github.com/herdrdev/herdr-core) | Runs your terminals and agents |
| libghostty | Reads terminal output. It comes from the Ghostty terminal |
| QuickJS | Runs [mods](layouts-and-mods), which are JavaScript |
| Speech framework | Turns your voice into text for [dictation](voice), on macOS 26 |
| WebKit | Shows pages in [browser panes](browser) |
| Xcode | Runs the [iOS simulator](simulator) |
