# Agents

An agent is a coding agent CLI, such as Claude Code or Codex, running in a terminal pane. Canopy runs the same CLI you would run in any terminal, in your space's folder, with your own login and settings. What Canopy adds is around it: you can see at a glance which agents are working, which are done and which are waiting for you, and agents can talk to each other and to the panes on your canvas.


The bottom strip shows agents across the active space's tabs. Click a chip to enter its pane. Click **+N** to search the agents in that space when more chips are available.

## Start an agent

1. Click **Agent** on the toolbar, or press `Shift+N` in canvas mode.
2. Click an agent in the menu, or press its number (`1` to `9`).

The menu lists only the agent CLIs installed on your computer. The agent starts in a new pane, in the space's folder. Double-click the pane to type to it.

To start another copy of the selected agent, press `Cmd+Shift+T` (`Ctrl+Alt+T` on Linux and Windows).

## Resume a paused session

A paused pane keeps its agent name and icon when herdr-core restores its terminal as a shell. The agent starts only when you choose **Resume**. If the CLI is still running when you reopen Canopy, the pane continues to show that live agent.

Click **Resume** in the pane, or choose **Resume session** from its floating helper bar. Canopy submits the agent's resume command in that pane's shell. Once the agent is running, the paused overlay goes away.

Claude Code and Codex report their session IDs through a launch hook. Codex asks you to trust new hooks before running them. Canopy saves the ID with the pane layout and passes it to the CLI when you resume. When the ID is unavailable, Claude Code continues its latest conversation and Codex resumes its latest interactive session in the shell's current folder. A normal exit observed by Canopy clears the saved agent once the shell returns and the session hook record is gone.

## Know when an agent needs you

The reason to run agents in Canopy is that you can stop watching them. herdr-core tracks each agent's state, and Canopy shows it everywhere the agent appears:

![An agent pane showing it is blocked and needs you](images/agents-1.png)

| State | Meaning | Where you see it |
|---|---|---|
| Working | The agent is busy. | A spinner next to its name. A dot on its space's tab. |
| Blocked | The agent is waiting for you: a question or a permission prompt. | A bell next to its name and on its space's card on Home. Its status bar chip moves first, with the blocked color. |
| Done | It finished, and you have not looked at the result yet. | Its status bar chip shows the done color. |
| Idle | Nothing new to see. | Nothing. |

Switch to your editor while an agent reviews a diff. If it finishes or needs your input while Canopy is in the background, the installed macOS app can show a desktop notification. Click the notification to jump to the agent. In Canopy, the alert appears as a clickable toast when the agent is out of view.

Hooks and `canopy notify` make an alert say why: a question, a permission request, a usage limit, or a short note the agent wrote. See [Notifications](Notifications).

Manage desktop notifications and sounds in [Settings > Alerts](Settings-and-Themes#alerts). Canopy asks macOS for permission on the first background alert. Its own sounds play according to your Canopy settings.

An alert says whether the agent finished, asks a question, or needs permission when its current status reports that detail. A blocked agent that reports no reason shows **Needs you**. Canopy includes the current status message for a question, permission prompt, or completed turn when the agent sends one. Otherwise the alert shows where to find the pane. Once you see a done agent's pane, the agent goes back to idle.

## See every agent

The status bar at the bottom of the window shows one chip per agent in the current space, agents that need you first. Click a chip to go to that agent. Past six agents, a **+N** chip opens the picker with the rest. Home shows every space as a card, with a bell on a space where an agent needs you. The dot of a working agent blinks slowly and the dot of a blocked agent blinks faster; idle and done dots stay still.

These keys filter which terminal panes the canvas shows:

| macOS | Linux and Windows | Shows |
|---|---|---|
| `Cmd+Shift+1` | `Ctrl+Shift+1` | Agents only |
| `Cmd+Shift+2` | `Ctrl+Shift+2` | All terminal panes |
| `Cmd+Shift+3` | `Ctrl+Shift+3` | Terminal panes without agents |

## Which agents Canopy knows

Canopy recognizes agent CLIs from a built-in table, `programs.json`. It includes Claude Code, Codex, Pi, PiG, OpenCode, Cursor, Copilot, Amp, Gemini, Grok, DeepSeek Harness, Antigravity, Kimi, Kiro, Hermes, Qoder and Crush. Any of them that is installed shows up in the **Agent** menu.

Every agent works in Canopy as a terminal program with states and notifications. Claude Code and Codex get more, because Canopy can pass them flags at launch:

| | Claude Code | Codex | Other agents |
|---|---|---|---|
| States and notifications | Yes | Yes | Yes |
| Canopy skill | Session plugin | Global skill | See the program catalog |
| Launch note about Canopy | Yes | Yes | No |
| Told when wires change | Yes | No, runs `canopy wire` | No |
| In-process sub-agents shown | Yes | No | No |
| [Plan review](Plan-Review) | Opens on the approval request | Opens after trusting the Stop hook | Open a Markdown plan manually |

Other agents learn about Canopy from you: tell one to run `canopy --skill` (see [Agent Setup](Agent-Setup)).

### Add your own agent

Add an entry inside `programs` in `programs.json` in your [app home](Files-and-Folders):

```json
"my-agent": { "name": "My Agent", "run": ["my-agent"] }
```

`run` is the command that starts it. To support paused panes, add `resume` and `continue` as argument arrays. Use `{session}` in the resume arguments where the CLI takes a session ID. Add `match` with other process names if the program shows up under a different name once running. To let the orchestrator and `canopy spawn` start it on a named model, add `model` as the arguments its command line takes, such as `["--model", "{model}"]`; without it the orchestrator refuses a model for this agent, and `canopy spawn` passes `--model`.

## Troubleshooting

- **The Agent menu says No agents installed.** Canopy cannot find any CLI from its table on your `PATH`. Install one, or check the `run` command of your entry in `programs.json`.
- **My shell alias does not appear in the menu.** The launcher does not expand shell aliases. Use a program or a script on your `PATH`, or a shell function.
- **An agent shows no state.** Agents appear once they report a state. Older agent versions, and agents running inside tmux, may never report one.

## See also

- [Terminals](Terminals): everything about the pane an agent runs in.
- [Agent Setup](Agent-Setup): how agents learn about Canopy.
- [Pair Agents](Pair-Agents) and [Delegate to Helpers](Delegate-to-Helpers): agents working together.
