---
title: orchestrator
description: One conversation per project that runs the canvas for you.
---

Canopy's orchestrator is an AI chat beside your canvas, the space where your terminals and agents sit. Tell it what you want and it opens panes, starts helpers, messages them and tidies up. It has no shell and writes only its own [instructions](instructions) and [memory](memory), so coding goes to helpers you can watch.

![The orchestrator chat beside a canvas of agent panes](shots/orchestrator)

## open

Press `Cmd+Shift+O`, or click **Orchestrator** in the canvas's top strip. It runs on an agent you already have. To pick another, see [models](models).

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

- Drag its edge to resize it.
- **Expand orchestrator** fills the window.
- Set `orchestrator.side = "left"` to move it across.
- **+** adds [attachments](attachments) to a message.
- The microphone button [dictates](voice) a message: your speech becomes text in the input.
- `Up` in the input brings back your earlier messages.
- Click the quiet line above a reply to read its reasoning and steps.
- **More** holds **Stop the turn**, **Switch brain**, **Open in terminal**, **Open memory** and **Edit instructions**.

A message sent while it works joins the current turn.

## threads

Each project folder has its own thread, and the chat follows the space you are in. Pick a project in the header to pin it, or **Follow the active space** to let go. **New thread** starts fresh. The project list also has every other saved thread, named by its first message, so you can go back to one.

You can switch spaces while it works. The turn goes on in the same chat, with its cards and Stop button, and files and helpers it starts still use its own project folder. When the turn ends, the chat moves to the space you are in then.

A project or **New thread** picked in the header during a turn waits the same way, so no turn is cut short. A toast says so, and **Apply now** on it stops the turn and moves at once. Only your last pick counts, and picking the thread you are on drops it. When the chat follows spaces, the new thread is one of the space it is in by then.

## terminal agent

Any agent in a terminal can take the role. Click **Make orchestrator** (the crown) on its helper bar. It gets an **ORCHESTRATOR** badge and can list, message and stop every pane. Only one terminal holds the role at a time.

Its risky actions [ask you first](actions-and-approvals#approvals).
