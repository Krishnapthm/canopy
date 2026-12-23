# File and Note Panes

File panes and note panes put text on the canvas next to your agents. A **file pane** shows a file from disk, such as the module you are discussing or a plan an agent wrote. A **note pane** holds text you type straight into the canvas, such as a checklist, a plan or instructions you want several agents to share.

Both can be wired to agents, which lets those agents find and read them.

## File panes

### Open a file

- Click **Open file** on the toolbar, or press `Cmd+O` (`Ctrl+O` on Linux and Windows) in canvas mode, and pick a file.
- Drag a file onto the canvas.
- Ask an agent to open one next to itself. It runs:

  ```sh
  canopy pane new file ./README.md --wire
  ```

If the file already has a canvas pane, Canopy moves that pane to you. A copy open in the Files panel keeps its own reading position. Moving a file pane to another space removes its wires, because wires only join panes in the same space.

### What you can do with it

- **Read it.** Double-click the pane to enter it, then scroll or drag across text. Hovering leaves the text alone. Until you enter the pane, scrolling over it pans the canvas and pinch or Cmd+scroll (Ctrl+scroll on Linux and Windows) zooms the canvas.
- **Zoom the canvas.** A file or note keeps the line breaks it has at 100% zoom. Resize the pane to change the width of the text.
- **Read Markdown.** A Markdown file opens rendered, with local images, a **Copy** button on code blocks and a heading outline in the left gutter. See [Read Markdown](Files-Panel#read-markdown).
- **Quote from it.** Select lines and click the quote icon to send them to an agent with the path and line numbers. See [Point Agents at Things](Point-Agents-at-Things#lines-in-a-file).
- **Edit it.** Enter the pane and type in **Source**. For files that open in **Preview**, choose **Source** in the helper bar first. **Open as tab** opens a separate editor in the [Files panel](Files-Panel).
- **Wire it.** Click **Connect** and then an agent. The agent then sees the file in `canopy wire` and can read it with `canopy pane read`. A file can be wired to terminals and agents, but not to another file.

Switch spaces freely while editing. Canopy keeps the draft and any pending
Auto save in the pane's editor while it is hidden.
To close a pane with unsaved changes, save or undo the edits first. The same
rule applies when closing its space or when an agent runs `canopy pane close`.

### Follow edits on disk

Keep a preview open while an agent edits the file. The preview updates on a file
notification, including when the writer saves to a temporary file and replaces
the original. If the file briefly disappears or cannot be read, the viewer keeps
its last good content. The canvas keeps its zoom and the preview keeps its scroll
position as far as the new content allows. The preview keeps selections it can
still resolve. Source editors keep your unsaved drafts.

The canvas and [Files panel](Files-Panel#file-tree) use the same preview formats.

## Plan previews

When an agent writes a plan to Markdown, open it with `canopy pane new plan <path>`.
For supported approval sessions, see [Plan Review](Plan-Review).
Canopy shows the rendered file in a tab in the Files panel, switches
the panel to the current space, and remembers the calling agent as the first
comment target. Plan tabs fill the panel while selected. Select text to add a
comment, or choose **Edit plan** to change its Markdown in the Source editor.
Running the command again shows the copy that is already open. When the plan
file changes, from your edit or from an agent, Canopy clears its comments and
shows a toast; an agent's change is also
[marked and brought forward](Plan-Review#when-the-agent-revises-a-plan). See [Comments](Comments) for how comments are stored and sent.

```sh
canopy pane new plan ./docs/plan.md
```

From a Canopy terminal, the plan pane is wired to the caller by default; pass
`--no-wire` to skip that connection while keeping the caller as the first
comment target. The command prints the pane id, so the agent can read the plan
with `canopy pane read <id>` or close it with `canopy pane close <id>`. The
opener is optional, so the same command works from a shell outside Canopy.

## Note panes

### Make a note

1. Right-click empty canvas and choose **New Sticky Note**, click **Note** on the toolbar, or press `Option+Cmd+N` (`Ctrl+Alt+N` on Linux and Windows).
2. Click the note and type. To move it, hover over the note and drag the grip in its helper bar.

The `t` shortcut also opens a note while the canvas has focus.

Every edit is saved as you type, in `canvas.json` in the app home, so notes survive restarts. A note is not a file in your project, so it never shows up in Git.

### Use notes with agents

Wire a note to an agent the same way you wire a file. The agent reads it with `canopy pane read`. Some ways people use notes:

- A plan that two paired agents both follow, so you can edit the plan in one place.
- A running list of things you noticed while testing, to hand over in one go.
- A scratchpad an agent writes to: agents can open a note next to themselves with `canopy pane new mod:note --wire`.

### Closing a note

> **Warning:** Closing a note deletes its text. Canopy asks before closing a note that has any text other than spaces.

Agents cannot close a note that has text in it, even if you ask them to. Only you can.

## See also

- [Images and PDFs](Images-and-PDFs) for other files you open on the canvas.
- [Agent Pane Commands](Agent-Pane-Commands) for what agents can do with these panes.
- [Wiring](Wiring) for what a wire does.
