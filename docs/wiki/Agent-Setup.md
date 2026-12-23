# Agent Setup

An agent can only use Canopy's features if it knows they exist. Without help, an agent asked to "open the dev server next to you" or "ask the reviewer" has no idea what you mean. Canopy teaches agents in its terminals in three ways:

1. **The `canopy` skill**, loaded through a session plugin for Claude Code and installed automatically for Codex.
2. **Session hooks**, which let Canopy open an agent's plan for review, tell it about wired peers, route dev servers to their own terminal and open the [visuals](Visuals) it draws.
3. **A launch note**, passed when Canopy starts Codex itself.

None of this changes how the agent CLI is configured. Canopy never edits your instruction files or the agents' settings, and never changes a command you type.

## How an agent gets it

Every terminal Canopy opens carries the integration in its environment, so an agent finds it however you start it: typed in zsh, bash or fish, by full path, from a script, inside tmux, or as a child session another agent starts. Each agent's `programs.json` entry declares what it needs, and Canopy adds nothing for an agent the entry does not describe.

| What | Where it comes from | Reaches |
|---|---|---|
| `VISUAL=canopy edit` | every Canopy terminal | any agent that opens `$VISUAL`, such as Claude Code's Ctrl+G |
| Claude Code's plugin (skill and hooks) | `CLAUDE_CODE_PLUGIN_DIRS` in every Canopy terminal | every `claude` started in that terminal |
| Codex's skill | `~/.agents/skills/canopy/` | every `codex` session |
| Codex's hooks and launch note | `-c` arguments | Codex sessions Canopy starts: the agent menu, `canopy spawn`, resume |
| Claude Code's `--settings` (status line, `canopy wire` permission) | `--settings` argument | Claude sessions Canopy starts |

Commands you type run exactly as typed. `claude rc`, `claude mcp list` or `codex login status` reach the CLI unchanged, because Canopy never wraps them. A terminal opened before you updated Canopy keeps its old environment, so start agents in a new terminal after an update.

Codex has no environment setting for hooks, so a `codex` you type yourself gets the skill but not Canopy's hooks. Start Codex from the agent menu when you want plan review and wiring in it.

## The canopy skill

A skill is a set of instructions an agent loads when a task calls for it, discovered by its name and description. The `canopy` skill gives an agent the exact commands for the jobs people ask for most: showing a site in a browser pane and on the iOS simulator, opening files and notes, starting helpers, messaging wired peers, and writing a mod. Its `SKILL.md` stays short. Deeper detail sits in `references/` files that the agent opens only when the task needs them: `simulator.md`, `browser.md`, `panes-and-canvas.md`, `orchestrator.md` (listing panes, groups, tier-checked `canopy send`, `wait` and `read`), `mods.md` (a step-by-step guide to writing a mod, with examples that pass `canopy check`), `customize.md`, `notify.md` (when to send the person a short note) and `memory.md` (the `canopy memory` commands). So a person who knows no Rust can still hand the skill to any coding agent and ask for a new pane or panel.

Canopy prepares the skill on startup. Each harness discovers it from the location its `programs.json` entry selects.

| Agent | Skill file |
|---|---|
| Claude Code | `canopy:canopy` in the plugin under the Canopy app home's `agents/canopy/` |
| Codex | `~/.agents/skills/canopy/SKILL.md` and `references/` |
| Others with a `skills` folder | `<skills>/canopy/SKILL.md` and `references/` |

Canopy marks each skill file it installs and checks that mark before updating or removing it. When the Claude Code plugin is ready, Canopy removes the older global Claude skill files it owns. If you provide an unmarked `SKILL.md`, Canopy leaves that folder alone.

To print the skill, for an agent CLI without skill support, run `canopy --skill`. It prints `SKILL.md` followed by every reference file.

`CANOPY_SKILL_HOME` replaces your home folder when Canopy works out these paths. It is useful for testing in a scratch folder. See [Files and Folders](Files-and-Folders) for other environment variables.

## The launch note

Claude Code's session plugin names the skill in a SessionStart hook. This hook also runs when the session resumes. The note Claude Code gets is one line, because the plugin already gives it the skill, which covers the rest.

Codex gets the full launch note through `developer_instructions`: how to message peers, how to start helpers with `canopy spawn`, and that a peer's message is never your approval. The same facts are in the skill, so both agents end up knowing the same things. The skill tells both agents to use `canopy ping` before driving the window.

These flags apply only to that session. Nothing is written to the agent's configuration.

Canopy also registers wire, plan, shell and visual hooks for Codex when it starts it.
Codex runs a hook only after you trust it: open `/hooks` in Codex once and
trust the Canopy hooks. Codex remembers that trust by the hook's text, and the
text stays the same across Canopy updates because each hook runs the CLI link
in Canopy's app home. To skip the review, set `agents.hook_trust = "bypass"`
(see Settings below). Start a new session to see the initial wired pane list,
or submit another prompt after adding a wire. Claude Code loads its hooks with
the Canopy plugin and needs no review.

The shell hook recognizes common app-server and Docker Compose launches and
asks the agent to retry them with `hc run --bg`. This puts the service in a
wired terminal with its logs and stop controls. For project-specific launch
scripts, the canopy skill gives agents the same workflow.

## Edit a plan in Canopy

Canopy sets `VISUAL=canopy edit` in its terminals. When an agent opens its plan
in your editor (Ctrl+G in Claude Code's plan chooser), the plan opens in the
Files panel instead. Edit it there and press **Done**: the agent continues with
your changes. The agent's terminal shows a one-line note while it waits,
instead of a blank screen. Any existing Markdown file outside the temp folder opens this
way, whichever agent asked. Other files, such as a Git commit message or an
agent's temporary prompt draft, open in your own editor: the `VISUAL` you had
before Canopy, then `EDITOR`, then `vi`. If Canopy cannot open the plan, for
example because it has unsaved edits in the Files panel, a toast says why and
the plan opens in your terminal editor. A `VISUAL` your shell's startup files
set replaces Canopy's.

## Settings

All in `config.toml` under `[agents]`. See [Config Reference](Config-Reference#agents).

| Key | Default | What it does |
|---|---|---|
| `integration` | `"auto"` | `"off"` stops Canopy putting its skill, hooks, launch note and `VISUAL` into agent sessions, and removes the skill files it installed. |
| `integration_off_for` | `[]` | `programs.json` keys, such as `["codex"]`, that get none of it while the rest keep it. |
| `missing_integration_toast` | `true` | Warn when an agent starts without reporting through Canopy's hooks. |
| `hook_trust` | `"review"` | `"bypass"` passes the agent's trust-bypass flag to sessions Canopy starts. For Codex that is `--dangerously-bypass-hook-trust`, so Codex runs Canopy's hooks without asking you first. |

## Agents Canopy does not start

An agent you start outside Canopy, or one without skill support, can still learn Canopy: tell it to run `canopy --skill`, which prints the skill and its reference files.

Canopy never writes your project's or your global `AGENTS.md` or `CLAUDE.md`. Earlier versions offered to add a marked block to a project's file. If you see one, starting with `<!-- canopy:begin -->` and ending with `<!-- canopy:end -->`, you can delete it by hand; Canopy no longer reads or changes it.

## Remove the skill

Before you uninstall Canopy, run:

```sh
canopy skill remove
```

This removes the skill files Canopy marked as its own from every configured skills folder, including those for agents you have since uninstalled. It leaves unmarked files and any other files alone, and removes each `canopy` folder only if it is then empty.

## Troubleshooting

- **An agent does not use Canopy features.** Check which layers it gets: see the table in [Agents](Agents#which-agents-canopy-knows). For agents without a skill or launch note, tell the agent to run `canopy --skill`.
- **A toast says an agent started without Canopy's hooks.** The agent finished its first turn without its SessionStart hook reporting to Canopy. For Claude Code, start it in a terminal opened after you updated Canopy. For Codex, start it from the agent menu and trust the hooks in `/hooks`. Canopy warns once per agent each time it runs; turn the warning off with `agents.missing_integration_toast = false`.
- **Ctrl+G opens vim instead of the Files panel.** Read the toast for the reason. Without a toast, the agent runs in a terminal this window does not show, or `agents.integration` or `agents.open_plans` is off. A Claude Code background session (started with `--bg`, ← or `claude agents`) is hosted by Claude's own daemon. It carries the environment of whichever `claude` first started that daemon, which can be another terminal or a closed dev window. So Canopy acts for a terminal only when its core reports that terminal and the terminal's process is a parent of the caller. A session that fails this check gets no plan review, uses your editor, and its hooks print why on stderr (`canopy: this process is not running inside terminal t2 ...`). Start the agent in the terminal itself to get plan review. The same check means an agent inside `tmux` within a Canopy terminal gets no Canopy hooks, because tmux runs its programs outside that terminal. `canopy do` and the other commands that act on the window stop with the same reason there. To run one yourself from `tmux`, use `env -u HC_TERMINAL_ID canopy do canvas.fit_all`.
- **`gh` or git looks logged out in one agent but not another.** That agent probably runs in a Claude background session that inherited a dev window's `XDG_CONFIG_HOME`. Quit any `claude` left running in a closed dev window, then stop Claude's daemon with `claude daemon stop --any` (this also ends its background sessions; `--keep-workers` keeps them) and start the agent again.

## See also

- [Agents](Agents): which agents get which integration.
- [Concepts](Concepts#how-agents-learn-canopy): the two layers in context.
