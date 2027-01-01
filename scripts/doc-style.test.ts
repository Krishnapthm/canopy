import { expect, test } from "bun:test";
import { anchors, lintStyle, type Pages } from "./doc-style";

const file = "docs/site/content/p.md";
const page = (body: string) => `---\ntitle: page\ndescription: A short description.\n---\n\n${body}\n`;
const pages: Pages = new Map([["panes", page("## tile view\n\n## [pane.header]")]]);
const lint = (source: string) => lintStyle(file, source, pages);

test("a clean page passes", () => {
  expect(lint(page("## run it\n\n## again\n\n1. Click **Connect**.\n2. Run `just build; canopy ls`.\n\n```sh\n# a comment, not a title; <x> simply\n```\n\nSee [panes](panes), [tile view](panes#tile-view), [above](#run-it) and [out](https://example.com).\n\n![The toolbar](shots/toolbar)\n\n<!-- gap: simply <missing>\nacross lines -->\n\n| a | b; c |\n|---|---|"))).toEqual([]);
});

test("long sentences and paragraphs are fine", () => {
  const long = Array(40).fill("word").join(" ") + ".";
  expect(lint(page(`${long} One; two. Three. Four. Five. Open a note that has text.`))).toEqual([]);
});

test("flags filler and markup problems with lines", () => {
  const errors = lint(page("Note that this.\n\nIt is a \u2014 dash, simply [[Panes]] <b>x</b> ![](shots/a)\n\n> [!NOTE]\n\n# Title\n\n### deep"));
  for (const s of ["em dash", 'filler word "simply"', 'filler word "Note that"', "wiki [[link]]", "raw HTML", "image without alt text", "GitHub alert", "h1 in the body", "heading too deep"])
    expect(errors.some(e => e.includes(s))).toBe(true);
  expect(errors[0]).toMatch(/^docs\/site\/content\/p\.md:6: /);
});

test("a page has one callout at most", () => {
  expect(lint(page("> **Tip:** one.\n\n> a plain quote"))).toEqual([]);
  expect(lint(page("> **Tip:** one.\n\n> **Careful:** two."))).toEqual([`${file}:8: second callout: at most one per page`]);
});

test("links and images must resolve", () => {
  expect(lint(page("[a](nope) [b](panes#nope) [c](#nope) [d](panes.md) ![e](images/e.png)"))).toEqual([
    `${file}:6: link target "nope": no page "nope"`,
    `${file}:6: link target "panes#nope": no heading "nope"`,
    `${file}:6: link target "#nope": no heading "nope"`,
    `${file}:6: link target "panes.md": no page "panes.md"`,
    `${file}:6: image "images/e.png": use shots/<name>`,
  ]);
});

test("needs frontmatter with a short description", () => {
  expect(lint("# Page\n")[0]).toContain("must start with frontmatter");
  expect(lint("---\nfoo: x\n---\n")).toEqual([`${file}:1: frontmatter needs a title`, `${file}:1: frontmatter needs a description`]);
  expect(lint(`---\ntitle: t\ndescription: ${"d".repeat(100)}\n---\n`)).toEqual([`${file}:1: description must be under 100 characters`]);
  expect(lint("---\ntitle: t\ndescription: Every command: panes and agents.\n---\n")[0]).toContain("not valid YAML");
});

test("anchors follow GitHub's slugs", () => {
  expect([...anchors("## [pane.header]\n## `canopy do`\n## keys\n## keys\n```\n## no\n```")]).toEqual(["paneheader", "canopy-do", "keys", "keys-1"]);
});
