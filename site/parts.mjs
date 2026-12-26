// The parts of canopy's window as SVG strings, one unit per app pixel, taken from the app redesign
// (sizes, radii, colours, icons). build.mjs composes them into the plates on index.html. Colours are
// CSS variables from claude.css (.ui, .ui.light), so every part works in both themes at any scale.
// Text is live text in the page's fonts: Geist, JetBrains Mono and, in the docs page, Inter.

export const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
let count = 0;
const uid = (prefix) => `${prefix}${++count}`;

// --- type and icons ---------------------------------------------------------------------------------
// `c` is a colour class: t1 (primary), t2, t3, on (over a solid button).
export const ui = (x, y, s, { c = "t1", w = 400, size = 13, anchor = "start", cls = "" } = {}) =>
  `<text class="g ${c}${cls && ` ${cls}`}" x="${x}" y="${y}"${size === 13 ? "" : ` style="font-size:${size}px"`}${w === 400 ? "" : ` font-weight="${w}"`}${anchor === "start" ? "" : ` text-anchor="${anchor}"`}>${esc(s)}</text>`;
export const icon = (id, x, y, { s = 16, c = "t2" } = {}) => `<use class="i ${c}" href="#${id}" x="${x}" y="${y}" width="${s}" height="${s}"/>`;
const rect = (x, y, w, h, r, cls) => `<rect class="${cls}" x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}"/>`;
const outline = (x, y, w, h, r, cls = "edge2") => rect(x + .5, y + .5, w - 1, h - 1, r - .5, cls);
// The light a top edge catches.
const lit = (x, y, w, r) => `<path class="lit" d="M${x + 1.5} ${y + r}a${r - 1.5} ${r - 1.5} 0 0 1 ${r - 1.5} ${1.5 - r}H${x + w - r}a${r - 1.5} ${r - 1.5} 0 0 1 ${r - 1.5} ${r - 1.5}"/>`;

// A floating island: its fill, its hairline and its lit edge.
export const island = (x, y, w, h, r = 13) => rect(x, y, w, h, r, "side") + outline(x, y, w, h, r, "edge") + lit(x, y, w, r);
export const lights = (x, y) => ["#ff5f57", "#febc2e", "#28c840"].map((f, i) => `<circle cx="${x + i * 20}" cy="${y}" r="6" fill="${f}"/>`).join("");
// Buttons: solid (the main action), line (outlined) or ghost.
export const button = (x, y, w, s, kind = "line") => (kind === "ghost" ? "" : kind === "line" ? outline(x, y, w, 28, 8) : rect(x, y, w, 28, 8, "solid")) +
  ui(x + w / 2, y + 18.6, s, { c: { solid: "on", ghost: "t2", line: "t1" }[kind], w: kind === "solid" ? 500 : 400, anchor: "middle" });

// --- terminal rows ----------------------------------------------------------------------------------
// A row is a string: "{dim|text}" colours a run, "{@rec.green}" draws a glyph in one cell. JetBrains
// Mono at 14/20, so one cell is 8.4 x 20.
const CH = 8.4, ROW = 20;
const GLYPH = {
  rec: (x, y) => `<circle cx="${x + 4.2}" cy="${y + 10}" r="3" fill="currentColor"/>`,
  elbow: (x, y) => `<path d="M${x + 2.6} ${y + 4}v8h5" fill="none" stroke="currentColor"/>`,
  caret: (x, y) => `<rect x="${x + .5}" y="${y + 1}" width="7.4" height="17" fill="none" stroke="currentColor"/>`,
  star: (x, y) => `<path d="M${x + 4.2} ${y + 5.5}v9M${x + .3} ${y + 7.7}l7.8 4.500M${x + .3} ${y + 12.2}l7.8-4.500" stroke="currentColor" stroke-width="1.500"/>`,
  tri: (x, y) => `<path d="M${x + 4.2} ${y + 5}l4.500 8.500h-9z" fill="currentColor"/>`,
  rule: (x, y, w) => `<path d="M${x} ${y + 10}h${w}" stroke="currentColor"/>`,
};
const classes = (list) => list.split(" ").map((c) => `c-${c}`).join(" ");
function row(src, x, y, w) {
  let text = "", glyphs = "", col = 0, last = 0;
  const plain = (s) => { text += esc(s); col += [...s].length; };
  for (const m of src.matchAll(/\{@(\w+)(?:\.(\w+))?\}|\{([\w ]+)\|([^}]*)\}/g)) {
    plain(src.slice(last, m.index));
    last = m.index + m[0].length;
    if (m[1]) {
      glyphs += `<g class="${m[2] ? classes(m[2]) : ""}">${GLYPH[m[1]](x + col * CH, y, w)}</g>`;
      plain(" ");
    } else {
      text += `<tspan class="${classes(m[3])}">${esc(m[4])}</tspan>`;
      col += [...m[4]].length;
    }
  }
  plain(src.slice(last));
  return `${text.trim() ? `<text x="${x}" y="${y + 14.8}" xml:space="preserve">${text}</text>` : ""}${glyphs}`;
}
export const term = (rows, { x = 16, y = 4, w = 460 } = {}) => `<g class="m">${rows.map((r, i) => row(r, x, y + i * ROW, w - 32)).join("")}</g>`;
// Claude Code's prompt, between its two rules.
export const PROMPT = ["", "{@rule.dim}", "❯", "{@rule.dim}"];

// --- pane -------------------------------------------------------------------------------------------
// The islands pane: 16px corners and a 40px header with its number, icon, name, path and state. `st` is
// work (the ring), need (amber), idle or none. A browser's header also holds back, forward and reload.
export function pane({ x = 0, y = 0, w, h, n, ic, title, sub = "", st = "idle", nav = false, body }) {
  const clip = uid("p"), dot = (cls) => `<circle cx="${w - 17}" cy="20" r="4" class="${cls}"/>`;
  const state = { work: `<g class="spin"><circle cx="${w - 18}" cy="20" r="4.75" class="ring"/><path class="arc" d="M${w - 18} 15.25a4.75 4.75 0 0 1 4.75 4.75"/></g>`, need: dot("amber"), idle: dot("idle"), none: "" }[st];
  return `<g${x || y ? ` transform="translate(${x} ${y})"` : ""}><clipPath id="${clip}"><rect width="${w}" height="${h}" rx="16"/></clipPath>
    ${rect(0, 0, w, h, 16, "term")}<g clip-path="url(#${clip})"><svg y="40" width="${w}" height="${h - 40}">${body(w, h - 40)}</svg></g>
    ${rect(8, 10, 20, 20, 6, "no")}${ui(18, 24.3, n, { c: "t2", size: 12, anchor: "middle" })}
    ${icon(ic, 36, 12, { c: "t1" })}<text class="g t1" x="60" y="24.6" font-weight="500">${esc(title)}<tspan class="t3" font-weight="400" dx="8">${esc(sub)}</tspan></text>
    ${nav ? icon("i-left", w - 100, 12) + icon("i-right", w - 76, 12) + icon("i-reload", w - 52, 12) : ""}${state}
    ${outline(0, 0, w, h, 16, "edge")}${lit(0, 0, w, 16)}</g>`;
}
// Web pages are laid out 1024 wide and scaled to the pane.
export const web = (page) => (w, h) => `<rect width="${w}" height="${h}" fill="#0f1112"/><svg width="${w}" height="${h}" viewBox="0 0 1024 ${h * 1024 / w}">${page}</svg>`;
export const note = (lines) => () => lines.map((l, i) => ui(16, 17 + i * 21, l, { c: "t2" })).join("");

// A wire leaves the middle of one box's right side and enters the other's left, level at both ends.
export function wirePath(A, B) {
  const p1 = [A.x + A.w, A.y + A.h / 2], p2 = [B.x, B.y + B.h / 2], d = Math.max(16, (p2[0] - p1[0]) / 2);
  return { p1, p2, c1: [p1[0] + d, p1[1]], c2: [p2[0] - d, p2[1]] };
}
export const wire = (A, B) => {
  const { p1, p2, c1, c2 } = wirePath(A, B);
  return `<path class="wire" d="M${p1}C${c1} ${c2} ${p2}"/><circle class="wire-end" cx="${p1[0]}" cy="${p1[1]}" r="3"/><circle class="wire-end" cx="${p2[0]}" cy="${p2[1]}" r="3"/>`;
};

// --- window chrome ----------------------------------------------------------------------------------
export const tabs = (x, w) => `${island(x, 10, w, 40)}${rect(x + 6, 16, 84, 28, 8, "sel")}${icon("i-canvas", x + 15, 22, { c: "t1" })}${ui(x + 38, 34.6, "Canvas")}
  ${icon("i-plus", x + 102, 22)}${icon("i-down", x + w - 27, 22)}`;
// With the left island closed: the traffic lights, and the button that opens it again.
export const closedLeft = () => `${island(10, 10, 76, 40)}${lights(28, 30)}${island(96, 10, 40, 40)}${icon("i-folder", 108, 22)}`;
const TOOLS = ["i-cursor", "i-hand", "", "i-term", "i-bot", "i-globe", "i-phone", "i-note", "", "i-link", "i-grid"];
// The toolbar and its two arrows, centred on `cx`.
export function dock(cx, y) {
  let at = cx - 147, s = island(cx - 154, y, 308, 42);
  TOOLS.forEach((id, i) => {
    if (!id) { s += rect(at + 5, y + 12, 1, 18, 0, "line"); at += 13; return; }
    if (!i) s += rect(at, y + 7, 28, 28, 7, "sel");
    s += icon(id, at + 6, y + 13, { c: i ? "t2" : "t1" });
    at += 30;
  });
  return `${s}${island(cx - 200, y, 38, 42)}${icon("i-left", cx - 189, y + 13)}${island(cx + 162, y, 38, 42)}${icon("i-right", cx + 173, y + 13)}`;
}
// The numbered strip: a line pulses under a pane at work, an amber dot sits by one that needs you.
export const strip = (x, y, states) => `${island(x, y, states.length * 28 + 10, 42)}${states.map((s, i) => {
  const cx = x + 5 + i * 28 + 14;
  return `${i ? "" : rect(cx - 14, y + 7, 28, 28, 9, "sel")}${ui(cx, y + 25.6, i + 1, { c: i && s !== "need" ? "t2" : "t1", anchor: "middle", cls: "tn" })}
    ${s === "work" ? `<rect class="bar" x="${cx - 5}" y="${y + 31}" width="10" height="2" rx="1"/>` : s === "need" ? `<circle class="amber step" style="--i:1" cx="${cx + 10}" cy="${y + 12}" r="3"/>` : ""}`;
}).join("")}`;

const TREE = [["f", ".github"], ["f", "assets"], ["f", "crates"], ["f", "defaults"], ["f", "distribution"], ["f", "docs"], ["f", "scripts"], ["f", "site"], ["o", "src"], ["o", "canophy", 1], ["f-rs", "camera.rs", 2, "M"], ["f-rs", "layout.rs", 2], ["f-rs", "motion.rs", 2], ["f-rs", "rules.rs", 2], ["f-rs", "tests.rs", 2, "M"], ["f-rs", "units.rs", 2], ["f-rs", "main.rs", 1], ["f-rs", "window.rs", 1], ["f-md", "AGENTS.md"], ["f-toml", "Cargo.toml"], ["f-txt", "LICENSE"], ["f-md", "README.md"]];
// The left island: traffic lights, the space's name, the spaces and the files. It ends at `h`.
export function files(h) {
  let s = `${island(10, 10, 332, h - 20, 16)}<path class="line-s" d="M10.5 54.5H341.5M86.5 11V${h - 11}"/>${lights(28, 32)}
    ${ui(104, 36.6, "canopy", { c: "t2", w: 500 })}${icon("i-search", 280, 24)}${icon("i-panel", 312, 24)}`;
  const space = (y, on, mark, name) => `${on ? rect(16, y, 64, 60, 9, "sel") : ""}${rect(34, y + 6, 28, 28, 8, "no")}${mark}${ui(48, y + 50, name, { c: on ? "t1" : "t2", size: 12, anchor: "middle" })}`;
  s += space(68, false, icon("i-home", 40, 80, { c: "t1" }), "Home") + ["canopy", "docs-site", "mod-kit", "playground"].map((name, i) => space(130 + i * 62, !i, ui(48, 154.6 + i * 62, name[0].toUpperCase() + name[1], { c: i ? "t2" : "t1", w: 500, anchor: "middle" }), name)).join("");
  s += icon("i-plus", 40, 391) + ui(48, 429, "New", { c: "t2", size: 12, anchor: "middle" });
  s += rect(96, 70, 236, 30, 9, "seg") + rect(98, 72, 56, 26, 7, "sel") + ui(126, 89.6, "Files", { anchor: "middle" }) + ui(196, 89.6, "Changes", { c: "t2", anchor: "middle" }) + ui(284, 89.6, "Comments", { c: "t2", anchor: "middle" });
  TREE.forEach(([k, name, d = 0, git], i) => {
    const y = 108 + i * 31, px = 101 + d * 14, dir = { f: ["i-right", "i-folder"], o: ["i-down", "i-folderopen"] }[k], c = git ? "t1" : "t2";
    s += `${dir ? icon(dir[0], px, y + 9, { s: 12, c: "t3" }) : ""}${icon(dir ? dir[1] : k, px + 19, y + 7, { c })}${ui(px + 42, y + 19.6, name, { c })}${git ? ui(322, y + 19.6, git, { c: "t3", anchor: "end" }) : ""}`;
  });
  return s + `${icon("i-panel", 40, h - 36)}${icon("i-branch", 104, h - 35, { s: 14 })}${ui(124, h - 23.4, "fix/canvas-jump", { c: "t2" })}<text class="g tn" x="328" y="${h - 23.4}" text-anchor="end"><tspan class="add">+22</tspan> <tspan class="del">-4</tspan></text>`;
}

// The orchestrator, 356 wide. A message is { me: [lines], w }, { step }, { say: [lines] }, { report } or
// { ask: [actions] }.
export function orchestrator({ x = 0, y = 0, h, msgs, count }) {
  let at = 64, s = `<g transform="translate(${x} ${y})">${island(0, 0, 356, h, 16)}<path class="line-s" d="M1 44.5H355"/>
    ${ui(16, 26.6, "canopy", { w: 500 })}${ui(70, 26.6, "follows space", { c: "t3" })}${icon("i-down", 155, 15.5, { s: 13, c: "t3" })}${icon("i-newchat", 266, 14)}${icon("i-dots", 296, 14)}${icon("i-x", 326, 14)}`;
  const line = (ic, text) => `${icon(ic, 16, at + 4)}${ui(40, at + 16.6, text, { c: "t2" })}`;
  msgs.forEach((m, i) => {
    s += `<g class="step" style="--i:${i}">`;
    if (m.me) {
      const bh = m.me.length * 19 + 18;
      s += rect(340 - m.w, at, m.w, bh, 14, "sel") + m.me.map((l, j) => ui(353 - m.w, at + 22.6 + j * 19, l)).join("");
      at += bh + 14;
    } else if (m.step) {
      s += line("i-check", m.step) + ui(330, at + 16.6, "Undo", { c: "t2", anchor: "end" });
      at += 38;
    } else if (m.report) {
      s += line("i-bot", m.report);
      at += 38;
    } else if (m.say) {
      s += m.say.map((l, j) => ui(16, at + 14 + j * 19, l)).join("");
      at += m.say.length * 19 + 14;
    } else {
      const ch = 74 + m.ask.length * 19;
      s += `${rect(16, at, 324, ch, 12, "raised")}${outline(16, at, 324, ch, 12)}${ui(29, at + 25, "Allow the orchestrator to do this?")}${m.ask.map((l, j) => ui(29, at + 44 + j * 19, l, { c: "t2" })).join("")}
        ${button(29, at + ch - 41, 54, "Allow", "solid")}${button(89, at + ch - 41, 53, "Deny")}${button(236, at + ch - 41, 92, "Always allow", "ghost")}`;
      at += ch + 14;
    }
    s += "</g>";
  });
  const cy = h - 128;
  return `${s}${rect(10, cy, 336, 92, 14, "raised")}${outline(10, cy, 336, 92, 14)}${ui(24, cy + 25, "Ask the orchestrator", { c: "t3" })}
    ${icon("i-plus", 24, cy + 61)}${icon("i-eye", 52, cy + 62, { s: 14, c: "t3" })}${ui(72, cy + 73.6, `${count} on canvas`, { c: "t3" })}${icon("i-mic", 282, cy + 61)}${rect(309, cy + 55, 28, 28, 9, "solid")}${icon("i-up", 315, cy + 61, { c: "on" })}
    ${ui(16, h - 13.4, "Opus 5.6", { c: "t2" })}${ui(75, h - 13.4, "High", { c: "t3" })}${icon("i-updown", 107, h - 25, { s: 14 })}${ui(340, h - 13.4, "31% context", { c: "t3", anchor: "end" })}</g>`;
}

// --- code -------------------------------------------------------------------------------------------
// JavaScript and Rust, the two languages shown.
const TOKENS = /(\/\/.*$)|("[^"]*")|\b(import|export|from|default|class|extends|const|return|if|function|new|this|pub|fn|let|else|struct|impl|for|self)\b|\b([A-Z]\w+|f32|\d[\d.]*)/g;
export function code(s, x, y) {
  let out = "", at = 0;
  for (const m of s.matchAll(TOKENS)) {
    out += `${esc(s.slice(at, m.index))}<tspan class="${m[1] ? "t3" : m[2] ? "str" : m[3] ? "kw" : "ty"}">${esc(m[0])}</tspan>`;
    at = m.index + m[0].length;
  }
  return s.trim() ? `<text class="m13 t1" x="${x}" y="${y}" xml:space="preserve">${out}${esc(s.slice(at))}</text>` : "";
}
export const lineNo = (n, x, y, c = "t3") => `<text class="m13 ${c}" x="${x}" y="${y}" text-anchor="end">${n}</text>`;
// A comment being written under a line, as files and diffs show it.
const commentCard = (x, y, w, text, where) => `<g class="step" style="--i:1">${rect(x, y, w, 104, 12, "raised")}${outline(x, y, w, 104, 12)}
  ${ui(x + 13, y + 26, text)}${ui(x + 13, y + 82.6, where, { c: "t3" })}${button(x + w - 184, y + 64, 60, "Cancel", "ghost")}${button(x + w - 118, y + 64, 105, "Add comment", "solid")}</g>`;
// One file of the Changes tab: a card with the file's name, then rows of [kind, old line, new line, text].
export function diff(w, h, rows, comment) {
  let y = 48, s = `${rect(0, 0, w, h, 12, "term")}<path class="raised" d="M0 12A12 12 0 0 1 12 0H${w - 12}A12 12 0 0 1 ${w} 12V40H0z"/><path class="line-s" d="M0 40.5H${w}"/>
    ${icon("i-down", 12, 14, { s: 12, c: "t3" })}${icon("f-rs", 32, 12, { c: "t1" })}<text class="g t1" x="56" y="24.6">camera.rs<tspan class="t3" dx="8">src/canophy</tspan></text>
    <text class="g tn" x="${w - 96}" y="24.6" text-anchor="end"><tspan class="add">+${rows.filter((r) => r[0] === "add").length}</tspan> <tspan class="del">-${rows.filter((r) => r[0] === "del").length}</tspan></text>${ui(w - 16, 24.6, "Open file", { c: "t2", anchor: "end" })}`;
  rows.forEach(([kind, a, b, text], i) => {
    if (kind) s += `<rect class="${kind}-bg" y="${y}" width="${w}" height="21"/>`;
    s += `${a ? lineNo(a, 44, y + 15) : ""}${b ? lineNo(b, 84, y + 15) : ""}${kind ? `<text class="m13 ${kind}" x="98" y="${y + 15}">${kind === "add" ? "+" : "-"}</text>` : ""}${code(text, 116, y + 15)}`;
    y += 21;
    if (comment?.after === i) { s += commentCard(116, y + 6, 460, comment.text, comment.where); y += 120; }
  });
  return s + outline(0, 0, w, h, 12);
}

// --- canopy's docs ------------------------------------------------------------------------------------
// The wiring page of the docs site, in its dark theme: at desktop width, and on an iPhone in Safari.
const D = { ink: "#e8ebed", quiet: "#aab0b4", dim: "#858b90", line: "#e8ebed1f", paper: "#0f1112", raised: "#181b1d", cobalt: "#5482e7" };
const tx = (x, y, s, { size = 16, fill = D.ink, anchor = "start", cls = "doc", weight = 450 } = {}) =>
  `<text class="${cls}" x="${x}" y="${y}" font-size="${size}" font-weight="${weight}" fill="${fill}" text-anchor="${anchor}" xml:space="preserve">${esc(s)}</text>`;
const box = (x, y, w, h, r, fill = "none", stroke = D.line) => `<rect x="${x + .5}" y="${y + .5}" width="${w - 1}" height="${h - 1}" rx="${r}" fill="${fill}" stroke="${stroke}"/>`;
const rule = (x, y, w) => `<rect x="${x}" y="${y}" width="${w}" height="1" fill="${D.line}"/>`;
const stroked = (id, x, y, s, c = D.quiet) => `<use href="#${id}" x="${x}" y="${y}" width="${s}" height="${s}" class="i" style="color:${c}"/>`;
const docsBar = (x, end, y = 0) => `<use href="#mark" x="${x}" y="${y + 17}" width="21" height="22" fill="${D.ink}"/>${tx(x + 30, y + 33, "docs", { size: 17 })}
  <rect x="${end - 106}" y="${y + 11}" width="106" height="34" rx="17" fill="${D.ink}"/>${tx(end - 53, y + 33, "get canopy", { size: 15, fill: D.paper, anchor: "middle" })}`;
const COMMANDS = [["canopy wire", "# who am I wired to?"], ['canopy send t5 "Please review my diff"'], ["canopy wait t5", "# until its turn ends"], ["canopy read t5", "# read its screen"]];
// One line of a shell block, coloured as the docs do.
const sh = (x, y, s) => `<text class="mono" x="${x}" y="${y}" font-size="13" fill="${D.ink}" xml:space="preserve">${esc(s).replace(/^canopy|#.*|".*/g, (m) => `<tspan fill="${m[0] === "#" ? D.dim : m[0] === '"' ? "#9ecbff" : "#b392f0"}">${m}</tspan>`)}</text>`;
// The page's picture: a writer and a reviewer, joined by a wire.
const wirePicture = (x, y, w, h) => {
  const A = { x: 60, y: 60, w: 330, h: 190 }, B = { x: 510, y: 100, w: 330, h: 190 };
  return `${box(x, y, w, h, 12, "#0b0c0d")}<svg x="${x}" y="${y}" width="${w}" height="${h}" viewBox="0 0 900 350">${wire(A, B)}
    ${pane({ ...A, n: 1, ic: "i-claude", title: "Claude Code", sub: "writer", body: () => term(["❯ add rate limiting to /login", "", "{@rec.green} {b|Update}(src/login.ts)", "{@rec.green} {b|Bash}(canopy send t2)"]) })}
    ${pane({ ...B, n: 2, ic: "i-codex", title: "Codex", sub: "reviewer", body: () => term(["› Please review my diff", "", "• One finding, then it is ready."]) })}</svg>`;
};
const INTRO = ["a wire is a line between two panes that introduces them. each agent", "learns the other exists and how to message it. wire a file, note,", "browser or simulator to an agent and it can find that pane too."];

// 1024 wide.
export function docsWeb() {
  const NAV = [["teamwork", "agents", "notifications", "wiring", "helpers", "quotes and comments", "plan review", "teach agents"], ["delegate", "orchestrator", "actions and approvals", "models", "voice", "attachments", "instructions", "memory"]];
  let y = 149, nav = "";
  for (const [head, ...pages] of NAV) {
    nav += tx(31, y, head, { size: 14.5, fill: D.dim });
    for (const page of pages) {
      y += 31;
      const on = page === "wiring";
      nav += (on ? `<rect x="17" y="${y - 13}" width="2.5" height="16" fill="${D.cobalt}"/>` : "") + tx(31, y, page, { size: 14.5, fill: on ? D.ink : D.quiet });
    }
    y += 55;
  }
  return `<rect width="1024" height="900" fill="${D.paper}"/>${docsBar(31, 993)}${rule(0, 55, 1024)}
    ${box(31, 84, 232, 36, 8, D.raised)}${stroked("i-search", 43, 94, 16)}${tx(67, 107, "search", { size: 14.5, fill: D.quiet })}${tx(251, 107, "⌘ K", { size: 14, fill: D.quiet, anchor: "end" })}${nav}
    <circle cx="320" cy="78" r="7" fill="none" stroke="${D.dim}" stroke-width="1.5"/>${tx(339, 83, "on this page", { size: 14.5, fill: D.quiet })}${stroked("i-down", 975, 70, 16)}${rule(311, 100, 682)}
    ${tx(311, 166, "wiring", { size: 24 })}${box(884, 140, 109, 34, 8)}${tx(938.5, 162, "copy prompt", { size: 14.5, fill: D.quiet, anchor: "middle" })}
    ${INTRO.map((l, i) => tx(311, 206 + i * 26, l)).join("")}
    ${wirePicture(311, 288, 682, 265)}
    ${tx(311, 612, "agents", { size: 24 })}${box(311, 634, 682, 122, 10, D.raised)}${COMMANDS.map((c, i) => sh(329, 662 + i * 22, c.length > 1 ? c[0].padEnd(35) + c[1] : c[0])).join("")}${stroked("i-copy", 962, 648, 15)}
    ${tx(311, 796, "with no canopy window open,")}${tx(311, 822, "one case still works")}`;
}

// 402 x 874 points, scrolled to the page's commands. Safari's address floats at the bottom, and the status bar
// and the Dynamic Island are drawn last so nothing covers them.
export function docsPhone() {
  const lines = ["canopy wire", "# who am I wired to?", 'canopy send t5 "Please review my', 'diff"', "canopy wait t5", "# until its turn ends", "canopy read t5", "# read its screen"];
  const text = (y, list) => list.map((l, i) => tx(20, y + i * 26, l)).join("");
  return `<rect width="402" height="874" fill="${D.paper}"/>
    ${text(188, ["•  permission prompts still come to you.", "•  every message costs a turn, so say when", "    to stop."])}
    ${tx(20, 306, "agents", { size: 24 })}
    ${box(20, 328, 362, 212, 10, D.raised)}${lines.map((l, i) => l === 'diff"' ? `<text class="mono" x="38" y="${357 + i * 22}" font-size="13" fill="#9ecbff">diff"</text>` : sh(38, 357 + i * 22, l)).join("")}${stroked("i-copy", 350, 342, 15)}
    ${text(578, ["with no canopy window open, canopy send", "still works for one case: a helper can", "message the parent that started it, so its", "report is not lost."])}
    ${tx(20, 716, "remove", { size: 24 })}${text(752, ["right-click the wire and click Remove, or", "select it and press Delete. closing a pane"])}
    <rect width="402" height="59" fill="${D.paper}"/><rect y="59" width="402" height="102" fill="${D.paper}"/>${docsBar(20, 298, 59)}${stroked("i-search", 316, 79, 17)}<path d="M364 84h16M364 91h16" stroke="${D.quiet}" stroke-width="1.6"/>${rule(0, 114, 402)}
    <circle cx="29" cy="137" r="7.500" fill="none" stroke="${D.dim}" stroke-width="1.5"/>${tx(48, 142, "agents", { size: 14.5, fill: D.quiet })}${stroked("i-down", 364, 129, 16)}${rule(0, 160, 402)}
    <rect y="724" width="402" height="150" fill="url(#ios-fade)"/>
    ${[[16, 48], [76, 250], [338, 48]].map(([x, w]) => `<rect x="${x}" y="788" width="${w}" height="48" rx="24" fill="#2a2d30"/><rect x="${x + .6}" y="788.6" width="${w - 1.2}" height="46.800" rx="23.400" fill="none" stroke="#fff" stroke-opacity=".16" stroke-width="1.2"/>`).join("")}
    ${stroked("i-left", 31, 803, 18, "#fff")}${tx(201, 818, "localhost:3000", { size: 16, fill: "#fff", anchor: "middle", cls: "sf", weight: 400 })}${stroked("i-dots", 353, 803, 18, "#fff")}
    ${tx(52, 37, "9:41", { size: 17, weight: 600, fill: "#fff", cls: "sf" })}<rect x="139" y="11" width="124" height="36" rx="18" fill="#000"/>
    <use href="#ios-signal" x="290" y="26" width="19" height="12" fill="#fff"/><use href="#ios-wifi" x="315" y="26" width="17" height="12" fill="#fff"/><use href="#ios-battery" x="338" y="25.500" width="28" height="13" fill="#fff" color="#fff"/>
    <rect x="131" y="860" width="140" height="5" rx="2.500" fill="#fff"/>`;
}

// iPhone 17 Pro, 1 unit per point: `screen` (402 x 874) in a titanium band, 432 x 904 in all.
export const iphone = (screen) => `
    <defs><linearGradient id="titanium" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#c3c5ca"/><stop offset=".3" stop-color="#74777d"/><stop offset=".6" stop-color="#9b9ea4"/><stop offset="1" stop-color="#55585d"/></linearGradient>
      <clipPath id="ios-screen"><rect width="402" height="874" rx="55"/></clipPath></defs>
    <rect x="0" y="178" width="4" height="34" rx="1.5" fill="#7b7e84"/><rect x="0" y="236" width="4" height="62" rx="1.5" fill="#7b7e84"/>
    <rect x="0" y="312" width="4" height="62" rx="1.5" fill="#7b7e84"/><rect x="428" y="262" width="4" height="96" rx="1.5" fill="#7b7e84"/>
    <rect x="2.5" y="0" width="427" height="904" rx="68" fill="url(#titanium)"/>
    <path d="M2.5 112h5M424.500 112h5M2.500 792h5M424.500 792h5" stroke="#4a4d52" stroke-width="4"/><rect x="3.100" y=".6" width="425.800" height="902.800" rx="67.400" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width=".8"/>
    <rect x="6.500" y="4" width="419" height="896" rx="64" fill="#050506"/><rect x="7.500" y="5" width="417" height="894" rx="63" fill="none" stroke="#2b2d30"/>
    <svg x="15" y="15" width="402" height="874"><g clip-path="url(#ios-screen)">${screen}</g></svg>`;

// --- a PDF and a visual ------------------------------------------------------------------------------
// Page one of canophy's own design notes, with a passage highlighted.
export const pdf = (w, h) => {
  const line = (y, s, more = {}) => tx(40, y, s, { size: 12.5, fill: "#3c4247", weight: 400, ...more });
  return `<rect width="${w}" height="${h}" fill="#3a3d40"/><rect x="16" y="16" width="${w - 32}" height="${h}" fill="#fff"/><g transform="translate(16 10)">
    ${tx(40, 66, "canophy", { size: 26, fill: "#14171a" })}
    ${["canophy decides where panes are, how big they are,", "and how the canvas is looked at."].map((l, i) => line(98 + i * 20, l)).join("")}
    ${tx(40, 164, "The laws", { size: 17, fill: "#14171a" })}
    <rect x="36" y="180" width="${w - 104}" height="42" fill="#ffd84d" fill-opacity=".55"/>
    ${["Zoom is a picture. Everything inside a pane,", "header included, scales with the canvas."].map((l, i) => line(196 + i * 20, l, { fill: "#14171a" })).join("")}
    ${["Panels beside the canvas shrink it.", "Zoom never changes a terminal's grid.", "Resizing reflows it during the drag.", "", "A new file-backed pane fits its content to the", "visible canvas at 100%. Images and first PDF", "pages keep their proportions."].map((l, i) => line(246 + i * 20, l)).join("")}</g>`;
};
// A drawing by an agent: how the camera should fit a pane between the two sides.
export const fitDrawing = (w, h) => {
  const ink = "#8fb2ff", soft = "#8fb2ff66", t = (x, y, s, c = ink) => tx(x, y, s, { size: 13, fill: c, anchor: "middle", cls: "mono", weight: 400 });
  const dim = (x1, x2, y, s) => `<path d="M${x1} ${y - 5}v10M${x2} ${y - 5}v10M${x1} ${y}H${x2}" stroke="${ink}"/>${t((x1 + x2) / 2, y - 10, s)}`;
  return `<rect width="${w}" height="${h}" fill="#10182b"/><g fill="none"><rect x="50.500" y="50.500" width="${w - 100}" height="${h - 110}" rx="10" stroke="${ink}"/>
    <rect x="62.500" y="62.500" width="120" height="${h - 134}" rx="7" stroke="${soft}"/><rect x="${w - 210.5}" y="62.500" width="148" height="${h - 134}" rx="7" stroke="${soft}"/>
    <rect x="245.500" y="130.500" width="${w - 518}" height="${h - 270}" rx="8" stroke="${ink}" stroke-width="2" fill="#8fb2ff1f"/></g>
    ${t(122, h / 2, "files", soft)}${t(w - 136, h / 2, "chat", soft)}${t(w / 2 - 13, h / 2, "pane")}${dim(183, 245, 108, "a")}${dim(w - 272, w - 210, 108, "a")}
    ${t(w / 2, h - 26, "fit to the open part, so both sides are a")}`;
};

// --- the page a design agent is drawing ---------------------------------------------------------------
// This site's opener in small, 960 wide.
export const opener = () => `<rect width="960" height="560" fill="#eff1f2"/><use href="#mark" x="48" y="26" width="20" height="20" fill="#14171a"/>${tx(76, 42, "canopy", { size: 17, fill: "#14171a" })}
    ${tx(48, 124, "canopy is an agentic", { size: 34, fill: "#14171a" })}${tx(48, 166, "development environment.", { size: 34, fill: "#14171a" })}
    <rect x="48" y="196" width="122" height="38" rx="19" fill="#14171a"/>${tx(109, 220, "get canopy", { size: 15, fill: "#eff1f2", anchor: "middle" })}
    <image href="img/grille.webp" x="48" y="270" width="864" height="562" preserveAspectRatio="xMidYMin slice"/><g transform="translate(130 318)"><rect width="700" height="300" rx="10" fill="#0d0d0d"/>
    <rect x="8" y="8" width="160" height="300" rx="8" fill="#1c1c1c"/>${lights(24, 24)}<rect x="532" y="8" width="160" height="300" rx="8" fill="#1c1c1c"/><rect x="560" y="44" width="116" height="26" rx="9" fill="#383838"/>
    <rect x="190" y="50" width="150" height="104" rx="8" fill="#151515" stroke="#333"/><rect x="364" y="80" width="150" height="124" rx="8" fill="#151515" stroke="#333"/></g>`;
