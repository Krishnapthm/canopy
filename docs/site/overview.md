# canopy

> canopy is a free, open source agentic development environment (ADE) for macOS. It puts coding agents such as Claude Code and Codex on one infinite canvas, next to terminals, browsers, iOS simulators, files and notes, and lets the agents use those panes to run, test and fix what they build.

### Facts

- **What it is:** a desktop app, written in Rust with GPUI, for running several coding agents side by side and checking their work in one place.
- **Platform:** macOS on Apple silicon. Ubuntu and Windows are planned. Linux builds exist but are untested. Intel Macs are not supported by the installer.
- **Price and license:** free, Apache-2.0.
- **Status:** very early and in active development.
- **Source code:** https://github.com/Krishnapthm/canopy
- **Website:** https://krishnapthm.github.io/canopy/
- **Agents it runs:** any coding agent CLI that runs in a terminal. It lists the ones you have installed, including Claude Code, Codex, Cursor, Copilot, Gemini, Amp, Pi and OpenCode. Claude Code and Codex get the deepest integration.
- **Accounts:** agents run as you installed them, with your own login and subscription. canopy has no account of its own.
- **Privacy:** no telemetry. canopy itself uses the network only for the update check, a model API you set up, and dictation through a provider you choose.
- **Related projects:** canopy is a fork of herdr-app (https://github.com/herdrdev/herdr-app) and runs its terminals in herdr-core (https://github.com/herdrdev/herdr-core).

### Install

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

This installs the app to `~/Applications/Canopy.app`, the command to `~/.local/bin/canopy`, and herdr-core if it is missing. You also need at least one coding agent CLI, installed and signed in. `canopy update` installs a newer release.

### Features

- **Infinite canvas:** pan, zoom and arrange terminals, agents, browsers, simulators, files, images, PDFs and notes as panes. Each project gets a space with a canvas of its own. Tile view lines the panes up in a grid.
- **Agent status:** see which agent is working, which is done and which needs you, and get a notification when one wants an answer.
- **Sessions that keep running:** herdr-core, a background program, owns the terminals, so agents keep working when canopy quits, updates or crashes. Restarting the Mac ends them.
- **Wiring:** draw a wire between two agents and they can message each other, for example one writing code and one reviewing it. Wire an agent to a browser, simulator or file and it can read that pane.
- **Helpers:** an agent can start other agents with `canopy spawn`, each in its own visible pane. Claude Code can run Codex helpers.
- **Orchestrator:** an AI chat beside the canvas that opens panes, starts and messages agents and arranges the window when you ask in plain words. It runs on your Claude Code or Codex subscription, or on a model API, including a local Ollama server.
- **Browser panes:** preview a dev server beside the agent that builds it. The agent can read and screenshot the page. Click an element to annotate it, and the agent gets the element, the address, your note and a marked-up picture.
- **iOS simulators and Android phones:** a live device on the canvas that you and your agents can tap, type on and screenshot. Simulators need Xcode. Android phones connect over USB or Wi-Fi and are experimental.
- **Verification:** a helper tries your app on a simulator, or looks it over in a browser pane, then reports each check as passed or failed, with screenshots if it took them.
- **Plan review:** plans from Claude Code and Codex open as rendered documents. Comment, edit, then approve or request changes.
- **Comments and quotes:** comment on code, diffs, web pages, images and PDFs, and send the comments to an agent with their exact location.
- **Visuals:** agents draw mockups, diagrams, charts and 3D scenes in a pane that redraws when the file changes.
- **Voice dictation:** on-device Apple speech recognition on macOS 26 or later, or OpenAI, ElevenLabs or a local server.
- **Mods:** add pane kinds or change the window with small JavaScript files, written by you or an agent.
- **Command line:** the `canopy` command lets agents and scripts open, read and control panes.
- **Low memory use:** 54 MB with nothing open and 85 MB with a working set of panes, measured on an M2 MacBook Air.

### Common questions

- **How do I run several Claude Code or Codex sessions side by side?** Open each one from the **Agent** menu. Every session is a pane on the canvas, with its status shown.
- **How do agents use canopy?** Claude Code and Codex get a canopy skill from the app. For any other agent, `canopy --skill` prints the whole guide.
- **Can an agent check its own work?** Yes. `canopy pane new browser localhost:3000 --wire` opens a page beside it, `canopy pane read` returns the page's text and `canopy pane shot` a screenshot.
- **Is canopy a code editor?** No. It opens and edits files, but it is built around agents and terminals and works alongside your editor.
