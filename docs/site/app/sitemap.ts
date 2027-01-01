import type { MetadataRoute } from "next";
import { groups, site } from "@/lib/source";

export const dynamic = "force-static";

/** Every page, the landing page included: .github/workflows/pages.yml also serves it from the root. */
export default function sitemap(): MetadataRoute.Sitemap {
  const pages = groups().flatMap((g) => g.pages).map((p) => site + (p.url === "/" ? "/" : `${p.url}/`));
  return [site.replace(/docs$/, ""), ...pages].map((url) => ({ url }));
}
