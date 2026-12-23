# CLI

The `canopy` command opens the app and lets you (or an agent) inspect and drive the running window from a terminal. Most subcommands talk to the window that is already open. Agents use `canopy wire`, `canopy pane` and `canopy spawn` the most.

| Command | What it does |
|---|---|
| `canopy` | Opens the window, or brings the running window to the front. |
| `canopy ls` | Prints the open window's spaces, tabs and terminals as JSON. |
| `canopy do <command> [args]` | Runs an app command. See [Commands](Commands). |
| `canopy commands` | Prints app commands, their arguments and descriptions as JSON, without an open window. `--tools` prints the tool list an [API brain](Brains#api-brains) gives its model. |
| `canopy status` | Prints what the window shows and any errors as JSON. |
| `canopy shot [file.png]` | Saves the last window frame as a PNG and prints its path. The default is `canopy-shot.png`. |
| `canopy hook <event>` | Used by agent session hooks. |
| `canopy notify "<text>"` | Sends a short note (15 words or fewer) from the calling agent to the person. See [Notifications](Notifications). |
| `canopy wire` | Lists your wired peers and panes. See [Wiring](Wiring). |
| `canopy pane <verb> [args]` | Controls canvas panes. See [Agent Pane Commands](Agent-Pane-Commands). |
| `canopy pane new plan <path>` | Opens a Markdown plan in the Files panel. See [File and Note Panes](File-and-Note-Panes#plan-previews). |
| `canopy visual ls [<name>]` | Lists the visuals here, or one visual's versions. See [Visuals](Visuals). |
| `canopy visual show <name> [<version>]` | Shows a visual (latest, or `v3`) in its pane, wired to the calling agent. |
| `canopy visual check <name>` | Says whether a visual's working file draws, and why not. Exits 1 when it does not. |
| `canopy visual restore <name> <version>` | Makes an older version the latest again, keeping history. |
| `canopy pane list [--group <name>] [--lines <n>]` | Lists every pane with its status and recent output. See [Orchestrator](Orchestrator). |
| `canopy group set <pane> <name>` / `canopy group tile <name>` | Puts a pane in a group (empty name clears), or tiles one group. See [Orchestrator](Orchestrator#groups). |
| `canopy orchestrator set <terminal>` / `canopy orchestrator clear` | You pick the one orchestrator agent. |
| `canopy changes <terminal>` | Prints everything changed, by anyone, in the git repository the terminal was started in, since it started. Read only, cut at 60 kB. |
| `canopy agent stop <terminal>` | Ends an agent you started (the orchestrator: any). |
| `canopy config get <key>` / `canopy config set <key> <value>` | Reads or writes one `config.toml` setting. The orchestrator and you only. |
| `canopy send <terminal> <text>` / `canopy wait <terminal>` / `canopy read <terminal>` | Messages, waits on or reads an agent after a permission check, then runs the matching `hc` command. |
| `canopy spawn <program> --name <n> [--model <m>] [--device sim[:<udid>]\|browser[:<url>]] [-- <message>]` | Starts a helper agent, with its own leased device when `--device` is given. See [Sub-Agents](Sub-Agents) and [Verification](Verification). |
| `canopy pane lease <pane>` / `canopy pane release <pane>` | Holds a simulator or browser pane so other agents cannot drive it, and gives it back. See [Verification](Verification). |
| `canopy verify report --check <name> --pass [--shot <png>]... [--steps "<repro>"]` | A helper reports a check with evidence to the orchestrator chat; `--fail` instead of `--pass` reports a failure. See [Verification](Verification). |
| `canopy edit <file>` | The editor agents open (`$VISUAL`): Markdown in the Files panel, anything else in your editor. |
| `canopy check <mod folder>` | Loads a mod once and reports errors. |
| `canopy memory <verb>` | Reads and edits the local memory files: `list`, `search <terms>`, `read <file>`, `edit <file>`, `forget <text-or-file>`, `remember [--project <name>] <text>`, `review [accept\|reject <n>]`, `promote <scratch file>`, `boot [--project <name>]`. Needs no open window. See [Memory](Memory). |
| `canopy config` | Prints settings defaults and explanations. |
| `canopy --skill` | Prints the Canopy skill. |
| `canopy skill remove` | Removes the skill Canopy installed. See [Agent Setup](Agent-Setup). |
| `canopy ping` | Exits 0 when the window knows the calling terminal, even if it is parked. Exits 3 if the window or terminal is unavailable, and says why on stderr: not in a Canopy terminal, terminal id not proven, window not running, or the window does not show this terminal. |
| `canopy update [--check]` | Installs the newest release, or with `--check` only says whether there is one. See [Updating](Updating). |
| `canopy --version` (`-V`) | Prints the version and the commit it was built from. A build from a source archive has no commit. |
| `canopy --help` | Prints CLI help. |

`status` includes `memory` with `mb` and `peak_mb`, whole MiB for the app process. On macOS these are physical footprint and its lifetime peak; on Linux they are resident memory and its high-water mark. The field is `null` when unavailable. It excludes the core and terminal processes.

## Examples

Open the app before using `ls`, `status`, `shot` or `do`.

An older `canopy` on your `PATH` can talk to a newer window. When the version or commit differ, the command prints a line on stderr and the window shows one toast. Reinstall or restart so both match.

```sh
canopy ls                       # inspect spaces, tabs and terminals
canopy status                   # inspect the window and errors
canopy shot window.png           # save a window screenshot
canopy commands                 # list app commands and arguments
```

Pass `do` arguments as `--arg value` pairs or one JSON object.
Values that parse as JSON numbers, booleans, arrays or objects keep those types.

```sh
canopy do canvas.arrange --layout row
canopy do canvas.arrange '{"layout":"row"}'
```

Every Canopy terminal sets `VISUAL=canopy edit`, so `canopy edit <file>` is the editor agents open there. An existing Markdown file outside the temp folder opens in the Files panel and the command waits for **Done** (see [Agent Setup](Agent-Setup#edit-a-plan-in-canopy)). Any other file opens in your own editor: the `VISUAL` you had before Canopy, then `EDITOR`, then the first of `vi` and `nano` that is installed. `code` and `subl` get their wait flag so the agent waits until you close the file. When Canopy starts from the Dock, it reads `VISUAL` and `EDITOR` from your login shell.
