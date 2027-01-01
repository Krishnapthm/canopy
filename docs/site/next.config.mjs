import { resolve } from "node:path";
import { createMDX } from "fumadocs-mdx/next";

// Built to plain files and served by GitHub Pages next to the landing page (.github/workflows/pages.yml).
export default createMDX()({
  output: "export",
  // The pictures are drawn with the landing page's own parts, in ../../site.
  turbopack: { root: resolve(import.meta.dirname, "../..") },
  basePath: "/canopy/docs",
  trailingSlash: true,
  agentRules: false,
  experimental: { agentUpgrade: false },
  images: { unoptimized: true },
});
