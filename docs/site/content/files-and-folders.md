---
title: where canopy stores things
description: The files canopy keeps on your Mac, and what you lose if you delete them.
---

canopy keeps your settings, canvases and the orchestrator's history in one folder called the app home, `~/.config/canopy`. Your terminals are not in it. They run in [herdr-core](https://herdr.dev/core), so deleting canopy's files stops nothing that is running.

## where the app home is

canopy uses `CANOPY_HOME` if it is set, then `$XDG_CONFIG_HOME/canopy`, then `~/.config/canopy`. A canopy started with `CANOPY_HOME` also skips updating itself and leaves your Claude Code status line alone.

| Variable | What it does |
| --- | --- |
| `CANOPY_HOME` | Picks the app home. |
| `CANOPY_LOG` | Sets the log filter, such as `debug`. |
| `CANOPY_NO_SOUND` | Keeps canopy silent. |
| `CANOPY_SKILL_HOME` | Replaces `~` when finding agent skill folders. |

The older `HERDR_APP_HOME`, `HERDR_APP_LOG` and `HERDR_APP_NO_SOUND` still work.

## what you lose by deleting a file

Quit canopy before you delete anything here. These hold your own work, and nothing brings them back.

| Path in the app home | What goes with it |
| --- | --- |
| `config.toml` | Your settings and shortcuts. |
| `layouts/`, `mods/`, `themes/`, `fonts/` | Your own [layouts, mods](layouts-and-mods), themes and fonts. |
| `drawings/` | Your [drawings](drawings) and their pictures. |
| `programs.json`, `quick-commands.json` | Your agent and program definitions, and global [quick commands](quick-commands). |
| `orchestrator/` | Your [instructions](memory#write-instructions) for the orchestrator. |
| `memory/` | The orchestrator's [memory](memory) and its chat threads. |
| `canvas.json` | Where each pane stands, drawn wires, and file, browser and note panes, with the notes' text. |
| `comments/` | Saved [comments](quotes-and-comments). |
| `chat-attachments/` | Pictures you pasted into the chat. canopy never deletes them. |
| `traces/` | The orchestrator's [traces](traces-and-evals). |

These hold what canopy remembers for you. It starts them empty again.

| Path | What you notice |
| --- | --- |
| `sessions/` | **Resume** no longer knows which conversation a terminal was in, and takes the latest in the folder. |
| `view.json`, `window.json`, `windows.json`, `seen.json` | Your selection and window positions reset. |
| `data/`, `shared.json` | Mods forget what they saved. |
| `browser/` | The saved pictures of browser tabs are gone. |
| `usage/` | Plan limits are blank until agents report again, and the copy of your old status line is gone. |

canopy makes these again, so they are safe to delete. They are `AGENTS.md`, `canopy.d.ts`, `gpui-kit.d.ts`, `frame/`, `icons/`, `agents/`, `bin/`, `tmp/`, `wires/` and `installed.json`. Files ending in `.bad`, `.error`, or `.old-` or `.reset-` with a time are backups and error notes.

> **Careful:** `usage/claude-statusline.json` is the only copy of the [status line](settings#how-much-of-your-plan-you-have-used) you had before canopy. canopy does not restore it when you uninstall. Copy its `original` value back into `~/.claude/settings.json` before you delete the folder.

If you delete the whole folder, your spaces and running terminals remain, because herdr-core holds them.

## what canopy keeps elsewhere

| Where | What it holds |
| --- | --- |
| `.canopy/` in a space's folder | That space's [quick commands](quick-commands) and the [visuals](visuals) agents drew. |
| `~/.canopy/worktrees/` | [Worktree](spaces#working-on-two-branches-with-worktrees) checkouts, which can hold uncommitted changes. |
| The macOS keychain | API keys for [models](models). |
| WebKit's own storage | [Browser pane](browser) cookies and site data. |
| Agents' skill folders | canopy's [skill](teach-agents). |

## where your terminals are kept

herdr-core is a background program of its own, and canopy is a window onto it. Quitting or updating canopy leaves your terminals running. They end when you close them, when their program exits, when you choose **Quit Completely** or when the Mac shuts down.

Its command is `hc`, which works from any terminal.

```sh
hc ls          # running terminals
hc attach t3   # step into one (ctrl+\ to leave)
hc update      # update the core, terminals keep running
```

The canopy installer adds the core if you don't have it. If the app can't find it, or finds one that is too old, it shows you the command to run.
