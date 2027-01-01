import { readFileSync } from "node:fs";
import { createElement } from "react";
import { Changelog } from "@/components/changelog";
import { anchor, longDate, parseChangelog, toMarkdown } from "./changelog";

const intro = "what changed in each release of canopy, newest first.";
// Read at build time (and once per `next dev` start), from the repository root.
const releases = parseChangelog(readFileSync("../../CHANGELOG.md", "utf8"));

/** `/changelog` as a page like any other, so the sidebar, the right tree, search and the Markdown files all take it. */
export const changelogPage = {
  type: "page" as const,
  path: "changelog.md",
  data: {
    title: "what's new",
    description: "What changed in each release of canopy.",
    body: () => createElement(Changelog, { intro, releases }),
    toc: releases.map((r) => ({ title: r.version, url: `#${anchor(r.version)}`, depth: 2 })),
    structuredData: {
      headings: releases.map((r) => ({ id: anchor(r.version), content: r.version })),
      contents: [
        { heading: undefined, content: intro },
        ...releases.flatMap((r) => [longDate(r.date), ...r.groups.flatMap((g) => g.items)].map((content) => ({ heading: anchor(r.version), content }))),
      ],
    },
    getText: async (_: "raw" | "processed") => `${intro}\n\n${toMarkdown(releases)}\n`,
  },
};
