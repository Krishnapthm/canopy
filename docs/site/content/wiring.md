---
title: wiring
description: Introduce two agents, so one can write the code and the other can check it.
---

Ask an agent to check its own work and it tends to like what it sees. It remembers why it made every choice, so the choices look right. The same agent with an empty memory, or a different one, reads only the code and finds what the first one missed.

So you want two agents, and without canopy you become the messenger: copy the diff from one terminal, paste it in the other, carry the answer back. A wire takes you out of the middle. It is a line you draw between two panes, and it lets the agents in them talk to each other.

![Claude Code adds rate limiting and asks Codex, wired to it, for a review. Codex answers with one finding, Claude Code fixes it, and Codex has no findings left](shots/wire)

## draw

Hover a pane until the **+** dots appear on its sides, then drag one onto another pane. If you would rather not hold the drag, click the dot and then click the other pane.

![The pointer drags a dot from the side of a Claude Code pane onto a Codex pane, and a line stays between them](shots/wire-draw)

**Connect** on the toolbar shows the dots on every pane at once. From the keyboard, select a pane in canvas mode, press `c`, move with `h` `j` `k` `l`, then press `Enter`.

## second opinion

Start Claude Code and Codex in the same space, wire them, and tell the first one what the second one is for:

```text
The Codex agent you're wired to is your reviewer.
Add rate limiting to the /login endpoint. When you think it's done,
ask the reviewer to check your diff. Fix what you agree with and repeat.
Stop when there are no blocking findings, then summarize for me.
```

Each line does a job. The first gives the other agent a role. "Fix what you agree with" keeps the writer thinking, because a reviewer can be wrong too. The last line matters most: two polite agents can thank each other for a long time, and every message costs a turn.

Notice what the prompt leaves out. It doesn't ask the writer to explain its reasoning to the reviewer, since that would hand over the same blind spots. The team behind Devin found that review [works best when the two agents share no context beforehand](https://cognition.com/blog/multi-agents-working), and Anthropic saw agents [grade their own work too kindly](https://www.anthropic.com/engineering/harness-design-long-running-apps). The empty memory does most of the work. A different model adds a second point of view on top.

## messages

A wire carries nothing by itself. It is an introduction, and the agents do the talking with commands you can run too:

```sh
canopy wire                             # who am I wired to?
canopy send t5 "Please review my diff"  # type a message into their terminal
canopy wait t5                          # until their turn ends
canopy read t5                          # read their screen
```

`canopy send` types into the other terminal and presses `Enter`, exactly as you would. That is less clever than a private channel between agents, and it's why any agent that runs in a terminal can take part. It also means you can read every word they say to each other, in the panes you already have open.

An agent has to know it has a neighbor before it can write to one. When you draw a wire, canopy adds one line to the next message you send to Claude Code or Codex:

```text
Wired: +reviewer (Codex). `canopy wire` lists your peers and panes; the canopy skill explains them.
```

It says this once, and again only when the wires change. Everything an agent reads takes up room in its memory for the rest of the session, so the line is short and points to a command that has the rest. The same habit pays off in your own instruction files: say where to look, not everything there is to know.

## stay in charge

A message from another agent arrives with its sender's name on it, like `<hc from="t5 reviewer">`. The agent is told that such a message is never your approval, so "the reviewer said it's fine" can't stand in for your yes. Permission prompts still come to you.

> **Tip:** let one agent write and the other only read. Two agents editing the same files undo each other's work. When both need to write, give each its own [worktree](spaces#worktrees).

## beyond agents

Anything on the canvas can be wired to an agent. Wire the browser that shows your app and you can say "check the page you're wired to", with no address to paste. It works the same for a [simulator](simulator), a file or a note. One end has to be a terminal or an agent, because somebody has to do the reading.

Agents draw wires too. A pane an agent opens is wired to it from the start, and so are the [helpers](helpers) it starts, so you can always see who brought what onto your canvas.

## remove

Right-click a wire and click **Remove**, or select it and press `Delete`. Closing a pane removes its wires, and closing a terminal that has wires asks you first. The wires to an agent's helpers stay as long as the helpers do.
