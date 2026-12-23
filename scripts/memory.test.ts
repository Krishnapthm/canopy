import { test, expect } from "bun:test";
import { readFile } from "node:fs/promises";

const full = await readFile(new URL("../defaults/mods/memory/main.js", import.meta.url), "utf8");
const source = full.slice(0, full.indexOf("export default class")).replace(/^import .*;\n/gm, "").replace(/^export /gm, "");
const { label, size } = new Function(`${source}; return { label, size };`)();

test("a file is listed by its name, without folder or extension", () => {
  expect(label("profile.md")).toBe("profile");
  expect(label("notes/db-choice.md")).toBe("db-choice");
  expect(label("journal/2026-12-20.md")).toBe("2026-12-20");
});

test("sizes read in bytes below 1 KB, then KB", () => {
  expect(size(0)).toBe("0 B");
  expect(size(1023)).toBe("1023 B");
  expect(size(1536)).toBe("1.5 KB");
  expect(size(20480)).toBe("20 KB");
});
