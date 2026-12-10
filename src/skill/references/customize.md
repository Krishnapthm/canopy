# Settings, keys, layouts and agent setup

Everything here lives in the app home: `~/.config/canopy`, or `$CANOPY_HOME`
when set. Read `<app home>/AGENTS.md` first: it is the installed guide to
settings, layouts, keys, commands and mods for this exact version. Do not edit it
or the generated `.d.ts` files; the app rewrites them on start.

Make only the change asked for. Touch nothing else.

## Files and how they apply

| File | Decides | Applies |
|---|---|---|
| `config.toml` | preferences and shortcut overrides | live (except `app.core`) |
| `layouts/<name>.json` | the window, its blocks and theme | live |
| `programs.json` | agents and programs: run command, flags, note, skills folder | live |
| `mods/<name>/` | mods ([mods.md](mods.md)) | on save |

- An invalid file keeps the last good version and shows a toast with
  file:line:column; `canopy status` lists the error. Check it after every edit.
- An unknown settings key is a warning toast (with a close spelling) and the rest applies.
- `canopy config` prints every setting with its default and explanation.
- `canopy do app.theme --name canopy-vivid-dark` selects the default dark palette for the current layout.
  Use `canopy-vivid-light` for light or `canopy-dark` and `canopy-light` for the original colors.
- Shipped layouts and mods belong to Canopy: copy first with
  `canopy do layout.clone --name main` or `canopy do mod.clone --name toolbar`,
  then edit the copy.
- `app.settings {section: "shortcuts"}` opens searchable keys for the person.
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

## Agents in `programs.json`

An agent entry's `run` is its command. `flags` are extra arguments,
`env` supplies environment variables, and `skills` names its global
skills folder. A `session_plugin` entry provides hooks for the plugin
under the app home's `agents/canopy/`. Claude Code loads its skill from
that plugin. Codex discovers the skill in `~/.agents/skills/canopy/`.
`canopy skill remove` removes Canopy's marked skill files.

Typed agents in plain local zsh and fish terminals get the same flags through
generated shell functions; Canopy never edits the person's shell files.

## Instruction files

Canopy never writes project or global `AGENTS.md` or `CLAUDE.md` files. An old
marked block (`<!-- canopy:begin -->` ... `<!-- canopy:end -->`) in a project's
file is the person's: never add, edit or remove one unless they ask.
