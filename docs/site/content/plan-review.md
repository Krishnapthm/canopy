---
title: plan review
description: Read the plan, fix it, then let the agent start.
---

When Claude Code or Codex proposes a plan, Canopy opens it in a tab so you can read it properly before any code gets written.

![A plan open for review with a comment and the approval buttons](shots/plan-review)

## review

Start your agent from the toolbar's **Agent** menu. Claude Code plans appear when it asks for approval. For Codex, first trust the Canopy Stop hook in `/hooks`.

Then choose:

- **Request changes** sends your comments and saved edits back.
- **Approve** lets Claude start.
- **Continue in Codex** hands you Codex's own chooser.

To comment, select some text and type.

## edit

Click **Edit plan**, change the Markdown and click **Done**. Edit first and comment after, because saving clears earlier comments. To send your edits to Codex, use **Request changes**.

## revisions

When the agent rewrites the plan, Canopy marks what changed and scrolls to it. Removed lines aren't shown.

## approve

Claude asks before each edit by default. To change that, set it in `config.toml`:

```toml
[agents]
plan_approve = "accept_edits"   # or "manual" or "auto"
```

Closing a review tab hands the decision back to the agent's terminal. If you hide the panel instead, the review waits up to five minutes.

## how it works

A mistake is cheapest to fix before any code exists. Canopy catches the plan with a hook, a small command the agent runs at set moments, and sends your answer back the same way.
