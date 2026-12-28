// The format of CHANGELOG.md, the one place release notes are written. The docs page and the release workflow
// both read it through here (scripts/changelog.ts), and anything off the format throws.

export const GROUPS = ["new", "changed", "fixed", "performance"] as const;
export type Group = (typeof GROUPS)[number];
export type Release = { version: string; date: string; groups: { name: Group; items: string[] }[] };

/** A group shows its first `SHOWN` items, and folds the rest only when that hides more than two. */
export const SHOWN = 8;
export const fold = (items: string[]) => {
  const at = items.length > SHOWN + 2 ? SHOWN : items.length;
  return { first: items.slice(0, at), rest: items.slice(at) };
};

/** The id of a version on the page: `0-1-11`. */
export const anchor = (version: string) => version.replaceAll(".", "-");
/** `2026-12-13` as `december 13, 2026`. */
export const longDate = (date: string) => new Date(date).toLocaleDateString("en-US", { month: "long", day: "numeric", year: "numeric", timeZone: "UTC" }).toLowerCase();

const isGroup = (name: string): name is Group => (GROUPS as readonly string[]).includes(name);

/** Every release, in file order. What comes before the first `## ` is free text. */
export function parseChangelog(source: string): Release[] {
  const releases: Release[] = [];
  let headingLine = 0;
  const fail = (line: number, problem: string): never => { throw new Error(`CHANGELOG.md:${line}: ${problem}`); };
  const close = () => {
    const release = releases.at(-1);
    if (!release) return;
    if (!release.groups.length) fail(headingLine, `${release.version} is empty`);
    for (const group of release.groups) if (!group.items.length) fail(headingLine, `${release.version} has an empty "${group.name}" group`);
  };
  source.split(/\r?\n/).forEach((text, i) => {
    const n = i + 1;
    const release = releases.at(-1);
    if (text.startsWith("## ")) {
      close();
      const [, version, date] = text.match(/^## \[(\d+\.\d+\.\d+)\] - (\d{4}-\d{2}-\d{2})$/) ?? fail(n, "a release heading is `## [x.y.z] - yyyy-mm-dd`");
      if (Number.isNaN(Date.parse(date)) || new Date(date).toISOString().slice(0, 10) !== date) fail(n, `no such date: ${date}`);
      if (releases.some((r) => r.version === version)) fail(n, `${version} is listed twice`);
      releases.push({ version, date, groups: [] });
      headingLine = n;
    } else if (!release || !text.trim()) {
      return;
    } else if (text.startsWith("### ")) {
      const name = text.slice(4);
      if (!isGroup(name)) return fail(n, `a group is one of ${GROUPS.join(", ")}`);
      const last = release.groups.at(-1);
      if (last && GROUPS.indexOf(name) <= GROUPS.indexOf(last.name)) fail(n, `groups go in this order, once each: ${GROUPS.join(", ")}`);
      release.groups.push({ name, items: [] });
    } else {
      const group = release.groups.at(-1);
      if (!group || !text.startsWith("- ") || !text.slice(2).trim()) return fail(n, "expected a group heading or a `- ` item on one line");
      if (/\*\*|\]\(/.test(text)) fail(n, "an item is plain text and `code`: no bold, no links");
      group.items.push(text.slice(2).trim());
    }
  });
  close();
  return releases;
}

/** The Markdown of one release without its heading, for the GitHub release notes. */
export function releaseNotes(source: string, version: string): string {
  const release = parseChangelog(source).find((r) => r.version === version);
  if (!release) throw new Error(`CHANGELOG.md has no entry for ${version}: add \`## [${version}] - yyyy-mm-dd\` before tagging`);
  return body(release);
}

const body = (release: Release) => release.groups.map((g) => `### ${g.name}\n\n${g.items.map((i) => `- ${i}`).join("\n")}`).join("\n\n");

/** The whole page as plain Markdown, nothing folded. */
export const toMarkdown = (releases: Release[]) => releases.map((r) => `## ${r.version}\n\n${longDate(r.date)}\n\n${body(r)}`).join("\n\n");
