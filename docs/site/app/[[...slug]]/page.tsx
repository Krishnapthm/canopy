import { DocsPage } from "fumadocs-ui/layouts/notebook/page";
import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { CopyPrompt } from "@/components/copy-prompt";
import { components } from "@/components/markdown";
import { lowercase } from "@/lib/lowercase";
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
  const [previous, next] = at < 0 ? [] : [order[at - 1], order[at + 1]];
  const toc = page.data.toc.map((h) => ({ ...h, title: text(h.title) }));
  return (
    <DocsPage toc={toc.length > 1 ? toc : []} breadcrumb={{ enabled: false }} footer={{ enabled: false }} tableOfContentPopover={{ enabled: false }}>
      <div className="doc">
        <header className="head"><h1>{lowercase(page.data.title)}</h1><a className="copy" href={`/canopy/docs${markdownUrl(page)}`} type="text/markdown">Markdown</a><CopyPrompt url={`/canopy/docs${markdownUrl(page)}`} /></header>
        <Body components={components} />
        {(previous || next) && (
          <nav className="end" aria-label="previous and next page">
            {previous && <Link href={previous.url}><span className="quiet">previous</span>{lowercase(previous.data.title)}</Link>}
            {next && <Link className="next" href={next.url}><span className="quiet">next</span>{lowercase(next.data.title)}</Link>}
          </nav>
        )}
      </div>
    </DocsPage>
  );
}

export const dynamicParams = false;
export const generateStaticParams = () => source.generateParams();

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const page = source.getPage((await params).slug);
  if (!page) notFound();
  return { title: page.url === "/" ? { absolute: "canopy docs" } : lowercase(page.data.title), description: lowercase(page.data.description ?? ""), alternates: { canonical: site + (page.url === "/" ? "/" : `${page.url}/`), types: { "text/markdown": site + markdownUrl(page) } } };
}
