# Quick Start

In this tutorial you open one of your projects in Canopy, start an agent, then add a second agent and wire the two together so one can review the other's work. It takes about fifteen minutes. You need Canopy installed and at least one coding agent CLI, such as Claude Code or Codex, that already works in your terminal.

If you have not installed Canopy yet, run the one-line installer from the [README](https://github.com/Krishnapthm/canopy#install). It also installs [herdr-core](herdr-core), the background program that runs your terminals.

## 1. Get through the welcome

Open Canopy from your applications, or run `canopy` in a terminal. The first time, a **Welcome to Canopy** dialog shows one short page:

- **Everything side by side.** Terminals, agents, browsers and files sit on one canvas.
- **Ask in plain words.** Claude Code and Codex load the Canopy skill when you start them here, so you can ask for panes and helpers.
- **Agents can start helpers.** Helpers appear on the canvas, wired to the agent that asked.
- **Work keeps running.** Your terminals live in [herdr-core](herdr-core), not in the window, so closing Canopy never stops them.

![The Welcome to Canopy dialog over an empty Home screen](images/quick-start-1.png)

Pick light or dark appearance and a size, then click **Open a space** to go to the next step. Press `Esc` or click the **x** to skip; the command palette's **Welcome** command shows it again.

## 2. Open your project as a space

A space is Canopy's room for one project: a folder, a name, a color, and its own canvas where everything for that project lives.

1. In the dialog that opens, click **Open space** (if Canopy lists folders you used before, you can click one of those instead and skip to the end).
2. Next to **Folder**, click **Add**, then **Choose**, and pick your project's folder.
3. Optionally type a **Name**. Without one, the space takes the folder's name.
4. Click **Open space**.

You now see an empty canvas with a short list of keys in the middle: `N` for a new terminal, `Shift+N` for a new agent, `Cmd+K` to jump to a pane, `Cmd+Shift+P` for the command palette (`Ctrl` instead of `Cmd` on Linux and Windows) and `F` to fit every pane on screen. Along the top is the top strip, with **Home** (the house icon) and a tab for your new space. At the bottom is the toolbar, a floating row of icon buttons that creates new panes.

![An empty space: the top strip with a space tab, the key hints in the middle and the toolbar at the bottom](images/quick-start-2.png)

The toolbar buttons have no labels. Hover one to see its name and shortcut. From left to right they are **Select**, **Hand (pan)**, **Terminal**, **Agent** (the robot), **Open file**, **Note** and **Connect**. [Toolbar and Helper Bar](Toolbar-and-Helper-Bar) shows each one.

## 3. Start an agent

1. Click **Agent** (the robot icon) on the toolbar, or press `Shift+N` on the empty canvas. The menu lists every agent CLI Canopy found on your computer.
2. Click the one you want. A new pane appears on the canvas with the agent starting in your project folder.
3. Double-click the pane so your typing goes to it, and give the agent something real but small to do. For example:

   ```text
   Add a --verbose flag to the CLI that prints each step, and update the README.
   ```

While the agent works, a spinner turns next to its name. If it stops to ask you something, such as permission to run a command, the spinner becomes a bell, and Canopy plays a sound and shows a toast if you are looking elsewhere. That is the core loop of Canopy: start work, look away, come back when something needs you. [Agents](Agents) covers the states in detail.

A note on the keyboard: a single click on a pane only selects it, so you can move it. A double-click enters it, and then your typing goes to that agent. To get back to arranging panes, press `Cmd+Esc` (`Ctrl+Esc` on Linux and Windows) or click empty canvas. [Concepts](Concepts#typing-into-a-pane-and-canvas-mode) explains why there are two modes.

## 4. Add a reviewer and wire it

Now give the first agent a colleague.

1. Click **Agent** (the robot icon) on the toolbar again and start a second agent. It can be the same CLI or a different one.
2. Hover over the first agent's pane. Small **+** handles appear on its edges.
3. Drag from a **+** handle to the second agent's pane and let go. A line now joins the two panes.

![A space with a terminal wired to a second terminal and to a README pane](images/quick-start-3.png)

The picture shows plain panes; yours will be two agents. That line is a wire. It is an introduction: each agent can now run `canopy wire` to learn who it is wired to and how to reach them. Wires do not move any text by themselves. The agents message each other through herdr-core's `hc send` command when you ask them to.

## 5. Ask for a review

Once the first agent has finished its change, double-click the second agent and type:

```text
The agent you're wired to just added a --verbose flag. Review its change
(git diff) and send it your findings.
```

Watch what happens. The reviewer runs `canopy wire` to find its peer, reads the diff, and sends its review with `hc send`. The review appears as a message in the first agent's pane, wrapped in `<hc from="...">` so the first agent knows it came from a peer and not from you. Canopy's instructions tell agents that a peer message is never your approval, so the first agent should still ask you before doing anything risky.

[Pair Agents](Pair-Agents) goes much further with this pattern.

## 6. Point at a line instead of describing it

Last, try a quote. Quotes let you show an agent exactly what you mean.

1. Click **Open file** (the page with a plus) on the toolbar and open the `README.md` you just had changed.
2. In the file pane, select a few lines with the mouse.
3. Click the quote icon that appears next to the selection.
4. The menu lists your running agents. Type a request such as `Make this shorter` in **Add a message (optional)**, then click an agent.

The agent's prompt now holds the file path, the line numbers, the selected text and your message. Canopy pastes it but does not press `Enter`, so you can read or edit it before you send it.

## What you learned

You opened a project as a **space**, started **agents** as panes on its **canvas**, watched their state, joined two of them with a **wire** so they could message each other, and sent one a **quote**. Those five ideas are most of Canopy.

Where to go next:

- [Concepts](Concepts) builds the full mental model in ten minutes of reading.
- [Canvas](Canvas) shows how to arrange panes, tile them and fit them to the screen.
- [Point Agents at Things](Point-Agents-at-Things) shows quotes from browsers, images, PDFs and simulators.
- [Keys and Mouse](Keys-and-Mouse) lists every shortcut. Press `?` on the canvas to see them in the app.
