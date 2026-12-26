// The sections under the long canvas. Each plate is a small canvas with its own agents, playing only on screen.
import { Canvas, lerp } from './canvas.js';
import { play, step, clamp } from './scenes.js';
import { calm } from './tui.js';
import * as P from './parts.js';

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
const macro = (el, base) => { const set = () => el.style.setProperty('--macro', el.parentElement.clientWidth / base); set(); addEventListener('resize', set); };
const web = (page = '3000/dispatch') => ({ icon: 'i-globe', title: 'Dispatch', sub: `localhost:${page}`, acts: P.webActs, body: `<div class="web">${P.dispatch}</div>` });
const phone = (k) => ({ icon: 'i-phone', title: 'iPhone 17 Pro', sub: 'iOS 27', body: `<div class="sim" style="--k:${k}">${P.driver()}</div>` });

/* ---------- the orchestrator ---------- */
function orchestrator() {
  const box = $('#orchestrator .plate'), desk = $('.desk', box);
  const panes = { mail: { x: 650, y: -70, w: 560, h: 560, agent: 'claude', sub: 'receipt email' }, types: { x: 0, y: 0, w: 570, h: 560, agent: 'codex', sub: 'strict mode' }, flaky: { x: 90, y: 640, w: 578, h: 560, agent: 'codex', sub: 'refund test' },
    tests: { x: 760, y: 570, w: 420, h: 266, icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') }, phone: { x: 1290, y: -60, w: 380, h: 762, ...phone(.775) },
    changes: { x: 740, y: 760, w: 660, h: 440, icon: 'i-diff', title: 'Changes', sub: 'Codex, refund test', body: `<div style="padding:0 10px">${P.diff}</div>` } };
  desk.innerHTML = `<div class="canvas"></div>${P.lights}${P.tabs([['canvas', 'i-canvas', 'Canvas'], ['compose.yml', 'f-toml', 'compose.yml']], 'canvas')}${P.chat('', 4)}${P.toolbar}`;
  const root = $('.canvas', desk), view = [-60, -130, 1790, 1390];
  const canvas = plate(root, { panes, wires: [['mail', 'phone'], ['flaky', 'tests']], view });
  const place = () => { canvas.cam = canvas.fit(view, { l: 10, r: 296, t: 60, b: 60 }, 3); canvas.render(); };
  const size = () => { const s = Math.max(box.clientWidth / 1280, .56); desk.style.setProperty('--s', s); box.style.height = `${760 * s}px`; place(); };
  size();
  addEventListener('resize', size);

  const talk = $('.talk', desk), type = $('[data-type]', desk), orch = $('.orch', desk), send = $('.send', desk), count = $('.ctx span', desk), home = structuredClone(Object.fromEntries(Object.entries(canvas.panes).map(([k, { x, y, w, h }]) => [k, { x, y, w, h }])));
  const wire = canvas.wires['mail-phone'], extra = ['phone', 'changes'];
  const show = (id, p) => { const e = canvas.panes[id].el; e.style.opacity = p; e.style.scale = .9 + .1 * p; e.style.visibility = p ? '' : 'hidden'; };
  const draw = (p) => { wire.path.style.strokeDasharray = `${p} 1`; wire.from.style.opacity = wire.to.style.opacity = p === 1 ? 1 : 0; };
  const pop = (id) => { count.textContent = `${+count.textContent.split(' ')[0] + 1} on canvas`; gsap.fromTo({ p: 0 }, { p: 0 }, { p: 1, duration: .6, ease: 'power3.out', onUpdate() { show(id, this.targets()[0].p); } }); };
  const reset = () => {
    talk.innerHTML = ''; type.textContent = ''; root.style.backgroundColor = ''; count.textContent = '4 on canvas';
    extra.forEach((id) => show(id, 0)); draw(0);
    for (const [id, p] of Object.entries(home)) { Object.assign(canvas.panes[id], p); size1(id); }
    canvas.render();
  };
  const size1 = (id) => { const p = canvas.panes[id]; Object.assign(p.el.style, { width: `${p.w}px`, height: `${p.h}px` }); if (id === 'phone') $('.sim', p.el).style.setProperty('--k', (p.h - 60) / 904); };
  const tile = () => {
    const from = structuredClone(Object.fromEntries(Object.entries(canvas.panes).map(([k, { x, y, w, h }]) => [k, { x, y, w, h }]))), ids = ['mail', 'types', 'phone', 'flaky', 'tests', 'changes'];
    gsap.to({ p: 0 }, { p: 1, duration: calm ? 0 : 1, ease: 'power3.inOut', onUpdate() {
      const { p } = this.targets()[0];
      ids.forEach((id, i) => { const to = { x: -50 + (i % 3) * 594, y: -110 + (i > 2) * 684, w: 578, h: 668 }; for (const k in to) canvas.panes[id][k] = lerp(from[id][k], to[k], p); size1(id); });
      canvas.render();
    } });
  };
  const lit = (id) => { for (const [k, p] of Object.entries(canvas.panes)) p.el.classList.toggle('lit', k === id); };
  const PROMPTS = [
    ['make the canvas a deep forest green', [P.did('Set the canvas color')], 'Done. It is saved in your settings.', () => { root.style.backgroundColor = '#17362a'; }],
    ['open an iPhone and wire it to Claude', [P.did('Opened iPhone 17 Pro'), P.did('Wired it to Claude Code')], 'Claude can now tap, type and look at it.', () => { pop('phone'); gsap.to({ p: 0 }, { p: 1, delay: .5, duration: .8, onUpdate() { draw(this.targets()[0].p); } }); }],
    ['how is everyone doing?', [], '<span class="who-list"><div><i class="st done"></i>Claude Code fixed the receipt email</div><div><i class="st work"></i>Codex is turning on strict mode</div><div><i class="st need"></i>Codex wants you to look at the refund fix</div></span>', () => ['mail', 'types', 'flaky', null].forEach((id, i) => gsap.delayedCall(i * .9, lit, [id]))],
    ['show me what Codex changed', [P.did('Opened the changes')], 'One file. The refund and the payment now happen together or not at all.', () => { canvas.panes.changes.el.style.zIndex = 3; pop('changes'); }],
    ['put everything in a grid', [P.did('Tiled 6 panes')], 'All in view. Say undo to get your mess back.', tile],
  ];
  const ticks = $('#orchestrator .ticks');
  ticks.innerHTML = PROMPTS.map(([q], i) => `<button type="button" aria-label="${q}" data-i="${i}"><i></i></button>`).join('');
  const tl = gsap.timeline({ repeat: -1, defaults: { ease: 'power3.inOut' } });
  PROMPTS.forEach(([ask, did, say, act], i) => {
    const t = tl.duration(), typing = ask.length * .045;
    tl.addLabel(`p${i}`, t);
    if (!i) tl.call(reset, null, t);
    tl.call(() => { orch.classList.add('typing'); type.textContent = ''; }, null, t)
      .fromTo(desk, { '--z': i ? 1 : 2.5 }, { '--z': 2.5, duration: i ? 1.1 : .01, immediateRender: !i }, t)
      .fromTo({ n: 0 }, { n: 0 }, { n: ask.length, duration: typing, ease: 'none', onUpdate() { type.textContent = ask.slice(0, Math.round(this.targets()[0].n)); } }, t + (i ? 1.1 : .6))
      .fromTo(send, { scale: 1 }, { scale: .82, duration: .1, repeat: 1, yoyo: true, ease: 'none' }, `>.25`)
      .call(() => { orch.classList.remove('typing'); type.textContent = ''; talk.insertAdjacentHTML('beforeend', `<p class="me">${ask}</p>`); while (talk.scrollHeight > talk.clientHeight && talk.childElementCount > 1) talk.firstChild.remove(); })
      .to(desk, { '--z': 1, duration: 1.3 }, '>-.05')
      .call(() => { act(); talk.insertAdjacentHTML('beforeend', did.join('')); }, null, '>-.35')
      .call(() => { talk.insertAdjacentHTML('beforeend', `<div>${say}</div>`); while (talk.scrollHeight > talk.clientHeight && talk.childElementCount > 2) talk.firstChild.remove(); }, null, '>.8')
      .fromTo(ticks.children[i].firstChild, { scaleX: 0 }, { scaleX: 1, ease: 'none', duration: 1 }, t);
    const end = tl.duration() + 3.2;
    tl.getChildren().at(-1).duration(end - t);
    tl.set({}, {}, end);
  });
  if (calm) { tl.kill(); reset(); show('phone', 1); draw(1); talk.innerHTML = `<p class="me">${PROMPTS[1][0]}</p>${PROMPTS[1][1].join('')}<div>${PROMPTS[1][2]}</div>`; desk.style.setProperty('--z', 1); return; }
  whileSeen(box, tl);
}

/* ---------- agents using the app like a person ---------- */
function testing() {
  const [a, b] = document.querySelectorAll('#testing .plate');
  plate(a, { panes: { tester: { x: 0, y: 40, w: 600, h: 679, tall: [0, 800], agent: 'claude', sub: 'testing the delivery flow' }, phone: { x: 760, y: 0, w: 400, h: 764, tall: [100, 0], ...phone(.775) } }, wires: [['tester', 'phone']], view: [-60, -40, 1280, 844], tall: [-20, -20, 640, 1150] });
  plate(b, { panes: { web: { x: 0, y: 0, w: 900, h: 680, tall: [0, 0], ...web() }, webtester: { x: 1010, y: 60, w: 560, h: 600, tall: [170, 740], agent: 'codex', sub: 'checking small screens' } }, wires: [['webtester', 'web']], view: [-40, -40, 1650, 760], tall: [-20, -20, 940, 1100] });
}

/* ---------- which agent needs you ---------- */
function status() {
  const box = $('#status .plate'), pill = $('.chips-big', box), tip = $('.tip', box);
  pill.innerHTML = P.chips(['work', 'work', 'work']);
  macro(pill, 158);
  const chip = (n, s) => { pill.querySelector(`[data-chip="${n}"]`).className = `chip ${s}`; };
  const tl = gsap.timeline({ repeat: -1, repeatDelay: .5 });
  tl.call(() => { chip(1, 'work'); chip(2, 'work'); chip(3, 'work'); }, null, 0).set(tip, { opacity: 0 }, 0)
    .call(chip, [1, 'done'], 1.4).call(chip, [2, 'need'], 2.6)
    .fromTo(tip, { opacity: 0, y: 8, scale: .96 }, { opacity: 1, y: 0, scale: 1, duration: .35, ease: 'power3.out' }, 3.1).to(tip, { opacity: 0, y: 4, duration: .25 }, 9);
  if (calm) { chip(1, 'done'); chip(2, 'need'); tip.style.opacity = 1; return tl.kill(); }
  whileSeen(box, tl);
}

/* ---------- two agents on one wire ---------- */
const wiring = () => plate($('#wiring .plate'), { panes: { writer: { x: 0, y: 0, w: 578, h: 642, tall: [0, 0], agent: 'claude', sub: 'login limit' }, reviewer: { x: 800, y: 70, w: 578, h: 642, tall: [60, 760], agent: 'codex', sub: 'review' } }, wires: [['writer', 'reviewer']], view: [-50, -40, 1480, 790], tall: [-20, -20, 680, 1440], drive: { reviewer: 1 } });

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
    note: { x: 250, y: 610, w: 360, h: 380, icon: 'i-note', title: 'Release notes', body: P.noteBody }, copy: { x: 700, y: 560, w: 544, h: 480, agent: 'codex', sub: 'Portuguese' }, dials: { x: 1180, y: 740, w: 520, h: 330, icon: 'i-gauge', title: 'dials', sub: 'your mod', body: P.dials }, file: { x: 1640, y: 330, w: 500, h: 470, icon: 'f-ts', title: 'search.ts', sub: 'services/api', body: P.file('search.ts') } };
  const canvas = plate(box, { panes, view: [-90, -110, 2320, 1220] }), ids = Object.keys(panes), o = { p: 0 };
  const at = () => {
    ids.forEach((id, i) => {
      const from = panes[id], to = { x: -70 + (i % 4) * 572, y: -90 + (i > 3) * 594, w: 558, h: 580 }, p = canvas.panes[id];
      for (const k in to) p[k] = lerp(from[k], to[k], o.p);
      Object.assign(p.el.style, { width: `${p.w}px`, height: `${p.h}px` });
      if (id === 'phone') $('.sim', p.el).style.setProperty('--k', (p.h - 60) / 904);
    });
    canvas.render();
  };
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
  orchestrator(); status(); testing(); wiring(); changes(); plan(); grid(); keyboard();
}
