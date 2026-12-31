---
title: actions and approvals
description: What the orchestrator can do, and when it stops to ask.
---

canopy's orchestrator, the AI chat beside the canvas, acts on your behalf and asks before risky steps. It has two tools: one looks, one acts. Several actions travel together, so "open a terminal, start a helper and tile" is one step.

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

**Interrupt** cancels the turn (one round of work) an agent is on and keeps the agent. **Stop** ends the agent and closes its pane. Interrupting needs an agent that reports it is working, and canopy says so if it cannot confirm that the turn stopped.

A message to several agents goes to each in turn. If one cannot be reached the others still get it, and you are told who did and who did not.

Every action is checked before the first one runs, so a typo changes nothing. If one fails midway, the rest do not run. It keeps at most 4 helpers going (`orchestrator.max_helpers`). It never clicks or types inside a browser or simulator.

## undo

![A muted line describing what the orchestrator did, with an Undo link](shots/orchestrator-undo)

Click **Undo** on the latest line to take it back. Your next message tells it what you undid. A sent message, an interrupted turn, an ended agent and a closed space stay that way. So does a space it opened, since you may have work in it, and the pane of a file that was already open when it "opened" it. After tidying or tiling, Undo puts your own layout back, and tile view too if it was on. A note gets its old text back, unless it changed since.

## approvals

Before it ends an agent, closes a terminal or a space, closes a pane that Undo cannot bring back whole (an image, a PDF, a visual or most mod panes), shuts down a simulator someone else is using, changes a guarded setting, replaces words you wrote in a note, or writes to its rules, instruction files or memory, you get a card. Nothing in that step runs until you answer.

![An approval card with Deny, Always allow and Allow buttons](shots/orchestrator-approval)

Adding to a note keeps your words, so it does not ask. **Always allow** stops asking for that kind of action only, and saves it in `orchestrator.allow`. It never covers replacing your words. Changing a guarded setting (one that affects what agents may do or where data goes, such as `voice`) and writing rules, instructions or memory always ask, even with `orchestrator.confirm = "never"`. Closing a space, replacing your words and sending text that starts with `/` or `!` (an agent runs it as a command) ask unless it is `never`. Set `orchestrator.confirm = "always"` to approve every change.

After you [dictate](voice) a message, anything destructive and any message to 3 or more agents asks, whatever you allowed before.

## how it works

An agent is a program that an AI model drives, so it can misread a request or pick the wrong pane. The orchestrator can only do what is in its fixed list of actions, and canopy, not the model, decides which of them wait for your click. The more an action could lose, the more likely it is to ask.

## reports

When a helper finishes, asks something, needs permission or fails, the chat shows one line. A reply from the orchestrator may follow, but it changes nothing until you write or answer its question.

## permissions

You can do everything. The orchestrator can run every command on every pane, and `orchestrator.confirm` decides when it asks you. A program canopy cannot place can only ask whether canopy is running, its status and its list of commands.

Every other agent is free on its own things and asks for the rest. Its own things are itself and what it opened or started. A pane wired to it counts too.

| An agent's command | What happens |
|---|---|
| Acts on its own or wired panes and terminals | Runs |
| Opens a pane, terminal, tab, split or space | Runs |
| Lists panes, or only changes what you see | Runs |
| Reads or changes any other pane or terminal | Asks you |
| Wires anything that is not its own | Asks you every time, with no Always allow |
| Types into a plain shell, even one it opened | Asks you |
| Runs a mod's command, such as a quick command | Asks you every time, with no Always allow |
| Closes a wired terminal it did not start | Asks you |
| Changes something without naming a pane, such as layout, files, branches or updates | Asks you |
| Leaves out the pane where canopy would use yours | Refused |
| Something only you or the orchestrator may do | Refused |

The card names the agent and what it wants to use, says what the command does, and shows the command in small print. It has **Allow** and, where it can, a box to always allow it. That covers one agent (the program and the folder it started in), one command and one target, and is saved in `agents.allow`.

You see one card at a time, in the order they were asked, with a count of how many more wait. One agent can have 3 waiting, and the next one is refused.

Before an agent opens a page or a simulator while one is free, on the canvas or docked at the side, you choose **Use it** or **Open a new one**. A docked one stays docked.

canopy asks macOS which program is calling and finds the terminal it runs in, so an agent cannot act under another's name by mistake. A shell or script that an agent started counts as that agent. A shell you opened counts as you.

A program outside canopy's terminals, or one that detached from its terminal, cannot be placed, so it is refused. Set `agents.unknown_callers = "ask"` to approve each of its commands instead.

A wire gives rights, so an agent draws one freely only between things it already has rights to. Any other wire asks you. Remove a wire on the canvas and the rights go with it.

These rules hold with `orchestrator.enabled = false` too.

Some commands decide something for you or destroy something that does not come back, so agents cannot run them just because they can reach canopy:

- Only you: approve a plan, ask for changes to it, or open its grid.
- Only you: edit, delete or send all comments, delete an annotation comment, put text in the orchestrator's prompt box, reorder tabs and enter full screen.
- Only you: read the screen's controls and press them, which works only in a window made for [tests](build-from-source#ui-tests).
- Only you: choose a phone, wire an agent to it, and set what agents may do on a [device](simulator#control).
- Only you and the orchestrator: close a tab or a space, reset a layout, trash a file through canopy, clear browsing data or PDF highlights, and change how long cookies are kept.

An agent that opens a tab, split or space can only start a plain shell or an installed agent there.

> **Careful:** these rules guard against agent mistakes. They are not a security boundary against other programs on your Mac.

## config

Set `agents.confirm` in `config.toml`. `outside` (the default) is the table above. `destructive` also asks before anything is closed or ended, and `always` before every change. Both keys are in the settings on [teach agents](teach-agents#config).
