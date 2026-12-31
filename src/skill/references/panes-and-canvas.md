# Panes, wires, spaces and app commands

## Pane kinds

Everything on the canvas is a pane. Kinds: terminal and agent panes (ids are core
addresses like `t7`; a header's "pane 3" is a `number` in `canopy pane list`, not an id), and panes opened with
`canopy pane new`: `file` (text, DOCX, images, PDFs), `browser`, `sim`, and mod panes
such as `mod:note` (ids `p<N>`, never reused).

```sh
canopy pane new file /abs/or/relative/path.md [--no-wire]
canopy pane new mod:note [--no-wire]
canopy pane read p1        # <pane-content pane=... kind=...> text </pane-content>, cut at 256 KiB
canopy pane shot p1 [file.png]   # needs the pane on screen (browsers excepted)
canopy pane close p1       # a note holding text refuses: only the user closes it
```

- `read` on a PDF gives its page text. On an image it gives the path and pixel
  size, and on a DOCX it gives the body text.
- The canvas and open tabs refresh open previews when the file changes, including
  after an atomic save.
- A note's text is what `read` returns; mods save it with `canvas.pane_set`.
- To write in a note: `canopy do canvas.pane_set '{"pane":"<id>","props":{"text":"..."}}'`.
  Text the user wrote must stay whole in the new text: read it, then send it unchanged
  with yours before or after. You may replace text you wrote yourself. A note with text is
  the user's to close.
- Panes opened from a Canopy terminal are placed beside and wired to it by default; pass
  `--no-wire` to leave the new pane unwired.
- Panes you open never move the user's camera. One far off screen gets a toast.

## Where a pane goes

`--place canvas` (the default for `canopy pane new`), `--place panel` (a tab in front of
the canvas: browsers, sims and dockable mod panes such as `mod:changes`) or `--place pinned` (the screen's top right,
fixed while the canvas moves). Later: `canvas.pane_pin {pane, pinned?}`,
`canvas.pane_dock {pane, docked?}` makes any pane but a file a tab, terminals and agents included. `canvas.pane_color {pane, color}` takes a
palette name (`gray`, `red`, `orange`, `yellow`, `green`, `teal`, `blue`,
`purple`) or `#RRGGBB`; `null` inherits the space's hue.

## Wires and peers

A wire introduces two panes of one space so their agents can find each other. Spawned helpers are wired
to their parent; the user draws a wire by dragging a pane's side "+" onto another. Canopy carries no
messages: `canopy send t4 "<text>"` reaches a peer as `<hc from="tN name">...</hc>`, then
`canopy wait t4; canopy read t4 --lines 40` (with no window open, only your parent can be reached).
Point at files with `@path:lines`, do not paste them. Message a peer when the user asks or you are
blocked on something it owns; no reply is required.

```sh
canopy wire                                     # you, your peers and wired panes with their verbs
canopy do wire.connect '{"a":"t7","b":"p3"}'
canopy do wire.remove '{"a":"t7","b":"p3"}'  # both ends must be you, yours or wired to you; else ask the user to draw it
```

## Quotes and annotations

- The user selects lines in a file pane and sends them: they arrive pasted in
  your prompt as `@path:start-end` then the lines (a `> ` quote for Markdown, a
  fenced block otherwise), the path relative to your folder when it can be.
- PDF quotes from a wired preview are `@path page N` then the selected text.
- Browser and simulator annotations arrive as a submitted prompt: the annotated
  screenshot first (`@<png path>`), then numbered comments. Open the image.

## Plans and comments

A Claude Code or Codex proposal opens in a tab of the originating terminal's space, and review comments
go to the agent that wrote it. `canopy pane new plan docs/plan.md` opens an existing Markdown plan. To
revise, rewrite the file: Canopy brings it forward with changes marked and clears old comments. Unsent
comments survive restarts. A sent comment is `@/path/plan.md`, the quoted text after `> `, then the note.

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

A terminal you start with `hc` shows in the window only with the label `herdr.space=<id>`
(and optionally `herdr.tab=<id>`). Leave background workers unlabeled. Remote machines and mobile access are paused.

`canvas.tile` toggles tile view: a grid of the selected panes (two or more), else of all; off leaves the
panes where the grid was, side by side. `pane.split|close|zoom|go|swap` take canvas pane IDs on the canvas;
`canopy do pane.resize --direction right --px 40` resizes and `pane.equalize` evens the grid.
The user's splits grid the two panes and their Left/Right `pane.go` leaves a grid; yours do neither.
Zoom changes how large the user sees a pane; resize changes the space its content lays out in.
`canvas.fit_all` zooms out of tile view and keeps the grid on the canvas as one block; `canvas.tile` with
one of its panes selected opens it again, `canvas.ungroup {pane}` takes it apart.

## `canopy do`

`canopy do <command>` takes `--key value` arguments (JSON for arrays and objects) or one JSON object, and
prints the reply or `{"error": ...}` with exit 1. Unknown argument names fail and list the valid ones.
Target ids must be strings. Commands from an agent never open a dialog for missing arguments: give them all.
A successful launch means the terminal was created, not that its program works (an exit within two seconds
toasts the user). `canopy find <words>` or `canopy commands` lists commands; `canvas.close` asks the
user before closing a running agent.

## Local files

`file.rename|copy|move {from, to}` (`copy` and `move` take `into` for a free name in a folder),
`file.mkdir|new|trash|reveal|open|copy_path {path}` take absolute paths; `open` uses the system app and only
the orchestrator may `trash`. `file.mode {path, mode: "source" | "preview", pane?}` switches Markdown,
JSONL, HTML and SVG. `preview.external {path}` opens an image or PDF in Apple Preview. HTML opens in a
browser pane on macOS with scripts off and the network blocked, in Source elsewhere. Unsaved edits are kept
as a draft and closing asks; a save conflict pauses Auto save (`files.auto_save {on}`).

## Seeing the whole window

`canopy shot [file.png]` saves the window's last frame (default
`canopy-shot.png` here) and prints the path: the app's own rendering, even when
covered or minimized, no screen permission needed. Look at it before claiming a
visual change worked.

## Quick commands

The user's saved commands, global in `${CANOPY_HOME:-~/.config/canopy}/quick-commands.json` and per project
in `.canopy/commands.json`. Start them only when asked, on a canvas layout:

```sh
canopy do quick-commands.run '{"name":"compose up","terminal":"'"$HC_TERMINAL_ID"'"}'
hc ls --json --label canopy.command.name="compose up"   # its terminal, then canopy read it
canopy do quick-commands.stop '{"name":"compose up"}'
canopy do quick-commands.show '{"name":"compose up"}'   # show it to the user
```

`run` takes `name` or `id`, and `space` or `terminal` (that terminal's space; neither: the user's current one);
`scope` `global` or `space` searches one. `{"ok":true}` is receipt only: check `hc ls` for the terminal. If it is
missing, starting failed. The label `canopy.command.exit` is the last exit code (nonzero other than 130 or 143:
it failed).

## Visuals

When a picture explains better than text (a mockup, diagram, chart, flow, 3D
scene), draw it with your own design or visualization skills and write it to
`.canopy/visuals/<name>/index.<ext>` in the project (`<name>`: lowercase words
joined by dashes). Canopy is the drawing board: it opens the visual in a pane
wired to you, refreshes it on every save, and keeps a version each turn.

- `index.svg` (preferred) or `index.png|jpg|webp|gif` render natively. Give the
  parts of an SVG `id`s: comments name them.
- `index.html` is for what must run: interaction, animation, three.js. It shows
  as a still and goes live when the user enters it. Keep assets beside it
  and use relative paths; the network is blocked.
- Change a visual by rewriting its index file; a different extension replaces it.
- `canopy visual check <name>` says whether the file draws; a broken file never
  replaces the last good one on screen.
- `canopy visual ls [<name>]`, `show <name> [v3]`, `restore <name> v3`.

Comments arrive as one message per send:
`visual <name> v4 (@<file>)` then numbered lines such as
`1. #cta [x,y,w,h]: make this secondary`, where `#id` is the SVG element or
page selector and `[x,y,w,h]` is in the file's pixels. Revise the file; the
user sees the new version at once.
