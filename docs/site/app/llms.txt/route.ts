import { groups, source } from "@/lib/source";

export const dynamic = "force-static";

/** The index an agent reads first: every page with its one-line description. */
export function GET() {
  const base = "https://krishnapthm.github.io/canopy/docs";
  const list = groups().map((g) => `## ${g.title}\n\n${g.pages.map((p) => `- [${p.title}](${base}${p.url}): ${source.getPageByHref(p.url)?.page.data.description ?? ""}`).join("\n")}`);
  return new Response(`# canopy\n\nAn open canvas for coding agents. Every page in one file: ${base}/llms-full.txt\n\n${list.join("\n\n")}\n`);
}
