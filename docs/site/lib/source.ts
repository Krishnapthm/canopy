import { loader } from "fumadocs-core/source";
import { defineDocs } from "fumadocs-mdx/macro";
import { changelogPage } from "./changelog-page";
import { lowercase } from "./lowercase";
import { isFrame } from "@/lib/frames";
import { isScene } from "@/scenes";
import { shotFile } from "./shots";

const docs = defineDocs({ dir: "content", docs: { async: false } });

const written = docs.toFumadocsSource();
type Written = (typeof written.files)[number];
type WrittenPage = Extract<Written, { type: "page" }>;
// What the site reads of a page, so one built in code (the changelog) stands beside the Markdown ones.
type Shown = Omit<WrittenPage, "data" | "dataAt"> & { data: Pick<WrittenPage["data"], "title" | "description" | "body" | "toc" | "structuredData" | "getText"> };
const files: (Extract<Written, { type: "meta" }> | Shown)[] = [...written.files, changelogPage];
// The cast only hides the fields the site never reads; `Shown` above checks the ones it does.
export const source = loader({ baseUrl: "/", source: { ...written, files: files as Written[] } });

type Page = NonNullable<ReturnType<typeof source.getPage>>;

/** The sidebar, flat and in the order of content/meta.json: a `---name---` line is a label, everything else a page. */
export function tree() {
  const root = source.getPageTree();
  return { ...root, children: root.children.map((n) => ({ ...n, name: lowercase(String(n.name)) })) };
}

/** Every page in sidebar order: the ones above the first label as "canopy", then by label. */
export function groups() {
  const all: { title: string; pages: Page[] }[] = [{ title: "canopy", pages: [] }];
  for (const node of source.getPageTree().children) {
    if (node.type === "separator") all.push({ title: String(node.name), pages: [] });
    if (node.type === "page") all.at(-1)!.pages.push(source.getPageByHref(node.url)!.page);
  }
  return all;
}

export const site = "https://krishnapthm.github.io/canopy/docs";
/** The Markdown file of a page: `canvas.md`, and `index.md` for the first one. app/md serves it. */
export const markdownFile = (page: Page) => `${page.slugs.join("/") || "index"}.md`;
export const markdownUrl = (page: Page) => `/md/${markdownFile(page)}`;

/** One page as Markdown that stands on its own: links and pictures are full URLs, so it can be pasted into any LLM. */
export async function markdown(page: Page): Promise<string> {
  const body = (await page.data.getText("raw"))
    .replace(/^---\n[\s\S]*?\n---\n/, "")
    .replace(/<!--[\s\S]*?-->\n*/g, "")
    // A drawn picture has no file: its description stands in.
    .replace(/!\[([^\]]*)\]\(shots\/([\w.-]+)\)/g, (all, alt, name) => (isFrame(name) || isScene(name) ? `(Picture: ${alt}.)` : all))
    .replace(/\]\(shots\/([\w.-]+)\)/g, (_, name) => `](${site}/shots/${shotFile(name)})`)
    .replace(/\]\((?!https?:|mailto:|#)([\w-]+)(#[\w-]+)?\)/g, (_, slug, hash = "") => `](${site}/md/${slug}.md${hash})`);
  return `# ${page.data.title}\n\n> ${page.data.description}\n> Part of the canopy docs: ${site}${page.url}\n> Every page: ${site}/llms.txt\n\n${body.trim()}\n`;
}
