# Comments

A comment ties a note to the part of a file or pane it refers to. This gives Canopy one shared representation for selections, browser elements, image regions and PDF pages.

## Comment on a plan

Select text in a plan preview and type your note in the field that opens.
Click outside the field or press Enter to save and close it. An empty draft
disappears when you leave the field. A selection that includes any part of an
underlined passage is ignored. Click the underline to reopen the note with
the caret at the end. Use **Delete comment** to remove the note and its underline.
While an agent is waiting for plan review, feedback from that tab goes to the
originating agent. See [Plan Review](Plan-Review).

## Anchors

Each comment has one typed anchor:

| Anchor | What it refers to |
|---|---|
| Text | A quoted span and its start and end UTF-8 byte offsets into the target's content. |
| Region | A rectangle in a pane or image. |
| Element | A browser selector and its rectangle. |
| Page | A page number and rectangle in a PDF. |
| Page quote | A quoted passage and occurrence on a PDF page. |

Comments also have an identifier, creation time and text. Canopy formats them as plain text before putting them into an agent prompt. A text comment uses `@<absolute path>` on its own line, followed by the selected quote and the note. The quote identifies the passage; Canopy's stored UTF-8 byte offsets are not shown as line numbers.

## Persistence

Canopy stores each target's comments in a JSON file under `~/.config/canopy/comments`. If `HERDR_APP_HOME` points to another app home, the comments live there instead. The store uses `persist::write_atomic` so an interrupted write cannot leave a partially written comment set.

For files, plans, PDFs and images, the store hashes the content bytes with SHA-256. Edits made in rendered Plan Preview adjust comment anchors. If an edit replaces the annotated passage, the original quote stays in the feedback without an underline. If a plan changes outside that editor, its old comments are cleared. If another text file changes, Canopy searches for each comment's quoted text near its previous location and moves the anchor there; it drops a text comment if the quote no longer exists. Browser and simulator targets do not have a file revision.

A comment may have a screenshot still. Its path is stable for that comment and stays inside the app home's `comments/stills` folder, so restoring the comment also restores its image. The store exposes cleanup for a still when its comment is sent or deleted.

## From a mod

A mod can inspect comments already loaded for a pane target and ask Canopy to add or send comments:

```ts
const target = { kind: "plan", value: "/work/docs/plan.md" };
const comments = paneComments(target);
addPaneComment(target, { kind: "text", start: 120, end: 145, quote: "Check the retry behavior" }, "Please cover the offline case too.");
sendPaneComments(target, "t4"); // send the full set to t4
if (comments[0]) sendPaneComments(target, "t4", comments[0].id); // send one loaded comment
```

`paneComments` returns the loaded comments for that target, or an empty array when none are loaded. `addPaneComment` and `sendPaneComments` queue the normal Canopy UI action; Canopy reports action errors with a toast. The target uses the same tagged shape as the stored data (`kind` plus `value`), and anchors use the shapes above. See [`herdr.d.ts`](https://github.com/Krishnapthm/canopy/blob/main/defaults/herdr.d.ts) for the TypeScript declarations.

## Sending

The shared sender pastes each saved still, then the formatted text, into the chosen agent's prompt. If the agent is waiting for approval, Canopy stops and asks you to handle it first. After the prompt changes, Canopy waits for it to settle before pressing `Enter`. If the prompt changes after the paste but before submission, Canopy reports that the text is present but unsent, so you do not accidentally send it twice.
