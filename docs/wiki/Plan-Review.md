# Plan Review

Review a proposed plan beside the terminal that wrote it. Canopy opens
Claude Code and Codex plans in the right panel. If both agents are planning
separate tasks, each gets its own tab, draft, and comments.
When a proposal arrives in another space, click the notification to go to that space and review it.

## Review a plan

Start an agent from Canopy's **Agent** menu. Claude Code opens a tab when it
asks for plan approval. In Codex, review and trust the Canopy Stop hook in
`/hooks`. After Codex finishes a proposal in Plan Mode, Canopy opens it in
a tab and holds the terminal chooser while you review.

- Select text and type a comment. **Request changes** sends the comments
  and any saved edits to the agent that wrote that plan. Saving an edit
  clears earlier comments, so edit first and comment after. Saved comments
  underline their passage in the active [theme](Settings-and-Themes#themes).
- **Approve** sends the displayed plan to Claude. You can also respond in
  Claude's terminal.
- **Continue in Codex** releases Codex's implementation chooser. If you
  edited the plan in Canopy, use **Request changes** to return your version
  for a fresh proposal.

## Edit a plan

Choose **Edit plan** to open the plan's Markdown in the Source editor, the
same editor the [Files panel](Files-Panel#editing) uses, with Markdown colors,
undo and every usual editing key. **Done** saves and returns to the rendered
plan. A save conflict keeps your draft open.

In a Canopy-launched Claude session, **Ctrl+G** and `/plan open` open the
editor for that plan. **Done** returns the saved plan to Claude. **Preview**
without **Done** tells Claude the edit was cancelled.

## How review tabs work

**Open plans in Canopy** controls automatic review. Closing one review tab
releases its agent to the terminal. Hiding the panel keeps each review
pending for up to five minutes from the time it opened. If two agents submit the same file, the first
review keeps it and the second agent returns to its terminal.

For an existing Markdown plan, see [Plan previews](File-and-Note-Panes#plan-previews).
