# Settings, keys, layouts and agent setup

Everything here lives in the app home: `~/.config/canopy`, or `$CANOPY_HOME`
when set. Read `<app home>/AGENTS.md` first: it is the installed guide to
settings, layouts, keys, commands and mods for this exact version. Do not edit it
or the generated `.d.ts` files; the app rewrites them on start.

Make only the change asked for. Touch nothing else.

## Propose the change

Propose it instead of editing files: the user sees each old and new value or diff and applies all or nothing.

```sh
canopy do app.propose '{"title":"Roomier canvas","why":"You asked for more space.","changes":[
  {"set":"canvas.gap","value":32},
  {"key":"cmd-j","command":"canvas.fit"},
  {"file":"themes/dusk.json","text":"<the whole file>"}]}'
```

- A change is `{set, value}` (`null` puts the default back), `{key, command, args?, section?}` (`""` unbinds,
  `null` puts the shipped key back), `{file, text}` or `{file, delete: true}` under `themes/`, `layouts/`,
  `drawings/` or `mods/<name>/`. At most 20 changes, 256 KB in all. `text` is the whole new file.
- A proposal with a problem comes back with all of them and the user sees nothing: fix and propose again.
- The reply waits for the answer: `{applied: true, undo}` or a no. `canopy do app.propose_undo --id <undo>` takes it back
  while nothing was edited since. "Changed since this was proposed" means read the file again and propose again.
- `agents.propose = false` turns proposals off: then tell the user what to change.

## Files and how they apply

| File | Decides | Applies |
|---|---|---|
| `config.toml` | preferences and shortcut overrides | live (except `app.core`) |
| `layouts/<name>.json` | the window, its blocks and theme | live |
| `drawings/<name>.json` | artwork on the canvas, under the panes | live |
| `programs.json` | agents and programs: run command, flags, note, skills folder | live |
| `mods/<name>/` | mods ([mods.md](mods.md)) | on save |

- An invalid file keeps the last good version and shows a toast with
  file:line:column; `canopy status` lists the error. Check it after every edit.
- An unknown settings key is a warning toast (with a close spelling) and the rest applies.
- `canopy config` prints every setting with its default and explanation.
- `canopy do app.theme --name canopy-dark` selects the default dark palette for the current layout.
  Use `canopy-light` for light.
- Shipped layouts and mods are Canopy's: copy first with
  `canopy do layout.clone --name docked` or `canopy do mod.clone --name toolbar`,
  then edit the copy.
- `app.settings {section: "shortcuts"}` opens searchable keys for the user.
- `app.quit` exits Canopy while the core keeps terminals and agents running. On macOS,
  Canopy shows a menu bar icon while it is open.
  `app.run_in_background` (off by default) keeps a Dock tile after Quit while terminals run; its menu has **Open Canopy** and **Quit Completely** (stops the core, asks first).
- If a layout edit locks the user out, `ctrl-alt-shift-escape` restores the
  default layout and sets the previous layout aside.

### Settings and keys in config.toml

Set values under their sections. Saved key bindings override the shipped defaults, and an empty action unbinds that key.

```toml
[pane.header]
buttons = "always"

[terminal]
copy_on_select = true

[keys.global]
"ctrl-shift-t" = "tab.new"
"alt-1" = ""

[keys.terminal]
"ctrl-shift-c" = "terminal.copy"

[keys."mod:my-timer"]
"space" = "my-timer.toggle"

[keys.canvas-mode]
"x" = "canvas.expand"
```

An action is a command (`name`, or `name:value` for its first argument), a table
`{ command = "canvas.new", args = { like = true } }`, `send:<text>` (types into the terminal),
`<mod>.<command>` (delivered to that mod's `nextCommand()`), or `terminal`. Do not
bind plain ctrl+letters programs rely on (ctrl+c, ctrl+d, ctrl+r, ...) unless asked.

## Drawings

A drawing is data: a canvas color and layers in canvas px, back to front. Propose it with its setting, so the user approves both at once:

```sh
canopy do app.propose '{"title":"Cutting mat","why":"You asked for one.","changes":[
  {"file":"drawings/my-mat.json","text":"{\"color\":\"#1d6350\",\"wires\":\"#bfe6d2\",\"layers\":[{\"kind\":\"grid\",\"every\":40,\"color\":\"#d9f0e2\",\"opacity\":0.2}]}"},
  {"set":"canvas.drawing","value":"my-mat"}]}'
```

The orchestrator runs `canvas.draw {drawing, name?, space?, replace?}` instead, which checks, saves and shows it.

- A scene or picture always takes `size`, such as `[1600, 1000]`: the sheet is scaled to cover the whole canvas
  (`canvas.drawing_moves`: it then moves with the panes, or stays still). Compose it edge to edge from `0, 0`; the rim may crop. A pattern takes no `size` and `every` on each layer, and moves with the canvas.
- Layers: `grid {every, color, width}`, `dots {every, color, radius}`, `line {from, to, color, width, dash}`,
  `rect {at, size, radius, fill, stroke, width}`, `ellipse {at: center, radius, fill, stroke, width}`,
  `path {d: SVG path data, at, scale, fill, stroke, width, dash}`, `text {at, text, color, size, align, bold}`,
  `image {file, fit: fill|contain|tile}` (the file sits in `drawings/`).
- Every layer takes `opacity`; every one but `image` takes `every: n` or `[x, y]`, which repeats it over the whole canvas.
- Colors are `#rrggbb[aa]` or a theme color (`foreground`, `muted-foreground`), which follows light and dark.
- Keep it quiet: it sits behind text. Lines at opacity 0.05 to 0.4 read well.
- At most 256 KB, 200 layers and 20,000 path points. Shipped names (`crosses`, `graph`, `charcoal-mat`,
  `cutting-mat`, `blueprint`, `drafting-paper`) are taken: set `canvas.drawing` to one to use it.

## Agents in `programs.json`

An agent entry's `run` is its command. `skills` names its global skills
folder. `terminal_env` sets variables in every local Canopy terminal, so the
agent finds Canopy however it starts (`{plugin}` is the session bundle under
the app home's `agents/canopy/`, `{env:NAME}` the inherited value). `hooks` is
Canopy's hook table and `hook_format` says how the harness takes it:
`claude-plugin` (the session bundle) or `codex-config` (`-c` arguments).
`flags`, `launch_settings`, `env` and `trust_bypass` apply only to sessions
Canopy starts itself, never to a typed command. Claude Code loads its skill
from the plugin; Codex discovers it in `~/.agents/skills/canopy/`.
`canopy skill remove` removes Canopy's marked skill files.

## Instruction files

Canopy never writes project or global `AGENTS.md` or `CLAUDE.md` files. An old
marked block (`<!-- canopy:begin -->` ... `<!-- canopy:end -->`) in a project's
file is the user's: never add, edit or remove one unless they ask.
