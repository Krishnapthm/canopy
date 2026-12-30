// Shows a frame the way the docs page will, without a docs server. The frames themselves are live; these PNGs are only for looking.
//   bun preview.ts <name> --parts       prints where each part of the window is, as [x, y, width, height]
//   bun preview.ts <name> --try <dir>   saves "crop" and every crop in the recipe's "try" to <dir>, at the size a reader sees
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { address, type Recipe } from "../../../../docs/site/lib/frames";

type Crop = [x: number, y: number, width: number, height: number];
type Shot = Omit<Recipe, "crop"> & { crop: Crop; try?: Record<string, Crop> };

const W = 1440, H = 900;
/** How wide a picture is on the docs page in a 1440px browser window. */
const PAGE = 865;

const site = resolve(import.meta.dir, "../../../../docs/site"), designs = join(site, "public/designs");
const [name, flag, dir] = process.argv.slice(2);
const shot: Shot | undefined = (await Bun.file(join(designs, "frames.json")).json())[name];
const parts = flag === "--parts", trying = flag === "--try";
if (!shot || !(parts || (trying && dir))) throw new Error("usage: bun preview.ts <name in frames.json> --parts | --try <dir>");
const takes = Object.entries(parts ? {} : { crop: shot.crop, ...shot.try });
for (const [take, [x, y, w, h]] of takes) if (x < 0 || y < 0 || w <= 0 || h <= 0 || x + w > W || y + h > H) throw new Error(`${take}: the crop leaves the ${W}x${H} window`);

const panes = await Bun.build({ entrypoints: [join(site, "lib/panes.ts")], target: "browser" });
const server = Bun.serve({ port: 0, hostname: "127.0.0.1", fetch: async ({ url }) => {
  const name = new URL(url).pathname.split("/").at(-1)!, file = Bun.file(join(designs, name));
  return name === "panes.js" ? new Response(panes.outputs[0]) : await file.exists() ? new Response(file) : new Response(null, { status: 404 });
} });
const profile = mkdtempSync(join(tmpdir(), "canopy-photos-"));
const chrome = Bun.spawn([process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "about:blank"], { stderr: "pipe", stdout: "ignore" });
try {
  let log = "", ws = "";
  const reader = chrome.stderr.getReader();
  while (!ws) {
    const { value, done } = await reader.read();
    if (done) throw new Error(`Chrome did not start: ${log}`);
    log += new TextDecoder().decode(value);
    ws = log.match(/ws:\/\/\S+/)?.[0] ?? "";
  }
  const tab: any = await (await fetch(`http://127.0.0.1:${new URL(ws).port}/json/new?about:blank`, { method: "PUT" })).json();
  const socket = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((ok) => (socket.onopen = ok));
  const waiting = new Map<number, [(v: any) => void, (e: Error) => void]>();
  let id = 0;
  socket.onmessage = (e) => {
    const m = JSON.parse(String(e.data)), w = waiting.get(m.id);
    if (w) m.error ? w[1](new Error(m.error.message)) : w[0](m.result);
  };
  const send = (method: string, params = {}) => new Promise<any>((ok, no) => { waiting.set(++id, [ok, no]); socket.send(JSON.stringify({ id, method, params })); });
  const run = async (expression: string) => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };

  await send("Page.enable");
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await send("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: new URL(address(shot), server.url).href });
  for (let i = 0; !(await run("!!window.app")); i++) { if (i > 100) throw new Error("the design did not open"); await Bun.sleep(100); }
  await run(`(async () => { await window.ready; await (await import("/panes.js")).fillPanes(document, ${JSON.stringify(name)}, ${JSON.stringify(shot)}); })()`);
  // Without the design's own type every measure is wrong, so a missing font stops the preview.
  await run(`(async () => { for (const f of ["400 13px Geist", "400 13px 'Geist Mono'", "400 14px 'JetBrains Mono'"]) if (!(await document.fonts.load(f)).length) throw new Error(f + " did not load"); await document.fonts.ready; })()`);
  await Bun.sleep(900);

  if (parts) for (const line of await run(`(${list})()`)) console.log(line);
  for (const [take, crop] of takes) {
    const [x, y, width, height] = crop;
    const look = await run(`(${inspect})(${JSON.stringify(crop)})`);
    if (look.lights === "cut") throw new Error(`${take}: the crop cuts through the traffic lights. Take all three or none.`);
    if (look.lights === "missing") throw new Error(`${take}: the crop starts at the window's top left corner, so it must show the traffic lights.`);
    const file = join(resolve(dir), `${name}-${take}.png`);
    const { data } = await send("Page.captureScreenshot", { format: "png", clip: { x, y, width, height, scale: (PAGE * 2) / width } });
    await Bun.write(file, Buffer.from(data, "base64"));
    const zoom = PAGE / width;
    console.log(`${file}\n  ${width}x${height} at ${zoom.toFixed(2)}x on the page, so 13px interface text reads as ${(13 * zoom).toFixed(1)}px\n  traffic lights ${look.lights}\n  words cut by the frame: ${look.cut.join(" | ") || "none"}`);
  }
} finally {
  server.stop(true);
  chrome.kill();
  await chrome.exited;
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
}

/** Runs in the page: are the traffic lights in the frame, and which visible words does its edge cut through? */
function inspect([x, y, w, h]: Crop) {
  const inside = (r: DOMRect) => r.left >= x && r.top >= y && r.right <= x + w && r.bottom <= y + h;
  const touches = (r: DOMRect) => r.right > x && r.left < x + w && r.bottom > y && r.top < y + h;
  const lamps = [...document.querySelectorAll(".lights b")].map((b) => b.getBoundingClientRect());
  if (lamps.length !== 3) throw new Error("the design has no traffic lights");
  const lights = lamps.every(inside) ? "in" : lamps.some(touches) ? "cut" : x < 100 && y < 40 ? "missing" : "out of frame";
  const cut: string[] = [], walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    if (!n.data.trim()) continue;
    const range = document.createRange();
    range.selectNodeContents(n);
    for (const r of range.getClientRects()) {
      if (!r.width || inside(r) || !touches(r)) continue;
      const at = document.elementFromPoint((Math.max(r.left, x) + Math.min(r.right, x + w)) / 2, (Math.max(r.top, y) + Math.min(r.bottom, y + h)) / 2);
      if (at?.contains(n)) { cut.push(n.data.trim().slice(0, 40)); break; }
    }
  }
  return { lights, cut };
}

/** Runs in the page: the visible parts a picture can be about. */
function list() {
  const names: Record<string, string> = { ".lights": "traffic lights", ".strip": "spaces strip", ".tree": "side panel", ".tabs": "tabs", ".canvas": "canvas", ".pane": "pane", ".dock .tb": "toolbar", ".switch": "pane switcher", ".chips": "pane numbers", ".ed": "open file or diff", ".ln": "code line", ".card": "card", ".chat > *": "chat item", ".composer": "composer", ".orch": "orchestrator", ".menu": "menu", ".toast": "toast" };
  return Object.entries(names).flatMap(([selector, label]) => [...document.querySelectorAll<HTMLElement>(selector)].flatMap((el) => {
    const r = el.getBoundingClientRect();
    if (!r.width || !el.checkVisibility({ visibilityProperty: true })) return [];
    const text = (el.getAttribute("aria-label") ?? el.innerText).replace(/\s+/g, " ").trim().slice(0, 50);
    return `${label.padEnd(18)} [${[r.x, r.y, r.width, r.height].map(Math.round).join(", ")}]  ${text}`;
  }));
}
