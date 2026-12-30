---
title: project files and changes
description: Browse, edit and review a space's project folder, including what Git says changed.
---

The file column shows the folder of your [space](spaces). It lists its files, what has changed in Git and the comments you have not sent. It only reads from your Git repository, and saving a file never overwrites a change that something else made to it on disk.

The column stands left of your canvas. Drag its right edge to resize it, or click **Hide files** at its top to put it away. Its three segments are **Files**, **Changes** and **Comments** (every [comment](quotes-and-comments) not sent yet). At the foot are the branch and the line totals. Click the totals to open **Changes**.

![A file open in a tab, beside the file tree](shots/files-panel)

## where a file opens

A file you click in the column opens as a tab in front of the canvas. Click **Canvas**, the first tab, to go back. [Tabs and side panels](tabs) covers moving and closing tabs.

To put a file on the canvas as a pane, choose **Open file** in the tab row's **+** menu, press `Cmd+O` in [canvas mode](canvas), or drag the file in. The preview updates as your agent edits the file.

## finding a file or a line

Click **Search files** at the top of the column and type part of a name. Start with `?` to search inside files, such as `?TODO`, once you have typed two characters. `Escape` closes the box.

- In a Git repository, a name search covers tracked files and new files that Git does not ignore. A `?` search covers tracked files only.
- Outside Git, a name search covers only the folders you have opened.
- A search shows at most 200 results. The tree lists up to 500 entries in a folder and 5,000 in all.

`Cmd+P` jumps to a space, terminal or open file, and `Cmd+Shift+P` runs commands by name. `Cmd+F` finds text in the open file.

## working with files in the tree

Right-click a file or folder to copy its path, **Copy**, **Cut** and **Paste** it, **Rename** it, **Reveal in Finder**, **Open terminal here** or **Move to Trash**, which asks first. A folder also offers **New file**, **New folder** and **Collapse folders**, which closes every open folder. In a space on another machine you can only copy paths.

## editing and saving a file

Markdown and SVG files open in **Preview**. Click **Source** to edit. The editor takes files up to 1 MiB.

Your edits save on their own a second after you stop typing. To save by hand with `Cmd+S` instead, uncheck **Auto save** under **⋯** above the file.

If the file changed on disk while you had unsaved edits, the save is refused and your text stays in the editor. A bar above the file says what happened. It also appears when a save fails for another reason. The bottom row names the line and column you are on.

On a code file, **Ask about file** puts it in the [orchestrator](orchestrator)'s prompt box. **⋯** above the file also opens it in an installed editor such as Cursor, copies its path or reveals it in Finder.

## viewing another branch

Click the branch at the foot of the column and pick a local branch. The column then shows the files as they are on that branch, read-only, and your checkout and terminals stay as they are. **Changes** and the line totals are empty while you look. Pick the checked-out branch to go back.

## reviewing every uncommitted change

**Changes** lists each file that differs from the last commit, staged or not, and each new file that Git does not ignore, with its added and removed lines. Changes inside a submodule's own files are left out. The list shows at most 1,000 files. canopy reads it without running the filters or diff programs your repository configures.

Click a file in the column's list, or choose **Changes** from the **+** menu in the tab row. Pick **Unified** or **Split**, and click a file's header to fold it. **Open file** opens it.

Point at a line and click **+** to comment on it. This works for files on your Mac. These comments join the same list as comments on files. Right-click a file in the list for **Copy path**, **Reveal in Finder** and your editor.

## notes and wires

For your own words, click **Note** on the toolbar or press `Option+Cmd+N`. Closing a note deletes its text, so canopy asks first. An agent cannot close a note with text, or its space, or remove what you wrote in it. It can fill an empty note and add to yours.

Wire a file or note to an agent with **Connect**, and the agent can read it.

## config

These settings are under `[changes]` in `config.toml`.

<!-- settings: changes -->

| Key | Default | What it does |
| --- | --- | --- |
| `view` | `"unified"` | How the Changes tab draws a diff: unified (one column) or split (old left, new right). The tab's own Unified and Split write it. |

<!-- /settings -->
