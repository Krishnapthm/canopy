---
name: canopy-photos
description: How to make the pictures in canopy's docs, as art-directed frames of the approved docked and islands designs running live. Use this whenever you add, replace, crop, reframe or review a picture, screenshot, hero image or product shot of canopy for the docs, the site or a README, even if the request only says "this picture looks cramped", "zoom in on the toolbar" or "do the next one".
---

# Framing canopy

Work like a product photographer, not a UI designer. The interface is a finished object, like a car in an early
2000s German catalog. You choose what to show and where the frame ends. You never repaint the car.

A picture here is **never an image file**. It is the real design, running in the page and seen through a crop, so
it stays sharp however far a reader zooms. Nobody can click, select or focus anything in it.

Everything is in `docs/site/public/designs/`.

- `docked.dc.html` and `islands.dc.html` are the maintainer's approved designs, copied from Claude Design. They are
  working apps at 1440x900. Never edit them, not even to fix something.
- `support.js` runs them outside Claude Design, and `view.html` is the page that opens one.
- `frames.json` has one recipe per picture. Most new pictures need only that.

`docs/site/lib/parts.ts` draws what the app has and the designs do not, such as a menu, a question or the Settings window, inside
the running design.

Every terminal, whether Claude Code, Codex or zsh, is drawn by one engine, `tui()` in `site/js/tui.js`, from the
maintainer's "Agent TUI kit" design. Its text sits on the app's own cell grid, 14px medium. Never write terminal text as HTML.
For a picture of a pane on its own, `P.pane({ agent: 'claude' | 'codex' | 'zsh', ... })` in `site/js/parts.js` is the whole pane,
with its header, buttons and the small connection dots. `docs/site/scenes/terminal.js` is the example to copy.

`scripts/preview.ts` shows you a frame before it is on a page. It needs Bun and Google Chrome.

## 1. Say what the picture is about

Read the page the picture is on and the sentence around it, then finish this in one line, before you look at
any coordinates: "This is a picture of ___, and the reader should notice ___." One subject. If you need an
"and", choose the half the page is about.

Then pick the distance.

| distance | for | crop width | 13px text reads as |
|---|---|---|---|
| **whole window** | the app, the canvas, a layout, Home | 1440, always `[0, 0, 1440, 900]` | 7.8px |
| **region** | one panel or a group of panes with what is around it | 700 to 1000 | 11 to 16px |
| **close-up** | one control, card, menu or line | 360 to 640 | 18 to 31px |

The whole window is only for a picture whose subject is the canvas, a layout or the whole app, or whose meaning is how several panes
connect. There, nothing is cropped away. **Everything else is a close-up**, one feature, large, with the rest of the window running
off the frame. A whole window around one card or menu is the most common mistake. When a subject is too wide for its row in this table, the size rule in step 3
wins: a 560 wide card needs a frame about 750 wide.

Use docked, which is what a new user sees. Use islands for the pages about islands, or when the maintainer asks.

## 2. Put the design in the right state

A recipe is `{ "layout", "scene", "theme", "state", "panes", "crop", "try" }`. Only `layout` and `crop` are required.

`scene` is a state the design already has. The default is `all`.

| scene | shows |
|---|---|
| `all` | four panes on the canvas, files, orchestrator with an approval card |
| `focus` | one pane fitted between the panels |
| `enter` | a note entered and scrolled |
| `zen` | both sides hidden |
| `select` | panes 1, 2 and 3 selected, toolbar with Grid and Connect |
| `grid`, `gridbar` | tile view, and the same with the toolbar raised |
| `wire` | a wire being dragged out of pane 4 |
| `comment` | a comment being written under a line of `camera.rs` |
| `md` | `wiring.md` open in a tab |
| `device` | the simulator in a tab |
| `diff`, `split` | changes, unified and side by side |
| `spaces` | the spaces strip open, with search |
| `switch` | the pane switcher |
| `color` | pane colors |

`state` is a state between scenes, given to the design's own `setState`. Use only keys and values that `renderVals`
in the design already reads, and only what a user could reach. A field that would be empty gets one short, believable
sentence that fits what is around it, because an empty box shows nobody using it. For example,
`"state": { "draftText": "Round these to whole pixels so text stays sharp." }`.

`panes` says what runs in each terminal pane, by pane number, as `{ "script", "st" }`. In the designs these panes hold plain
lines of text, so **every picture that shows pane 1 (Claude Code), 2 (Codex) or 3 (zsh) needs it**. Copy the ones in `canvas`
and change them only when the page tells another story. `st` is the mark in the header, `work` or `need`, when it differs from the
design's. A line of an agent's script is one of these.

| line | shows |
|---|---|
| `> text` | what the user asked |
| `read path`, `write path +64` | a file read or written |
| `edit path`, then `  - old` and `  + new` | an edit with its diff |
| `$ command` | a command that ran |
| `* text` | the agent's answer |
| `ask command [60s]` | the agent asks for permission |
| `think 60` | the agent is working |
| `here` | everything above has already happened, and the picture stops just after it |

A zsh script is what the terminal shows. `$ command` is typed at the prompt, and every other line is output, where
`{g|ok}` colors text (g, y, c, r, and d for dim).

Prefer Codex at work over Codex asking, because a permission question hides its input box and status line, which are what
makes it look like Codex. Ask only when the page is about approvals.

Keep a session short enough that its first prompt is still whole at the top of the pane, and make it agree with the rest of
the window, such as the wires, the status dots and what the orchestrator says.

### When the design does not have it

Draw it in `docs/site/lib/parts.ts`, under the picture's name. Read the app's code first and copy its words, order, icons and
sizes. Name the file you read in the comment above the part. Never invent a control. If the app does not have it either, stop and say so.

- Build it from the design's own classes (`menu`, `card`, `btn solid`, `ib`, `seg`, `row`) and colors (`--raised`, `--line`, `--t1` to
  `--t3`, `--sel`), so it follows the layout and the theme. New classes start with `x-`.
- Something in the chat goes in with `say`. For a whole pane, give the recipe a pane with `"kind": "blank"` and fill it with `fill`.
- Reuse what is there, such as `approval`, `annotate`, `billing` and `row`, before writing a new one.

A window made for one feature can have fewer things in it. `"orchW": 440` widens the chat, `"orch": false` and `"tree": false` close the
sides, and `panes` in `state` puts other panes on the canvas.

## 3. Find the subject, then try three frames

Add the recipe with its scene and the whole window as `crop`, because the preview only opens frames that have one. Then

    bun .agents/skills/canopy-photos/scripts/preview.ts <name> --parts

prints where every part is, as `[x, y, width, height]`. Work from these numbers, never from a guess.

Put three crops that differ in idea, not by a few pixels, in the recipe: `crop` and two in `try`. For
example, one with the subject low in the frame, one closer, one with its neighbour. For a whole window there is
only one frame, so skip this. Then

    bun .agents/skills/canopy-photos/scripts/preview.ts <name> --try <a temporary folder>

saves each one at the size a reader sees it. Open every file and look at it. Then move the best one's edges a little and
look again, until nothing about it bothers you. The preview checks words only, so look at the edges yourself for a cut
button, card or highlight.

What makes a frame good:

- **The subject is large.** It fills half to three quarters of the frame's width, and nothing else is as bright or as whole.
- **It sits off centre.** Give it more room on one side. If it is against the window's edge, all the room is on the other. A subject in the exact middle looks like a screenshot.
- **The rest runs off the edge.** Let panels and panes continue out of the frame on one or two sides, so the
  reader feels a larger machine around it. Keep one thing that says where in the window this is, such as the edge of the
  next panel or the top of the pane it belongs to.
- **The subject is whole.** Its border, its corners and all its words are inside, with at least 16px around it.
- **Edges cut through quiet places.** The preview lists the words an edge cuts. Move the edge between lines or
  into empty space until that list is empty, or holds only words far from the subject.
- **The window's top left corner always has its traffic lights.** The preview refuses a crop that starts there
  without all three. They are at the left on macOS.
- **The shape is calm.** 16:10 for the window, between 16:9 and 2:1 for the rest. Never taller than it is wide,
  because a page would be all picture.

Never add a backdrop, a shadow, a tilt, a glow, a device frame, a label or an arrow.

## 4. Choose, then look at it on the page

Choose by covering the caption and asking what the picture is of. If the answer is not the subject from step 1, no
crop was right, so go back to step 3. Move the winner to `crop` and delete `try`.

The page shows the frame wherever its Markdown says `![alt](shots/<name>)`, in place of the drawn picture of that name. The
frame is as wide as the text and never reaches the list of headings on the right. Never change the site's CSS for one picture.

Then:

1. Read the alt text on the page against the picture. It must describe what is there now, and so must the
   paragraph around it.
2. Run `bun run check` in `docs/site`.
3. Look at the page itself if a docs server is running. Do not start or stop one that is not yours.
4. Add a new picture to the list below.

Hand back the page's address, the sentence from step 1, why this frame won over the other two, and anything in it
that differs from the shipped app.

## Where the designs differ from the app

Compare the words and controls in your frame with the app's code before you choose. If the page explains the thing that
differs, stop and report it, because the reader would look for a button that is not there. Otherwise make the picture and
name the difference when you hand it back. Never fix it in the design.

- The app draws a grid of dots on the docked canvas (`canvas.canvas_dots`, on by default). The docked design has none.
- The orchestrator's approval card says **Close pane** and **Keep it** in the design. `lib/panes.ts` gives it the app's words,
  **Allow**, **Deny** and **Always allow** (`src/window/chat_view.rs`), in every picture.
- Islands glow more around a colored pane in the design than the strength approved for the app.

## The pictures

| distance | pictures |
|---|---|
| whole window | canvas, empty-space, parts, home, tile-view, orchestrator, helpers, islands, islands-closed |
| region | files-panel, comment, switcher, settings, visual, pdf, annotate-web |
| close-up | toolbar, agent-menu, quick-commands, toast, model-menu, question, attachments, verification, orchestrator-approval, orchestrator-undo, plan-review, memory, annotate-ios |
| moving, in `docs/site/scenes/` | terminal, wire |

A picture moves only when the page explains a gesture or an order of events. Every other picture is a frame.
