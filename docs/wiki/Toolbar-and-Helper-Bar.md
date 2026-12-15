# Toolbar and Helper Bar

Canopy has two kinds of button bars. The **toolbar** at the bottom of the canvas creates panes and switches tools. The **pane header** holds each pane's own actions. Between them, nearly everything has a button, and every button shows its keyboard shortcut when you hover it.

## Toolbar

![The toolbar at the bottom of the canvas](images/toolbar-and-helper-bar-1.png)

The toolbar floats over the bottom center of the canvas, beside the files panel when it is open. The canvas runs underneath it to the window edge, so panes can pan behind it. Fit, the zoom limits and the empty-canvas hints use the canvas the toolbar leaves open. Drag the toolbar frame to move it to another canvas edge. Scroll along the toolbar if there is too little room for all its buttons.

From left to right, or top to bottom on a side edge:

| Button | What it does |
|---|---|
| **Select** | The normal pointer: click to select, drag to move. |
| **Hand (pan)** | Drag anywhere with the left button to pan. Click **Select** to go back. |
| **Terminal** | Opens a [terminal](Terminals) in the current space. |
| **Agent** | Opens a menu of the agent CLIs installed on your computer, just above the toolbar. `Shift+N` opens the same menu in the same place. Pick one to start it. See [Agents](Agents). |
| **Open file** | Opens a [file](File-and-Note-Panes), [image or PDF](Images-and-PDFs) as a pane. |
| Mod pane kinds, such as **Note** | Opens that kind of pane. Each installed [mod pane kind](Layouts-and-Mods#mod-panes) gets a button. |
| **Connect (select a pane first)** | Starts a wire from the selected pane. Select a pane before you click it. |

**Browser** and **Simulator** sit in the bar at the top right of the window, beside **Tile view** (lit while tile view is on) and **Files**. They open the pane docked as a tab in the [files panel](Files-Panel). Choose **Move to canvas** from the browser’s **⋯** menu or from the simulator’s helper bar to place it on the canvas. On the canvas, **Open in panel** docks it again, and **Pin to screen** pins it to the top right corner while you pan and zoom (**Unpin** undoes it). **Browser** shows on macOS only, and **Simulator** only on a Mac where Xcode's `xcrun simctl` is installed.

To wire from the toolbar: select a pane, click **Connect**, use the arrow keys to choose the other pane, and press `Enter` (or `Esc` to cancel). Dragging a pane's **+** handle does the same with the mouse. See [Wiring](Wiring).

## Pane header buttons

Every pane draws its actions as small buttons in its own header, so there is one place to look: expanded terminals, boxed panes such as files, images, PDFs, simulators and notes, and collapsed terminals (whose pill is its own header, showing the buttons on hover or selection). Hover a button for its name and shortcut. Mod panes declare their actions in their `mod.json`, and the shared header draws them. The browser keeps its [own header](Browser-Pane#the-header).

A pane too small to show them all still has them in its right-click menu. Only the annotation bar still floats over the canvas.

Where available, these actions work the same across panes:

- **Connect** starts a wire. A line follows the pointer. Click another pane to connect, or press `Esc` or click empty canvas to cancel. **Connect** stays highlighted while the pane has any wire, including the automatic one to a parent agent. In the right-click menu, **Connect** starts the keyboard [wiring](Wiring#draw-a-wire) flow.
- **Close** closes the pane, with the same rules as anywhere else ([Panes](Panes#close-panes)).

Panes for [Quick Commands](Quick-Commands) show **Back to commands** and **Stop** in place of **Connect** and **Close**.

The other buttons depend on the kind. Each kind's page lists them:

- [Terminals](Terminals): **Enter** and **Connect**. Collapsed panes also have **Expand** and **Close**. On expanded panes, split, zoom and close live in the [pane header](Panes#use-a-terminal-pane-header).
- [File and Note Panes](File-and-Note-Panes): open as a tab.
- [Images and PDFs](Images-and-PDFs): quote, find, highlight, pages.
- [Simulator Devices](Simulator-Devices): zoom, pop out, choose simulator and open Device Hub. The device actions appear in a bottom bar inside the pane, hidden while annotating.
- Mod panes show the actions their mod declares. See [Layouts and Mods](Layouts-and-Mods#mod-panes).

Browser actions are in the [browser header](Browser-Pane#the-header). Sub-agent panes have no helper bar.

## Shortcut hints

- Hover any toolbar, helper bar or terminal header button to see its name and its shortcut, when it has one. The tooltip sits centered just below the button, or just above it at the bottom of the window (the canvas toolbar), wherever your pointer entered it. Tabs and space names add the folder or file path on a second line, with your home folder written as `~`.
- Hold `Cmd` (`Ctrl` on Linux and Windows) for a moment to show every shortcut next to its button at once. See [Keys and Mouse](Keys-and-Mouse#show-keys).
