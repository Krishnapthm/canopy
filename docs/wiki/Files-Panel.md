# Files Panel

The files panel is a side panel with your space's file tree and file previews. Use it when you want to browse the project, read what an agent changed, or make a quick edit yourself, without putting a pane on the canvas. It is also where sub-agent transcripts open, and where browser, simulator and Changes panes dock by default.

![The files panel beside the canvas](images/files-panel-1.png)


## Open the panel

1. Click **Files** in the [top strip](Spaces#the-top-strip). It restores the file tab you last hid if the tab is still open. Otherwise it opens the file tree.
2. Drag the panel's left edge to resize it.

- Click **Files** while a tab is active to return to the tree. Click it again from the tree to close the panel.
- Click **Expand panel** to fill the window. Click **Restore panel** or resize the panel to return to the canvas.
- Click **Close panel** to hide it while you work in the same space. When you switch away and come back, Canopy restores that space's tree or tab, including a docked browser or simulator. A space where you have never used the panel starts with it closed.

## Switch branches

The button below the Files tree shows the branch of the checkout you are browsing, or **Detached HEAD**. Click it to see your local branches, with the current one marked **Current**. Type in **Search branches** to narrow the list. Exact matches come first, then names that start with what you typed. The list shows eight branches at a time and scrolls past that, with a soft fade at its top and bottom edges. Use the arrow keys and Enter, or click a branch. Press Escape to close the menu.

Save any Canopy editor drafts in that checkout first. Canopy switches to an existing local branch and refreshes the tree and previews after Git succeeds. Git may refuse if the switch would overwrite working changes or the branch is checked out in another worktree.

## File tree

The tree shows the active space's folder. Click a space card on Home to make that space active without entering it.

1. Click a folder to expand or collapse it.
2. Type a file name in **Filter, or ? to search in files**. To find text inside files, type `?` followed by at least two characters, such as `?TODO`.
3. Click a file or search result to open its preview. The dock shares the canvas
   viewers for PDF, Word (.docx), HTML, Markdown, JSONL, SVG, raster images and
   text. Drag to select text. On macOS, use **Open in Preview** to read the
   original PDF or image in Apple Preview.

Use **Collapse all** beside the canvas filter to close every expanded folder and keep the root entries visible. Right-click a local row to copy its absolute or relative path, rename it, move it to the system trash, show it in the system file browser, or open a terminal in its folder. Moving to the trash asks for confirmation. Folder rows also let you create a file or subfolder.

Choose **Copy** or **Cut** on a row, then **Paste** on a folder or any file inside it. If the name is taken, Canopy uses a name like `notes copy.txt` or `notes copy 2.txt`. A successful cut and paste clears that item from the Files clipboard.

Content search starts 300 ms after you stop typing. In a Git working tree it searches tracked files using Git. Elsewhere it uses recursive grep. It matches literal text, skips binary files, and shows up to five matching lines per file and 200 lines total.

- On the canvas, file tabs appear in the top strip above the panel.
- If two spaces have opened the same file, closing a linked pane in one space leaves the file tab in the other space.
- Click a tab to select it. Hover for its full path. Click its X to close it.
- Markdown and transcript previews accept text files up to 2 MiB. Word previews show the body text from up to 2 MiB of document XML.
- Other text previews accept files up to 1 MiB and show the first 400,000 UTF-16 code units.
- The tree loads at most 500 entries per folder and 5,000 entries in total.
- For files on the canvas, see [File and Note Panes](File-and-Note-Panes).

## Copy, move, and rename files

Right-click a local file or folder to **Copy**, **Cut**, or **Rename** it.
To copy or move it, right-click the destination folder and choose **Paste**.
Paste picks an available name. If another operation claims that name first,
Canopy reports a conflict and preserves the existing item.

On macOS and Linux, copies start with access restricted to the owner. Canopy
restores the source's permission bits as each file or folder finishes copying.
Moves between file systems use the same copy rules.

## Switch between Source and Preview

Markdown (`.md`, `.markdown`, `.mdx`), JSONL and SVG open in **Preview**.
Click **Source** in the file header to see the text, and **Preview** to return.
The same controls appear in a canvas file pane's helper bar. JSONL source is
read-only. On macOS, HTML opens in a local browser pane in the same tab or
canvas position. That preview does not run the page's scripts or load anything
from the network. Click **Source** in its header or helper bar to return to the file.
On Linux and Windows, HTML uses the text renderer for document content.
A Files tab and a canvas pane of the same file keep their own mode and unsaved
edits, so switching or closing one never changes the other.

- Click a web link to open a browser pane. A file link opens a Files tab. Relative links resolve from the Markdown file's folder.
- Click **Collapse folders** while the tree is visible to fold open folders.
- Click **Move to canvas** to turn the open tab into a pane on the canvas, or **Hide file tree** to give the file the panel's full width. Agents and keys can run the same actions as `panel.to_canvas` and `panel.tree`.
- Open **More** to copy the open file's absolute path with **Copy path**, or to find **Auto save**. The checked setting is the default and is shared across spaces.
- When you drag the panel narrower than about 520 px, the header's icon buttons fold into **More**. Each one keeps its icon there, so the file's path and the **Open** button keep their room. Docked panes do the same once their buttons would crowd the title.

## Read Markdown

A Markdown preview renders the file the way a chat reply looks, so a README or a
design doc reads as a page instead of raw text. Canvas file panes render it the same way.

- **Images.** A relative path such as `![flow](./img/flow.png)` loads from the
  Markdown file's folder. Absolute paths and local `file://` URLs load too. Use
  `file:///path/to/image.png` or `file://localhost/path/to/image.png`. URLs with
  other hosts show a placeholder. Each image shows at its natural size, shrinks
  to fit the column and has rounded corners.
  Canopy does not fetch remote images (`https:`) or decode embedded `data:` images,
  because it makes no network requests of its own. A small outlined label with
  the image's alt text and URL takes their place. The same label stands in for a
  missing file, a file over 32 MiB, a network share, or a file without an image
  extension (`.png`, `.jpg`, `.gif`, `.webp`, `.svg` and the like).
- **Code blocks.** Long lines scroll sideways instead of wrapping, with a
  scrollbar under the block. The language and a **Copy** button sit at the top right of
  each block. Click **Copy** to put the code on the clipboard. A check replaces
  the icon for a moment to confirm it.
- **Outline.** A document with two or more headings gets a stack of short bars
  in its left gutter, one per heading. Headings of level 3 and deeper have
  shorter, indented bars. The bar of the section at the top of the view is
  longer and in the accent color, and it follows you as you scroll. At the end
  of the document the last heading is the active one. Hover the
  bars to list every heading, then click a title (or a bar) to scroll that
  heading to the top. Plans have no outline, since you review them top to bottom.

## Browsers and simulators in the panel

A browser or simulator opens as a tab in this panel, so it sits beside your work without taking canvas space. Click **Browser** or **Simulator** in the [top strip](Spaces#the-top-strip), or let an agent run `canopy pane new browser localhost:3000`. If you have an unsaved edit, the pane opens in a background tab and your editor stays active.

- A docked pane's tab shows its kind's icon and its title (the page title or the device name). A pane wired to an agent adds a small dot in the agent's pane or inherited space color.
- Choose **Move to canvas** from the browser’s **⋯** menu or on the simulator’s [helper bar](Toolbar-and-Helper-Bar) to show the pane at its saved spot in its space. A pane without a saved spot opens in the middle of the view.
- Click **Connect** in the header and drop the wire on an agent to wire the pane. A docked pane has no place on the canvas, so no line is drawn. A dot marks the tab, and the header shows the agent's icon and name, such as **Wired to Claude Code**.
- When you select a browser, its web tabs take the place of its pane tab. Scroll the strip horizontally when there are more tabs than fit. The page stays within the panel below the browser controls as you resize it.
- Click a simulator's or inactive browser's tab X to close its pane. For the selected browser, choose **Close browser pane** from **⋯**. **Close panel** hides the panel until you need it again.

A docked pane is not on the canvas: layout, tiling and wire lines skip it. Canopy remembers docked panes between runs. On the canvas, use **Open in panel** from the browser’s **⋯** menu or its equivalent on the simulator’s helper bar. The pages themselves work as described in [Browser Pane](Browser-Pane) and [Simulator Devices](Simulator-Devices).

## Editing

Use **Source** to make a quick edit or quote an exact line without leaving the panel. For files with a rendered view, use **Preview** to switch back. You can also choose **Open here** from the menu beside the editor button.

The editor button shows your editor's icon and **Open**, or **Edit** when you edit in Canopy. Hover it to see which editor it opens, such as **Open in Cursor**. The arrow beside it lists every installed editor with its icon.

- Edits save automatically one second after you stop typing. To turn this off, open **More** and uncheck **Auto save**. The editor then shows **Save**. Press **Cmd+S** on macOS or **Ctrl+S** on Linux and Windows to save in either setting.
- Hover a line number and click **+** to open the quote menu for that line. Drag from **+** to another line to quote the whole range. This also works in read-only source views.
- The bar beside a line number shows a Git change. Green marks additions, blue marks edits, and a short red bar shows where lines were deleted. The bars refresh when you open or save the file.

The editor colors code and Markdown by syntax, using the theme's code colors (see [Themes](Settings-and-Themes#themes)), wraps long lines and highlights the line with the cursor. It accepts text files up to 1 MiB. If another program changes the file before you save, Canopy shows one error, keeps your draft and pauses auto save. Use **Save** to retry by hand. Copy your edits before reopening so you can use them with the version from disk.

An unsaved dot appears on the tab. If you select another file or tab, return to the tree, or hide the panel, choose **Keep editing** to stay in the same editor with your draft, or **Discard** to lose the edits and continue. Enter and Escape keep your draft.

## Changes

Changes is a quick review screen for what your agents did: every uncommitted file in the repository, with its diff. Click **Changes** (the compare icon) in the top strip. It opens as a tab in the Files panel and shows the uncommitted changes in the active space's Git repository. Click it again later to return to the same tab.
The header shows the changed-file count and line totals beside the pane controls. Click a file to expand its diff directly below the filename, and click it again to collapse it. You can expand several files and scroll through them together. A filename stays at the top of the list while you scroll through its diff. Green rows mark additions and red rows mark removals in the default [themes](Settings-and-Themes#themes).

Changes is a pane, so it can also sit on the canvas next to the agent whose work you are reviewing: hover its tab's header and click **Move to canvas**. On the canvas, **Open in panel** puts it back. If you turned Changes off on the welcome screen's panel page, its button stays hidden.

- The list shows at most 1,000 changed files.
- A diff shows at most 1,500 lines, with each line limited to 4,000 characters.

## Sub-agent transcripts

A transcript opened from a [sub-agent](Sub-Agents) appears as a file tab in the panel.
It is read-only and updates when the transcript changes.
Answer the sub-agent's questions in its parent agent.
