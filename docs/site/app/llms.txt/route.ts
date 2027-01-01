import { overview } from "@/lib/overview";
import { groups, markdownUrl, site } from "@/lib/source";

export const dynamic = "force-static";

/** The index an agent reads first: what canopy is, then every page as Markdown, with its one-line description. */
export function GET() {
  const list = groups().map((g) => `## ${g.title}\n\n${g.pages.map((p) => `- [${p.data.title}](${site}${markdownUrl(p)}): ${p.data.description}`).join("\n")}`);
  return new Response(`${overview}\n\n### Documentation\n\nEvery page is listed below as Markdown. All of them in one file: ${site}/llms-full.txt\n\n${list.join("\n\n")}\n`);
}
