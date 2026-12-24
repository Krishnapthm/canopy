import { loader } from "fumadocs-core/source";
import { defineDocs } from "fumadocs-mdx/macro";

const docs = defineDocs({ dir: "content", docs: { async: false } });

export const source = loader({ baseUrl: "/", source: docs.toFumadocsSource() });

type Group = { title: string; pages: { url: string; title: string }[] };

/** The pages in the order of content/meta.json, whose `---name---` lines start a group. */
export function groups(): Group[] {
  const out: Group[] = [];
  for (const node of source.getPageTree().children) {
    if (node.type === "separator") out.push({ title: String(node.name), pages: [] });
    if (node.type === "page") out.at(-1)?.pages.push({ url: node.url, title: String(node.name) });
  }
  return out;
}

/** The words of a heading, whatever markup it holds. */
export function text(node: unknown): string {
  if (node == null || typeof node === "boolean") return "";
  if (Array.isArray(node)) return node.map(text).join("");
  if (typeof node === "object") return text((node as { props?: { children?: unknown } }).props?.children);
  return String(node);
}
