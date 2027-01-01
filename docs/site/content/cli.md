---
title: the canopy command
description: Every canopy subcommand, for the window, panes, agents, memory, visuals and upkeep.
---

`canopy` is both the app and a command that drives it from any terminal. With no arguments it opens the window, or brings an open one to the front.

Commands that look at or change the canvas need the window open and fail without it. `--help`, `--version`, `commands`, `config`, `update`, `skill remove` and `--skill` answer without it. Agents learn these commands on their own, so you rarely type them. Terminals themselves belong to [herdr-core](https://herdr.dev/core) and its `hc` command.

## looking at and driving the window

| Command | What it does |
| --- | --- |
| `canopy` | Opens the window. |
| `canopy ls` | Spaces, tabs and terminals as JSON. |
| `canopy status` | What the window shows, and any errors. |
| `canopy shot [file.png]` | Saves a picture of the window, by default `canopy-shot.png`. |
| `canopy commands [--tools]` | Every app command and its arguments. `--tools` prints what an API brain's model is given. |
| `canopy do <command> [args]` | Runs an app command, with `--name value` pairs or one JSON object. See [app commands](commands). |
| `canopy ping` | Exits 0 if this terminal can reach its window, 3 if not. |

```sh
canopy do canvas.arrange --layout row
```

## panes

| Command | What it does |
| --- | --- |
| `canopy pane list [--group <name>] [--lines <n>]` | Every pane with its status, wires and recent output. |
| `canopy pane new file <path> [--no-wire]` | Opens a file pane. |
| `canopy pane new browser <url\|path> [--fresh] [--place panel\|canvas\|pinned] [--no-wire]` | Opens a browser pane. |
| `canopy pane new sim [<udid>\|booted] [--url <url>] [--fresh] [--place panel\|canvas\|pinned] [--no-wire]` | Opens a [simulator](simulator) pane. |
| `canopy pane new plan <path> [--no-wire]` | Opens a Markdown plan in a tab. |
| `canopy pane new chat [--no-wire]` | Opens a chat pane. |
| `canopy pane new mod:<name> [--no-wire]` | Opens a pane from a [mod](layouts-and-mods). |
| `canopy pane open <pane> <url\|path\|udid\|booted>` | Points a browser or simulator pane somewhere else. |
| `canopy pane read <pane>` | Prints a pane's content, marked as untrusted. |
| `canopy pane shot <pane> [file.png]` | Saves a picture of a pane. |
| `canopy pane close <pane>` | Closes a pane. |
| `canopy device list` | Lists simulators and Android phones. |
| `canopy device tools\|see\|tap\|type\|launch ...` | Uses the [simulator or phone](simulator#what-agents-may-do) wired to you. |
| `canopy pane devices` | The same list as `canopy device list`, shorter. |
| `canopy pane tap <pane> <x> <y>` | Taps a simulator. |
| `canopy pane swipe <pane> <x1> <y1> <x2> <y2> [ms]` | Swipes on a simulator. |
| `canopy pane type <pane> <text>` | Types into a simulator. |
| `canopy pane press <pane> <button>` | Presses a simulator button. |
| `canopy pane lease <pane>` | Holds a browser or simulator so no other agent drives it. |
| `canopy pane release <pane>` | Gives it back. |
| `canopy group set <pane> <name>` | Puts a pane in a group. An empty name clears it. |
| `canopy group tile <name>` | Tiles one group. |

A pane opened from a canopy terminal is wired to it unless you pass `--no-wire`. Then `browser` and `sim` reuse a pane already wired to you, and `--fresh` or `--place` opens another.

## agents

| Command | What it does |
| --- | --- |
| `canopy wire` | Who you are and what is [wired](wiring) to you. |
| `canopy spawn <program> --name <n> [--model <m>] [--device sim[:<udid>]\|browser[:<url>]] [-- <message>]` | Starts a [helper](helpers) wired to you, with a device of its own if you name one. |
| `canopy send <terminal> <text>` | Messages an agent, after a permission check. With no window open, only the agent that started you. |
| `canopy wait <terminal> [hc wait flags]` | Waits on an agent. |
| `canopy read <terminal> [--lines <n>]` | Reads an agent's output. |
| `canopy changes <terminal>` | What changed in its Git repository since it started, by anyone. |
| `canopy agent stop <terminal>` | Ends an agent you started. The orchestrator can end any. |
| `canopy notify [--kind <kind>] "<text>"` | Sends you a [notification](notifications). |
| `canopy verify report --check <name> --pass [--shot <file.png>]... [--steps "<repro>"]` | Reports a [check](verification) with evidence. Use `--fail` when it failed. |
| `canopy edit <file>` | The editor agents open. Markdown opens in canopy. |

## running several steps at once

An agent spends a turn on every command it runs. `canopy run` takes a list of commands, from stdin or a file, and does them in one turn.

```sh
canopy run <<'EOF'
[{"do":"open","kind":"browser","url":"localhost:3000"},
 {"do":"expect","pane":"$1","loaded":true}]
EOF
```

`$1` is the pane step 1 made, and `expect` waits for the page or agent, so nobody has to guess a delay. The whole list is checked before any of it runs, and each step needs the same permission as `canopy do`. It stops at the first error, and finished steps stay done.

`canopy run --show r7` prints an earlier run again. `canopy find <words>` names the commands a step can use.

The short names are `open`, `close`, `rename`, `read`, `shot`, `list`, `arrange`, `group`, `wire`, `unwire`, `send`, `set`, `go`, `tap`, `swipe`, `type`, `press`, `expect` and `ask`, which [asks a question](orchestrator#when-an-agent-asks-a-question). Terminals and spaces can be renamed. Browser and file panes cannot.

When an agent's run ends, its terminal pane shows a small pill, such as `3 steps` or `stopped at step 2`. Click it to list the steps. It goes once opened, or when the next run starts. `run.activity` can make it a toast or turn it off.

For loops and conditions, `canopy run --js script.js`, or the script on stdin, runs JavaScript instead of a list.

```sh
canopy run --js <<'EOF'
for (const port of [3000, 5173]) {
  const page = open({kind: "browser", url: `localhost:${port}`})
  expect({pane: page.pane, loaded: true})
  print(port, "is up")
}
EOF
```

Every short name is a function, `step(name, args)` runs any command, and `return value` gives the result. The script cannot reach files, the network or other programs. Each step is checked as it happens, and the first failed step ends the script. `run.timeout` covers the whole script, and `run.js` turns it off.

## orchestrator, settings and memory

| Command | What it does |
| --- | --- |
| `canopy orchestrator set <terminal>` | Gives a terminal agent the [orchestrator](orchestrator) role. Only you can. |
| `canopy orchestrator clear` | Removes the role. |
| `canopy config` | Prints every setting, its default and what it does. |
| `canopy config get <key>` | Reads one setting. |
| `canopy config set <key> <value>` | Writes one setting. |
| `canopy memory list` | Lists [memory](memory) files. |
| `canopy memory search <terms>` | Searches them. |
| `canopy memory read <file>` | Prints one. |
| `canopy memory edit <file>` | Opens one in your editor. |
| `canopy memory remember [--project <name>] <text>` | Saves a memory. |
| `canopy memory forget <text-or-file> [--yes]` | Finds what to forget, and deletes only with `--yes`. |
| `canopy memory review [accept\|reject <n>]` | Shows what waits for review, or decides on an item. |
| `canopy memory promote <scratch file>` | Promotes a scratch note. |
| `canopy memory boot [--project <name>]` | Prints what a session is given at its start. |

## visuals

| Command | What it does |
| --- | --- |
| `canopy visual ls [<name>]` | Lists [visuals](visuals), or one visual's versions. |
| `canopy visual show <name> [<version>]` | Opens a visual in its pane. |
| `canopy visual check <name>` | Says whether it draws, and why not. |
| `canopy visual restore <name> <version>` | Makes an older version the latest. |

## upkeep

| Command | What it does |
| --- | --- |
| `canopy update [--check]` | [Updates](updating) canopy, or only checks. |
| `canopy check <mod folder>` | Loads a mod once and reports errors. With `types` in place of `check`, writes its type declaration files. |
| `canopy --skill` | Prints the guide agents use. |
| `canopy skill remove` | Removes the skill canopy installed for your agents. |
| `canopy hook <event>` | Reports a session event. Agent hooks run it; you do not. |
| `canopy --version` | Prints the version. Also `-V` and `version`. |
| `canopy --help` | Prints help. Also `-h` and `help`. |

## config

These settings are under `[run]` in `config.toml`.

<!-- settings: run -->

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `true` | Let `canopy run` run a list of steps. Each step is permission checked as if run alone. |
| `timeout` | `60` | Seconds one `canopy run` may work before it stops (1..600). Time you take to answer it does not count. |
| `js` | `true` | Let `canopy run --js` run a script that makes steps. Each step is permission checked as if run alone. |
| `activity` | `"pill"` | What shows when an agent's run ends: pill (on its pane, a click lists the steps), toast (only while you are not looking at that pane) or off. |

<!-- /settings -->
