# Quick Commands

Save the shell commands you run over and over, like `caffeinate`, `claude rc`,
`docker compose up` or `cd api && ls`. Run a saved command from the zap button
at the top right of the canvas. It starts in the folder of your current
[space](Spaces), the room for one project folder.

## The dropdown

Click the zap button to see every saved command in one list. Each row has a
dot, the command's name, an **Open in a pane** button and one **Start** or
**Stop** button. Only that button runs or stops a command. Long names fade out
instead of wrapping.

The dot is green and pulses slowly while the command runs, grey when it has
finished and its shell is still open, and hollow when it has never run. Hover a
row to see how long a running command has been going, like `Running for 12 min`.
The time counts from when Canopy started the command. It doesn't update while the
dropdown stays open. A command you start by typing into its pane's shell has no
start time yet.

The zap button's badge counts running commands across all spaces. It pulses
for about two seconds whenever the count changes, then stays steady.

## Save and edit a command

Click **New command**, enter a name like `compose up` and a command like
`docker compose up`, and press `Enter` in the **Command** field. To change a
command, click its name. The same editor opens, with **Remove** next to **Cancel**
and **Save**. **Remove** is disabled while the command runs, and its tooltip says
**Stop it first**. Press `Esc` to close the dropdown.

## Run a command

Click **Start** to run a command in your current [space](Spaces), the room for
one project folder. Each saved command has one terminal per space. If it is
already running in another space, its row shows that run, and **Stop** ends it.
Click **Start** once it's done to type the command into the same shell again.

## See its output

Click **Open in a pane** to give the command a pane on the canvas in its space.
The pane shows the command's name and a zap icon. Its helper bar offers
**Back to commands** to remove the pane and keep the terminal running, and
**Stop** to end the command and its shell. Closing the pane any other way, such
as `Cmd+W`, does the same as **Back to commands**. Only **Stop** ends a command.
A command that has never run has nothing to open yet. Hidden command terminals
are absent from **Go to**.

If a command finishes while it has no pane, Canopy shows a `<name> finished`
toast with the space name. Click it to see the output. Canopy skips the toast
for commands that finished while the app was closed. Set
`quick_commands.finish_toast` to `false` to turn it off.

## Stop a command

Click **Stop** in the dropdown, the menu bar or the pane's helper bar to end the
command and its shell.

## In the macOS menu bar

On macOS the Canopy icon in the menu bar lists your saved commands under the
usage meters. The menu only starts and stops commands and shows their status.
Each row has the dot, the name, a `running` or `done` tag in the same muted style
as the **Refresh** tag, and one **Start** or **Stop** button at the right edge.
Hover a row to see the run time. To edit, remove or open a command in a pane,
use the dropdown in the app.

With two saved commands or fewer, they sit in a **Quick commands** section of the
menu. With more, they move into a **Quick commands** submenu that says how many are
running. Change the limit, force one layout or hide the commands with the
[settings below](#settings). The buttons ask the app to run or stop a command, so
they work while the main (canvas) layout is shown, and do nothing while it is not.

## Settings

Set these in the `[quick_commands]` table of `config.toml`. The full list is in
the [Config Reference](Config-Reference#quick_commands).

| Key | Default | What it does |
|---|---|---|
| `menu_bar` | `"auto"` | `auto`, `section`, `submenu` or `off`. |
| `submenu_after` | `2` | With `auto`, the most commands listed directly before they move into a submenu. |
| `pulse` | `true` | Pulse the dot of a running command. |
| `finish_toast` | `true` | Toast when a command finishes out of view. |

## How it works

A command starts headless, as a terminal without a pane. herdr-core, the
process that runs Canopy's terminals, keeps it running if you close the
Canopy window or the app crashes. When Canopy opens again, the terminal
appears under **Running**.

Canopy starts your login shell with
`$SHELL -lic 'eval "$1"; exec "$0" -li'` so aliases and shell startup files
work. The shell stays open after the command ends, keeping its output
readable. A command is running while a program other than the shell is in
the foreground and done once the shell is back. Canopy shows no exit code.
A command that fails also shows as done. Read its output to see what happened.

Each command terminal carries four [labels](Labels) that the canvas,
wiring and **Go to** read:

| Label | Value |
|---|---|
| `canopy.command=<id>` | The saved command's ID. |
| `canopy.command.name=<name>` | The command's display name. |
| `canopy.command.space=<space id>` | The ID of the space it runs for. |
| `canopy.command.started=<ms>` | When Canopy last started the command, in milliseconds since 1970. It drives the run time. |

### Edit the saved file

You can edit `quick-commands.json` in your [app home](Files-and-Folders),
for example `~/.config/canopy/quick-commands.json`.

```json
{
  "commands": [
    { "id": "api", "name": "compose up", "run": "docker compose up" }
  ]
}
```

| Field | What it accepts |
|---|---|
| `id` | 1-32 lowercase letters, digits or dashes. The dropdown makes it from the name. |
| `name` | One line, 1-40 characters, unique ignoring case. |
| `run` | One line, 1-1000 characters. |

## For agents

Start the person's quick commands only when asked. Run these from your own
terminal:

```sh
cat "${CANOPY_HOME:-$HOME/.config/canopy}/quick-commands.json"     # the saved commands
canopy do quick-commands.run '{"name":"compose up","terminal":"'"$HC_TERMINAL_ID"'"}'
hc ls --json                                                     # find it by the canopy.command.name label
hc read <t> --lines 200                                          # its output
canopy do quick-commands.stop '{"name":"compose up"}'             # or: hc kill <t>
canopy do quick-commands.show '{"name":"compose up"}'             # give it a pane for the person
```

`run` takes `name` or `id`, plus optional `space` or `terminal`. Pass
`terminal` to use that terminal's space. If you omit both `space` and
`terminal`, Canopy uses the person's current space.

The reply `{"ok":true}` only means the message reached the app. Check
`hc ls --json` within a second for the terminal. If it is missing, starting
failed and the person got a toast. The mod commands work only while the
main (canvas) layout is shown.

## Limits

Quick commands are available in the main (canvas) layout and run on this
computer only.

Quick command panes can't be wired. If you try, Canopy shows the toast
"Quick command panes can't be wired". Canopy also skips automatic wiring
for file, plan and browser panes opened from a quick command pane.

## Troubleshooting

- **A command shows done right away.** It exited. Click **Open in a pane** to see what it printed.
- **The file has an error.** Canopy shows an error toast and details in the dropdown. Fix `quick-commands.json` by hand to save from the dropdown again.
- **Canopy refuses to run a command in a remote space.** The toast says "Quick commands run on this computer only". Switch to a space on this computer and run it there.
- **The command fails to start.** Read the error toast for the reason.

## See also

- [Spaces](Spaces)
- [Toolbar and Helper Bar](Toolbar-and-Helper-Bar)
- [Files and Folders](Files-and-Folders)
- [Labels](Labels)
