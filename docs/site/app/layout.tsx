import { DocsLayout } from "fumadocs-ui/layouts/notebook";
import { FullSearchTrigger } from "fumadocs-ui/layouts/shared/slots/search-trigger";
import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
import { Header } from "@/components/header";
import { Providers } from "@/components/providers";
import { tree } from "@/lib/source";
import "fumadocs-ui/style.css";
import "./site.css";

export const metadata: Metadata = {
  metadataBase: new URL("https://krishnapthm.github.io"),
  title: { default: "canopy docs", template: "%s · canopy docs" },
  icons: "/canopy/docs/canopy-mark.svg",
};
export const viewport: Viewport = { themeColor: "#0f1112" };

// Apple devices set type in the system font, like the landing page; every other one gets the self-hosted Inter.
const apple = `if(/^(mac|iphone|ipad|ipod)/i.test(navigator.userAgentData?.platform||navigator.platform))document.documentElement.classList.add("apple")`;

export default function Layout({ children }: { children: ReactNode }) {
  return (
    // Dark only, for now: site.css still has the light theme.
    <html lang="en" className="dark" suppressHydrationWarning>
      <head><link rel="describedby" type="text/markdown" href="/canopy/docs/llms.txt" /></head>
      <body>
        <script dangerouslySetInnerHTML={{ __html: apple }} />
        <Providers>
          <DocsLayout tree={tree()} tabs={false} nav={{ mode: "top" }} slots={{ header: Header }} themeSwitch={{ enabled: false }} sidebar={{ collapsible: false, banner: <FullSearchTrigger className="find" /> }}>
            {children}
          </DocsLayout>
        </Providers>
      </body>
    </html>
  );
}
