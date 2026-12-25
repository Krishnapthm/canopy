import { groups, markdown } from "@/lib/source";

export const dynamic = "force-static";

/** The whole docs as one text file, in sidebar order, for agents. */
export async function GET() {
  return new Response((await Promise.all(groups().flatMap((g) => g.pages).map(markdown))).join("\n"));
}
