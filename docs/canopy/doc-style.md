# Docs style

How the pages in `docs/site/content/` are written. `bun scripts/doc-style.ts`
checks the mechanical rules. Review checks the rest.

## Reader and voice

canopy is an agentic development environment (ADE) where anything can go on the
canvas, and it is open source. State what panes exist today, never one that does not.

A developer who has never seen canopy and may be new to running agents. After a page
they can use the feature and predict what it does.

## The vision

Every page serves this, and none of them recites it. It is told once, on the vision page.

- Writing code is no longer the hard part. What is left for a person is owning what the
  agents do: setting up where they work, saying what is wanted, and knowing the result is right.
- That needs one place to see everything: agents, the app they build, its files, a
  browser, a simulator. Not a tab for each. canopy is that place, an open canvas.
- canopy builds on what people already have: their own agent and its subscription, the
  terminal, the voice engine in their Mac. Say so where a feature does it.
- It is an early version made in the open, and feedback shapes it. Say it plainly, never as an excuse.
- Plans (Android, 3D, several monitors) appear on the vision page only, marked as plans.

## How to write

The method is the `canopy-docs` skill (`.agents/skills/canopy-docs/SKILL.md`): read the code, answer its
seven questions, then write. In short:

- This is technical documentation of canopy. It does not teach how agents or harnesses work in general.
- The first sentence says what the thing is, the next ones what it guarantees and why someone wants it.
  No story, no scene setting, and no sentence about the page or section itself.
- Then the steps, with how it works explained inside them. Never a heading like "how it works" or "why we built it".
- Name the part that does the work. If herdr-core, a hook or another program is behind a feature, say so,
  say what it does there, and link it.
- Never invent a reason. Say what a choice costs as well as what it gives.
- Read like a technical manual, never like a pitch.
- No colons in prose. Code, URLs and the callout marker are the exceptions.
- canopy is a Rust and GPUI program that runs on macOS today, never a "native Mac app".
- Plain and exact. "You" and active verbs. A section ends when the behavior is fully described.
- Cut history and source paths. Say when a feature does not work, where the reader would hit it.
- A page is as long as its subject needs. Every sentence helps someone use the feature or predict it.
  Reference pages are tables.
- No em dashes, filler (simply, easily, seamless, powerful, robust, leverage,
  utilize, "note that"), "will", "soon", "for now", emoji or exclamation marks.
- Docs cover macOS (Apple silicon) only. Linux is untested and said so once, on
  the install page.

## Readable by any AI

Every page has a **copy prompt** button (a question with the page under it, for any
AI), and agents read the same text at
`/md/<slug>.md`, listed in `/llms.txt` (all pages in one file: `/llms-full.txt`).
Both start with `docs/site/overview.md`, which says what canopy is in one page. Update it when a
feature, platform or price changes.
The site makes these from the page, so there is nothing to keep in sync. In return:

- A page makes sense alone. Name canopy and the feature, define a term in half a
  sentence or link it, and never write "as above".
- Say in words anything a picture shows.
- `description` is the page's line in the index. Say what the reader learns.
- Write facts for a reader. Never write instructions to an AI in a page.
- Check facts about other tools on the web or against the installed CLI, not from
  memory. Link an outside site only after the maintainer approves it.

## Format

- Start with frontmatter: `title` and a one-sentence `description` (under 100
  characters, for search results and link previews; the page does not show it, so the
  first line under the title must say what the page is about).
- Titles say what the page helps with, in two to six words ("knowing when an agent needs you"), never one bare noun. Headings name a behavior or a question ("what survives a restart"). Both are
  lowercase except names and acronyms (`CLI`, `PDFs`).
- `canopy` is lowercase everywhere, even to open a sentence. `Canopy.app`, paths, code and
  **bold** labels keep their exact case.
- Write everything else in normal sentence case. The site lowercases it while building and keeps code,
  keys, bold, acronyms, words with a capital inside (macOS) and the names in `docs/site/lib/lowercase.ts`.
  A new brand with one capital goes in that list.
- No `#` in the body,
  only `##`: one kind of heading, with its text right below. Usually 2 to 5 per page.
- UI labels in **bold** as the app draws them. Commands, keys, paths and
  settings in `code`. macOS keys only.
- Links: `[text](slug)` or `[text](slug#heading)`, or a full URL.
- Tables only for reference data and for cases to compare. No raw HTML, JSX or `> [!NOTE]`.
- Callouts: `> **Note:** ...` (blue, a fact that would trip someone up), `> **Tip:** ...`
  (green, a clearly better way) and `> **Careful:** ...` (amber, lost work or a security risk).
  Only when a reader would lose work, get stuck or miss something important without it, and at
  most one per page. If the sentence works in the paragraph, leave it there.

## Pictures

- `![what it shows](shots/<name>)` on its own line. Show what words can't: a gesture, a
  layout, two agents taking turns. The words in brackets tell the whole story for someone who can't see it.
- A picture is the approved design itself, running live and seen through a crop, made with the `canopy-photos` skill
  (`.agents/skills/canopy-photos`). It has the framing rules and the list of pictures. Never save the app as an image, because it blurs when
  zoomed, and never redraw it.
- A page about the canvas or the app shows the whole window. A page about one feature shows that feature large, with the
  rest of the window running off the frame. The window's top left corner always has its traffic lights.
- Text, tables, code and pictures share one column, between the sidebar and the list of headings, and end on the same edge.
- What the app has and the designs do not is drawn inside the design by `docs/site/lib/parts.ts`, from the app's code.
- Only a picture that must move to be understood is drawn on its own, in `docs/site/scenes/`.
- One picture per idea. Two that tell the same story become one.
- It shows only what the app does. Check colors, labels and motion against the app's code.
- Loops are slow enough to read and rest on their last frame. Pictures can't be selected, dragged or clicked.
- A screenshot the maintainer took goes in `public/shots/<name>.png` and wins over both.
- Something missing or unclear: leave `<!-- gap: what is missing -->`.

`bun scripts/docs.ts check` runs every `canopy` example against the binary, so
examples must be real. `commands.md` is generated by `just docs-generate`.

Settings are explained on the page of their feature, under `## config`. The tables
between `<!-- settings: <section> -->` and `<!-- /settings -->`, and
`config-reference.md`, are generated from `src/settings.rs`:
`CANOPY_WRITE_DOCS=1 cargo test reference_page`. A new section needs a page in
`SETTINGS_PAGES` in `src/config.rs`.
