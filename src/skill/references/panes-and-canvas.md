# Panes, wires, spaces and app commands

## Pane kinds

Everything on the canvas is a pane. Kinds: terminal and agent panes (ids are core
addresses like `t7`), and panes opened with
`canopy pane new`: `file` (text, DOCX, images, PDFs), `browser`, `sim`, and mod panes
such as `mod:note` (ids `p<N>`, never reused).

```sh
canopy pane new file /abs/or/relative/path.md [--no-wire]
canopy pane new mod:note [--no-wire]
canopy pane read p1        # <pane-content pane=... kind=...> text </pane-content>, cut at 256 KiB
canopy pane shot p1 [file.png]   # needs the pane on screen (browsers excepted)
canopy pane close p1       # a note holding text refuses: only the person closes it
```

- `read` on a PDF gives its page text. On an image it gives the path and pixel
  size, and on a DOCX it gives the body text.
- The canvas and open tabs refresh open previews when the file changes, including
  after an atomic save.
- A note's text is what `read` returns; mods save it with `canvas.pane_set`.
- To write in a note: `canopy do canvas.pane_set '{"pane":"<id>","props":{"text":"..."}}'`.
  Text the person wrote must stay whole in the new text: read it, then send it unchanged
  with yours before or after. You may replace text you wrote yourself. A note with text is
  the person's to close.
- Panes opened from a Canopy terminal are placed beside and wired to it by default; pass
  `--no-wire` to leave the new pane unwired.
- Panes you open never move the person's camera. One far off screen gets a toast.

## Where a pane goes

`--place canvas` (the default for `canopy pane new`), `--place panel` (a tab in front of
the canvas: browsers, sims and dockable mod panes such as `mod:changes`) or `--place pinned` (the screen's top right,
fixed while the canvas moves). Later: `canvas.pane_pin {pane, pinned?}`,
`canvas.pane_dock {pane, docked?}`. `canvas.pane_color {pane, color}` takes a
palette name (`gray`, `red`, `orange`, `yellow`, `green`, `teal`, `blue`,
`purple`) or `#RRGGBB`; `null` inherits the space's hue.

## Wires

A wire introduces two panes in the same space so their agents can find each
other. With no window open, `canopy send` reaches only your parent. Canopy carries no messages; agents use `canopy send`, and a message arrives as
`<hc from="tN name">...</hc>`. Spawned helpers are wired to their
parent already. The person draws a wire by dragging a pane's side "+" onto another.

```sh
canopy wire                                     # you, your peers and wired panes with their verbs
canopy do wire.connect '{"a":"t7","b":"p3"}'
canopy do wire.remove '{"a":"t7","b":"p3"}'  # both ends must be you, yours or wired to you; else ask the user to draw it
```

## Quotes and annotations

- The person selects lines in a file pane and sends them: they arrive pasted in
  your prompt as `@path:start-end` then the lines (a `> ` quote for Markdown, a
  fenced block otherwise), the path relative to your folder when it can be.
- Browser and simulator annotations arrive as a submitted prompt: the annotated
  screenshot first (`@<png path>`), then numbered comments. Open the image.

## Spaces, tabs and splits

New spaces and tabs show at once: create them only when asked, and always give
them a clear name. As an agent, `--argv` takes only an installed agent's command as
listed in programs.json (`["claude"]`), or nothing for a shell; anything else is refused.

```sh
canopy do space.new --name api --folder /path/to/api
canopy do tab.new --name "fix login" --argv '["claude"]' --task "Look at the login bug"
canopy do pane.split --direction right --pane p12
canopy do agent.focus --terminal t7        # on the canvas: also enters that pane

```

Remote machines and mobile access are paused. Local macOS Simulator panes remain available.


A terminal you start with `hc` shows in the window only with the label
`herdr.space=<id>` (and optionally `herdr.tab=<id>`). Leave background workers
unlabeled.

Terminal and agent panes show their program, folder and branch in the
header. The split, zoom and close buttons call the same `pane.*` commands.
In tile view, drop the grip over another tiled pane to swap their positions.

`canvas.fit_all` zooms out of tile view and leaves the grid on the canvas as one block. `canvas.tile`
with one of its panes selected opens it again, and `canvas.ungroup` with a `pane` takes it apart.

## `canopy do`

`canopy do <command>` takes `--key value` arguments (JSON for arrays and objects)
or one JSON object, and prints the reply (`{"pane": ..., "terminal": ...}`) or
`{"error": ...}` with exit 1. Unknown argument names fail and list the valid ones.
Target ids (`id`, `pane`, `space`, `target`, `terminal`) must be strings. Commands
from an agent never open a dialog asking for missing arguments: give them all.

A successful launch reply means the terminal was created, not that its program
works. If it exits within two seconds, the window shows a toast with the exit
code and last lines.

Useful canvas commands: `canvas.fit` (fit the space in view, or back; one selected pane fills the
middle with the others in a row beside it, only on screen: their saved places do not change),
`canvas.arrange {layout?: "tidy" | "row" | "column" | "wires"}`,
`canvas.zoom_in`, `canvas.zoom_out`, `canvas.zoom_reset`, `canvas.expand {terminal?}`,
`canvas.close {pane}` (running agents ask the person first), `canvas.note_new {point?}`,
`panel.close`. `canopy commands` lists everything.

## Local files

`file.rename {from, to}`, `file.copy {from, to | into}`, `file.move {from, to | into}`,
`file.mkdir {path}`, `file.new {path}`, `file.trash {path}`, `file.reveal {path}`, `file.open {path}` (the system default app)
take absolute paths; `into` picks a free name inside a folder. Only the orchestrator may run
`file.trash` through Canopy.
`file.mode {path, mode: "source" | "preview", pane?}` switches Markdown, JSONL,
HTML and SVG between source and preview. On macOS, `preview.external {path}`
opens an image or PDF in Apple Preview.
HTML opens in a browser pane on macOS, with the page's scripts off and network loads
blocked, and in Source on Linux and Windows. Editing a
file keeps a draft: closing a file pane or its tab with unsaved edits asks first, and a
save conflict keeps the draft and pauses Auto save (`files.auto_save {on}`).
`file.copy_path {path}` copies a file's absolute path to the clipboard.

## Seeing the whole window

`canopy shot [file.png]` saves the window's last frame (default
`canopy-shot.png` here) and prints the path: the app's own rendering, even when
covered or minimized, no screen permission needed. Look at it before claiming a
visual change worked.

## Quick commands

The person's saved commands: global ones in the app home, and each project's
own in `.canopy/commands.json` in its folder. Start them only when asked.
Run these from your own terminal:

```sh
cat "${CANOPY_HOME:-$HOME/.config/canopy}/quick-commands.json"    # global commands
cat .canopy/commands.json                                       # this project's commands
canopy do quick-commands.run '{"name":"compose up","terminal":"'"$HC_TERMINAL_ID"'"}'
hc ls --json --label canopy.command.name="compose up"           # find its terminal
canopy read <t> --lines 200                                         # its output
hc get <t> --json                                               # labels: canopy.command.exit is the last exit code
canopy do quick-commands.stop '{"name":"compose up"}'            # or: hc kill <t>
canopy do quick-commands.show '{"name":"compose up"}'            # show it to the person
```

- Use `name` or `id` with `run`, plus optional `space` or `terminal`.
  Pass `terminal` to use that terminal's space. Omit both `space` and
  `terminal` to use the person's current space. The space's own commands
  are searched first; pass `"scope":"global"` or `"scope":"space"` to search one.
- A nonzero `canopy.command.exit` (other than 130 or 143, an interrupt) means
  the last run failed; the person got an error toast.
- Treat `{"ok":true}` as receipt only. Check `hc ls --json` within a second
  for the terminal. If it is missing, starting failed and the person got a toast.
- Use these commands while a canvas layout is shown.

## Visuals

When a picture explains better than text (a mockup, diagram, chart, flow, 3D
scene), draw it with your own design or visualization skills and write it to
`.canopy/visuals/<name>/index.<ext>` in the project (`<name>`: lowercase words
joined by dashes). Canopy is the drawing board: it opens the visual in a pane
wired to you, refreshes it on every save, and keeps a version each turn.

- `index.svg` (preferred) or `index.png|jpg|webp|gif` render natively. Give the
  parts of an SVG `id`s: comments name them.
- `index.html` is for what must run: interaction, animation, three.js. It shows
  as a still and goes live when the person enters it. Keep assets beside it
  and use relative paths; the network is blocked.
- Change a visual by rewriting its index file; a different extension replaces it.
- `canopy visual check <name>` says whether the file draws; a broken file never
  replaces the last good one on screen.
- `canopy visual ls [<name>]`, `show <name> [v3]`, `restore <name> v3`.

Comments arrive as one message per send:
`visual <name> v4 (@<file>)` then numbered lines such as
`1. #cta [x,y,w,h]: make this secondary`, where `#id` is the SVG element or
page selector and `[x,y,w,h]` is in the file's pixels. Revise the file; the
person sees the new version at once.
