// Style lint for the docs site pages in docs/site/content: the mechanical part
// of docs/canopy/doc-style.md (frontmatter, headings, links, filler words, em
// dashes, colons). How well a page reads is left to review.
// Run on files: `bun scripts/doc-style.ts docs/site/content/panes.md`; with no
// files it checks every hand-written page. `bun scripts/docs.ts check` runs it too.
import { readdir, readFile } from "node:fs/promises";

export const content = "docs/site/content";
/** Every page by slug, for checking links between them. */
export type Pages = Map<string, string>;

const banned = ["simply", "easily", "seamless", "seamlessly", "powerful", "robust", "leverage", "utilize"];
// "Note that" is filler only as an opener, not in "a note that has text".
const bannedRe = new RegExp(`\\b(${banned.join("|")})\\b|(?:^|[.!?:]\\s+)(note that)\\b`, "i");
const fenceRe = /^\s*(```|~~~)/;

/** The heading anchors of a page, slugged as GitHub (and the site) does. */
export function anchors(source: string): Set<string> {
  const found = new Set<string>();
  let fence = false;
  for (const line of source.split("\n")) {
    if (fenceRe.test(line)) { fence = !fence; continue; }
    const heading = !fence && line.match(/^#{1,6}\s+(.*?)\s*$/);
    if (!heading) continue;
    const slug = heading[1].replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, "").replace(/ /g, "-");
    let unique = slug;
    for (let n = 1; found.has(unique); n++) unique = `${slug}-${n}`;
    found.add(unique);
  }
  return found;
}

/** Every style problem in one page, as `file:line: problem`. */
export function lintStyle(file: string, source: string, pages: Pages): string[] {
  const errors: string[] = [];
  const lines = source.split("\n");
  const at = (i: number, problem: string) => errors.push(`${file}:${i + 1}: ${problem}`);

  const end = lines[0] === "---" ? lines.indexOf("---", 1) : -1;
  if (end < 0) at(0, "page must start with frontmatter (--- title, description ---)");
  else {
    const field = (name: string) => lines.slice(1, end).find(l => l.startsWith(`${name}:`))?.slice(name.length + 1).trim().replace(/^(["'])(.*)\1$/, "$2");
    if (!field("title")) at(0, "frontmatter needs a title");
    const description = field("description");
    if (!description) at(0, "frontmatter needs a description");
    else if (description.length >= 100) at(0, "description must be under 100 characters");
    // One page the site cannot parse takes every page down.
    try { Bun.YAML.parse(lines.slice(1, end).join("\n")); } catch (e) { at(0, `frontmatter is not valid YAML (a ": " needs quotes): ${(e as Error).message}`); }
  }

  const own = anchors(source);
  // Comments are allowed; blank them out but keep the line numbers.
  const visible = source.replace(/<!--[\s\S]*?-->/g, c => c.replace(/[^\n]/g, "")).split("\n");
  let fence = false, callouts = 0, settings = false;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].includes("\u2014")) at(i, "em dash: use a plain dash or two sentences");
    if (fenceRe.test(visible[i])) { fence = !fence; continue; }
    if (fence) continue;
    const text = visible[i].replace(/`[^`]*`/g, "X");
    // Generated settings tables are written by the app's help text, so their colons are not the page's.
    if (/<!-- \/?settings\b/.test(lines[i])) settings = !lines[i].includes("<!-- /");
    // Prose has no colons. A callout's marker, link targets, URLs and frontmatter keys are syntax.
    // A bold on-screen label keeps the colon the app draws in it.
    const prose = text.replace(/\*\*[^*]+\*\*/g, m => m.endsWith(":**") ? m : "X").replace(/^>\s*\*\*(Note|Tip|Careful):\*\*/, "").replace(/\]\([^)]*\)/g, "]")
      .replace(/https?:\/\/\S+/g, "").replace(i <= end ? /^\w+:/ : /$^/, "");
    if (!settings && prose.includes(":")) at(i, "colon: punctuate as a sentence instead");
    if (i > end && /^#\s/.test(text)) at(i, "h1 in the body: the title comes from the frontmatter");
    if (/^#{3,}\s/.test(text)) at(i, "heading too deep: use ##");
    if (text.includes("[[")) at(i, "wiki [[link]]: use [text](slug)");
    if (/^\s*>\s*\[!/.test(text)) at(i, "GitHub alert: use > **Note:**, **Tip:** or **Careful:** ...");
    if (/^>\s*\*\*(Note|Tip|Careful):\*\*/.test(text) && ++callouts > 1) at(i, "second callout: at most one per page");
    if (/<\/?[a-zA-Z][^>]*>/.test(text)) at(i, "raw HTML: use Markdown");
    if (/!\[\]\(/.test(text)) at(i, "image without alt text");
    for (const [, image, target] of text.matchAll(/(!\[[^\]]*)?\]\(\s*([^)\s]+)/g)) {
      if (image !== undefined) {
        if (!/^shots\/[\w.-]+$/.test(target)) at(i, `image "${target}": use shots/<name>`);
        continue;
      }
      if (/^https?:/.test(target)) continue;
      const [slug, anchor] = target.split("#");
      const page = slug ? pages.get(slug) : source;
      if (page === undefined) at(i, `link target "${target}": no page "${slug}"`);
      else if (anchor !== undefined && !(slug ? anchors(page) : own).has(anchor)) at(i, `link target "${target}": no heading "${anchor}"`);
    }
    const bad = text.replace(/\]\([^)]*\)/g, "]").match(bannedRe);
    if (bad) at(i, `filler word "${bad[1] ?? bad[2]}"`);
  }
  return errors;
}

export async function readPages(): Promise<Pages> {
  const names = (await readdir(content)).filter(f => f.endsWith(".md")).sort();
  return new Map(await Promise.all(names.map(async f => [f.slice(0, -3), await readFile(`${content}/${f}`, "utf8")] as const)));
}

if (import.meta.main) {
  const pages = await readPages();
  // commands.md is generated from the app.
  const files = process.argv.slice(2).length ? process.argv.slice(2)
    : [...pages.keys()].filter(slug => slug !== "commands").map(slug => `${content}/${slug}.md`);
  const errors = (await Promise.all(files.map(async f => lintStyle(f, await readFile(f, "utf8"), pages)))).flat();
  if (errors.length) { console.error(errors.join("\n")); process.exit(1); }
  console.log(`Style clean in ${files.length} page${files.length === 1 ? "" : "s"}.`);
}
