# Panes

Everything on the canvas is a pane: a terminal, an agent, a file, a note, an image, a web page, a simulator. They all move, select, wire and close the same way, and each kind adds its own tools on top. This page covers what is common to all of them.

## Pane kinds

| Kind | Use it for | Page |
|---|---|---|
| Terminal | A shell or any program. | [Terminals](Terminals) |
| Agent | A coding agent CLI. An agent pane is a terminal pane running an agent. | [Agents](Agents) |
| Sub-agent | A helper an agent started, shown beside it. | [Sub-Agents](Sub-Agents) |
| File | Keeping a text file in view, or showing it to an agent. | [File and Note Panes](File-and-Note-Panes) |
| Note | Plain text you type: a plan, a checklist, a message for agents. | [File and Note Panes](File-and-Note-Panes) |
| Image | Screenshots and designs, with region quotes. | [Images and PDFs](Images-and-PDFs) |
| PDF | Specs and papers you can search, highlight and quote. | [Images and PDFs](Images-and-PDFs) |
| Browser | A web page, such as your dev server. macOS only. | [Browser Pane](Browser-Pane) |
| Simulator | A live iOS Simulator. macOS with Xcode only. | [Simulator Devices](Simulator-Devices) |
| Mod pane | A kind added by an installed mod. | [Layouts and Mods](Layouts-and-Mods) |

## Open a pane

- Click a pane kind on the [toolbar](Toolbar-and-Helper-Bar) at the bottom of the canvas.
- Press `Cmd+O` (`Ctrl+O` on Linux and Windows) in canvas mode to pick a file. Canopy opens text files as file panes, PNG, JPEG, GIF and WebP files as image panes, and PDFs as PDF panes.
- Drag a file from your file manager onto the canvas to open it where you drop it.
- Ask an agent. Agents open panes with [`canopy pane new`](Agent-Pane-Commands), usually wired to themselves so you both see the same thing.
- Browsers and simulators open docked in the [files panel](Files-Panel), not on the canvas. A docked pane is a tab there. **Move to canvas** on its helper bar puts it on the canvas, and **Open in panel** docks it again.

A pane you open on the canvas brings the camera to 100% with the pane in view. A pane an agent opens leaves your view alone, and a toast tells you when it lands out of view (see [Canvas](Canvas#where-the-camera-goes)).

## Use a terminal pane header

The header on an expanded terminal or agent pane is a single line with no border: its name, folder and Git branch, then the controls. For example `zsh  ~/projects/canopy · feat/x`. An agent's spinner means it is working, **Needs you** means it is blocked, and a dot marks a finished turn you have not seen.

Hover over the pane or select it to reveal **Split right**, **Split down**, **Zoom** and **Close**. Hover a button to see its shortcut. Click the header to select the pane, double-click the name to rename it, or double-click elsewhere in the header to enter the terminal. Drag the dotted grip to move the pane on the free canvas or drop it onto another pane in [tile view](Canvas#tile-view) to swap them or to split beside it (a blue preview shows which). **Zoom** fills the split area in tile view and toggles the expanded terminal on the free canvas.

In [config.toml](Settings-and-Themes#edit-configtoml), `pane.header.position` sets the header to `"top"` (default), `"bottom"` or `"hidden"`. `pane.header.height` sets its height at 100% zoom, from 20 to 48 px (36 by default). Use `pane.header.buttons` to show the controls on hover or selection (`"hover"`), `"always"` or `"never"`. `pane.header.button_list` sets their order and which to show. `pane.header.show_grip` and `pane.header.show_status` are on by default.

For example, this makes the program and the terminal's title visible together:

```toml
[pane.title]
format = "{name}: {title}"
detail = "{cwd} · {branch}"
```

The default name is `"{name}"`, which uses the given pane name when set and the program name otherwise. Both templates accept `{name}`, `{program}` (program display name), `{title}` (the program's terminal title), `{cwd}`, `{branch}`, `{agent}` (agent name), and `{status}`. The folder shortens home to `~`, and the default detail drops the divider when there is no branch.

## The helper bar

Hover or select a pane to see its [helper bar](Toolbar-and-Helper-Bar). It holds actions such as **Connect**, which draws a wire, and **Annotate** on a simulator.

## Color a pane

Give a pane its own color to pick it out from the rest of its space. Right-click a terminal and choose **Color**. For other panes, use the color swatch. On a sticky note, the swatch is in the helper bar.

- Choose a named color or **Custom hex color** and enter a value such as `#3a78e8`. Saved colors appear in other pane color menus and stay available after you quit Canopy.
- Choose **Suggest a color** to cycle through colors unused in this space. Canopy generates a new color if all saved colors are in use.
- Choose **Space color** to restore inheritance.

The tint appears in the pane's frame and stays there when you select or enter the pane. Focus shows as thickness instead of color:

- A pane at rest has a 1px frame.
- A selected pane has a 2px ring.
- The pane you entered, the one taking your typing, has a 3px ring.

Panes have no color until you give one, so a new space's panes use the theme's border at rest and the gray ring (`canvas.focus_border_color`, default `"tint-gray"`) when selected or entered. To have Canopy hand each new space a random color that its panes inherit, set `canvas.random_pane_colors = true` in [config.toml](Config-Reference). Sync input turns the frame accent, at least 2px. The extra thickness is drawn outside the pane, so selecting or entering never moves or rewraps what is inside. Choose **gray** for an explicit gray tint, even in a space with another color.

## Close panes

Select one or more panes in canvas mode and press `Backspace` or `Delete`, or click **Close** in the pane header or helper bar. A docked pane closes with its tab's X.

What happens next depends on the kind:

- **Terminals and agents** ask first, because closing one stops the program in it. The dialog lists every terminal about to close. Click **Terminate and close all** to go ahead, or **Cancel** (or `Esc`) to keep them.
- **Files, images, PDFs, browsers and simulators** close at once. They are views, so nothing is lost: the file stays on disk.
- **Notes** ask first when they contain text, because closing a note deletes its text.
- **Sub-agents** close only when they are done. See [Sub-Agents](Sub-Agents).

If you select a mix and cancel the terminal dialog, the other selected panes still close.

Closing the last terminal in a space leaves the space open, with its files, browsers and other panes. Only **Delete space** removes a space (see [Spaces](Spaces)).

To stop being asked about plain terminals, set `terminal.confirm_close` to `false` in [settings](Settings-and-Themes), or tick **Don't ask again** when you close one from its own menu. Agents always ask.

### Which panes an action uses

Terminal actions, such as closing or expanding, use the selected terminal, agent and sub-agent panes in the current space. With nothing selected there, they use the terminal that has the keyboard, if any.

## Stacking

Panes can overlap when `canvas.push` is `"off"`. Click a pane to bring it to the front. Where panes overlap, the frontmost pane takes the clicks. Right-click a terminal for **Bring to front** or **Send to back**. Canopy saves the stacking order.

## What Canopy saves

Your canvas lives in `canvas.json` in the [app home](Files-and-Folders). For each pane it keeps the kind, position, size, stacking order, space and any color override, plus what that kind needs: a file's path, a note's text, a PDF's highlights. The terminals themselves are kept by herdr-core, which is why they survive a restart. If Canopy cannot write `canvas.json` (a full disk, a read-only folder), it shows one error toast and tries again after 2 seconds, 10 seconds, then every 60 seconds until it works. A change to the canvas tries at once, and quitting tries once more.

## Pane IDs

Commands and wires name panes by ID. You see these in `canopy wire`, `canopy pane` output and `canopy ls`:

- Terminals and agents use their herdr-core address, such as `t3` (or `mac/t7` on a machine called `mac`).
- Sub-agents use `sub:<parent>:<id>`.
- Every other pane uses `p<N>`, such as `p1`. Canopy never reuses a number, so an old ID cannot point at a new pane.

A pane's header scales with the canvas zoom along with everything in it (see [Canvas](Canvas#how-panes-behave-when-you-zoom)). Resize a pane by dragging an edge or corner. The pointer shows the resize direction when it is over a resize area.

## See also

- [Canvas](Canvas): selecting, moving and arranging panes.
- [Agent Pane Commands](Agent-Pane-Commands): how agents open, read and close panes.
