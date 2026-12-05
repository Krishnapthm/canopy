# Quick Commands

Save the shell commands you run over and over, like `caffeinate`, `claude rc`,
`docker compose up` or `cd api && ls`. Run a saved command from the zap button
at the top right of the canvas. It starts in the folder of your current
[space](Spaces), the room for one project folder.

## Save a command

Click the zap button, then **New command**. Enter a name like `compose up`
and a command like `docker compose up`. Press `Enter` in the **Command** field
to save it. It appears under **Saved**, where each command has **Pin** or
**Unpin**, **Edit** and **Remove**. If a command has an open terminal,
**Remove** is disabled and its tooltip says **Stop it first**. Press `Esc`
to close the dropdown.

## Run a command

Click a name under **Saved** to run it in the current space. Each saved
command has one terminal per space. Run it again while it's running to show
its output. Run it again once it's done to type the command into the same
shell.

The zap button's badge counts running commands across all spaces. It pulses
for about two seconds whenever the count changes, then stays steady.

## See its output

Under **Running**, the dropdown lists every command terminal still open
across all spaces, including shells whose commands are done. Each row has
**Show output** (eye) and **Stop** (square). A tag names the space if it
differs from the current one, or says **closed space** if it has closed.

Click **Show output** to give the command a pane on the canvas in its space.
The pane shows the command's name and a zap icon. Its helper bar offers
**Back to commands** to remove the pane and keep the terminal running,
and **Stop** to end the command and its shell. Hidden command terminals are
absent from **Go to**.

If a command finishes while it has no pane, Canopy shows
a `<name> finished` toast with the space name. Click it to see the output.
Canopy skips the toast for commands that finished while the app was closed.

## Pin a command

Click **Pin** next to a saved command to put its chip before the zap button
in the floating pill. Click the chip to run the command or see its output
if it's already running. The chip's dot uses the accent color when the
command is running in the current space and is dim when it's done and the
shell is still open. Click **Unpin** to remove the chip. Drag the pill like
the [toolbar](Toolbar-and-Helper-Bar) to move it.

## Stop a command

Click **Stop** in the dropdown or the pane's helper bar to end the command
and its shell. The terminal disappears from **Running**.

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

Each command terminal carries three [labels](Labels) that the canvas,
wiring and **Go to** read:

| Label | Value |
|---|---|
| `canopy.command=<id>` | The saved command's ID. |
| `canopy.command.name=<name>` | The command's display name. |
| `canopy.command.space=<space id>` | The ID of the space it runs for. |

### Edit the saved file

You can edit `quick-commands.json` in your [app home](Files-and-Folders),
for example `~/.config/canopy/quick-commands.json`.

```json
{
  "commands": [
    { "id": "api", "name": "compose up", "run": "docker compose up", "pinned": true }
  ]
}
```

| Field | What it accepts |
|---|---|
| `id` | 1-32 lowercase letters, digits or dashes. The dropdown makes it from the name. |
| `name` | One line, 1-40 characters, unique ignoring case. |
| `run` | One line, 1-1000 characters. |
| `pinned` | Optional boolean. |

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

- **A command shows done right away.** It exited. Click **Show output** to see what it printed.
- **The file has an error.** Canopy shows an error toast and details in the dropdown. Fix `quick-commands.json` by hand to save from the dropdown again.
- **Canopy refuses to run a command in a remote space.** The toast says "Quick commands run on this computer only". Switch to a space on this computer and run it there.
- **The command fails to start.** Read the error toast for the reason.

## See also

- [Spaces](Spaces)
- [Toolbar and Helper Bar](Toolbar-and-Helper-Bar)
- [Files and Folders](Files-and-Folders)
- [Labels](Labels)
