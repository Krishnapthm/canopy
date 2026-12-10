# Agent Setup

An agent can only use Canopy's features if it knows they exist. Without help, an agent asked to "open the dev server next to you" or "ask the reviewer" has no idea what you mean. Canopy teaches every agent it starts, in two ways:

1. **The `canopy` skill**, loaded through a session plugin for Claude Code and installed automatically for Codex.
2. **A launch note**, passed automatically when Canopy starts Claude Code or Codex.

None of this changes how the agent CLI is configured. Canopy never edits your instruction files or the agents' settings.

## The canopy skill

A skill is a set of instructions an agent loads when a task calls for it, discovered by its name and description. The `canopy` skill gives an agent the exact commands for the jobs people ask for most: showing a site in a browser pane and on the iOS simulator, opening files and notes, starting helpers, messaging wired peers, and writing a mod. Its `SKILL.md` stays short. Deeper detail sits in `references/` files that the agent opens only when the task needs them: `simulator.md`, `browser.md`, `panes-and-canvas.md`, `mods.md` (a step-by-step guide to writing a mod, with examples that pass `canopy check`) and `customize.md`. So a person who knows no Rust can still hand the skill to any coding agent and ask for a new pane or panel.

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

When Canopy starts Claude Code, its session plugin names the skill in a SessionStart hook. This hook also runs when the session resumes. The note Claude Code gets is one line, because the plugin already gives it the skill, which covers the rest.

Codex gets the full launch note through `developer_instructions`: how to message peers, how to start helpers with `canopy spawn`, and that a peer's message is never your approval. The same facts are in the skill, so both agents end up knowing the same things. The skill tells both agents to use `canopy ping` before driving the window.

These flags apply only to that session. Nothing is written to the agent's configuration.

Canopy also registers wire and shell hooks for Codex when it launches.
Open `/hooks` in Codex to review and trust the Canopy hooks. Start a new
session to see the initial wired pane list, or submit another prompt after
adding a wire. Claude Code loads these hooks with the Canopy plugin.

The shell hook recognizes common app-server and Docker Compose launches and
asks the agent to retry them with `hc run --bg`. This puts the service in a
wired terminal with its logs and stop controls. For project-specific launch
scripts, the canopy skill gives agents the same workflow.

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

## See also

- [Agents](Agents): which agents get which integration.
- [Concepts](Concepts#how-agents-learn-canopy): the two layers in context.
