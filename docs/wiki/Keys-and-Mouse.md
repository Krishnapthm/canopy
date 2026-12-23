# Keys and Mouse

Every default shortcut and mouse gesture, for reference. In the app, press `?` in canvas mode for the full key list, or hold `Cmd` (`Ctrl`) to see each button's key. Change any shortcut in **Settings** > **Shortcuts**.

Keys are shown for macOS first. Many canvas-mode keys are single letters, and work only when the canvas has the keyboard (see [Concepts](Concepts#typing-into-a-pane-and-canvas-mode)).


Create a sticky note with `Option+Cmd+N` on macOS or `Ctrl+Alt+N` on Linux and Windows.
## Mouse

- Click a pane to select it. Drag it to move the selection. `Shift`+click adds or removes a pane.
- Drag empty canvas to select panes with a box. Hold `Shift` to add to the selection.
- Double-click empty canvas to fit every pane on screen. Double-click again to go back to the previous view.
- Double-click a terminal, PDF or file pane to enter it. Until you do, dragging anywhere on it moves the pane. Click empty canvas or another pane to leave it.
- Pan with `Space`+drag, middle-button drag or wheel or two-finger scroll. Scroll pans over empty canvas and panes you have not entered. Inside an entered pane, plain scroll moves its content: a terminal's output, a PDF's pages or a file's text. At the end of its content, scroll stops there and does not pan the canvas.
- Pinch or use `Cmd`+scroll (`Ctrl`+scroll on Linux and Windows) to zoom the canvas around the pointer.
- Drag a pane edge or corner to resize. Moving a pane until it touches a canvas edge pans the canvas that way. While resizing, hold the pointer near a canvas edge to pan. See [Canvas](Canvas#select-and-move-panes).

In [tile view](Canvas#tile-view), click a terminal to focus it. Drag across text to [select and copy it](Terminals#select-and-copy-text), or drag a divider to resize the splits on either side.

## Show keys

Hold `Cmd` (`Ctrl` on Linux and Windows) alone for 0.4 seconds to show shortcut hints, including with a terminal entered. Release it or press a key to hide the hints.

On Linux, **F10** opens the [Main Menu](Linux-Desktop).

## Canvas mode keys

These keys apply when the canvas has the keyboard and no input has focus. See [Canvas](Canvas), [Terminals](Terminals) and [Images and PDFs](Images-and-PDFs) for the actions.

| Key | Action |
|---|---|
| `Enter` | Enter the selected terminal or space. Open a selected file or sub-agent transcript. |
| `Esc` | End sync input, else cancel a connection, else clear the selection, else go Home. |
| `Shift+1` / `Shift+2` / `Shift+0` | Fit everything / focus fit / 100% zoom. |
| `f` | Fit the selection, else everything. Press again to restore the previous view. |
| `Cmd+A` (`Ctrl+Shift+A` on Linux and Windows) | Select all terminal panes in the current space. |
| Arrow keys | Move the selected pane by one gap. |
| `h`, `j`, `k`, `l` | Select the nearest pane left, down, up or right. |
| `Tab` / `Shift+Tab` | Select the nearest pane right / left. |
| `x` | Collapse the selected terminal. |
| `c` | Start a wire. Select the other pane, then press `Enter`. |
| `Shift+A` / `a` | Repeat the last arrangement / choose an arrangement. |
| `=` | Equalize pane sizes. |
| `Cmd+Enter` (`Ctrl+Enter` on Linux and Windows) | Toggle sync input. |
| `n` / `Shift+N` | Open a terminal / the installed agent list, above the canvas toolbar. |
| `v` / `t` | Select tool / new note pane. |
| `Cmd+O` (`Ctrl+O` on Linux and Windows) | Open a file on the canvas. |
| `Cmd+W` (macOS) | Close one focused item: the active tab of the Files panel if you last clicked in it, else the one selected pane (a browser pane closes its active tab, and its last tab closes the pane). With several panes selected, or none, nothing closes. |
| `Backspace` / `Delete` | Close the selection. |
| `?` | Show the full key list. |
| `q` | Quote the selected image. |
| `/` / `m` | Find PDF text / toggle PDF highlighting. |
| `[` / `]` / `Shift+M` | Previous PDF page / next page / clear highlights. |

## Keys anywhere

These shortcuts apply while the canvas layout is shown, including with a terminal entered. Canvas mode keys take priority.

| Action | macOS | Linux and Windows |
|---|---|---|
| Leave an entered pane | `Cmd+Esc` or `Cmd+J` | `Ctrl+Esc` or `Ctrl+Shift+J` |
| Space 1 through 9 / Home | `Cmd+1` through `Cmd+9` / `Cmd+Shift+H` | `Ctrl+1` through `Ctrl+9` / `Ctrl+Shift+H` |
| Recent space / oldest space | `Ctrl+Tab` / `Ctrl+Shift+Tab` | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| [Find in the open file or plan](Files-Panel#find-in-a-file) | `Cmd+F` | `Ctrl+F` |
| **Go to** | `Cmd+K` or `Cmd+P` | `Ctrl+Shift+K` |
| Show or hide the [orchestrator](Orchestrator#the-chat) | `Cmd+Shift+O` | `Ctrl+Alt+O` |
| New space | `Cmd+N` | `Ctrl+Shift+N` |
| New terminal / terminal like the selection | `Cmd+T` / `Cmd+Shift+T` | `Ctrl+Shift+T` / `Ctrl+Alt+T` |
| Focus fit / tile view | `Cmd+Shift+F` / `Cmd+Shift+G` | `Ctrl+Shift+F` (canvas focus) / `Ctrl+Shift+G` |
| Split right / down | `Cmd+D` / `Cmd+Shift+D` | `Ctrl+Shift+O` / `Ctrl+Shift+E` |
| Close the selected pane | `Cmd+Shift+W` | `Ctrl+Shift+X` |
| Zoom a split / show every split again | `Cmd+Shift+Enter` | `Ctrl+Shift+Z` |
| Focus the next pane in a direction | `Cmd+Option` + arrows | `Alt` + arrows or `Alt+H/J/K/L` |
| Swap with the next pane in a direction | `Cmd+Option+Shift` + arrows | `Alt+Shift+H/J/K/L` |
| Grow the selected split toward a divider | `Cmd+Ctrl` + arrows | `Ctrl+Alt+Shift` + arrows |
| Equalize the splits | `Cmd+Option+=` | `Ctrl+Alt+=` |
| Expand or collapse | `Cmd+Enter` | `Ctrl+Shift+Enter` |
| Open Web Inspector for the selected browser pane (macOS only) | `Cmd+Option+I` or `Ctrl+Shift+I` | `Ctrl+Shift+I` |
| Arrange / undo layout | `Cmd+Shift+A` / `Cmd+Z` | `Ctrl+Alt+Shift+A` / `Ctrl+Shift+U` |
| Zoom in / out / 100% | `Cmd+=` / `Cmd+-` / `Cmd+0` | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Agents / all / terminals view | `Cmd+Shift+1` / `Cmd+Shift+2` / `Cmd+Shift+3` | `Ctrl+Shift+1` / `Ctrl+Shift+2` / `Ctrl+Shift+3` |

- Zoom keys change an entered terminal's text size. On macOS, `Ctrl+=`, `Ctrl+-` and `Ctrl+0` also work.
- An entered terminal keeps `Esc`. On Linux and Windows, `Ctrl+Shift+F` searches the entered terminal.

## Change shortcuts

1. Open **Settings** > **Shortcuts**. Search by action, description or key.
2. Click a current key or **Unbound**.
3. Press one combination to replace the row's keys. Press `Esc` to cancel or `Backspace` to clear them.

- Changes save immediately. Conflicts within the same section raise a warning and prevent the save.
- **Reset to default** restores the row's shipped keys, or clears a row without defaults.
- **Reset all shortcuts** asks for confirmation. It restores shipped keys and clears other built-in bindings, keeping custom mod actions and unrelated entries. Clear conflicting custom keys before resetting.

## Change shortcuts

Open **Settings** > **Shortcuts** to record a shortcut or reset overrides. To edit by hand, open `config.toml` in your [app home](Files-and-Folders) and add rows under `[keys.<section>]`. An empty action (`""`) unbinds a key.

```toml
[keys.global]
"ctrl-shift-t" = "tab.new"
"alt-1" = ""
```

- Sections include `global` (window), `terminal`, `layout:<name>` (shown layout), `mod:<name>` (focused mod) and `canvas-mode`. Quote section names containing a colon, for example `[keys."layout:main"]`.
- Actions accept command strings, typed commands such as `{ command = "canvas.new", args = { like = true } }`, `send:<text>` or `terminal` to pass the key to the terminal. The recorder preserves action arguments.
- Canvas mode bindings accept modifiers and one keystroke. Unbound keys without `Ctrl`, `Alt` or `Cmd` are swallowed.
- Press `Ctrl+Alt+Shift+Esc` to recover the default layout. Canopy saves the previous layout as a `*.reset-<time>` backup. This key cannot be reassigned.
