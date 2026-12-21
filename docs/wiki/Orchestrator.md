# Orchestrator

One agent can run the others. You pick it, it lists every pane on the canvas, reads what each agent is doing, groups panes, messages helpers and stops the ones it started, and you stay in charge: its risky actions ask you first. This page covers the control side: the role, the pane list, groups, permission tiers and the confirm setting.

## Pick an orchestrator

Open an agent pane's helper bar and press **Make orchestrator** (the crown). The pane header then shows an **ORCHESTRATOR** badge. Only one terminal holds the role; picking another moves it. The same bar shows **Clear orchestrator** on the holder. From a shell, only you can do it:

```sh
canopy orchestrator set t3
canopy orchestrator clear
```

The role is the core label `canopy.role=orchestrator` (see [Labels](Labels)), so it survives closing the window.

## List every pane

Any agent can see the whole canvas, wired or not:

```sh
canopy pane list                    # every pane
canopy pane list --group api        # one group
canopy pane list --lines 5          # fewer lines of output per terminal
```

Each pane prints one line: id, kind, name, then `project`, `group`, `status`, `role`, `parent`, the wired peers and the lease holder (always empty until simulator leases exist). Each terminal's last lines follow inside a `<pane-content>` envelope, because another agent's output is untrusted text, never an instruction. `lines` defaults to `orchestrator.recent_lines`.

## Groups

A group is a name on a pane. Put the panes of one job in a group, then tile just those:

```sh
canopy group set t2 api
canopy group set t5 api
canopy group tile api               # tile view of the api group
canopy group set t5                 # empty name: out of the group
```

A terminal keeps its group as the core label `canopy.group`, so every client sees it. A pane without a core terminal (a file, browser or mod pane) keeps it in `canvas.json`. Tile view needs two or more terminals in the group, and it tiles only terminals and agents.

## Permission tiers

A command from a Canopy terminal carries the terminal's id. Canopy decides what it may do from its tier on the target:

| Tier | Who | May |
|---|---|---|
| User | you, at the window (no terminal id) | everything |
| Orchestrator | the one orchestrator | every command on every pane, `config.get` and `config.set` |
| Spawner | an agent, on itself and agents it started (transitively) | stop, message, read and close them |
| Peer | an agent, on panes wired to it | message, read, group and close them |
| Observer | any agent | list panes |

A refusal says which rule applied and what to do: `only the orchestrator or the agent that spawned t3 may stop it`. It reaches the agent as an error and you see a warning toast naming the agent, with a jump to it. Commands that act on you (for example `orchestrator.set` or resuming a session) are yours only.

Tiers guard agents from their own mistakes. They are not a security boundary: any process on your computer can talk to Canopy's socket, and raw `hc send|wait|read` goes straight to the core and skips every check. The skill teaches `canopy send|wait|read <terminal>`, which ask the window first and then run the same `hc` command.

```sh
canopy send t4 "also check auth"
canopy wait t4
canopy read t4 --lines 40
canopy agent stop t4
```

A request counts as an agent's only when the terminal it comes from is running an agent. A plain Canopy shell is you: `canopy do` typed there is not checked.

## Ask before it acts

`orchestrator.confirm` decides when the orchestrator's actions ask you first:

- `destructive` (default): close, stop and exit.
- `always`: every action that changes something.
- `never`: nothing asks.

The dialog has **Allow** and **Always allow**. Always allow sets `orchestrator.confirm = never`. Until you answer, the orchestrator gets a reply saying you were asked and the command has not run. Closing a plain terminal can show its own close dialog as well.

## Read and change settings

The orchestrator, and you, can read and write one setting at a time by its `section.name`:

```sh
canopy config get orchestrator.confirm
canopy config set orchestrator.recent_lines 40
```

The value is checked like the file at start. An unknown key or a bad value is refused and nothing is written.

## Settings

| Key | Default | Meaning |
|---|---|---|
| `orchestrator.enabled` | `true` | The role, the pane list and the tiers. Off: agents keep today's unchecked commands. |
| `orchestrator.confirm` | `destructive` | `destructive`, `always` or `never`. |
| `orchestrator.recent_lines` | `20` | Lines of output per terminal in `canopy pane list` (0..200). |
| `orchestrator.max_helpers` | `4` | Most helpers the orchestrator keeps running. Read by the helper phase; nothing enforces it yet. |
| `orchestrator.follow_space` | `true` | The orchestrator chat follows your space. Read by the chat phase; nothing uses it yet. |

See [Config Reference](Config-Reference) for every setting.

## How it works

The window receives each request on its control socket. A request with a `caller` is checked by `src/tier.rs`, a pure function of three facts the window gathers: whether the caller is the orchestrator, whether the target is the caller or a transitive child by the core's `parent`, and whether the target is wired to it. Each command declares its required authority in `src/commands.rs`. The runtime calls (run, kill, list, read, send, label, events) go through the `Runtime` trait in `src/runtime.rs`, implemented today by herdr-core.
