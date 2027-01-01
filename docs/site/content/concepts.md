---
title: how canopy works
description: How spaces, panes and agents fit together, and what keeps running when you quit.
---

canopy is an agentic development environment that puts a project's agents, terminals, files and browsers on one canvas. The window draws them and remembers where they go. [herdr-core](https://herdr.dev/core), a separate background program, runs the terminals, so your agents keep working when you quit canopy.

Each project gets a [space](spaces), which is a folder with a [canvas](canvas) of its own. Everything you put on the canvas is a [pane](panes).

![The canopy space with its Canvas tab open. Claude Code and Codex run in two panes joined by a wire, the spaces are on the left edge, and the project's files are beside them](shots/parts)

## where your work goes

New terminals and agents open on the canvas, where you can see several at once. A [file](files) you click in the side panel opens in a tab in front of the canvas instead, and so does a new [browser](browser) or [simulator](simulator). Choose the **Canvas** tab to see your panes again. To keep a file beside a terminal, drag it from Finder onto the canvas.

The keyboard belongs either to the canvas or to one pane. In canvas mode, one click selects a pane so you can move it. Double-click a pane and your typing goes to what is inside it. `Cmd+Esc` gives the keyboard back to the canvas. In [tile view](grid) you can work in a pane without entering it first.

## what keeps running

herdr-core owns every terminal and the program in it. When you quit canopy and open it again, the window reconnects to the same terminals. An [agent](agents) such as Claude Code or Codex runs in a terminal, so it is included.

The [orchestrator](orchestrator) is the agent you ask to coordinate the others. Its chat runs in the window, so quitting canopy ends the turn in progress.

Restarting your Mac stops herdr-core and the programs it runs. So does **Quit Completely**, in the menu of the Dock tile canopy can [leave behind](settings#what-keeps-running-after-you-quit). See [what survives a restart](terminals#what-survives-a-restart).

## how agents work together

To give an agent context for a question, [quote](quotes-and-comments) the lines of code or the part of a web page you mean. The agent gets the selection with your question.

A [wire](wiring) tells two agents about each other. Drawing one sends no message. The agents use `canopy send`, `canopy wait` and `canopy read` to exchange messages and read each other's terminal output.

By default, those commands require a wire between the agents. An agent can also reach its [helpers](helpers), the agents it started. The orchestrator can reach them all.

The window makes these [checks](actions-and-approvals) to prevent mistakes. They don't apply to `hc send` or when `orchestrator.enabled` is off. With no window open, a helper can still use `canopy send` to report back to its parent.

## how canopy knows an agent is done

The agent reports its state to herdr-core. canopy shows **working** while the agent is busy and **blocked** when it needs you or reports an error. When a turn ends, canopy shows **done** until you've seen it, then **idle**.

## what canopy is built with

canopy is open source and written in Rust. It runs on macOS today. GPUI draws the window, libghostty-vt reads terminal output and QuickJS runs [mods](layouts-and-mods).

[Browser panes](browser) use WebKit. canopy controls the [iOS simulator](simulator) through Xcode's `simctl` and an Android phone through adb and scrcpy, and uses Apple's Speech framework for [on-device dictation](voice).
