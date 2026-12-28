import { createFromSource } from "fumadocs-core/search/server";
import { lowercase } from "@/lib/lowercase";
import { groups, source } from "@/lib/source";

export const dynamic = "force-static";
/** The index holds what results show, so its text is in the site's casing. A search ignores case. */
export const { staticGET: GET } = createFromSource(source, {
  buildIndex: ({ url, data: { title, description, structuredData } }) => ({
    id: url,
    url,
    title: lowercase(title),
    breadcrumbs: [lowercase(groups().find((g) => g.pages.some((p) => p.url === url))!.title)],
    description: description && lowercase(description),
    structuredData: {
      headings: structuredData.headings.map((h) => ({ ...h, content: lowercase(h.content) })),
      contents: structuredData.contents.map((c) => ({ ...c, content: lowercase(c.content) })),
    },
  }),
});
