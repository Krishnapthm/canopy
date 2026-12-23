import { DocsPage } from "fumadocs-ui/layouts/docs/page";
import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { components } from "@/components/markdown";
import { source, text } from "@/lib/source";

type Props = { params: Promise<{ slug?: string[] }> };

const edit = "https://github.com/Krishnapthm/canopy/edit/main/docs/site/content/";

export default async function Page({ params }: Props) {
  const page = source.getPage((await params).slug);
  if (!page) notFound();
  const Body = page.data.body;
  const order = source.getPageTree().children.filter((n) => n.type === "page");
  const next = order[order.findIndex((n) => n.url === page.url) + 1];
  return (
    <>
      <DocsPage breadcrumb={{ enabled: false }} footer={{ enabled: false }} tableOfContent={{ enabled: false }} tableOfContentPopover={{ enabled: false }}>
        <article className="doc">
          <h1>{page.data.title}</h1>
          <p className="quiet">{page.data.description}</p>
          <Body components={components} />
          <footer className="end">
            {next && <Link href={next.url}><span className="quiet">next</span> {next.name}</Link>}
            <a className="quiet" href={edit + page.path}>edit this page</a>
          </footer>
        </article>
      </DocsPage>
      {page.data.toc.length > 1 && (
        <nav className="tree" aria-label="On this page">
          <ul>{page.data.toc.map((h) => <li key={h.url}><a href={h.url} data-depth={h.depth}>{text(h.title)}</a></li>)}</ul>
        </nav>
      )}
    </>
  );
}

export const dynamicParams = false;
export const generateStaticParams = () => source.generateParams();

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const page = source.getPage((await params).slug);
  if (!page) notFound();
  return { title: page.url === "/" ? { absolute: "canopy docs" } : page.data.title, description: page.data.description };
}
