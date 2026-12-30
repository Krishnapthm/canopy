---
name: canopy-docs
description: How to write and revise canopy's documentation pages in docs/site/content. Use this whenever you write, rewrite, extend, shorten or review a docs page or section, document a new feature or setting, or change a feature whose page must follow it, even if the request only says "update the docs", "explain this better" or "this page is confusing".
---

# Writing canopy's docs

Describe how canopy behaves, not where to click. A page that tours the window reads as if it
were written for children, and it leaves out what a developer came for: what the thing is, what
it guarantees, and what happens when something stops. Clicks still belong on the page, as steps, after that.

`docs/canopy/doc-style.md` has the format rules (frontmatter, links, pictures, callouts, settings
tables) and `docs/canopy/doc-owners.md` says which page owns a fact. Read both first.

## Who does what

Run these one after another, each in a fresh agent, because each needs what the one before it found.
Give every agent this skill's path, the page, and the previous agent's result.

1. **Reader** (Codex `gpt-6-luna`; Haiku if Codex is unavailable). Does steps 1 and 2 below. Returns the seven answers and a numbered list of facts, each with
   `file:line` and the code that proves it, plus what it could not confirm. It writes no prose for the page.
2. **Picture builder** (Codex `gpt-6.1-terra`; Sonnet if Codex is unavailable), only if the page needs a picture. Builds it as a live HTML scene in `docs/site/scenes/`
   from the landing page's own parts, never as a screenshot, and shows only what the facts list confirms.
   The picture rules are in doc-style.md.
3. **Writer** (Sonnet). Does step 3 from the facts list and the finished picture. A sentence with no fact behind it
   goes back to the reader, not onto the page.
4. **You.** Do step 4. Open the cited lines yourself for every claim about lost work, defaults or security:
   small models sometimes report code that isn't there, or miss the condition around it.
   The same goes for errors they claim to find on the old page. Check those before you change anything.

In every brief, say that no setting changes, so the agent does not stop to ask about config.toml.

Join the builder and the writer into one agent when the picture is small. For a few changed sentences, skip
both and write them yourself, but still have the reader confirm them first. If you can't start
agents, do the same steps in the same order alone.

## Voice

Write like a technical manual from the early 2000s. State what the thing is and what it does, then stop.
The reader already chose to open the page, so never sell, pitch or persuade.

- **No colons in prose.** Punctuate as ordinary sentences. Introduce a list or a code block with a
  full sentence that ends in a period. Colons inside code, commands and URLs stay, as does the
  `> **Note:**` marker, which the site removes. `bun scripts/doc-style.ts` checks this.
- **canopy is not a "Mac app".** It is written in Rust with GPUI and runs on macOS today. Ubuntu and
  Windows are planned.

## 1. Read the code

Trace the feature from the click or command to its effect, into herdr-core at the installed version
if it is involved. Existing docs, help text and comments only tell you where to look; they go stale.
Where code is hard to follow and it is safe, try it in an isolated session.

## 2. Answer seven questions in notes

Write the answers before any prose. In order, they are nearly the page. If you can't answer one,
go back to the code, and never fill the hole with a guess.

1. **What is it?** One sentence: [name] is [what kind of thing] that [does what] when [condition].
2. **What does it promise?** What stays true whatever the user does.
3. **What does it belong to?** A space, a pane, a terminal, herdr-core or the whole app.
4. **What will people confuse it with?** And the difference.
5. **Who decides?** The user, the agent or canopy, and what the default is.
6. **When does it not work?** On quit, on a restart, after a crash, with two at once, with nothing there.
7. **How can someone see its real state?** The command or the place that shows it.

## 3. Write

- **Open with the definition and the promise.** Test: if the interface were redesigned tomorrow,
  would the first two sentences still be true? If not, they describe a gesture.
- **Name the part responsible.** "herdr-core runs your terminals" lets a reader work out the rest alone. Link another program
  to its own site the first time a page names it: herdr-core is https://herdr.dev/core, or its repo,
  https://github.com/herdrdev/herdr-core, where someone builds from source.
- **Use the same noun every time.** Spaces hold panes, and a terminal pane shows a terminal that
  herdr-core runs. Define a term once on its own page and link it. Two words for one thing makes readers look for a difference.
- **Draw the border.** If two things sound alike, give the difference one sentence.
- **Help the reader choose first.** When there are several ways, start with "if you ..., use ...".
- **Say when it doesn't work**, where the reader would hit it.
- **Headings name a behavior or a question.** "what survives a restart", not "restart". Someone
  reading only the headings should be able to guess the page.
- **Trust the reader.** They know a terminal, Git and how to click. Compare with a tool they know
  and give only the difference.
- **Let a section end when the behavior is fully described.** Don't cut a condition to stay short, or pad to look complete.
- **Explain canopy only.** Don't teach how agents, models or harnesses work in general. Define an
  outside term in half a sentence when the page needs it.

**Example, the start of a section on restarts**

Before: Your terminals are still there. Plain shells come back with a fresh prompt and no old output,
and other programs are as you left them.

After: herdr-core runs your terminals, not the canopy window. What comes back depends on which of the two stopped.

The first leaves out what restarted, so half its readers get a wrong answer. The second gives the
rule, and the cases follow from it.

## canopy is in beta

Some things break, and some uses were never planned for. Be considerate about it without making it the subject.

- State a gap as a plain fact where the reader meets it, with a way around it if there is one. No
  apology, no beta warning on every page, no promise of a fix.
- Don't claim more than the code does: avoid "always" and "any" unless you checked.
- Behavior that looks like a bug goes to the maintainer. Don't document it as if it were intended.

## 4. Check

- Hold every sentence against the code or a run. Delete what you can't back up.
- Read the headings alone, then the first sentence of each section alone. Both should make sense.
- `bun scripts/doc-style.ts`, `bun scripts/docs.ts check "$(which canopy)"`, and the site build when a page's structure or picture changed.
- Tell the maintainer what the code showed that the old page got wrong, and what you could not verify.
