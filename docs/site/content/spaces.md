---
title: spaces
description: One canvas per project, all visible from Home.
---

A space is one project: a folder, a name, a color and its own canvas. New terminals and agents start in that folder.

## create

Click **+** in the strip on the left, or press `Cmd+N`. Pick a folder from the list, or click **Add folder** to choose another. The space opens right away, named after its folder. A folder can have more than one space.

## switch

Click a space in the strip on the left. Widen the strip to see full names and how many agents are working; once the list no longer fits, it has a **Search spaces** box.

**Home** shows every space as a card, with a bell when an agent needs you. Double-click a card to go in, or press `Cmd+Shift+H` to come back.

![Home with a card for each space, showing how many terminals are working](shots/home)

- `Cmd+1` to `Cmd+9` jump to a space in tab order.
- `Cmd+K` opens **Go to**, where you type a name.

## edit

Click the space's name above the file column, type, and press `Enter`. `Escape` keeps the old name, and an empty name calls the space after its folder again.

Right-click a card for **Rename**, **Color** or **Delete space**. A color tints the space's panes so you can tell projects apart.

> **Careful:** deleting a space ends all its terminals and agents, and can't be undone.

Home lists recently closed spaces, so you can reopen one in the same folder.

## worktrees

Two agents editing one checkout trip over each other. A worktree space gives each branch its own checkout and canvas.

1. Right-click the space in the strip and choose **New worktree**.
2. Type a branch name and press `Enter`.

canopy creates the branch if needed, puts the checkout under `~/.canopy/worktrees` and opens it. **Open worktree** on the same menu reopens an existing one. These appear only for Git repositories.

When you're done, choose **Remove worktree**. The branch stays, but the checkout folder and its terminals go, along with any uncommitted changes.
