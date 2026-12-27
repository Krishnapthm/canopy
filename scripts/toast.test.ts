import { test, expect } from "bun:test";
import { readFile } from "node:fs/promises";

const source = (await readFile(new URL("../defaults/mods/toast/main.js", import.meta.url), "utf8"))
  .replace(/^import .*;\n/gm, "").replace("export default class Toast", "class Toast").replace(/^export /gm, "");

// Renders the toast with `p` as its props; click handlers are keyed by the id set before them.
function harness(p: Record<string, unknown>) {
  const clicks: Record<string, (e: unknown, cx: unknown) => void> = {};
  const kept: string[] = [], closed: string[] = [], copied: string[] = [];
  const actions: [string, unknown][] = [];
  let id = "";
  const element: any = new Proxy({}, { get: (_, name) => (...args: any[]) => {
    if (name === "id") id = args[0];
    if (name === "on_click") clicks[id] = args[0];
    if (name === "when" && args[0]) args[1](element);
    return element;
  } });
  const make = () => element;
  const Toast = new Function("View", "div", "image", "svg", "v_flex", "h_flex", "props", "closeOverlay", "keepOverlay", "run", "theme", "ui", `${source}; return Toast;`)(
    class {}, make, make, make, make, make, () => p, (o: string) => closed.push(o), (o: string) => kept.push(o), (name: string, args: unknown) => actions.push([name, args]), () => ({}),
    { button: (i: string) => { id = i; return element; }, iconButton: (i: string) => { id = i; return element; } });
  const toast = new Toast();
  const render = () => { for (const k in clicks) delete clicks[k]; toast.render(); };
  const cx = { stop_propagation() {}, notify() {}, write_to_clipboard: (t: string) => copied.push(t) };
  render();
  return { toast, clicks, kept, closed, copied, actions, render, cx };
}

test("a short toast runs its action and closes", () => {
  const h = harness({ overlay: "o1", title: "Done", action: { name: "pane.focus", args: { pane: "p1" } } });
  expect(h.clicks["toast-expand"]).toBeUndefined();
  h.clicks.toast(null, h.cx);
  expect(h.actions).toEqual([["pane.focus", { pane: "p1" }]]);
  expect(h.closed).toEqual(["o1"]);
});

test("body and chevron expand a long toast without running its jump action", () => {
  const body = "Live simulator: The simulator helper stopped (signal 9). Showing screenshots.";
  const h = harness({ overlay: "o1", title: "Simulator", body, level: "error", action: { name: "pane.focus", args: { pane: "p2" } } });
  h.clicks.toast(null, h.cx);
  expect(h.kept).toEqual(["o1"]);
  expect(h.actions).toEqual([]);
  expect(h.closed).toEqual([]);
  h.render();
  h.clicks["toast-copy"](null, h.cx);
  expect(h.copied).toEqual([`Simulator
${body}`]);
  h.clicks["toast-expand"](null, h.cx);
  h.render();
  expect(h.clicks["toast-copy"]).toBeUndefined();
  h.clicks["toast-expand"](null, h.cx);
  h.render();
  expect(h.kept).toEqual(["o1"]);
  h.clicks["toast-jump"](null, h.cx);
  expect(h.actions).toEqual([["pane.focus", { pane: "p2" }]]);
  expect(h.closed).toEqual(["o1"]);
});

test("a kept toast can be closed after collapsing it", () => {
  const h = harness({ overlay: "o1", title: "Toast", body: "Line one\nLine two" });
  h.clicks["toast-expand"](null, h.cx);
  h.render();
  h.clicks["toast-expand"](null, h.cx);
  h.render();
  h.clicks["toast-close"](null, h.cx);
  expect(h.closed).toEqual(["o1"]);
});

test("extra action buttons each run their own command and close the toast", () => {
  const h = harness({ overlay: "o1", title: "Memory", actions: [{ label: "Show devices", name: "pane.focus", args: { pane: "p1" } }, { label: "Share devices instead", name: "config.set", args: { key: "verify.devices", value: "shared" } }] });
  h.clicks["toast-act-1"](null, h.cx);
  expect(h.actions).toEqual([["config.set", { key: "verify.devices", value: "shared" }]]);
  expect(h.closed).toEqual(["o1"]);
});
