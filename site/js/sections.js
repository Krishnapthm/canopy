// The sections under the long canvas. Each plate is a small canvas with its own agents, playing only on screen.
import { Canvas, lerp, mixCam } from './canvas.js';
import { play, sizePane, step, clamp } from './scenes.js';
import { calm } from './tui.js';
import * as P from './parts.js';
import { frame } from './run.js';

const $ = (s, root = document) => root.querySelector(s);
const narrow = () => innerWidth < 760;
// Runs an animation only while its section is on screen.
const whileSeen = (el, tl) => { if (calm) return tl.progress(1).pause(); tl.pause(); new IntersectionObserver(([e]) => (e.isIntersecting ? tl.play() : tl.pause()), { threshold: .2 }).observe(el); };

// panes: { id: { x, y, w, h, tall: [x, y], ...pane options } }. view and tall: the world rectangles to show.
function plate(root, { panes, wires = [], view, tall, ...rest }) {
  root.classList.add('ui', 'canvas');
  root.insertAdjacentHTML('afterbegin', `<div class="world">${Object.entries(panes).map(([id, p], i) => P.pane({ id, n: i + 1, body: p.agent && P.agentBody(p.session || id), ...p })).join('')}</div>`);
  const at = Object.fromEntries(Object.entries(panes).map(([id, { x, y, w, h }]) => [id, { x, y, w, h }]));
  const canvas = new Canvas(root, at, wires);
  const fit = () => {
    if (tall) for (const [id, p] of Object.entries(panes)) [at[id].x, at[id].y] = narrow() ? p.tall : [p.x, p.y];
    canvas.cam = canvas.fit(narrow() && tall || view, {}, 3);
    canvas.render();
  };
  fit();
  addEventListener('resize', fit);
  play(canvas, rest);
  return canvas;
}
// The two extreme close-ups are scaled to their plate.
const macro = (el, base) => { const set = () => el.parentElement.style.setProperty('--macro', el.parentElement.clientWidth / base); set(); addEventListener('resize', set); };
const web = (page = '3000/dispatch') => ({ icon: 'i-globe', title: 'Dispatch', sub: `localhost:${page}`, acts: P.webActs, body: `<div class="web">${P.dispatch}</div>` });
const phone = (k) => ({ icon: 'i-phone', title: 'iPhone 17 Pro', sub: 'iOS 27', body: `<div class="sim" style="--k:${k}">${P.driver()}</div>` });

// Tile view as the app draws it: tmux's grid (the short last row stretches), flush cells at full size with one
// line between them, no wires, and the panes listed along the bottom. A phone takes a full height column on
// the right and the others tile beside it, in the order given. Returns at(p), 0 loose to 1 tiled.
// `loose` is the camera outside the grid; l, r and t keep the grid clear of the window's sides.
function tiler(canvas, ids, loose, { l = 0, r = 0, t = 0, zoom = () => 1 } = {}) {
  const root = canvas.root, pick = ({ x, y, w, h }) => ({ x, y, w, h });
  root.insertAdjacentHTML('beforeend', `<div class="tilebar" style="left:${l}px;right:${r}px"></div>`);
  const bar = root.lastChild;
  const side = ids.find((id) => canvas.panes[id].el.querySelector('.sim')), rest = ids.filter((id) => id !== side);
  let from;
  return (p) => {
    if (!from) {
      if (!p) return;
      from = Object.fromEntries(ids.map((id) => [id, pick(canvas.panes[id])]));
      bar.innerHTML = [...ids].sort((a, b) => canvas.panes[a].el.querySelector('.no').textContent - canvas.panes[b].el.querySelector('.no').textContent).map((id) => { const el = canvas.panes[id].el, at = (s) => el.querySelector(s); return `<span><em>${at('.no').textContent}</em><i class="${at('.st')?.className || 'st'}"></i>${at('.ttl').textContent}</span>`; }).join('') + '<i class="grow"></i><span>Grid</span>';
    }
    const W = root.clientWidth, H = root.clientHeight, z = zoom(W), cols = Math.ceil(Math.sqrt(rest.length)), rows = Math.ceil(rest.length / cols), tall = H - t - 32 * z;
    // As wide as the phone needs at that height.
    const sw = side ? Math.min(((tall / z - 60) * 432 / 904 + 20) * z, (W - l - r) * .45) : 0;
    bar.style.zoom = z; // the list is part of the window, so it shrinks with it
    canvas.cam = mixCam(loose(), { x: W / 2 / z, y: H / 2 / z, z }, p);
    const move = (id, x, y, w, h) => {
      const to = { x: x / z, y: y / z, w: w / z, h: h / z }, pane = canvas.panes[id];
      for (const k in to) pane[k] = lerp(from[id][k], to[k], p);
      sizePane(pane);
    };
    rest.forEach((id, i) => {
      const row = Math.floor(i / cols), w = (W - l - r - sw) / Math.min(cols, rest.length - row * cols), h = tall / rows;
      move(id, l + (i % cols) * w, t + row * h, w, h);
    });
    if (side) move(side, W - r - sw, t, sw, tall);
    root.classList.toggle('tiled', p > .4);
    canvas.render();
    if (!p) from = null;
  };
}

/* ---------- the orchestrator ---------- */
function orchestrator() {
  const box = $('#orchestrator .plate'), desk = $('.desk', box);
  const panes = { mail: { x: 650, y: -70, w: 560, h: 560, agent: 'claude', sub: 'receipt email' }, types: { x: 0, y: 0, w: 570, h: 560, agent: 'codex', sub: 'strict mode' }, flaky: { x: 90, y: 640, w: 578, h: 560, agent: 'codex', sub: 'refund test' },
    tests: { x: 760, y: 570, w: 420, h: 266, icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') }, phone: { x: 1290, y: -60, w: 380, h: 762, ...phone(.775) } };
  desk.innerHTML = `<div class="canvas"></div>${P.lights}${P.tabs([['canvas', 'i-canvas', 'Canvas'], ['compose.yml', 'f-toml', 'compose.yml']], 'canvas')}${P.chat('', 4)}${P.toolbar}`;
  const root = $('.canvas', desk), view = [-60, -130, 1790, 1390];
  const canvas = plate(root, { panes, wires: [['mail', 'phone'], ['flaky', 'tests']], view });
  const loose = () => canvas.fit(view, { l: 10, r: 296, t: 60, b: 60 }, 3);
  const tiles = tiler(canvas, ['types', 'mail', 'flaky', 'tests', 'phone'], loose, { l: 10, r: 10, t: 58, zoom: (W) => Math.min(1, W / 1300) }), grid = { p: 0 };
  // The orchestrator slides shut as the panes tile, so they get its width.
  const shut = (p) => { tiles(p); $('.orch', desk).style.translate = `${p * 320}px 0`; $('.tabs', desk).style.right = `${lerp(296, 10, p)}px`; };
  const place = () => { canvas.cam = loose(); canvas.render(); shut(grid.p); };
  // As tall as the first screen's window and three quarters as wide, with the prompts beside it. Drawn at
  // 1:1 where it fits, so it stays sharp.
  const size = () => {
    const f = frame(), small = innerWidth <= 900, w = small ? f.w : f.w * .75, s = small ? Math.max(w / 1280, .56) : Math.min(1, w / 1040), h = small ? 760 * s : f.h;
    Object.assign(box.style, { width: `${w}px`, height: `${h}px`, marginLeft: `${f.x - parseFloat(getComputedStyle(box.parentElement).paddingLeft)}px` });
    Object.assign(desk.style, { width: `${w / s}px`, height: `${h / s}px` });
    desk.style.setProperty('--s', s);
    place();
  };
  size();
  addEventListener('resize', size);

  const talk = $('.talk', desk), type = $('[data-type]', desk), orch = $('.orch', desk), send = $('.send', desk), count = $('.ctx span', desk), home = structuredClone(Object.fromEntries(Object.entries(canvas.panes).map(([k, { x, y, w, h }]) => [k, { x, y, w, h }])));
  const wire = canvas.wires['mail-phone'], extra = ['phone'];
  const show = (id, p) => { const e = canvas.panes[id].el; e.style.opacity = p; e.style.scale = .9 + .1 * p; e.style.visibility = p ? '' : 'hidden'; };
  const draw = (p) => { wire.path.style.strokeDasharray = `${p} 1`; wire.from.style.opacity = wire.to.style.opacity = p === 1 ? 1 : 0; };
  const pop = (id) => { count.textContent = `${+count.textContent.split(' ')[0] + 1} on canvas`; gsap.fromTo({ p: 0 }, { p: 0 }, { p: 1, duration: .6, ease: 'power3.out', onUpdate() { show(id, this.targets()[0].p); } }); };
  const reset = () => {
    gsap.set(desk, { '--z': 1 }); does.forEach((d) => d.classList.remove('on'));
    talk.innerHTML = ''; type.textContent = ''; root.style.backgroundColor = ''; count.textContent = '4 on canvas';
    extra.forEach((id) => show(id, 0)); draw(0);
    gsap.killTweensOf(grid); grid.p = 0; shut(0);
    for (const [id, p] of Object.entries(home)) { Object.assign(canvas.panes[id], p); sizePane(canvas.panes[id]); }
    place();
  };
  const tile = () => gsap.to(grid, { p: 1, delay: 1.6, duration: 1, ease: 'power3.inOut', onUpdate: () => shut(grid.p) }); // late enough to read the reply
  const lit = (id) => { for (const [k, p] of Object.entries(canvas.panes)) p.el.classList.toggle('lit', k === id); };
  const PROMPTS = [
    ['make the canvas a deep forest green', [P.did('Set the canvas color')], 'Done. It is saved in your settings.', () => { root.style.backgroundColor = '#17362a'; }],
    ['open an iPhone and wire it to Claude', [P.did('Opened iPhone 17 Pro'), P.did('Wired it to Claude Code')], 'Claude can now tap, type and look at it.', () => { pop('phone'); gsap.to({ p: 0 }, { p: 1, delay: .5, duration: .8, onUpdate() { draw(this.targets()[0].p); } }); }],
    ['how is everyone doing?', [], '<span class="who-list"><div><i class="st done"></i>Claude Code fixed the receipt email</div><div><i class="st work"></i>Codex is turning on strict mode</div><div><i class="st need"></i>Codex wants you to look at the refund fix</div></span>', () => ['mail', 'types', 'flaky', null].forEach((id, i) => gsap.delayedCall(i * .9, lit, [id]))],
    ['put everything in a grid', [P.did('Tiled 5 panes')], 'All in view. Say undo to get your mess back.', tile],
  ];
  const does = [...document.querySelectorAll('#orchestrator .does')]; // one for each prompt, in order
  const tl = gsap.timeline({ repeat: -1, defaults: { ease: 'power3.inOut' } });
  PROMPTS.forEach(([ask, did, say, act], i) => {
    const t = tl.duration(), typing = ask.length * .045;
    tl.addLabel(`p${i}`, t);
    if (!i) tl.call(reset, null, t);
    // Lean in on the box while the prompt is typed, then back out to watch the canvas answer.
    tl.call(() => { orch.classList.add('typing'); type.textContent = ''; }, null, t)
      .to(desk, { '--z': 1.6, duration: .8 }, t)
      .fromTo({ n: 0 }, { n: 0 }, { n: ask.length, duration: typing, ease: 'none', onUpdate() { type.textContent = ask.slice(0, Math.round(this.targets()[0].n)); } }, t + .6)
      .fromTo(send, { scale: 1 }, { scale: .82, duration: .1, repeat: 1, yoyo: true, ease: 'none' }, `>.25`)
      .call(() => { orch.classList.remove('typing'); type.textContent = ''; does[i].classList.add('on'); talk.insertAdjacentHTML('beforeend', `<p class="me">${ask}</p>`); while (talk.scrollHeight > talk.clientHeight && talk.childElementCount > 1) talk.firstChild.remove(); })
      .to(desk, { '--z': 1, duration: .8 }, '>.4')
      .call(() => { act(); talk.insertAdjacentHTML('beforeend', did.join('')); }, null, '>-.1')
      .call(() => { talk.insertAdjacentHTML('beforeend', `<div>${say}</div>`); while (talk.scrollHeight > talk.clientHeight && talk.childElementCount > 2) talk.firstChild.remove(); }, null, '>.8')
    tl.set({}, {}, tl.duration() + (i === PROMPTS.length - 1 ? 5 : 3.2));
  });
  if (calm) { tl.kill(); reset(); does.forEach((d) => d.classList.add('on')); show('phone', 1); draw(1); talk.innerHTML = `<p class="me">${PROMPTS[1][0]}</p>${PROMPTS[1][1].join('')}<div>${PROMPTS[1][2]}</div>`; return; }
  whileSeen(box, tl);
}

/* ---------- which agent needs you ---------- */
function status() {
  const box = $('#status .plate'), pill = $('.chips-big', box), tip = $('.tip', box);
  pill.innerHTML = P.chips(['work', 'work', 'work', '', 'done', ''], { 3: 'Claude Code' }, 4);
  macro(pill, 285);
  const chip = (n, s) => { pill.querySelector(`[data-chip="${n}"]`).className = `chip ${s}`; };
  const tl = gsap.timeline({ repeat: -1, repeatDelay: .5 });
  tl.call(() => { chip(1, 'work'); chip(2, 'work'); chip(3, 'work'); }, null, 0).set(tip, { opacity: 0 }, 0)
    .call(chip, [1, 'done'], 1.4).call(chip, [2, 'need'], 2.6)
    .fromTo(tip, { opacity: 0, y: 8, scale: .96 }, { opacity: 1, y: 0, scale: 1, duration: .35, ease: 'power3.out' }, 3.1).to(tip, { opacity: 0, y: 4, duration: .25 }, 9);
  if (calm) { chip(1, 'done'); chip(2, 'need'); tip.style.opacity = 1; return tl.kill(); }
  whileSeen(box, tl);
}

/* ---------- comment on a change ---------- */
function changes() {
  const box = $('#changes .plate'), at = $('[data-diff]', box);
  at.innerHTML = P.diff;
  macro(at, narrow() ? 620 : 900);
  const line = $('[data-at]', at), said = 'What if the card was already refunded? Check that first.';
  line.insertAdjacentHTML('afterend', `<div class="hold"><div class="card"><p><span></span><i class="caret"></i></p><div class="cf"><span class="grow"></span><span class="btn">Cancel</span><span class="btn solid" data-save>Add comment</span></div></div></div>`);
  const hold = $('.hold', at), words = $('span', hold), bar = $('.sendbar', box);
  bar.innerHTML = `<span><b>1</b> comment</span><span class="btn solid">${P.icon('i-claude', 'mark')}Send to Claude Code</span>`;
  const tl = gsap.timeline({ repeat: -1, repeatDelay: .6 });
  tl.set(bar, { opacity: 0, y: 12 }, 0).set(hold, { height: 0 }, 0).to(line, { '--hit': 1, duration: .3 }, .7).to(hold, { height: 'auto', duration: .5, ease: 'power3.out' }, 1)
    .fromTo({ n: 0 }, { n: 0 }, { n: said.length, duration: 2.4, ease: 'none', onUpdate() { words.textContent = said.slice(0, Math.round(this.targets()[0].n)); } }, 1.5)
    .to($('[data-save]', at), { scale: .94, duration: .1, repeat: 1, yoyo: true }, 4.3).to(bar, { opacity: 1, y: 0, duration: .4, ease: 'power3.out' }, 4.6)
    .to($('.btn', bar), { scale: .95, duration: .1, repeat: 1, yoyo: true }, 7).to(bar, { opacity: 0, y: -10, duration: .3 }, 7.4).to(hold, { height: 0, duration: .4, ease: 'power3.inOut' }, 7.4).to(line, { '--hit': 0, duration: .3 }, 7.6);
  if (calm) { words.textContent = said; tl.kill(); return gsap.set(bar, { opacity: 1 }); }
  whileSeen(box, tl);
}

/* ---------- a plan opens as a page ---------- */
function plan() {
  const box = $('#plan .plate'), key = $('.keycaps', box);
  const canvas = plate(box, { panes: { plan: { x: 0, y: 50, w: 600, h: 620, tall: [0, 0], agent: 'claude', sub: 'partial refunds' }, page: { x: 760, y: 0, w: 640, h: 660, tall: [0, 720], icon: 'f-md', title: 'partial-refunds.md', sub: 'plan', body: P.plan + P.comment('Also refuse it after 90 days.', 'claude') } }, wires: [['plan', 'page']], view: [-50, -40, 1500, 790], tall: [-20, -20, 680, 1460], drive: { plan: 1 } });
  const self = $('.tui', box).tui, { el } = canvas.panes.page, w = canvas.wires['plan-page'], mark = $('[data-mark]', el), card = $('.cm', el), ask = self.when(/\.md$/), end = ask + 11;
  const at = (t) => {
    self.seek(Math.min(t, ask + 5));
    const open = step(t, ask + 1.9, ask + 2.5), say = step(t, ask + 4.2, ask + 4.6) * (1 - step(t, ask + 7.6, ask + 7.9));
    key.style.opacity = step(t, ask + .8, ask + 1.1) * (1 - step(t, ask + 2.8, ask + 3.2));
    key.classList.toggle('down', t > ask + 1.5 && t < ask + 1.9);
    el.style.opacity = open; el.style.scale = .94 + .06 * open;
    w.path.style.strokeDasharray = `${open} 1`; w.from.style.opacity = w.to.style.opacity = open === 1 ? 1 : 0;
    mark.style.setProperty('--m', `${step(t, ask + 3.4, ask + 4.1) * 100}%`);
    card.style.opacity = say; card.style.top = `${mark.offsetTop + 44}px`; card.style.right = '26px';
    canvas.send('plan-page', t > ask + 7.5 && t < ask + 8.6 ? 1 - step(t, ask + 7.5, ask + 8.6) : null);
  };
  if (calm) return at(ask + 6);
  const o = { t: 0 };
  at(0);
  whileSeen(box, gsap.fromTo(o, { t: 0 }, { t: end, duration: end, ease: 'none', repeat: -1, onUpdate: () => at(o.t) }));
}

/* ---------- a plain grid ---------- */
let flip = () => {};
function grid() {
  const box = $('#grid .plate'), key = $('.keycaps', box);
  const panes = { images: { x: -30, y: 20, w: 544, h: 520, agent: 'claude', sub: 'photos' }, web: { x: 420, y: -60, w: 760, h: 560, ...web() }, phone: { x: 1290, y: 0, w: 340, h: 670, ...phone(.67) }, compose: { x: 1560, y: -80, w: 620, h: 330, icon: 'i-term', title: 'docker compose', sub: '4 services', st: 'work', body: P.logBody('compose') },
    note: { x: 250, y: 610, w: 360, h: 380, icon: 'i-note', title: 'Release notes', body: P.noteBody }, copy: { x: 700, y: 560, w: 544, h: 480, agent: 'codex', sub: 'Portuguese' }, linear: { x: 1180, y: 740, w: 520, h: 420, icon: 'i-check', title: 'My issues', sub: 'Linear, your mod', body: P.issues }, file: { x: 1640, y: 330, w: 500, h: 470, icon: 'f-ts', title: 'search.ts', sub: 'services/api', body: P.file('search.ts') } };
  const view = [-90, -110, 2320, 1220], canvas = plate(box, { panes, view }), o = { p: 0 };
  const tiles = tiler(canvas, Object.keys(panes), () => canvas.fit(view, {}, 3), { zoom: (W) => Math.min(1, W / 1800) }), at = () => tiles(o.p);
  addEventListener('resize', at);
  let on = false, next = 0, seen = false;
  flip = (own) => {
    on = !on;
    key.classList.add('down');
    gsap.delayedCall(.25, () => key.classList.remove('down'));
    gsap.to(o, { p: +on, duration: calm ? 0 : .9, ease: 'power3.inOut', onUpdate: at });
    next?.kill?.();
    if (!own && !calm) next = gsap.delayedCall(3.6, () => seen && flip());
  };
  if (calm) return flip(true);
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; next?.kill?.(); if (seen) next = gsap.delayedCall(1.4, flip); }, { threshold: .35 }).observe(box);
  box.addEventListener('click', () => flip(true));
}

/* ---------- the keyboard ---------- */
const ROWS = ['` 1 2 3 4 5 6 7 8 9 0 - = delete:1.5', 'tab:1.5 Q W E R T Y U I O P [ ] \\', 'caps:1.75 A S D F G H J K L ; \' return:1.75', 'shift:2.25 Z X C V B N M , . / shift:2.25', 'fn ⌃ ⌥ ⌘:1.25 space:5 ⌘:1.25 ⌥ ← ↕ →'];
const CUTS = [['⌘ K', 'find anything'], ['⌘ shift G', 'put your panes in a grid'], ['⌘ shift F', 'fit everything in view'], ['⌘ shift O', 'open the orchestrator'], ['⌃ tab', 'go to the next pane'], ['⌘ shift space', 'dictate instead of typing'], ['⌘ D', 'split a terminal'], ['⌘ ,', 'open settings'], ['⌘ /', 'see every shortcut']];
const FACE = { shift: '⇧', tab: '⇥', space: 'space', delete: '⌫', return: '⏎', caps: '⇪' };
function keyboard() {
  const box = $('#shortcuts'), board = $('.board', box), name = $('.cut', box);
  board.innerHTML = ROWS.map((r) => `<div>${r.split(' ').map((k) => { const [id, w = 1] = k.split(':'); return `<kbd data-k="${id.replace(/["\\]/g, '')}" style="--w:${w}">${id === 'space' ? '' : FACE[id] || id}</kbd>`; }).join('')}</div>`).join('');
  const keys = [...board.querySelectorAll('kbd')];
  const press = (list) => { const left = [...list]; for (const k of keys) { const i = left.indexOf(k.dataset.k); k.classList.toggle('on', i >= 0); if (i >= 0) left.splice(i, 1); } };
  let i = 0, held = false;
  const show = (n) => { const [c, what] = CUTS[i = (n + CUTS.length) % CUTS.length]; press(c.split(' ')); name.innerHTML = `<span class="caps">${c.split(' ').map((k) => `<kbd>${FACE[k] || k}</kbd>`).join('')}</span>${what}`; };
  show(0);
  if (!calm) { const tl = gsap.timeline({ repeat: -1 }); tl.call(() => held || show(i + 1), null, 2.2); whileSeen(box, tl); }
  // Your own keys light up too, while the keyboard is on screen.
  let seen = false;
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; }).observe(box);
  const real = { Meta: '⌘', Control: '⌃', Alt: '⌥', Shift: 'shift', ' ': 'space', Tab: 'tab', Enter: 'return', Backspace: 'delete' }, down = new Set();
  const free = () => { if (held) { held = false; down.clear(); show(i); } };
  addEventListener('keydown', (e) => { if (!seen) return; held = true; down.add(real[e.key] || e.key.toUpperCase()); press(down); });
  addEventListener('keyup', free);
  addEventListener('blur', free);
}

export function sections() {
  orchestrator(); status(); changes(); plan(); grid(); keyboard();
}
