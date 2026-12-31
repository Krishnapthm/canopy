---
title: what the orchestrator does
description: One conversation per project that runs the canvas for you, and what it cannot do.
---

canopy's orchestrator is an AI chat beside your canvas that opens panes, starts helpers, messages them and tidies up when you ask. It has no shell and edits no code. It changes things through a fixed list of [actions](actions-and-approvals) that canopy checks, so coding happens in helper panes you can watch.

![The orchestrator chat beside a canvas of agent panes](shots/orchestrator)

## how to open it, and what runs it

Press `Cmd+Option+B` or `Cmd+Shift+O`, or choose **Orchestrator** from the arrow at the end of the tab row. What answers you is the brain, which is a Claude Code or Codex you have installed, or a model endpoint you added. To pick one, see [choosing a model](models).

## what you can ask for

```text
Start a Codex helper on the flaky login test, then tile everything.
```

```text
What is everyone doing, and is anyone waiting on me?
```

```text
Open a space at ~/code/plugin and start a Claude helper there.
```

```text
Start a Sonnet session and wire the simulator to it.
```

```text
Open localhost:3000 and remember that we use pnpm here.
```

```text
Take me to the billing agent and interrupt it.
```

Each message goes with a list of your panes and their status, so it does not have to look first. What it did shows as one line, with [Undo](actions-and-approvals#what-undo-takes-back) where that can be taken back. Some actions [ask you first](actions-and-approvals#when-it-asks-first).

When it needs a decision, it shows the choices as buttons. Click one, or type your own answer. That answer is text only, so files cannot go with it.

![A question with two choices to click](shots/question)

## what the chat panel shows

- Drag its edge to resize it. The **x** in its header hides it.
- **More** holds **Stop the turn**, **Switch brain** (the next one on offer), **Open in terminal** (the same conversation in the agent's own CLI, not for API brains), **Open memory**, **Edit instructions** and **Expand orchestrator**.
- The input says how many panes of your space are on the canvas and in tabs. The orchestrator can look into panes in every space.
- The microphone button [dictates](voice) a message, and `Up` brings back earlier ones.
- Under the input, pick the model and effort at the left. The right shows how full the context is, with token counts on hover.
- Point at a message to copy it.
- Click the quiet line above a reply to read its reasoning and steps.

A message you send while it works joins the current turn.

## attach files

Press **+** in the chat input, drop files on it, or paste. A copied picture works, and so do files copied in Finder. Each file waits as a card above your text. Click a card to open it, or its round button to remove it. The brain gets the contents when you press `Enter`.

![A message with a PDF and a picture attached, and the reply](shots/attachments)

This is what each brain can read.

| Brain | Pictures | PDFs | Text files |
|---|---|---|---|
| Claude Code, Claude API | Yes | Yes | Yes |
| Codex | Yes, unless the model is text only | No | Yes |
| Other APIs | Yes, if the model can see | Only on `api.openai.com` | Yes |

One message takes the following.

- Up to 20 files, and 24 MB of contents together.
- A PDF up to 20 MB and 100 pages.
- A picture up to 40 MB. One longer than 2000 pixels on a side is scaled down.
- The first 100 KB of a text file. The rest is cut, and the brain is told so.

If the brain cannot take a file, a file is over a limit, or it is not a picture, PDF or text, nothing is sent. A toast names the problem and your draft stays.

The thread keeps each file's path, not its contents. Claude Code resumes its own session, which still has the files, until canopy summarizes older turns. Codex and API brains, and any brain you switch to, start from the thread, so attach a file again if they still need it. A pasted picture is saved in canopy's own folder and is not deleted.

An API brain is sent the conversation with every message, files included, up to 24 MB of files. The oldest are left out first. If a request fails before the model takes your message, canopy drops that message and its files from what it sends later, so send it again.

## when an agent asks a question

An agent stuck on a small question can ask it instead of stopping.

```sh
canopy run <<'EOF'
[{"do":"ask","question":"npm or pnpm?","options":["npm","pnpm"]}]
EOF
```

The orchestrator answers when you already told it, and its chat shows one line such as **t4 asked, answered**. Press the line to read both sides. Otherwise a dialog asks you, and **Cancel** declines. The agent gets the answer as the command's result. It is never typed into the agent's prompt and never counts as an approval.

The orchestrator is asked only when its agent is already running and idle. It is never started for a question, and it can use no tool while it answers. Set `orchestrator.relay` to `"off"` to always be asked yourself.

## which conversation you are in

Each project folder has its own thread, and one General thread covers work with no folder. The chat follows the space you are in. Pick a project in the header to stay on it, or **Follow the active space** to let go. The list also keeps threads of spaces you closed, under their folder names, and threads you started over, with their first message.

canopy folds older turns into a summary as a thread fills the model's context. If a thread is still too long, a toast says so. Send a shorter message, pick a model with a larger window, or press **Start over** on the toast. The thread is emptied, and what was said stays in the list.

You can switch spaces while it works. The turn goes on in the same chat, and the files and helpers it starts use that thread's project folder. When the turn ends, the chat moves to the space you are in.

A project you pick in the header during a turn waits the same way. A toast says so, and **Apply now** on it stops the turn and moves at once.

## what quitting canopy stops

The chat runs in the canopy window, so quitting ends the turn in progress. A card or question still waiting is dropped, and nothing it proposed runs. The conversation and its summary stay on your Mac. **Undo** and the model you picked in the menu do not. The chat starts again with the configured brain. Helpers are ordinary terminals, so they [keep running](terminals#what-survives-a-restart).

## giving a terminal agent the role

An agent in a terminal can be the orchestrator too. Right-click it and choose **Make orchestrator**. It gets an **ORCHESTRATOR** badge and can list, message and stop every pane. Only one terminal holds the role, and only you can give it. Its risky commands [ask you first](actions-and-approvals#who-may-run-which-command).

## config

These settings are under `[orchestrator]` in `config.toml`.

<!-- settings: orchestrator -->

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `true` | Let an orchestrator agent control the canvas: the orchestrator role and pane list. Off: the role cannot be set, and every agent keeps to the rules in agents.confirm. |
| `confirm` | `"destructive"` | When the orchestrator's actions ask you first: destructive (close, stop and exit), always (every change) or never, which covers ending agents and terminals. Guarded settings (the orchestrator, agents, brain, memory, updates, trace and voice sections, and browser.keep_cookies) and writes to rules, instructions and memory always ask. |
| `allow` | `[]` | Kinds of thing the orchestrator does without asking, added by Always allow: command names such as "agent.stop", chat actions such as "stop", or one setting's changes such as "config.set:canvas.gap". Remove an entry to be asked again. |
| `ask_wait` | `90` | Seconds the command of an agent that asked for your approval waits for the answer (0..600). After that the answer is typed into its terminal. Keep it under the agent's own command timeout. Also how long the orchestrator has to answer an agent's question (agent.ask) before you are asked instead. |
| `relay` | `"running"` | Who is first asked an agent's question (agent.ask): running (the orchestrator chat, when its agent already runs and is idle, and inherit is none) or off (always you). |
| `relay_limit` | `5` | Most agent questions the orchestrator is given between two of your messages (0..50). |
| `recent_lines` | `20` | Lines of recent output `canopy pane list` shows for each terminal (0..200). |
| `max_helpers` | `4` | Most helper agents the orchestrator may keep running at once (1..32). Past it, delegating is refused. |
| `follow_space` | `true` | The orchestrator chat follows the active space's project thread. Off: it stays on the project you pick. |
| `width` | `356.0` | Width of the orchestrator in pixels until you drag its edge (320..900). |
| `notify` | `"away"` | When the orchestrator notifies you that it finished, asks something, needs your approval or failed: away (only while you are not looking at it), always or never. |
| `after_action` | `"quiet"` | What happens after the orchestrator changes the canvas: quiet (the turn ends and the chat shows one line) or reply (the model says something too, which costs one more model call). It always replies when something failed. |
| `warm` | `"chat"` | When the orchestrator's agent process runs: chat (from the time the chat opens until a few minutes after it closes), app (as long as Canopy runs) or message (started by your first message). No tokens are used before you write. |
| `helper_mode` | `"auto"` | How helpers the orchestrator starts handle permissions: auto (the agent's own automatic mode), ask (it asks in its terminal) or bypass (it never asks). Agents without such a flag in programs.json keep their own default. |
| `instructions` | `true` | Give the orchestrator your own instructions from the orchestrator folder in Canopy's home: rules.md, and the files in instructions/. Off: it reads neither. |
| `inherit` | `"none"` | What the orchestrator's agent loads besides Canopy's own tools: none, project (the project's instructions and settings) or all (your personal MCP servers, plugins and skills too). More of it makes every step slower and use more tokens. |

<!-- /settings -->

The look of the chat is configured under `[chat]` in `config.toml`.

<!-- settings: chat -->

| Key | Default | What it does |
| --- | --- | --- |
| `trace` | `"collapsed"` | The steps of a turn in the orchestrator chat: collapsed (one line you can open), expanded or hidden. Failures and approvals always show. |
| `reasoning` | `"collapsed"` | The model's reasoning in the orchestrator chat: collapsed, expanded or hidden. |
| `markdown` | `true` | Draw the agent's markdown formatting in the orchestrator chat. Off shows the plain text. |

<!-- /settings -->
