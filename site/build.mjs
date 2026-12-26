// Draws every picture of the app on index.html, from the parts in parts.mjs, and writes them between the
// page's `<!-- draw:name -->` marks. The drawings ship inside the page, so they show before any script
// runs. Pages serves this folder as it is and never runs this file, so index.html is committed complete.
// After changing a part or a scene, or the code they quote, run `node site/build.mjs` and commit the result.
import { readFileSync, writeFileSync } from "node:fs";
import * as P from "./parts.mjs";

const here = (path) => new URL(path, import.meta.url);
const f = (n) => +n.toFixed(3);
// A drawing `w` x `h` app pixels large; claude.css sizes `.d` by --u, the length of one of them. `cls` is
// "ui" when the drawing stands alone and must carry the app's colours itself.
const svg = (w, h, inner, cls = "") => `<svg class="d${cls && ` ${cls}`}" viewBox="0 0 ${w} ${h}" style="--w:${w};--h:${h}" aria-hidden="true">${inner}</svg>`;

// --- the session -------------------------------------------------------------------------------------
// An afternoon on canopy's own repo. Its code is read from the source, so it is always real.
const source = (path) => readFileSync(here(`../${path}`), "utf8").trimEnd().split("\n");
const camera = source("src/canophy/camera.rs");
const listing = (lines, first) => lines.map((l, i) => P.lineNo(i + first, 40, 24 + i * 21) + P.code(l, 60, 24 + i * 21)).join("");
const page = P.web(`<use href="#docs-web" width="1024" height="900"/>`);
const device = (w, h) => { const ph = h - 28, pw = ph * 432 / 904; return `<use href="#iphone" x="${f((w - pw) / 2)}" y="8" width="${f(pw)}" height="${ph}"/>`; };
const terminal = (rows) => (w) => P.term(rows, { w });
const FIX = ["❯ the canvas jumps when the file tree opens, fix it", "",
  "{@rec.green} {b|Read}(src/canophy/camera.rs)", `  {@elbow.dim} {dim|Read ${camera.length} lines}`,
  "{@rec.green} {b|Update}(src/canophy/camera.rs)", "  {@elbow.dim} {dim|Added 4 lines, removed 4 lines}", "",
  "{@star.clawd} Working… {dim|(12s · esc to interrupt)}"];
const PANES = {
  claude: { w: 480, h: 316, n: 1, ic: "i-claude", title: "Claude Code", sub: "~/canopy", st: "work", body: terminal([...FIX, ...P.PROMPT]) },
  codex: { w: 480, h: 300, n: 2, ic: "i-codex", title: "Codex", sub: "~/canopy", st: "need", body: terminal([
    "› cover the new fit with grid tests", "", "• Explored", "  {dim|└ Read src/canophy/tests.rs}", "",
    "• Added a test with both sides open. The pane", "  stays centered at every width.", "",
    "› {dim|Ask Codex to do anything}", "", "  {dim|gpt-6.1-codex medium · ~/canopy}"]) },
  docs: { w: 480, h: 336, n: 3, ic: "i-claude", title: "Claude Code", sub: "~/canopy", st: "work", body: terminal([
    "❯ make the wiring page read well on a phone", "",
    "{@rec.green} {b|Read} 2 comments on localhost:3000", "  {@elbow.dim} {dim|Keep each command on one line}",
    "{@rec.green} {b|Update}(docs/site/app/site.css)", "  {@elbow.dim} {dim|Added 3 lines, removed 1 line}", "",
    "{@star.clawd} Working… {dim|(12s · esc to interrupt)}", ...P.PROMPT]) },
  browser: { w: 680, h: 460, n: 4, ic: "i-globe", title: "wiring", sub: "localhost:3000/canopy/docs/wiring", nav: true, body: page },
  sim: { w: 300, h: 600, n: 5, ic: "i-phone", title: "iPhone 17 Pro", sub: "iOS simulator", body: device },
  tests: { w: 480, h: 220, n: 6, ic: "i-term", title: "zsh", sub: "~/canopy", body: terminal([
    "{dim|~/canopy} {green|❯} just test canophy", "", "test canophy::tests::camera_round_trip ... {green|ok}", "test canophy::tests::zoom_step_snaps ... {green|ok}", "",
    "test result: {green|ok}.", "{dim|~/canopy} {green|❯} {@caret}"]) },
  note: { w: 340, h: 236, n: 7, ic: "i-note", title: "Note", st: "none", body: P.note(["Before the release", "", "1. The canvas holds still when the", "    file tree opens.", "2. The grid tests pass.", "3. The docs read well on a phone."]) },
};
const put = (id, x, y, more) => P.pane({ ...PANES[id], x, y, ...more });
const box = (id, x, y) => ({ x, y, w: PANES[id].w, h: PANES[id].h });

// --- the orchestrator's canvas -------------------------------------------------------------------------
// Five panes in world units. claude.js moves the camera and changes the states that claude.css shows:
// .redrawn (the design was sent back) and .helper (the fifth pane is there).
const LOOK = ["❯ design the opener of the new site", "",
  "{@rec.green} {b|Write}(.canopy/visuals/opener.html)", "  {@elbow.dim} {dim|Placed hero.png, 640 pixels wide}", "",
  "{@star.clawd} Working… {dim|(1m · esc to interrupt)}", ...P.PROMPT];
const REDO = ["❯ no images. one-to-one HTML. quality, no mistakes.", "",
  "{@rec.green} {b|Update}(.canopy/visuals/opener.html)", "  {@elbow.dim} {dim|Removed hero.png, drew it in HTML}", "",
  "{@star.clawd} Working… {dim|(4s · esc to interrupt)}", ...P.PROMPT];
const drawn = (cls, body) => `<g class="${cls}">${body}</g>`;
const visual = (blur) => (w, h) => `<svg width="${w}" height="${h}" viewBox="0 0 960 ${f(h * 960 / w)}"><g${blur ? ` filter="url(#lowres)"` : ""}>${P.opener()}</g></svg>`;
const DEMO = [
  ["fix", 0, 0, 480, 290, P.pane({ ...PANES.claude, h: 290 })],
  ["codex", 540, 180, 480, 266, P.pane({ ...PANES.codex, h: 266, body: terminal(["› cover the new fit with grid tests", "", "• Added a test with both sides open.", "", "  Would you like to run the following command?", "", "  $ just test canophy", "", "› 1. Yes, proceed (y)", "  2. No, and tell Codex what to do (esc)"]) })],
  ["design", 0, 330, 480, 290, drawn("before", P.pane({ ...PANES.claude, h: 290, n: 3, body: terminal(LOOK) })) + drawn("after", P.pane({ ...PANES.claude, h: 290, n: 3, body: terminal(REDO) }))],
  ["visual", 540, 480, 480, 300, drawn("before", P.pane({ w: 480, h: 300, n: 4, ic: "i-pen", title: "opener", sub: "with hero.png", st: "none", body: visual(true) })) + drawn("after", P.pane({ w: 480, h: 300, n: 4, ic: "i-pen", title: "opener", sub: "all HTML", st: "none", body: visual(false) }))],
  ["shortcuts", 0, 660, 480, 200, P.pane({ ...PANES.claude, h: 200, n: 5, sub: "shortcuts", st: "idle", body: terminal(["{@rec.green} {b|Update}(~/.config/canopy/config.toml)", '  {@elbow.dim} {dim|"cmd-l" sets theme.appearance to light}', "", "{@rec.green} Done. Press it and the lights come on."]) })],
];

const CHAT = [
  { me: ["Fix the canvas jump, get Codex on the", "tests, and wire them up."], w: 250 },
  { step: "Started Codex, wired 1 to 2" },
  { say: ["Claude Code is on the fix. Codex is writing", "the grid tests."] },
  { report: "Codex wants your approval" },
];

const DRAW = {
  // The whole islands window, 1440 x 900, in the light theme.
  hero() {
    const z = .585, at = [["docs", 0, 0], ["browser", 540, 0], ["claude", 0, 376], ["codex", 0, 732], ["sim", 540, 500], ["note", 880, 500], ["tests", 880, 776]];
    const [d, b, c, x, s] = at.map(([id, x, y]) => box(id, x, y));
    const joint = `<path class="wire" d="M240 ${c.y + c.h}V${x.y}"/><circle class="wire-end" cx="240" cy="${c.y + c.h}" r="3"/><circle class="wire-end" cx="240" cy="${x.y}" r="3"/>`;
    const small = { tests: { w: 340, h: 256, body: terminal(["{dim|~/canopy} {green|❯} just test canophy", "", "camera_round_trip ... {green|ok}", "zoom_step_snaps ... {green|ok}", "", "test result: {green|ok}.", "{dim|~/canopy} {green|❯} {@caret}"]) } };
    return svg(1440, 900, `<rect class="ground" width="1440" height="900"/><rect class="dots" width="1440" height="900" style="fill:url(#dots-light)"/>
      <g transform="translate(352 142) scale(${z})">${P.wire(d, b)}${P.wire(d, s)}${joint}${at.map(([id, x, y]) => put(id, x, y, small[id])).join("")}</g>
      ${P.files(900)}${P.tabs(352, 712)}${P.orchestrator({ x: 1074, y: 10, h: 880, msgs: CHAT, count: 7 })}${P.strip(352, 848, ["work", "need", "work", "", "", "", ""])}${P.dock(774, 848)}`, "ui light");
  },

  // The orchestrator's app, apart from its chat, which is HTML in the page.
  world: () => `${svg(1020, 860, `${P.wire({ x: 0, y: 0, w: 480, h: 290 }, { x: 540, y: 180, w: 480, h: 266 })}${P.wire({ x: 0, y: 330, w: 480, h: 290 }, { x: 540, y: 480, w: 480, h: 300 })}`, "wires")}${DEMO.map(([id, x, y, w, h, body]) => `<div class="pane" data-pane="${id}" style="--x:${x};--y:${y}">${svg(w, h, body)}</div>`).join("")}`,
  corner: () => svg(136, 60, P.closedLeft()),
  tabsleft: () => svg(130, 40, `<g transform="translate(-6 -10)">${P.icon("i-plus", 108, 22)}<rect class="sel" x="12" y="16" width="84" height="28" rx="8"/>${P.icon("i-canvas", 21, 22, { c: "t1" })}${P.ui(44, 34.6, "Canvas")}</g>`),
  tabsright: () => svg(38, 40, P.icon("i-down", 11, 12)),
  strip4: () => svg(122, 42, P.strip(0, 0, ["work", "need", "work", ""]), "four") + svg(150, 42, P.strip(0, 0, ["work", "need", "work", "", ""]), "five"),
  dock: () => svg(400, 42, P.dock(200, 0)),
  composer: () => svg(336, 118, `${P.icon("i-plus", 14, 61)}${P.icon("i-eye", 42, 62, { s: 14, c: "t3" })}<g class="four">${P.ui(62, 73.6, "4 on canvas", { c: "t3" })}</g><g class="five">${P.ui(62, 73.6, "5 on canvas", { c: "t3" })}</g>${P.icon("i-mic", 272, 61)}<rect class="solid" x="299" y="55" width="28" height="28" rx="9"/>${P.icon("i-up", 305, 61, { c: "on" })}
    ${P.ui(6, 112.6, "Opus 5.6", { c: "t2" })}${P.ui(65, 112.6, "High", { c: "t3" })}${P.icon("i-updown", 97, 101, { s: 14 })}${P.ui(330, 112.6, "31% context", { c: "t3", anchor: "end" })}`),
  chathead: () => svg(356, 45, `<path class="line-s" d="M1 44.5H355"/>${P.ui(16, 26.6, "canopy", { w: 500 })}${P.ui(70, 26.6, "follows space", { c: "t3" })}${P.icon("i-down", 155, 15.5, { s: 13, c: "t3" })}${P.icon("i-newchat", 266, 14)}${P.icon("i-dots", 296, 14)}${P.icon("i-x", 326, 14)}`),

  // The parts on the long canvas.
  c_claude: () => svg(520, 336, put("claude", 0, 0, { w: 520, h: 336, sub: "~/canopy, writer" })),
  c_codex: () => svg(480, 270, P.pane({ ...PANES.codex, sub: "~/canopy, reviewer", h: 270, st: "work", body: terminal(["› Please review my diff", "", "• Explored", "  {dim|└ Read src/canophy/camera.rs}", "", "• The fit now uses the open part. One", "  finding, then it is ready."]) })),
  c_term: () => svg(480, 220, put("tests", 0, 0, { n: 3 })),
  c_diff() {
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
  c_browser: () => svg(800, 540, put("browser", 0, 0, { w: 800, h: 540 })),
  c_sim: () => svg(320, 600, put("sim", 0, 0, { w: 320 })),
  c_pdf: () => svg(430, 470, P.pane({ w: 430, h: 470, n: 6, ic: "f-txt", title: "canophy.pdf", sub: "1 of 4", st: "none", body: P.pdf })),
  c_visual: () => svg(620, 400, P.pane({ w: 620, h: 400, n: 7, ic: "i-pen", title: "camera fit", sub: "by Claude Code", st: "none", body: P.fitDrawing })),
  c_mod: () => { const src = source("defaults/mods/note/main.js"); return svg(620, 470, P.pane({ w: 620, h: 470, n: 8, ic: "i-term", title: "main.js", sub: "mods/note", st: "none", body: () => listing(src.slice(6, 27), 7) })); },
  c_note: () => svg(340, 236, put("note", 0, 0, { n: 9 })),
  c_wire1: () => svg(170, 140, P.wire({ x: -520, y: -138, w: 520, h: 336 }, { x: 170, y: -166, w: 480, h: 270 })),
  c_wire2: () => svg(90, 200, P.wire({ x: -620, y: -135, w: 620, h: 470 }, { x: 90, y: -8, w: 340, h: 236 })),

  // The simulator, frozen and marked, and the bar that sends the marks.
  phone: () => svg(432, 904, `<use href="#iphone" width="432" height="904"/><g class="step" style="--i:1"><rect x="27" y="335" width="378" height="228" fill="none" stroke="#ff453a" stroke-width="3"/></g>
    <g class="step" style="--i:3"><text class="g" x="240" y="373" style="fill:#ff6961;font-size:15px" font-weight="500">One line each</text></g>`, "ui"),
  phonebar: () => annotateBar(["i-pen", "i-square", "i-text"], "i-codex", "Codex", "Send"),

  // A macro of the numbered strip.
  strip: () => svg(178, 42, P.strip(0, 0, ["work", "need", "work", "", "", ""]), "ui light"),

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
      ${svg(560, 300, `<rect class="dots" width="900" height="300"/>${P.wire(A, B)}${left}${right}`, "ui blue")}<i class="msg"></i>`;
  },

  shared: () => `<symbol id="docs-web" viewBox="0 0 1024 900"><g class="ui">${P.docsWeb()}</g></symbol><symbol id="iphone" viewBox="0 0 432 904">${P.iphone(P.docsPhone())}</symbol>`,
};

// The bar under a frozen page or phone: the marks, the agent they go to, and Send.
function annotateBar(tools, ic, name, send) {
  const nw = name.length * 7, w = tools.length * 28 + nw + send.length * 6.5 + 124;
  let x = 8, s = P.island(0, 0, w, 40);
  tools.forEach((id, i) => { s += (i ? "" : `<rect class="sel" x="8" y="6" width="28" height="28" rx="7"/>`) + P.icon(id, x + 6, 12, { c: i ? "t2" : "t1" }); x += 28; });
  s += `<rect class="line" x="${x + 6}" y="11" width="1" height="18"/>${P.icon(ic, x + 17, 12, { c: "t1" })}${P.ui(x + 39, 24.6, name)}${P.icon("i-down", x + 43 + nw, 13, { s: 13, c: "t3" })}`;
  return svg(f(w), 40, s + P.ui(w - 40, 24.6, send, { w: 500, anchor: "end" }) + P.icon("i-x", w - 30, 12), "ui");
}

let html = readFileSync(here("index.html"), "utf8");
for (const [name, draw] of Object.entries(DRAW)) {
  const mark = new RegExp(`(<!-- draw:${name} -->)[\\s\\S]*?(<!-- /draw -->)`);
  if (!mark.test(html)) throw new Error(`index.html has no draw:${name} mark`);
  const out = draw().replace(/>\s+</g, (m) => (m.includes("\n") ? "><" : m));
  html = html.replace(mark, (_, a, b) => a + out + b);
}
writeFileSync(here("index.html"), html);
