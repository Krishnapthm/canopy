---
title: actions and approvals
description: What the orchestrator can do, when it asks first, and what Undo cannot take back.
---

canopy's orchestrator, the AI chat beside the canvas, changes your canvas through a fixed list of actions. canopy, not the model, checks each one and decides which wait for your click, and only you can answer. The cards cover what the orchestrator does itself, not what a helper does in its own terminal.

## what the orchestrator can do

It has two tools. One looks and one acts. Looking changes nothing and never asks.

| It can | Including |
|---|---|
| Look | Read or picture a pane, see the changes in a helper's repository, search memory, read a setting or an instruction file, list simulators |
| Open and close | Terminals, files, notes, browsers, simulators, mod panes, spaces, the voice setup form |
| Move | Open a space for a folder, show one, or take you to a pane in any space |
| Change a pane | Rename, color, pin, dock, pop out, shut down a simulator |
| Arrange | Tile, tidy, row, column, group, wire and unwire |
| Run helpers | Start on a model you name, message one or several, interrupt, stop |
| Type and write | [Sync input](grid#typing-into-several-terminals-at-once) on or off, add to a note or replace its text |
| Adjust | Settings, [memory](memory), and your [rules and instructions](memory#write-instructions) |

No action clicks or types inside a browser or simulator. **Interrupt** cancels the turn (one round of work) an agent is on and keeps the agent. It needs an agent that reports it is working. **Stop** ends the agent, the helpers it started, and closes its pane.

## what happens when a step fails

The orchestrator sends its actions as one list. canopy checks the whole list before the first one runs, so an unknown pane or setting changes nothing. If one then fails midway, the rest do not run, and what already ran stays. A message to several agents still reaches the others when one cannot be reached, and you are told who got it.

The orchestrator keeps at most 4 helpers running (`orchestrator.max_helpers`). It cannot close a note that has text, or a space that holds one or has unsaved changes.

## when it asks first

With the default `orchestrator.confirm = "destructive"`, you get a card before it does any of these things.

- ends an agent, or closes a space
- closes a terminal, plain shells included
- closes a pane that Undo cannot bring back whole, such as an image, a PDF, a visual, a plan, most mod panes, or a browser with a fixed size or showing a local file
- shuts down a simulator it did not boot, or one a helper is holding
- replaces words you wrote in a note
- sends an agent text that starts with `/` or `!`, which the agent runs as a command
- changes a guarded setting, which is anything under `orchestrator`, `agents`, `brain`, `memory`, `updates`, `trace` or `voice`, or `browser.keep_cookies`
- writes to memory, rules or instruction files

Everything else runs without asking, including starting helpers and sending them messages. It closes files opened as documents, simulator panes and other browser panes without a card; a browser comes back at its address, not with its history.

![An approval card listing two terminals to close, with Allow, Deny and Always allow buttons](shots/orchestrator-approval)

The card lists every action in the step. **Allow** runs them all, **Deny** runs none, and nothing runs until you answer. If the canvas changes while the card waits, so that it would read differently, nothing runs. With `orchestrator.confirm = "always"`, every change asks. With `"never"`, only guarded settings, memory, rules and instructions ask, plus the dictated cases below.

Misheard words are a risk, so after you [dictate](voice) a message, anything destructive, any `/` or `!` text and any message to 3 or more agents asks, whatever `confirm` and **Always allow** say. Clicking an answer to one of its questions ends this extra check.

If you let it load your own MCP servers or plugins (`orchestrator.inherit`), their tools can show a card too. **Always allow** there lasts until the agent process restarts.

## what Always allow covers

> **Careful:** **Always allow** covers a kind of action, not the one pane on the card. Allow it on closing an image and every later close runs unasked, including terminals with programs still running.

The card says what it covers, such as "every close" or "every stop". A setting is covered one key at a time. canopy saves it in `orchestrator.allow`. Remove the entry to be asked again.

It never covers guarded settings, memory, rules, instructions, closing a space, replacing your words, `/` or `!` text, or what asks because you dictated. On those cards it allows that one list, and you are asked again.

## what Undo takes back

![A muted line describing what the orchestrator did, with an Undo link](shots/orchestrator-undo)

**Undo** is on the latest line that has something to take back. It works once, in the thread where it happened, and is gone after you quit. Your next message tells the orchestrator what you undid.

| Undo does this | What to know |
|---|---|
| Closes panes it opened, helpers and terminals included | No card, and whatever runs in them ends |
| Reopens a file, browser, note or simulator pane it closed | A browser comes back at its address only |
| Puts the layout back after tile, tidy, row or column | Tile view too, if it was on |
| Reverses rename, color, pin, dock, pop out, group, wire and sync | |
| Sets a setting back | Even if you changed it again since |
| Restores a note, rules, instructions or memory | Not if it changed since |
| Boots a simulator it shut down, returns to the space you were in | |

Some things stay. These are a sent message, an interrupted turn, an ended agent, a closed terminal or space, a closed image, PDF, visual or most mod panes, and a space it opened, since you may have work in it. A file that was already open stays open. A toast lists anything that could not be undone.

## what a helper's report can change

When a helper finishes, asks something, needs permission or fails, the chat shows one line. A reply from the orchestrator may follow, but it changes nothing until you write or answer its question.

## who may run which command

Agents can also run `canopy` commands from their terminals. canopy tells an agent from you by the terminal the command comes from, so what you type in a plain shell counts as yours.

| Who | May |
|---|---|
| You | Everything |
| The orchestrator | Every command on every pane, and settings, except those only you can run |
| An agent, over agents it started | Message, read, stop, close |
| An agent, over wired panes | Message, read, group, close |
| Any agent | List panes, and commands no rule limits |

- Only you can approve a plan, ask for changes to it, or open its grid; send, approve or undo in the chat; give the orchestrator role.
- Only you and the orchestrator can close a tab or a space, reset a layout, trash a file through canopy, clear browsing data or PDF highlights, and change how long cookies are kept.
- An agent wired to the pane can also close a browser pane with `canvas.browser_tab_close`, or shut down its simulator.

A terminal agent holding the [orchestrator role](orchestrator#giving-a-terminal-agent-the-role) gets a dialog before a destructive command or a guarded setting, under the same `orchestrator.confirm` and `orchestrator.allow`. An agent that opens a tab, split or space can only start a plain shell or an installed agent there.

These rules guard against agent mistakes. They are not a security boundary against other programs on your Mac.
