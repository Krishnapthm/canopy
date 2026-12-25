"use client";
import { useStaticSearch } from "fumadocs-core/search/client/orama-static";
import { SearchDialog, SearchDialogClose, SearchDialogContent, SearchDialogHeader, SearchDialogIcon, SearchDialogInput, SearchDialogList, SearchDialogOverlay } from "fumadocs-ui/components/dialog/search";
import type { SharedProps } from "fumadocs-ui/contexts/search";
import { useEffect } from "react";

const INDEX = "/canopy/docs/search.json";

type Item = NonNullable<ReturnType<typeof useStaticSearch>["data"]>["items"][number];
const plain = (i: Item) => ("content" in i ? String(i.content).replace(/<\/?mark>/g, "") : "");

/** Results come as a page followed by its matches. Pages whose title has the words searched for go to the top, an exact title first. */
function titlesFirst(items: Item[], search: string): Item[] {
  const pages: Item[][] = [];
  for (const item of items) {
    if (item.type === "page" || !pages.length) pages.push([item]);
    // A match inside a table is raw Markdown; the page above it already answers.
    else if (!plain(item).startsWith("|")) pages.at(-1)!.push(item);
  }
  const words = search.trim().toLowerCase();
  const rank = ([page]: Item[]) => { const title = plain(page).toLowerCase(); return title === words ? 0 : title.includes(words) ? 1 : 2; };
  return pages.sort((a, b) => rank(a) - rank(b)).flat();
}

/** Fumadocs' own dialog over an index that is one file, since GitHub Pages runs no server. */
export default function Search(props: SharedProps) {
  const { search, onSearchChange, data, isLoading } = useStaticSearch({ from: INDEX });
  // Fumadocs downloads the index on the first key. Opening the dialog puts it in the browser's cache before that.
  useEffect(() => { if (props.open) fetch(INDEX).catch(() => {}); }, [props.open]);
  const items = data && { ...data, items: titlesFirst(data.items, search) };
  return (
    <SearchDialog search={search} onSearchChange={onSearchChange} data={items} isLoading={isLoading} {...props}>
      <SearchDialogOverlay />
      <SearchDialogContent>
        <SearchDialogHeader><SearchDialogIcon /><SearchDialogInput /><SearchDialogClose /></SearchDialogHeader>
        <SearchDialogList />
      </SearchDialogContent>
    </SearchDialog>
  );
}
