"use client";
import { RootProvider } from "fumadocs-ui/provider/next";
import type { ReactNode } from "react";
import Search from "./search";

/** Light only, like the landing page. */
export function Providers({ children }: { children: ReactNode }) {
  return <RootProvider theme={{ enabled: false }} search={{ SearchDialog: Search }}>{children}</RootProvider>;
}
