---
title: tech stack
description: What Canopy is built with, and why.
---

A native Mac app in Rust, plus a tiny background program that keeps your terminals alive. No Electron, no Canopy server.

## pieces

| Piece | What it does for you |
|---|---|
| Rust | Keeps the app fast and light |
| GPUI | Draws the window on the graphics chip, so a busy canvas stays smooth. It comes from the Zed editor |
| [herdr-core](https://github.com/herdrdev/herdr-core) | Runs your terminals and agents, so closing the window stops nothing |
| libghostty | Reads terminal output. It comes from the Ghostty terminal |
| QuickJS | Runs [mods](layouts-and-mods), which are JavaScript |
| Speech framework | Turns your voice into text on your Mac, for [dictation](voice). It comes with macOS 26 |
| WebKit | Shows pages in [browser panes](browser) |
| Xcode | Runs the [iOS simulator](simulator) |

## together

```text
you
 └─ Canopy             the window you see
     ├─ herdr-core     runs the terminals
     │   ├─ claude     an agent
     │   ├─ codex      another agent
     │   └─ zsh        a plain shell
     └─ brain          the model behind the orchestrator
```

Agents talk to Canopy with the `canopy` command. If it can run a shell command, it can open a pane or message a friend.

## models

Canopy has no model of its own. Your agents use your login, and you pick the orchestrator's [brain](models).

## files

Settings, layouts, memory and instructions are plain text files. Read them, edit them, or ask an agent to. See [where they live](files-and-folders).
