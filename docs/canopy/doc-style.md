# Docs style

How the pages in `docs/site/content/` are written. `bun scripts/doc-style.ts`
checks the mechanical rules. Review checks the rest.

## Reader and voice

A developer who has never seen Canopy. Say what the thing is in one line, then
how to use it, then stop.

- Warm, plain, short. "You" and active verbs. One idea per sentence. Most
  sections are 1 to 4 sentences or a short list.
- Cut history, internals, rare edge cases, "how it works" plumbing and source
  paths. Keep limits that would surprise someone, in half a sentence, where
  they bite.
- Most pages are 120 to 350 words, 500 at most. Reference pages are tables.
- No em dashes, filler (simply, easily, seamless, powerful, robust, leverage,
  utilize, "note that"), "will", "soon", "for now", emoji or exclamation marks.
- Docs cover macOS (Apple silicon) only. Linux is untested and said so once, on
  the install page.

## Format

- Start with frontmatter: `title` and a one-sentence `description` (under 100
  characters, for search results and link previews; the page does not show it, so the
  first line under the title must say what the page is about).
- Titles and headings are lowercase and one or two words. The site shows body text in
  lowercase too, except code, keys and **bold** button names, so write those exactly. No `#` in the body,
  only `##`: one kind of heading, with its text right below. Usually 2 to 5 per page.
- UI labels in **bold** as the app draws them. Commands, keys, paths and
  settings in `code`. macOS keys only.
- Links: `[text](slug)` or `[text](slug#heading)`, or a full URL.
- Tables only for reference data. A warning is `> **Careful:** ...`, at most one
  per page. No raw HTML, JSX or `> [!NOTE]`.
- Pictures: `![what it shows](shots/<name>)` on their own line, at most 2 per page.
  `<name>-dark` beside it is what the dark theme shows. The site is dark only for now.
- Something missing or unclear: leave `<!-- gap: what is missing -->`.

`bun scripts/docs.ts check` runs every `canopy` example against the binary, so
examples must be real. `commands.md` and `config-reference.md` are generated:
`just docs-generate` and `CANOPY_WRITE_DOCS=1 cargo test reference_page`.
