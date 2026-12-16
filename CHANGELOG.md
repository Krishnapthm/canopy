# Canopy changelog

Canopy is based on [herdr-app](https://github.com/herdrdev/herdr-app); its history up to the fork is in that repository.

## [0.1.11] - 2026-12-15

Canopy tells you when a newer version is out and can install it. Agents find Canopy from any shell, and docked PDFs and images learn to rename.

### New
- **New version notice and `canopy update`.** At launch Canopy makes one background request to the GitHub releases page and shows a toast when a newer version exists. `canopy update` installs it with the release's `install.sh`, and `canopy update --check` only reports. Updating runs only on a copy installed by `install.sh`, and only when you ask. Help > Check for Updates does the same from the menu. Set `updates.check = false` in config.toml to stop the launch request. (#158)
- **The installer says what it is doing:** installing, updating from one version to another, or already up to date, with a relaunch hint after an update. (#158)
- **Agent integration travels in the terminal environment.** Every local Canopy terminal sets `VISUAL=canopy edit` and each integrated agent's `terminal_env`, and Claude Code loads the Canopy plugin from `CLAUDE_CODE_PLUGIN_DIRS`. It now works from bash, scripts, tmux, full paths and an agent's own child sessions, and `claude rc` starts again. (#156)
- **Ctrl+G opens any agent's Markdown plan** in the Files panel, not only Claude's. A refusal shows a toast with its reason, and other files go to your own editor. `canopy edit <file>` is the command behind it. (#156)
- **A toast when an agent's hooks are missing.** If an agent's first turn ends without its SessionStart hook reporting, Canopy shows one toast per agent per run with a jump action. (#156)
- **New `[agents]` settings:** `integration` (`auto` or `off`), `integration_off_for`, `missing_integration_toast` and `hook_trust` (`review` or `bypass`, which passes Codex `--dangerously-bypass-hook-trust` on sessions Canopy starts). (#156)
- **Rename docked PDFs and images** from their header with the same click-to-rename field as other files. The file is renamed on disk and the pane reopens under the new name, without its wires. (#155)
- **Paths on hover** for space tabs, a space's name on the canvas, and file and docked PDF or image tabs. (#155)

### Changed
- **Typed commands run as typed.** `flags`, `launch_settings`, `env` and `trust_bypass` apply only to sessions Canopy starts from the menu, `canopy spawn` or resume. The generated zsh and fish `claude` and `codex` functions are gone, and their old `shell/` folder is removed on start. (#156)
- **Agent hooks are one `hooks` table per agent** with a `hook_format` of `claude-plugin` or `codex-config`. Hook commands run `<app home>/bin/canopy`, so Codex's trust hash stays stable across updates. The old `session_plugin` key is still read. (#156)

### Fixed
- The docked PDF toolbar no longer folds into More at the default panel width. (#155)

## [0.1.10] - 2026-12-13

Files and docked panes get a proper header, quick commands learn about spaces and failures, and Canopy uses about a fifth less memory.

### New
- **Quick commands per space.** A space's own commands live in `<folder>/.canopy/commands.json` and run in that folder. The menu shows Global, then the space's section, and the menu bar lists only global commands. (#146)
- **Failed quick commands are visible.** A command that exits non-zero shows a red dot and `exit N` and raises one toast that jumps to it. Interrupts do not count as failures. (#146)
- **Opt-in restart.** A global quick command with `"restart": true` starts when Canopy opens if it is not already running. (#146)
- **Read-only branch view in the file tree.** Picking a branch lists its files without switching your checkout. Files open as read-only copies, and content search covers that branch. (#147)
- **Ranked file search.** Files and folders rank by exact name, then name prefix, then name substring, then path. A folder hit opens the tree down to it. (#147)
- **Rename a file from its header,** open a file by pasting a path or a file copied in Finder, and open PDFs and images beside the tree. (#147)
- **Plan approve mode.** `[agents] plan_approve = "manual" | "accept_edits" | "auto"` sets the mode Claude continues in after you approve a plan. Codex keeps its own chooser. (#147)
- **Agent icons.** The Choose agent menu, an expanded agent pane's header and a docked pane's Wired-to label show each agent's own logo. Menu rows can carry icons. (#150)
- **`panel.to_canvas` and `panel.tree` commands** for the pin and tree buttons, usable from menus, keys and agents. (#150)

### Changed
- **Docked panes have one integrated header** with the title, color and actions in a single row. A narrow panel folds its icon tools into More, and Send all dims at zero comments. (#150)
- **The panel's edge is a plain 1 px border,** and a file icon after the last tab returns to the tree. (#147)
- **New spaces start gray.** Panes have no color until you pick one, and the selected pane's ring defaults to the space gray. Set `canvas.random_pane_colors = true` in config.toml for the old random colors; existing spaces keep theirs. (#153)
- **Tile view shares one text zoom** across tiles and restores each pane's own on exit. (#150)
- **Annotation bar stays inside the pane,** and Choose agent opens the shared menu instead of drawing under other panes. (#149)
- **Simulator annotation is marks only.** Pen, box and text marks stay inside the device screen, and Send pastes the screenshot with the marks burned in. (#149)

### Fixed
- Opening a quick command with no pane yet lands in its own space instead of Home, and so do kept sub-agents. (#146)
- Tooltips anchor to their button, and the agent menu opens above the toolbar. (#150)

### Performance
- **About a fifth less memory** in a working scene with the app, its helpers and the core counted: terminals, a PDF and a browser pane. Large buffers return to the system, PDF pages away from the viewport stay compressed, and the renderer keeps fewer drawables. (#145)

## [0.1.9] - 2026-12-10

A leaner, faster Canopy: split panes in tile view, one `config.toml` for every setting, and quick commands.

### New
- **Split panes in tile view.** Cmd+D and Cmd+Shift+D split the focused pane, with keys to focus, swap, zoom, close, resize and equalize. Drag a pane's grip onto another tile to swap it or put it beside it; a preview shows the exact shape first. (#138)
- **A top bar on every expanded pane** with its name, folder and branch, and the pane's own actions (split, zoom, close and the rest). (#138, #139)
- **Quick commands.** Save shell commands you run often and start or stop them from the zap button in the top bar or the macOS menu bar. A small dot shows while one runs, and closing its pane keeps it running. (#114)
- **One `config.toml` for settings and shortcuts,** edited in place so your comments survive, with about 34 new keys listed in the Config Reference wiki page. Your old `settings.json` and `keys.json` move in once, automatically. (#138)
- **Vivid light and dark themes.** (#117)
- **`canopy status` reports app memory.** (#126)

### Changed
- **The menu bar icon shows whenever Canopy is open on macOS.** (#141)
- **Quit ends the app.** Terminals and agents keep running in the core. Turn on `app.run_in_background` to keep a Dock tile after Quit while terminals run. (#140)
- **Tile view locks the canvas,** and entering a pane in tile view keeps the view where it is. (#125, #132)
- **Zoom keeps every pane's layout.** Pane content scales as a picture, PDFs re-render sharp once the gesture ends, and the pane border scales with zoom. (#137)
- **Smoother resize.** Resizing follows the pointer, terminal text reflows during the drag, zoom no longer jumps a terminal's size, and terminal padding is even and half as wide. (#127)
- **The floating helper bar is gone.** Each pane's actions now sit in its header. (#139)

### Fixed
- File panes: hover select, docking, live reload and the PDF selection bar. Switching files with an unsaved Source draft now asks first. (#136)
- Browser, simulator and annotation leftovers, and wired panes are reused instead of duplicated. (#118, #133)
- A new terminal no longer leaves a stray `%` mark after its first resize. (#138)
- Markdown rejects `file://` links with a remote host. (#116)

### Performance
- Only panes that changed repaint, output right after typing redraws once per frame, and an idle canvas does less work. (#128, #134, #135)
- Off-screen PDF panes release their pages, and terminals free inline-image textures. (#126)
- Dead code, docs and scripts left over from herdr were removed. (#122, #123)

## [0.1.0] - 2026-11-15

The first Canopy release.

### New
- **A free canvas for agents and terminals.** Spaces become rooms on a Figma-style canvas, with terminal and agent cards, routed edges between them and a view filter. The classic spaces-and-tabs layout is still there. (#3)
- **Agent teams.** Agents on the canvas can message each other through Wire. (#3)
- **Tile view, full-size terminal cells and a shared UI kit for mods.** (#4)
- **The file panel can fill the window,** with the canvas controls beside it. (#6)
- **Install from GitHub Releases** on Linux (x86_64, arm64) and macOS. The installer adds herdr-core when none is installed. (#5, #7)

### Removed
- Telemetry, the self-updater, feedback uploads and in-app release notes. Canopy makes no network requests of its own.
