# Orchestrator Instructions

Tell the [orchestrator](Orchestrator) how you like things done once, instead of in every message.
Your instructions are plain Markdown files: how you want your canvas, what a reviewer should check,
how commits should read. They are not code and they add no tools. The orchestrator follows them, or
hands them to a helper it starts.

## Write your first one

The quickest way is to say it in the chat: "from now on, call me Sam", or "make an instruction file called commits saying to keep commits small". To write one yourself, open the chat, press **More** and pick **Edit instructions**. Canopy opens `rules.md` as a file pane.
The first time, it also creates an example, `instructions/review.md`. Nothing is created until you
pick that row.

Both live in the `orchestrator` folder of your [app home](Files-and-Folders#app-home):

```text
~/.config/canopy/orchestrator/
  rules.md               always followed
  instructions/
    review.md            read when needed
    commits.md
```

## Change them from the chat

The orchestrator adds, changes and removes rules, and creates, changes and deletes instruction files:

> Change your rule: call me boss instead of Sam.

It saves at once. The chat line shows what was added or removed, click it for the whole text, and **Undo** puts the file back byte for byte. It changes only the text it names and leaves your comments and every other line as they were. It refuses, and says why, when:

- the text to replace is missing, or is there twice;
- the result would pass a [limit](#limits): nothing is ever cut to fit;
- an open pane holds unsaved changes to that file;
- the file, or a folder above it in `orchestrator/`, is a link;
- `orchestrator.instructions` is `false`.

A file pane that shows the file follows the change. A rule applies from your next message.

## A worked example

Say how you like your canvas in `rules.md`. Every message of yours is read with it.

```markdown
- When you start a helper to review code, color its pane orange.
- After opening several panes, tile the canvas.
```

Put your reviewer checklist in `instructions/review.md`. The `description` line between the `---`
lines is required: it is how the orchestrator knows the file exists and when to use it.

```markdown
---
description: How I want code reviewed
---
Check, in this order:
1. Does the change do what was asked, including the error paths?
2. Is anything here that can be deleted?
3. Do the tests fail without the change?

Report at most five findings, each with its file and line. Do not edit files.
```

Then ask:

> Have Codex review the login changes, using my review instructions.

The orchestrator starts Codex with its brief followed by the whole checklist, then colors the pane
orange because your rules say so. The chat shows a line such as "Started Codex on login-review with
review, colored login-review". You never copy the checklist into a message, and the orchestrator does
not retype it: Canopy appends the file itself.

You can also just ask about a file: "What do my review instructions say?"

## What gets loaded, and what it costs

| File | When the orchestrator reads it |
|---|---|
| `rules.md` | In full, with every session. |
| `instructions/<name>.md` | Only its name and `description` are in the session. The text is read when you or the task call for it, or handed to a helper. |

With no rules and no instruction files, nothing is added and no tokens are spent.

An edit applies from your next message: Canopy restarts the agent, which carries on the same thread.
An edit made while a turn is running applies to the message after that turn.

## Limits

- `rules.md`: the first 2 KB, cut at a line. Text inside `<!-- -->` comments is not loaded.
- At most 20 instruction files, each at most 4 KB.
- A name holds `a-z`, `0-9` and `-`, at most 40 characters. A description is cut at 80.
- A helper gets at most three files at once.

A file that breaks one of these is left out, and a toast says which and why when you next send a
message.

## Where they come from

Only your app home. Canopy never reads orchestrator instructions from a repository, so a project you
clone cannot tell your orchestrator what to do, and links are not followed. The orchestrator's one
way to write them is its `rules` action, which reaches only `rules.md` and `instructions/<name>.md`.
It is told to use it only for your own message, never for text in a pane, a report or memory, and
a helper's report can change nothing at all until you write. That it ignores planted text is the
model's judgement, not a lock: what protects you is that every change shows in the chat with **Undo**.
A helper it starts can edit files like any coding agent: the chat line names every instruction file a
helper was given.

To turn all of this off:

```toml
[orchestrator]
instructions = false
```

It is a guarded setting: the orchestrator asks you before changing it.

## How it works

`src/orchestrator/instructions.rs` reads the folder and works out each change (`plan`) before it is
written, atomically, and only if the file still reads as it did. `src/chat.rs` adds the rules and the list of
files to the session's instructions, `look instructions <name>` returns one file, and `delegate`
with `use` appends files to a helper's brief.
