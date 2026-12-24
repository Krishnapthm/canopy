# Memory

Memory is how the orchestrator remembers you across days and across agents. It is a folder of plain Markdown files that Canopy keeps, so a fact you saved while using Claude Code is there when Codex starts tomorrow. Nothing leaves your machine, and any editor can open the files.

Reach for it when you want an agent to stop asking the same question: your preferences, a project's decisions, what happened yesterday.

## What it keeps

Memory lives in `memory/` inside the [app home](Files-and-Folders). Paths below are relative to it.

| Path | Holds |
|---|---|
| `profile.md` | You: preferences and habits. Capped at `memory.profile_cap` (2000 characters). Always loaded. |
| `projects/<name>.md` | One card per project, capped at `memory.project_cap` (3000 characters). Loaded with that project. Lines that stop being true move under `## History`. |
| `notes/<topic>.md` | Durable facts, decisions and references, with a header: `type`, `created`, `updated`, `source`, `status`, `superseded_by`. Searched, never loaded whole. |
| `journal/<date>.md` | One line per turn: time, brain, project, what you asked, what happened. A 5-line digest sits on top. |
| `threads/<project>/` | The chat's transcripts and running summaries. Searched, never loaded whole. |
| `scratch/<terminal id>/` | A helper's private notes. Nobody else reads them until the orchestrator promotes them. |
| `forgotten.md` | What you asked Canopy to forget (see [Forgetting](#forgetting)). |
| `review.md` | Changes waiting for your say (see [Review](#review)). |
| `tidy-log.md` | What the tidy applied by itself, when `memory.review` is `auto`. |

The line caps count the text above `## History`, so a card can keep its past without hitting the cap.

## What loads, and when

Memory is split into tiers so it never floods an agent's context.

| Tier | What | When |
|---|---|---|
| L0 | The "how memory works" lines, the profile and a one-line index of the project cards and notes (`memory.boot = "full"`: the active project card and the last 3 journal digests instead) | Once, at the start of the orchestrator's session |
| L1 | The top 5 search hits and any file the agent reads | When the agent asks |
| L2 | Transcripts and old journals | Only through search |

L0 fits in `memory.boot_budget` tokens (1500 by default). Canopy counts a token as 4 characters, rounded up. When L0 is too big it cuts the least important part first: older journal digests, then the project card, then the profile. The "how memory works" lines are never cut. A brain with a small context gets a smaller share: at most 1/16 of its context, never less than 200 tokens.

The chat's orchestrator gets L0 in its system prompt, and a terminal orchestrator through the same session hook that tells agents about their wired peers. Helpers start as before. Edits apply on the next read, because Canopy reads the files fresh each time: change `profile.md` in your editor and the next session start has the new text.

## Saving and finding

```sh
canopy memory remember "Prefers short answers"                 # profile.md
canopy memory remember --project canopy "Epic 162 uses a stacked PR flow"
canopy memory search sqlite state                              # top 5 files, one line each
canopy memory read notes/sqlite.md
canopy memory list
```

A save that would pass a cap is refused, with the numbers: `profile.md would be 2140 characters, over its 2000 cap: condense first`. Merge or supersede some lines, then save again.

Canopy appends the journal line for each chat turn itself, with no model call: when a turn in the chat ends it writes the time, the brain, the project, your first message of the turn and the first line of the brain's last reply. A turn that failed says `failed:` and the reason. If the line cannot be written, a toast says so.

### What is never saved

Every write is cleaned first. These become `[redacted]`:

- key-shaped strings: `sk-...`, `ghp_...`, `AKIA...`, Slack and Google keys, hex strings of 32 or more characters (a 40-character git commit id is kept), and base64-like runs of 40 or more characters;
- digit runs that look like card or account numbers: 9 or more digits, or groups of 3 to 6 digits joined by spaces or hyphens that add up to 9 or more.

Dates, times and issue numbers stay. Hand edits in an editor are yours and are not cleaned.

## The Memory tab

Open memory from the orchestrator header's **More** button (**Open memory**) or the **Memory** button in the top strip beside Changes. It docks as a tab in the [Files panel](Files-Panel) and lists what memory holds: the review list first, then the profile, project cards, notes and the last 14 days of journals.

- Click a file to open it in a file pane, where you can read and edit it. Edits made in any editor, by you or by an agent, show up in the list on their own: the tab watches the folder, so nothing polls.
- Right-click a file, or click its **...** button, for **Open** and **Forget**. Forget does what `canopy memory forget <file>` does: it writes tombstones for the file's lines to `forgotten.md`, then deletes the file.
- Each review item shows the proposed change with **Accept** and **Reject**, the same as `canopy memory review accept|reject <n>`.

If something is refused (a cap, say), a toast says why and the item stays. With `memory.enabled = false` the tab says memory is off.

## Forgetting

`canopy memory forget "lives in Berlin"` writes a tombstone to `forgotten.md` and removes every line with that text from the profile, the project cards and the notes. Journals and threads are history and stay. `canopy memory forget notes/old.md` tombstones the file's lines and deletes it.

`forgotten.md` itself cannot be forgotten, since that would bring everything back; edit it by hand to remove a tombstone.

After that, a save or a tidy proposal that contains the text is dropped, so a forgotten fact does not come back.

## Change it from the chat

Tell the orchestrator "remember that I ship on Fridays", "I ship on Thursdays now" or "forget that I prefer Codex for reviews". It saves at once, the chat line shows the lines that changed, and **Undo** puts every file back, the tombstone included, unless one changed since. It changes a fact only when your words pick out exactly one, on every card and note that holds it. How it should behave ("always", "call me Sam") goes to its [rules](Orchestrator-Instructions) instead.

## Helpers and promotion

A helper is any agent terminal that is not the orchestrator. Its `canopy memory remember` writes to `scratch/<its terminal id>/notes.md`, and it can read shared memory and search it, but it cannot change shared files. The orchestrator moves a note across with `canopy memory promote scratch/t3/notes.md`, which adds a proposal to the review list.

Canopy decides who is calling from the terminal's `canopy.role` label in the core: `orchestrator` is the orchestrator. An agent terminal with no such label, or one whose label cannot be read, is a helper. A plain terminal of yours is you.

## Tidy

The tidy keeps memory small: it links related notes, merges duplicates and supersedes lines that are out of date, which moves them under `## History` with the date instead of deleting them. It runs on your chosen brain (or the cheaper `memory.tidy_model` of the same provider), at the first message of a new day and after a thread ends: when you switch to another thread or project, start a new thread, or the brain's process ends. There is no timer.

A tidy never runs during one of your turns: if one is wanted while a turn runs, it waits until the turn ends. Only one runs at a time, and it only runs when something is due and there is something to tidy. With `memory.review = off` it does not run at all, since its proposals would be dropped. The tidy is one headless turn with no tools, so it does not appear in the chat. A tidy or a summary that has not answered after 10 minutes is stopped. When it leaves items for you to review, a toast says how many and opens the Memory tab. If it fails, a toast says why and it is not tried again until tomorrow or the next thread end.

The brain replies with proposals: `ADD`, `UPDATE`, `SUPERSEDE` or `NOOP`. `memory.review` decides what happens to them:

| Value | Effect |
|---|---|
| `ask` | Proposals wait in `review.md`. |
| `auto` | Canopy applies them and logs each in `tidy-log.md`. |
| `off` | Proposals are dropped. |

Caps, redaction and tombstones apply to proposals like any other write.

## Long threads

A thread's brain keeps its whole conversation in its context, which fills up. When a turn ends with the prompt past `thread.compact_at` of the brain's context window, Canopy folds all but the last `thread.keep_turns` turns into the thread's running summary (`threads/<project>/<thread>.summary.md`) with one headless brain turn, ends the brain's process and forgets its session. Your next message starts a new session whose instructions carry the summary and the kept turns. The transcript is never cut: the pane still shows every turn.

While the summary is being written, a message you send is held back with a toast, because the old session is about to end. If the summary fails, a toast says why, nothing changes, and the next turn that ends over the limit tries again. The window size comes from the CLI (Codex reports it; if a CLI does not, Canopy assumes 200,000 tokens), and Claude Code reports a turn's total, which can read high after many tool calls, so a fold may come a little early.

## Review

```sh
canopy memory review            # numbered list
canopy memory review accept 2   # apply item 2
canopy memory review reject 1   # drop item 1
```

Accepting an item that would pass a cap is refused and the item stays listed.

## Editing by hand

`canopy memory edit profile.md` opens `$VISUAL` or `$EDITOR`, or Canopy's own editor when neither is set. You can also open the files directly in any editor. `canopy memory list` shows every file with its size.

## How it works

Memory is plain files with a linear in-process search over cards, notes, journals and threads. There is no database. A file's score is how many of your terms it contains, then how often. Superseded notes and every `scratch/` folder are skipped. When memory grows past about 50 MB or a search takes more than 50 ms, the search would move to SQLite full-text search.

Output that agents read through the CLI comes back inside the untrusted-content envelope, like `canopy pane read`: memory can hold text an agent wrote.

## Settings

| Setting | Default | Meaning |
|---|---|---|
| `memory.enabled` | `true` | Off: nothing is read or written. |
| `memory.boot_budget` | `1500` | L0 size in tokens. |
| `memory.review` | `ask` | `ask`, `auto` or `off`, as above. |
| `memory.tidy_model` | `""` | Model for the tidy. Empty uses the active brain's model. |
| `memory.profile_cap` | `2000` | Characters in `profile.md`. |
| `memory.project_cap` | `3000` | Characters in a project card. |
| `thread.compact_at` | `0.7` | Share of the brain's context a thread fills before older turns fold into the running summary. Read by the chat. |
| `thread.keep_turns` | `20` | Recent turns kept word for word when a thread is compacted. Read by the chat. |

[Config Reference](Config-Reference) lists every setting. Canopy never writes `CLAUDE.md` or `AGENTS.md`; memory reaches agents only through the session hook and the CLI.
