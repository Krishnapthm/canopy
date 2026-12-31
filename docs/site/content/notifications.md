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

An agent, or any command in a canopy terminal, can send one. Ask for it: "Notify me when the tests pass."

```sh
canopy notify "Login fix done, tests pass"
canopy notify --kind question "Keep the old columns or drop them?"
cargo test || canopy notify --kind failed
```

The kinds are `question`, `permission`, `finished`, `usage`, `failed` and `note` (the default). canopy writes the heading, such as "Codex has a question". Your text goes under it, up to 15 words, or 20 for a question. Only a note needs text.

A mod pane runs the `pane.notify` command. Clicking the notification shows that pane.

```js
run("pane.notify", { pane: props().pane, kind: "finished", text: "Export saved" });
```

## how it works

Every notification is a kind, an optional short text and the pane to jump to. canopy writes the heading from the kind and the sender's name, so it reads the same for every agent. The same kind with the same text shows once per agent turn. In a plain shell or a mod pane, it can show again after `min_interval`.

## config

`[notify]` in `config.toml`:

<!-- settings: notify -->

| Key | Default | What it does |
| --- | --- | --- |
| `templated` | `true` | Show the typed notifications (a question, a permission request, a finished turn, a usage limit, a failure) from agents' own hooks, canopy notify --kind and panes. Hook ones cost no tokens. |
| `written` | `true` | Show the short notes sent with canopy notify and by panes. |
| `max_words` | `15` | Most words a canopy notify note may have (1..50); a longer one is refused. Also bounds the text of the other kinds, except a question. |
| `question_max_words` | `20` | Most words of a question shown in its notification (1..50). |
| `min_interval` | `30` | Seconds a pane must wait between two notifications (0..3600); one for the same event never repeats. |
| `question` | `true` | Notify when an agent has a question for you, or sits idle waiting for you. |
| `permission` | `true` | Notify when an agent asks for your permission. |
| `finished` | `true` | Notify when an agent finishes a turn while you are elsewhere. |
| `usage` | `true` | Notify when an agent hits its usage limit. |
| `failed` | `true` | Notify when an agent stops with an error. |

<!-- /settings -->
