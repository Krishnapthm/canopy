---
title: actions and approvals
description: What the orchestrator can do, and when it stops to ask.
---

The chat's orchestrator has two tools: one looks, one acts. Several actions travel together, so "open a terminal, start a helper and tile" is one step.

## actions

| It can | Including |
|---|---|
| Look | Read or picture a pane, search memory, check a setting |
| Open and close | Terminals, files, browsers |
| Arrange | Tile, tidy, row, column, group, wire |
| Run helpers | Start, message, stop |
| Adjust | Settings, and facts to [remember](memory) |

Every action is checked before the first one runs, so a typo changes nothing. If one fails midway, the rest do not run. It keeps at most 4 helpers going (`orchestrator.max_helpers`).

## undo

![A muted line describing what the orchestrator did, with an Undo link](shots/orchestrator-undo)

Click **Undo** on the latest line to take it back. A sent message and an ended agent stay that way.

## approvals

Before it ends an agent, closes a terminal or changes a guarded setting, such as its own rules, you get a card. Nothing in that step runs until you answer.

![An approval card with Deny, Always allow and Allow buttons](shots/orchestrator-approval)

**Always allow** sets `orchestrator.confirm = "never"`. Choose `"always"` to approve every change.

## reports

When a helper finishes, asks something, needs permission or fails, the chat shows one line. A reply from the orchestrator may follow, but it changes nothing until you write.

## permissions

| Who | May |
|---|---|
| You | Everything |
| The orchestrator | Every command on every pane, and settings |
| An agent, over agents it started | Message, read, stop, close |
| An agent, over wired panes | Message, read, group, close |
| Any agent | List panes |

> **Careful:** these rules guard against agent mistakes. They are not a security boundary against other programs on your Mac.
