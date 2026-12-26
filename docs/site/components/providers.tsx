"use client";
import { RootProvider } from "fumadocs-ui/provider/next";
import type { ReactNode } from "react";
import Search from "./search";

// Fumadocs' own words, in the site's casing.
const translations = {
  "No results found(search dialog)": "no results found",
  "On this page(table of contents)": "on this page",
  "Search failed(search dialog)": "search failed",
  "Search(search dialog)": "search",
  "Search(search trigger)": "search",
  "Skip to Content(skip link)": "skip to content",
};

/** No theme provider: the site is dark only (`class="dark"` in app/layout.tsx). */
export function Providers({ children }: { children: ReactNode }) {
  return <RootProvider theme={{ enabled: false }} i18n={{ translations }} search={{ SearchDialog: Search }}>{children}</RootProvider>;
}
