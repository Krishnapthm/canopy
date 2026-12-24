# Files and Folders

The app home holds Canopy's settings and saved files.

## App home

The default is `~/.config/canopy` on every operating system, including macOS and Windows.
A nonempty `XDG_CONFIG_HOME` changes this to `$XDG_CONFIG_HOME/canopy`.
A nonempty `CANOPY_HOME` selects the app home directly and takes precedence. `HERDR_APP_HOME`, its older name, still works when `CANOPY_HOME` is unset.

See [Security and Privacy](Security-and-Privacy) for sensitive data and access to these files.

## What Canopy keeps

Paths below are relative to the app home.

| Path | Contents |
|---|---|
| `config.toml` | Your preferences and shortcut overrides. See [Settings and Themes](Settings-and-Themes) and [Keys and Mouse](Keys-and-Mouse). |
| `layouts/<name>.json` | Window layouts. See [Layouts and Mods](Layouts-and-Mods). |
| `layouts/.state/` | Saved layout adjustments. |
| `mods/<name>/` | Mod code. See [Layouts and Mods](Layouts-and-Mods). |
| `programs.json` | Program definitions that override the built-in table. See [Agents](Agents). |
| `quick-commands.json` | Your global quick commands. A space's own live in `.canopy/commands.json` in its folder. See [Quick Commands](Quick-Commands). |
| `canvas.json` | Saved canvas data. See [Panes](Panes). |
| `comments/` | Saved comment sets and their image stills. See [Comments](Comments). |
| `shared.json` | State shared between mods. |
| `data/<name>/` | A mod's saved data. |
| `memory/` | The orchestrator's memory: profile, project cards, notes, journal. Plain Markdown, safe to edit. See [Memory](Memory). |
| `orchestrator/` | Your instructions for the orchestrator: `rules.md` and `instructions/`. Created when you pick **Edit instructions**. See [Orchestrator Instructions](Orchestrator-Instructions). |
| `chat-attachments/` | Pictures you pasted into the orchestrator's input. Canopy does not delete them. See [Attach files](Orchestrator#attach-files). |
| `traces/` | The orchestrator's local traces, when `trace.enabled = true`. See [Traces and Evals](Traces-and-Evals). |
| `mlflow/` | The store `scripts/trace-view` makes to show traces in MLflow. Safe to delete. |
| `view.json` | This screen's focus, zoom and recent spaces. |
| `windows.json` | Positions of mod windows and which ones stay open. |
| `browser/<pane>.png` | The last browser pane snapshot, kept between runs. |
| `AGENTS.md`, `canopy.d.ts`, `gpui-kit.d.ts` | The installed guide and API types. |

Each machine keeps its spaces, tabs and splits in its core's `herdr-app` document, outside the app home.
See [herdr-core](herdr-core) for terminal data.

## Temporary files

`<temp>` means the operating system's temporary folder.

- `<temp>/canopy/` holds image quote crops and pane screenshots.
- `<temp>/canopy/sim-chrome/` holds cached simulator bezel images.

## Environment variables

- `CANOPY_HOME`: Selects the app home directly, before `XDG_CONFIG_HOME`. `HERDR_APP_HOME` is the older name.
- `CANOPY_LOG`: A log filter for the app, such as `debug` or `canopy=trace`. `HERDR_APP_LOG` is the older name.
- `CANOPY_NO_SOUND`: Set it to keep Canopy silent, as the dev window and tests do. `HERDR_APP_NO_SOUND` is the older name.
- `CANOPY_SKILL_HOME`: Replaces `~` when Canopy resolves agent skill folders. See [Agent Setup](Agent-Setup).
- `HC_TERMINAL_ID`: Your core terminal address, used to identify the caller for automatic pane wiring.
