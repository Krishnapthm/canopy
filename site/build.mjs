// Draws every picture of the app on index.html, from the parts in parts.mjs, and writes them between the
// page's `<!-- draw:name -->` marks. The drawings ship inside the page, so they show before any script
// runs. Pages serves this folder as it is and never runs this file, so index.html is committed complete.
// After changing a part or a scene, or the code they quote, run `node site/build.mjs` and commit the result.
import { readFileSync, writeFileSync } from "node:fs";
import * as P from "./parts.mjs";

const here = (path) => new URL(path, import.meta.url);
const f = (n) => +n.toFixed(3);
const svg = (w, h, inner, { cls = "", x = 0, y = 0 } = {}) => `<svg class="ui${cls && ` ${cls}`}" viewBox="${x} ${y} ${w} ${h}" style="--w:${w};--h:${h}" aria-hidden="true">${inner}</svg>`;

// --- the session -------------------------------------------------------------------------------------
// An afternoon on canopy's own repo. Its code is read from the source, so it is always real.
const source = (path) => readFileSync(here(`../${path}`), "utf8").trimEnd().split("\n");
const camera = source("src/canophy/camera.rs");
const listing = (lines, first) => lines.map((l, i) => P.lineNo(i + first, 40, 24 + i * 21) + P.code(l, 60, 24 + i * 21)).join("");
const struct = camera.findIndex((l) => l.startsWith("/// `x`, `y`"));
const page = P.web(`<use href="#docs-web" width="1024" height="900"/>`);
const device = (w, h) => { const ph = h - 32, pw = ph * 432 / 904; return `<use href="#iphone" x="${f((w - pw) / 2)}" y="10" width="${f(pw)}" height="${ph}"/>`; };
const terminal = (rows) => (w) => P.term(rows, { w });
const PANES = {
  claude: { w: 480, h: 316, n: 1, ic: "i-claude", title: "Claude Code", sub: "~/canopy", st: "work", body: terminal([
    "❯ the canvas jumps when the file tree opens, fix it", "",
    "{@rec.green} {b|Read}(src/canophy/camera.rs)",
    `  {@elbow.dim} {dim|Read ${camera.length} lines}`,
    "{@rec.green} {b|Update}(src/canophy/camera.rs)",
    "  {@elbow.dim} {dim|Added 4 lines, removed 4 lines}", "",
    "{@star.clawd} Working… {dim|(12s · esc to interrupt)}", ...P.PROMPT]) },
  codex: { w: 480, h: 300, n: 2, ic: "i-codex", title: "Codex", sub: "~/canopy", st: "need", body: terminal([
    "› cover the new fit with grid tests", "", "• Explored", "  {dim|└ Read src/canophy/tests.rs}", "",
    "• Added a test with both sides open. The pane", "  stays centered at every width.", "",
    "› {dim|Ask Codex to do anything}", "", "  {dim|gpt-6.1-codex medium · ~/canopy}"]) },
  docs: { w: 480, h: 356, n: 3, ic: "i-claude", title: "Claude Code", sub: "~/canopy", st: "work", body: terminal([
    "❯ make the wiring page read well on a phone", "",
    "{@rec.green} {b|Read} 2 comments on localhost:3000",
    "  {@elbow.dim} {dim|Keep each command on one line}",
    "{@rec.green} {b|Update}(docs/site/app/site.css)",
    "  {@elbow.dim} {dim|Added 3 lines, removed 1 line}",
    "{@rec.green} {b|Bash}(canopy pane shot p4)",
    "  {@elbow.dim} {dim|Checking both widths}", "",
    "{@star.clawd} Working… {dim|(12s · esc to interrupt)}", ...P.PROMPT]) },
  browser: { w: 680, h: 460, n: 4, ic: "i-globe", title: "wiring", sub: "localhost:3000/canopy/docs/wiring", nav: true, body: page },
  sim: { w: 300, h: 600, n: 5, ic: "i-phone", title: "iPhone 17 Pro", sub: "iOS simulator", body: device },
  tests: { w: 480, h: 220, n: 6, ic: "i-term", title: "zsh", sub: "~/canopy", body: terminal([
    "{dim|~/canopy} {green|❯} just test canophy", "", "test canophy::tests::camera_round_trip ... {green|ok}", "test canophy::tests::zoom_step_snaps ... {green|ok}", "",
    "test result: {green|ok}.", "{dim|~/canopy} {green|❯} {@caret}"]) },
  dev: { w: 480, h: 200, n: 7, ic: "i-term", title: "zsh", sub: "~/canopy/docs/site", body: terminal([
    "{dim|~/canopy/docs/site} {green|❯} bun dev", "", "{@tri} {b|Next.js}", "- Local:  {cyan|http://localhost:3000}", " {green|✓} Ready", "{@caret}"]) },
  file: { w: 560, h: 420, n: 8, ic: "f-rs", title: "camera.rs", sub: "src/canophy", st: "none", body: () => listing(camera.slice(struct, struct + 18), struct + 1) },
  note: { w: 400, h: 240, n: 9, ic: "i-note", title: "Note", st: "none", body: P.note(["Before the release", "", "1. The canvas holds still when the file tree opens.", "2. The grid tests pass.", "3. The docs read well on a phone.", "", "Ask Codex: does the fit hold in tile view?"]) },
};
const put = (id, x, y, more) => P.pane({ ...PANES[id], x, y, ...more });
const box = (id, x, y) => ({ x, y, w: PANES[id].w, h: PANES[id].h });

const CHAT = [
  { me: ["Fix the canvas jump, get Codex on the", "tests, and wire them up."], w: 250 },
  { step: "Started Codex, wired 1 to 2" },
  { say: ["Claude Code is on the fix. Codex is writing", "the grid tests."] },
  { report: "Codex finished: the grid tests pass" },
];

const DRAW = {
  // The islands window with both sides closed, cropped to its top left corner.
  hero() {
    const a = box("docs", 28, 78), b = box("browser", 604, 118);
    return svg(1440, 900, `<rect class="dots" width="1440" height="900"/>${P.wire(a, b)}${put("docs", a.x, a.y, { n: 1 })}${put("browser", b.x, b.y, { n: 2 })}${put("codex", 28, 510)}${put("dev", 604, 614)}${P.closedLeft()}${P.tabs(146, 1244)}`);
  },

  // Eight panes on one plane. The nearest and the farthest are out of focus.
  field() {
    const at = [["note", 120, 60, "far"], ["claude", 600, 0, "far"], ["codex", 1140, 20, "far"], ["docs", 60, 500], ["browser", 620, 400], ["sim", 1380, 380], ["tests", 40, 980, "near"], ["file", 620, 930]];
    const wires = [[at[3], at[4]], [at[3], at[5]], [at[1], at[2]]].map(([a, b]) => P.wire(box(a[0], a[1], a[2]), box(b[0], b[1], b[2]))).join("");
    return `${svg(1720, 1320, wires, { cls: "wires" })}${at.map(([id, x, y, focus = ""]) => `<div class="on-plane ${focus}" style="--x:${x};--y:${y}">${svg(PANES[id].w, PANES[id].h, put(id, 0, 0))}</div>`).join("")}`;
  },

  // The wire between two agents, and the message that has just arrived.
  wire() {
    const A = { x: -368, y: -80, w: 480, h: 300 }, B = { x: 240, y: 34, w: 460, h: 230 };
    const left = P.pane({ ...PANES.claude, ...A, body: (w) => P.term(["", "", "{@rec.green} {b|Update}(src/canophy/camera.rs)", "  {@elbow.dim} {dim|Added 4 lines, removed 4 lines}", "", '{@rec.green} {b|Bash}(canopy send t2 "Please review my diff")', "  {@elbow.dim} {dim|sent}"], { x: 82, w }) });
    const right = P.pane({ ...PANES.codex, ...B, st: "work", body: (w) => `<g class="step" style="--i:4">${P.term(["› Please review my diff"], { w })}</g>${P.term(["", "", "• Explored", "  {dim|└ Read src/canophy/camera.rs}", "", "• The fit now uses the open part."], { w })}` });
    // The message as a short bright length of the wire, moved along the same curve.
    const { p1, p2, c1, c2 } = P.wirePath(A, B), steps = 24;
    const frames = Array.from({ length: steps + 1 }, (_, i) => {
      const t = i / steps, u = 1 - t, k = [u ** 3, 3 * u * u * t, 3 * u * t * t, t ** 3], d = [u * u, 2 * u * t, t * t];
      const [x, y] = [0, 1].map((j) => k[0] * p1[j] + k[1] * c1[j] + k[2] * c2[j] + k[3] * p2[j]);
      const [dx, dy] = [0, 1].map((j) => d[0] * (c1[j] - p1[j]) + d[1] * (c2[j] - c1[j]) + d[2] * (p2[j] - c2[j]));
      return `${f(t * 34)}%{transform:translate(calc(${f(x)}*var(--u)),calc(${f(y)}*var(--u))) rotate(${f(Math.atan2(dy, dx) * 180 / Math.PI)}deg)}`;
    });
    return `<style>@keyframes ride{0%{opacity:0}3%,31%{opacity:1}34%,100%{opacity:0}}@keyframes along{${frames.join("")}}</style>
      ${svg(560, 300, `<rect class="dots" width="560" height="300"/>${P.wire(A, B)}${left}${right}`, { cls: "blue" })}<i class="msg"></i>`;
  },

  // The orchestrator panel, in the light theme.
  chat: () => svg(356, 620, P.orchestrator({ h: 620, msgs: [...CHAT.slice(0, 3), { me: ["Close the old servers."], w: 158 }, { ask: ["close terminal t3 (bun dev)", "close terminal t5 (bun dev)"] }] }), { cls: "light" }),

  strip: () => svg(150, 42, P.strip(0, 0, ["work", "need", "work", "", ""])),

  // The simulator, frozen and marked, and the bar that sends the marks.
  phone: () => svg(432, 904, `<use href="#iphone" width="432" height="904"/><g class="step" style="--i:1"><rect x="27" y="335" width="378" height="228" fill="none" stroke="#ff453a" stroke-width="3"/></g>
    <g class="step" style="--i:2"><text class="g" x="240" y="373" style="fill:#ff6961;font-size:15px" font-weight="500">One line each</text></g>`),
  phonebar: () => annotateBar(["i-pen", "i-square", "i-text"], "i-codex", "Codex", "Send"),
  page: () => svg(1024, 760, `${P.pane({ ...PANES.browser, w: 1024, h: 760 })}<rect x="882.500" y="178.500" width="112" height="37" rx="9" fill="#2f7cf6" fill-opacity=".14" stroke="#2f7cf6" stroke-width="2"/>
    <g class="step" style="--i:1" filter="url(#pop-shadow)"><rect class="raised" x="774" y="224" width="222" height="46" rx="10"/><rect class="edge2" x="774.500" y="224.500" width="221" height="45" rx="9.500"/>${P.ui(787, 251.6, "Say copied after a click")}${P.icon("i-trash", 944, 240, { s: 14 })}${P.icon("i-comment", 970, 240, { s: 14 })}</g>`),
  pagebar: () => annotateBar(["i-cursor", "i-pen", "i-square", "i-text"], "i-claude", "Claude Code", "Send all  1"),

  // A change to Camera::fit: fit to the part of the canvas no island covers.
  diff() {
    const at = camera.findIndex((l) => l.includes("pub fn fit(")), src = (n) => camera[at + n], row = (n, shift = 0) => ["", at + n + 1, at + n + 1 + shift, src(n)];
    return svg(760, 420, P.diff(760, 420, [
      row(-2), row(-1),
      ["del", at + 1, "", src(0)], ["add", "", at + 1, src(0).replace("viewport: Point", "open: Rect")],
      row(1),
      ["del", at + 3, "", src(2)], ["del", at + 4, "", src(3)], ["del", at + 5, "", src(4)],
      ["add", "", at + 3, src(2).replace("viewport", "[open[2], open[3]]")],
      ["add", "", at + 4, src(3).replace("viewport[0] / self.zoom / 2.", "(open[0] + open[2] / 2.) / self.zoom")],
      ["add", "", at + 5, src(4).replace("viewport[1] / self.zoom / 2.", "(open[1] + open[3] / 2.) / self.zoom")],
      row(5),
    ], { after: 3, text: "Take this from the layout, so tile view gets it too.", where: `Line ${at + 1}` }));
  },

  // The note pane's own source, read from the shipped mod, and the pane it draws.
  mod() {
    const src = source("defaults/mods/note/main.js");
    return svg(860, src.length * 21 + 40, listing(src, 1), { cls: "light" });
  },
  modpane: () => svg(400, 260, put("note", 0, 0, { n: 1 }), { cls: "light" }),

  // The whole window. Panes are placed by canvas.js's --x and --y, in canvas units; the wide and the
  // narrow window share them, each with its own frame and layout.
  window() {
    const panes = [["docs", 0, 0, 0, 0], ["browser", 560, 0, 540, 0, 480, 316], ["claude", 0, 460, 0, 440], ["codex", 0, 830, 0, 810], ["sim", 560, 520, 540, 380]];
    return `<div class="app ui" data-app tabindex="0" role="region" aria-label="Interactive canvas. Drag a pane by its header, or use the arrow keys to pan." aria-describedby="canvas-help">
      <div class="world" data-world><svg class="edges" data-edges viewBox="0 0 1 1" aria-hidden="true">${P.wire(box("docs", 0, 0), box("browser", 560, 0))}</svg>${panes.map(([id, x, y, nx, ny, nw, nh]) => {
        const { w, h } = PANES[id], draw = (w, h) => svg(w, h, put(id, 0, 0, { w, h }));
        return `<div class="pane" data-pane="${id}" style="--x:${x};--y:${y};--nx:${nx};--ny:${ny}">${nw ? draw(w, h).replace('class="ui', 'class="wide ui') + draw(nw, nh).replace('class="ui', 'class="narrow ui') : draw(w, h)}<div class="pane-head"></div></div>`;
      }).join("")}</div>
      ${svg(1440, 900, P.files(900) + P.tabs(352, 712) + P.orchestrator({ x: 1074, y: 10, h: 880, msgs: CHAT }) + P.strip(352, 848, ["work", "need", "work", "", ""]) + P.dock(748, 848), { cls: "chrome wide" })}
      ${svg(420, 640, P.closedLeft() + P.tabs(146, 264) + P.dock(210, 588), { cls: "chrome narrow" })}
    </div>`;
  },
};

// The bar under a frozen page or phone: the marks, the agent they go to, and Send.
function annotateBar(tools, ic, name, send) {
  const nw = name.length * 7, w = tools.length * 28 + nw + send.length * 6.5 + 124;
  let x = 8, s = P.island(0, 0, w, 40);
  tools.forEach((id, i) => { s += (i ? "" : `<rect class="sel" x="8" y="6" width="28" height="28" rx="7"/>`) + P.icon(id, x + 6, 12, { c: i ? "t2" : "t1" }); x += 28; });
  s += `<rect class="line" x="${x + 6}" y="11" width="1" height="18"/>${P.icon(ic, x + 17, 12, { c: "t1" })}${P.ui(x + 39, 24.6, name)}${P.icon("i-down", x + 43 + nw, 13, { s: 13, c: "t3" })}`;
  return svg(f(w), 40, s + P.ui(w - 40, 24.6, send, { w: 500, anchor: "end" }) + P.icon("i-x", w - 30, 12));
}

let html = readFileSync(here("index.html"), "utf8");
DRAW.shared = () => `<symbol id="docs-web" viewBox="0 0 1024 900">${P.docsWeb()}</symbol><symbol id="iphone" viewBox="0 0 432 904">${P.iphone(P.docsPhone())}</symbol>`;
for (const [name, draw] of Object.entries(DRAW)) {
  const mark = new RegExp(`(<!-- draw:${name} -->)[\\s\\S]*?(<!-- /draw -->)`);
  if (!mark.test(html)) throw new Error(`index.html has no draw:${name} mark`);
  const out = draw().replace(/>\s+</g, (m) => (m.includes("\n") ? "><" : m));
  html = html.replace(mark, (_, a, b) => a + out + b);
}
writeFileSync(here("index.html"), html);
