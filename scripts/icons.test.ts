import { test, expect } from "bun:test";
import { existsSync, readFileSync } from "node:fs";

const root = new URL("..", import.meta.url).pathname;
const icons = [...new Bun.Glob("defaults/{icons,mods,frame}/**/*.svg").scanSync(root)];

// Icons take the text color where they are drawn, so none may bring its own.
test("no shipped icon has a color of its own", () => {
  const bad = icons.filter((path) => {
    const svg = readFileSync(root + path, "utf8");
    const colors = [...svg.matchAll(/\b(?:fill|stroke|stop-color|color)\s*[=:]\s*["']?([^"';>]+)/g)];
    // A root with no `fill` paints black, which is a fixed color too.
    return !/<svg\b[^>]*\sfill=/.test(svg) || /<style\b|Gradient\b/.test(svg) || colors.some(([, value]) => value !== "none" && value !== "currentColor");
  });
  expect(icons.length).toBeGreaterThan(200);
  expect(bad).toEqual([]);
});

// A missing icon draws nothing and raises no error, so check every path the code names.
// `icon.svg` is the made-up name the mod tests use.
test("every icon named in the code is shipped", () => {
  const code = ["src", "crates/ai-elements/src", "defaults"].flatMap((dir) => [...new Bun.Glob(`${dir}/**/*.{rs,js,json}`).scanSync(root)]);
  const named = code.flatMap((path) => [...readFileSync(root + path, "utf8").matchAll(/["'`]((?:icons|mods|frame)\/[\w./-]+\.svg)["'`]/g)].map(([, icon]) => icon));
  expect(named.length).toBeGreaterThan(50);
  expect(named.filter((icon) => !icon.endsWith("/icon.svg") && !existsSync(`${root}defaults/${icon}`))).toEqual([]);
});
