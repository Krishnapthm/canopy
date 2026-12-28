# Docs style

How the pages in `docs/site/content/` are written. `bun scripts/doc-style.ts`
checks the mechanical rules. Review checks the rest.

## Reader and voice

canopy is an agentic development environment (ADE) where anything can go on the
canvas, and it is open source. State what panes exist today, never one that does not.

A developer who has never seen canopy and may be new to running agents. After a page
they can use the feature, and they know one more thing about working with agents.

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

## Teach as you go

The docs also teach harness engineering: shaping what surrounds a model (its tools, context,
checks and limits) so its work can be trusted. The lesson lives inside the explanation.

- This is technical documentation. The first sentence says what the thing is, the next ones why someone
  wants it. No story, no scene setting, no build-up, and no sentence about the page or section itself.
- Then how to do it, in steps. Explain how it works inside those steps, where the reader meets it.
- Name the part that does the work. If herdr-core, a hook or another program is behind a feature, say so,
  say what it does there, and link it.
- Give the reason in the sentence that states the fact: "`canopy send` types into the terminal,
  and it's why any agent can take part". Never a heading like "how it works" or "why we built it".
- One or two ideas per page, each one the reader can use outside canopy too. Put the idea where
  it explains something on the page, or leave it out.
- Read the code before writing: canopy's, and herdr-core's at the installed version when it is involved.
  Other docs, help text and notes only say where to look. Trace the feature from the click or command to
  its effect, and check every sentence against that. Never invent a reason.
- Say what a choice costs as well as what it gives.
- An outside link backs up a claim, two per page at most. Use first-party engineering writing
  from the last year or so (Anthropic, OpenAI, Cursor and Grok Build, Cognition, Lauren Tan,
  Birgitta Böckeler). Read the original before you link it.

- Warm, plain, short. "You" and active verbs. One idea per sentence. Most
  sections are 1 to 4 sentences or a short list.
- Short, digestible pieces in a warm tone. Four or five sentences at most, then a
  break, a list, a picture or an example.
- Cut history, rare edge cases and source paths. Keep limits that would surprise someone, in half a sentence, where
  they bite.
- A page is as long as its subject needs. Every sentence teaches or helps someone do something.
  Reference pages are tables.
- No em dashes, filler (simply, easily, seamless, powerful, robust, leverage,
  utilize, "note that"), "will", "soon", "for now", emoji or exclamation marks.
- Docs cover macOS (Apple silicon) only. Linux is untested and said so once, on
  the install page.

## Readable by any AI

Every page has a **copy prompt** button (a question with the page under it, for any
AI), and agents read the same text at
`/md/<slug>.md`, listed in `/llms.txt` (all pages in one file: `/llms-full.txt`).
The site makes these from the page, so there is nothing to keep in sync. In return:

- A page makes sense alone. Name canopy and the feature, define a term in half a
  sentence or link it, and never write "as above".
- Say in words anything a picture shows.
- `description` is the page's line in the index. Say what the reader learns.
- Write facts for a reader. Never write instructions to an AI in a page.
- Check facts about other tools on the web or against the installed CLI, not from
  memory. Link an outside site only as "Teach as you go" allows, or after the maintainer approves it.

## Format

- Start with frontmatter: `title` and a one-sentence `description` (under 100
  characters, for search results and link previews; the page does not show it, so the
  first line under the title must say what the page is about).
- Titles and headings are one or two words, lowercase except names and acronyms (`CLI`, `PDFs`).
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
- Tables only for reference data. No raw HTML, JSX or `> [!NOTE]`.
- Callouts: `> **Note:** ...` (blue, a fact that would trip someone up), `> **Tip:** ...`
  (green, a clearly better way) and `> **Careful:** ...` (amber, lost work or a security risk).
  Only when a reader would lose work, get stuck or miss something important without it, and at
  most one per page. If the sentence works in the paragraph, leave it there.

## Pictures

- `![what it shows](shots/<name>)` on its own line. Show what words can't: a gesture, a
  layout, two agents taking turns. The words in brackets tell the whole story for someone who can't see it.
- A picture is drawn live from the landing page's parts, never a screenshot. It is a file in
  `docs/site/scenes/` with a line in its `index.ts`. `kit.js` has the docked window, the close-up,
  the agents and the clock. A part the site lacks goes in `site/js/parts.js`, drawn from the app.
- Shoot it like a product in an old car catalog: the subject, large and lit, with room around it and
  nothing else. A feature on the canvas shows only its panes and controls, with no window, sidebar,
  toolbar or traffic lights. Wiring is two panes, their dots and the wire.
- Panes are whole and their text is easy to read. When it gets tight, make the picture taller, never the text smaller.
- One picture per idea. Two that tell the same story become one.
- Only a page about the window itself shows the window, in the docked layout.
- It shows only what the app does. Check colors, labels and motion against the app's code.
- Loops are slow enough to read and rest on their last frame. Pictures can't be selected, dragged or clicked.
- Files in `public/shots` are the old pictures. Draw a page's pictures when you touch it, then delete its files.
- Something missing or unclear: leave `<!-- gap: what is missing -->`.

`bun scripts/docs.ts check` runs every `canopy` example against the binary, so
examples must be real. `commands.md` is generated by `just docs-generate`.

Settings are explained on the page of their feature, under `## config`. The tables
between `<!-- settings: <section> -->` and `<!-- /settings -->`, and
`config-reference.md`, are generated from `src/settings.rs`:
`CANOPY_WRITE_DOCS=1 cargo test reference_page`. A new section needs a page in
`SETTINGS_PAGES` in `src/config.rs`.
