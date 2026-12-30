// The first screen and the long canvas are one scene. As the page scrolls, the window grows until its canvas
// is the whole page, the mess shows, then the panes line up and slide past. All of it is a function of how
// far the page has scrolled, so it runs backwards just as well.
import { Canvas, lerp, mixCam } from './canvas.js';
import { play, sizePane, step, clamp } from './scenes.js';
import { FILES, TREE } from './content.js';
import { calm } from './tui.js';
import * as P from './parts.js';

// id: [mess x, mess y, width, height]
const PANES = {
  release: [-870, -480, 578, 540], search: [-230, -620, 578, 540], eta: [10, -1360, 640, 430], web: [-990, -1240, 920, 640],
  slide: [-1680, -1340, 640, 470], phone: [-2120, -1250, 380, 762], plan: [720, -1350, 640, 580], page: [1420, -1420, 578, 762], compose: [400, -610, 680, 390], next: [1130, -640, 460, 330], tests: [1150, -250, 460, 300],
  worker: [1660, -590, 600, 674], pdf: [-2420, -400, 640, 762], resume: [-1560, -560, 640, 430],
};
// Left to right. An array inside a group is a column, stacked top to bottom (not on a narrow screen). 'text' is
// where the group's words stand: a column of their own, or on top of the column they share.
const GROUPS = [['text', 'release', 'search'], [['text', 'eta'], 'web'], [['text', 'slide'], 'phone'], [['text', 'plan'], 'page'], [['next', 'tests'], 'worker', ['text', 'compose']], ['pdf', ['text', 'resume']]];
// The words for each group: [opener, more about it].
const WORDS = [
  ['you can put any CLI on the canvas and draw a wire between them', 'they can talk, figure things out and split up the work'],
  ['preview your app in a browser pane', 'click anything that looks wrong and write what you want changed. your agent gets the exact element and file, fixes it, and the page updates'],
  ['spawn iOS simulators on macOS', 'connect an agent to one and it can control and debug your app. you can also annotate the changes you want right on the screen'],
  ['read your agent\'s plan in a pane right next to it', 'canopy renders the plan as a page, so it is easier to read. annotate any line and send it back to the agent'],
  ['keep your servers, logs and tests on the canvas', 'connect them to an agent and it can read the output, find what broke and fix it'],
  ['open and preview files on the same canvas', 'highlight a line in a PDF and say what to change, and the agent edits the file and updates the page next to it'],
];
const GAP = 64; // between the columns of a group, and between its words and the pane under them
const TALL = 762; // the height every column takes in a group whose words stand on a pane
const own = (W) => Math.min(420, W * .28); // the width on screen of words that have a column to themselves
const WIRES = [['release', 'search'], ['web', 'eta'], ['phone', 'slide'], ['compose', 'worker'], ['next', 'worker'], ['tests', 'worker'], ['pdf', 'resume'], ['page', 'plan']];
const BODY = {
  release: { agent: 'claude', sub: 'release 2.4', st: 'work' }, search: { agent: 'codex', sub: 'review' }, eta: { agent: 'claude', sub: 'late badge' }, slide: { agent: 'claude', sub: 'confirm button' },
  worker: { agent: 'codex', sub: 'worker restarts' }, resume: { agent: 'claude', sub: 'resume' }, plan: { agent: 'claude', sub: 'partial refunds' },
  web: { icon: 'i-globe', title: 'Dispatch', sub: 'localhost:3000/dispatch', acts: P.webActs, body: `<div class="web">${P.dispatch}</div>` },
  phone: { icon: 'i-phone', title: 'iPhone 17 Pro', sub: 'iOS 27', body: `<div class="sim" style="--k:.775">${P.driver()}</div>` },
  compose: { icon: 'i-docker', title: 'docker compose', sub: '4 services', st: 'work', body: P.logBody('compose') }, next: { icon: 'i-term', title: 'next dev', sub: ':3000', st: 'work', body: P.logBody('next') }, tests: { icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') },
  pdf: { icon: 'f-pdf', title: 'resume.pdf', sub: 'page 1 of 1', body: P.resume }, page: { icon: 'f-md', title: 'partial-refunds.md', sub: 'plan', body: P.plan },
};
const ids = Object.keys(PANES), CLUSTER_BOX = [-990, -1360, 1640, 1420]; // around web, eta, release and search
const inOut = (p) => p * p * p * (p * (p * 6 - 15) + 10);

// The window on the first screen: its left edge, width and height. The height grows with the width, so zooming the
// browser out keeps its shape. The orchestrator's picture matches it.
export const frame = (V = innerHeight) => {
  const W = innerWidth, x = W < 900 ? 12 : Math.max(24, Math.min(W * .035, (W - 1720) / 2)), w = W - 2 * x;
  return { x, w, h: W < 900 ? V * .62 : Math.min(V - 32, Math.max(900, w * .625)) };
};

// The panes lined up, every group standing on y = 0 with its words at the top. A stop is where the camera
// rests: the middle of a group. `words` are the elements holding each group's text.
function lineUp(at, words, small, z, W) {
  const row = {}, order = [], stops = [], text = [];
  let right = 0;
  GROUPS.forEach((g, k) => {
    const cols = small ? ['text', ...g.flat().filter((id) => id !== 'text')].map((id) => [id]) : g.map((col) => [col].flat());
    const from = right, shared = !small && !g.includes('text');
    let tall = 0;
    for (const stack of cols) {
      const ids = stack.filter((id) => id !== 'text'), worded = ids.length < stack.length;
      const alone = small ? W - 40 : own(W), width = ids.length ? Math.max(...ids.map((id) => at[id].w)) : alone / z, sum = ids.reduce((n, id) => n + PANES[id][3], 0);
      let y = 0;
      if (worded) {
        words[k].style.width = `${ids.length ? width * z : alone}px`;
        text[k] = { x: right, h: words[k].offsetHeight / z };
      }
      for (const id of [...ids].reverse()) {
        // A pane under words is as tall as they leave it and the others share the height, so every column ends level.
        const h = !shared ? PANES[id][3] : worded ? Math.max(340, TALL - text[k].h - GAP) : (TALL - 44 * (ids.length - 1)) * PANES[id][3] / sum;
        row[id] = [right, y - h, h]; y -= h + 44; order.push(id);
      }
      if (worded) y -= text[k].h + (ids.length ? GAP - 44 : 0) + 44;
      tall = Math.max(tall, -y - 44);
      right += width + GAP;
    }
    text[k].y = small ? -381 - text[k].h / 2 : -tall;
    right -= GAP;
    stops.push({ x: (from + right) / 2, y: small ? -381 + 80 / z : -tall / 2 });
    right += 260;
  });
  return { row, order, stops, text, right: right - 260 };
}

export function run(lenis) {
  const run = document.querySelector('#canvas'), pin = run.querySelector('.pin'), win = run.querySelector('.app'), head = run.querySelector('.mess-title');
  win.innerHTML = `<div class="canvas live"><div class="world">${ids.map((id, i) => P.pane({ id, n: i + 1, w: PANES[id][2], h: PANES[id][3], body: P.agentBody(id), ...BODY[id] })).join('')}</div></div>
    ${P.lights}${P.tabs([], 'canvas')}${P.side}
    ${P.chat(`<p class="me">What is left before 2.4 goes out?</p><p>Two things. Refunds over the order total still go through, and the confirm button in the driver app is easy to hit by accident.</p><p class="me">Start on the button. Use Claude and wire it to the simulator.</p>${P.did('Started Claude Code')}${P.did('Wired it to iPhone 17 Pro')}<p>Claude is on the button now, next to the phone. The release session already has the refunds, and Codex reviews them next.</p>`, ids.length)}
    ${P.toolbar}${P.chips(Array(8).fill(''), ids.map((id) => P.nameOf(BODY[id])), 1)}<div class="editor" hidden></div><div class="card menu" hidden></div>${P.hand}`;
  const root = win.querySelector('.canvas'), at = {};
  for (const id of ids) { const [x, y, w, h] = PANES[id]; at[id] = { x, y, w, h }; }
  const canvas = new Canvas(root, at, WIRES), mess = Object.fromEntries(ids.map((id) => [id, [PANES[id][0], PANES[id][1]]]));
  const words = WORDS.map(([what, more]) => {
    const block = pin.appendChild(document.createElement('p'));
    block.className = 'cap t-display';
    block.innerHTML = `${what} <span class="quiet">${more}</span>`;
    P.glue(block);
    return block;
  });
  const part = Object.fromEntries(['.side', '.orch', '.tabs', '.lights', '.tools', '.chips', '.editor', '.menu'].map((s) => [s, win.querySelector(s)]));

  let W, V, z, hero, heroCam, messCam, plan, small, row, order, stops, text, right, at0, moved = false, state = {};
  const layout = () => {
    W = innerWidth; V = pin.clientHeight; small = W < 900;
    // Small enough that every group fits, words and all.
    const widths = GROUPS.map((g) => {
      const cols = g.filter((col) => col !== 'text'), words = cols.length < g.length ? own(W) : 0;
      return (W - 64 - words) / (cols.reduce((sum, col) => sum + Math.max(...[col].flat().map((id) => PANES[id]?.[2] ?? 0)) + GAP, words ? 0 : -GAP));
    });
    z = small ? Math.min((V - 210) / 762, (W - 40) / 578) : Math.min(1.12, (V - 130) / 790, ...widths);
    ({ row, order, stops, text, right } = lineUp(at, words, small, z, W));
    plan = { hold: .12 * V, grow: .75 * V, mess: .7 * V, line: 1.15 * V, pan: small ? right * z * 1.05 : (stops.length - 1) * 1.05 * V, rest: .35 * V };
    run.style.height = `${Object.values(plan).reduce((a, b) => a + b) + V}px`;
    hero = frame(V);
    hero.y = small ? 0 : (V - hero.h) / 2;
    win.classList.toggle('bare', small);
    update();
  };
  const cams = () => {
    for (const id of ids) [at[id].x, at[id].y] = mess[id]; // measured from the mess, wherever the panes are now
    if (!moved) heroCam = canvas.fit(small ? [-1010, -1260, 960, 1380] : CLUSTER_BOX, small ? { l: 16, r: 16, t: 16, b: 16 } : { l: 236, r: 296, t: 64, b: 66 });
    messCam = canvas.fit(canvas.bounds(), small ? { l: 0, r: 0, t: 40, b: 170 } : { l: 40, r: 40, t: 40, b: 150 }, 1);
    if (small) messCam.z *= 2.1;
  };
  function update() {
    const s = -run.getBoundingClientRect().top - plan.hold; // the whole window stands still for a moment first
    const grow = inOut(clamp(s / plan.grow)), line = clamp((s - plan.grow - plan.mess) / plan.line), pan = clamp((s - plan.grow - plan.mess - plan.line) / plan.pan);
    state = { grow, line };
    root.classList.toggle('live', line === 0); // the hand shows only while panes can be moved
    Object.assign(win.style, { top: `${lerp(hero.y, 0, grow)}px`, left: `${lerp(hero.x, 0, grow)}px`, width: `${lerp(hero.w, W, grow)}px`, height: `${lerp(hero.h, V, grow)}px`, borderRadius: `${lerp(20, 0, grow)}px` });
    const k = clamp(grow * 1.9), go = (el, x, y) => { el.style.transform = `translate(${x * k}px,${y * k}px)`; el.style.visibility = k === 1 ? 'hidden' : ''; };
    go(part['.side'], -250, 0); go(part['.orch'], 310, 0); go(part['.tabs'], 0, -70); go(part['.lights'], 0, -70); go(part['.tools'], 0, 70); go(part['.chips'], 0, 70); go(part['.editor'], 0, 900); go(part['.menu'], 0, -400);
    cams();

    order.forEach((id, i) => {
      const p = inOut(clamp(line * 1.45 - i / order.length * .45));
      at[id].x = lerp(mess[id][0], row[id][0], p);
      at[id].y = lerp(mess[id][1], row[id][1], p);
      const h = lerp(PANES[id][3], row[id][2], p);
      if (h !== at[id].h) { at[id].h = h; sizePane(at[id]); }
    });
    const n = stops.length - 1, q = pan * n, i = Math.min(n - 1, Math.floor(q)), f = q - i;
    const e = lerp(f, inOut(f), .8), x = small ? lerp((W - 40) / z / 2, right - 300, pan) : lerp(stops[i].x, stops[i + 1].x, e);
    const rowCam = { x, z, y: lerp(stops[i].y, stops[i + 1].y, e) };
    canvas.cam = line > 0 ? mixCam(messCam, rowCam, inOut(line)) : mixCam(heroCam, messCam, grow);
    canvas.render();

    const title = step(grow, .8, 1) * (1 - step(line, 0, .3));
    head.style.opacity = title;
    head.style.transform = `translateY(${(1 - title) * 20}px)`;
    const show = step(line, .5, .72); // in with the first panes to land
    words.forEach((block, k) => {
      const x = (text[k].x - canvas.cam.x) * canvas.cam.z + W / 2, y = (text[k].y - canvas.cam.y) * canvas.cam.z + V / 2;
      const on = show && x > -block.offsetWidth && x < W; // the words slide in and out with their panes
      block.style.visibility = on ? '' : 'hidden';
      if (on) Object.assign(block.style, { opacity: show, transform: `translate(${x}px,${y}px)` });
    });
    // A group that comes to rest starts its scene over, so it is seen from the first key.
    const near = line === 1 && Math.abs(q - Math.round(q)) < .12 ? Math.round(q) : -1;
    if (near !== at0 && near >= 0) { at0 = near; for (const id of GROUPS[near].flat(2)) canvas.panes[id]?.el.querySelector('.tui')?.tui?.restart(); }
  }

  // The window answers: panes drag, the empty canvas pans, a pinch zooms, files open.
  let dragged = 0;
  canvas.live(() => state.line === 0, () => {
    for (const id of ids) mess[id] = [at[id].x, at[id].y];
    if (state.grow < .5) { heroCam = { ...canvas.cam }; moved = true; }
    cancelAnimationFrame(dragged);
    dragged = requestAnimationFrame(() => canvas.render());
  });
  chrome(win, (n) => {
    const from = { ...canvas.cam }, to = canvas.fit(canvas.bounds([ids[n - 1]]), { l: 250, r: 310, t: 74, b: 76 }, 1), o = { p: 0 };
    gsap.to(o, { p: 1, duration: calm ? 0 : .9, ease: 'power3.inOut', onUpdate: () => { heroCam = mixCam(from, to, o.p); moved = true; update(); } });
  });

  play(canvas, { drive: { search: 1 }, onState: (id, s) => { const c = win.querySelector(`[data-chip="${ids.indexOf(id) + 1}"]`); if (c) c.className = `chip ${s}${c.classList.contains('on') ? ' on' : ''}`; } });
  layout();
  addEventListener('resize', layout);
  // When the scroll pauses among the groups, ease to the nearest one so it sits in the middle of the page.
  let idle = 0;
  const settle = () => {
    // The orchestrator's section rests in the middle of the page too.
    const next = document.querySelector('#orchestrator'), box = next.getBoundingClientRect(), off = box.top + box.height / 2 - V / 2;
    if (!small && box.height < V * 1.1 && Math.abs(off) > 2 && Math.abs(off) < V * .3) return lenis.scrollTo(scrollY + off, { duration: .7 });
    const start = run.offsetTop + plan.hold + plan.grow + plan.mess + plan.line, n = stops.length - 1, p = (scrollY - start) / plan.pan;
    if (small || scrollY < start - plan.line * .2 || p > 1) return;
    const to = start + Math.round(clamp(p) * n) / n * plan.pan;
    if (Math.abs(to - scrollY) > 2) lenis.scrollTo(to, { duration: .7 });
  };
  addEventListener('scroll', () => {
    update();
    clearTimeout(idle);
    if (lenis) idle = setTimeout(settle, 180); // no lenis means reduced motion: nothing moves on its own
  }, { passive: true });
  if (!calm && !small) grab(win, canvas, at.eta, mess.eta, update, () => state.grow === 0);
  root.addEventListener('scroll', () => root.scrollTo(0, 0)); // focus must not shift the canvas
}

// Once, soon after the page opens, a hand takes a pane by its header and moves it, so it is clear that panes move.
function grab(win, canvas, pane, home, update, still) {
  const hand = win.querySelector('.grabber'), o = { x: 260, y: 200, show: 0, dx: 0, dy: 0 }, [x0, y0] = home;
  const draw = () => {
    if (!still()) return stop();
    home[0] = x0 + o.dx; home[1] = y0 + o.dy;
    update();
    const { x, y, z } = canvas.cam;
    hand.style.opacity = o.show;
    hand.style.transform = `translate(${(pane.x + 250 + o.x - x) * z + win.clientWidth / 2 - 14}px,${(pane.y + 20 + o.y - y) * z + win.clientHeight / 2 - 10}px)`;
  };
  const hold = (on) => { hand.classList.toggle('shut', on); pane.el.classList.toggle('held', on); };
  const tl = gsap.timeline({ delay: 1.2, onUpdate: draw, onComplete: () => stop() })
    .to(o, { show: 1, duration: .3 }, 0).to(o, { x: 0, y: 0, duration: .8, ease: 'power3.inOut' }, 0)
    .call(hold, [true], 1).to(o, { dx: 90, dy: 200, duration: 1.1, ease: 'power2.inOut' }, 1.15).to(o, { dx: 30, dy: 80, duration: .9, ease: 'power2.inOut' }, 2.35)
    .call(hold, [false], 3.35).to(o, { show: 0, y: 60, duration: .4 }, 3.7);
  function stop() { tl.kill(); hold(false); hand.remove(); win.removeEventListener('pointerdown', stop); }
  win.addEventListener('pointerdown', stop); // the visitor has it from here
}

// The files: every one starts open in the tab bar, and the tree, the tabs and the menu of tabs all lead to it.
function chrome(win, focus) {
  const shut = new Set(), rows = win.querySelector('.rows'), bar = win.querySelector('.tabs'), editor = win.querySelector('.editor'), menu = win.querySelector('.menu');
  const all = TREE.filter(([, name]) => FILES[name]);
  let open = all.map(([, name]) => name), on = 'canvas';
  const icon = (f) => `f-${all.find(([, name]) => name === f)[2]}`;
  // Scrolls only the list itself, never the page.
  const reveal = (list, el) => { if (!el) return; const a = list.getBoundingClientRect(), b = el.getBoundingClientRect(); list.scrollLeft += b.left < a.left ? b.left - a.left - 8 : b.right > a.right - 24 ? b.right - a.right + 24 : 0; list.scrollTop += b.top < a.top ? b.top - a.top : b.bottom > a.bottom ? b.bottom - a.bottom : 0; };
  const show = () => {
    const left = bar.querySelector('.tablist').scrollLeft, tabs = [['canvas', 'i-canvas', 'Canvas'], ...open.map((f) => [f, icon(f), f])];
    bar.innerHTML = P.tabs(tabs, on, true);
    bar.firstChild.scrollLeft = left;
    reveal(bar.firstChild, bar.querySelector('.tab.on'));
    rows.innerHTML = P.tree(shut, on);
    reveal(rows, rows.querySelector('.row.on'));
    menu.innerHTML = tabs.map(([id, ic, name]) => `<button class="row ${id === on ? 'on' : ''}" data-tab="${id}">${P.icon(ic)}<span>${name}</span></button>`).join('');
    editor.hidden = on === 'canvas';
    if (on !== 'canvas') { editor.innerHTML = `<div class="crumb">${on}</div>${P.file(on)}`; editor.scrollTop = 0; }
  };
  show();
  win.addEventListener('click', (e) => {
    const t = e.target.closest('[data-close],[data-fold],[data-file],[data-tab],[data-chip],[data-all]'), was = menu.hidden;
    menu.hidden = true;
    if (!t) return;
    const { close, fold, file, tab, chip } = t.dataset;
    if ('all' in t.dataset) { menu.hidden = !was; return; }
    if (close) { open = open.filter((f) => f !== close); if (on === close) on = 'canvas'; }
    else if (fold) shut.has(+fold) ? shut.delete(+fold) : shut.add(+fold);
    else if (file) { if (!open.includes(file)) open = [...open, file]; on = file; }
    else if (tab) on = tab;
    else { on = 'canvas'; win.querySelectorAll('[data-chip]').forEach((c) => c.classList.toggle('on', c === t)); focus(+chip); }
    show();
  });
}
