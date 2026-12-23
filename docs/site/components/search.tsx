"use client";
import { useStaticSearch } from "fumadocs-core/search/client/orama-static";
import { SearchDialog, SearchDialogClose, SearchDialogContent, SearchDialogHeader, SearchDialogIcon, SearchDialogInput, SearchDialogList, SearchDialogOverlay } from "fumadocs-ui/components/dialog/search";
import type { SharedProps } from "fumadocs-ui/contexts/search";

/** Fumadocs' own dialog over an index that is one file, since GitHub Pages runs no server. */
export default function Search(props: SharedProps) {
  const { search, onSearchChange, data, isLoading } = useStaticSearch({ from: "/canopy/docs/search.json" });
  // A match inside a table comes back as its raw Markdown; the page above it already answers.
  const items = data && { ...data, items: data.items.filter((i) => !("content" in i) || !String(i.content).startsWith("|")) };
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
