---
title: notifications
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

Any command in a canopy terminal can also say what happened. canopy writes the heading, such as "Claude Code has a question", and your text goes below it.

```sh
canopy notify --kind failed "Tests failed on main"
```

The kinds are `question`, `permission`, `finished`, `usage`, `failed` and `note`, each with its own switch below (`note` is `written`). A question is cut to 20 words. Mod panes send the same with the `notify.send` command.

## config

`[notify]` in `config.toml`:

<!-- settings: notify -->

| Key | Default | What it does |
| --- | --- | --- |
| `templated` | `true` | Show typed notifications (a question, a permission request, a finished turn, a usage limit, a failure), from agents' own hooks, canopy notify --kind or a pane. |
| `written` | `true` | Show the notes agents and panes send (canopy notify without a kind). |
| `max_words` | `15` | Most words the text of a canopy notify may have (1..50); a longer one is refused, except a question, which is cut to 20. |
| `min_interval` | `30` | Seconds a pane must wait between two notifications (0..3600); one for the same event never repeats. |
| `question` | `true` | Notify when an agent has a question for you, or sits idle waiting for you. |
| `permission` | `true` | Notify when an agent asks for your permission. |
| `finished` | `true` | Notify when an agent finishes a turn while you are elsewhere. |
| `usage` | `true` | Notify when an agent hits its usage limit. |
| `failed` | `true` | Notify when an agent stops with an error. |

<!-- /settings -->
