# Visuals

A visual is anything an agent draws to show you something: a screen mockup, an architecture
diagram, a chart, a flow, a three.js scene. It opens in its own pane beside the agent. You mark
the part you want changed, send it, and the agent redraws it. Canopy keeps every version, so
you can say "go back to v2" or "like v3, but with the sidebar on the right".

Canopy is only the drawing board. It does not teach agents how to draw. Each agent uses its
own design and visualization skills (whatever you have installed for Claude Code, Codex or any
other agent) and writes the result to a file. Canopy shows that file, versions it and brings
your comments back.

Ask in plain words:

```text
Mock up the billing settings screen we just discussed, with the failed-payment state.
Draw how a checkout request moves through web, orders-api and the fulfilment queue.
Show the warehouse layout as a 3D scene I can rotate.
```

## How it works

The agent writes one file, `.canopy/visuals/<name>/index.<ext>`, in your project. The moment it
does, a visual pane opens beside the agent and is wired to it, so `canopy wire` lists it among
the agent's panes. Every later save shows up at once. When the agent's turn ends, Canopy keeps
that file as a version.

| File | How the pane draws it |
| --- | --- |
| `index.svg` | natively; marked regions name the SVG elements under them |
| `index.png`, `.jpg`, `.webp`, `.gif` | natively |
| `index.html` | a still on the canvas; double-click to go live (scripts, animation, WebGL) |

SVG is the best fit for mockups and diagrams. HTML is for what has to run, such as a 3D model
you rotate. Changing the extension (say from `index.svg` to `index.html`) switches the visual
to the new file.

Agents learn this from a short section of the `canopy` skill and one sentence in their launch
note (see [Agent Setup](Agent-Setup)). After each tool an agent uses, Canopy's hook checks the
project's `.canopy/visuals` folder, so a new visual opens while the agent is still working.
Agents without hooks get the same at the end of their turn.

## A redraw never shows a broken picture

A new file replaces the old one on screen only once it draws. While a slow redraw is under way
the pane says **Redrawing**. If the new SVG does not parse, an image does not decode or a page
throws a script error, the pane keeps the last good version and says why, for example
`Kept the last good version: the SVG does not parse`. The agent can run
`canopy visual check <name>` to see the same reason.

## Point at what to change

On an SVG or image, drag a box over the part you mean and type a comment. **Comment on visual**
in the helper bar comments on the whole drawing. On a live HTML visual, annotate the page as in
a [browser pane](Browser). Add as many comments as you like, then send them.

The agent receives one short message, with no screenshot:

```text
visual billing v3 (@/work/shop/.canopy/visuals/billing/v3.svg)
1. #retry-button [412,388,96,32]: make this the primary action
2. #invoice-list [40,460,720,300]: show the last six months, not three
```

`#retry-button` is the SVG element's id (so agents should give the parts of an SVG ids) and the
numbers are the region in the file's pixels. Comments belong to the visual, not one file. They
survive switching versions, and each remembers the version it was made on.

If the agent that drew the visual is gone (you closed its terminal, or it ended), sending
resumes that agent's session with your comments as its first message, in a new terminal in the
same space. When Canopy has no session to resume, or other agents are running, you choose who
gets the comments.

## Versions

**Versions** in the helper bar lists **Latest** and the newest versions with their age. Pick one
to see it in the same pane. On an older version, **Restore** makes it the latest again. Your
current file is kept as a version first, so nothing is lost. From a terminal:

```sh
canopy visual ls                  # every visual here, newest first
canopy visual ls billing          # its versions
canopy visual show billing v2     # show v2 in its pane
canopy visual restore billing v2  # make v2 the latest again
```

**Open outside Canopy** opens the shown file in your default app: a browser for HTML, your
image viewer for SVG and PNG. That is also how you export a visual.

## Where visuals live

```text
your-project/
  .canopy/visuals/
    .gitignore          # "*", written once, so visuals stay out of git
    billing/
      index.svg         # the file the agent edits
      v1.svg v2.svg     # versions Canopy keeps
      drawn-by.json     # the agent and session that drew it
```

Visuals are ordinary files in your project, so they outlive any agent session. Clearing an
agent's context or deleting its session loses nothing: the next comment message names the file,
so a fresh session can pick it up. Delete a visual's folder to remove it.

## Settings

In `[visuals]` of config.toml (see the [Config Reference](Config-Reference)):

| Key | Default | What it does |
| --- | --- | --- |
| `version_on` | `"turn"` | When a version is kept: `"turn"` once when an agent's turn ends, `"save"` on every saved change. |
| `keep` | `50` | Versions kept per visual. The oldest go first; `0` keeps all. |
| `gitignore` | `true` | Write `.canopy/visuals/.gitignore` when Canopy first opens a project's visuals. |
| `open_live` | `"pane"` | Where an HTML visual goes live: `"pane"` inside its pane, `"external"` in the system browser. |
| `new_version_toast` | `"away"` | Toast a new version: `"away"` only when its pane is off screen, `"always"` or `"off"`. |

## HTML visuals on Linux

Linux has no web view Canopy can embed, so an HTML visual's still is drawn by a browser you
already have: Chromium, Chrome, Brave, Edge or Firefox, found on your `PATH`, run headless with
network access blocked. Double-click opens the page in your system browser. Without any of
these browsers the pane says so, and SVG and image visuals work as everywhere else.

## Limits and privacy

- Visuals never leave your machine. A live HTML visual cannot reach the network, so it must
  keep its scripts, models and textures beside `index.html` and load them by relative path.
- Only the index file is versioned. Assets beside it are shared by every version.
- The Versions menu lists the 12 newest; `canopy visual ls <name>` lists all.

## Troubleshooting

- **A visual did not open.** The agent must write to `.canopy/visuals/<name>/index.<ext>`, with
  `<name>` in lowercase words joined by dashes. Run `canopy visual ls` in the project to see what
  Canopy finds.
- **The pane says it kept the last good version.** The new file does not draw. The reason is in
  the pane, and `canopy visual check <name>` prints it for the agent.
- **An HTML visual stays on "Drawing…" on Linux.** No supported browser is on your `PATH`.

## See also

- [Let Agents Show You](Let-Agents-Show-You), for panes agents open to show their work
- [Images and PDFs](Images-and-PDFs), for commenting on images you open yourself
- [Agent Setup](Agent-Setup), for the skill, note and hooks agents get
