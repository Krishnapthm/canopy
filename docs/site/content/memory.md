---
title: instructions and memory
description: Tell the orchestrator how you like things done, and what to remember.
---

The orchestrator keeps two kinds of file for you. **Instructions** say how it should behave, and you write them. **Memory** holds facts it saves when you allow it. Both are Markdown on your Mac, and both work whichever model you use.

## write instructions

Instructions are plain Markdown files the [orchestrator](orchestrator) follows, or hands to a helper it starts: how your canvas should look, what a reviewer checks, how commits read.

Say it in the chat:

```text
From now on, call me Sam.
```

```text
Make an instruction file called commits: keep commits small.
```

It saves at once, and the chat line shows what changed. Click the line for the full text, or [Undo](actions-and-approvals#undo) to put the file back. It applies from your next message.

To write one yourself, choose **More** then **Edit instructions** in the chat. The first time, this creates `rules.md` and an example, `review.md`.

The files live in Canopy's home:

```text
~/.config/canopy/orchestrator/
  rules.md          always followed
  instructions/
    review.md       read when needed
```

An instruction file starts with a description, so the orchestrator knows when to use it:

```markdown
---
description: How I want code reviewed
---
Check the error paths first, then look for code to delete.
Report at most five findings. Do not edit files.
```

Then ask for it. The helper gets the whole file with its task:

```text
Have Codex review the login changes, using my review instructions.
```

## instruction limits

- `rules.md` loads its first 2 KB. Text inside `<!-- -->` is skipped, but only the first 8 KB of the file are read, comments included.
- Up to 20 instruction files, 4 KB each. A helper gets at most three.
- File names use `a-z`, `0-9` and `-`.

A file that breaks a limit is left out (`rules.md` is cut short), and a toast says why.

## who can change instructions

canopy reads instructions only from your own folder, never from a repository, so a project you clone can't add any. The orchestrator is told to change them only when you ask. A model can still be talked into it by text in a pane or from a helper, so canopy shows you a card with the exact change and nothing is written until you allow it. There is no **Always allow** for this. The change then shows in the chat with **Undo**.

To turn them off, set `orchestrator.instructions = false`.

## what memory keeps

Memory is a folder of plain Markdown files on your Mac, in `~/.config/canopy/memory`. A fact saved while using Claude Code is still there when you switch to Codex.

![The Memory tab listing the profile, project cards and notes](shots/memory)

- **Your profile:** preferences and habits.
- **Project cards:** decisions and facts for each project.
- **Notes:** longer references, found by search.
- **Journal:** a line for each chat turn.

The profile and a short index load when a session starts. The rest is looked up when needed.

## save a fact

Tell the orchestrator "remember that we deploy on Fridays", "we deploy on Mondays now" or "forget that I prefer Codex". canopy shows you the change on a card, and saves it when you allow it. The chat line shows what changed, with **Undo**. How it should behave goes in its [instructions](#write-instructions) instead. Or run:

```sh
canopy memory remember "Prefers short answers"
canopy memory search deploy
```

Keys and long numbers are saved as `[redacted]`. The profile holds 2,000 characters and each project card 3,000. A save that would overflow is refused.

## edit or forget

Choose **More** then **Open memory** in the chat. Click a file to read or edit it. Right-click one and choose **Forget** to delete it for good.

To forget a single fact:

```sh
canopy memory forget "lives in Berlin"
canopy memory forget "lives in Berlin" --yes
```

The first command only lists the lines that would go. The one with `--yes` removes them from your profile, cards and notes, and the fact is not saved again. Past journals and chats keep their history.

Only whole words match, in order: `port` does not remove a line about a "report". Chinese and Japanese have no spaces between words, so there each character counts as a word. A file works the same way: `canopy memory forget notes/old.md` shows it, and `--yes` deletes it.

## how memory is tidied

Now and then canopy tidies memory, merging duplicates and retiring old lines. Proposals wait in the Memory tab for you to **Accept** or **Reject**. The tidy uses a model turn. Set `memory.review` to `"off"` to skip it, or `"auto"` to apply without asking.

Helpers can read shared memory but cannot change it. To turn memory off, set `memory.enabled = false`.

canopy hands the model a short summary at the start and lets it look up the rest, so memory never crowds out your task.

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
