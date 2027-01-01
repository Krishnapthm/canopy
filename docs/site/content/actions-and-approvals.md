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
| Adjust | Settings, the [drawing](drawings) under the panes, [memory](memory), and your [rules and instructions](memory#write-instructions) |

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
| Puts back the drawing that showed before | A drawing file edited since is kept |
| Restores a note, rules, instructions or memory | Not if it changed since |
| Boots a simulator it shut down, returns to the space you were in | |

Some things stay. These are a sent message, an interrupted turn, an ended agent, a closed terminal or space, a closed image, PDF, visual or most mod panes, and a space it opened, since you may have work in it. A file that was already open stays open. A toast lists anything that could not be undone.

## what a helper's report can change

When a helper finishes, asks something, needs permission or fails, the chat shows one line. A reply from the orchestrator may follow, but it changes nothing until you write or answer its question.

## who may run which command

Agents can also run `canopy` commands from their terminals. canopy tells an agent from you by the terminal the command comes from, so what you type in a plain shell counts as yours.

You can do everything. The orchestrator can run every command on every pane, and `orchestrator.confirm` decides when it asks you. A program canopy cannot place can only ask whether canopy is running, its status and its list of commands.

Every other agent is free on its own things and asks for the rest. Its own things are itself and what it opened or started. A pane wired to it counts too.

| An agent's command | What happens |
|---|---|
| Acts on its own or wired panes and terminals | Runs |
| Opens a pane, terminal, tab, split or space | Runs |
| Lists panes, or only changes what you see | Runs |
| Reads or changes any other pane or terminal | Asks you |
| Wires anything that is not its own | Asks you every time, with no **Always allow** |
| Types into a plain shell, even one it opened | Asks you |
| Runs a mod's command, such as a quick command | Asks you every time, with no **Always allow** |
| Closes a wired terminal it did not start | Asks you |
| Changes something without naming a pane, such as layout, files, branches or updates | Asks you |
| Leaves out the pane where canopy would use yours | Refused |
| Something only you or the orchestrator may do | Refused |

The card names the agent, says what the command does and shows it in small print. It has **Allow** and, where it can, a box to always allow it. That covers one agent (the program and the folder it started in), one command and one target, and is saved in `agents.allow`.

You see one card at a time, in the order they were asked, with a count of how many wait. One agent can have 3 waiting, and the next is refused.

Before an agent opens a page or a simulator while one is free, you choose **Use it** or **Open a new one**.

A wire gives rights, so an agent draws one freely only between things it already has rights to. Remove a wire on the canvas and the rights go with it.

canopy asks macOS which program is calling and finds the terminal it runs in, so an agent cannot act under another's name by mistake. A shell or script an agent started counts as that agent. A program outside canopy's terminals, or one that detached from its terminal, is refused. Set `agents.unknown_callers` to `"ask"` to approve each of its commands instead.

These rules hold with `orchestrator.enabled = false` too. Set `agents.confirm` to change them. `outside`, the default, is the table above. `destructive` also asks before anything is closed or ended, and `always` asks before every change. Both keys are in the [agent settings](teach-agents#config).

- Only you can approve a plan, ask for changes to it, or open its grid; send, approve or undo in the chat; give the orchestrator role.
- Only you and the orchestrator can close a tab or a space, reset a layout, trash a file through canopy, clear browsing data or PDF highlights, and change how long cookies are kept.
- An agent wired to the pane can also close a browser pane with `canvas.browser_tab_close`, or shut down its simulator.

- Only you can edit, delete or send all comments, delete an annotation comment, put text in the orchestrator's input, reorder tabs and enter full screen.
- Only you can choose a phone, wire an agent to it, and set what agents may do on a [device](simulator#what-agents-may-do).
- Only you can read the screen's controls and press them, which works only in a window made for [tests](build-from-source#ui-tests).

A terminal agent holding the [orchestrator role](orchestrator#giving-a-terminal-agent-the-role) gets a dialog before a destructive command or a guarded setting, under the same `orchestrator.confirm` and `orchestrator.allow`. An agent that opens a tab, split or space can only start a plain shell or an installed agent there.

These rules guard against agent mistakes. They are not a security boundary against other programs on your Mac.
