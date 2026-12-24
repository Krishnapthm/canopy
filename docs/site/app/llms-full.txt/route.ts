import { groups, source } from "@/lib/source";

export const dynamic = "force-static";

/** The whole docs as one text file, in sidebar order, for agents. */
export async function GET() {
  const pages = groups().flatMap((g) => g.pages).map((p) => source.getPageByHref(p.url)!.page);
  const texts = await Promise.all(pages.map(async (p) => `# ${p.data.title}\n\n${p.data.description}\n\n${(await p.data.getText("processed")).trim()}`));
  return new Response(texts.join("\n\n"));
}
