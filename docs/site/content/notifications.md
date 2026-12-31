---
title: notifications
description: Stop watching your agents. canopy tells you when to look.
---

When an agent finishes or gets stuck, canopy says so and says why, such as "Codex wants your approval".

![A toast saying an agent needs you, with the pane's location](shots/toast)

## where

Inside canopy you get a toast, in the bottom corner beside the orchestrator. When canopy is in the background you get a macOS notification. Click either one to jump to the agent. Automatic alerts stay quiet while you are already looking at the agent.

Change desktop notifications and sounds in **Settings** > **Alerts**.

## when

Claude Code and Codex, started from the **Agent** menu, report on their own, at no token cost. You hear when a turn finishes and when permission is needed. Claude Code also reports questions, errors and usage limits, and says when it sits waiting for you.

<!-- gap: Codex has no hooks for questions, errors or usage limits -->

Codex asks you to trust canopy's hooks once. Run `/hooks` inside it.

## orchestrator

The [orchestrator](orchestrator) notifies you when it finishes, asks, needs approval or fails while you look elsewhere. Set `orchestrator.notify` to `"always"` or `"never"` to change that.

## send

An agent or pane can request a banner with `notice.send`. The banner opens the caller's terminal by default. Use `--pane` to open a specific pane.

```sh
canopy do notice.send --kind question --body "Which branch should I test?"
canopy do notice.send --kind failed --pane p1
canopy notify "Login fix done, tests pass"
```

In a mod, use `run("notice.send", { kind: "finished", pane: id })` with the pane's ID.

## how it works

Canopy writes the heading from the kind and the pane or agent name. Questions show the first 20 words of the supplied body, and notes accept up to 15 words by default. The 30-second interval applies per target to new notices sent with `notice.send`.

## config

`[notify]` in `config.toml`:

<!-- settings: notify -->

| Key | Default | What it does |
| --- | --- | --- |
| `templated` | `true` | Show typed notifications from hooks, agents and panes, except short notes. |
| `written` | `true` | Show short notes from agents and panes. |
| `max_words` | `15` | Most words a short note may have (1..50). A longer one is refused. |
| `min_interval` | `30` | Seconds between new requested notices for the same pane or terminal (0..3600). Automatic notices that need your attention can arrive sooner. |
| `question` | `true` | Show question notices. Also controls waiting notices. |
| `waiting` | `true` | Show waiting notices when question notices are enabled. |
| `permission` | `true` | Show permission notices. |
| `finished` | `true` | Show finished notices. |
| `usage` | `true` | Show usage limit notices. |
| `failed` | `true` | Show failure notices. |

<!-- /settings -->
