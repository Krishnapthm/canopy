---
title: spaces and projects
description: A space per project folder, each with its own canvas, and worktrees for branches.
---

A space is one project, with a folder, a name, a color and its own [canvas](canvas). New terminals and agents start in that folder, and switching to another space stops nothing in the one you leave.

## creating a space

Click **New** under the spaces in the strip on the left, or press `Cmd+N`. Pick a folder from the list of ones you have used, or click **Add folder** to choose another. The first time, the system's folder picker opens right away.

The space opens at once, named after its folder. A folder can have more than one space, each with its own canvas and terminals.

## switching between spaces

Click a space in the strip. **Expand or collapse spaces**, at the foot of the strip, shows full names and how many terminals are active in each. When the list no longer fits, a **Search spaces** box appears.

**Home** shows every space as a card, with an amber dot when an agent needs you. Double-click a card to go in, or press `Cmd+Shift+H` to come back.

![Home with a card for each space, showing how many terminals are working](shots/home)

- `Cmd+Option+1` to `Cmd+Option+9` jump to a space, in the strip's order.
- `Cmd+Option+[` and `Cmd+Option+]` go to the previous and next space.
- `Cmd+K` opens **Go to**, where you type a name.

## usage and quick commands in the strip

Two tools stay at the foot of the strip.

- **Usage** shows, for each agent, how much of the plan limit closest to running out is used.
- **Quick commands** is the bolt under it. See [saved commands](quick-commands).

Rest the pointer on one to open its card beside the strip, and move away to close it. The usage card lists every limit and when it resets. Click, and the card stays until you click anywhere else. Set `spaces.tools_open` to `"click"` to open them only by clicking.

## renaming and coloring a space

Click the space's name above the file column, type, and press `Enter`. `Escape` keeps the old name, and an empty name calls the space after its folder again.

Right-click a space in the strip, or its card on **Home**, for **Rename** and **Color**. A color tints the space's panes so you can tell projects apart.

## what deleting a space stops

Right-click the space and choose **Delete space**. canopy asks first. Deleting ends the space's terminals and agents and closes its other panes, and it can't be undone. Your files stay on disk.

> **Careful:** a note's text lives only in canopy, so deleting its space deletes the text.

If a file tab of the space has unsaved changes, save or discard them first. An agent cannot delete a space that holds a note you wrote in.

**Home** lists up to five closed spaces under **Recent**. Click one to open a new space with the same name and folder. Its old panes don't come back.

## working on two branches with worktrees

Two agents editing one checkout trip over each other. A Git worktree is a second checkout of the same repository in its own folder, and canopy gives each one its own space.

1. Right-click the space in the strip and choose **New worktree**.
2. Type a branch name and press `Enter`.

canopy puts the checkout under `~/.canopy/worktrees` and opens it. A branch that exists is checked out, and a new one starts from the commit your space is on. **Open worktree** on the same menu goes back to an existing one. Both appear only for Git repositories.

When you're done, right-click the worktree's space and choose **Remove worktree**. The branch stays. The space, its terminals and the checkout folder go, and so do any uncommitted changes. The dialog tells you when there are some.

## config

These settings are under `[spaces]` in `config.toml`.

<!-- settings: spaces -->

| Key | Default | What it does |
| --- | --- | --- |
| `width` | `60.0` | Width of the closed spaces strip in px (52..160). |
| `text_size` | `11.0` | Size of the space names in the closed strip in px (9..16). |
| `tools` | `["usage", "quick_commands"]` | The tools at the foot of the spaces strip, top to bottom: usage (the percent used, per agent) and quick_commands. One left out moves to the tab row's menu. |
| `tools_open` | `"hover"` | What opens a tool's card: hover (resting the pointer on it, or a click) or click. A click keeps the card open until you click elsewhere. |

<!-- /settings -->
