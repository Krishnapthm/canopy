"use client";
import { useNotebookLayout } from "fumadocs-ui/layouts/notebook";
import { SearchTrigger } from "fumadocs-ui/layouts/shared/slots/search-trigger";
import { Brand, GitHub } from "./mark";

/** The bar across the top. Search and the menu are here only where the sidebar is not. */
export function Header() {
  const { trigger: Menu } = useNotebookLayout().slots.sidebar;
  return (
    <header id="nd-subnav" className="bar">
      <Brand />
      <a className="icon" href="https://github.com/Krishnapthm/canopy" target="_blank" rel="noopener" aria-label="canopy on GitHub"><GitHub /></a>
      <a className="get" href="https://krishnapthm.github.io/canopy/#install">get canopy</a>
      <SearchTrigger className="icon narrow" />
      <Menu className="icon narrow"><svg viewBox="0 0 18 18" width="18" height="18" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><path d="M2 6h14M2 12h14" /></svg></Menu>
    </header>
  );
}
