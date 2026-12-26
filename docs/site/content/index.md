---
title: overview
description: An open canvas where you and your coding agents work side by side.
---

canopy is an agentic development environment (ADE): a native Mac app where you, your agents and what they work on share one canvas. With everything in view, you see who needs you without hunting through terminal tabs.

Anything can go on the canvas. Today that is agents, terminals, files, notes, images, PDFs, web browsers, iOS simulators and drawings by your agents. Whatever agentic coding brings next can be a pane too.

canopy is fully open source, and you can make your own panes. It runs on macOS with Apple silicon, and closing the window leaves your agents working.

![A canopy canvas with agents and terminals, the files on the left and the orchestrator on the right](shots/canvas)

## get started

You need a project folder and at least one coding agent CLI, such as Claude Code or Codex, installed and signed in. Run this in your terminal:

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

Open canopy from your apps, or run `canopy`. Then follow the [quick start](quick-start) to open your project and wire your first two agents.

## what you can do

Pick the job you have in mind.

- [Run agents side by side](agents). Each runs with your own login and settings, and you see which one is working or waiting for you.
- [Get a second opinion](wiring). Wire two agents and tell one: `Review the diff from the agent you're wired to and send it your findings.`
- [Split a big job](helpers). Ask an agent: `Start three helpers, one per package. Each fixes the failing tests in its package and reports back.`
- [Check the plan first](plan-review). Comment on a plan from Claude Code or Codex, then approve it or request changes before any code is written.
- [Point at the problem](quotes-and-comments). Select lines of a file, or mark part of a web page or iOS simulator screen (needs Xcode), and send it to an agent with your note.
- [Review what changed](files#review). Read every uncommitted file in one place and comment on any line of the diff.
- [Watch your app](browser). Keep your dev server next to the agent building it. An agent can read the page and take a screenshot to check its own work.
- [Hand off the running](orchestrator). Press `Cmd+Shift+O` and ask the orchestrator: `Start a Codex helper on the flaky login test, then tile everything.`
- [Make your own pane](layouts-and-mods#your-own-pane). Ask an agent: `Read ~/.config/canopy/AGENTS.md, then make a pane that lists my spaces.`

## where to go

| i want to | use |
|---|---|
| tell a wire, a helper and the orchestrator apart | [concepts](concepts#agents) |
| see a few panes at full size in a grid | [tile view](canvas#tile-view) |
| tidy panes and stay on the open canvas | [arrange](canvas#arrange) |
| work on two branches without them colliding | [worktree spaces](spaces#worktrees) |
| get screenshots that show a change works | [verification](verification) |
| hear about an agent while I look elsewhere | [notifications](notifications) |
| speak instead of type | [voice](voice) |
| know when the orchestrator asks before acting | [actions and approvals](actions-and-approvals#approvals) |
| change the model behind the orchestrator | [models](models) |

## next steps

- [Quick start](quick-start): your first two agents, wired.
- [Concepts](concepts): the words canopy uses and how the pieces connect.
- [Keys](keys): the shortcuts you use most.
- [Settings](settings): themes and `config.toml`.
- [Troubleshooting](troubleshooting): common problems and fixes.

Stuck on a page? Click **copy prompt** at the top and paste it into any AI. It explains the page for you.
