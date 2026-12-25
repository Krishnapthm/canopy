---
title: instructions
description: Tell the orchestrator how you like things done, once.
---

Instructions are plain Markdown files the [orchestrator](orchestrator) follows, or hands to a helper it starts: how your canvas should look, what a reviewer checks, how commits read.

## start

Say it in the chat:

```text
From now on, call me Sam.
```

```text
Make an instruction file called commits: keep commits small.
```

It saves at once, and the chat line shows what changed. Click the line for the full text, or [Undo](actions-and-approvals#undo) to put the file back. It applies from your next message.

To write one yourself, choose **More** then **Edit instructions** in the chat. The first time, this creates `rules.md` and an example, `review.md`.

## files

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

## limits

- `rules.md` loads its first 2 KB. Text inside `<!-- -->` is skipped, but only the first 8 KB of the file are read, comments included.
- Up to 20 instruction files, 4 KB each. A helper gets at most three.
- File names use `a-z`, `0-9` and `-`.

A file that breaks a limit is left out (`rules.md` is cut short), and a toast says why.

## safety

Canopy reads instructions only from your own folder, never from a repository, so a project you clone can't add any. The orchestrator is told to change them only when you ask. A model can still be talked into it by text in a pane or from a helper, so Canopy shows you a card with the exact change and nothing is written until you allow it. There is no **Always allow** for this. The change then shows in the chat with **Undo**.

To turn them off, set `orchestrator.instructions = false`.
