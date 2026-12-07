import { test, expect } from "bun:test";
import { readFile } from "node:fs/promises";

const source = await readFile(new URL("../defaults/mods/changes/main.js", import.meta.url), "utf8");
const rowsSource = source.slice(source.indexOf("const untab ="), source.indexOf("\nexport default class"));
const { diffRows, reviewRows } = new Function(`${rowsSource}; return { diffRows, reviewRows };`)();

test("Changes keeps tab indentation, to the next 4-column stop", () => {
  const rows = diffRows(["@@ -1,2 +1,2 @@", "-\tif x {", "+\t\tif x {", " a\tb", "+    spaces"]);
  expect(rows.map((r: { text: string }) => r.text)).toEqual(["@@ -1,2 +1,2 @@", "    if x {", "        if x {", "a   b", "    spaces"]);
});

test("expanded diffs sit directly below their file and stop sticking at the next file", () => {
  const files = [{ path: "one.txt" }, { path: "two.txt" }, { path: "three.txt" }];
  const open = new Map([
    ["one.txt", { rows: diffRows(["+first", "+second"]) }],
    ["two.txt", { rows: diffRows(["-old"]) }],
  ]);
  const { rows, sections } = reviewRows(files, open);
  expect(rows.map((row: { key: string }) => row.key)).toEqual([
    "file:one.txt", "diff:0:one.txt", "diff:1:one.txt", "file:two.txt", "diff:0:two.txt", "file:three.txt",
  ]);
  expect(sections).toEqual([[0, 3], [3, 5]]);
  open.delete("one.txt");
  expect(reviewRows(files, open).sections).toEqual([[1, 3]]);
});
