---
title: actions and approvals
description: What the orchestrator can do, and when it stops to ask.
---

The chat's orchestrator has two tools: one looks, one acts. Several actions travel together, so "open a terminal, start a helper and tile" is one step.

## actions

| It can | Including |
|---|---|
| Look | Read or picture a pane, see what a helper changed, search memory, check a setting |
| Open and close | Terminals, files, notes, browsers, simulators, mod panes, spaces |
| Move | Open a space for a folder, show one, or take you to a pane in any space |
| Change a pane | Rename, color, pin, dock, pop out |
| Arrange | Tile, tidy, row, column, group, wire and unwire |
| Run helpers | Start on a model you name, message one or several, interrupt, stop |
| Type and write | [Sync input](canvas#sync-typing) on or off, add to a note or replace its text |
| Adjust | Settings, [memory](memory), and your [rules and instructions](instructions) |

**Interrupt** cancels the turn an agent is working on and keeps the agent. **Stop** ends the agent and closes its pane. Interrupting works for Claude Code and Codex, whose key for it Canopy knows.

A message to several agents goes to each in turn. If one cannot be reached the others still get it, and you are told who did and who did not.

Every action is checked before the first one runs, so a typo changes nothing. If one fails midway, the rest do not run. It keeps at most 4 helpers going (`orchestrator.max_helpers`). It never clicks or types inside a browser or simulator.

## undo

![A muted line describing what the orchestrator did, with an Undo link](shots/orchestrator-undo)

Click **Undo** on the latest line to take it back. Your next message tells it what you undid. A sent message, an interrupted turn, an ended agent and a closed space stay that way. So does a space it opened, since you may have work in it, and the pane of a file that was already open when it "opened" it. After tidying or tiling, Undo puts your own layout back, and tile view too if it was on. A note gets its old text back, unless it changed since.

## approvals

Before it ends an agent, closes a terminal or a space, closes a pane that Undo cannot bring back whole (a browser with several tabs, an image, a PDF, a visual or most mod panes), shuts down a simulator someone else is using, changes a guarded setting, replaces words you wrote in a note, or writes to its rules, instruction files or memory, you get a card. Nothing in that step runs until you answer.

![An approval card with Deny, Always allow and Allow buttons](shots/orchestrator-approval)

Adding to a note keeps your words, so it does not ask. **Always allow** stops asking for that kind of action only, and saves it in `orchestrator.allow`. It never covers replacing your words. Changing a guarded setting and writing rules, instructions or memory always ask, even with `orchestrator.confirm = "never"`. Closing a space always asks too unless it is `never`, and so does text starting with `/` or `!`, which an agent runs as a command. Set `orchestrator.confirm = "always"` to approve every change.

## reports

When a helper finishes, asks something, needs permission or fails, the chat shows one line. A reply from the orchestrator may follow, but it changes nothing until you write or answer its question.

## permissions

| Who | May |
|---|---|
| You | Everything |
| The orchestrator | Every command on every pane, and settings |
| An agent, over agents it started | Message, read, stop, close |
| An agent, over wired panes | Message, read, group, close |
| Any agent | List panes |

Some commands destroy something that does not come back, so agents cannot run them just because they can reach Canopy:

- Only you and the orchestrator: close a tab or a space, reset a layout, trash a file through Canopy, clear browsing data or PDF highlights, and change how long cookies are kept.
- Also an agent wired to the pane: close one of its browser tabs, or shut down its simulator.

An agent that opens a tab, split or space can only start a plain shell or an installed agent there.

> **Careful:** these rules guard against agent mistakes. They are not a security boundary against other programs on your Mac.
