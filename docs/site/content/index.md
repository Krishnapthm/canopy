---
title: what is canopy
description: An open source agentic development environment, and what you can put on its canvas.
---

canopy is an open source agentic development environment. It puts coding agents, iOS simulators, files and browsers on one canvas, where you arrange them and connect them to each other.

canopy is very early and a work in progress. It runs on macOS with Apple silicon. Ubuntu and Windows are planned.

![A canopy canvas with agents and terminals, the files on the left and the orchestrator on the right](shots/canvas)

## what goes on the canvas

Each item on the canvas is a [pane](panes).

| pane | what it shows |
|---|---|
| [agent](agents) | A coding agent CLI, such as Claude Code or Codex, running under your own login. |
| [terminal](terminals) | A shell or any terminal program. |
| [file or note](files) | A file from your project, or text you type. |
| [browser](browser) | A web page, such as your dev server. |
| [Simulator or phone](simulator) | A simulated iPhone or iPad, which needs Xcode, or your own Android phone. |
| [image or PDF](images-and-pdfs) | A picture or a document. |
| [visual](visuals) | A drawing made by an agent. |

[Mods](layouts-and-mods), small add-ons written by you or an agent, can add more kinds.

## what agents can do on it

Two agents joined by a [wire](wiring) can message each other. An agent can start [helpers](helpers). You can [quote](quotes-and-comments) a file or a web page to an agent, and review its [plan](plan-review) before it writes code. The [orchestrator](orchestrator) is an agent that operates the canvas when you ask it to.

[herdr-core](https://herdr.dev/core), a separate background program, runs the terminals. Quitting canopy leaves your agents working. Restarting your computer ends them.

## installing

Run this command in a terminal. You also need a coding agent CLI, installed and signed in.

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

[Install canopy](install) lists what the command adds and how to remove it.

## where to go next

- [Your first two agents](quick-start) is a walkthrough from an empty canvas.
- [How canopy works](concepts) explains the words canopy uses.
- [Why canopy](why-canopy) covers the philosophy and the vision.
- [When something breaks](troubleshooting) lists common problems and fixes.
