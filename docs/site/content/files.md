---
title: project files and changes
description: Read, edit and review your project without leaving the canvas.
---

The file column stands left of your canvas. Drag its right edge to resize it, or click **Hide files** at its top to put it away.

Its three segments are **Files**, **Changes** (every uncommitted file, with its added and removed lines) and **Comments** (every [comment](quotes-and-comments) not sent yet). At the foot are the branch and the line totals. Click the totals to open **Changes**.

A file you click opens as a tab in front of the canvas. Click **Canvas**, the first tab, to go back. Hold a tab and move it to change the order. A blue bar shows where it goes when you let go. `Cmd+W` closes the open tab.

![A file open in a tab, beside the file tree](shots/files-panel)

## find

Each row has a one-color icon for its file type.

Click **Search files** at the top of the column, then type part of a name. To search inside files, start with `?`, such as `?TODO`. `Escape` closes the box.

Click a file to preview it. Right-click to copy its path, rename it or move it to the trash, or on a folder to close every open one.

You can also press `Cmd+P` to jump to a space, terminal or open file, or `Cmd+Shift+P` to run any command by name.

## edit

The path stands above the file. Markdown and SVG open in **Preview**. Click **Source** to edit. Your changes save on their own, or press `Cmd+S`. A bar above the file shows only when something needs you, such as a change on disk or a failed save. The bottom row names the line and column you are on.

On a code file, **Ask about file** puts it in the orchestrator's prompt box. Editors such as Cursor are under **⋯**.

Press `Cmd+F` to find text in the open file. The editor takes files up to 1 MiB.

The branch button at the foot of the column shows how files look on another branch. It's read-only and leaves your checkout alone.

## place

Choose **Open file** in the tab row's **+** menu, press `Cmd+O` in [canvas mode](canvas), or drag a file in. The preview updates as your agent edits the file.

For your own words, click **Note** on the toolbar or press `Option+Cmd+N`. Closing a note deletes its text, so canopy asks first. An agent cannot close a note with text, or its space, or remove what you wrote in it. It can fill an empty note and add to yours.

Wire a file or note to an agent with **Connect**, and the agent can read it.

## review

Choose **Changes** from the **+** menu in the tab row to read every uncommitted file in one place. A file in the **Changes** list of the column opens the tab at that file.

Pick **Unified** or **Split**, and click a file's header to fold it. **Open file** opens it.

Point at a line and click **+** to comment on it. Right-click a file in the list for **Copy path**, **Reveal in Finder** and your editor. A file page keeps those under **⋯**.

Comments on a diff join the same list as comments on files.

## config

`[changes]` in `config.toml`:

<!-- settings: changes -->

| Key | Default | What it does |
| --- | --- | --- |
| `view` | `"unified"` | How the Changes tab draws a diff: unified (one column) or split (old left, new right). The tab's own Unified and Split write it. |

<!-- /settings -->
