import { expect, test } from "bun:test";
import { readFile } from "node:fs/promises";
import { fold, parseChangelog, releaseNotes, toMarkdown } from "../docs/site/lib/changelog";

const good = `# Canopy changelog

intro

## [0.2.0] - 2026-01-02

### new

- a thing with \`code\`

### fixed

- a bug

## [0.1.0] - 2026-01-01

### performance

- faster
`;

test("reads releases and prints one entry", () => {
  expect(parseChangelog(good).map((r) => r.version)).toEqual(["0.2.0", "0.1.0"]);
  expect(releaseNotes(good, "0.2.0")).toBe("### new\n\n- a thing with `code`\n\n### fixed\n\n- a bug");
  expect(toMarkdown(parseChangelog(good))).toContain("## 0.1.0\n\njanuary 1, 2026\n\n### performance");
});

test("says what is wrong", () => {
  expect(() => releaseNotes(good, "0.3.0")).toThrow("no entry for 0.3.0");
  const bad: [string, string][] = [
    ["## 0.3.0", "release heading"],
    ["## [0.3.0] - 2026-02-30", "no such date"],
    ["## [0.3.0] - 2026-02-01", "0.3.0 is empty"],
    ["## [0.3.0] - 2026-02-01\n### new", "empty \"new\" group"],
    ["## [0.3.0] - 2026-02-01\n### added\n- x", "one of new"],
    ["## [0.3.0] - 2026-02-01\n### fixed\n- x\n### new\n- y", "this order"],
    ["## [0.3.0] - 2026-02-01\nsome prose", "expected a group"],
    ["## [0.3.0] - 2026-02-01\n### new\n- **bold** lead", "no bold"],
    ["## [0.2.0] - 2026-02-01\n### new\n- x", "listed twice"],
  ];
  for (const [entry, problem] of bad) expect(() => parseChangelog(`${good}\n${entry}\n`)).toThrow(problem);
});

test("folds only when it hides more than two", () => {
  const items = (n: number) => Array.from({ length: n }, (_, i) => `${i}`);
  expect(fold(items(10)).rest).toEqual([]);
  expect(fold(items(11))).toEqual({ first: items(8), rest: ["8", "9", "10"] });
});

// CI runs `bun test scripts/`, so this is the check that the real file parses.
test("CHANGELOG.md parses and follows the docs' word rules", async () => {
  const source = await readFile(new URL("../CHANGELOG.md", import.meta.url), "utf8");
  expect(parseChangelog(source).length).toBeGreaterThan(0);
  expect(source).not.toMatch(/\u2014|\b(simply|easily|seamless(ly)?|powerful|robust|leverage|utilize)\b/i);
});

test("the command fails for a missing version", () => {
  const run = Bun.spawnSync(["bun", `${import.meta.dir}/changelog.ts`, "v99.0.0"]);
  expect(run.exitCode).toBe(1);
  expect(run.stderr.toString()).toContain("no entry for 99.0.0");
});
