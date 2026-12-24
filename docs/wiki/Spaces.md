# Spaces

A space is a room for one project. It has a folder, a name, a color and its own canvas, and every terminal or agent you start in it opens in its folder. Most people keep one space per repository, plus extra spaces for worktrees or side experiments.

Home shows all your spaces at once, so you can see where work is happening and jump straight to the agent that needs you.

![Home with three space cards](images/spaces-1.png)

## Create a space

A space starts from a folder, so creating one is one choice.

1. Click **+** in the top strip, or press `Cmd+N` (`Ctrl+Shift+N` on Linux and Windows).
2. Click **Add folder** and pick a folder in your system's folder picker. To reopen a folder you used before, click it in the list instead, or type to search the list.

The space opens right away, named after its folder. [Rename it](#rename-recolor-or-delete-a-space) whenever you like. The first time, with no folders to list, the folder picker opens by itself.

With the keyboard, `Up` and `Down` move through the list and **Add folder**, `Enter` picks the highlighted row (the first match, unless you moved) and `Esc` closes the dialog. Cancelling the folder picker takes you back to the dialog.

A folder that already has a space shows its name. Picking it makes a second space on the same folder, which is handy when you want two separate canvases for one project.

See [Machines](Machines) for the status of remote access.

## Home and space cards

Home is the zoomed-out view of every space, each drawn as a card. A card shows the space's name and color, how many terminals it has, and how many agents are working in it. A bell on a card means an agent in that space needs you.

- Double-click a card to go into its space. Or select the card and press `Enter`.
- Click **Home** in the top strip, or press `Cmd+Shift+H` (`Ctrl+Shift+H` on Linux and Windows), to come back.
- Right-click a card to rename it, change its color, arrange its panes or delete it.

## Move between spaces

Once you have a few spaces, the keyboard is fastest:

- `Cmd+1` through `Cmd+9` (`Ctrl+1` through `Ctrl+9` on Linux and Windows) go to spaces in tab order.
- `Ctrl+Tab` returns to the previous space. Press it again to switch back, like flipping between two apps.
- `Ctrl+Shift+Tab` goes further back through spaces you visited.
- The `space.select`, `space.next` and `space.prev` commands (for keys, scripts and agents) also go into the space, the same as double-clicking its card on Home.
- `Cmd+K` opens **Go to**, where you can type part of a space's name. See [Go To and Palette](Go-To-and-Palette).

Each space and Home keep their own pan and zoom, so you come back to the view you left.
The bottom strip shows agents from the same active space as the [Files panel](Files-Panel), whether you switch with the mouse or the keyboard.

## The top strip

The bar across the top of the window, from left to right:

- **Home** opens Home. It cannot be closed.
- **Space tabs**, one per space, with a folder icon and the name. A dot marks a space with an agent working or waiting for you. The active tab, and any tab you hover, shows a **Close space** button. Hover a tab, or a space's name above its box on the canvas, to see the space's folder.
- **+** opens the dialog that [creates a space](#create-a-space).
- **Tile view** turns [tile view](Canvas#tile-view) on and off. It is lit while tile view is on.
- **Changes**, **Browser** and **Simulator**, when available, and **Files** open in the [Files panel](Files-Panel). They always sit in the top-right corner, even while the panel is open, so they never move. The panel's own tabs are to their left.

On Linux, the strip also holds [Main Menu and any window controls Canopy draws](Linux-Desktop).

## Rename, recolor or delete a space

- Double-click a card's name on Home to rename it. Press `Enter` or click elsewhere to save, or `Esc` to cancel.
- Right-click a card for **Rename**, **Color** or **Delete space**.

Give a space a color to recognize its panes at a glance. For example, choose **teal** for a worktree space to tint its panes and the branch dot in the status strip. Choosing **gray** leaves panes without an inherited tint, and gray is what every new space starts with. Set `canvas.random_pane_colors = true` in [config.toml](Config-Reference) to start each new space with a random unused color instead. A [pane's own color](Panes#color-a-pane) takes priority.

> **Warning:** Deleting a space ends all of its terminals and agents. You cannot undo it.

Deleting a space also closes the Files panel tabs that belong only to it. If one of them has unsaved changes, Canopy keeps the space and shows a toast. Click the toast to open that file, then save or discard it and delete the space again.

Select **Delete space** (or click **Close space** on its tab), then click **Delete** in the confirmation dialog.

Closing the last terminal in a space does not delete it. The space stays open with its files, browsers and other panes until you delete it. Closing the tab that holds a space's last terminals asks first, and an agent running `tab.close` must pass `confirmed: true`.

Home lists up to five recently closed spaces under its shortcut hints, each with its folder. Click one to open it again in that folder. Canopy remembers one closed space per folder, and a folder that already has an open space is not listed.

## Worktree spaces

A worktree space is a space for a separate Git checkout of the same repository, on its own branch. Use one when you want agents to work on two branches at once without touching each other's files. The [Parallel Branches](Parallel-Branches) guide shows the whole workflow.

The worktree commands are on a space's menu: right-click its tab in the top strip, or its card on Home. They appear only for a space whose folder is in a Git repository.

**Create one:**

1. Right-click the space's tab in the top strip.
2. Select **New worktree** and type a branch name.
3. Press `Enter`.

Canopy uses the branch if it exists, or creates it from the current checkout. It puts the checkout under `~/.canopy/worktrees/<repo>/` and opens a space for it.

**Open an existing one:** select **Open worktree** from the same menu, type to filter, pick one with the arrow keys and press `Enter`. Canopy goes to its space, or creates one. Press `Esc` to close the dialog.

**Remove one:**

> **Warning:** **Remove worktree** deletes the checkout folder and ends the space's terminals. Uncommitted changes and unpushed submodule commits are lost.

Select **Remove worktree** from a worktree space's menu and press `Enter` to confirm. The branch stays in the repository. The main checkout cannot be removed this way.

## See also

- [Canvas](Canvas): moving around inside a space.
- [Machines](Machines): remote access status.
- [Concepts](Concepts#spaces-and-home): how spaces fit with the rest of Canopy.
