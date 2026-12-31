---
title: plan review
description: Read the plan, fix it, then let the agent start.
---

When Claude Code or Codex proposes a plan, canopy opens it on the canvas beside its session, so you can read it properly before any code gets written.

![A plan open for review with a comment and the approval buttons](shots/plan-review)

## review

Start your agent from the toolbar's **Agent** menu. Claude Code plans appear when it asks for approval. For Codex, first trust the canopy Stop hook in `/hooks`.

The session and its plan fill the space between the two sides as a [grid](canvas#tile-view), the plan on the right (`plan.side`). If you are working in something else, nothing moves. A **Plan ready** toast opens the grid when you are.

Then use the button at the top right of the plan. Its arrow opens the other choices:

- **Approve** lets Claude start.
- **Approve with comments** lets Claude start and hands it your comments with the plan. Once you've commented, it takes the place of **Approve**.
- **Request changes** sends your comments and saved edits back.
- **Continue in Codex** hands you Codex's own chooser. Codex can't be approved from canopy, so it has no **Approve with comments**.

Approving takes you back to the view you had, and the plan stays on your canvas as a pane. **Request changes** keeps the grid open for the next version.

To read plans in tabs instead, set `agents.plan_view` to `"tab"`, or use **Open as tab** on one plan. A plan also gets a tab when its session has no pane on the canvas. One from a Claude background session (one started from `claude agents`) opens in the space whose folder holds the session's folder, or in the current space when none does.

To comment, select some text and type.

## edit

Right-click the plan and choose **Edit plan**. It opens in a tab, where you change the Markdown and click **Done**. In a tab, **Edit plan** is in the **⋯** menu. Edit first and comment after, because saving clears earlier comments. To send your edits to Codex, use **Request changes**.

## revisions

When the agent rewrites the plan, canopy marks the changed lines in blue and scrolls to the first. They pulse for three seconds when you first see them. **Changes** in the plan's header shows them once more, then goes away. The marks stay until the next rewrite, your own edit or closing the plan. Removed lines aren't shown.

## approve

Claude continues in auto mode by default. To change that, set it in `config.toml`:

```toml
[agents]
plan_approve = "manual"   # ask before each edit; or "accept_edits" or "auto"
```

Closing a plan under review hands the decision back to the agent's terminal. If you go back to the canvas instead, the review waits: four days for Claude, five minutes for Codex. Claude shows its own chooser in the terminal the whole time, and approving there ends the review here.

## config

`[plan]` in `config.toml`:

<!-- settings: plan -->

| Key | Default | What it does |
| --- | --- | --- |
| `side` | `"right"` | Which side of its session a plan opens on: right or left. |
| `pulse_seconds` | `3` | Seconds the changed lines of a revised plan stand out, when first seen and on its Changes button (0..30; 0 keeps them in their resting color). |

<!-- /settings -->

## how it works

A mistake is cheapest to fix before any code exists. canopy catches the plan with a hook, a small command the agent runs at set moments, and sends your answer back the same way.
