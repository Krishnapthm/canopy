"use client";
import { RootProvider } from "fumadocs-ui/provider/next";
import type { ReactNode } from "react";
import Search from "./search";

/** Light or dark follows the system until the person picks one in the sidebar. */
export function Providers({ children }: { children: ReactNode }) {
  return <RootProvider theme={{ hotKey: false }} search={{ SearchDialog: Search }}>{children}</RootProvider>;
}
