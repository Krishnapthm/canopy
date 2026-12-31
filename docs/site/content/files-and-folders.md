---
title: files and folders
description: Where canopy keeps your settings, data and terminals.
---

canopy keeps its files in one folder, the app home: `~/.config/canopy`. Set `CANOPY_HOME` to use another one. `XDG_CONFIG_HOME` moves it to `$XDG_CONFIG_HOME/canopy`.

## settings folder

| Path | What it holds |
| --- | --- |
| `config.toml` | Your settings and shortcuts. |
| `layouts/`, `mods/` | [Layouts and mods](layouts-and-mods). |
| `drawings/` | Your [drawings](drawings) and their pictures. |
| `programs.json` | Your own agent and program definitions. |
| `quick-commands.json` | Your global [quick commands](quick-commands). |
| `canvas.json` | Saved canvas data. |
| `comments/` | Saved [comments](quotes-and-comments). |
| `memory/` | The orchestrator's [memory](memory), in plain Markdown. |
| `orchestrator/` | Your [instructions](instructions) for the orchestrator. |
| `chat-attachments/` | Pictures you pasted into the chat. canopy never deletes them. |
| `traces/` | The orchestrator's [traces](traces-and-evals), when you turn them on. |

A space's own quick commands live in `.canopy/commands.json` inside its folder.

## variables

| Variable | What it does |
| --- | --- |
| `CANOPY_HOME` | Picks the app home. |
| `CANOPY_LOG` | Sets the log filter, such as `debug`. |
| `CANOPY_NO_SOUND` | Keeps canopy silent. |
| `CANOPY_SKILL_HOME` | Replaces `~` when finding agent skill folders. |

## herdr-core

Your terminals and agents run in [herdr-core](https://github.com/herdrdev/herdr-core), a small background program. canopy is a window onto it, so closing or updating the app leaves your work running. Terminals stop when you close them, their program exits, or the Mac shuts down.

Its command is `hc`, handy from any terminal:

```sh
hc ls          # running terminals
hc attach t3   # step into one (ctrl+\ to leave)
hc update      # update the core, terminals keep running
```

The installer adds the core if you don't have it. The app never installs or updates it.
