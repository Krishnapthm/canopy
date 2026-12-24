import { DocsLayout } from "fumadocs-ui/layouts/docs";
import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
import { GitHub, Mark } from "@/components/mark";
import { Providers } from "@/components/providers";
import { source } from "@/lib/source";
import "fumadocs-ui/style.css";
import "./site.css";

export const metadata: Metadata = {
  metadataBase: new URL("https://krishnapthm.github.io"),
  title: { default: "canopy docs", template: "%s · canopy docs" },
  icons: "/canopy/docs/canopy-mark.svg",
};
export const viewport: Viewport = { themeColor: "#161513" };

// Apple devices set type in the system font, like the landing page; every other one gets the self-hosted Inter.
const apple = `if(/^(mac|iphone|ipad|ipod)/i.test(navigator.userAgentData?.platform||navigator.platform))document.documentElement.classList.add("apple")`;

export default function Layout({ children }: { children: ReactNode }) {
  return (
    // Dark only, for now: site.css still has the light theme.
    <html lang="en" className="dark" suppressHydrationWarning>
      <body>
        <script dangerouslySetInnerHTML={{ __html: apple }} />
        <Providers>
          <DocsLayout tree={source.getPageTree()} nav={{ title: <><Mark />canopy docs</> }} links={[{ text: "home", url: "https://krishnapthm.github.io/canopy/" }]} themeSwitch={{ enabled: false }} sidebar={{ collapsible: false, footer: <a className="ghost" href="https://github.com/Krishnapthm/canopy" target="_blank" rel="noopener"><GitHub />github</a> }}>
            {children}
          </DocsLayout>
        </Providers>
      </body>
    </html>
  );
}
