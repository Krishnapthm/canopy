// The first screen and the long canvas are one scene. As the page scrolls, the window grows until its canvas
// is the whole page, the mess shows, then the panes line up and slide past. All of it is a function of how
// far the page has scrolled, so it runs backwards just as well.
import { Canvas, lerp, mixCam } from './canvas.js';
import { play, step, clamp } from './scenes.js';
import { FILES } from './content.js';
import { calm } from './tui.js';
import * as P from './parts.js';

// id: [mess x, mess y, width, height]
const PANES = {
  release: [-870, -480, 578, 540], search: [-230, -620, 578, 540], eta: [10, -1360, 544, 430], web: [-990, -1240, 920, 640],
  slide: [-1620, -1340, 544, 470], phone: [-2080, -1250, 380, 762], compose: [400, -610, 600, 390], next: [990, -640, 460, 330], tests: [1010, -250, 460, 300],
  worker: [1480, -740, 600, 610], pdf: [-2300, -400, 527, 762], resume: [-1470, -560, 544, 430], note: [590, -1220, 480, 300], file: [1690, -1270, 480, 300],
  offline: [1100, -1360, 544, 644], maker: [150, 130, 544, 520], linear: [780, 100, 600, 520],
};
// Left to right. An array inside a group is a column, stacked top to bottom (not on a narrow screen). 'text' is
// where the group's words stand: a column of their own, or on top of the column they share.
const GROUPS = [['text', 'release', 'search'], [['text', 'eta'], 'web'], [['text', 'slide'], 'phone'], [['next', 'tests'], 'worker', ['text', 'compose']], ['pdf', ['text', 'resume']], ['text', ['note', 'file'], 'offline'], ['text', 'maker', 'linear']];
// The words for each group: [what, more about it].
const WORDS = [
  [['bring your favourite CLIs', 'put any of them on the canvas'], ['draw a wire between them', 'they talk and work together. one writes, the other reviews']],
  [['click what is wrong and say why', 'the page stays live'], ['it lands with your agent', 'with the element, its styles and a picture. it fixes it and checks at a phone\'s size too']],
  [['draw on the bug', 'a real iOS simulator on your canvas. needs Xcode'], ['it fixes it, then tries it like a person', 'it taps, types and swipes through the stop before it says done']],
  [['servers next to the code', 'logs, dev server and tests, all in one look'], ['wire them to an agent', 'then just ask it what went wrong']],
  [['highlight the line you mean', 'the agent gets the page number too. your PDF is not changed'], ['it is not only for code', 'the agent rewrites the source, the page beside it updates']],
  [['a wire is all the context it needs', 'the agent sees every pane you connect'], ['wire in a note', 'the agent can read and add to it, but can\'t erase your words'], ['and the file it is about', 'open it, edit it, leave it on the canvas']],
  [['make the pane you are missing', 'ask an agent, or clone the repo and write your own'], ['it wires like any other', 'other agents find it and read the same issues you do']],
];
const TEXT = 300; // the width on screen of words that have a column to themselves
const WIRES = [['release', 'search'], ['web', 'eta'], ['phone', 'slide'], ['compose', 'worker'], ['next', 'worker'], ['tests', 'worker'], ['pdf', 'resume'], ['note', 'offline'], ['file', 'offline'], ['maker', 'linear']];
const BODY = {
  release: { agent: 'claude', sub: 'release 2.4', st: 'work' }, search: { agent: 'codex', sub: 'review' }, eta: { agent: 'claude', sub: 'late badge' }, slide: { agent: 'claude', sub: 'confirm button' },
  worker: { agent: 'codex', sub: 'worker restarts' }, resume: { agent: 'claude', sub: 'resume' }, offline: { agent: 'claude', sub: 'offline updates' }, maker: { agent: 'claude', sub: 'a new pane' },
  web: { icon: 'i-globe', title: 'Dispatch', sub: 'localhost:3000/dispatch', acts: P.webActs, body: `<div class="web">${P.dispatch}</div>` },
  phone: { icon: 'i-phone', title: 'iPhone 17 Pro', sub: 'iOS 27', body: `<div class="sim" style="--k:.775">${P.driver()}</div>` },
  compose: { icon: 'i-docker', title: 'docker compose', sub: '4 services', st: 'work', body: P.logBody('compose') }, next: { icon: 'i-term', title: 'next dev', sub: ':3000', st: 'work', body: P.logBody('next') }, tests: { icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') },
  pdf: { icon: 'f-pdf', title: 'resume.pdf', sub: 'page 1 of 1', body: P.resume }, note: { icon: 'i-note', title: 'Release notes', body: P.noteBody },
  file: { icon: 'f-ts', title: 'queue.ts', sub: 'apps/driver', body: P.file('queue.ts') }, linear: { icon: 'i-check', title: 'My issues', sub: 'Linear, your mod', body: P.issues },
};
const ids = Object.keys(PANES), CLUSTER = ['web', 'eta', 'release', 'search'];
const inOut = (p) => p * p * p * (p * (p * 6 - 15) + 10);

// The window on the first screen: its left edge, width and height. The orchestrator's picture matches it.
export const frame = (V = innerHeight) => {
  const W = innerWidth, x = W < 900 ? 12 : Math.max(24, Math.min(W * .035, (W - 1720) / 2));
  return { x, w: W - 2 * x, h: W < 900 ? V * .62 : Math.min(V - 32, 900) };
};

// The panes lined up, every group standing on y = 0 with its words at the top. A stop is where the camera
// rests: the middle of a group. `words` are the elements holding each group's text.
function lineUp(at, words, small, z, W) {
  const row = {}, order = [], stops = [], text = [];
  let right = 0;
  GROUPS.forEach((g, k) => {
    const cols = small ? ['text', ...g.flat().filter((id) => id !== 'text')].map((id) => [id]) : g.map((col) => [col].flat());
    const from = right;
    let tall = 0;
    for (const stack of cols) {
      const ids = stack.filter((id) => id !== 'text'), worded = ids.length < stack.length;
      const own = small ? W - 40 : TEXT, width = ids.length ? Math.max(...ids.map((id) => at[id].w)) : own / z;
      let y = 0;
      for (const id of [...ids].reverse()) { row[id] = [right, y - at[id].h]; y -= at[id].h + 44; order.push(id); }
      if (worded) {
        words[k].style.width = `${ids.length ? Math.min(width * z, 440) : own}px`;
        const h = words[k].offsetHeight / z;
        text[k] = { x: right, h };
        y -= h + 44;
      }
      tall = Math.max(tall, -y - 44);
      right += width + 96;
    }
    text[k].y = small ? -381 - text[k].h / 2 : -tall;
    right -= 96;
    stops.push({ x: (from + right) / 2, y: small ? -381 + 80 / z : -tall / 2 });
    right += 260;
  });
  return { row, order, stops, text, right: right - 260 };
}

export function run(lenis) {
  const run = document.querySelector('#canvas'), pin = run.querySelector('.pin'), win = run.querySelector('.app'), head = run.querySelector('.mess-title');
  win.innerHTML = `<div class="canvas live"><div class="world">${ids.map((id, i) => P.pane({ id, n: i + 1, w: PANES[id][2], h: PANES[id][3], body: P.agentBody(id), ...BODY[id] })).join('')}</div></div>
    ${P.lights}${P.tabs([['canvas', 'i-canvas', 'Canvas']], 'canvas')}${P.side}
    ${P.chat(`<p class="me">What is left before 2.4 goes out?</p><p>Two things. Refunds over the order total still go through, and the confirm button in the driver app is easy to hit by accident.</p><p class="me">Start on the button. Use Claude and wire it to the simulator.</p>${P.did('Started Claude Code')}${P.did('Wired it to iPhone 17 Pro')}<p>Claude is on the button now, next to the phone. The release session already has the refunds, and Codex reviews them next.</p>`, 17)}
    ${P.toolbar}${P.chips(Array(8).fill(''), ids.map((id) => P.nameOf(BODY[id])), 1)}<div class="editor" hidden></div>`;
  const root = win.querySelector('.canvas'), at = {};
  for (const id of ids) { const [x, y, w, h] = PANES[id]; at[id] = { x, y, w, h }; }
  const canvas = new Canvas(root, at, WIRES), mess = Object.fromEntries(ids.map((id) => [id, [PANES[id][0], PANES[id][1]]]));
  const words = WORDS.map((list) => {
    const block = pin.appendChild(document.createElement('div'));
    block.className = 'cap';
    block.innerHTML = list.map(([what, more]) => `<p>${what} <span class="quiet">${more}</span></p>`).join('');
    return block;
  });
  const part = Object.fromEntries(['.side', '.orch', '.tabs', '.lights', '.tools', '.chips', '.editor'].map((s) => [s, win.querySelector(s)]));

  let W, V, z, hero, heroCam, messCam, plan, small, row, order, stops, text, right, at0, moved = false, state = {};
  const layout = () => {
    W = innerWidth; V = pin.clientHeight; small = W < 900;
    // Small enough that every group fits, words and all.
    const widths = GROUPS.map((g) => {
      const cols = g.filter((col) => col !== 'text'), own = cols.length < g.length ? TEXT : 0;
      return (W - 64 - own) / (cols.reduce((sum, col) => sum + Math.max(...[col].flat().map((id) => PANES[id]?.[2] ?? 0)) + 96, own ? 0 : -96));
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
    if (!moved) heroCam = canvas.fit(small ? [-1010, -1260, 960, 1380] : canvas.bounds(CLUSTER), small ? { l: 16, r: 16, t: 16, b: 16 } : { l: 236, r: 296, t: 64, b: 66 });
    messCam = canvas.fit(canvas.bounds(), small ? { l: 0, r: 0, t: 40, b: 170 } : { l: 40, r: 40, t: 40, b: 150 }, 1);
    if (small) messCam.z *= 2.1;
  };
  function update() {
    const s = -run.getBoundingClientRect().top - plan.hold; // the whole window stands still for a moment first
    const grow = inOut(clamp(s / plan.grow)), line = clamp((s - plan.grow - plan.mess) / plan.line), pan = clamp((s - plan.grow - plan.mess - plan.line) / plan.pan);
    state = { grow, line };
    Object.assign(win.style, { top: `${lerp(hero.y, 0, grow)}px`, left: `${lerp(hero.x, 0, grow)}px`, width: `${lerp(hero.w, W, grow)}px`, height: `${lerp(hero.h, V, grow)}px`, borderRadius: `${lerp(20, 0, grow)}px` });
    win.style.setProperty('--rim', 1 - grow);
    const k = clamp(grow * 1.9), go = (el, x, y) => { el.style.transform = `translate(${x * k}px,${y * k}px)`; el.style.visibility = k === 1 ? 'hidden' : ''; };
    go(part['.side'], -250, 0); go(part['.orch'], 310, 0); go(part['.tabs'], 0, -70); go(part['.lights'], 0, -70); go(part['.tools'], 0, 70); go(part['.chips'], 0, 70); go(part['.editor'], 0, 900);
    cams();

    order.forEach((id, i) => {
      const p = inOut(clamp(line * 1.45 - i / order.length * .45));
      at[id].x = lerp(mess[id][0], row[id][0], p);
      at[id].y = lerp(mess[id][1], row[id][1], p);
    });
    const n = stops.length - 1, q = pan * n, i = Math.min(n - 1, Math.floor(q)), f = q - i;
    const e = lerp(f, inOut(f), .8), x = small ? lerp((W - 40) / z / 2, right - 300, pan) : lerp(stops[i].x, stops[i + 1].x, e);
    const rowCam = { x, z, y: lerp(stops[i].y, stops[i + 1].y, e) };
    canvas.cam = line > 0 ? mixCam(messCam, rowCam, inOut(line)) : mixCam(heroCam, messCam, grow);
    canvas.render();

    const title = step(grow, .8, 1) * (1 - step(line, 0, .3));
    head.style.opacity = title;
    head.style.transform = `translateY(${(1 - title) * 20}px)`;
    const show = step(line, .82, 1);
    words.forEach((block, k) => {
      const x = (text[k].x - canvas.cam.x) * canvas.cam.z + W / 2, y = (text[k].y - canvas.cam.y) * canvas.cam.z + V / 2;
      const on = show && x > -500 && x < W && (small || (x >= 0 && x + block.offsetWidth <= W)); // never half a sentence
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
  root.addEventListener('scroll', () => root.scrollTo(0, 0)); // focus must not shift the canvas
}

function chrome(win, focus) {
  const shut = new Set(), rows = win.querySelector('.rows'), bar = win.querySelector('.tabs'), editor = win.querySelector('.editor');
  let open = [], on = 'canvas';
  const icon = (f) => `f-${{ yml: 'toml', tsx: 'ts' }[f.split('.').pop()] || f.split('.').pop()}`;
  const show = () => {
    bar.innerHTML = P.tabs([['canvas', 'i-canvas', 'Canvas'], ...open.map((f) => [f, icon(f), f])], on, true);
    editor.hidden = on === 'canvas';
    if (on !== 'canvas') { editor.innerHTML = `<div class="crumb">${on}</div>${P.file(on)}`; editor.scrollTop = 0; }
  };
  win.addEventListener('click', (e) => {
    const t = e.target.closest('[data-close],[data-fold],[data-file],[data-tab],[data-chip]');
    if (!t) return;
    const { close, fold, file, tab, chip } = t.dataset;
    if (close) { open = open.filter((f) => f !== close); if (on === close) on = 'canvas'; } else if (fold) { shut.has(+fold) ? shut.delete(+fold) : shut.add(+fold); rows.innerHTML = P.tree(shut); return; }
    else if (file) { if (!open.includes(file)) open = [...open, file].slice(-3); on = file; } else if (tab) on = tab; else { on = 'canvas'; win.querySelectorAll('[data-chip]').forEach((c) => c.classList.toggle('on', c === t)); focus(+chip); }
    show();
  });
}
