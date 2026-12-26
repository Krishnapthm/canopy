import { DocsPage } from "fumadocs-ui/layouts/docs/page";
import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { CopyPrompt } from "@/components/copy-prompt";
import { components } from "@/components/markdown";
import { PageTree } from "@/components/page-tree";
import { groups, markdownUrl, site, source } from "@/lib/source";
import { text } from "@/lib/text";

type Props = { params: Promise<{ slug?: string[] }> };

export default async function Page({ params }: Props) {
  const page = source.getPage((await params).slug);
  if (!page) notFound();
  const Body = page.data.body;
  // The changelog is for looking things up, not a step in the reading order.
  const order = groups().flatMap((g) => g.pages).filter((n) => n.url !== "/changelog");
  const at = order.findIndex((n) => n.url === page.url);
  const next = at < 0 ? undefined : order[at + 1];
  return (
    <>
      <DocsPage breadcrumb={{ enabled: false }} footer={{ enabled: false }} tableOfContent={{ enabled: false }} tableOfContentPopover={{ enabled: false }}>
        <article className="doc">
          <header className="head"><h1>{page.data.title}</h1><CopyPrompt url={`/canopy/docs${markdownUrl(page)}`} /></header>
          <Body components={components} />
          {next && <footer className="end"><Link href={next.url}><span className="quiet">next</span> {next.data.title}</Link></footer>}
        </article>
      </DocsPage>
      {page.data.toc.length > 1 && <PageTree headings={page.data.toc.map((h) => ({ title: text(h.title), url: h.url, depth: h.depth }))} />}
    </>
  );
}

export const dynamicParams = false;
export const generateStaticParams = () => source.generateParams();

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const page = source.getPage((await params).slug);
  if (!page) notFound();
  return { title: page.url === "/" ? { absolute: "canopy docs" } : page.data.title, description: page.data.description, alternates: { types: { "text/markdown": site + markdownUrl(page) } } };
}
