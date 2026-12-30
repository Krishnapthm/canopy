---
title: connecting two agents
description: Connect two agents so they can message each other, through herdr-core.
---

A wire is a line between two panes that lets the agent in one work with the other. Wire two agents and they can message each other. Wire an agent to a browser or a file and it can find and read that pane.

Use it to have one agent check another's work. An agent reviewing its own code remembers why it made each choice, so it tends to approve them. A second agent sees only the code. Without a wire, you copy the diff and the answer between terminals yourself.

![The pointer drags a dot from a Claude Code pane onto a Codex pane and a wire stays between them. Claude Code asks for a review over it, and Codex answers with one finding](shots/wire)

## drawing a wire

1. Hover a pane until the **+** dots appear on its sides.
2. Drag a dot onto the other pane, or click the dot and then click the pane.

**Connect** on the toolbar shows the dots on every pane. From the keyboard, select a pane in canvas mode, press `c`, move with `h` `j` `k` `l`, then press `Enter`.

Both panes have to be in the same space, and one end has to be a terminal or an agent. Quick command panes cannot be wired.

The wire itself carries nothing. canopy saves it as a pair of panes, and uses it to tell each agent who its peers are and to decide who `canopy send` may message. An agent can message only the ones it is wired to or started itself. The [orchestrator](orchestrator) can message any. This check catches mistakes. It is not a security wall, since a program can call [herdr-core](https://herdr.dev/core) directly.

Claude Code and Codex learn about the wire from a hook, a command they run at set moments. When a session starts, and on your next prompt after the wires change, the hook adds a line like this.

```text
Wired: +reviewer (Codex). `canopy wire` lists your peers and panes; the canopy skill explains them.
```

It stays silent the rest of the time. Everything an agent reads takes up space in its context until the session ends, so the line names the peer and points to a command for the details.

## sending messages between wired agents

Ask in plain words, such as "ask the agent you're wired to for a review". The agent runs these commands, and you can run them too.

```sh
canopy wire                             # list who you are wired to
canopy send t5 "Please review my diff"  # send a message to terminal t5
canopy wait t5                          # wait until its turn ends
canopy read t5                          # read its screen
```

herdr-core does the delivery. It is the background program that runs every terminal in canopy, so it can type into one and read the screen of another. This is what happens to a message.

1. The agent runs `canopy send`. canopy checks the wire, then hands the text to herdr-core with `hc send`.
2. herdr-core waits until you have stopped typing in the other terminal for 3 seconds. If you left a half-written prompt there, it waits until you send or clear it, or for a minute after your last key.
3. It adds the sender, pastes the text and presses `Enter`. The other agent gets a normal prompt such as `<hc from="t1 claude">Please review my diff</hc>`.
4. The first agent runs `canopy wait`. Agents report when they start and stop working, and herdr-core keeps that status, so the wait ends when the other agent's turn does. It also ends as soon as a reply arrives. After 3 minutes it returns anyway, so the agent can check in and wait again.

Messages are typed text, not a private channel. That way any agent that runs in a terminal can take part, and you can read the whole exchange in the two panes. The cost is that each message uses a turn of the agent that gets it.

If the other agent is waiting on a permission prompt, herdr-core refuses the message, because typing would answer the prompt. canopy's skill also tells agents that a message from another agent is never your approval.

## having one agent review another

Start Claude Code and Codex in the same space, wire them, and send this to Claude Code.

```text
The Codex agent you're wired to is your reviewer.
Add rate limiting to the /login endpoint. When you think it's done,
ask the reviewer to check your diff. Fix what you agree with and repeat.
Stop when there are no blocking findings, then summarize for me.
```

- **"Fix what you agree with"** keeps the writer thinking, because a reviewer can be wrong.
- **"Stop when"** ends the loop. Without it, two agents can keep replying to each other and use up turns.
- It doesn't ask the writer to explain its reasoning. Cognition found that review [works best when the agents share no context beforehand](https://cognition.com/blog/multi-agents-working).

> **Tip:** let one agent write and the other only read. Two agents editing the same files undo each other's work. When both need to write, give each its own [worktree](spaces#working-on-two-branches-with-worktrees).

## wiring an agent to other panes

Wire an agent to a browser, [simulator](simulator), file or note, and you can say "check the page you're wired to" without pasting an address. A pane an agent opens is wired to it from the start, and so are the [helpers](helpers) it starts.

## what removes a wire

Right-click a wire and click **Remove**, or select it with no pane selected and press `Delete`. Closing a pane removes its wires. Closing a terminal that has wires asks first whether to cut them or to close the wired panes too.

The wire between an agent and its [helper](helpers) cannot be removed. It lasts as long as the helper does, and [closing the parent ends the helper](helpers#what-closing-the-parent-stops).
