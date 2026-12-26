import { loader } from "fumadocs-core/source";
import { defineDocs } from "fumadocs-mdx/macro";
import { changelogPage } from "./changelog-page";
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

type Tree = ReturnType<typeof source.getPageTree>;
type Section = Extract<Tree["children"][number], { type: "folder" }>;
type Page = NonNullable<ReturnType<typeof source.getPage>>;

/** The sidebar: pages before the first `---name---` line of content/meta.json are plain rows. Each such line starts a section that links to its first page and folds with its chevron. */
export function tree(): Tree {
  const root = source.getPageTree();
  const children: Tree["children"] = [];
  let section: Section | undefined;
  for (const node of root.children) {
    if (node.type === "separator") children.push((section = { type: "folder", name: node.name, children: [] }));
    if (node.type !== "page") continue;
    if (!section) {
      children.push(node);
      continue;
    }
    section.index ??= node;
    // The section's own row stands for a first page of the same name; "canvas" twice reads as a mistake.
    if (node.name !== section.name) section.children.push(node);
  }
  return { ...root, children };
}

/** Every page in sidebar order: the rows above the first section as "canopy", then by section. */
export const groups = () => {
  const { children } = tree();
  return [
    { title: "canopy", nodes: children.filter((n) => n.type === "page") },
    ...children.filter((n) => n.type === "folder").map((s) => ({ title: String(s.name), nodes: [s.index, ...s.children] })),
  ].map(({ title, nodes }) => ({
    title,
    pages: [...new Set(nodes.flatMap((n) => (n?.type === "page" ? [source.getPageByHref(n.url)!.page] : [])))],
  }));
};

export const site = "https://krishnapthm.github.io/canopy/docs";
/** The Markdown file of a page: `canvas.md`, and `index.md` for the first one. app/md serves it. */
export const markdownFile = (page: Page) => `${page.slugs.join("/") || "index"}.md`;
export const markdownUrl = (page: Page) => `/md/${markdownFile(page)}`;

/** One page as Markdown that stands on its own: links and pictures are full URLs, so it can be pasted into any LLM. */
export async function markdown(page: Page): Promise<string> {
  const body = (await page.data.getText("raw"))
    .replace(/^---\n[\s\S]*?\n---\n/, "")
    .replace(/<!--[\s\S]*?-->\n*/g, "")
    .replace(/\]\(shots\/([\w.-]+)\)/g, (_, name) => `](${site}/shots/${shotFile(name)})`)
    .replace(/\]\((?!https?:|mailto:|#)([\w-]+)(#[\w-]+)?\)/g, (_, slug, hash = "") => `](${site}/md/${slug}.md${hash})`);
  return `# ${page.data.title}\n\n> ${page.data.description}\n> Part of the Canopy docs: ${site}${page.url}\n\n${body.trim()}\n`;
}
