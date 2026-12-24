"use client";
import { RootProvider } from "fumadocs-ui/provider/next";
import type { ReactNode } from "react";
import Search from "./search";

/** No theme provider: the site is dark only (`class="dark"` in app/layout.tsx). */
export function Providers({ children }: { children: ReactNode }) {
  return <RootProvider theme={{ enabled: false }} search={{ SearchDialog: Search }}>{children}</RootProvider>;
}
