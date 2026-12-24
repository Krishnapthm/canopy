# Terminals

A terminal pane runs a shell or any program, exactly like a terminal window, but it lives on the canvas next to everything else. Agents are terminal panes too, so everything on this page also applies to them. [Agents](Agents) covers what is specific to agents.

Terminal panes come in two sizes:

- **Expanded:** a full, live terminal you can read and type into. Use this for things you are watching or working in.
- **Collapsed:** a small pill with the terminal's name. Use this for things that run in the background, like a dev server or a long build, so they stay on the canvas without taking up room. A collapsed agent still shows its spinner or bell.

## Open a terminal

- Click **Terminal** on the toolbar, press `n` in canvas mode, or press `Cmd+T` (`Ctrl+Shift+T` on Linux and Windows).
- To start another copy of what the selected pane runs, such as a second Claude Code, press `Cmd+Shift+T` (`Ctrl+Alt+T` on Linux and Windows). If that program cannot be started again, you get a plain terminal.

New terminals start expanded at the configured terminal size, in the space's folder, and
appear near the last one you opened.

## Enter a terminal and type

On the free canvas, clicking the terminal body selects the pane so you can move it. In tile view, click the text to focus the terminal. To type on the free canvas:

1. Double-click the pane, or select it and press `Enter`.
2. Type as usual. Every key goes to the program, including `Esc`, and the mouse wheel scrolls its output.
3. When you are done, press `Cmd+Esc` (`Ctrl+Esc` on Linux and Windows) or click empty canvas to give the keyboard back to the canvas.

While you are in a terminal, the wheel over *other* terminals still pans the canvas, and `Cmd`+scroll (`Ctrl`+scroll) still zooms.

## Select and copy text

On the free canvas, double-click a terminal to enter it, then drag over its text. In tile view, drag over the text directly. When you release the mouse, Canopy copies the selection to the clipboard and keeps it highlighted.

If a program handles the mouse, such as a full-screen agent, hold `Shift` when you start your drag to select text in Canopy. Set `terminal.select_modifier` to `"alt"` to use Alt (Option on macOS) or `"none"` to select without a modifier even in mouse-reporting programs.

## Expand, collapse and resize

- Select a terminal and press `Cmd+Enter` (`Ctrl+Shift+Enter` on Linux and Windows) to switch between expanded and collapsed. In canvas mode, `x` collapses the selected terminal.
- Or right-click the terminal and choose **Expand** or **Collapse**.
- Drag an expanded pane's edge or corner to resize it. When you let go, the program's columns and rows refit to the new size, once.
- Collapsing hides the grid without changing its columns or rows. Expanding restores the last open size, including any resize you made before collapsing.

Zooming the canvas never changes a terminal's columns and rows: the text scales with the pane like a picture, so a program keeps its layout at 25% and at 200%. A pinned terminal keeps its screen size.

You can keep as many terminals expanded as you like.

## Rename a terminal

A terminal is named after its program: agents show their program name (such as **Claude Code**), shells use their executable name (such as `zsh`, `pwsh` or `cmd`) in both canvas views, in pills and in Classic, and other commands show their name without flags. To give one a better name, such as `dev server`:

- Double-click the name on an expanded pane, type, and press `Enter`. `Esc` cancels.
- Or right-click and choose **Rename**, which also works on collapsed panes.

## The terminal menu

Right-click a terminal's name, header or text for its menu:

| Item | What it does |
|---|---|
| **Rename** | Changes the name. |
| **Pop out**, **Bring back** | Moves the terminal into its own window, and back onto the canvas. |
| **Expand**, **Collapse** | Switches size. Hidden while the terminal is popped out. |
| **Bring to front**, **Send to back** | Changes the stacking order when panes overlap. |
| **Clear finished** | Removes finished sub-agent panes. Shown when there are some. See [Sub-Agents](Sub-Agents). |
| **Close terminal** | Closes it, asking first. See [Panes](Panes#close-panes). |
| **Kill terminal** | Ends the terminal right away, without the usual prompt. If panes are wired to it, it asks first (see [Wiring](Wiring#close-a-wired-pane)), because helpers it started end with it. |

The helper bar has **Enter** and **Connect**. A collapsed pane also has **Expand** and **Close**. On expanded panes, use the [pane header](Panes#use-a-terminal-pane-header) to split, zoom or close it.

## Pop out a terminal

Sometimes you want one terminal in its own window, for example on a second monitor. Choose **Pop out** from the terminal menu. The pane on the canvas shows that it is popped out. Choose **Bring back**, or close the window, to return it to the canvas.

## Text size

Enter a terminal, then press `Cmd+=`, `Cmd+-` or `Cmd+0` (`Ctrl+=`, `Ctrl+-` or `Ctrl+0` on Linux and Windows) to make that terminal's text larger, smaller or default. The program refits its columns and rows. Text size resets when Canopy restarts.

## History

A terminal keeps its last 10,000 lines, or fewer when long or heavily colored lines reach 10 MB first. Scroll up in an entered terminal, or search it, to read them.

Leave as many terminals open as you like: two seconds after a terminal goes quiet, Canopy packs the history you are not looking at into a small fraction of its memory. Nothing is dropped. Scrolling, selecting and searching unpack what they touch.

## After a restart

Because [herdr-core](herdr-core) runs your terminals, they are still there when you reopen Canopy. Reattached plain shells such as `zsh`, `bash`, `fish` and `pwsh` show a clean screen and redraw their prompt instead of replaying old output. Agents and other programs are left exactly as they were.

## Settings

Edit these in [config.toml](Settings-and-Themes#edit-configtoml).

| Setting | Default | What it does |
|---|---|---|
| `terminal.size` | `[100, 30]` | Columns and rows for new expanded terminals and for `=`. Columns 20 to 500, rows 5 to 200. |
| `terminal.confirm_close` | `true` | Asks before closing a plain terminal. Agents always ask. |
| `terminal.copy_on_select` | `true` | Copies the selection when you finish dragging. |
| `terminal.cursor_color` | `"cursor"` | Caret color, a theme token or `#rrggbb[aa]`. The default follows the theme and is separate from the pane border colors. |
| `terminal.select_modifier` | `"shift"` | Overrides a program's mouse reporting on a left drag. Also accepts `"alt"` or `"none"`. |
| `terminal.trim_trailing_spaces` | `true` | Removes trailing spaces from each copied line. |

## Troubleshooting

- **Scrolling moves the canvas instead of the output.** The terminal is not entered. Double-click it first.
- **Typing does nothing.** The terminal is selected but not entered. Double-click it, or press `Enter`.
- **The text grows or shrinks while you drag a corner.** That is the old grid drawn to fit; the columns and rows refit when you let go.

## See also

- [Agents](Agents): agent states, notifications and the agents list.
- [Canvas](Canvas#sync-input): typing into several terminals at once.
- [Wiring](Wiring#talk-to-peers): reading or messaging another terminal with `hc`.
