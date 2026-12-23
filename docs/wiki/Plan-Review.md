# Plan Review

Review a proposed plan beside the terminal that wrote it. Canopy opens
Claude Code and Codex plans in the right panel. If both agents are planning
separate tasks, each gets its own tab, draft, and comments.
When a proposal arrives in another space, click the notification to go to that space and review it.

## One plan, one tab

A plan is open in one place. Opening it again, by any path that leads to the
same file, shows the copy that is already there: its tab, or its pane if you
moved it to the canvas. If that copy is in another space, Canopy stays where you
are and offers a jump. A plan under review on a canvas pane moves into a tab,
which holds the approval buttons.

## When the agent revises a plan

Keep a plan open while the agent works on it. When the agent rewrites the file,
Canopy waits until the writes pause, brings the plan's tab forward, scrolls to
the first change and marks the added or rewritten lines. Removed lines are not
drawn. Your keyboard stays where it is: if you are typing in the panel, have an
unsaved draft there, or the plan is in another space, you get one **Plan
revised** toast with a jump instead.

The marks count as seen once the plan has been on screen. They go away when you
then leave it, or when the next revision replaces them with its own. Revisions
you have not seen add up. Saving your own edit in Canopy is not a revision.

`[agents] plan_revision` in `config.toml` picks what happens:

- `show` (the default) does the above.
- `toast` only shows the toast. The changes are still marked when you open the plan.
- `off` only reloads the text.

## Review a plan

Start an agent from Canopy's **Agent** menu. Claude Code opens a tab when it
asks for plan approval. In Codex, review and trust the Canopy Stop hook in
`/hooks`. After Codex finishes a proposal in Plan Mode, Canopy opens it in
a tab and holds the terminal chooser while you review.

- Select text and type a comment. **Request changes** sends the comments
  and any saved edits to the agent that wrote that plan. Saving an edit
  clears earlier comments, so edit first and comment after. Saved comments
  underline their passage in the active [theme](Settings-and-Themes#themes).
- **Approve** sends the displayed plan to Claude, and Claude continues in
  the mode `[agents] plan_approve` names in `config.toml`. You can also
  respond in Claude's terminal.
- **Continue in Codex** releases Codex's implementation chooser. If you
  edited the plan in Canopy, use **Request changes** to return your version
  for a fresh proposal.

## Choose the mode after approval

Claude's own plan prompt asks how to continue: approving each edit yourself,
accepting edits, or auto mode. Canopy has one **Approve** button, so the
choice is a setting. Set it once in `config.toml`:

```toml
[agents]
plan_approve = "manual"   # or "accept_edits" or "auto"
```

- `manual` (the default) asks before each edit, like Claude's **Yes, manually
  approve edits**.
- `accept_edits` accepts file edits without asking.
- `auto` uses Claude's auto mode, when your Claude Code setup offers it.

Canopy sends the mode with the approval for that session only. It never
writes Claude's settings. Codex has no such hook, so **Continue in Codex**
always hands you Codex's own chooser.

## Edit a plan

Choose **Edit plan** to open the plan's Markdown in the Source editor, the
same editor the [Files panel](Files-Panel#editing) uses, with Markdown colors,
undo and every usual editing key. **Done** saves and returns to the rendered
plan. A save conflict keeps your draft open.

In any agent session in a Canopy terminal, the agent's editor key (Ctrl+G and
`/plan open` in Claude Code) opens the editor for that plan. **Done** returns the saved plan to Claude. **Preview**
without **Done** tells Claude the edit was cancelled.

## How review tabs work

**Open plans in Canopy** controls automatic review. Closing one review tab
releases its agent to the terminal. Hiding the panel keeps each review
pending for up to five minutes from the time it opened. If two agents submit the same file, the first
review keeps it and the second agent returns to its terminal.

For an existing Markdown plan, see [Plan previews](File-and-Note-Panes#plan-previews).
