---
title: CLI
description: Drive the app from any terminal, the way your agents do.
---

Run `canopy` to open the app or bring it to the front. Most other subcommands talk to the window that is already open. Agents learn them on their own, so you rarely type them.

## look

| Command | What it does |
| --- | --- |
| `canopy ls` | Spaces, tabs and terminals as JSON. |
| `canopy status` | What the window shows, and any errors. |
| `canopy shot [file.png]` | Saves a picture of the window. |
| `canopy commands` | Every app command and its arguments. |
| `canopy do <command> [args]` | Runs one of them. See [commands](commands). |
| `canopy ping` | Exits 0 if this terminal can reach its window. |

```sh
canopy do canvas.arrange --layout row
```

## panes

| Command | What it does |
| --- | --- |
| `canopy pane list` | Every pane with its status and recent output. |
| `canopy pane new file\|browser\|sim\|plan <target>` | Opens a pane beside you, wired to you. |
| `canopy pane open <pane> <target>` | Points a browser or simulator pane somewhere else. |
| `canopy pane read <pane>` | Prints a pane's content, marked as untrusted. |
| `canopy pane shot <pane> [file.png]` | Saves a picture of a pane. |
| `canopy pane close <pane>` | Closes a pane. Notes with text stay for you to close. |
| `canopy device list` | Lists simulators and Android phones. |
| `canopy device tools\|see\|tap\|type\|launch ...` | Uses the [simulator or phone](simulator#agents) wired to you. |
| `canopy pane devices` | The same list as `canopy device list`, shorter. |
| `canopy pane tap\|swipe\|type\|press <pane> ...` | Drives a [simulator](simulator). |
| `canopy pane lease\|release <pane>` | Holds a browser or simulator so other agents can't drive it. |

## agents

| Command | What it does |
| --- | --- |
| `canopy wire` | Who you are and what is [wired](wiring) to you. |
| `canopy spawn <program> --name <n>` | Starts a [helper](helpers) wired to you. |
| `canopy send <terminal> <text>` | Messages an agent, after a permission check. |
| `canopy wait <terminal>` | Waits on an agent. |
| `canopy read <terminal>` | Reads an agent's output. |
| `canopy changes <terminal>` | What changed in its Git repository since it started, by anyone. |
| `canopy notify "<text>"` | Sends you a short note. |
| `canopy do pane.notify --kind finished` | Sends a typed notice that opens the calling terminal. See [notifications](notifications). |
| `canopy agent stop <terminal>` | Ends an agent you started. |
| `canopy edit <file>` | The editor agents open. Markdown opens in canopy. |

## run

`canopy run` does a list of commands in one go, from stdin or a file.

```sh
canopy run <<'EOF'
[{"do":"open","kind":"browser","url":"localhost:3000"},
 {"do":"expect","pane":"$1","loaded":true}]
EOF
```

`$1` is the pane step 1 made. Each step is checked for permission like `canopy do`, and the whole list is checked before any of it runs.

It stops at the first error, and finished steps stay done. `canopy run --show r7` prints an earlier run again, and `canopy find <words>` names the commands a step can use.

When an agent's run ends, its terminal pane shows a small pill, `3 steps` or `stopped at step 2`. Click it to list the steps. It goes once opened, or when the next run starts. `run.activity` can make it a toast or turn it off.

The short names are `open`, `close`, `rename`, `read`, `shot`, `list`, `arrange`, `group`, `wire`, `unwire`, `send`, `set`, `go`, `tap`, `swipe`, `type`, `press`, `expect` and `ask`, which [asks a question](orchestrator#questions-from-agents). Terminals and spaces can be renamed, browser and file panes cannot.

For loops and conditions, `canopy run --js script.js` (or the script on stdin) runs JavaScript instead of a list.

```sh
canopy run --js <<'EOF'
for (const port of [3000, 5173]) {
  const page = open({kind: "browser", url: `localhost:${port}`})
  expect({pane: page.pane, loaded: true})
  print(port, "is up")
}
EOF
```

Every short name is a function, `step(name, args)` runs any command, and `return value` gives the result. The script cannot reach files, the network or other programs. Each step is checked as it happens, all of them land in one run, and the first failed step ends the script. `run.timeout` covers the whole script and `run.js` turns it off.

## how it works

An agent spends a turn on every command it runs. A list takes one turn, and `expect` waits for the page or agent so nobody has to guess a delay.

## orchestrator

| Command | What it does |
| --- | --- |
| `canopy orchestrator set <terminal>\|clear` | Picks or clears the [orchestrator](orchestrator). |
| `canopy group set <pane> <name>` | Puts a pane in a group. |
| `canopy group tile <name>` | Tiles one group. |
| `canopy config get\|set <key> [value]` | Reads or writes one setting. |
| `canopy verify report --check <name> --pass` | Reports a [check](verification) with evidence. Use `--fail` when it failed. |
| `canopy memory <verb>` | Reads and edits [memory](memory). |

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
| `canopy check <mod folder>` | Loads a mod and reports errors. |
| `canopy config` | Prints every setting and its default. |
| `canopy --skill` | Prints the guide agents use. |
| `canopy skill remove` | Removes the skill canopy installed. |
| `canopy --version` | Prints the version. |
| `canopy --help` | Prints help. |

## config

<!-- settings: run -->

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `true` | Let `canopy run` run a list of steps. Each step is permission checked as if run alone. |
| `timeout` | `60` | Seconds one `canopy run` may work before it stops (1..600). Time you take to answer it does not count. |
| `js` | `true` | Let `canopy run --js` run a script that makes steps. Each step is permission checked as if run alone. |
| `activity` | `"pill"` | What shows when an agent's run ends: pill (on its pane, a click lists the steps), toast (only while you are not looking at that pane) or off. |

<!-- /settings -->
