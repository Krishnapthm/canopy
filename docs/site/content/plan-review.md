---
title: reviewing a plan
description: Read a plan, comment on it or edit it, then approve it or send it back.
---

Plan review puts the plan Claude Code or Codex proposes on the canvas, where you can comment on it, edit it and answer it. canopy sends your answer back to the agent, and only you can give it. An agent can't approve a plan from canopy.

![A plan open for review, with a comment under one step and Approve with comments at the top](shots/plan-review)

## which plans open for review

canopy catches a plan with a hook, a command the agent runs at set moments. Claude Code plans open when Claude asks to leave plan mode, in any `claude` session in a canopy terminal. For Codex, start it from the toolbar's **Agent** menu and trust the canopy Stop hook in `/hooks`. Both need [canopy's skill and hooks](teach-agents) switched on, which they are by default.

The session and its plan fill the space between the two sides as a [grid](grid), with the plan on the right. Set `plan.side` to `"left"` to swap them. If you are working in something else, nothing moves, and a **Plan ready** toast opens the grid when you are ready.

To read plans in tabs, set `agents.plan_view` to `"tab"`, or use **Open as tab** on one plan. A plan also opens in a tab when its session has no pane standing on the canvas. One from a Claude background session, started from `claude agents`, opens in the space whose folder holds the session's folder, or else in the current space.

## how to answer a plan

Use the button at the top right of the plan. Its arrow holds the other choices.

| Choice | What the agent gets |
| --- | --- |
| **Approve** | Claude starts on the plan as it reads now, your edits included. |
| **Approve with comments** | Claude starts, with your comments added at the end of the plan. It takes the place of **Approve** once you comment. |
| **Approve without comments** | Claude starts without your comments. |
| **Request changes** | Your comments go back, with the whole plan too if you edited it. With no comments, the agent is asked to revise the plan. |
| **Continue in Codex** | canopy sends nothing, and Codex shows its own chooser in the terminal. |

canopy can't approve a Codex plan, so there is no **Approve with comments** for one. Once you edit a Codex plan, **Request changes** is the only choice.

To comment, select some text and type. The **Request changes** button on a single comment answers the review with that comment alone.

> **Careful:** By default, approving also switches the Claude session to auto mode. To be asked before each edit, set `plan_approve = "manual"` under `[agents]` in `config.toml`. The other values are `"auto"` and `"accept_edits"`.

After **Approve** or **Continue in Codex**, the plan stays on the canvas as a pane, and the grid canopy opened closes, taking you back to your view. A grid that holds other panes stays, and only the plan leaves it. A plan in a tab stays in its tab. **Request changes** keeps the grid open for the next version.

## how long a review waits

Switching to another view leaves the review waiting, for up to four days for Claude and five minutes for Codex. After that the agent asks in its terminal.

Claude shows its own chooser in the terminal while the review waits. Approving there ends the review. If you reject the plan there, the buttons in canopy stay until the next plan or until you close this one.

Closing the plan's pane or tab ends the review at once. It approves and rejects nothing. You answer in the agent's terminal instead. The same happens if you quit canopy.

If the plan file changes outside canopy before you answer, your click sends no answer. A **Plan changed during review** toast sends you to the terminal.

## editing and revisions

Right-click the plan and choose **Edit plan**, which opens it in a tab. If it is already in a tab, **Edit plan** is in the **⋯** menu. Change the Markdown and click **Done**. Edit first and comment after, because saving clears earlier comments.

When the agent rewrites the plan, canopy marks the changed lines in blue and scrolls to the first. They pulse for three seconds when you first see them. **Changes** in the plan's header shows them once more, then goes away. The marks stay until the next rewrite, your own edit or closing the plan. Removed lines aren't shown. `agents.plan_revision` in the [agent settings](teach-agents#config) changes how a revision is announced.

## config

These settings are under `[plan]` in `config.toml`.

<!-- settings: plan -->

| Key | Default | What it does |
| --- | --- | --- |
| `side` | `"right"` | Which side of its session a plan opens on: right or left. |
| `pulse_seconds` | `3` | Seconds the changed lines of a revised plan stand out, when first seen and on its Changes button (0..30; 0 keeps them in their resting color). |

<!-- /settings -->
