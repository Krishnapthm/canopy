# Canopy app

<!-- Written by the Canopy app on every start. Edits here are overwritten. -->

This folder is **the Canopy app's whole interface, as files**. The Canopy app
is a desktop app for terminals and coding agents, and it redraws itself from
these files while it runs: change a layout, a key or a panel here and the
window follows within a second. Shipped layouts and mods are Canopy's:
change settings for look, or clone before editing structure/code (see Layouts).
When someone asks for something ("a sidebar
of my PRs", "give ctrl+1 back to the shell", "make it warmer", "move the
agents list to the right"), propose it with `canopy do app.propose {title, why,
changes}`: the user sees each old and new value or diff, applies all or nothing
and can undo (`app.propose_undo`). Edit the files yourself only when
`agents.propose` is false and they ask you to. Nothing in the default interface is special: the toolbar, the status
strip, the file tree, menus, dialogs and notifications are built from the
same parts you have.

## Two programs

- **`canopy`**, the window: spaces, tabs, layouts, panels.
- **herdr-core (`hc`)**, which runs every terminal and agent. They keep
  running when the window closes or updates. You can use `hc` yourself:
  start a terminal, read its screen, send it text, wait for an agent
  (`hc --help`). The Canopy app is one client of it.

`canopy` controls this app; `hc` controls herdr-core.

From a terminal in Canopy, `canopy ping` exits 0 when that terminal can
reach its window and 3 when it cannot, printing why on stderr. Use it
before driving the window.
Canopy trusts `$HC_TERMINAL_ID` only when the process really runs inside
that terminal. A Claude background session can inherit another terminal's
id; then ping says so, and you start the agent in its terminal.
Commands that change the window (`canopy do`, `canopy pane`, ...) stop with
the same reason, and `canopy memory` treats the caller as a helper.

## What you can and can't do

You can: rearrange and restyle the whole window (layouts), rebind any key,
write panels (mods) that list, filter and act on spaces, tabs, agents
and terminals, open dialogs, popups and floating blocks, show a live
terminal inside a block, run any app command, run programs (`exec`) and
fetch URLs, keep state per mod or shared between mods, animate natively.

You can't: use HTML, CSS, a web view, Node APIs or `setTimeout`; draw
outside your block except through overlays; change how a terminal itself
draws text; read or change other mods' code at run time.

## What mods are written in

Mods use **gpui-kit** (its gpui-shell): JavaScript that describes **GPUI**
elements, a native GPU UI (`div()`, flex, children,
`.on_click`). There's no DOM: the script describes, Rust draws. Background:
https://gpui-kit.com. The Canopy app carries its own copy with additions
(`frames`, `loop`), so **the type files here are the truth**:
`gpui-kit.d.ts` for elements and `canopy.d.ts` for the app's data and
commands. They're rewritten on every start to match this version.

## Changing things safely

- Edits apply at once. If a file is invalid, the app keeps the last good
  version and writes why to `<name>.error` (`layout.error`, `keys.error`,
  `settings.error`, `programs.error`). Check after every edit.
- `canopy check <mod folder>` loads a mod once and checks its initial
  description and eager native elements, including virtual lists and motion.
  It does not lay out the mod or run deferred rows, nested renders, or later
  async states. Never call a mod done without a passing check; also try it
  in the app.
- **Escape hatch:** `ctrl-alt-shift-escape` always works: it sets the shown
  layout aside (`*.reset-<time>`) and goes back to the default `docked` layout.
  Nothing can rebind it. Use **Settings** > **Shortcuts** to reset shortcuts.

## Seeing the window

`canopy shot [file.png]` saves the last rendered window frame as a PNG
and prints its absolute path (default: `canopy-shot.png` in your current
folder). Use it when debugging mod UIs: inspect spacing, colors, terminal
images, overlays, popups and floats. It captures the app, not the desktop,
at the window’s physical pixel size, even when covered or minimized. No
screen-recording permission is needed. Canopy must be running; before its
first frame or during GPU recovery it reports an error instead of a PNG.
`CANOPY_HOME` (or the older `HERDR_APP_HOME`) selects which running window to ask, as with `status`.

## The files

| File | What it decides | Applied |
|---|---|---|
| `layouts/<name>.json` | the window and its whole look: blocks, theme, fonts, backgrounds, pane frames; one file per layout (`docked`, `islands`, any you add) | live |
| `drawings/<name>.json` | artwork on the canvas under the panes, shown by `canvas.drawing` or a space's own choice | live |
| `config.toml` | preferences and shortcut overrides | live (except `app.core`) |
| `mods/<name>/` | panels: small JavaScript programs | live (hot reload) |
| `programs.json` | how programs show (name, icon, tile), on top of the built-in table | live |
| `icons/` | the shipped program icons | written by Canopy (put your own elsewhere) |
| `frame/` | the app's own screens (welcome, ...) | rewritten by Canopy on every start: don't edit, it won't stick |
| `view.json` | this screen's selected space/tab/pane, zoom, settled tabs, recent spaces and seen attention | written by Canopy |
| `shared.json`, `data/`, `seen.json`, `installed.json`, `window.json`, `windows.json` | mod state, bookkeeping, where the window was (size, maximized), mods' windows (spots, kept ones) | written by Canopy |

Shared state is saved atomically in the background, with the latest change winning.
If `shared.json` is invalid, Canopy logs a warning and keeps it as
`shared.json.corrupt-<time>` before starting empty.
`canopy check` uses empty shared state in memory and leaves this file untouched.

## The model: spaces, tabs, terminals

Every layout shows the same world; a layout may show less, never a
different one. Each machine keeps its spaces, tabs and splits in its core's
`herdr-app` document. Connected screens share that layout and live terminals,
not their focus, zoom or attention. Use commands to change structure; there
is no `spaces.json`. On simultaneous edits the newest accepted document wins
(no merging); structural commands fail while that machine's layout is unavailable.
Mod pane props are stored as given, never machine-qualified. Space order is local
machine first, then machines by name; `space.move` stays inside its machine's block.

- A **space** is a place to work, on one machine: this one, or another
  from `hc machine ls` (`spaces()[i].machine`). Canopy leaves out machines
  added with `--temp` (an agent's short-lived sandbox): no spaces, not in
  `machines()`, and mods listing machines skip `temporary`. Names work as in Canopy:
  a space nobody named is called after where its first terminal is now
  (its repo, else its folder, `~` at home) and follows it; once named
  (`space.rename`), the name stays; renaming to "" goes back.
  `spaces()[i].named` says which. Where a space is now is its terminals'
  live folders (`panes()[i].cwd`), not the folder it was made in: new
  tabs start where its focused pane is, and the default mods take a
  space's repo from its first terminal.
  If starting in an inherited folder fails, new spaces, tabs and splits retry in
  that machine's home. Explicit invalid folders still fail.
- A **tab** is a piece of work in a space: its terminals and how they're
  split right and down. One nobody named is called by its place (1, 2,
  ...), as in Canopy; `tab.rename` names it ("fix login"). A space
  has one or more; closing the last one closes the space (it stays in
  `recent`).
- A tab can be **settled** (`tab.settle`): put away on this screen, still running;
  `settled` on each tab. The shipped layouts don't use it (they list every
  tab); a mod that does can hide or fold settled tabs. Showing one, or an
  agent in it needing the user, brings it back.
- A **pane** is a terminal on screen, or a **mod** beside them (a markdown
  viewer, a board, a git panel): `pane.split {direction, mod, props}`. A
  mod pane splits, zooms, closes and gets a header like any pane, keeps
  the keyboard when clicked, and is saved with its tab; its `props` tell
  it what to show (a file, a folder). Closing a terminal pane ends its
  terminal, and a program exiting closes its pane, even if Canopy was closed.
  Terminal panes are kept by their machine's core (`keep: true`). A lost
  terminal (core crash, reboot, logout) gets a shell in its last folder,
  with the same address; its original command is never run again. Splits
  and mod panes stay. An exited or killed terminal is closed, not restarted.
  Focus, zoom, recent spaces, settled tabs and seen attention stay on this screen.
- Every terminal is a core terminal. Canopy labels the ones it starts with
  `herdr.space=<id>` and `herdr.tab=<id>`. **A terminal with those
  labels shows up there**, even one you start yourself:
  `hc run --keep --label herdr.space=<id> --label herdr.tab=<id> -- claude`.
  Labels use ids local to that machine; remote ids shown by the app have a
  `<machine>/` prefix (strip it when writing labels on that machine). Adoption
  also enables core keep; `terminal.park` removes the pane and disables keep.
  When a core change is needed, `terminal.keep` / `terminal.park` acknowledge
  with `pending: true`, then apply after the machine replies; failures show a toast.
  Normal quit waits for pending terminal changes and layout writes; remote waits are bounded.
  An id Canopy doesn't know becomes a new space or tab (unnamed: Canopy's names).
  Terminals without the labels (another app's) stay out of Canopy's
  screens, and so do other machines' terminals, unless Canopy started them
  for a space on that machine.
- **Agents** are terminals whose program reports a status (OSC 7501):
  `working`, `blocked`, `idle`, or `done` = finished while the user wasn't
  looking (it becomes `idle` once they look). A space's and a tab's
  status is the most urgent of its agents: blocked > done > working > idle.
- **Sub-agents** (helpers) are terminals an agent started with `hc run` (or `canopy spawn`): the core
  records the starter as `parent` (see `terminals()`). Parent addresses use
  the app's machine names, or a bare ID for this computer, when they can be
  mapped; otherwise they stay as the core reported them. They belong to their
  parent's tab without a pane; `terminal.peek` opens one, `terminal.keep` gives one a pane.
  Ctrl-click (Cmd-click on macOS) a live terminal address in terminal text to
  peek at it. Bare addresses refer to the machine of the terminal showing them;
  use `machine/address` for another machine. Names and non-live addresses aren't links.
- **Agent navigation order** belongs to the mods. A mod displaying agents calls
  `setAgentOrder(list.map(a => a.address))` on render so `agent.next` /
  `agent.prev` follow its list.

## Layouts: `layouts/<name>.json`

Each file is one whole window. `layout.switch` (`ctrl-shift-l`) cycles
through them, `layout.switch {name}` picks one; `shared("layout")` is the
shown one's name. `app.layout` in config.toml is the user's choice. Canopy ships
two, `docked` (default: panels edge to edge beside the canvas) and `islands`
(the same panels as rounded cards over a canvas as large as the window; its left card holds the window
buttons, the space's header, the spaces strip and the file column). In both, the spaces
strip and the file column (Files, Changes and Comments) are on the left, the orchestrator on the right, and one
row of tabs in the middle: the canvas first, then open files and docked panes.
Along the bottom are the pane list (the space's agents by number, or every pane with `bar.panes = "all"`; the `number` that `canopy pane list` reports; press one to bring it
up) and the zoom; the `toolbar` floats on the canvas, between previous and next arrows once there
are two panes. With two or more panes selected the toolbar offers Grid and Connect instead, and
with a pane fitted it says which of how many. A pane's number stays its own until it closes.
`canvas.fit` on one selected pane fits it between the sides, the other panes in a row beside it by
number (again to put it back; a view only, every pane's saved place and size stay); `ctrl-tab` and
`ctrl-shift-tab` (`canvas.switch:next`, `canvas.switch:prev`, the user's keys only) switch panes.
The
tab row's + menu opens a `mod:changes` tab (hidden when shared
`"workspace.panels"`, set by the welcome, leaves out `"changes"`). The app draws that pane and the file
column's Changes list itself, so an edited `mods/changes` is not shown. The tab lists every changed file
with its diff, unified or split, and takes comments on single lines (sent as `@path line N`, with
`(removed)` for a line that is gone). Both read the same Git facts as a mod's
`gitChanges(folder, {on?})`, which never runs a repository's filters. Layouts Canopy used to ship (`main`, `classic`, `terminals`) are removed on start unless
edited, and a saved choice of one opens `docked`. Add a layout by writing a
new file. The file tree supports Windows folder paths with spaces,
parentheses and apostrophes, and preserves Unicode file and folder names
(including Chinese). Directory links expand as folders; their contents load
only when expanded.

**Canopy's own layouts and mods are read-only.** They are replaced whole
on every start. Use `config.toml` for look (fonts, sizes, theme, colors,
sounds), where the layout leaves them unset. The shipped two set only how panels sit and
which theme colors they use, so your settings decide the rest; a layout you write may bring its own
look. The theme picker overrides any layout. To change a shipped layout's
look beyond that, or its structure/code, clone it and edit the clone:

```sh
canopy do layout.clone '{"name":"docked","as":"my-layout"}'
canopy do mod.clone '{"name":"files","as":"my-files"}'
```

The default clone name is `<name>-copy`; an existing name is refused.
`layout.clone` switches to the clone. In the palette: Duplicate layout
or Duplicate mod. Clones are yours and never updated. They record
`cloned_from: {name, version}` and copy the layout and its clicks as-is,
including its look. A cloned layout keeps its mod references:
clone a mod too and point your layout's `content.mod` to it to change code.
Mod clones rewrite their own `mods/<name>/` asset paths and self-opening
overlay names to the new name.

If you edit a shipped file anyway, the next start moves it to
`<name>-edited` (a mod folder or layout JSON; a number is added if taken),
copies its layout clicks, restores Canopy's version and shows a toast.
No-longer-shipped things go if
untouched, otherwise they stay.

Clicks (sizes, shown/hidden, stack child, floating spots, theme picks,
background, text size, pane header height and border/focus look) live
in `layouts/.state/` and survive restarts. Don't edit those files.
A deliberate layout-file edit beats a click on that field.
`layout.reset {name}` resets a shipped layout and its clicks, keeping its
previous file aside as `<name>.json.old-<time>`.

A layout is a tree of nodes. Four types:

- `block`: shows content. `"content"` is `{ "mod": "<folder>", "props": {...} }`,
  `{ "terminal": "t7" }`, `{ "tab": "active" }` (the shown tab's
  terminals as it arranges them), or `{ "agent": "focused" }` (one agent's
  terminal, full size: the one chosen with `agent.focus` / `agent.next`, else
  the focused pane's agent, else the first agent).
- `row` / `column`: children side by side / stacked.
- `stack`: shows one child (`"active": "<child id>"`), with an optional
  `"header"` (a mod that draws tabs, or `"tabs"` for a plain built-in strip).

Properties any node can have:
- `id` (unique; commands use it), `size`: `{ "px": 240 }` or `{ "weight": 2 }`
  (shares of what fixed siblings leave), `min` / `max` (px), `hidden`.
- Paint: `background` (a color; `{ "gradient": ["#2a6cbd", "#0b2a57"], "angle": 165 }`;
  or `{ "image": "backgrounds/sky.jpg", "fit": "cover" | "contain" }`, a path in
  the home folder), `border` (`{ "width": 1, "color": "border" }`), `radius`,
  `shadow` (`"sm" | "md" | "lg"`), `focus` (`{ "border": {...} }` when the
  focused pane is inside).
- `padding`: space inside the node's edge, px: `16` or `[vertical, horizontal]`.
- `overlay: true` (a row/column child): drawn over its siblings at its edge (the
  end edge when last, else the start), full width or height; the siblings fill
  the whole node under it. A status bar can use it with
  `"background": { "gradient": ["transparent", "canvas"], "angle": 180 }`, so
  content fades into the bar. A gradient end of `"transparent"` is the other
  end's color at zero opacity. On an overlay, `"canvas"` follows the configured
  Canvas color. Overlays take pointer input where drawn and stay out of split resizing.
- row/column: `gap` (px between children), `divider` (`{ "width": 1, "color": "border" }`),
  `resizable` (default true: drag the boundary). This applies to that row/column only.
- `movable` (default true): panes can be dragged by the app's top-center grip within a split tab.
  Unlike `resizable`, it inherits: the nearest explicit ancestor wins, through the
  tab tree and then the layout's tab block and its ancestors. Root `"movable": false`
  opts the layout out. Composition terminal blocks aren't tab panes and never drag.
  Center drop swaps panes; an edge drop places beside it. Escape or dropping outside
  another pane cancels. Zoomed tabs and one-pane tabs don't drag. The grip appears
  on top-edge hover, regardless of the header's position or presence. Only the grip
  starts dragging; header mods don't need drag handlers. `panes()` exposes `movable`.
- `floating`: blocks over this node (below).
- `window_drag: true`: dragging the node moves the window, a double-click
  maximizes it. A mod's own control inside opts out by stopping the press:
  `.on_mouse_down("left", (_e, cx) => cx.stop_propagation())`.
- Root only: `"titlebar": "none"` hides the system title bar so the layout
  draws its own (a bar mod in a `window_drag` block). macOS keeps its window
  buttons over the layout at `"traffic_lights": [x, y]` (px); leave them
  room. Where the system draws no buttons (`window().buttons`, Linux and
  Windows), the bar draws them with `window.minimize`, `window.maximize`, `window.close`.
  The shipped layouts use `"none"` on macOS and draw their own
  top row; other platforms keep the system bar for canvas layouts.
  Windows' system strip uses vector window icons, with a restore icon when
  maximized, rather than font glyphs.
- Root only: `"preview": "layouts/<name>.svg"` (or png): the picture the
  settings screen shows for this layout. Draw one when you make a layout;
  without it the person sees a plain frame. New layouts and `themes/*.json`
  show up in settings by themselves.
- Root only: `"terminal_menu": "my-menu"` chooses the mod for terminal
  right-clicks (including Shift+right-click). A canvas cell's terminal opens
  that mod's `canvas-card` tab; tab layouts open its `pane` tab. Omit it for the shipped `menu`;
  an unknown mod logs a warning and falls back to `menu`. Clone a shipped
  layout before changing this field. Other menus are unchanged.
- Root only: `"toast": "my-toast"` chooses the mod that shows notifications
  (Canopy's own and every `notify()`), in place of the shipped `toast`; an
  unknown mod logs a warning and falls back to `toast`. It gets the same
  `props()`: `{title, body, level, icon, action, timeout, overlay}` (`timeout`
  is optional). The window pauses a toast's timer while the pointer is over
  it; a mod that shows more on request calls `keepOverlay(props().overlay)` so
  the toast stays until closed, as the shipped one does when expanded. A mod
  that hands them to the system instead
  (`exec("notify-send", ...)`) closes itself at once
  with `closeOverlay(props().overlay)`.
- Colors are theme names (`border`, `accent`, `surface`, ...) or `#rrggbb[aa]`.

A personal terminal menu replaces the whole menu; it doesn't merge items.
Create `mods/my-menu/main.js` and `mod.json` (e.g.
`{"place":"none","overlay":{"width":280,"height":100}}`), then set the layout root's
`"terminal_menu": "my-menu"`. It opens as a pointer popup, default 220×260 px;
its `mod.json` overlay width/height override those defaults. It gets
`props()` = `{tab: "pane", target: {pane, terminal}, overlay}`. Always use
`target.terminal` or `target.pane` in actions, not the focused terminal:
right-clicking a different terminal must act on the one clicked. A terminal
shown outside a tab (a layout terminal block, a window) has no pane:
`target.pane` is its block's id, not in `panes()`, so leave out pane items
there, as the shipped menu does. For example:

```js
import { View, div } from "gpui-kit";
import { props, run, closeOverlay } from "canopy";
export default class MyMenu extends View {
  render() {
    return div().id("split-target").child("Split this pane").on_click(() => {
      const {target, overlay} = props();
      closeOverlay(overlay);
      run("pane.split", {pane: target.pane, direction: "right"});
    });
  }
}
```

### The look

A layout's own look wins; `config.toml` fills what it leaves unset.
The theme picker overrides both. These go
on the layout's root:

```json
{ "id": "root", "type": "row", "theme": "canopy-dark", "colors": { "accent": "#74aefa" },
  "font": "Geist Mono", "font_size": 15, "ui_font": "Geist",
  "terminal_padding": [5, 3], "terminal_opacity": 1, ... }
```

- `shell` (root only, for a layout with a canvas): how the panels around it sit. `top` and `bottom` are the heights of
  the tab row and the bottom bar; `canvas`, `panel`, `bar`, `pane` and `raised` each take `background` (a color name),
  `radius`, `border` (a color name), `shadow` (`none`, `raised`, `island`, `glow`) and `gap`. A `panel` with a gap floats
  over the canvas. Unset, it is `docked`'s; read `layouts/islands.json` for the other.
- `theme`: `canopy-dark`, `canopy-vivid-dark`, `graphite`, `ink`, `moss` (dark),
  `canopy-light`, `canopy-vivid-light`, `paper` (light), or the name
  of a file in `themes/`; or one for each appearance:
  `"theme": { "light": "canopy-light", "dark": "canopy-dark" }` follows the system's
  light or dark mode (or `theme.appearance`). `app.theme {name}`
  sets the half of the name's lightness. A layout without a theme shows
  `theme.name` in config.toml, else Canopy Dark or Canopy Light.
  `herdr-dark` and `herdr-light` still select graphite and paper. `colors` overrides any theme color by name (see
  `theme()` below), for terminals and panels alike: overrides apply in
  both appearances, so name theme colors (`chrome`, `canvas`) rather than
  writing hex when a layout should work light and dark.
- `themes/<name>.json`: `{ "background", "foreground", "selection",
  "cursor"?, "ansi": [16 colors], "colors"?: {...} }`, all `#rrggbb`; panel
  colors are derived from these, `colors` overrides them. Canopy ships
  `atom-one-dark`. The original unedited Atom One Dark theme file
  is upgraded to readable terminal colors; edited theme files are kept.
  A theme named like a layout is
  that layout's own: Settings offers it only there.
- `terminal_line_height`: row height multiplier (default 1, clamped to 0.8..2).
  Text stays centred; joining characters, cursors and images follow the rows.
- `terminal_scroll_speed`: wheel and trackpad multiplier (default 1, clamped
  to 0.1..5), including mouse reports to programs. Small moves accumulate.
- `font` / `font_size`: the terminals' (px at zoom 1); `ui_font`: the mods'
  (their text sizes are their own, in px, and follow zoom). Optional: without
  them a layout uses `terminal.font`, `terminal.font_size` and `app.ui_font`
  from config.toml, then Canopy's defaults (JetBrains Mono 14, Geist).
  JetBrains Mono, Geist Mono and Geist ship with Canopy; any installed font
  works (a terminal font the machine lacks falls back to JetBrains Mono).
  A layout brings its own fonts: `.ttf`/`.otf` files in a mod's `fonts/`
  folder (or the home's `fonts/`) load at start and on the next look change,
  so a layout and its mod folder travel together.
- `terminal.scrollbars` in config.toml (default `true`): show terminal scrollback
  with a slim thumb and track. Drag the thumb or click the track to jump there.
  With little or no terminal padding, the hit lane overlays the last 8px;
  terminal columns do not change. Hidden in alternate-screen programs.
- `terminal_opacity` (0..1): below 1, the background behind a terminal
  (a pane frame's, the layout's gradient) shows through its text.
- Switching layouts switches the look. The theme menu changes the shown
  layout's root `theme`.

### Pane frames

The tab block says how each pane of the shown tab is wrapped:

```json
{ "tab": "active",
  "pane": { "gap": 6, "radius": 6, "background": "surface",
            "border": { "width": 1, "color": "border" }, "focus": { "width": 1, "color": "accent" },
            "header": { "content": { "mod": "pane" }, "height": 30, "position": "top", "reveal": "always" },
            "lone": false } }
```

- The look applies to every pane; `focus` replaces the border while the
  pane has the keyboard; `gap` is the space between panes.
- `header`: a mod drawn on each pane, one copy per pane, with
  `props().pane` and `props().terminal`. It reads its live facts from
  `panes()` (title, folder, branch, agent status, focused, zoomed) and its
  buttons run pane commands with that pane (`pane.split`, `pane.zoom`,
  `pane.close`). `position`: `top` or `bottom`; `reveal: "hover"` shows it
  only while the pointer is on the pane, drawn over the terminal so the
  terminal never resizes. The shipped `pane` mod keeps its divider on the
  terminal-facing edge and reads the frame position from `layout()`.
- `lone: true` frames a tab's only pane too (default: only when split).
- Each layout has its own, so one can stay bare while another makes
  every pane a card.

### Floating blocks

```json
"floating": [ { "id": "board", "content": { "mod": "board" }, "edge": "left", "align": "center", "peek": 52 } ]
```

The shipped layouts float the `toolbar` mod at bottom-centre for tools and new panes. Its `quick-commands` block draws nothing: it only hosts the mod's commands and its "finished", "failed" and "restarted" toasts, and the bolt at the foot of the spaces strip opens the saved commands.

Quick commands are global (`quick-commands.json` in the app home, run in the home folder, the
only ones the macOS menu bar lists) or a space's own (`<space folder>/.canopy/commands.json`, run
in that folder). Their terminals carry `canopy.command=<id>`, `canopy.command.name=<name>`,
`canopy.command.scope=global|space`, `canopy.command.space=<space id>` (space commands only),
`canopy.command.started=<ms>` (when Canopy last started it) and `canopy.command.exit=<code>` (the
last run's exit code, recorded by the shell wrapper with `hc label`; nonzero other than 130/143
means failed). Closing a command's pane keeps it running; only `stop` ends it. A global command
with `"restart": true` starts whenever Canopy opens and it isn't running. The mod handles
`quick-commands.run|show|stop`. Use `{name|id, scope?, space?, terminal?}` to
target a command with `run`, `show` or `stop`; the space's own commands are searched before the
global ones unless `scope` narrows it. `terminal` picks that terminal's space. With `show` or
`stop`, it can address the command terminal directly.

A floating block sits over its node, `edge` (`top`, `right`, `bottom`,
`left`) and `align` along it (`start`, `center`, `end`), 12 px in. It sizes
to its content (render nothing to hide it). People drag it anywhere; on
release it springs to the nearest edge and third, and Canopy saves the new
spot. Clicks and hovers on it never reach what's underneath.

`peek` (side edges only) makes it a drawer: only that many px next to the
edge show until it's hovered, then the rest slides out; it slides back a
moment after the pointer leaves. The mod draws one full layout and never
changes it on hover (that's what keeps it smooth): put what should peek
(status, icons) on the edge side of each row.

Canopy draws the frame around a floating mod (theme background, border,
rounded corners, shadow; accent border while dragged), like a dialog's,
with 5 px above and below. The mod draws only its content, no panel: on a
side, rows can run edge to edge. It reads `placement()`:
`{ edge, align, vertical, hovered, dragging }`. Lay out vertically when
`vertical` (left/right edges), horizontally otherwise; on the right edge,
mirror rows so their edge side is on the right.

The default window (`docked`, abridged to its tree):

```json
{ "id": "root", "type": "column",
  "children": [
    { "id": "canvas", "type": "canvas",
      "floating": [
        { "id": "toolbar", "content": { "mod": "toolbar" }, "edge": "bottom", "align": "center" },
        { "id": "quick-commands", "content": { "mod": "quick-commands" }, "edge": "top", "align": "end" } ] } ] }
```

The app draws the spaces strip, files column, tab row, pane list and
orchestrator around the canvas; the layout's `shell` table styles them.
To add a sidebar of your own, make `root` a row and put a column of mod
blocks beside `canvas`. `"hidden": true` hides a node, and
`layout.toggle:<id>` (bound in `[keys."layout:<name>"]` in config.toml)
toggles it.

### Layouts and mods other people made

People share layouts and mods on GitHub, under the repo topics
`canopy-layout` and `canopy-mod`. Each is a folder laid out like this home: a layout has `layouts/<name>.json` and
the `mods/<name>/` it needs; a mod is a piece for the person's own window,
so it has only `mods/<name>/` and maybe a `keys.json` with the keys it
expects. Both have a `RECIPE.md` (the brief to build it from scratch) and a
`preview.png`. The files are one build of the recipe. Asked to add one
(a GitHub repo or a folder in one):

1. Read the recipe and every file before writing anything. Before adding,
   tell the person if a mod reaches the network, runs programs (`exec`,
   `hc`) or reads files outside its own folder.
2. Copy the layout file to `layouts/` and each mod folder to `mods/`. Leave
   the recipe and preview out. Never overwrite: if a name is taken (yours
   or Canopy's), rename the new one: its file or folder, the `mod` names in
   the layout, and the mod's own `mods/<name>/` paths.
3. Fit it to this setup only where its assumptions don't hold (a missing
   program, a name clash) or the person asks. If the files don't work on
   this version, or the person wants it different, build it from the
   recipe instead.
4. If the mod ships a `keys.json`, copy its bindings into the matching
   `[keys]` sections of the user's config.toml. Ask before replacing a key they use.
5. `canopy check` each mod; for a layout, then `layout.switch {name}`.
   The person's own layout stays as it was; `ctrl-shift-l` switches back,
   and deleting the files removes it.

To share one: put that folder in a public GitHub repo (one folder each if
there are several), write its `RECIPE.md`, save a screenshot of it as
`preview.png` and add the repo topic `canopy-layout` for a layout or
`canopy-mod` for a mod, so people find it at
github.com/topics/canopy-layout or github.com/topics/canopy-mod.

A `RECIPE.md` is a brief: another agent with an empty folder builds the
layout or mod from it. Write it from the real files, in this order:

1. `# Name`, one paragraph of what the person sees, `![Name](preview.png)`.
2. **What you see:** the regions top to bottom or left to right, their
   sizes, colors and type; what each one shows.
3. **How it behaves:** every agent status (working, blocked, done, idle)
   and how it looks; what clicks, keys and hovers do; what moves.
4. **Built from:** the layout's node tree and blocks, each mod and its
   `props` roles, the shipped mods it uses, the `canopy` functions and
   commands it calls, any programs it runs, its art.
5. **Watch out:** what tripped the build up and what a fresh build would
   get wrong; limits (sizes, counts); controls that do nothing yet; what
   it assumes about the setup.
6. **Done when:** checks that prove a build works, each one something the
   build really does.

The person and what they see come first; code only in Built from and
Watch out. Exact over vague (`#ab7748`, 29px, `agent.focus`), and nothing
the build doesn't do.

## Keys in config.toml

Canopy ships current defaults. **Settings** > **Shortcuts** or the `[keys]`
tables in config.toml override them. Set a key to `""` to unbind it.

```toml
[keys.global]
"ctrl-shift-t" = "tab.new"
"ctrl-shift-o" = "pane.split:right"
"alt-1" = "space.select:1"

[keys.terminal]
"ctrl-shift-c" = "terminal.copy"
"ctrl-left" = "send:\u001Bb"
"ctrl-1" = "terminal"

[keys."layout:islands"]
"ctrl-shift-pagedown" = "space.next"
"ctrl-shift-pageup" = "space.prev"

[keys."mod:editor"]
"ctrl-s" = "editor.save"
```

- Sections: `canvas-mode` (first while the canvas has the keyboard; unbound plain keys swallowed),
  `canvas` (any layout with the canvas shows; older files call it `layout:main`), `global`, `layout:<name>` (while `layouts/<name>.json` shows),
  `terminal` (a terminal has focus), `mod:<name>`. The more specific section
  wins: `layout:islands` over `global`, `terminal` over both.
- An action is a command (`name`, or `name:value`: the value fills the
  command's first argument), `send:<text>` (types into the terminal),
  `<mod>.<command>` (delivered to that mod's `nextCommand()`), or `terminal`
  (the program gets the key).
- Named, typed command arguments use an object instead of a string:
  `"ctrl-shift-r" = { command = "pane.split", args = { direction = "right" } }`.
  `command` names an app command; `args` is an object (optional, defaults to `{}`).
  It can pass several arguments, numbers, booleans, arrays or nested objects.
  String actions keep their literal first-argument shorthand, including numeric
  indexes: `space.new:{work}` names a space `{work}`, and `space.new:{}` names it `{}`.
  Invalid binding objects or rejected arguments show an error toast when pressed;
  the key does not go to the terminal program.
- Plain ctrl+letters go to the program unless bound. Programs rely on
  ctrl+c, ctrl+d, ctrl+l, ctrl+r, ctrl+w, ctrl+a, ctrl+e, ctrl+u, ctrl+k,
  ctrl+z and ctrl+[ (Escape); ctrl+alt is AltGr on Windows; option+digits
  and letters type characters on many Mac keyboards (`[`, `@`). Don't pick
  these on your own. If the person asks for one, bind it and tell them what
  it takes from typing.
- Windows AltGr and dead-key compositions type text in terminals. macOS
  dead keys compose accents through native text input; Option keeps its
  keyboard-layout characters rather than acting as Alt.
- On macOS, shifted punctuation shortcuts accept both spellings from the
  current layout: `cmd-shift-]` and `cmd-}` match the same US-layout keypress.
- Terminal keys honor the program's negotiated Kitty mode, including on Windows.
- Windows terminal Escape stays separate from the following key.
- Search: `ctrl-shift-f` (Cmd-F on macOS) opens a find bar inside the focused terminal;
  Enter/Shift-Enter moves through matches and Escape closes it while the find field
  has focus. Clicking the terminal puts typing, including Escape, back in the program;
  the bar and its matches stay.
  Each terminal keeps its own query, and reopening selects it so typing replaces it. Search covers the screen and scrollback without replacing text selection.
- Find in files: `ctrl-f` (Cmd-F on macOS) runs `file.find` on the open file or plan
  (Preview or Source) when a terminal does not have the keyboard. Enter/Shift-Enter
  steps through matches and Escape closes the bar. Only the user can run `file.find`.

## Commands

The one way to change anything; keys, mods (`run(name, args)`), menus and you use the same list.

```sh
canopy find <words>          # the commands that match, with their arguments
canopy commands              # all of them as JSON: arguments, what each does, who may run it, its effect
canopy do pane.split:right
canopy do tab.new --name "fix login" --argv '["claude"]' --task "look at the login bug"
canopy ls                    # spaces, their tabs and terminals (helpers under their parent)
canopy status                # what's on screen: layout, focus, overlays, zoom, errors from files and mods
```

`canopy do` prints what the command made (`{ "space", "tab", "terminal" }`, `{ "pane", "terminal" }`)
or `{ "error": "..." }` and exits 1. An unknown argument name or a wrong type is an error that lists the
valid ones; it never falls back to the current target. **You never get a dialog**: pass every required
argument. An agent's `argv` must be an installed agent's command, or absent for a shell; the user and
mods may run any program.

What happens when an agent runs a command follows from its `who` and `effect` in `canopy commands`:

- `who` is `user`: refused. `orchestrator`: refused unless you are it.
- What acts on your own panes and terminals (yourself, what you opened or spawned) or on panes wired to
  you, what only opens something and what only changes the view runs at once.
- Anything else asks the user and waits: another's pane or terminal, reading it included, ending a wired
  terminal you did not spawn, text to a plain shell, a mod's own command, and changes that name no pane.
- A command that would fall back to the focused pane is refused: name the pane.

`agents.confirm` and `agents.allow` tune this. The rules guard agents from mistakes; they are not a
security boundary.

While a layout's terminal block has the keyboard, commands without a `pane` never act on its source
pane: split, close, zoom, go and swap fail there. Name the pane, or edit the layout.

## The person

`canopy config` prints every setting with its default and what it does. Settings live in `config.toml`
in the app home, grouped in sections (`[tile] gap = 4` is `tile.gap`), and apply when saved (except
`app.core`, read at startup). What's in it is about the user, never a look: that is the layout's.

- A fresh home gets a commented template listing every setting. A home from before config.toml has its
  settings.json and keys.json moved in once (kept as `*.json.migrated`).
- An invalid file keeps its last good values and raises an error toast with file:line:column; the
  `.error` file stays until a good reload. An unknown key is a warning toast and the rest applies.
- Where a layout sets a font, line height, scroll speed or theme, the layout wins over config.toml.
- `simulator.*`, `agents.allow` and `agents.confirm` decide what agents may do: only the user changes
  them. Suggest `simulator.risky_tools` only when the user asks for exactly that, and never install adb
  or scrcpy for them.
- `terminal.size`, `canvas.space_fill`, `canvas.random_pane_colors` and the `[brains.<name>]` tables are
  not in the Settings window; edit the file.

A `[brains.<name>]` table defines a brain for the orchestrator chat (`brain.active` picks one):

| Key | For | Meaning |
|---|---|---|
| `kind` | | `"cli"` (default) runs an installed agent, `"api"` an endpoint |
| `program`, `model`, `effort` | cli | a programs.json key (default: the profile's name); empty means the CLI's own default |
| `base_url`, `model` | api | both required. A host ending in `anthropic.com` speaks Anthropic Messages, any other OpenAI chat completions, local ones too (`http://localhost:11434/v1`) |
| `context_window` | api | tokens, 1000 to 10000000; decides when older turns are folded |

An API key is never in config.toml: the user sets it in the chat's + menu and it goes to the system keychain.

## Programs: `programs.json`

Every pane, agent and terminal carries `program`: its name, icon and tile,
from one table, so every mod shows the same, and the app's own toasts
("Kiro finished") use the same names. An agent's own report wins;
else the program the terminal runs (an interpreter shows what it runs:
`node .../vite` is Vite, `npx vitest` is Vitest); shells are `shell`,
anything unlisted is `program` with a color of its own. The built-in table
has 120 programs (agents, editors, runtimes, tools, databases, infra);
`programs.json` here adds to it or changes entries field by field:

```json
{ "programs": {
    "lazygit": { "name": "Git", "tile": "#f05032" },
    "mytool": { "name": "My Tool", "icon": "my-icons/mytool.svg", "tint": true,
                "tile": "#334155", "color": "#ffffff", "match": ["mytool-dev"] } },
  "shells": ["xonsh"], "interpreters": ["pipx"] }
```

- `icon`: a path in the home folder. `tint: true` for a one-color glyph
  (drawn in `color` on a tile, or the text color), false for a picture.
- `match`: other process names (or agents' `app` names) for the entry.
- `open`: an editor argv prefix, for example `["code"]`; the absolute file path is appended.
  `app`: its macOS application name, for example `"Visual Studio Code"`, checked and
  opened with `open -a` when its CLI is missing. Both fields merge entry by entry.
- `flags`: extra agent argv; see "Agent flags and note in `programs.json`" below.
  The top-level `note` and `{canopy}`, `{note}`, `{note_json}` placeholders
  supply per-session instructions without changing harness configuration.
- `run`: how to start it (`["cursor-agent"]`), for agents people start
  from a menu: `knownAgents()` lists the entries with one, and whether this
  machine (or another) has them installed. For example, override
  `"claude": { "run": ["my-claude"] }` or add
  `"claude-alt": { "name": "Claude (alt)", "icon": "icons/claude.svg", "run": ["my-claude-alt"] }`
  inside `programs`. Use programs or shell functions, not aliases (the launcher
  does not expand them). On macOS both checks and the menu launcher load login profiles before
  running the agent and leaves an interactive login shell when it ends.
  Codex starts as `codex --no-daemon`: a shared Codex daemon would make later
  sessions use the first terminal's identity and stop with it.
  On remote Unix machines, both the installed-agent check and launcher load
  that user's login/interactive shell for sh, bash, zsh, dash, ksh and fish, so
  its PATH includes shell-configured tools. Other shells keep the sh launcher.
  Local Linux launches keep interactive non-login shells. Local and remote checks
  include functions in bash and zsh; fish checks find executables only. Installation
  checks are cached for up to a minute; changing the commands checks again.
  Invalid JSON is reported in `programs.error` (a valid file has no error).
  A `model` that is not a list of arguments is left out and reported there too; the
  rest of the file still applies.
- `headless`: how the orchestrator's chat runs the agent without a terminal. It
  needs `format` ("claude-stream-json" or "codex-app-server", one parser each), `argv`,
  `approval` ("control-stdio" or "server-requests") and `models`; it may add `model`,
  `effort`, `resume` and `instructions` (argument groups where `{model}`, `{effort}`,
  `{session}` and `{instructions}` are replaced, added only when set), `efforts` (the
  effort names to offer), `model_notes` and `effort_notes` (what the chat's model menu says
  beside a model or an effort, as `{"<key>": {"text", "tone"?}}` with `tone` "plain",
  "info" or "warning"; a model note applies to a model whose id or name contains the key), `default_model`
  and `restrict` (`orchestrator`: argv that leaves the chat only its own two tools; `job`: argv for a memory
  job; `inherit` `{none, project, all}`: argv by `orchestrator.inherit`; `sandbox`: "read-only"). `models` is `{"source": "static", "list": [{"id", "name"}]}`
  or `{"source": "rpc", "args"?}` to ask the agent, started with `args` added. Today `claude` and `codex` have one.
- `helper_mode`: `{auto, ask, bypass}`, the argv added to a helper the chat's orchestrator starts, per
  `orchestrator.helper_mode`. `claude` and `codex` have one.
- It follows what runs in the terminal now (lazygit, nvim), else what it
  started with.

### Agent flags and note in `programs.json`

An agent entry's optional `skills` is its global skills folder (`~` is the home folder). On start Canopy writes this text as `<skills>/canopy/SKILL.md` for each installed agent that has one, only into its own `canopy` folder, and rewrites it when the text changes. Built in: Claude Code `~/.claude/skills`, Codex `~/.agents/skills`. `canopy skill remove` deletes it.

The built-in table supplies a top-level `note` string. A person's
`programs.json` replaces it when `note` is set, including an empty string.
An agent entry's `flags` are extra argv words appended to its `run` command;
they merge like `run`. `{canopy}` expands to the shell-quoted absolute app
binary, `{note}` to the plain note, and `{note_json}` to a JSON string literal
(also a valid TOML basic string). JSON-shaped flag words are expanded as JSON
so embedded quotes and newlines stay valid.

The note teaches `canopy send`, `canopy wait` and `canopy read`, `canopy wire` for peers,
and `canopy spawn` for helpers.
Claude gets the Canopy session plugin through `CLAUDE_CODE_PLUGIN_DIRS`,
which every local Canopy terminal sets, so any `claude` started there loads it.
Codex gets `-c developer_instructions={note_json}` and its hooks as `-c
hooks.<Event>=...` on sessions Canopy starts (menu, `canopy spawn`, resume).
Both harnesses get Wire hooks at session start and prompt submission, and a
shell hook that redirects recognized service launches to `hc run`. Codex runs
these hooks after the person trusts them in `/hooks`, or without review when
`agents.hook_trust = "bypass"`. The injected `developer_instructions` replaces
that setting for Canopy-started Codex sessions only.

Canopy never adds arguments to a command the person types, so every
subcommand (`claude rc`, `codex login`) runs unchanged. What reaches typed
agents travels in the terminal's environment: `VISUAL=canopy edit` and each
integrated entry's `terminal_env`. A typed `codex` therefore has the skill
but not Canopy's hooks. Remote terminals get none of this; Windows menu
launches omit the flags.

## Mods: `mods/<name>/`

```
~/.config/canopy/mods/<name>/
  main.js       the mod (required)
  mod.json    where it first appears: { "place": "right" | "left" | "top" | "bottom" | "none", "size": 320 }
  *.js, *.svg   more modules ("./ui.js"), its own icons
```

- `"pane": {"label": "Note", "icon": "mods/note/sticky-note.svg", "actions": []}`
  in `mod.json` declares kind `mod:<name>`. Each shown pane gets one copy with
  `props().pane` set to its id. Save props with `canvas.pane_set`; a string
  `props.text` is returned by `canopy pane read`. Actions declare
  `{icon, label, command, args}` and run with the pane selected, from its right-click
  menu (the panel header for a tab). `header` (true), `size` ([320, 240]) and `min`
  ([240, 120]) declare the pane's standard header, opening size and smallest resize, in
  world px at 100% zoom; an invalid size or min falls back to the defaults with a toast.
  `"dock": true` opens the pane as a tab in front of the canvas by default (every
  pane has Open as tab and Move to canvas, `canvas.pane_dock`); its copy runs while it is the
  active tab. The note mod sets `"header": false`; `changes` sets `"dock": true`. Every mod pane is entered with a double-click, and its content then gets the presses and the wheel until Escape. See https://krishnapthm.github.io/canopy/docs/layouts-and-mods/.
- `"focusable": true` in `mod.json` lets `pane.go` give a shown copy the keyboard.
  It gets `"focus"` from `nextCommand()`: focus your own handle then
  (`this.handle.focus()`) and handle keys with `on_key_down`. The copy gets `"focus"`
  again after a popup over it closes. Leave with `run("pane.go", {direction})`.
  Without this opt-in, navigation and clicks stay unchanged.
- `"runs_props": true` in `mod.json` marks a dialog whose props name the command it runs
  (`confirm`, `prompt`, `menu`, `picker`, `toast`, `space-new`, `worktree`). Only the user
  opens one or sets its props: `tab.new`, `pane.split`, `mod.open`, `canvas.pane_new`,
  `canvas.pane_set` and `layout.set` refuse an agent or script. Ask with your own reply
  instead. Set it on a mod of yours that runs a command from its props.

- The first time Canopy sees a folder, it docks one copy per `mod.json` into
  the shown layout (`"none"`: only where a layout or another mod puts it).
  After that, the layouts decide. Saving any file reloads every copy in place
  (not files the app writes: `jsconfig.json`, `.d.ts`, hidden ones,
  `node_modules`). The old build's tasks and timers stop: a loop ends at its
  next `cx` use. A broken save keeps the old version running and shows in
  `canopy status`; its top-level code has already run, so keep side effects
  on `globalThis` out of the module's top level.
- A copy starts the first time it shows, then stays alive while its block is in
  the layout, shown or not (a hidden column, the other child of a stack, a pane
  in another tab or behind a zoom): switching back finds it as it was. Its
  timers keep running while hidden, so poll gently. Another layout starts its
  mods fresh (pane mods belong to their tab and stay); a block removed or given
  another mod or props starts over. `<mod>.<command>` reaches shown copies only.
- Images and SVGs are referenced from `~/.config/canopy`:
  `image("mods/<name>/logo.svg")` (full color), `svg("mods/<name>/icon.svg")`
  (tinted with the text color). Saving an asset under `mods/` updates every
  mod showing it, including images that were missing or invalid on first load.
- The defaults are mods too, read them as examples: `toolbar`,
  `files`, `changes` (a mod pane that opens as a
  tab: `"dock": true` in its mod.json `pane`), `menu`, `prompt`, `confirm`,
  `help`, `toast`, `picker`, `peek`, and `pane` (an
  example pane header, not used by the default layouts), and `worktree`
  (git worktrees as spaces: a space's menu (right-click it in the spaces
  strip, or its card on Home) has New worktree,
  Open worktree (the repo's checkouts, filtered; one already shown is gone
  to) and Remove worktree open it as a dialog with props `{space, folder?,
  action: "new" | "open" | "remove"}` (the repo: folder, else where the
  space's first terminal is), or with `{branch, tab?, argv?}` to make one at once with
  that first tab; checkouts go to
  `~/.canopy/worktrees/<repo>/<branch>` on the space's machine, a constant
  at its top; older checkouts under `~/.herdr/worktrees` still list). Shipped mods
  are Canopy's; duplicate with `mod.clone` before editing.

### Check before you finish

```sh
canopy check ~/.config/canopy/mods/<name>
```

Loads the mod, renders it once, exits nonzero with the exact error. Run it
after every change. Never call a mod done without a passing check.

### A mod

```js
import { View, div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { exec, spaces, theme, run } from "canopy";

export default class Branches extends View {
  init(_props, cx) {
    this.branch = {};
    cx.timer.every(3000, (cx) => this.refresh(cx));
    this.refresh(cx);
  }

  refresh(cx) {
    cx.spawn(async (cx) => {
      for (const p of spaces()) {
        // on: a space on another machine runs git there.
        const r = await exec("git", ["branch", "--show-current"], { cwd: p.folder, on: p.machine });
        this.branch[p.id] = r.stdout.trim();
      }
      cx.notify();
    });
  }

  render(cx) {
    const t = theme();
    return v_flex().size_full().bg(t.surface).p(10).gap(4).text_size(13).children(
      spaces().map((p) =>
        h_flex().id(`b-${p.id}`).gap(8).hover((s) => s.bg(t.raised))
          .on_click(() => run("space.select", { id: p.id }))
          .child(div().text_color(p.active ? t.foreground : t.muted).child(p.name))
          .child(div().text_color(t.dim).child(this.branch[p.id] ?? ""))));
  }
}
```

Rules:
- `main.js` default-exports a class extending `View`. `init(props, cx)` runs
  once; `render(cx)` describes the UI and runs again after `cx.notify()` and
  whenever Canopy's live data changes (spaces, agents, terminals, focus,
  theme, shared state). Don't poll those.
- Module code runs once per source version and is shared by copies, even after all
  copies close. Keep instance state and host calls in constructor/init, not module
  scope. Each copy still gets its own instance, tasks and localStorage.
- **Never keep a `cx` and use it later.** Every callback gets its own:
  `on_click((event, cx) => …)`, `cx.spawn(async (cx) => …)`,
  `cx.timer.every(ms, (cx) => …)`.
- No `setTimeout`/`setInterval` (use `cx.timer`), no top-level `await` (use
  `cx.spawn` in `init`). Anything slow goes through `exec` or `fetch`.
- Size: put `.id("root").on_size_change((size, cx) => { this.size = size; cx.notify(); })`
  on the root `div()`, `h_flex()` or `v_flex()`. It reports `{width, height}`
  in logical pixels after the first layout and whenever the size changes,
  even with the pointer elsewhere. It does not change `props()`.
- Cleanup: an optional `async close(cx)` on the exported `View` gets one final
  call when its pane, tab, layout-owned slot or overlay goes, and on app quit.
  It is not called for a hidden copy or an inactive tab. Start cleanup inside
  `close()`; don't await work started earlier. Await cleanup directly,
  for example `async close(cx) { await exec("hc", ["kill", this.browser]); }`.
  Closing stays responsive: cleanup has at most 250 ms (shared across copies
  on quit), then unfinished tasks are cancelled. On quit, use `exec(...)` and
  `run("terminal.kill", { terminal: address })`: those go out before the event
  loop stops; other commands may not run. An `exec` already started keeps
  running; don't start new long-lived work in `close`. This is best-effort,
  not a guarantee after a crash or forced termination.
- Use `theme()` colors so the mod follows the user's theme.
- **Animate natively, never with a timer.** Every redraw of a mod redraws
  the whole window, so `cx.timer.every(90, () => cx.notify())` for a
  spinner costs real battery. Use `.frames(["⠋", "⠙", …], 90)` (shows
  each string in turn as the element's text), `svg(arc).spin(900)` (turns
  an icon once every 900 ms: a ring spinner, e.g.
  `mods/workspace-chrome/spinner.svg`), or `.loop("opacity", { from:
  0.4, to: 1, period: 1200 })` (also width, height, left, top), and
  `.transition(...)` for changes: they run without your script and stop
  when not shown. Timers are for data (a clock, a fetch), and only as often
  as what they show changes.

### UI

Chained builders with GPUI's snake_case names: `div()`, `h_flex()`,
`v_flex()`; `.size_full()`, `.flex_1()`, `.gap(n)`, `.p(n)`, `.px(n)`,
`.w(n)`, `.h(n)`, `.items_center()`, `.justify_between()`,
`.overflow_y_scrollbar()`; `.child("text")`, `.text_size(n)`, `.font_semibold()`,
`.truncate()`, `.text_color(c)`; `.bg(c)`, `.border(1)`, `.border_color(c)`,
`.rounded(n)`; `.id("unique")` then `.on_click(...)`, `.on_mouse_down("right", ...)`,
`.hover((s) => s.bg(c))`, `.on_scroll_wheel(...)`; keyboard: `this.h = cx.focus_handle()`
in init, `.track_focus(this.h).on_key_down((e, cx) => …)`, `this.h.focus()`.
`ScrollHandle` from `gpui-base` scrolls a plain `overflow_*_scroll()` or
`overflow_*_scrollbar()` area from code. Create `this.scroll = ScrollHandle.new()`
in `init`, attach `.track_scroll(this.scroll)`, then call
`this.scroll.scroll_to_item(index)` to reveal a zero-based direct child with
only the movement needed. Requests run once after layout; visible children stay put.
`.on_drop((event, cx) => …)` on a plain layout element receives external files as
`event.paths` (absolute paths).
`.on_hover((hovered, cx) => …)` reports pointer entry and exit on buttons
and other interactive controls too.
`.when(cond, (el) => …)`, `.children([...])`. Controls from `gpui-base`
(`Button`, `Checkbox`, `Switch`, `InputState` + `Input`) are unstyled: style
them. Text: `TextView.markdown(id, text)` renders markdown; `EditorState.new({
language, value, readonly, font_family: settings().font_family, syntax: {
keyword: theme()["syntax-keyword"], ... } })` + `Editor.new(state)` is a code view (readonly)
or editor with syntax highlighting, line numbers and folding. A viewer opens
beside the shell as a pane: `pane.split {direction, mod, props: { file }}`.
The full surface is in `gpui-kit.d.ts` next to this file.

### The `canopy` module

`canopy.d.ts` has every function with its behavior and limits. What it does not say:

- `focused().space`/`tab` describe the window. While a layout's terminal block has the keyboard, `pane`
  and `shown` are null and `terminal` and `cwd` describe that block: check `focused()?.pane` before
  offering pane controls.
- Use the shared `ui` pieces so a mod looks like the app. The app's own parts come from `"canopy-ui"`:
  `Name(text, selected)` (a long name that slides on hover), `Button(id, label, "outline"|"solid"|"ghost")`,
  `Segments(id, selected, labels, onPick(index))`, `ListRow(id, label, selected, icon, font)`,
  `ChoiceCard(id, label, selected)`, `Card()`, `Field()` around an input and `ScrollFade(id)`, a scroll
  area that fades at its edges.
- A window (`openOverlay({ kind: "window" })`) can hold a layout, terminals too. A terminal keeps its
  presses, so give it a mod block to drag by:
  `openOverlay({ kind: "window", key: "t7", width: 600, height: 400, layout: { type: "column", children: [{ type: "block", size: { px: 28 }, content: { mod: "my-titlebar" } }, { type: "block", content: { terminal: "t7" } }] } })`.
- Use `exec`, not `process.run`: it has the user's real environment.
- The files mod keeps its state in `shared("files.segment")` (`files`, `changes`, `comments`) and
  `shared("files.viewing")`.

Mods are trusted code: commands and network access (including `fetch`) are unrestricted.
Other built-ins: `localStorage` (per mod copy), `console.log`, `fetch`,
`import * as fs from "fs/promises"` (read in home, write under `~/.config/canopy`).

## herdr-core (`hc`)

`canopy --skill` prints the manual for driving this window;
`hc --skill` prints the manual for running and coordinating programs and agents,
including a small herdr-core skill you can install with the user's permission.
`canopy commands` lists app commands and arguments without needing an open window.

- `hc ls --json`, `hc read t3 --lines 50`, `hc run --json --cwd <dir> --label k=v -- <cmd>`,
  `hc label t3 k=v`, `hc wait t3`. `hc --help` for all. To message an
  agent use `canopy send t3 "text"`, which checks that you may; `hc send` skips the check.
  With no Canopy window open it reaches only your own parent.
- Other machines: `hc machine ls`; `hc run --on <machine> ...` starts a
  terminal there (`vps/t7`), `hc exec --on <machine> git status` runs one
  command there and prints exactly its output.

## Keep in mind

- One mod per idea. Don't edit `AGENTS.md` or the `.d.ts` files (the app rewrites them). Don't touch
  other mods unless the request needs it.
- Canopy never writes project or global `AGENTS.md` or `CLAUDE.md` files. A marked block
  (`<!-- canopy:begin -->` ... `<!-- canopy:end -->`) an earlier version left is the person's.
- Using the app rather than changing it (panes, wires, peers, helpers, plans, browser, simulators) is
  the `canopy` skill: `canopy --skill` prints it.
