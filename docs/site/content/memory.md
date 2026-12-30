---
title: instructions and memory
description: Tell the orchestrator how you like things done, and what to remember.
---

canopy keeps two kinds of Markdown file on your Mac for the [orchestrator](orchestrator). These are **instructions**, which say how it should behave, and **memory**, which holds facts about you and your work. They stay the same when you switch models, and the orchestrator chat changes them only after you allow the change.

## write instructions

Instructions are rules the orchestrator follows, or hands to a helper it starts, such as how your canvas should look, what a reviewer checks, how commits read. Say one in the chat.

```text
From now on, call me Sam.
```

```text
Make an instruction file called commits: keep commits small.
```

canopy shows a card with the change and writes it when you choose **Allow**. To write one yourself, choose **More** then **Edit instructions** in the chat. This opens `rules.md`. The first time, it also creates that file and an example, `review.md`.

```text
~/.config/canopy/orchestrator/
  rules.md          always followed
  instructions/
    review.md       read when needed
```

The orchestrator gets `rules.md` in full. Of each other file it gets only the name and description, and reads the rest when needed, so each one starts with a description.

```markdown
---
description: How I want code reviewed
---
Check the error paths first, then look for code to delete.
Report at most five findings. Do not edit files.
```

Ask for a file by name and the helper gets its whole text with the task.

```text
Have Codex review the login changes, using my review instructions.
```

An edit, yours or the orchestrator's, reaches it with your next message. A message sent while a turn is running still joins that turn with the old text.

- `rules.md` loads up to 2 KB and is cut at a line break after that. Text inside `<!-- -->` is skipped, and only the first 8 KB of the file are read, comments included.
- You can have 20 instruction files of 4 KB each. A helper gets at most three.
- File names use `a-z`, `0-9` and `-`, up to 40 characters. A description is up to 80.

A file that breaks a limit is left out (`rules.md` is cut short), and a toast says why. A change from the chat that would break one is refused.

canopy reads instructions only from this folder, never from a repository or through a link, so a project you clone can't add any. To stop it reading them, set `orchestrator.instructions = false`.

## what asks before it is written

A model can be talked into a change by text in a pane or from a helper. So every change the orchestrator chat makes to rules, instruction files or memory waits on a card. `orchestrator.confirm = "never"` does not skip it, and **Always allow** on that card covers only that one time. If you deny it, nothing is written. A turn that only answers a helper's report can't change anything.

After you allow it, the chat shows what changed, with [Undo](actions-and-approvals#what-undo-takes-back). Nothing is overwritten while the file has unsaved edits in an open pane.

The card guards the chat. These are ordinary files, so a program running under your account, an agent in a terminal included, can edit them. `canopy memory` commands also save without a card. From your own shell or a terminal you made the orchestrator they reach all of memory, and from a helper's terminal they write only to that helper's scratch folder.

## what memory keeps

Memory is a folder of files in `~/.config/canopy/memory`. A fact saved while using Claude Code is still there when you switch to Codex.

![The Memory tab listing the profile, project cards and notes](shots/memory)

- **Your profile** holds preferences and habits.
- **Project cards** hold decisions and facts for each project.
- **Notes** are longer references, found by search.
- **Journal** has a line for each chat turn, saying what you asked and how it ended.

When a session starts, the orchestrator gets your profile and a line for each project card and note, and looks up the rest when needed. `memory.boot = "full"` loads the project card and recent journal instead of those lines. `memory.boot_budget` caps the total, so memory never crowds out your task.

To turn memory off, set `memory.enabled = false`. Nothing is read or written, and the files stay where they are.

## save and forget facts

Tell the orchestrator "remember that we deploy on Fridays", "we deploy on Mondays now" or "forget that I prefer Codex", and allow the card. A new fact from the chat goes in your profile. How it should behave goes in its [instructions](#write-instructions) instead. Or run this.

```sh
canopy memory remember "Prefers short answers"
canopy memory search deploy
```

`canopy memory remember --project <name>` saves to a project card. Keys and long numbers are saved as `[redacted]`. The profile holds 2,000 characters and each project card 3,000, and a save that would overflow is refused.

To read or edit a file, choose **More** then **Open memory** in the chat and click it. Any editor works too.

> **Careful:** right-click a file and choose **Forget**, and it is deleted at once, with no second question.

To forget a single fact, run this.

```sh
canopy memory forget "lives in Berlin"
canopy memory forget "lives in Berlin" --yes
```

The first command only lists the lines that would go. With `--yes`, they are removed from your profile, cards and notes, and text containing those words is not saved again. Past journals and chats keep their history. Only whole words match, in order, so `port` does not remove a line about a "report". Chinese and Japanese have no spaces between words, so there each character counts as a word. A file works the same way. `canopy memory forget notes/old.md` shows it, and `--yes` deletes it.

## how memory is tidied

canopy tidies memory between turns, on your first message of a day or after a chat thread ends. The tidy is a model turn that merges duplicates, links related notes and moves outdated lines under a history heading. Its proposals wait in the Memory tab for you to **Accept** or **Reject**. Set `memory.review` to `"auto"` to apply them without asking, with a log in `tidy-log.md`, or to `"off"` to skip the tidy.

A helper's own notes stay in its scratch folder until you or the orchestrator run `canopy memory promote`. A promoted note always waits for review.

## config

These settings are under `[memory]` in `config.toml`.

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
