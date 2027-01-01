import { readFileSync } from "node:fs";

/** What canopy is on one page, for agents: the top of llms.txt and llms-full.txt, and the landing page as Markdown. */
export const overview = readFileSync("overview.md", "utf8").trim();
