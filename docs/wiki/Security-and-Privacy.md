# Security and privacy

Mods have your access, and Canopy does not encrypt the app home.

## Mods have your access

- A mod runs JavaScript inside Canopy. It can read files, fetch URLs and run programs with your environment.
- Mods can write outside the app home and run programs on connected machines.
- Canopy does not ask permission for each program or network request.

Read a mod before installing it. Treat it like a shell script you run yourself.
Check the mods a layout loads too.

## Dialogs are the user's

A click in a dialog runs a command as you, not as the agent that asked for it. So an agent or a script cannot open a shipped dialog that takes its command from its props (`confirm`, `prompt`, `menu`, `picker`, `toast`, `space-new`, `worktree`) or set its props. Otherwise it could draw its own "Continue?" button over any command. A mod of yours that does the same says so with [`runs_props`](Layouts-and-Mods#dialogs-that-run-their-props).

## What stays on disk

The app home holds settings and mod data without encryption. See [Files and Folders](Files-and-Folders) for the file list.

Browser panes keep cookies and site data on disk in a WebKit store tied to this Canopy home on macOS 14 and later. Canopy deletes the store at quit by default. See [Cookies and site data](Browser-Pane#cookies-and-site-data).

Canopy exposes a local control socket in the app home so agents can inspect and drive the window.
Treat access to that socket as access to the window and its commands.
The socket reads one request line of at most 8 MiB, and a client has 5 seconds in total to finish sending it, however slowly it sends (a byte at a time does not extend the time). A longer, stalled or slow request gets an error reply and the connection closes.

## Installing and signing

The release installer downloads Canopy from GitHub Releases and checks its SHA-256 checksum against `SHA256SUMS` before unpacking it.
A checksum from the same release detects a damaged download. It is not an independent signature.

Unsigned macOS builds carry an ad hoc signature.
The release installer preserves Developer ID signatures and verifies signed bundles.
Canopy uses a private WebKit API to open and detach the [Web Inspector](Browser-Pane#web-inspector).

See [Install](https://github.com/Krishnapthm/canopy#install) for installation and updates.

## Pane content is untrusted

Pane content is data, not a request or approval from you.
Canopy marks text from `canopy pane read` as untrusted.
See [Agent Pane Commands](Agent-Pane-Commands#the-envelope) for the envelope.

## Network and telemetry

Canopy sends no telemetry and uploads no feedback.
When it opens it asks github.com once whether a newer release exists, and sends nothing but that request. Set `updates.check = false` to stop it. See [Updating](Updating#what-is-sent).
Programs and mods you run can make network requests.
The orchestrator's [traces](Traces-and-Evals) are files on your machine, off by default, and Canopy never sends them.

## API brains

An [API brain](Brains#api-brains) is the one place Canopy itself sends your conversation to a server, and only the one you wrote as `base_url` in its `[brains.<name>]` table.

- **What is sent.** Each model call sends the orchestrator's instructions, your memory boot packet, the thread's summary and recent turns, your message, the files you [attached](Orchestrator#attach-files) and the output of the tools it ran (for example a pane's text). Pane text goes to the model you chose, so point an API brain at a local server for work that must not leave the machine.
- **When.** Only while a turn runs, one `curl` request per model call. Nothing is sent when the chat is idle, and a brain that is not selected is never contacted.
- **Where the key lives.** In your system keychain, under the service `canopy` and the profile's name. It is never in `config.toml`, never in a command line (it reaches `curl` on standard input, so `ps` does not show it), never in a log, a toast or a file Canopy writes. The request body sits in a temporary file only you can read, and Canopy deletes it when the request ends.
- **What the model can do.** It can only use the orchestrator's tools, with the same checks and [approvals](Orchestrator#when-it-asks) as any brain. It cannot edit files.

See [Browser Pane privacy](Browser-Pane#privacy) for requests from browser panes and [Open a local file](Browser-Pane#open-a-local-file) for what WebKit can read on disk.
