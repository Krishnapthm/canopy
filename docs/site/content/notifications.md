---
title: notifications
description: Stop watching your agents. Canopy tells you when to look.
---

When an agent finishes or gets stuck, Canopy says so and says why, such as "Codex wants your approval".

![A toast saying an agent needs you, with the pane's location](shots/toast)

## where

Inside Canopy you get a toast. When Canopy is in the background you get a macOS notification. Click either one to jump to the agent. Nothing shows while you are already looking at it.

Change desktop notifications and sounds in **Settings** > **Alerts**.

## when

Claude Code and Codex, started from the **Agent** menu, report on their own, at no token cost. You hear when a turn finishes and when permission is needed. Claude Code also reports questions, errors and usage limits, and says when it sits waiting for you.

<!-- gap: Codex has no hooks for questions, errors or usage limits -->

Codex asks you to trust Canopy's hooks once. Run `/hooks` inside it.

## orchestrator

The [orchestrator](orchestrator) notifies you when it finishes, asks, needs approval or fails while you look elsewhere. Set `orchestrator.notify` to `"always"` or `"never"` to change that.

## send

An agent can add a short note of up to 15 words. Ask for it: "Notify me when the tests pass."

```sh
canopy notify "Login fix done, tests pass"
```
