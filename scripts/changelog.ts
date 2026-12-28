// Prints one release's entry from CHANGELOG.md: `bun scripts/changelog.ts 0.1.11` (a leading v is fine).
// Fails when the entry is missing, empty or the file is malformed. The release workflow and
// `just pre-release` both gate on it.
import { readFile } from "node:fs/promises";
import { releaseNotes } from "../docs/site/lib/changelog";

const version = process.argv[2]?.replace(/^v/, "");
try {
  if (!version) throw new Error("usage: bun scripts/changelog.ts <version>");
  console.log(releaseNotes(await readFile(new URL("../CHANGELOG.md", import.meta.url), "utf8"), version));
} catch (error) {
  console.error((error as Error).message);
  process.exit(1);
}
