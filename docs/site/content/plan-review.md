---
title: plan review
description: Read the plan, fix it, then let the agent start.
---

When Claude Code or Codex proposes a plan, Canopy opens it in a tab so you can read it properly before any code gets written.

![A plan open for review with a comment and the approval buttons](shots/plan-review)

## review

Start your agent from the toolbar's **Agent** menu. Claude Code plans appear when it asks for approval. For Codex, first trust the Canopy Stop hook in `/hooks`.

Then use the button at the top right. Its arrow opens the other choices:

- **Approve** lets Claude start.
- **Approve with comments** lets Claude start and hands it your comments with the plan. Once you've commented, it takes the place of **Approve**.
- **Request changes** sends your comments and saved edits back.
- **Continue in Codex** hands you Codex's own chooser. Codex can't be approved from Canopy, so it has no **Approve with comments**.

Each waiting plan gets its own tab. A plan from a Claude background session (one started from `claude agents`) opens in the space whose folder holds the session's folder, or in the current space when none does.

To comment, select some text and type.

## edit

Open the **⋯** menu, choose **Edit plan**, change the Markdown and click **Done**. Edit first and comment after, because saving clears earlier comments. To send your edits to Codex, use **Request changes**.

## revisions

When the agent rewrites the plan, Canopy marks what changed in blue and scrolls to it. The marks pulse when you first see them, then stay until the next rewrite, your own edit or closing the plan. Removed lines aren't shown.

## approve

Claude continues in auto mode by default. To change that, set it in `config.toml`:

```toml
[agents]
plan_approve = "manual"   # ask before each edit; or "accept_edits" or "auto"
```

Closing a review tab hands the decision back to the agent's terminal. If you go back to the canvas instead, the review waits: four days for Claude, five minutes for Codex. Claude shows its own chooser in the terminal the whole time, and approving there ends the review here.

## how it works

A mistake is cheapest to fix before any code exists. Canopy catches the plan with a hook, a small command the agent runs at set moments, and sends your answer back the same way.
