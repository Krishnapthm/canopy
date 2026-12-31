---
title: notifications
description: Stop watching your agents. canopy tells you when to look.
---

When an agent finishes or gets stuck, canopy says so and says why, such as "Codex wants your approval".

![A toast saying an agent needs you, with the pane's location](shots/toast)

## where

Inside canopy you get a toast, in the bottom corner beside the orchestrator. When canopy is in the background you get a macOS notification. Click either one to open the terminal or pane. Automatic agent notices stay quiet while you are looking at that terminal.

Change desktop notifications and sounds in **Settings** > **Alerts**.

## when

Claude Code and Codex, started from the **Agent** menu, report on their own, at no token cost. You hear when a turn finishes and when permission is needed. Claude Code also reports questions, errors and usage limits, and says when it sits waiting for you.

<!-- gap: Codex does not report questions, errors or usage limits automatically -->

Codex asks you to trust canopy's hooks once. Run `/hooks` inside it.

## orchestrator

The [orchestrator](orchestrator) notifies you when it finishes, asks, needs approval or fails while you look elsewhere. Set `orchestrator.notify` to `"always"` or `"never"` to change that.

## how it works

Agent hooks and the `pane.notify` command report a kind, such as `question` or `finished`. canopy writes the heading using the kind and the source's name. A question can show up to 20 words of its text, and a note shows the agent's short message.

## send

Run these from a canopy terminal. The first opens that terminal when clicked. The second opens the pane you named.

```sh
canopy do pane.notify --kind question --body "Which branch should I use?"
canopy do pane.notify --kind finished --pane p1
```

Use a pane ID from `canopy ls`. A mod can send the same notice with `run("pane.notify", {kind: "finished", pane: id})`.

Send a short note with `canopy notify "Login fix done, tests pass"`, or use `pane.notify` with kind `note` and a body. Notes allow 15 words by default. Question and note bodies show up to 200 characters.

Manual notices use the 30-second interval per destination. A notice can replace an earlier one for the same turn, such as a note replacing a finished notice. The command replies with `sent: false` when a notice is turned off, repeats or arrives too soon.

## config

`[notify]` in `config.toml`:

<!-- settings: notify -->

| Key | Default | What it does |
| --- | --- | --- |
| `templated` | `true` | Show typed notifications from hooks, commands and panes. |
| `written` | `true` | Show short notes from commands and panes. |
| `max_words` | `15` | Most words a note may have (1..50). A longer note is refused. |
| `min_interval` | `30` | Seconds between pane notices (0..3600). An agent that needs you can interrupt a quieter notice. |
| `question` | `true` | Show question notices. |
| `waiting` | `true` | Show notices when an agent is waiting for you. |
| `permission` | `true` | Show permission notices. |
| `finished` | `true` | Show finished notices. |
| `usage` | `true` | Show usage limit notices. |
| `failed` | `true` | Show failure notices. |

<!-- /settings -->
