# Quick Commands

Save the shell commands you run over and over and start them with one click.
There are two kinds.

- **Global commands** belong to you, not to a project. Think `caffeinate`,
  `claude remote-control` or a disk check like `df -h`. They run in your home
  folder, there is one of each, and they are the ones the macOS menu bar lists.
- **Space commands** belong to one project's [space](Spaces), the room for one
  project folder. Think `docker compose up`, `npm run dev` or `cargo test`.
  They run in that space's folder and live in a file inside it, so you can
  commit them and share them with the project.

Run either kind from the zap button in the window's top bar, beside the Usage
and Tile view buttons.

## The dropdown

Click the zap button to see your **Global** commands, a separator, then the
current space's own commands under the space's name. Each row has a dot, the
command's name and one **Start** or **Stop** button. Only that button runs or
stops a command. Hover a row to add **Open** and **Remove** over the end of its
name, the way a pane header shows its buttons. Long names fade out instead of
wrapping. Each section ends with **New command**.

The dot tells you how the command is doing.

| Dot | Meaning |
|---|---|
| Accent color, pulsing | Running. Hover the name for the run time, like `Running for 12 min`. |
| Red, with `exit 127` beside the name | The last run failed. Hover for the exit code. |
| Grey | Finished. Its shell is still open, so the output stays readable. |
| Faint | Never run. |

The run time counts from when Canopy started the command. It doesn't update
while the dropdown stays open.

A small dot on the zap button tells you about every command, in every space,
without opening anything. It is neutral while any command runs and red while
any run has failed. The Canopy icon in the macOS menu bar carries the same dot.
Choose where the running dot shows with `quick_commands.running_dot`. The red
dot always shows.

## Save and edit a command

Click **New command** in the section you want, enter a name like `compose up`
and a command like `docker compose up`, and press `Enter` in the **Command**
field. To change a command, click its name. The same editor opens, with
**Remove** next to **Cancel** and **Save**. **Remove**, here or on a hovered
row, is disabled while the command runs, and its tooltip says **Stop it first**.
Press `Esc` to close the dropdown.

A global command's editor also has **Start again when Canopy opens**. See
[Keep a command running](#keep-a-command-running).

## Run a command

Click **Start**. A global command runs in your home folder and a space command
in its space's folder. Each command has one terminal, so **Start** on a
finished command types it into the same shell again. If you left a half-typed
line at that shell's prompt, the command waits until you press Enter or clear
the line, then runs on its own line.

## See its output

Click **Open** on a row, or the toast a command raised.

- A **global command** opens over whatever you are looking at, like
  [peek](Commands#terminalpeek), without taking you anywhere. Keep it as a tab
  from there if you want it to stay.
- A **space command** opens as a pane on the canvas, in its space, and takes you
  there.

A command pane shows the command's name and a zap icon. Its helper bar offers
**Back to commands** to remove the pane and keep the terminal running, and
**Stop** to end the command and its shell. Closing the pane any other way, such
as `Cmd+W`, does the same as **Back to commands**. Only **Stop** ends a command.
A command that has never run has nothing to open yet. Hidden command terminals
are absent from **Go to**.

## When a command fails

A run fails when its command exits with an error, such as a typo
(`exit 127`, command not found) or a failing test run (`exit 1`). Canopy then

- shows an error toast, `<name> failed`, with the exit code and where it ran.
  Click it to see the output;
- turns the row's dot red and shows the exit code beside the name;
- puts a red dot on the zap button and on the menu bar icon;
- in the menu bar, tags a global command `failed`, and adds an
  `N failed in spaces` row for space commands that opens Canopy.

The red state stays until the command runs again or you stop it. A job you
interrupt with `Ctrl+C` (exit 130) or that is sent `SIGTERM` (exit 143) counts
as stopped, not failed.

A command that finishes cleanly while it has no pane shows a
`<name> finished` toast instead. Set `quick_commands.finish_toast` to `false`
to turn that one off. Canopy skips both toasts for runs that ended while the
app was closed. The dot still shows how they ended.

## Keep a command running

Commands run in herdr-core, the background process that runs Canopy's
terminals, not in the Canopy window.

- **Canopy quits or crashes.** Your commands keep running. When Canopy opens
  again it finds them by their [labels](Labels) and shows them as before.
- **herdr-core stops**, for example after a restart of your computer. Its
  commands stop with it.

For a global command you always want on, like `caffeinate -dims`, turn on
**Start again when Canopy opens** (`"restart": true` in the file). Each time
Canopy opens, it starts every such command that isn't running and shows one
`Restarted <names>` toast. Space commands can't do this, so a project you clone
never starts anything by itself.

## Stop a command

Click **Stop** in the dropdown, the menu bar or the pane's helper bar to end the
command and its shell.

## In the macOS menu bar

On macOS, the menu of the Canopy menu bar icon lists your **global** commands
under the usage meters. Space commands stay in the app, where their project is.
The menu only starts and stops commands and shows their status. Each row has the
dot (green and pulsing while running, red after a failure), the name, a muted
`running`, `done` or `failed` tag, and one **Start** or **Stop** button at the
right edge. Hover a row to see the run time or the exit code. To edit, remove or
open a command, use the dropdown in the app.

With two global commands or fewer, they sit in a **Quick commands** section of
the menu. With more, they move into a **Quick commands** submenu whose row says
how many failed or are running, like `1 failed` or `2 running`. Every row is
exactly as wide as the usage meters, so adding commands never widens the menu.
Change the limit, force one layout or hide the commands with the
[settings below](#settings). The buttons ask the app to run or stop a command,
so they work while the main (canvas) layout is shown.

## Settings

Set these in the `[quick_commands]` table of `config.toml`. The full list is in
the [Config Reference](Config-Reference#quick_commands).

| Key | Default | What it does |
|---|---|---|
| `menu_bar` | `"auto"` | `auto`, `section`, `submenu` or `off`. |
| `submenu_after` | `2` | With `auto`, the most commands listed directly before they move into a submenu. |
| `running_dot` | `"both"` | Where the "a command is running" dot shows: `both` (the zap button and the menu bar icon), `top_bar`, `menu_bar` or `off`. The red failure dot always shows. |
| `pulse` | `true` | Pulse the dot of a running command. |
| `finish_toast` | `true` | Toast when a command finishes cleanly out of view. |

## The files

Global commands live in `quick-commands.json` in your
[app home](Files-and-Folders), for example
`~/.config/canopy/quick-commands.json`. A space's commands live in
`.canopy/commands.json` inside the space's folder. Both have the same shape,
and you can edit either by hand.

```json
{
  "commands": [
    { "id": "awake", "name": "stay awake", "run": "caffeinate -dims", "restart": true },
    { "id": "disk", "name": "disk space", "run": "df -h / && du -sh ~/Library/Caches" },
    { "id": "rc", "name": "claude rc", "run": "claude remote-control" }
  ]
}
```

| Field | What it accepts |
|---|---|
| `id` | 1-32 lowercase letters, digits or dashes, unique in its file. The dropdown makes it from the name. |
| `name` | One line, 1-40 characters, unique in its file ignoring case. |
| `run` | One line, 1-1000 characters. |
| `restart` | Global commands only. `true` starts it whenever Canopy opens and it isn't running. |

Canopy reads the file again each time a command starts, so a change takes
effect on the next **Start**, from the dropdown or the menu bar. While a file
has an error, the dropdown shows it in that section, a toast names the file,
and none of that file's commands start.

Canopy has no schedule for repeating commands, so it does no work while you are
idle. To repeat something, put the loop in the command, like
`while true; do du -sh target; sleep 3600; done`.

## How it works

A command starts headless, as a terminal without a pane, with
`$SHELL -lic '( eval "$1" ); hc label "$HC_TERMINAL_ID" canopy.command.exit=$? ...; exec "$0" -li'`.
The login shell loads your aliases and startup files. The command runs in a
subshell, so an `exit` in it ends only the command, and a `cd` in it doesn't
move the shell left open. After the command ends, `hc label` records its exit
code on its own terminal, and the shell stays open so the output stays
readable. A rerun types the quoted command and the same `hc label` into that
shell. In fish, a child `fish -c` plays the subshell's part. The exit code reaches Canopy as a label change,
which is also what raises the toasts. Nothing polls. If `hc` isn't on your
shell's `PATH`, nothing is recorded and every run shows as done.

A command is running while a program other than the shell is in the
foreground.

Each command terminal carries these [labels](Labels), which the canvas, wiring
and **Go to** read.

| Label | Value |
|---|---|
| `canopy.command=<id>` | The saved command's ID. |
| `canopy.command.name=<name>` | The command's display name. |
| `canopy.command.scope=<global or space>` | Which kind it is. A terminal from before scopes has none and counts as global. |
| `canopy.command.space=<space id>` | Space commands only. The space it runs for. |
| `canopy.command.started=<ms>` | When Canopy last started the command, in milliseconds since 1970. It drives the run time. |
| `canopy.command.exit=<code>` | The last run's exit code, set when it ends and cleared when it starts again. |

## For agents

Start the user's quick commands only when asked. Run these from your own
terminal:

```sh
cat "${CANOPY_HOME:-$HOME/.config/canopy}/quick-commands.json"    # global commands
cat .canopy/commands.json                                       # this project's commands
canopy do quick-commands.run '{"name":"compose up","terminal":"'"$HC_TERMINAL_ID"'"}'
hc ls --json --label canopy.command.name="compose up"           # find its terminal
hc read <t> --lines 200                                         # its output
hc get <t> --json                                               # labels: canopy.command.exit is the last exit code
canopy do quick-commands.stop '{"name":"compose up"}'            # or: hc kill <t>
canopy do quick-commands.show '{"name":"compose up"}'            # show it to the user
```

`run`, `show` and `stop` take `name` or `id`, plus optional `space` or
`terminal` to pick the space (`terminal` uses that terminal's space; with
neither, the user's current space). The space's own commands are searched
first, then the global ones. Pass `"scope":"global"` or `"scope":"space"` to
search only one.

The reply `{"ok":true}` only means the message reached the app. Check
`hc ls --json` within a second for the terminal. If it is missing, starting
failed and the user got a toast. The mod commands work only while the main
(canvas) layout is shown.

## Limits

Quick commands are available in the main (canvas) layout and run on this
computer only. A remote space shows no commands of its own.

Quick command panes can't be wired. If you try, Canopy shows the toast
"Quick command panes can't be wired". Canopy also skips automatic wiring
for file, plan and browser panes opened from a quick command pane.

## Troubleshooting

- **A command shows failed right away.** Click **Open** to see what it printed. `exit 127` means the shell couldn't find the command.
- **A failed command never turns red.** `hc` isn't on the `PATH` of your login shell, so the exit code isn't recorded. Run `command -v hc` in a Canopy terminal.
- **A file has an error.** The dropdown shows it in that section and a toast names the file. Fix it by hand, then save from the dropdown again.
- **Start does nothing in a shell that is still open.** That shell holds a half-typed line. Open it, then press Enter or clear the line.
- **A space shows no commands of its own.** It is a remote space, or it has no folder.
- **The command fails to start.** Read the error toast for the reason.

## See also

- [Spaces](Spaces)
- [Toolbar and Helper Bar](Toolbar-and-Helper-Bar)
- [Files and Folders](Files-and-Folders)
- [Labels](Labels)
