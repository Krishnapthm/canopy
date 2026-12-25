import { markdown, markdownFile, source } from "@/lib/source";

export const dynamic = "force-static";
export const dynamicParams = false;
export const generateStaticParams = () => source.getPages().map((p) => ({ file: markdownFile(p) }));

/** One page as Markdown. `bun run build` also copies these beside the pages, since agents try `<page>.md` first. */
export async function GET(_: Request, { params }: { params: Promise<{ file: string }> }) {
  const { file } = await params;
  return new Response(await markdown(source.getPages().find((p) => markdownFile(p) === file)!));
}
