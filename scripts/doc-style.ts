// Style lint for the wiki pages in docs/wiki: the mechanical part of
// docs/canopy/doc-style.md (filler words, em dashes, portable Markdown for a
// later Fumadocs move). How well a page reads is left to review.
// Run on files: `bun scripts/doc-style.ts docs/wiki/Panes.md`; with no files it
// checks every hand-written page and the sidebar. `bun scripts/docs.ts check` runs it too.
import { readdir, readFile } from "node:fs/promises";
import { basename } from "node:path";

const banned = ["simply", "easily", "seamless", "seamlessly", "powerful", "robust", "leverage", "utilize"];
// "Note that" is filler only as an opener, not in "a note that has text".
const bannedRe = new RegExp(`\\b(${banned.join("|")})\\b|(?:^|[.!?:]\\s+)(note that)\\b`, "i");

/** Every style problem in one page, as `file:line: problem`. */
export function lintStyle(file: string, source: string): string[] {
  const errors: string[] = [];
  const lines = source.split("\n");
  const at = (i: number, problem: string) => errors.push(`${file}:${i + 1}: ${problem}`);
  const special = /\/_(Sidebar|Footer)\.md$/.test(file);
  if (!special && !/^# \S/.test(lines[0] ?? "")) at(0, "line 1 must be the page title (# Title)");

  let fence = false;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.includes("\u2014")) at(i, "em dash: use a plain dash or two sentences");
    if (/^\s*(```|~~~)/.test(line)) { fence = !fence; continue; }
    if (fence) continue;
    const text = line.replace(/`[^`]*`/g, "X");
    if (text.includes("[[")) at(i, "wiki [[link]]: use [text](Page-Name)");
    if (/^\s*>\s*\[!/.test(text)) at(i, "GitHub alert: use > **Warning:** ...");
    if (/<\/?[a-zA-Z][^>]*>/.test(text) && !/^<!--/.test(line)) at(i, "raw HTML: use Markdown");
    if (/!\[\]\(/.test(text)) at(i, "image without alt text");
    for (const [, target] of text.matchAll(/\]\(([^)\s]+)\)/g))
      if (!/^(https?:|#|images\/|mailto:)/.test(target) && !/^[A-Za-z][A-Za-z0-9-]*(#[\w-]+)?$/.test(target))
        at(i, `link target "${target}": use Page-Name, Page-Name#heading, images/... or a full URL`);
    const bad = text.replace(/\]\([^)]*\)/g, "]").match(bannedRe);
    if (bad) at(i, `filler word "${bad[1] ?? bad[2]}"`);
  }
  return errors;
}

/** The hand-written wiki pages (Commands.md is generated). */
export async function wikiPages(): Promise<string[]> {
  return (await readdir("docs/wiki")).filter(f => f.endsWith(".md") && f !== "Commands.md").sort().map(f => `docs/wiki/${f}`);
}

/** Each published page needs exactly one entry in the wiki navigation. */
export function lintSidebar(pages: string[], sidebar: string): string[] {
  const file = "docs/wiki/_Sidebar.md";
  const missing = new Set(pages.filter(page => !basename(page).startsWith("_")).map(page => basename(page, ".md")));
  const seen = new Set<string>();
  const errors: string[] = [];
  for (const [i, line] of sidebar.split("\n").entries()) {
    const target = line.match(/^\s*[-*+] \[[^\]]+\]\(([A-Za-z][\w-]*)\)\s*$/)?.[1];
    if (!target) continue;
    if (seen.has(target)) errors.push(`${file}:${i + 1}: duplicate page: ${target}`);
    else if (!missing.delete(target)) errors.push(`${file}:${i + 1}: unknown page: ${target}`);
    seen.add(target);
  }
  for (const target of missing) errors.push(`${file}: missing page: ${target}`);
  return errors;
}

export async function checkWikiStyle(): Promise<string[]> {
  const pages = await wikiPages();
  const errors = await Promise.all(pages.map(async file => lintStyle(file, await readFile(file, "utf8"))));
  const sidebar = await readFile("docs/wiki/_Sidebar.md", "utf8");
  return [...errors.flat(), ...lintSidebar([...pages, "docs/wiki/Commands.md"], sidebar)];
}

if (import.meta.main) {
  const files = process.argv.slice(2);
  const errors = files.length
    ? (await Promise.all(files.map(async file => lintStyle(file, await readFile(file, "utf8"))))).flat()
    : await checkWikiStyle();
  if (errors.length) { console.error(errors.join("\n")); process.exit(1); }
  console.log("Wiki style check passed.");
}
