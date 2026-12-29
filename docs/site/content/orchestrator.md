---
title: what the orchestrator does
description: One conversation per project that runs the canvas for you.
---

canopy's orchestrator is an AI chat beside your canvas, the space where your terminals and agents sit. Tell it what you want and it opens panes, starts helpers, messages them and tidies up. It has no shell and writes only its own [instructions](memory#write-instructions) and [memory](memory), so coding goes to helpers you can watch.

![The orchestrator chat beside a canvas of agent panes](shots/orchestrator)

## open

Press `Cmd+Option+B` or `Cmd+Shift+O`, or choose **Orchestrator** from the arrow at the end of the tab row. It runs on an agent you already have. To pick another, see [models](models).

## ask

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

It already sees your panes and their status. What it did shows as one line, with [Undo](actions-and-approvals#undo).

When it needs a decision, it shows the choices as buttons. Click one, or type your own answer.

![A question with two choices to click](shots/question)

## panel

- Drag its edge to resize it. The **x** in its header hides it.
- **More** holds **Stop the turn**, **Switch brain**, **Open in terminal**, **Open memory**, **Edit instructions** and **Expand orchestrator**, which fills the window.
- **+** in the input adds [files](#attach-files) to a message.
- Beside it, the input says how many panes of the space you are in are on the canvas and in tabs. The orchestrator can read every pane in every space.
- The microphone button [dictates](voice) a message: your speech becomes text in the input.
- `Up` in the input brings back your earlier messages.
- Under the input, pick the model and effort at the left. The right shows how full the context is, with tokens and cost on hover.
- Point at a message to copy it.
- Click the quiet line above a reply to read its reasoning and steps.

A message sent while it works joins the current turn.

## attach files

Press **+** in the chat input, drop files on it, or paste. A copied picture works, and so do files copied in Finder.

![A message with a PDF and a picture attached, and the reply](shots/attachments)

Each file waits as a card above your text. Click a card to open it, or its round button to remove it. The model gets the contents when you press `Enter`.

What each brain can read:

| Brain | Pictures | PDFs | Text files |
|---|---|---|---|
| Claude Code, Claude API | Yes | Yes | Yes |
| Codex | Yes, unless the model is text only | No | Yes |
| Other APIs | Yes, if the model can see | Only on `api.openai.com` | Yes |

If the brain cannot take a file, the message is not sent. A toast names the file and your draft stays.

The limits:

- 20 files and 24 MB in one message.
- A PDF up to 20 MB and 100 pages.
- A picture up to 40 MB, scaled down to 2000 pixels.
- A text file up to 100 KB.

An API brain gets the whole conversation with every message. So 24 MB is also the most it holds in files: the oldest are dropped first. A message that fails is dropped with its files, and you can send it again.

The thread remembers where each file is, not what was in it. After you restart canopy or [switch model](models#switch), attach a file again if the model still needs it.

## threads

Each project folder has its own thread, and the chat follows the space you are in. Pick a project in the header to pin it, or **Follow the active space** to let go. The project list also has every other saved thread, named by its first message, so you can go back to one.

A thread too long for its model, even after its older turns are summarized, says so in a toast. Send a shorter message, pick a model with a larger window, or press **Start over**: the thread is emptied, and what was said stays in the project list.

You can switch spaces while it works. The turn goes on in the same chat, with its cards and Stop button, and files and helpers it starts still use its own project folder. When the turn ends, the chat moves to the space you are in then.

A project picked in the header during a turn waits the same way, so no turn is cut short. A toast says so, and **Apply now** on it stops the turn and moves at once. Only your last pick counts, and picking the thread you are on drops it.

## terminal agent

Any agent in a terminal can take the role. Right-click it and choose **Make orchestrator**. It gets an **ORCHESTRATOR** badge and can list, message and stop every pane. Only one terminal holds the role at a time.

Its risky actions [ask you first](actions-and-approvals#approvals).

## how it works

It has two tools: one to look at your canvas, one to act on it. No shell and no code editing, so the real work stays in panes you can watch.

## config

`[orchestrator]` in `config.toml`:

<!-- settings: orchestrator -->

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `true` | Let an orchestrator agent control the canvas: the orchestrator role, pane list and the permission tiers. Off: agents run commands unchecked, except the ones only you can run, and the role cannot be set. |
| `confirm` | `"destructive"` | When the orchestrator's actions ask you first: destructive (close, stop and exit), always (every change) or never, which covers ending agents and terminals. Guarded settings (the orchestrator, agents, brain, memory, updates, trace and voice sections, and browser.keep_cookies) and writes to rules, instructions and memory always ask. |
| `allow` | `[]` | Kinds of thing the orchestrator does without asking, added by Always allow: command names such as "agent.stop", chat actions such as "stop", or one setting's changes such as "config.set:canvas.gap". Remove an entry to be asked again. |
| `ask_wait` | `90` | Seconds the command of an agent that asked you something waits for your answer (0..600). After that the answer is typed into its terminal. Keep it under the agent's own command timeout. |
| `recent_lines` | `20` | Lines of recent output `canopy pane list` shows for each terminal (0..200). |
| `max_helpers` | `4` | Most helper agents the orchestrator may keep running at once (1..32). |
| `follow_space` | `true` | The orchestrator chat follows the active space's project thread. Off: it stays on the project you pick. |
| `width` | `356.0` | Width of the orchestrator in pixels until you drag its edge (320..900). |
| `notify` | `"away"` | When the orchestrator notifies you that it finished, asks something, needs your approval or failed: away (only while you are not looking at it), always or never. |
| `after_action` | `"quiet"` | What happens after the orchestrator changes the canvas: quiet (the turn ends and the chat shows one line) or reply (the model says something too, which costs one more model call). It always replies when something failed. |
| `warm` | `"chat"` | When the orchestrator's agent process runs: chat (from the time the chat opens until a few minutes after it closes), app (as long as Canopy runs) or message (started by your first message). No tokens are used before you write. |
| `helper_mode` | `"auto"` | How helpers the orchestrator starts handle permissions: auto (the agent's own automatic mode), ask (it asks in its terminal) or bypass (it never asks). Agents without such a flag in programs.json keep their own default. |
| `instructions` | `true` | Give the orchestrator your own instructions from the orchestrator folder in Canopy's home: rules.md, and the files in instructions/. Off: it reads neither. |
| `inherit` | `"none"` | What the orchestrator's agent loads besides Canopy's own tools: none, project (the project's instructions and settings) or all (your personal MCP servers, plugins and skills too). More of it makes every step slower and use more tokens. |

<!-- /settings -->

`[chat]` in `config.toml`, how the chat looks:

<!-- settings: chat -->

| Key | Default | What it does |
| --- | --- | --- |
| `trace` | `"collapsed"` | The steps of a turn in the orchestrator chat: collapsed (one line you can open), expanded or hidden. Failures and approvals always show. |
| `reasoning` | `"collapsed"` | The model's reasoning in the orchestrator chat: collapsed, expanded or hidden. |
| `markdown` | `true` | Draw the agent's markdown formatting in the orchestrator chat. Off shows the plain text. |

<!-- /settings -->
