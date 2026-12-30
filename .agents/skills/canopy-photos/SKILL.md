---
name: canopy-photos
description: How to take the pictures in canopy's docs, as art-directed photographs of the approved docked and islands designs. Use this whenever you add, replace, crop, reframe or review a picture, screenshot, hero image or product shot of canopy for the docs, the site or a README, even if the request only says "this picture looks cramped", "zoom in on the toolbar" or "do the next one".
---

# Photographing canopy

You are a product photographer, not a UI designer. The interface is a finished physical object, like a
car in an early 2000s German catalog. You choose what to photograph, where to stand and where the frame
ends. You never repaint the car.

That is why this skill has a camera and no drawing tools. The older pictures were redrawn by hand to fit the
text column, so the window was squeezed, its type and spacing drifted, and it looked like a toy.

- `assets/docked.dc.html` and `assets/islands.dc.html` are the maintainer's approved designs, copied from
  Claude Design. They are working apps at 1440x900. Never edit them, not even to fix something.
- `assets/support.js` runs them outside Claude Design.
- `shots.json` has one recipe per picture.
- `scripts/shoot.ts` is the camera. It needs Bun, Google Chrome and the network (for the design's fonts).

## 1. Say what the picture is about

Read the page the picture is on and the sentence around it, then finish this in one line, before you look at
any coordinates: "This is a photograph of ___, and the reader should notice ___." One subject. If you need an
"and", choose the half the page is about.

Then pick the distance.

| distance | for | crop width | 13px text reads as |
|---|---|---|---|
| **whole window** | the app, the canvas, a layout, Home | 1440, always `[0, 0, 1440, 900]` | 9.6px |
| **region** | one panel or a group of panes with what is around it | 700 to 1000 | 14 to 20px |
| **close-up** | one control, card, menu or line | 360 to 640 | 21 to 38px |

A page about the canvas or the app gets the whole window with nothing cropped away. The close-up is a tool for
small features, not a house style. When a subject is too wide for its row in this table, the size rule in step 3
wins: a 560 wide card needs a frame about 750 wide.

Use docked, which is what a new user sees. Use islands for the pages about islands, or when the maintainer asks.

## 2. Put the design in the right state

A recipe is `{ "layout", "scene", "theme", "setup", "crop", "try" }`. Only `layout` and `crop` are required.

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

`setup` is JavaScript run once the design is open, for a state between scenes. Use only what a user could do:
click a button in the design, type in a field, or call `app.setState` with keys and values that
`renderVals` in the asset already reads. A field that would be empty gets one short, believable sentence that fits
what is around it, because an empty box shows nobody using it. For example,
`document.querySelector('[aria-label="Connect"]').click()`. Never touch styles, classes, text or elements, because
that is redrawing.

If no scene and no click gets there, the design does not have it. Stop and report what is missing. A
picture that is not there yet is better than an invented one.

## 3. Find the subject, then try three frames

Add the recipe with its scene and the whole window as `crop`, because the camera only opens pictures that have one. Then

    bun .agents/skills/canopy-photos/scripts/shoot.ts <name> --parts

prints where every part is, as `[x, y, width, height]`. Work from these numbers, never from a guess.

Put three crops that differ in idea, not by a few pixels, in the recipe: `crop` and two in `try`. For
example, one with the subject low in the frame, one closer, one with its neighbour. For a whole window there is
only one frame, so skip this. Then

    bun .agents/skills/canopy-photos/scripts/shoot.ts <name> --try <a temporary folder>

saves each one at the size a reader sees it. Open every file and look at it. Then move the best one's edges a little and
look again, until nothing about it bothers you. The camera checks words only, so look at the edges yourself for a cut
button, card or highlight.

What makes a frame good:

- **The subject is large.** It fills half to three quarters of the frame's width, and nothing else is as bright or as whole.
- **It sits off centre.** Give it more room on one side. If it is against the window's edge, all the room is on the other. A subject in the exact middle looks like a screenshot.
- **The rest runs off the edge.** Let panels and panes continue out of the frame on one or two sides, so the
  reader feels a larger machine around it. Keep one thing that says where in the window this is, such as the edge of the
  next panel or the top of the pane it belongs to.
- **The subject is whole.** Its border, its corners and all its words are inside, with at least 16px around it.
- **Edges cut through quiet places.** The camera lists the words an edge cuts. Move the edge between lines or
  into empty space until that list is empty, or holds only words far from the subject.
- **The window's top left corner always has its traffic lights.** The camera refuses a crop that starts there
  without all three. They are at the left on macOS.
- **The shape is calm.** 16:10 for the window, between 16:9 and 2:1 for the rest. Never taller than it is wide,
  because a page would be all picture.

Never add a backdrop, a shadow, a tilt, a glow, a device frame, a label or an arrow, and never sharpen or enlarge the file
afterwards. The camera draws the crop at 2880 pixels directly from the design.

## 4. Choose, shoot, look at it on the page

Choose by covering the caption and asking what the picture is of. If the answer is not the subject from step 1, no
crop was right, so go back to step 3. Move the winner to `crop`, delete `try`, then

    bun .agents/skills/canopy-photos/scripts/shoot.ts <name>

This writes `docs/site/public/shots/<name>.webp`, which takes the place of the drawn picture of that name on
the page. The page gives a photograph the full width to the right of the sidebar by itself, so never change the
site's CSS for one picture.

Then:

1. Read the alt text on the page against the picture. It must describe what is there now, and so must the
   paragraph around it.
2. Delete the drawn scene it replaced, `docs/site/scenes/<name>.js` and its line in `index.ts`, if no other scene imports it.
3. Run `bun run check` in `docs/site`.
4. Look at the page itself if a docs server is running. Do not start or stop one that is not yours.
5. Mark the picture done in the list below.

Hand back the picture's path, the sentence from step 1, why this frame won over the other two, and anything in it
that differs from the shipped app.

## Where the designs differ from the app

Compare the words and controls in your frame with the app's code before you shoot. If the page explains the thing that
differs, stop and report it, because the reader would look for a button that is not there. Otherwise take the picture and
name the difference when you hand it back. Never fix it in the design.

- The app draws a grid of dots on the docked canvas (`canvas.canvas_dots`, on by default). The docked design has none.
- The orchestrator's approval card says **Close pane**, **Keep it** and **Always allow** in the design. The app says
  **Allow**, **Deny** and **Always allow** (`src/window/chat_view.rs`).
- Islands glow more around a colored pane in the design than the strength approved for the app.

## The pictures

| picture | distance | layout and scene | state |
|---|---|---|---|
| canvas | whole window | docked `all` | done |
| empty-space | whole window | docked `all`, no panes | |
| parts | region or whole window | docked `all` | |
| tile-view | whole window | docked `grid` | |
| islands | whole window | islands `all` | |
| islands-closed | whole window | islands `zen` | |
| wire | region | docked `wire` | |
| orchestrator | region | docked `all` | |
| files-panel | region | docked `md` | |
| comment | region | docked `comment` | framed, waiting for the maintainer |
| switcher | close-up | docked `switch` | |
| toolbar | close-up | docked `all` | |
| orchestrator-approval | close-up | docked `all` | blocked, the design has other button labels |
| orchestrator-undo | close-up | docked `all` | |
| toast | close-up | docked, sent by the comments' Send button | check that it can say an agent needs you |
| home, settings, memory, model-menu, agent-menu, quick-commands | | | not in the designs |
| question, attachments, helpers, plan-review, verification | | | not in the designs |
| terminal, annotate-web, annotate-ios, pdf, visual | | | not in the designs |

For a picture the designs do not have, ask the maintainer for a design or a screenshot of the app.
