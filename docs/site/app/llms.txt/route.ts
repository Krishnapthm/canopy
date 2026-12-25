import { groups, markdownUrl, site } from "@/lib/source";

export const dynamic = "force-static";

/** The index an agent reads first: every page as Markdown, with its one-line description. */
export function GET() {
  const list = groups().map((g) => `## ${g.title}\n\n${g.pages.map((p) => `- [${p.data.title}](${site}${markdownUrl(p)}): ${p.data.description}`).join("\n")}`);
  return new Response(`# canopy\n\n> An open canvas for coding agents on macOS: terminals, agents, browsers and files side by side, and an orchestrator that can run them.\n\nEvery page in one file: ${site}/llms-full.txt\n\n${list.join("\n\n")}\n`);
}
