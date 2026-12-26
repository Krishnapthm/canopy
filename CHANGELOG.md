# Canopy changelog

Canopy is based on [herdr-app](https://github.com/herdrdev/herdr-app); its history up to the fork is in that repository.

<!-- Written at release prep only. docs/site/lib/changelog.ts defines the format and AGENTS.md the writing rules. -->

## [0.1.11] - 2026-12-17

### new

- a toast at launch when a newer version of Canopy is out, which you can turn off with `updates.check = false`
- `canopy update` and Help > Check for Updates find new versions
- `Ctrl+G` opens any agent's Markdown plan in the Files panel, not only Claude Code's
- rename docked PDFs and images by clicking their name
- hover a space or file tab to see its full path
- open config.toml from Settings, in Canopy, your default app or Finder
- a toast when an agent starts without its Canopy hooks
- new `[agents]` settings to turn the agent integration off, for one agent or all

### changed

- agents find Canopy from any shell, including scripts, tmux and their own child sessions
- commands you type run as typed, and launch flags apply only to agents Canopy starts
- the installer says whether it is installing, updating or already up to date

### fixed

- `claude rc` starts again
- the docked PDF toolbar no longer folds away at the default panel width

## [0.1.10] - 2026-12-13

### new

- quick commands for each space, kept in the project folder
- a failed quick command shows a red dot and a toast that takes you to it
- view another branch's files in the Files panel without switching to it
- file search ranks exact names first and finds folders too
- rename a file from its header, or open one by pasting its path or a file copied in Finder
- choose what Claude Code does after you approve a plan
- each agent shows its own logo in menus and pane headers
- global quick commands can start when Canopy opens

### changed

- docked panes have one header with the title, color and actions in a single row
- new spaces and panes start gray until you pick a color, and `canvas.random_pane_colors` brings random colors back
- PDFs and images open beside the file tree
- tile view uses one text zoom for every tile
- simulator annotations are marks only, sent with the screenshot
- the Files panel has a thinner edge, and a file icon after the last tab returns to the tree

### fixed

- quick commands and kept sub-agents open in their own space, not in Home
- tooltips and the agent menu appear next to their buttons
- the annotation bar stays inside its pane

### performance

- uses about 20% less memory

## [0.1.9] - 2026-12-10

### new

- split panes in tile view with `Cmd+D` and `Cmd+Shift+D`, then swap, resize or zoom them
- drag a pane's grip onto another tile to swap them or place it beside
- every expanded pane has a top bar with its name, folder, branch and actions
- quick commands you start and stop from the top bar or the macOS menu bar
- one config.toml for settings and shortcuts, and your old ones move into it once
- vivid light and dark themes
- `canopy status` shows how much memory Canopy uses

### changed

- pane actions moved from the floating helper bar into each pane's header
- Quit ends the app while terminals keep running, and `app.run_in_background` keeps it in the Dock
- the menu bar icon shows whenever Canopy is open on macOS
- tile view locks the canvas, and entering a tile keeps the view still
- zoom scales every pane as a picture, so its layout never shifts
- resizing follows the pointer, and terminal text reflows as you drag

### fixed

- file panes hover, dock and reload properly, including the PDF selection bar
- switching files asks before dropping an unsaved draft
- browser, simulator and annotation glitches, and wired panes are reused instead of duplicated
- a new terminal no longer leaves a stray `%` after its first resize
- Markdown no longer follows `file://` links to another computer

### performance

- does about 90% less background work while idle
- typing and busy agents redraw only what changed
- PDFs and images you cannot see free their memory

## [0.1.8] - 2026-12-06

### new

- plans from Claude Code and Codex open beside their terminal to comment on, approve or send back
- agent panes come back paused after a restart, with a Resume button
- edit a plan's Markdown in the source editor
- Claude Code and Codex usage in the menu bar and a Usage popup
- Markdown preview shows local images, code copy buttons and a heading outline
- double-click empty canvas to fit every pane, and again to go back
- closing a pane with wired panes asks first
- the Changes view opens as a pane in the Files panel
- track Claude Code limits from every session, if you turn it on
- working and blocked agents blink their status dot
- copy a file's path from the Files panel menu

### changed

- the canvas is the only layout, and the Classic and Terminals layouts are gone
- usage comes only from files your agents already write, with no login
- file and PDF panes move when dragged, until you double-click into them
- the herdr-dark and herdr-light themes are now graphite and paper
- a lighter canvas, a one-page welcome and a faded status bar
- worktree actions are on each space's menu
- new worktrees are kept in `~/.canopy/worktrees`
- mods import from `"canopy"`, and the old `"herdr"` name still works
- Canopy no longer offers to add its instructions to your project files
- scrollbars are rounded

### fixed

- zooming no longer jitters, and the pointer no longer flickers while you type
- each space keeps its own side panel
- drag to select works across panes
- scrolling a file pane no longer pans the canvas, and two views of a file scroll separately
- the branch list shows in the Files panel
- colored panes keep their color when selected
- terminal corners are round
- menu rows highlight fully, with rounded hovers
- comment buttons scale with their pane

## [0.1.6] - 2026-11-29

### new

- comment on files, plans, web pages, simulators, PDFs and images, and send the comments to an agent
- plans open as rendered Markdown in the Files panel
- panes an agent opens are wired to it, unless it passes `--no-wire`
- switch local git branches below the Files panel
- remaining Claude Code and Codex quota in the macOS menu bar

### changed

- new terminals and helpers open expanded, and keep their size when collapsed
- entering a pane zooms to 100% and leaving brings your view back
- agents show web pages in a Canopy browser pane first
- the status strip shows only the current space
- Machines and mobile remote access are paused, and what you saved stays

### fixed

- context menus are no longer cut off, and close when you resize, zoom or click away

## [0.1.5] - 2026-11-27

### new

- Source and Preview views for Markdown, JSONL, SVG and HTML files
- a right-click menu in the file tree, and search inside files with `?`
- git change marks and auto save in the editor, and a + in the gutter to quote lines to an agent
- quitting keeps terminals and agents running, with a Dock tile on macOS
- agents can list simulators and open a page or app link on one
- a step-by-step guide to writing mods in the Canopy skill

### changed

- files open in the shape of their content, and text opens as a reading column
- pinch zooms the web page you are in, and the canvas everywhere else
- scrolling moves the content of a pane you have entered
- closing the last browser tab closes the pane
- annotations stay until their pane closes
- the annotation Send button takes the target agent's color
- browser and simulator panes an agent opens land on the canvas
- the Canopy 98 layout is gone

### fixed

- web pages no longer rewrap while you zoom
- the simulator no longer wobbles, and stays phone shaped in tile view
- PDFs stay sharp while the canvas moves, and Reset zoom returns to fit width
- Markdown tabs no longer open blank, and the docked file view scrolls
- the Files button shows the file tree

## [0.1.4] - 2026-11-26

### new

- macOS notifications when an agent needs you while Canopy is in the background
- browser and simulator panes open as tabs in the Files panel
- colors for panes and wires
- Canopy can keep running in the background from the macOS menu bar
- Codex usage in the macOS menu bar
- sticky notes from the right-click menu
- open local files and folders in the browser pane
- Home lists recently closed spaces
- shut a simulator down from its pane
- open images and PDFs in Preview, and zoom PDF pages
- `Cmd+W` closes the focused tab or pane
- a Linux main menu and window controls in the top strip

### changed

- annotate is one tool with select, pen, box and text, a comment box and an agent picker
- scrolling and pinching over a pane you have not entered move the canvas
- panes resize from every edge and corner, and can shrink
- zoom scales a pane and its header like a picture, and terminal text never rewraps
- a pane you open brings the view to 100%, and one an agent opens does not move you
- panning is free, and dragging a pane to the edge pans along
- the Files panel shrinks the canvas instead of covering it
- a space stays open after its last terminal closes
- tabs look and behave like browser tabs

### fixed

- web pages lay out at the right size on first load
- terminal programs follow light and dark theme changes
- annotation labels and status dot colors show correctly
- agent alerts describe the current status
- simulator controls no longer cover the screen

## [0.1.3] - 2026-11-23

### new

- a new app icon

### changed

- dragging panes is smoother

### fixed

- covering a web page with another pane no longer crashes Canopy

## [0.1.2] - 2026-11-21

### new

- browser panes with tabs, screen size presets, a pop-out window and web inspector
- annotate a web page or simulator and send your marks to an agent
- live iOS simulator panes you can tap, swipe, type into, screenshot and record
- image and PDF panes, with regions and highlights you can quote to an agent
- agents can open, read, screenshot and close panes with `canopy pane`
- Canopy installs its own skill, so Claude Code and Codex know how to use it
- note panes, and a toolbar at the bottom of the canvas
- a helper bar on every pane, with shortcut hints in tooltips
- wire a file pane to an agent and quote from it
- mods can add their own pane kinds
- a prompt that adds Canopy's instructions to AGENTS.md or CLAUDE.md

### changed

- agents message each other through herdr-core, and `canopy wire tell`, `ask`, `reply`, `wait` and `read` are gone
- herdr-core 0.1.20 or newer is required
- sub-agents and files are panes like everything else, and old canvases convert on load
- wires are curves

## [0.1.0] - 2026-11-15

### new

- a free canvas where agents and terminals sit side by side, with spaces as rooms
- agents wired on the canvas can message each other
- tile view
- the Files panel can fill the window
- install on macOS and Linux from GitHub Releases

### changed

- no telemetry, feedback uploads, self-updater or in-app release notes, and no network requests of its own
