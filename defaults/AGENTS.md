# Customize Canopy

Canopy redraws the window when you save a layout, mod, key binding, or setting.
Work in this app home, which Canopy selects with `HERDR_APP_HOME` or its platform
default. Canopy writes this guide and the type declarations on startup.

- `canopy ping` checks whether this terminal can reach the window. Use
  `canopy status` after saving. An invalid edit can leave the previous version running.
- `canopy config` describes settings for this version. `canopy commands` lists app
  actions and their arguments. `canopy --help` lists CLI commands. `hc --help`
  covers core terminals and their processes.
- `herdr.d.ts` and `gpui-kit.d.ts` describe the installed mod API. Read a shipped
  example in `mods/`: `note` for pane state, `confirm` for a dialog, `menu` for
  context menus, and `toast` for notifications.

## Layouts

Clone the layout before changing it. Canopy restores its shipped files on
startup and saves edits as personal copies.

```sh
canopy do layout.clone --name classic --as my-layout
canopy do mod.clone --name files --as my-files
```

Cloning a layout switches to it and keeps its mod references. To use a cloned
mod, set `content.mod` to the clone's name. Leave `layouts/.state/` to Canopy.
Explicit layout edits win over saved clicks for the changed fields.

Use the JSON files in `layouts/` as examples. A layout is a tree. A `row` or
`column` arranges children. A `stack` shows the child named by `active` and
can declare a `header` mod or use the built-in `tabs` header. A `block` can
show a mod, a terminal address, the current tab, or the focused agent.

```json
{
  "id": "side",
  "type": "column",
  "size": { "px": 240 },
  "children": [
    { "id": "spaces", "type": "block", "content": { "mod": "spaces" } },
    { "id": "agents", "type": "block", "content": { "mod": "agents" } }
  ]
}
```

Use unique node IDs. Use `size.weight` to divide space left by fixed siblings.
A layout's look inherits from the nearest node and falls back to settings.
Theme picks override the layout and settings. In a `floating` block, use
`placement()` to choose the orientation and mirror a right-edge drawer.

A custom `terminal_menu` replaces the whole terminal menu. Act on its
`props().target` because the right-clicked terminal may differ from the
focused one. Omit pane actions if the target is a layout terminal block
without a model pane. A root `toast` names the mod that draws notifications.
Start from the shipped `toast` if you replace it.

## Mods

Mods are trusted code with access to programs, files, and the network. Review
those uses before installing a mod from someone else. Ask before replacing
an existing shortcut, and install under a separate name if a file already exists.

- Export a class extending `View` from `mods/<name>/main.js`. It builds native
  elements with `gpui-kit` and `gpui-base`. Use the shared `ui` elements for
  controls and `herdr` for data and app actions.
- For a canvas pane, declare `pane` and its helper bar actions in `mod.json`.
  Copy `mods/note/mod.json` for the shape. The app draws the shared bar.
- Let render read live state. Start work outside render, stop it when it is no
  longer needed, and keep the mod idle when there is nothing to do. A hidden
  copy can remain alive. Use the context that started a task when notifying
  its view. Keep module initialization free of side effects.
- Show user-visible errors in a toast. Use a jump action when there is a
  relevant target. Show routine results in place and render agent output as text.

From the app home:

```sh
canopy check mods/my-note
canopy pane new mod:my-note
```

`canopy check` finds load and initial render errors. Inspect the changed pane in
the app as well, especially interactions, deferred content, and async states.
Use `canopy shot` to inspect the window and `canopy status` to find reload errors.

For guides and examples, see the
[Layouts and Mods wiki page](https://github.com/Krishnapthm/canopy/wiki/Layouts-and-Mods).
