---
title: memory
description: Tell it once. Your orchestrator remembers, whichever model you use.
---

Memory is a folder of plain Markdown files on your Mac, in `~/.config/canopy/memory`. A fact saved while using Claude Code is still there when you switch to Codex.

![The Memory tab listing the profile, project cards and notes](shots/memory)

## what it keeps

- **Your profile:** preferences and habits.
- **Project cards:** decisions and facts for each project.
- **Notes:** longer references, found by search.
- **Journal:** a line for each chat turn.

The profile and a short index load when a session starts. The rest is looked up when needed.

## save

Tell the orchestrator "remember that we deploy on Fridays", "we deploy on Mondays now" or "forget that I prefer Codex". Canopy shows you the change on a card, and saves it when you allow it. The chat line shows what changed, with **Undo**. How it should behave goes in its [instructions](instructions) instead. Or run:

```sh
canopy memory remember "Prefers short answers"
canopy memory search deploy
```

Keys and long numbers are saved as `[redacted]`. The profile holds 2,000 characters and each project card 3,000. A save that would overflow is refused.

## edit

Choose **More** then **Open memory** in the chat. Click a file to read or edit it. Right-click one and choose **Forget** to delete it for good.

To forget a single fact:

```sh
canopy memory forget "lives in Berlin"
canopy memory forget "lives in Berlin" --yes
```

The first command only lists the lines that would go. The one with `--yes` removes them from your profile, cards and notes, and the fact is not saved again. Past journals and chats keep their history.

Only whole words match, in order: `port` does not remove a line about a "report". Chinese and Japanese have no spaces between words, so there each character counts as a word. A file works the same way: `canopy memory forget notes/old.md` shows it, and `--yes` deletes it.

## review

Now and then Canopy tidies memory, merging duplicates and retiring old lines. Proposals wait in the Memory tab for you to **Accept** or **Reject**. The tidy uses a model turn. Set `memory.review` to `"off"` to skip it, or `"auto"` to apply without asking.

Helpers can read shared memory but cannot change it. To turn memory off, set `memory.enabled = false`.

## how it works

A model forgets everything when a session ends. Canopy hands it a short summary at the start and lets it look up the rest, so memory never crowds out your task.

## config

`[memory]` in `config.toml`:

<!-- settings: memory -->

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `true` | Keep the orchestrator's local memory (profile, project cards, notes, journal) and load a short summary of it at session start. Off: nothing is read or written. |
| `boot_budget` | `1500` | Most tokens (estimated as characters / 4) of memory loaded at every session start (100..20000). Lowest priority parts are trimmed first. |
| `boot` | `"index"` | What the orchestrator reads of its memory at session start: index (the profile and one line per note; it looks up the rest when needed) or full (the project card and the latest journal too). |
| `review` | `"ask"` | What happens to memory changes the tidy or a helper proposes: ask (list them in review.md for you to accept or reject), auto (apply and log them) or off (drop them). |
| `tidy_model` | `""` | Model for the memory tidy. Empty uses the active brain's model; a cheaper model of the same provider is allowed. |
| `profile_cap` | `2000` | Most characters in profile.md (200..20000). A longer write is refused: condense first. |
| `project_cap` | `3000` | Most characters in one project card (200..20000). A longer write is refused: condense first. |

<!-- /settings -->
