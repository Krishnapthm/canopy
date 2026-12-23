# Canvas

The canvas is the open surface that holds a space's panes. Unlike a terminal multiplexer, there is no fixed grid: you place panes wherever they make sense, zoom out to see everything, and zoom in on what you are doing. When you want structure, Canopy can arrange or tile your panes for you.

![A canvas with agents and terminals, two of them wired](images/canvas-1.png)

This page covers moving around, selecting and arranging panes, and the views that help you focus. If "canvas mode" is new to you, read [Concepts](Concepts#typing-into-a-pane-and-canvas-mode) first.

An empty space (or Home with no spaces) shows shortcut hints for new terminal, new agent, go to pane, command palette and fit; a hint shows only when its action has a key. A canvas too narrow for a whole hint row shows none, and in a narrow window the top strip keeps **Home** and the space tabs and leaves out the buttons that do not fit. Home also lists up to five recently closed spaces under the hints; click one to open it again (see [Spaces](Spaces#rename-recolor-or-delete-a-space)).

## Move around

- **Pan:** scroll over the canvas (two fingers on a trackpad), drag with the middle mouse button, or hold `Space` and drag. You can also turn on the **Hand** tool on the toolbar and drag with the left button.
- **Zoom:** hold `Cmd` (`Ctrl` on Linux and Windows) and scroll, or pinch. Zoom follows the pointer.
- **Zoom limits:** zooming in stops while the biggest pane still fits the canvas the toolbar leaves open, with a margin, and zooming out stops once everything fits (or at 100% if everything already fits). Zoom stops right at the limit, with no bounce. Panning has no limit.
- **Fit:** press `Shift+1` in canvas mode to fit everything in the space on screen, clear of the toolbar, and `Shift+0` to return to 100% zoom (or the nearest zoom inside the limits). Double-click empty canvas to fit everything too, which is the quickest way to find a pane you lost. Double-click again to go back to the view you had before; if you panned or zoomed in between, it fits again instead.

Zooming the canvas scales each pane like a picture (see [How panes behave when you zoom](#how-panes-behave-when-you-zoom)).

Pan and zoom work over empty canvas and over any pane you have not entered. An entered terminal keeps plain scroll for its output. Pinch and `Cmd`+scroll (`Ctrl`+scroll on Linux and Windows) still zoom the canvas over a terminal.

On macOS, pinch magnifies an entered, docked or popped-out browser page. Closing
the last tab removes its pane. See [Browser Pane](Browser-Pane#use-the-page).

Each space, and Home, remembers its own pan and zoom.

By default, when a pane takes input, the canvas eases to 100%. Double-click a terminal, PDF or file pane, click a browser page, or select a pane and press `Enter` to enter it. Leaving restores the view from before entry. If you pan or zoom while inside, Canopy keeps your new view when you leave. Turn off **Zoom on pane entry** in Settings to keep the camera where it is.

## Select and move panes

In canvas mode, a click on a pane selects it. Selection is how you tell Canopy which panes an action applies to.

- `Shift`-click adds a pane to the selection or removes it.
- Drag a pane to move it. A terminal, file or PDF pane moves from anywhere on it until you double-click to enter it; after that, presses go to its text or pages.
- Drag on empty canvas to draw a selection box. It selects any pane the box overlaps, even if it only covers one edge. Hold `Shift` to add to the selection. Click empty canvas to clear it.
- Drag a selected pane to move the whole selection.
- Drag a pane until it touches the edge of the canvas and the canvas pans that way to make room. Push further to pan faster, and move back to stop.
- Arrow keys nudge the selected pane by one gap. `h`, `j`, `k` and `l` (or `Tab` and `Shift+Tab`) move the selection to the nearest pane in that direction.

Drag any edge or corner to resize an expanded terminal or a pane such as a PDF, browser or simulator. Terminal text reflows as you drag. While you resize, hold the pointer near the edge of the canvas to pan and reach more room. The canvas pans faster as you approach the edge, and stops when you move back toward the middle or release.

When you drag a pane into others, the neighbors step aside and slide back once you have passed, so panes never end up stacked by accident. The `canvas.push` setting changes this (see [Settings](#settings-that-change-the-canvas)).
A drag follows the pointer even across other panes. The canvas uses the latest pointer position for each frame and applies any remaining movement when you release. Dragging a selected group moves it together while neighbors slide aside.

A few more things you can do with selected panes:

- Press `=` to give the selected terminals the standard size from the `terminal.size` setting. With none selected, it resizes the focused terminal.
- Right-click a terminal pane for **Bring to front** or **Send to back** when panes overlap.

[Terminals](Terminals) covers expanding, collapsing and resizing terminals. [Panes](Panes) covers closing them.

## Arrange panes

When a canvas gets messy, let Canopy lay it out. Right-click empty canvas (or a space card on Home), hover **Arrange as** and pick a layout:

| Layout | Result |
|---|---|
| **Tidy** | A grid in reading order, with wired panes kept together. |
| **Row** | One row, left to right. |
| **Column** | One column, top to bottom. |
| **By wires** | Each parent to the left of its helpers and sub-agents, like a tree. |

After the first time, **Arrange** repeats your last choice, and `Shift+A` in canvas mode does the same. Press `a` to pick a layout from a menu.

Arrange works on the selected panes if you have selected some, otherwise on the whole space. A space card's menu always arranges that whole space. Pane sizes are kept.

Changed your mind? Click **Undo layout** in the canvas or space menu, or press `Cmd+Z` (`Ctrl+Shift+U` on Linux and Windows). Undo reverses the last move, arrange or file pane resize. It keeps one step, until the window closes. Closed panes and terminal sizes stay as they are.

## Tile view

![Tile view with four panes in a grid](images/canvas-2.png)

Tile view gives each agent or terminal its own split, so you can watch a coding agent and a build log side by side at 100% zoom.

Press `Cmd+Shift+G` (`Ctrl+Shift+G` on Linux and Windows) or click the grid button in the top strip. Select two or more panes first to limit tile view to that selection. Otherwise, all expanded terminals and agents in the space join, and new terminals split the selected pane to the right. Collapsed panes line up below the splits. Files, notes, browsers, images, PDFs and simulators keep their canvas positions.

Click a terminal to focus it. Press `Cmd+D` (`Ctrl+Shift+O`) to add a terminal to its right, or `Cmd+Shift+D` (`Ctrl+Shift+E`) to add one below. The new terminal starts in the source pane's working directory by default.

Drag the dotted grip in a [terminal header](Panes#use-a-terminal-pane-header) over another tiled pane and a blue shape shows where the pane will land. Drop on the middle of a pane to swap their positions, or on the left, right, top or bottom edge to put the dragged pane beside it, taking `tile.split_ratio` of that pane. The shape is the real result, and it slides smoothly from one target to the next. Drag a divider to resize the two sides that share it. For example, with a log on the left and three terminals stacked on the right, dragging a divider on the right resizes just the two terminals it touches. Drag the vertical divider to resize the log and the entire column. To grow the focused pane with the keyboard, press `Cmd+Ctrl` with an arrow key (`Ctrl+Alt+Shift` with an arrow key on Linux and Windows). Press `Cmd+Option+=` (`Ctrl+Alt+=`) to equalize the splits.

Press `Cmd+Shift+Enter` (`Ctrl+Shift+Z`) to give one pane the whole split area. Press it again to bring the other panes back. See [Keys and Mouse](Keys-and-Mouse#keys-anywhere) for focus, swap and close shortcuts. The canvas stays fixed while tiled, and a wheel or two-finger scroll over a terminal scrolls its history.

Every tiled terminal reads at the same text size, even if you zoomed some of them in or out on the canvas. Tile view starts at the size the canvas was showing, between half and full size, so the text does not jump when you enter it. Press `Cmd+=` or `Cmd+-` (`Ctrl+=` or `Ctrl+-` on Linux and Windows) to make the text of all tiles bigger or smaller together, and `Cmd+0` (`Ctrl+0`) to go back to the starting size. When you leave tile view, each pane gets back the text size it had on the canvas.

Press the tile shortcut again, click the lit grid button, or leave the space to restore the previous view and pane positions. Newly created panes keep their split positions on the canvas. The Files panel reopens to its previous tab by default if tile view hid it.

## Focus fit

Focus fit zooms to what you are working on and back again. Press `f` in canvas mode, or `Cmd+Shift+F` anywhere on macOS. On Linux and Windows, `Ctrl+Shift+F` does the same unless a terminal is entered, where it searches the terminal instead.

- With panes selected, it fits them on screen.
- With nothing selected, it fits the whole space (or all of Home).
- Press it again to return to the view you had before. If you panned or zoomed in between, it fits again instead.

The Files panel is left out of the fitted area, so fitted panes are never hidden behind it.

## Sync input

Sync input sends your typing to several terminals at once. Use it when you need the same command in many places, such as pulling and rebuilding in three checkouts.

> **Warning:** Sync input sends keys to agents too. Whatever you type into one synced agent, including `Enter`, goes to every synced agent.

1. Select two or more running terminal panes.
2. Press `Cmd+Enter` (`Ctrl+Enter` on Linux and Windows) in canvas mode.
3. Type or paste in any one of them. Every synced terminal receives the same input.
4. Press the shortcut again to stop.

Synced panes show an accent border and a **SYNC** badge. Clicking into one to type keeps the group together. A pane you deselect leaves the group, and sync stops when fewer than two remain or when you press `Esc` in canvas mode.

## How panes behave when you zoom

Zoom out to see every agent at once, zoom in to read one. Either way, a pane looks the same as it did at 100%, only smaller or larger, so you never lose your place in it.

- **Each pane keeps its layout.** Its header and content grow and shrink together. For example, the same words stay on each line of a Markdown file, and a PDF stays on the same part of the page. Resize the pane to change its layout.
- **PDF pages sharpen after you stop.** Canopy scales the current page images during the gesture and refreshes their resolution once the camera settles.
- **Controls drawn over panes stay readable.** The helper bar, resize handles, selection outline, wires and the selection box keep their screen size. Below about 48 pixels on screen a pane hides its resize handles; zoom in to use them.
- **Mod panes.** The pane's box and header scale; what the mod draws inside keeps its screen size.
- **Pinned panes** keep their screen size while you pan and zoom.

A PDF's own zoom (its percentage) and a terminal's text zoom are separate from the canvas zoom and stay as you set them.

### Where the camera goes

When you open a pane yourself (a new terminal, a file from `Cmd+O`, a drop, a toolbar button, a link you click in a terminal), the camera eases to 100% with the new pane in the middle of the canvas, so you can read it right away.

Panes an agent opens never move the camera, so an agent cannot pull you away from what you are reading. When an agent's pane, or a helper it spawns, lands out of view, a toast says so; click it to go there.

When the canvas gets narrower, for example when you open or widen the [files panel](Files-Panel), its left edge stays where it was. If that covers the pane you are working in, the camera recenters on it at the same zoom.

## Settings that change the canvas

Edit these in `config.toml` (see [Config Reference](Config-Reference)).

| Setting | Default | What it does |
|---|---|---|
| `canvas.gap` | `24` | Space between panes and between space cards, in canvas pixels. |
| `canvas.push` | `"live"` | `"live"` moves neighbors while you drag, `"drop"` waits until you let go, `"off"` lets panes overlap. Space cards on Home are always kept apart. |
| `canvas.space_fill` | `0.04` | How strongly space cards on Home are tinted with their color, from 0 to 1. |
| `tile.gap` | `0` | Space between panes in tile view, in canvas pixels. |
| `tile.focus_grows` | `false` | Give the selected pane more room when entering the grid arrangement. |
| `tile.arrangement` | `"grid"` | Start with a grid, side-by-side `"columns"`, or stacked `"rows"`. |
| `tile.close_dock` | `true` | Hide the Files panel on entry. |
| `tile.restore_dock` | `true` | Reopen the Files panel tab tile view hid on entry. |
| `tile.hide_toolbar` | `true` | Hide the floating toolbar and let splits fill its space. |
| `tile.above_status` | `true` | Stop splits above the status strip. |
| `canvas.corner_radius` / `tile.corner_radius` | `8` / `0` | Pane and pill corner radius in each view, in px. |
| `tile.divider_width` / `tile.divider_color` | `1` / `"border"` | Divider width in px and color at zero gap. A positive gap serves as the divider. |
| `tile.focus_border_color` | `"tint-gray"` | Border color of the selected split pane. |
| `canvas.focus_border_color` | `"tint-gray"` | Border color of the selected or entered pane on the free canvas. |
| `canvas.random_pane_colors` | `false` | Give each new space a random unused color, which its panes inherit. Off, new spaces are gray and panes have no color until you pick one. |
| `canvas.animate_layout` | `true` | Glides panes to their new places. `false` makes them jump. |
| `tile.animate_drop` | `true` | Slides the drag preview from one target to the next. `false` makes it jump. |
| `tile.drop_color` | `"#3b82f6"` | Color of the preview shown while dragging a pane over another. |
| `tile.dim_inactive` | `1.0` | Opacity of unselected split panes, from 0.3 to 1. |
| `tile.min_pane` | `80` | Minimum size when resizing a split, in px. |
| `tile.split_ratio` | `0.5` | Share of the source pane given to the new split. |
| `tile.new_pane_cwd` | `"follow"` | Start a split terminal in the source's working directory, or set `"home"`. |
| `tile.resize_step` | `40` | Size change per resize shortcut, in px. |
| `tile.focus_follows_mouse` | `false` | Focus a tiled pane when the pointer enters it. |
| `status.background` / `status.tile_background` | `"fade"` / `"opaque"` | Status strip background in each view. |
| `canvas.zoom_on_enter` | `true` | Zooms to 100% when you enter a pane, then restores the previous view when you leave unless you panned or zoomed while inside. |

## The status strip

A 24px strip under the canvas shows the branch of the open space (when it has one) and one chip per agent: a colored dot and the agent's name, agents that need you first. Click a chip to go to that agent's space and type into it right away. With more than six agents, a final **+N** chip opens the picker. The strip runs under the canvas and the Files panel, never under the [orchestrator](Orchestrator#the-chat).

The dot beside the branch uses the [space's color](Spaces#rename-recolor-or-delete-a-space). An agent's name and dot use its [pane color](Panes#color-a-pane), including inherited colors. Without a pane color, the dot shows its current state.

## How it works

Arrange moves panes for good and remembers the layout you chose. Tile view and focus fit are temporary views: they remember the previous positions or view only until you leave them or close the window.

Every pane has a position and size in canvas pixels, the size it has at 100% zoom. Canopy uses that size to lay out the contents and scales the result to the current zoom. Resizing a pane changes its layout size.

## See also

- [Keys and Mouse](Keys-and-Mouse) for every canvas key.
- [Spaces](Spaces) for Home, the top strip and switching between spaces.
- [Panes](Panes) for pane kinds and closing panes.


## Check agent usage

Hover the gauge in the top-right strip to see each agent's five-hour limit at a glance. Click it to see how much of each plan limit your installed agent CLIs have used, laid out like the macOS menu bar dropdown: a header per agent (**Claude**, **Codex**), then a row per limit such as `5-hour limit  33% · Resets 3h` with a bar below. Reset times count down in the largest whole unit (`Resets 25m`, `Resets 3h`, `Resets 4d`); a limit that has already reset keeps its last reading and says `Reset`. **Refresh** at the bottom rereads every agent's limits while the popup stays open, and its tag says when the newest reading was taken (`Updated just now`, `Updated 2h ago`). It can only show what the agents have reported: Claude reports while it replies, Codex when it writes its logs.

Canopy reads the limits when you open the popup. Codex writes them to its local session logs. Claude Code reports them only to its status line, which Canopy sets up when it starts; see [the menu bar](Settings-and-Themes#quit-and-keep-terminals-running).
