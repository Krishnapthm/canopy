---
title: knowing when an agent needs you
description: Which agent events notify you, where the notification appears and how to quiet it.
---

canopy notifies you when an agent needs you or finishes, and says which, such as "Codex wants your approval". Clicking the notification jumps to that agent.

![A toast saying an agent needs you, with the pane's location](shots/toast)

## where the notification appears

Inside canopy you get a toast, in the bottom corner beside the orchestrator. When canopy is in the background you get a macOS notification. If you turned those off, or macOS does not allow them, you get the toast.

No toast or macOS notification appears for the agent you are looking at. The sound can still play, so a question, a permission request or a hook's finished turn is heard even when its pane is in front of you.

Turn **Desktop notifications** and **Play sounds** on or off in **Settings** > **Alerts**.

## which events notify you

Claude Code and Codex report events through hooks, commands they run at set moments. These cost no tokens.

| Event | Claude Code | Codex |
|---|---|---|
| A turn finished | yes | yes |
| Permission is needed | yes | yes |
| A question | yes | no |
| It sits waiting for you | yes | no |
| An error or a usage limit | yes | no |

Start Codex from the **Agent** menu, then run `/hooks` inside it once to trust canopy's hooks. Another agent that reports its status to [herdr-core](https://herdr.dev/core) gets a plainer notification, that it needs you or finished.

A [helper](helpers), an agent that another agent started, does not notify you of these events. A note it sends does reach you.

You get one notification per agent for each event in a turn. `min_interval` spaces out only finished turns and notes. One that arrives too soon after the last is dropped, not delayed. Questions, permission requests, errors and usage limits always come through.

## when the orchestrator notifies you

The [orchestrator](orchestrator) notifies you when it finishes, asks, needs approval or fails while you look elsewhere. Set `orchestrator.notify` to `"always"` or `"never"` to change that.

## how an agent sends you a note

An agent can add a short note of up to 15 words. Ask for it with "Notify me when the tests pass." The agent runs this in its terminal.

```sh
canopy notify "Login fix done, tests pass"
```

A longer note is refused. A note takes the place of the same turn's finished notification.

## config

These settings are under `[notify]` in `config.toml`.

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
