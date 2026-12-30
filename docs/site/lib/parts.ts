// What the approved designs do not have yet, drawn inside them with their own classes and colors. The words, the controls and
// the sizes come from the app's code, named beside each part. Every key is a frame in public/designs/frames.json.
import dark from "../../../defaults/themes/canopy-dark.json";
import light from "../../../defaults/themes/canopy-light.json";
import vivid from "../../../defaults/themes/canopy-vivid-dark.json";
import vividLight from "../../../defaults/themes/canopy-vivid-light.json";
import atom from "../../../defaults/themes/atom-one-dark.json";
import graphite from "../../../defaults/themes/graphite.json";
import paper from "../../../defaults/themes/paper.json";

/** Icons the designs do not have, on their 16px grid. */
const DRAWN: Record<string, string> = {
  bell: '<path d="M4 6.500a4 4 0 0 1 8 0c0 3 1.300 4 1.300 4H2.700S4 9.500 4 6.500M6.800 13a1.300 1.300 0 0 0 2.400 0"/>',
  bolt: '<path d="M9 1.800 3 9h4.500L7 14.200 13 7H8.500z"/>',
  box: '<rect x="2.500" y="2.500" width="11" height="11" rx="2"/>',
  command: '<path d="M10 4v8a2 2 0 1 0 2-2H4a2 2 0 1 0 2 2V4a2 2 0 1 0-2 2h8a2 2 0 1 0-2-2"/>',
  done: '<circle cx="8" cy="8" r="5.800"/><path d="m5.500 8.200 1.800 1.800 3.300-3.700"/>',
  home: '<path d="M2.500 7 8 2.500 13.500 7v5.500a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1zM6.300 13.500V9h3.400v4.500"/>',
  keyboard: '<rect x="1.500" y="3.500" width="13" height="9" rx="2"/><path d="M4.500 6.500h.01M7 6.500h.01M9.500 6.500h.01M12 6.500h.01M5 9.700h6"/>',
  palette: '<path d="M8 14.200A6.200 6.200 0 1 1 14.200 8c0 1.800-1.400 2.600-2.700 2.600h-1.300c-1.200 0-1.500 1-.9 1.800.6.900.1 1.800-1.300 1.800z"/><path d="M5 8h.01M6.500 5.300h.01M9.700 5.300h.01M11.300 7.700h.01" stroke-width="2"/>',
  play: '<path d="M5 3.200v9.600L12.500 8z"/>',
  sliders: '<path d="M2.500 4.500h6M11.500 4.500h2M2.500 8h2M7.500 8h6M2.500 11.500h5M10.500 11.500h3M10 3v3M6 6.500v3M9 10v3"/>',
  type: '<path d="M3 4.800V3h10v1.800M8 3v10M6.200 13h3.600"/>',
  wrench: '<path d="M10.200 5.800a.7.7 0 0 0 0 1l.9.900a.7.700 0 0 0 1 0l2-2a3.900 3.900 0 0 1-5.200 5l-3.800 3.700a1.500 1.500 0 0 1-2.200-2.200l3.800-3.700a3.900 3.900 0 0 1 5-5.200z"/>',
};
const icon = (id: string, cls = "") => `<svg class="i ${cls}" viewBox="0 0 16 16">${DRAWN[id] ?? `<use href="#${id.includes("-") ? id : `i-${id}`}"/>`}</svg>`;
const ib = (id: string, on = false) => `<span class="ib${on ? " on" : ""}">${icon(id)}</span>`;
const btn = (label: string, kind = "") => `<button class="btn ${kind}">${label}</button>`;

const one = (page: Document, selector: string) => {
  const el = page.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`the design has no ${selector}`);
  return el;
};
const put = (page: Document, selector: string, html: string, where: InsertPosition = "beforeend") => one(page, selector).insertAdjacentHTML(where, html);
/** Fills pane `n`, which the recipe left without a body (`"kind": "blank"`). */
const fill = (page: Document, n: number, html: string) => put(page, `.pane[data-n="${n}"]`, html);
/** Adds to the end of the orchestrator's chat. */
const say = (page: Document, html: string) => put(page, ".chat", html);

/** The annotation bar, `annotation_bar` in src/window/canvas_view/annotate.rs. A simulator takes no comments, so it has no pointer. */
const annotate = (tool: string, send: string, agent: number, comments: boolean) =>
  `<div class="tb x-annotate">${(comments ? ["cursor"] : []).concat("pen", "box", "type").map((t) => ib(t, t === tool)).join("")}<hr><span class="no">${agent}</span>${btn(send, "solid")}${ib("x")}</div>`;

/** A page a user could be building, for the browser and the visual. */
const billing = (action: string) => `<div class="web x-page"><header><b>harbor</b><span>Overview</span><span>Projects</span><span class="on">Billing</span><i>SM</i></header>
  <main><h1>Billing</h1><p>Your plan, payment method and invoices.</p>
  <div class="x-alert"><span><b>Your last payment did not go through</b>We could not charge the card ending in 4242.</span>${action}</div>
  <section><div><small>Plan</small><b>Team</b><span>8 seats, billed monthly</span></div><div><small>Next invoice</small><b>$96.00</b><span>1 February</span></div><div><small>Card</small><b>Visa 4242</b><span>Expires 04/29</span></div></section>
  <h2>Invoices</h2><ul>${[["1 January", "$96.00", "Failed"], ["1 December", "$96.00", "Paid"], ["1 November", "$84.00", "Paid"], ["1 October", "$84.00", "Paid"]].map(([day, sum, state]) => `<li><span>${day}</span><span>${sum}</span><em class="${state}">${state}</em></li>`).join("")}</ul></main></div>`;

/** The approval card, `approval` in src/window/chat_view.rs. */
const approval = (...lines: string[]) =>
  `<div class="card"><p>Allow the orchestrator to do this?</p>${lines.map((l) => `<p class="t2">${l}</p>`).join("")}<div class="cf">${btn("Allow", "solid")}${btn("Deny")}<span class="grow"></span>${btn("Always allow", "ghost")}</div></div>`;

/** A menu row. `end` is its key, value or check. */
const row = (label: string, end = "", on = false, mark = "") => `<button${on ? ' class="on"' : ""}>${mark}<span>${label}</span><span class="ct">${end}</span></button>`;

const swatch = (name: string, t: { background: string; foreground: string; ansi: string[] }, on = false) =>
  `<div class="x-choice${on ? " on" : ""}" style="width:140px"><div class="x-swatch" style="background:${t.background}"><i style="background:${t.foreground}"></i><p>${[4, 1, 2, 3, 5].map((n) => `<b style="background:${t.ansi[n]}"></b>`).join("")}</p></div><span>${name}${on ? icon("check") : ""}</span></div>`;
const segments = (names: string[], on: string) => `<div class="seg">${names.map((n) => `<button${n === on ? ' class="on"' : ""}>${n}</button>`).join("")}</div>`;
const setting = (title: string, about: string, control: string) => `<div class="x-row"><span>${title}<small>${about}</small></span>${control}</div>`;
/** The pictures of the two layouts, after defaults/layouts/docked.svg and islands.svg. */
const layout = (name: string, about: string, islands: boolean) => `<div class="x-choice${islands ? "" : " on"}" style="width:214px"><div class="x-layout${islands ? " x-isl" : ""}"><i></i><i></i><i></i><i></i><i></i><i></i></div><span>${name}</span><small>${about}</small></div>`;

export const parts: Record<string, (page: Document) => void> = {
  // `empty_hints` in src/window/canvas_view.rs, with the keys from defaults/keys.macos.json, and the chat's empty state.
  "empty-space": (page) => {
    const keys: [string, string[]][] = [["New terminal", ["N"]], ["New agent", ["⇧", "N"]], ["Go to pane", ["⌘", "K"]], ["Command palette", ["⇧", "⌘", "P"]], ["Fit all panes", ["F"]]];
    put(page, ".canvas", `<div class="x-hints">${keys.map(([what, caps]) => `<div><span>${what}</span><span>${caps.map((c) => `<kbd>${c}</kbd>`).join("")}</span></div>`).join("")}</div>`);
    say(page, `<div class="x-nochat"><b>What should happen on the canvas?</b><span>It reads every pane and starts helpers you can watch.</span></div>`);
  },
  // The space cards in src/window/canvas_view.rs, and Home in the strip (src/window/canvas_view/shell.rs).
  home: (page) => {
    put(page, ".strip .scroll", `<button class="space on"><span class="mono">${icon("home")}</span><span class="nm">Home</span></button>`, "afterbegin");
    const spaces: [string, string, string, boolean?][] = [["canopy", "3 terminals · 2 working", "#74aefa", true], ["harbor", "4 terminals · 3 working", "#43d284"], ["docs-site", "2 terminals · 1 working", "#da84c9"], ["orchestrator-connectors", "1 terminal · 1 working", "#ff934b"], ["mod-kit", "2 terminals", "#9b8cf0"], ["field-notes", "Empty", "#a3a3a3"]];
    put(page, ".canvas", `<div class="x-home">${spaces.map(([name, inside, color, needs]) => `<div style="--c:${color}"><b><i></i>${name}</b><span>${needs ? '<i class="st need"></i>' : ""}${inside}</span></div>`).join("")}</div>`);
  },
  // defaults/mods/toolbar: a button names itself and its key under the pointer.
  toolbar: (page) => {
    const at = one(page, '.dock [aria-label="Agent"]');
    at.classList.add("on");
    at.style.position = "relative";
    at.insertAdjacentHTML("beforeend", '<span class="x-tip">Agent &nbsp;<span class="t3">⇧N</span></span>');
  },
  // `canvas-agents` in defaults/mods/menu, opened above the toolbar.
  "agent-menu": (page) => {
    const at = one(page, '.dock [aria-label="Agent"]');
    at.classList.add("on");
    at.style.position = "relative";
    at.insertAdjacentHTML("beforeend", `<div class="menu x-agents">${row("Claude Code", "1", true, icon("claude"))}${row("Codex", "2", false, icon("codex"))}</div>`);
  },
  // `model_menu` in src/window/chat_view.rs: the models by maker, then the efforts in a submenu beside it.
  "model-menu": (page) => {
    const models = [["Opus 5.6", "check"], ["Sonnet 5.6", "2"], ["Haiku 5.5", "3"], [], ["GPT-6.3 Astra", "4"], ["GPT-6.1-Codex", "5"], ["GPT-6.1-Codex-Mini", "6"]];
    one(page, ".orch").style.position = "relative";
    put(page, ".orch", `<div class="x-models"><div class="menu">${models.map(([name, end]) => (name ? row(name, end === "check" ? icon("check") : end, end === "check") : "<hr>")).join("")}<hr>${row("Effort", `High ${icon("right")}`, true)}</div>
      <div class="menu"><p>Higher effort means more thorough responses, but takes longer and uses more tokens.</p>${["Low", "Medium", "High", "xHigh", "Max"].map((e) => row(e, e === "High" ? icon("check") : "", e === "High")).join("")}</div></div>`);
  },
  // defaults/mods/quick-commands, 340 wide beside the strip, and its bolt at the strip's foot.
  "quick-commands": (page) => {
    put(page, ".strip .ft", `<div class="x-tools">${ib("bolt", true)}</div>`, "beforebegin");
    const command = (name: string, state = "") => `<div class="x-command"><i class="${state}"></i><span>${name}</span>${state ? icon("box") : icon("play")}</div>`;
    const add = '<div class="x-command t3"><span>+ &nbsp; New command</span></div>';
    put(page, ".app", `<div class="menu x-commands"><b>Commands</b><small>Global</small>${command("System status")}${add}<hr><small>canopy</small>${command("Docs server", "run")}${command("Watch tests", "run")}${command("Build the app")}${add}</div>`);
  },
  // defaults/mods/toast, in the corner beside the orchestrator, with the words of src/notice.rs.
  toast: (page) => put(page, ".mid", '<div class="toast x-toast"><i></i><span>Codex wants your approval<small>in canopy / Canvas</small></span></div>'),
  // `Questions` in crates/ai-elements/src/trace.rs.
  question: (page) => {
    say(page, `<div class="card x-question"><p>Who should review it?</p>${[["Codex", "Has not seen this code yet"], ["Claude Code", "Wrote the fix, so it knows why"]].map(([who, why]) => `<button>${who}<small>${why}</small></button>`).join("")}</div>`);
  },
  // `Attachments` in crates/ai-elements/src/attachments.rs: they stand above the message they came with.
  attachments: (page) => {
    say(page, `<div class="x-files"><div class="x-file"><span class="x-sheet"><i></i><i></i><i></i><i></i></span><span><b>billing-spec.pdf</b><small>3 pages</small></span></div><div class="x-image"><div>${billing("<button>Update card</button>")}</div></div></div>
      <div class="me">Does this screen match the spec?</div>
      <p>Almost. The spec asks for two things the screen does not show yet.</p><p>1. The date of the next try, under the failed payment.<br>2. A link to the invoice that failed.</p>`);
  },
  "orchestrator-approval": (page) => say(page, approval("close terminal t3 (just test canophy)", "close terminal t5 (bun run dev)")),
  // `verify` in src/window/chat_view.rs, drawn by `Tool` in crates/ai-elements.
  verification: (page) => {
    say(page, `<div class="x-report"><header>${icon("wrench")}<b>Sign-in works</b><span class="x-badge">${icon("done")}Completed</span><span class="grow"></span>${icon("down")}</header>
      <p>1. Opened the app on an iPhone 17 Pro<br>2. Signed in with the test account<br>3. Closed it, opened it again, still signed in</p><div>${["sign-in.png", "signed-in.png"].map((f) => btn(`${icon("f-img")}${f}`)).join("")}</div></div>`);
  },
  // Three helpers and their parent need no part. The plan's header button and card are `plan_actions` and `text_comment_card`.
  "plan-review": (page) => {
    put(page, '.pane[data-n="2"] header', `<span class="x-split">${btn("Approve with comments", "solid")}${btn(icon("down"), "solid")}</span>`);
    fill(page, 2, `<article class="md x-plan"><h1>Keep a pane centered</h1><p>Opening the file tree moves the middle of the canvas, so the pane jumps. Fit it between the two sides instead.</p>
      <h2>Steps</h2><ol><li>Measure the space the panels leave free.</li><li>Fit the active pane to that space.</li><li><mark>Fit it again when a panel opens or closes.</mark></li></ol>
      <div class="card cm"><p>Also when a panel is dragged wider.</p><div class="cf"><span class="t3">Waiting to send</span><span class="grow"></span>${btn("Delete", "ghost")}${btn("Request changes", "solid")}</div></div>
      <ol start="4"><li>Keep the padding equal on both sides.</li></ol><h2>How to check it</h2><p>Open and close both sides with a pane fitted. It must not move sideways.</p></article>`);
  },
  "annotate-web": (page) => {
    fill(page, 5, `${billing('<button class="x-picked">Update card<b>1</b></button>')}<div class="card x-note"><p>Say "Try another card" here.</p><div class="cf"><span class="grow"></span>${btn("Cancel", "ghost")}${btn("Add comment", "solid")}</div></div>${annotate("cursor", "Send all", 1, true)}`);
  },
  "annotate-ios": (page) => {
    fill(page, 6, `<div class="phonewrap"><div class="phone x-phone"><small>9:41</small><b>Welcome back</b><p>Sign in to see your projects.</p><span>sam@example.com</span><span>••••••••••</span><i>Sign in<em class="x-mark"><b>Too close to the edge</b></em></i><p>Forgot your password?</p></div></div>${annotate("box", "Send", 1, false)}`);
  },
  pdf: (page) => {
    fill(page, 2, `<div class="x-paper"><article><h1>Release checklist</h1><p class="by">canopy, before every release</p><h2>1. Panes</h2><p>Open and close both sides with a pane fitted. The space beside it stays equal, whatever the width of the window.</p><p><mark>A pane that is fitted never moves sideways when a panel opens.</mark> If it does, the release waits.</p><h2>2. Notes</h2><p>Enter a long note and scroll. Only the note moves. Leave it and scroll again, and the canvas pans.</p><h2>3. Wires</h2><p>Connect two panes from each of the four dots. The line ends on the nearest side of the other pane.</p><h2>4. Spaces</h2><p>Rename a space. The strip and the chat follow at once, and its panes stay where they were.</p></article></div>`);
  },
  visual: (page) => fill(page, 2, billing("<button>Update card</button>")),
  // defaults/mods/memory, opened as a tab.
  memory: (page) => {
    const groups: [string, [string, string][]][] = [["Profile", [["profile", "412 B"]]], ["Projects", [["canopy", "1.2 KB"], ["harbor", "860 B"], ["docs-site", "344 B"]]], ["Notes", [["release-steps", "2.1 KB"], ["how-we-name-branches", "296 B"], ["test-account", "118 B"]]], ["Journal", [["2026-12", "3.4 KB"], ["2026-11", "5.8 KB"]]]];
    put(page, ".ed", `<div class="x-memory">${groups.map(([title, files]) => `<small>${title}</small>${files.map(([name, size]) => `<div>${icon("note")}<span>${name}</span><small>${size}</small><b>…</b></div>`).join("")}`).join("")}</div>`);
  },
  // defaults/frame/settings: a dialog 880 wide and 620 tall over a dimmed window.
  settings: (page) => {
    const sections = [["palette", "Look"], ["canvas", "Canvas"], ["sliders", "General"], ["keyboard", "Keyboard"], ["command", "Shortcuts"], ["mic", "Voice"], ["bell", "Alerts"]];
    put(page, ".app", `<div class="x-dim"><section class="x-settings"><nav><b>Settings</b>${sections.map(([mark, name], n) => `<div class="row${n ? "" : " on"}">${icon(mark)}${name}</div>`).join("")}</nav>
      <main><b>Look</b><div class="x-body"><b>Layout</b><div class="x-choices">${layout("Docked", "Panels beside the canvas", false)}${layout("Islands", "Panels float over the canvas", true)}</div>
      <b>Theme</b><small>Each layout keeps its own light and dark theme: these are for the one you're in.</small>
      <div class="x-group">${setting("Appearance", "Light or dark, or as your system is now.", segments(["System", "Light", "Dark"], "Dark"))}
      <div class="x-themes">Dark<div class="x-choices">${swatch("Canopy Dark", dark, true)}${swatch("Canopy Vivid Dark", vivid)}${swatch("graphite", graphite)}${swatch("atom one dark", atom)}</div></div>
      <div class="x-themes">Light<div class="x-choices">${swatch("Canopy Light", light, true)}${swatch("Canopy Vivid Light", vividLight)}${swatch("paper", paper)}</div></div></div></div></main></section></div>`);
  },
};

/** Everything above in the designs' own colors, so both layouts and themes work. */
export const css = `
.menu hr{height:1px;margin:5px 9px;border:0;background:var(--line)}.app .menu button.on{background:var(--sel)!important;color:var(--t1)!important}.menu .ct{display:flex;align-items:center;gap:6px}.menu .ct .i{width:13px}
.x-hints{position:absolute;inset:0 0 90px;display:grid;align-content:center;justify-content:center;gap:4px}.x-hints>div{display:grid;grid-template-columns:160px 160px;gap:12px;align-items:center;height:28px;color:var(--t2)}.x-hints span:first-child{text-align:right}.app .x-hints kbd{display:inline-grid;place-items:center;min-width:20px;height:20px;margin:0 4px 0 0;padding:0 4px;background:var(--raised)}
.x-nochat{margin:auto;padding-top:220px;display:grid;gap:4px;text-align:center}.x-nochat b{font-weight:500}.x-nochat span{color:var(--t2)}
.x-home{position:absolute;inset:0 0 60px;display:grid;grid-template-columns:repeat(3,340px);grid-auto-rows:190px;gap:64px 36px;place-content:center}.x-home>div{position:relative;display:flex;align-items:end;padding:14px 16px;border:1px solid color-mix(in oklab,var(--c) 35%,transparent);border-radius:12px;background:color-mix(in oklab,var(--c) 8%,transparent);color:var(--t2)}.x-home b{position:absolute;left:2px;top:-28px;display:flex;align-items:center;gap:8px;font-weight:400}.x-home b i{width:9px;height:9px;border-radius:50%;background:var(--c)}.x-home span{display:flex;align-items:center;gap:7px;font-size:14px}.x-home b{font-size:14px}
.x-tip{position:absolute;left:50%;bottom:calc(100% + 14px);translate:-50% 0;padding:5px 9px;border:1px solid var(--line);border-radius:8px;background:var(--raised);color:var(--t1);white-space:nowrap}
.menu.x-agents{left:50%;top:auto;bottom:calc(100% + 14px);margin-left:-110px;animation:none}
.x-models{position:absolute;z-index:20;left:8px;bottom:36px;display:flex;align-items:end;gap:4px}.x-models .menu{position:static;width:280px;animation:none}.x-models .menu+.menu{width:248px}.x-models p{margin:0;padding:6px 8px 8px;color:var(--t2);font-size:12px;line-height:16px}
.x-tools{display:grid;place-items:center;margin:0 10px;padding:8px 0 4px;border-top:1px solid var(--line)}
.x-commands{left:84px;bottom:12px;width:340px;animation:none;padding:7px}.x-commands>b{display:block;padding:4px 9px 2px;font-size:15px;font-weight:600}.x-commands>small{display:flex;align-items:center;height:26px;padding:0 9px;color:var(--t3);font-size:12px}.x-command{display:flex;align-items:center;gap:10px;height:30px;padding:0 9px}.x-command>span{flex:1}.x-command>i{width:7px;height:7px;border-radius:50%;background:rgb(var(--f)/.2)}.x-command>i.run{background:var(--t1)}.x-command .i{width:14px;color:var(--t2)}
.toast.x-toast{right:16px;bottom:48px;padding:10px 20px 10px 14px;animation:none}.x-toast i{width:8px;height:8px;border-radius:50%;background:var(--del)}.x-toast small{display:block;color:var(--t2);font-size:13px}
.x-question p{margin:0 0 8px}.app .x-question button{display:block;width:100%;margin-top:6px;padding:7px 12px;border:1px solid var(--line);border-radius:10px}.x-question small{display:block;color:var(--t2);font-size:12px}
.x-files{align-self:flex-end;display:flex;gap:8px}.x-file{display:flex;align-items:center;gap:10px;width:200px;height:66px;padding:0 8px;border:1px solid var(--line);border-radius:12px;background:var(--raised)}.x-file b{display:block;font-weight:500}.x-file small{color:var(--t2);font-size:12px}.x-sheet{display:grid;align-content:start;gap:4px;width:40px;height:48px;padding:8px 6px;border-radius:8px;background:#fff}.x-sheet i{height:2px;background:#c8c8c8}.x-sheet i:first-child{width:60%;height:4px;background:#555}.x-image{width:66px;height:66px;overflow:hidden;border:1px solid var(--line);border-radius:12px;background:#fff}.x-image>div{display:flex;width:640px;height:640px;transform:scale(.103);transform-origin:0 0}.x-image .web{margin:0}
.x-report{border:1px solid var(--line);border-radius:10px}.x-report header{display:flex;align-items:center;gap:8px;padding:12px}.x-report header>.i{color:var(--t2)}.x-report header b{font-weight:500;white-space:nowrap}.x-badge{display:flex;align-items:center;gap:6px;padding:2px 9px;border-radius:99px;background:var(--sel);font-size:12px;font-weight:500}.x-badge .i{width:13px;color:#00a63e}.chat .x-report p{padding:4px 16px 14px;line-height:21px}.x-report>div{display:flex;gap:8px;padding:0 16px 16px}
.x-split{display:flex;gap:1px}.x-split .btn{height:26px}.x-split .btn:first-child{border-radius:8px 0 0 8px}.x-split .btn:last-child{padding:0 7px!important;border-radius:0 8px 8px 0}.x-split .i{width:12px}.pane header:has(.x-split) .st{display:none}
.x-plan{overflow:hidden;flex:1;padding-top:10px}.x-plan ol{margin:0;padding-left:20px}.x-plan li{padding:3px 0 3px 4px}.x-plan mark{border-radius:4px;background:rgb(var(--f)/.14);color:var(--t1)}.app .x-plan .cm{position:static;width:auto;max-width:none;margin:8px 0 10px 24px;box-shadow:none}
.x-annotate{position:absolute;left:50%;bottom:16px;translate:-50% 0;z-index:3}.x-annotate .no{margin:0 2px}.x-annotate .ib:last-child{margin-left:2px}
.x-page{color:#171717;font-size:13px;line-height:1.5}.x-page header{display:flex!important;align-items:center;gap:18px;height:46px!important;padding:0 22px!important;border-bottom:1px solid #ececec;color:#737373}.x-page header b{margin-right:8px;color:#171717;font-size:15px;font-weight:600}.x-page header .on{color:#171717}.x-page header i{margin-left:auto;display:grid;place-items:center;width:26px;height:26px;border-radius:50%;background:#e8e8e8;color:#404040;font:500 11px Geist,sans-serif}.x-page main{padding:22px 26px}.x-page h1{margin:0;font-size:22px;font-weight:600;letter-spacing:-.02em}.x-page h2{margin:22px 0 6px;font-size:15px;font-weight:600}.x-page p{margin:2px 0 16px;color:#737373}
.x-alert{position:relative;display:flex;align-items:center;justify-content:space-between;gap:16px;padding:13px 14px 13px 16px;border:1px solid #f0c9c4;border-radius:10px;background:#fdf3f1;color:#7a5b56}.x-alert b{display:block;color:#a8321f;font-weight:500}.app .x-alert button{position:relative;padding:8px 14px;border-radius:8px;background:#171717;color:#fff;font-weight:500}
.x-page section{display:grid;grid-template-columns:repeat(3,1fr);gap:12px;margin-top:14px}.x-page section div{padding:12px 14px;border:1px solid #e8e8e8;border-radius:10px}.x-page section b{display:block;font-size:17px;font-weight:600}.x-page section :is(small,span){color:#737373;font-size:12px}.x-page ul{margin:0;padding:0;list-style:none}.x-page li{display:grid;grid-template-columns:1fr 1fr auto;padding:9px 2px;border-top:1px solid #ececec}.x-page em{padding:1px 9px;border-radius:99px;background:#e9f5ec;color:#1e6b36;font-style:normal;font-size:12px}.x-page em.Failed{background:#fbe6e2;color:#a8321f}
.app .x-picked{outline:2px solid #2f7de1;outline-offset:3px}.x-picked b{position:absolute;right:-13px;top:-13px;display:grid;place-items:center;width:20px;height:20px;border-radius:50%;background:#2f7de1;color:#fff;font-size:12px}
.x-note{position:absolute;z-index:3;right:26px;top:248px;width:286px;box-shadow:0 14px 34px -12px rgb(0 0 0/.55)}.x-note p{min-height:26px}
.x-phone{position:relative;display:flex;flex-direction:column;padding:10px 18px;color:#171717;font-size:12px}.x-phone small{padding-left:8px;font-weight:600;font-size:11px}.x-phone>b{margin-top:58px;font-size:21px;font-weight:600;letter-spacing:-.02em}.x-phone p{margin:3px 0 18px;color:#737373}.x-phone span{margin-bottom:8px;padding:10px 11px;border:1px solid #dedede;border-radius:10px}.x-phone i{position:relative;margin:112px 0 12px;padding:11px;border-radius:11px;background:#171717;color:#fff;text-align:center;font-style:normal;font-weight:500}.x-phone i+p{margin:0;text-align:center}.x-mark{position:absolute;inset:-9px -8px;border:2.5px solid #ef4444;border-radius:4px}.x-mark b{position:absolute;left:0;bottom:calc(100% + 5px);color:#ef4444;font:600 14px Geist,sans-serif;white-space:nowrap}
.pane:has(.x-phone) .phonewrap{padding-bottom:74px}
.x-paper{flex:1;min-height:0;margin:0 8px 8px;padding:18px 26px 0;overflow:hidden;border-radius:8px;background:#2b2b2b}.x-paper article{height:100%;padding:40px 46px;background:#fff;color:#222;font:14.5px/1.6 Georgia,serif}.x-paper h1{margin:0;font-size:27px}.x-paper .by{margin:2px 0 20px;color:#777;font-style:italic}.x-paper h2{margin:20px 0 4px;font-size:16.5px}.x-paper p{margin:0 0 9px}.x-paper mark{background:#ffe37a;color:inherit;box-shadow:0 0 0 2px #ffe37a}
.mid:has(.x-memory) :is(.crumb,.web.flat){display:none}.x-memory{flex:1;padding:8px 10px;overflow:hidden}.x-memory>small{display:block;padding:14px 10px 5px;color:var(--t3);font-size:12px}.x-memory>div{display:flex;align-items:center;gap:9px;height:32px;padding:0 10px;border-radius:8px}.x-memory>div:nth-child(4){background:var(--hov)}.x-memory span{flex:1}.x-memory .i{color:var(--t2)}.x-memory :is(div small,b){color:var(--t3);font-weight:400;font-size:12px}
.x-dim{position:absolute;z-index:30;inset:0;display:grid;place-items:center;background:rgb(0 0 0/.35)}.x-settings{display:flex;width:880px;height:620px;overflow:hidden;border:1px solid var(--line);border-radius:16px;background:var(--raised);box-shadow:0 24px 70px -18px rgb(0 0 0/.7);line-height:18px}.x-settings b{font-weight:500}.x-settings small{display:block;color:var(--t3);font-size:13px}.x-settings nav{width:208px;padding:0 8px;border-right:1px solid var(--line)}.x-settings nav>b,.x-settings main>b{display:flex;align-items:center;height:44px;padding:0 8px}.x-settings main{flex:1;display:flex;flex-direction:column}.x-settings main>b{padding:0 24px}.x-body{flex:1;padding:4px 24px;overflow:hidden;-webkit-mask:linear-gradient(#000 calc(100% - 30px),#0000)}.x-choices{display:flex;flex-wrap:wrap;gap:12px;margin:8px 0 24px}.x-choice{padding:6px;border:1px solid var(--line);border-radius:12px;color:var(--t2)}.x-choice.on{border-color:rgb(var(--f)/.45);background:var(--sel);color:var(--t1)}.x-choice>span,.x-choice>small{display:flex;align-items:center;gap:5px;padding:0 4px;white-space:nowrap}.x-choice>span{padding-top:7px;color:var(--t1)}.x-choice .i{width:12px}
.x-group{margin:8px 0 24px;border:1px solid var(--line);border-radius:12px}.x-row{display:flex;align-items:center;justify-content:space-between;gap:16px;padding:10px 12px}.x-themes{padding:10px 12px;border-top:1px solid var(--line)}.x-themes .x-choices{gap:8px;margin:8px 0 0}.x-swatch{height:46px;padding:8px;border:1px solid var(--line);border-radius:8px}.x-swatch>i{display:block;width:44px;height:4px;border-radius:2px}.x-swatch p{display:flex;gap:4px;margin:7px 0 0}.x-swatch b{width:8px;height:8px;border-radius:50%}
.x-layout{position:relative;height:126px;border:1px solid var(--line);border-radius:8px;overflow:hidden;background:#1b1b1b}.x-layout i{position:absolute;border:1px solid rgb(255 255 255/.12);background:#121212;border-radius:3px}.x-layout i:nth-child(1){left:-1px;top:-1px;bottom:-1px;width:12px;border-radius:0;background:#1b1b1b}.x-layout i:nth-child(2){left:10px;top:-1px;bottom:-1px;width:38px;border-radius:0;background:#1b1b1b}.x-layout i:nth-child(3){right:-1px;top:-1px;bottom:-1px;width:50px;border-radius:0;background:#1b1b1b}.x-layout i:nth-child(4){left:56px;top:24px;width:38px;height:36px}.x-layout i:nth-child(5){left:104px;top:20px;width:42px;height:58px;border-color:rgb(255 255 255/.6)}.x-layout i:nth-child(6){left:56px;top:66px;width:38px;height:32px}
.x-layout.x-isl{background:#0d0d0d}.x-isl i:nth-child(-n+3){top:4px!important;bottom:4px!important;border-radius:4px!important;background:#1c1c1c!important}.x-isl i:nth-child(1){left:4px!important}.x-isl i:nth-child(2){left:15px!important;width:34px!important}.x-isl i:nth-child(3){right:4px!important;width:48px!important}
`;
