---
title: overview
description: An open canvas where you and your coding agents work side by side.
---

Canopy is an AI native, agentic development environment for people who build with coding agents. You, your agents and the things they work on sit on one canvas, and an orchestrator can run the other agents for you.

With everything in view, you can see who needs you without hunting through terminal tabs. Close the window and your agents keep working. Canopy runs on macOS with Apple silicon, and these docs cover the Mac only.

![A Canopy canvas with agents and terminals, the files on the left and the orchestrator on the right](shots/canvas)

## get started

You need a project folder and at least one coding agent CLI, such as Claude Code or Codex, installed and signed in. Run this in your terminal:

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

Open Canopy from your apps, or run `canopy`. Then follow the [quick start](quick-start) to open your project and wire your first two agents.

## what you can do

Pick the job you have in mind.

- [Run agents side by side](agents). Each runs with your own login and settings, and you see which one is working or waiting for you.
- [Get a second opinion](wiring). Wire two agents and tell one: `Review the diff from the agent you're wired to and send it your findings.`
- [Split a big job](helpers). Ask an agent: `Start three helpers, one per package. Each fixes the failing tests in its package and reports back.`
- [Check the plan first](plan-review). Comment on a plan from Claude Code or Codex, then approve it or request changes before any code is written.
- [Point at the problem](quotes-and-comments). Select lines of a file, or mark part of a web page or iOS simulator screen (needs Xcode), and send it to an agent with your note.
- [Review what changed](files#review). Read every uncommitted file in one place and comment on any line of the diff.
- [Watch your app](browser). Keep your dev server next to the agent building it. An agent can read the page and take a screenshot to check its own work.
- [Hand off the running](orchestrator). Press `Cmd+Shift+O` and ask: `Start a Codex helper on the flaky login test, then tile everything.`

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

Keep going from here:

- [Concepts](concepts): the words Canopy uses.
- [Features](features): everything it does, one line each.
- [Keys](keys): the shortcuts you use most.
- [Settings](settings): themes and `config.toml`.
- [Troubleshooting](troubleshooting): common problems and fixes.

Stuck on a page? Click **copy prompt** at the top and paste it into any AI. It explains the page for you.
