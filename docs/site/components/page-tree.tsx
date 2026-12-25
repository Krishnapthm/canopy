"use client";
import { AnchorProvider, useActiveAnchors } from "fumadocs-core/toc";

type Heading = { title: string; url: string; depth: number };

/** The page's headings on the right. The ones on screen are lit as the page scrolls. */
export const PageTree = ({ headings }: { headings: Heading[] }) => <AnchorProvider toc={headings}><List headings={headings} /></AnchorProvider>;

function List({ headings }: { headings: Heading[] }) {
  const active = useActiveAnchors();
  return (
    <nav className="tree" aria-label="On this page">
      <ul>{headings.map((h) => <li key={h.url}><a href={h.url} aria-current={active.includes(h.url.slice(1)) ? "location" : undefined}>{h.title}</a></li>)}</ul>
    </nav>
  );
}
