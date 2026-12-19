---
name: canopy-visuals
description: Use inside a Canopy terminal when asked to show, sketch, mock up, wireframe, diagram, chart, compare or explain something visually, or when a picture would explain faster than text (a flow, an architecture, a screen, numbers over time, options side by side). Draws a local HTML visual on the canvas that the user can quote and annotate, keeps every version, and checks it. Check HC_TERMINAL_ID and canopy ping first.
---

# Canopy visuals

A visual is one HTML page you write at `.canopy/visuals/<name>/index.html` in the project.
Canopy shows it in a pane beside you, reloads it when you save, keeps a version each time
your turn ends, and lets the user point at any part of it and send you a note. It stays on
this machine: Canopy blocks every network request a visual makes.

## When to draw

Draw when the answer has a shape: steps that flow, parts that connect, a screen, numbers
that change, options that differ. Answer in text when it is short, a list, or code. Unsure?
Answer in text and offer the visual in one line.

## The loop

1. Pick the starter that matches the job:

   | Starter | For |
   |---|---|
   | `screen` | a page or app screen mockup (swap in a phone frame for mobile) |
   | `flow` | architecture, data flow, a process, who calls whom |
   | `chart` | one chart from numbers you have, with the headline stats |
   | `compare` | 2 to 4 options against criteria, ending in a recommendation |
   | `explainer` | how something works, in 3 to 6 clickable steps |
   | `blank` | anything else |

2. Make it: `canopy visual new <name> --from <starter>`. The name is kebab-case and names
   the subject (`checkout-flow`, `q3-signups`). The command writes the page, opens it beside
   you and prints the path.
3. Decide before you type: the one point the visual makes, who reads it, what to leave out.
4. Replace every `[[slot]]` with real content from the task, and delete what you do not
   need. Never invent data. If numbers are unknown, ask, or say "illustrative" in the subtitle.
5. Run `canopy visual check <name>`. Fix every problem it lists and run it again until it
   prints `no problems`. It reads the file and the rendered page: unfilled slots, blocked
   network loads, overflow, overlapping or tiny text, low contrast, script errors.
6. If you can read images, `canopy pane shot <pane>` and look at it once.
7. Tell the user the visual's name and what it shows, and ask at most one question. Never
   paste the HTML into the chat.

## Change a visual

- Edit `index.html` in place with small, targeted edits. Never rewrite the whole file to
  change one part.
- Do not copy files to make versions. Canopy saves one when your turn ends.
- `canopy visual ls` lists the visuals here. `canopy visual ls <name>` lists its versions
  with their paths. "Like v2, but..." means read `.canopy/visuals/<name>/v2.html` first.
- `canopy visual restore <name> v2` makes v2 the working copy again. History only grows:
  the current page is kept as a version first.

## What the user sends you

Selecting part of a visual and commenting sends you the page path, the element and a note,
plus the path of a marked-up screenshot:

```text
@file:///work/app/.canopy/visuals/pricing/v3.html main > section:nth-of-type(2) > a
Make this the secondary action.
```

The file name says which version they were looking at (`index.html` is the latest), and
the selector says which element (`#id` when it has one, giving nodes ids helps). Make the change in `index.html`. If they quoted an older
version, check whether the latest still has that element before you edit.

## Rules that make visuals good

Hard limits:

- One idea per visual, stated by its one `<h1>`.
- At most 6 sections, 2 type families (the kit's sans plus serif or mono), 1 accent color.
- Use the kit ([references/kit.md](references/kit.md)): `var(--accent)`, `var(--series-1)`
  for color, `var(--s-4)` for space, `var(--t-lg)` for type. No hard-coded colors and no
  `font-family`, so light and dark both work.
- Real content: names, numbers and labels from the task. No lorem ipsum, TODO or slots.
- Nothing from the network: no CDN scripts, web fonts or remote images. Put files beside
  `index.html` and use relative paths.

Avoid the defaults every model reaches for:

- Purple-to-blue gradients, glass effects, glowing shadows.
- A card around everything, and cards inside cards. A box earns its border only when it
  holds one unit the reader acts on.
- A small label above every heading, emoji as icons, everything centered, three identical
  feature boxes in a row.
- Stats and badges that are not from the task.
- Then do not settle on the next default either: let the content pick the layout.

Before you finish, make one element clearly the most important (size, position or the
accent), and remove one element that does not serve the point.

## Charts, diagrams and mockups

- **Chart:** read [references/charts.md](references/charts.md). In the `chart` starter you
  edit only its JSON: `type` (`bar` or `line`), `labels`, `series`.
- **Diagram:** read [references/diagrams.md](references/diagrams.md). Place `.node` boxes on
  the board grid and connect them with `data-to`. The starter's script draws the arrows.
- **Mockup:** the `screen` starter. Show one screen doing one job, with plausible real copy.
  Show other states (empty, error, loading) as separate visuals, or side by side in a `.grid`.

## When something fails

- `canopy ping` exits 3: Canopy is unreachable. `canopy visual new <name> --no-open` still
  writes the files. Give the user the path.
- `Rendered checks skipped`: no pane shows the visual. Open it with
  `canopy pane new file <path>` and check again.
- On Linux a visual opens as Source, and rendered checks need macOS. The file checks still run.
