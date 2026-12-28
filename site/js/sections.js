// The sections under the long canvas. Each plate is a small canvas with its own agents, playing only on screen.
import { Canvas, lerp, mixCam } from './canvas.js';
import { play, sizePane, step, clamp } from './scenes.js';
import { REMARKS } from './content.js';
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
// The close-ups are drawn in app pixels and scaled so that `base` of them fill the plate's width.
const macro = (el, base) => { const set = () => el.parentElement.style.setProperty('--macro', el.parentElement.clientWidth / base); set(); addEventListener('resize', set); };
const web = (page = '3000/dispatch') => ({ icon: 'i-globe', title: 'Dispatch', sub: `localhost:${page}`, acts: P.webActs, body: `<div class="web">${P.dispatch}</div>` });
const phone = (k) => ({ icon: 'i-phone', title: 'iPhone 17 Pro', sub: 'iOS 27', body: `<div class="sim" style="--k:${k}">${P.driver()}</div>` });

// Tile view as the app draws it: tmux's grid (the short last row stretches), flush cells at full size with one
// line between them and no wires. A phone takes a full height column on
// the right and the others tile beside it, in the order given. Returns at(p), 0 loose to 1 tiled.
// `loose` is the camera outside the grid; l, r and t keep the grid clear of the window's sides.
function tiler(canvas, ids, loose, { l = 0, r = 0, t = 0, zoom = () => 1, columns } = {}) {
  const root = canvas.root, pick = ({ x, y, w, h }) => ({ x, y, w, h });
  const side = ids.find((id) => canvas.panes[id].el.querySelector('.sim')), rest = ids.filter((id) => id !== side);
  let from;
  return (p) => {
    if (!from) {
      if (!p) return;
      from = Object.fromEntries(ids.map((id) => [id, pick(canvas.panes[id])]));
    }
    const W = root.clientWidth, H = root.clientHeight, z = zoom(W), cols = columns?.() ?? Math.ceil(Math.sqrt(rest.length)), rows = Math.ceil(rest.length / cols), tall = H - t;
    // As wide as the phone needs at that height.
    const sw = side ? Math.min(((tall / z - 60) * 432 / 904 + 20) * z, (W - l - r) * .45) : 0;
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
// A cutting mat under the panes: a grid of big squares, 25 small ones in each. It is drawn in the world, so it
// pans and zooms with the canvas.
const MAT = (() => {
  const [l, t, r, b] = [-2400, -1800, 4200, 3200];
  const lines = (gap) => { let d = ''; for (let x = l; x <= r; x += gap) d += `M${x} ${t}V${b}`; for (let y = t; y <= b; y += gap) d += `M${l} ${y}H${r}`; return d; };
  return `<svg class="mat" aria-hidden="true" viewBox="${l} ${t} ${r - l} ${b - t}" style="left:${l}px;top:${t}px;width:${r - l}px;height:${b - t}px"><path class="fine" d="${lines(40)}"/><path class="bold" d="${lines(200)}"/></svg>`;
})();
function orchestrator() {
  const box = $('#orchestrator .plate'), desk = $('.desk', box);
  const panes = { mail: { x: 650, y: -70, w: 560, h: 560, agent: 'claude', sub: 'receipt email' }, dark: { x: 0, y: 0, w: 570, h: 560, agent: 'codex', sub: 'dark mode' }, flaky: { x: 90, y: 640, w: 578, h: 560, agent: 'codex', sub: 'refund test' },
    tests: { x: 760, y: 570, w: 420, h: 266, icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') }, phone: { x: 1290, y: -60, w: 380, h: 762, ...phone(.775) } };
  desk.innerHTML = `<div class="canvas"></div>${P.lights}${P.tabs([['canvas', 'i-canvas', 'Canvas'], ['compose.yml', 'f-toml', 'compose.yml']], 'canvas')}${P.chat('', 5)}${P.toolbar}`;
  const root = $('.canvas', desk), session = (id) => $(`[data-id="${id}"] .tui`, desk).tui, view = [-60, -130, 1790, 1390];
  const canvas = plate(root, { panes, wires: [['mail', 'phone'], ['flaky', 'tests']], view });
  $('.world', root).insertAdjacentHTML('afterbegin', MAT);
  const loose = () => canvas.fit(view, { l: 10, r: 296, t: 60, b: 60 }, 3);
  const tiles = tiler(canvas, ['mail', 'dark', 'flaky', 'tests', 'phone'], loose, { l: 10, r: 10, t: 58, zoom: (W) => Math.min(1, W / 1300) }), grid = { p: 0 };
  // The orchestrator slides shut as the panes tile, so they get its width.
  const shut = (p) => { tiles(p); $('.orch', desk).style.translate = `${p * 320}px 0`; $('.tabs', desk).style.right = `${lerp(296, 10, p)}px`; };
  const place = () => { canvas.cam = loose(); canvas.render(); shut(grid.p); };
  // As tall as the first screen's window and three quarters as wide, with the prompts beside it. Drawn at
  // 1:1 where it fits, so it stays sharp.
  const size = () => {
    const f = frame(), small = innerWidth <= 900, w = small ? f.w : f.w * .75, s = small ? Math.max(w / 1280, .56) : Math.min(1, w / 1040), h = small ? 760 * s : f.h;
    Object.assign(box.style, { width: `${w}px`, height: `${h}px`, marginLeft: `${f.x - parseFloat(getComputedStyle(box.parentElement).paddingLeft)}px` });
    box.parentElement.style.setProperty('--shot', `${h}px`); // the words beside it are sized to fit its height
    Object.assign(desk.style, { width: `${w / s}px`, height: `${h / s}px` });
    desk.style.setProperty('--s', s);
    place();
  };
  size();
  addEventListener('resize', size);

  const talk = $('.talk', desk), type = $('[data-type]', desk), orch = $('.orch', desk), send = $('.send', desk), home = structuredClone(Object.fromEntries(Object.entries(canvas.panes).map(([k, { x, y, w, h }]) => [k, { x, y, w, h }])));
  const reset = () => {
    talk.innerHTML = `<p class="me">add dark mode to the driver app</p>${P.did('Started Codex')}<p>Codex is on it. The colours in the map go first.</p>`; type.textContent = ''; root.classList.remove('matted');
    gsap.killTweensOf(grid); grid.p = 0; shut(0);
    for (const [id, p] of Object.entries(home)) { Object.assign(canvas.panes[id], p); sizePane(canvas.panes[id]); }
    place();
  };
  const tile = () => gsap.to(grid, { p: 1, delay: .9, duration: 1, ease: 'power3.inOut', onUpdate: () => shut(grid.p) }); // late enough to read the reply
  // The answer arrives a word at a time, pills whole.
  const speak = (html) => {
    talk.insertAdjacentHTML('beforeend', `<p>${html}</p>`);
    const p = talk.lastChild;
    for (const t of [...p.childNodes]) if (t.nodeType === 3) t.replaceWith(...t.data.split(/(?<=\s)/).map((w) => Object.assign(document.createElement('span'), { textContent: w })));
    gsap.fromTo(p.childNodes, { opacity: 0 }, { opacity: 1, duration: .25, stagger: .045 });
    trim(2);
  };
  const trim = (keep) => { while (talk.scrollHeight > talk.clientHeight && talk.childElementCount > keep) talk.firstChild.remove(); };
  const lit = (id) => { for (const [k, p] of Object.entries(canvas.panes)) p.el.classList.toggle('lit', k === id); };
  const mail = P.mention(1, 'claude', 'receipt email'), dark = P.mention(2, 'codex', 'dark mode'), refund = P.mention(3, 'codex', 'refund test');
  const PROMPTS = [
    ['make the canvas look like a green cutting mat', [P.did('Restyled the canvas')], 'Done. It is saved in your settings.', () => root.classList.add('matted')],
    // The refund agent is put at its question first, so the answer is true.
    ['how is everyone doing?', [], `Good. ${mail} has the totals lining up in Outlook and is on to Gmail. ${dark} only has the map left. ${refund} is waiting for you, it wants to run on staging.`, () => { const s = session('flaky'); s.seek(s.when(/env staging/)); ['mail', 'dark', 'flaky', null].forEach((id, i) => gsap.delayedCall(.9 + i * 1.1, lit, [id])); }, 2.4],
    ['put everything in a grid', [P.did('Tiled 5 panes')], 'All in view. Say undo to get your mess back.', tile, 2],
  ];
  const tl = gsap.timeline({ repeat: -1, defaults: { ease: 'power3.inOut' } });
  PROMPTS.forEach(([ask, did, say, act, more = 0], i) => {
    const t = tl.duration(), typing = ask.length * (i ? .032 : .055), lead = i ? .3 : 1.1;
    tl.addLabel(`p${i}`, t);
    if (!i) tl.call(reset, null, t);
    tl.call(() => { orch.classList.add('typing'); type.textContent = ''; }, null, t)
      .fromTo({ n: 0 }, { n: 0 }, { n: ask.length, duration: typing, ease: 'none', onUpdate() { type.textContent = ask.slice(0, Math.round(this.targets()[0].n)); } }, t + lead)
      .fromTo(send, { scale: 1 }, { scale: .82, duration: .1, repeat: 1, yoyo: true, ease: 'none' }, `>.25`)
      .call(() => { orch.classList.remove('typing'); type.textContent = ''; talk.insertAdjacentHTML('beforeend', `<p class="me">${ask}</p>`); trim(1); })
      .call(() => { act(); talk.insertAdjacentHTML('beforeend', did.join('')); }, null, '>.4')
      .call(speak, [say], '>.5');
    // Close on the composer while the first request is typed, so it is clear where you ask.
    if (!i) tl.fromTo(desk, { '--zoom': 1 }, { '--zoom': 2.1, duration: .9 }, t).to(desk, { '--zoom': 1, duration: .9 }, t + lead + typing + .7);
    tl.set({}, {}, tl.duration() + 2 + more);
  });
  if (calm) { tl.kill(); reset(); root.classList.add('matted'); talk.innerHTML = PROMPTS.slice(0, 2).map(([ask, did, say]) => `<p class="me">${ask}</p>${did.join('')}<p>${say}</p>`).join(''); return trim(1); }
  whileSeen(box, tl);
}

/* ---------- which agent needs you ---------- */
// The lower half of the window, very close. Agent 2 starts asking, the pointer goes to its number and the tooltip
// says what it wants. The pane in view is another agent, which carries on.
function status() {
  const box = $('#status .plate'), app = $('.app', box);
  app.innerHTML = `<div class="canvas"></div>${P.side}${P.chips(['work', 'work', 'work', 'work', 'work', ''], { 3: 'Codex' }, 4)}<div class="tip"><b>Codex needs you</b><span>Can I run the migration on staging?</span><i></i></div>${P.pointer}`;
  plate($('.canvas', app), { panes: { copy: { x: 200, y: 0, w: 560, h: 480, n: 4, agent: 'codex', sub: 'Portuguese', st: 'work' } }, view: [-54, -96, 882, 645] });
  macro(app, narrow() ? 380 : 440);
  const tip = $('.tip', app), ptr = $('.ptr', app), chip = $('[data-chip="2"]', app);
  const at = chip.parentElement.offsetLeft + chip.offsetLeft + chip.offsetWidth / 2, y = chip.parentElement.offsetTop + chip.offsetTop + chip.offsetHeight / 2, left = Math.max(208, at - 44);
  // The box keeps inside the picture, the snout keeps on the number.
  tip.style.left = `${left}px`; tip.style.setProperty('--at', `${at - left}px`);
  const need = (on) => { chip.classList.toggle('need', on); chip.classList.toggle('work', !on); }, over = (on) => chip.classList.toggle('over', on);
  if (calm) { need(true); over(true); gsap.set(ptr, { x: at + 1, y: y + 5, opacity: 1 }); return gsap.set(tip, { opacity: 1 }); }
  whileSeen(box, gsap.timeline({ repeat: -1 })
    .call(() => { need(false); over(false); }, null, 0).set(ptr, { x: at + 210, y: y - 150, opacity: 0 }, 0).set(tip, { opacity: 0, y: 6, scale: .97 }, 0)
    .call(need, [true], 1).to(ptr, { opacity: 1, duration: .25 }, 1.3).to(ptr, { x: at + 1, y: y + 5, duration: .9, ease: 'power3.inOut' }, 1.4)
    .call(over, [true], 2.15).to(tip, { opacity: 1, y: 0, scale: 1, duration: .25, ease: 'power3.out' }, 2.35)
    .to(ptr, { x: at + 170, y: y - 190, duration: .9, ease: 'power3.inOut' }, 6.2).call(over, [false], 6.45).to(tip, { opacity: 0, y: 6, duration: .18 }, 6.5)
    .to(ptr, { opacity: 0, duration: .25 }, 6.95).call(need, [false], 7.4).set({}, {}, 8.4));
}

/* ---------- comment on a change ---------- */
// Two comments, saved up one by one, go to the agent together; it answers in the same lines.
function changes() {
  const box = $('#changes .plate'), at = $('[data-diff]', box), bar = $('.sendbar', box);
  at.innerHTML = P.diff;
  macro(at, narrow() ? 440 : 520);
  const late = $('[data-late]', at), lines = REMARKS.map((r, i) => $(`[data-at="${i}"]`, at)), first = lines[0].lastElementChild.innerHTML;
  const holds = REMARKS.map(([, said], i) => {
    lines[i].insertAdjacentHTML('beforeend', '<i class="pin-no"></i>');
    lines[i].lastElementChild.textContent = i + 1;
    lines[i].insertAdjacentHTML('afterend', '<div class="hold"><div class="card"><p><span></span><i class="caret"></i></p><div class="cf"><span class="grow"></span><span class="btn">Cancel</span><span class="btn solid" data-save>Add comment</span></div></div></div>');
    return lines[i].nextElementSibling;
  });
  const claude = P.icon('i-claude', 'mark');
  const count = (n) => { bar.innerHTML = `<span><b>${n}</b> comment${n > 1 ? 's' : ''}</span><span class="btn solid">${claude}Send to Claude Code</span>`; };
  const answer = (on) => { late.style.height = on ? '' : 0; lines[0].children[3].innerHTML = on ? P.code(REMARKS[0][2]) : first; for (const l of [lines[0], late]) l.classList.toggle('fixed', on); };
  const tl = gsap.timeline({ repeat: -1, repeatDelay: .4 }), pins = lines.map((l) => $('.pin-no', l));
  tl.call(() => { count(1); answer(false); }, null, 0).set(bar, { opacity: 0, x: 16 }, 0).set(holds, { height: 0 }, 0).set(pins, { scale: 0 }, 0);
  REMARKS.forEach(([, said], i) => {
    const t = .7 + i * 4.3, words = $('span', holds[i]);
    tl.to(lines[i], { '--hit': 1, duration: .25 }, t).to(holds[i], { height: 'auto', duration: .45, ease: 'power3.out' }, t + .15)
      .fromTo({ n: 0 }, { n: 0 }, { n: said.length, duration: 1.7, ease: 'none', onUpdate() { words.textContent = said.slice(0, Math.round(this.targets()[0].n)); } }, t + .55)
      .to($('[data-save]', holds[i]), { scale: .94, duration: .1, repeat: 1, yoyo: true }, t + 2.6)
      .to(holds[i], { height: 0, duration: .4, ease: 'power3.inOut' }, t + 2.85).to(pins[i], { scale: 1, duration: .35, ease: 'back.out(2)' }, t + 3).to(lines[i], { '--hit': 0, duration: .3 }, t + 3)
      .call(count, [i + 1], t + 3.1);
    if (!i) tl.to(bar, { opacity: 1, x: 0, duration: .4, ease: 'power3.out' }, t + 3.15);
  });
  tl.call(() => gsap.fromTo(bar.lastChild, { scale: 1 }, { scale: .95, duration: .1, repeat: 1, yoyo: true }), null, 9.7)
    .call(() => { bar.innerHTML = '<span class="st work"></span><span>Claude Code is on both</span>'; }, null, 10)
    .call(() => { answer(true); bar.innerHTML = `${claude}<span>Both fixed</span>`; }, null, 12.6).to(pins, { scale: 0, duration: .25 }, 12.6)
    .to(bar, { opacity: 0, x: 16, duration: .3 }, 16.4);
  if (calm) { tl.kill(); answer(false); count(2); gsap.set(holds, { height: 0 }); return gsap.set(bar, { opacity: 1 }); }
  whileSeen(box, tl);
}

/* ---------- a plan opens as a page ---------- */
// Claude Code is deep in plan mode. All of its reading and its two agents run by in two seconds, then the plan opens
// beside it in tile view. A line is selected and commented on, and the plan comes back revised.
function plan() {
  const box = $('#plan .plate'), said = 'Also refuse it after 90 days.';
  const canvas = plate(box, { panes: { plan: { x: 0, y: 0, w: 760, h: 660, agent: 'claude', sub: 'partial refunds' }, page: { x: 800, y: 0, w: 640, h: 660, icon: 'f-md', title: 'partial-refunds.md', sub: 'plan', body: P.plan + P.comment(said, 'claude') + P.pointer } }, view: [-40, -40, 840, 740], drive: { plan: 1 } });
  const tiles = tiler(canvas, ['plan', 'page'], () => canvas.fit([-40, -40, 840, 740], {}, 3), { zoom: (W) => Math.min(1, W / (narrow() ? 600 : 1000)), columns: () => (narrow() ? 1 : 2) });
  const self = $('.tui', box).tui, { el } = canvas.panes.page, body = $('.body', el), mark = $('[data-mark]', el), line = mark.textContent, card = $('.cm', el), words = $('p', card).firstChild, btn = $('[data-send]', card), ptr = $('.ptr', el);
  mark.innerHTML = '<mark></mark><span></span>';
  $('ol', el).insertAdjacentHTML('beforeend', '<li class="late">Refuse a refund after 90 days.</li>');
  const added = $('ol', el).lastElementChild, ready = self.when(/partial-refunds\.md/) + .6, HOLD = 1.4, sent = self.when(/after 90 days/), revised = sent + 3.9;
  // A spot on the page, in the page's own pixels whatever the zoom.
  const spot = (r, x, y) => { const b = body.getBoundingClientRect(), k = b.width / body.offsetWidth; return [(r.left + r.width * x - b.left) / k, (r.top + r.height * y - b.top) / k]; };
  // Claude shows the plan and asks to go ahead, then it opens as a page. Times after OPEN count from it.
  const OPEN = 3, SENT = OPEN + 4.2, BACK = OPEN + 6, END = OPEN + 10;
  const at = (s) => {
    const open = step(s, OPEN, OPEN + .6), pick = step(s, OPEN + 1, OPEN + 1.9), hold = step(s, OPEN + 2, OPEN + 2.2) * (1 - step(s, SENT, SENT + .15));
    tiles(open);
    el.style.opacity = open;
    // The approval menu stands for HOLD seconds before the plan opens.
    self.seek(s < OPEN - HOLD ? lerp(self.here, ready - .6, s / (OPEN - HOLD)) : s < OPEN ? lerp(ready - .6, ready, (s - OPEN + HOLD) / HOLD) : s < SENT ? lerp(ready, sent, (s - OPEN) / (SENT - OPEN)) : s < BACK ? lerp(sent, revised, (s - SENT) / (BACK - SENT)) : revised + s - BACK);
    const n = s < SENT ? Math.round(line.length * pick) : 0;
    mark.firstChild.textContent = line.slice(0, n); mark.lastChild.textContent = line.slice(n);
    words.data = said.slice(0, Math.round(said.length * clamp((s - OPEN - 2.3) / 1)));
    card.style.opacity = hold; card.style.top = `${spot(mark.getBoundingClientRect(), 0, 1)[1] + 14}px`; card.style.right = '26px';
    btn.style.scale = 1 - .08 * step(s, OPEN + 4, OPEN + 4.08) * (1 - step(s, OPEN + 4.1, OPEN + 4.2));
    // The I-beam comes in from the right, draws the selection along the line, then goes to Send as an arrow.
    const ends = mark.firstChild.getClientRects(), rects = mark.getClientRects(), start = spot(rects[0], 0, .5), tail = n ? spot(ends[ends.length - 1], 1, .5) : start, go = step(s, OPEN + 3.2, OPEN + 3.9), come = step(s, OPEN + .5, OPEN + 1), to = spot(btn.getBoundingClientRect(), .6, .6);
    const x = lerp(lerp(start[0] + 240, tail[0], come), to[0], go), y = lerp(lerp(start[1] + 150, tail[1], come), to[1], go), beam = s > OPEN + .8 && s < OPEN + 3.3;
    ptr.classList.toggle('beam', beam);
    ptr.style.opacity = step(s, OPEN + .4, OPEN + .6) * (1 - step(s, SENT + .3, SENT + .6));
    ptr.style.translate = `${x - (beam ? 11 : 4)}px ${y - (beam ? 11 : 3)}px`;
    added.style.display = s > BACK ? '' : 'none';
  };
  addEventListener('resize', () => { tiles(0); at(o.s); });
  const o = { s: calm ? END : 0 };
  at(o.s);
  if (calm) return;
  whileSeen(box, gsap.fromTo(o, { s: 0 }, { s: END, duration: END, ease: 'none', repeat: -1, onUpdate: () => at(o.s) }));
}

/* ---------- a plain grid ---------- */
let flip = () => {};
function grid() {
  const box = $('#grid .plate'), key = $('.keycaps', box);
  key.innerHTML = (MAC ? ['⌘', '⇧', 'G'] : ['ctrl', 'shift', 'G']).map((k) => `<kbd>${k}</kbd>`).join('');
  const panes = { images: { x: -30, y: 20, w: 544, h: 520, agent: 'claude', sub: 'photos' }, web: { x: 420, y: -60, w: 760, h: 560, ...web() }, phone: { x: 1290, y: 0, w: 340, h: 670, ...phone(.67) }, compose: { x: 1560, y: -80, w: 620, h: 330, icon: 'i-docker', title: 'docker compose', sub: '4 services', st: 'work', body: P.logBody('compose') },
    note: { x: 250, y: 610, w: 360, h: 380, icon: 'i-note', title: 'Release notes', body: P.noteBody }, copy: { x: 700, y: 560, w: 544, h: 480, agent: 'codex', sub: 'Portuguese' }, linear: { x: 1180, y: 740, w: 520, h: 420, icon: 'i-check', title: 'My issues', sub: 'Linear, your mod', body: P.issues }, file: { x: 1640, y: 330, w: 500, h: 470, icon: 'f-ts', title: 'search.ts', sub: 'services/api', body: P.file('search.ts') },
    tests: { x: 230, y: 1040, w: 440, h: 266, icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') }, dark: { x: 1760, y: 850, w: 520, h: 460, agent: 'codex', sub: 'dark mode' } };
  const view = [-90, -110, 2420, 1470], canvas = plate(box, { panes, view }), o = { p: 0 };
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
const MAC = document.documentElement.classList.contains('apple'), SUPER = /win/i.test(navigator.platform) ? 'win' : 'super';
const LETTERS = ["tab:1.5 Q W E R T Y U I O P [ ]", "A S D F G H J K L ; '", 'Z X C V B N M , . /'];
// Each row is as wide as the board: 14.5 keys on a MacBook, 15 on a regular keyboard.
const ROWS = MAC
  ? ['` 1 2 3 4 5 6 7 8 9 0 - = delete:1.5', `${LETTERS[0]} \\`, `caps:1.75 ${LETTERS[1]} return:1.75`, `shift:2.25 ${LETTERS[2]} shift:2.25`, 'fn ⌃ ⌥ ⌘:1.25 space:5 ⌘:1.25 ⌥ ← ↕ →']
  : ['` 1 2 3 4 5 6 7 8 9 0 - = backspace:2', `${LETTERS[0]} \\:1.5`, `caps:1.75 ${LETTERS[1]} enter:2.25`, `shift:2.25 ${LETTERS[2]} shift:2.75`, `ctrl:1.25 ${SUPER}:1.25 alt:1.25 space:6.25 alt:1.25 ${SUPER}:1.25 menu:1.25 ctrl:1.25`];
// The shipped shortcuts of each platform (defaults/keys.macos.json and defaults/keys.json).
const CUTS = MAC
  ? [['⌘ K', 'find anything'], ['⌘ shift G', 'put your panes in a grid'], ['⌘ shift F', 'fit everything in view'], ['⌘ shift O', 'open the orchestrator'], ['⌃ tab', 'go to the next pane'], ['⌘ shift space', 'dictate instead of typing'], ['⌘ D', 'split a terminal'], ['⌘ ,', 'open settings'], ['⌘ /', 'see every shortcut']]
  : [['ctrl shift K', 'find anything'], ['ctrl shift G', 'put your panes in a grid'], ['ctrl shift F', 'fit everything in view'], ['ctrl alt O', 'open the orchestrator'], ['ctrl tab', 'go to the next pane'], ['ctrl shift space', 'dictate instead of typing'], ['ctrl shift O', 'split a terminal'], ['ctrl ,', 'open settings'], ['ctrl shift /', 'see every shortcut']];
const FACE = MAC ? { shift: '⇧', tab: '⇥', delete: '⌫', return: '⏎', caps: '⇪' } : {};
function keyboard() {
  const box = $('#shortcuts'), board = $('.board', box), name = $('.cut', box);
  board.style.setProperty('--keys', MAC ? 14.5 : 15);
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
  const real = { Shift: 'shift', ' ': 'space', Tab: 'tab', ...(MAC ? { Meta: '⌘', Control: '⌃', Alt: '⌥', Enter: 'return', Backspace: 'delete' } : { Meta: SUPER, Control: 'ctrl', Alt: 'alt', Enter: 'enter', Backspace: 'backspace' }) }, down = new Set();
  const free = () => { if (held) { held = false; down.clear(); show(i); } };
  addEventListener('keydown', (e) => { if (!seen) return; held = true; down.add(real[e.key] || e.key.toUpperCase()); press(down); });
  addEventListener('keyup', free);
  addEventListener('blur', free);
}

export function sections() {
  orchestrator(); status(); changes(); plan(); grid(); keyboard();
}
