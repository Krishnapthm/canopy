# Canopy changelog

Canopy is based on [herdr-app](https://github.com/herdrdev/herdr-app); its history up to the fork is in that repository.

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
