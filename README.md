<h1>Canopy</h1>

<p align="center">
  <img src="assets/icons/canopy.svg" width="128" height="128" alt="Canopy icon">
</p>

<p align="center"><b>the canvas your coding agents work on.</b></p>

<p align="center">
  <a href="https://krishnapthm.github.io/canopy/docs/quick-start/">quick start</a> · <a href="https://krishnapthm.github.io/canopy/docs/">docs</a> · <a href="https://krishnapthm.github.io/canopy/docs/changelog/">changelog</a> · <a href="https://krishnapthm.github.io/canopy/llms.txt">llms.txt</a> · <a href="CONTRIBUTING.md">contributing</a>
</p>

canopy puts your coding agents, terminals, browser and an iOS simulator on a single figma like canvas. wire agents with browsers/simulators, let them interract, see which one is waiting on you, and open files. close the window and everything keeps running.

![Claude Code and Codex wired together on one canvas above a dev server and a test run, with the project's files on the left and the orchestrator on the right](docs/readme/hero.jpg)

## What you can do

### Everything is a pane

a project gets a space, and a space is a canvas. terminals, agents (Claude Code, Codex and any other CLI you have installed), web pages, iOS simulators, files, PDFs and notes are all panes on it. drag them, pan and pinch to zoom, or fit everything with `F`. above, Claude Code and Codex work side by side, with a dev server and a test run below them. see [panes](https://krishnapthm.github.io/canopy/docs/panes/) and [canvas](https://krishnapthm.github.io/canopy/docs/canvas/).

### Wire an agent to what it works on

a wire is the line between two panes. a browser or simulator opened by an agent is wired to it, so the agent can read the page, take a screenshot of it and reload it to check its own work, and two wired agents can message each other. see [wiring](https://krishnapthm.github.io/canopy/docs/wiring/) and [teach agents](https://krishnapthm.github.io/canopy/docs/teach-agents/).

### Point at the page instead of describing it

click **Annotate** on a browser pane, select the element that is wrong and say what you want. **Send** hands the agent the element, its selector and your note, and the fix shows up in the same pane.

![annotating the promo code field on a web page and sending the note to Claude Code](docs/readme/annotate-web.jpg)

### Mark up the iPhone app

a simulator pane runs the real iOS simulator. annotate freezes the screen, you draw a box or a label on it, and **Send** pastes the marked screenshot into the wired agent's prompt. with Expo or any dev server that hot reloads, the phone updates as soon as the agent saves. see [simulator](https://krishnapthm.github.io/canopy/docs/simulator/) and [quotes and comments](https://krishnapthm.github.io/canopy/docs/quotes-and-comments/).

![a box and a label drawn around the delivery rows of an iPhone checkout, about to be sent to Codex](docs/readme/annotate-ios.jpg)

### Review plans like a document

when Claude Code or Codex proposes a plan, canopy opens it beside the terminal as a rendered document instead of a wall of terminal text. select any passage to comment on it, edit the plan yourself, then **Request changes** or **Approve**. the agent waits for your answer. see [plan review](https://krishnapthm.github.io/canopy/docs/plan-review/).

![a Claude Code plan open for review, with a comment on one passage](docs/readme/plan-review.jpg)

### Ask the orchestrator

press `Cmd+Shift+O` (`Ctrl+Alt+O` on linux) and say what you want in plain words, such as "start a reviewer for the diff". it reads every pane, opens and arranges things, and hands coding work to helpers you can watch. it runs on the Claude Code or Codex you are signed in to, or a model endpoint you set up, and asks before it ends anything. see [orchestrator](https://krishnapthm.github.io/canopy/docs/orchestrator/).

### Know who needs you

every agent shows whether it is working, waiting for you or done. when one finishes or needs an answer while you are looking at something else, canopy tells you with a toast you can click to jump straight to it. see [agents](https://krishnapthm.github.io/canopy/docs/agents/).

### Canvas when you explore, tiles when you focus

select your terminals and press `Cmd+Shift+G` for tile view, a plain grid of the selected panes. press it again and the canvas comes back exactly as you left it. see [canvas](https://krishnapthm.github.io/canopy/docs/canvas/#tile-view).

### Nothing dies with the window

your terminals and agents run in herdr-core, a small background program. close canopy, update it or let it crash, and they keep working. open it again and everything is where you left it.

## Install

macOS (apple silicon) is tested. linux builds exist but are untested.

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

the installer also sets up herdr-core if you don't have it yet. open canopy from your apps or run `canopy`, then follow the [quick start](https://krishnapthm.github.io/canopy/docs/quick-start/) to set up your first canvas.

canopy tells you when a newer release exists (once, when it opens) and `canopy update` installs it. running the install command again does the same. never automatic: see [updating](https://krishnapthm.github.io/canopy/docs/updating/), including how to turn the check off.

<details>
<summary>uninstall</summary>

delete the app, its command-line link and its config in `~/.config/canopy`.

on macOS the app is `~/Applications/Canopy.app` and the link is `~/.local/bin/canopy`.

on linux, remove `~/.local/share/canopy`, `~/.local/bin/canopy`, `~/.local/share/applications/canopy.desktop` and `~/.local/share/icons/hicolor/scalable/apps/canopy.svg`.

herdr-core is the engine herdr runs on too, so keep it if you use herdr. if you only installed it for canopy, run `hc server stop` to stop it, which ends any terminals still running in it. then delete `~/.local/bin/herdr-core`, `~/.local/bin/hc`, `~/.config/herdr-core` and `~/.local/state/herdr-core`, plus `~/.local/share/herdr-core` on macOS.

</details>

## Requirements

- [rust](https://rustup.rs) 1.95 or newer
- [zig](https://ziglang.org/download/) 0.16
- macOS: Xcode 26 or its command line tools, for the macOS 26 SDK
- [herdr-core](https://github.com/herdrdev/herdr-core), which runs your terminals

on linux you also need the system libraries for windowing and fonts. the docs' [build from source](https://krishnapthm.github.io/canopy/docs/build-from-source/) page lists them.

## Build and run locally

```sh
git clone https://github.com/Krishnapthm/canopy.git
cd canopy
cargo build --locked
scripts/dev
```

`--locked` builds exactly the dependency versions pinned in `Cargo.lock`. `scripts/dev` opens a development window with its own scratch home and core, so it never touches your installed canopy. close the window, then run `scripts/dev-stop`.

the landing page is plain files in `site/`, with no build step. to preview it at http://localhost:4000, run `python3 -m http.server -d site 4000`.

the docs site lives in `docs/site`. to preview it at http://localhost:3000/canopy/docs/, with [Bun](https://bun.sh) installed:

```sh
cd docs/site
bun install
bun run dev
```

## Built on herdr

canopy is a fork of [herdr-app](https://github.com/herdrdev/herdr-app), and every terminal in canopy runs on [herdr-core](https://github.com/herdrdev/herdr-core). both are made by [herdr](https://github.com/herdrdev). if you like canopy, give herdr a try too.

## License

canopy is licensed under Apache-2.0, like herdr-app. see [LICENSE](LICENSE), [NOTICE](NOTICE) and [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES).
