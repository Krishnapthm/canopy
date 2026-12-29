---
title: knowing when an agent needs you
description: Stop watching your agents. canopy tells you when to look.
---

When an agent finishes or gets stuck, canopy says so and says why, such as "Codex wants your approval".

![A toast saying an agent needs you, with the pane's location](shots/toast)

## where

Inside canopy you get a toast, in the bottom corner beside the orchestrator. When canopy is in the background you get a macOS notification. Click either one to jump to the agent. Nothing shows while you are already looking at it.

Change desktop notifications and sounds in **Settings** > **Alerts**.

## when

Claude Code and Codex, started from the **Agent** menu, report on their own, at no token cost. You hear when a turn finishes and when permission is needed. Claude Code also reports questions, errors and usage limits, and says when it sits waiting for you.

<!-- gap: Codex has no hooks for questions, errors or usage limits -->

Codex asks you to trust canopy's hooks once. Run `/hooks` inside it.

## orchestrator

The [orchestrator](orchestrator) notifies you when it finishes, asks, needs approval or fails while you look elsewhere. Set `orchestrator.notify` to `"always"` or `"never"` to change that.

## send

An agent can add a short note of up to 15 words. Ask for it: "Notify me when the tests pass."

```sh
canopy notify "Login fix done, tests pass"
```

## config

`[notify]` in `config.toml`:

<!-- settings: notify -->

| Key | Default | What it does |
| --- | --- | --- |
| `templated` | `true` | Show the fixed, typed notifications fired by agents' own hooks (a question, a permission request, a finished turn, a usage limit, a failure). They cost no tokens. |
| `written` | `true` | Show the short notes agents send with canopy notify. |
| `max_words` | `15` | Most words a canopy notify note may have (1..50); a longer one is refused. |
| `min_interval` | `30` | Seconds a pane must wait between two notifications (0..3600); one for the same event never repeats. |
| `question` | `true` | Notify when an agent has a question for you, or sits idle waiting for you. |
| `permission` | `true` | Notify when an agent asks for your permission. |
| `finished` | `true` | Notify when an agent finishes a turn while you are elsewhere. |
| `usage` | `true` | Notify when an agent hits its usage limit. |
| `failed` | `true` | Notify when an agent stops with an error. |

<!-- /settings -->
