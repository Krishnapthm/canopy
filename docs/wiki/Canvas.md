# Canvas

The canvas is the open surface that holds a space's panes. Unlike a terminal multiplexer, there is no fixed grid: you place panes wherever they make sense, zoom out to see everything, and zoom in on what you are doing. When you want structure, Canopy can arrange or tile your panes for you.

![A canvas with agents and terminals, two of them wired](images/canvas-1.png)

This page covers moving around, selecting and arranging panes, and the views that help you focus. If "canvas mode" is new to you, read [Concepts](Concepts#typing-into-a-pane-and-canvas-mode) first.

An empty space (or Home with no spaces) shows shortcut hints for new terminal, new agent, go to pane, command palette and fit; a hint shows only when its action has a key. Home also lists up to five recently closed spaces under the hints; click one to open it again (see [Spaces](Spaces#rename-recolor-or-delete-a-space)).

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

When you drag a pane into others, the neighbors step aside and slide back once you have passed, so panes never end up stacked by accident. The `canvas_push` setting changes this (see [Settings](#settings-that-change-the-canvas)).
A drag follows the pointer even across other panes. The canvas uses the latest pointer position for each frame and applies any remaining movement when you release. Dragging a selected group moves it together while neighbors slide aside.

A few more things you can do with selected panes:

- Press `=` to give the selected terminals the standard size from the `terminal_size` setting. With none selected, it resizes the focused terminal.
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

Tile view temporarily fits your panes into an even grid that fills the screen at 100% zoom, so every terminal is readable at once. It is the view for "show me all four agents while they work".

Press `Cmd+Shift+G` (`Ctrl+Shift+G` on Linux and Windows), or click **Tile view** in the canvas menu or the grid button in the top strip. The button stays lit while tile view is on, and the shortcut and the button turn the same switch.

While tiled, the canvas is locked so the grid cannot drift. You cannot pan, zoom, drag or resize a pane, and the pointer shows a not-allowed cursor when you try to grab one. Scrolling over a terminal tile scrolls that terminal's history, and scrolling anywhere else does nothing. The view also stays put when you open or focus a pane, so a pane that lands off screen stays there until you turn tile view off. Zoom and fit commands show a "Tile view is on" toast with a **Turn off** button.

Tiles fill the whole canvas. Opening or closing the Files panel does not change their size, but resizing the window tiles again to the new size.

Double-click a tiled pane to enter it without changing the view. After you turn tile view off, double-click enters and centers a pane as usual.

- With two or more panes selected, only those are tiled. Otherwise every expanded terminal and agent pane in the space is, including ones you open while tile view is on. Only terminals and agents tile, so files, notes, browsers, images, PDFs and simulators stay where they are, under the tiles.
- Collapsed terminals line up along the bottom.
- Panes get equal space. Turn on `tile_focus_grows` to let the selected pane take more room.

Press the shortcut again, click the lit button, or leave the space to put every pane, and the view, back where it was.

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

- **Everything in a pane scales together.** Its header, title, tabs, terminal text, web page, PDF page, file preview, image and device screen grow and shrink as one picture. Nothing reflows or rewraps.
- **Zoom never changes a terminal's columns and rows.** A program running at 120 × 40 keeps that layout at 25% and at 200%, so a full-screen tool such as `htop` or an agent's TUI does not redraw. Resizing the pane is what changes the grid: when you let go of an edge or corner, the terminal refits its columns and rows once.
- **Zooming is smooth, and text sharpens when you stop.** While you pinch or scroll to zoom, Canopy scales each pane as one finished drawing instead of laying its text out again at every step, the way macOS moves windows in Stage Manager. Text keeps its shape and new terminal output keeps streaming. Zoom far in one go and the text looks slightly soft for a moment, then it redraws crisp, at the latest as soon as you stop.
- **Controls drawn over panes stay readable.** The helper bar, resize handles, selection outline, wires and the selection box keep their screen size. Below about 48 pixels on screen a pane hides its resize handles; zoom in to use them.
- **Mod panes.** The pane's box and header scale; what the mod draws inside keeps its screen size.
- **Pinned panes** keep their screen size while you pan and zoom.

A PDF's own zoom (its percentage) and a terminal's text zoom are separate from the canvas zoom and stay as you set them.

### Where the camera goes

When you open a pane yourself (a new terminal, a file from `Cmd+O`, a drop, a toolbar button, a link you click in a terminal), the camera eases to 100% with the new pane in the middle of the canvas, so you can read it right away.

Panes an agent opens never move the camera, so an agent cannot pull you away from what you are reading. When an agent's pane, or a helper it spawns, lands out of view, a toast says so; click it to go there.

When the canvas gets narrower, for example when you open or widen the [files panel](Files-Panel), its left edge stays where it was. If that covers the pane you are working in, the camera recenters on it at the same zoom.

## Settings that change the canvas

Edit these in `settings.json` (see [Settings and Themes](Settings-and-Themes)).

| Setting | Default | What it does |
|---|---|---|
| `canvas_gap` | `24` | Space between panes and between space cards, in canvas pixels. |
| `canvas_push` | `"live"` | `"live"` moves neighbors while you drag, `"drop"` waits until you let go, `"off"` lets panes overlap. Space cards on Home are always kept apart. |
| `space_fill` | `0.04` | How strongly space cards on Home are tinted with their color, from 0 to 1. |
| `tile_gap` | `0` | Space between panes in tile view, in canvas pixels. |
| `tile_focus_grows` | `false` | Lets the selected pane take more room in tile view. |
| `zoom_on_enter` | `true` | Zooms to 100% when you enter a pane, then restores the previous view when you leave unless you panned or zoomed while inside. |

## The status strip

A 24px strip under the canvas shows the branch of the open space (when it has one) and one chip per agent: a colored dot and the agent's name, agents that need you first. Click a chip to go to that agent's space and type into it right away. With more than six agents, a final **+N** chip opens the picker. The palette key sits at the right.

The dot beside the branch uses the [space's color](Spaces#rename-recolor-or-delete-a-space). An agent's name and dot use its [pane color](Panes#color-a-pane), including inherited colors. Without a pane color, the dot shows its current state.

## How it works

Arrange moves panes for good and remembers the layout you chose. Tile view and focus fit are temporary views: they remember the previous positions or view only until you leave them or close the window.

Every pane has a position and size in canvas pixels, the size it has at 100% zoom. Canopy draws each pane at that size times the zoom, which is why a pane and everything in it scale together, and why zooming never changes a terminal's grid while resizing does.

## See also

- [Keys and Mouse](Keys-and-Mouse) for every canvas key.
- [Spaces](Spaces) for Home, the top strip and switching between spaces.
- [Panes](Panes) for pane kinds and closing panes.


## Check agent usage

Hover the gauge in the top-right strip to see each agent's five-hour limit at a glance. Click it to see how much of each plan limit your installed agent CLIs have used, laid out like the macOS menu bar dropdown: a header per agent (**Claude**, **Codex**), then a row per limit such as `5-hour limit  33% · Resets 3h` with a bar below. Reset times count down in the largest whole unit (`Resets 25m`, `Resets 3h`, `Resets 4d`); a limit that has already reset keeps its last reading and says `Reset`. **Refresh** at the bottom rereads every agent's limits while the popup stays open, and its tag says when the newest reading was taken (`Updated just now`, `Updated 2h ago`). It can only show what the agents have reported: Claude reports while it replies, Codex when it writes its logs.

Canopy reads the limits when you open the popup. Codex writes them to its local session logs. Claude Code reports them only to its status line, which Canopy sets up when it starts; see [the menu bar](Settings-and-Themes#quit-and-keep-terminals-running).
