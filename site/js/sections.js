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
// A cutting mat on the desk under the panes: fine and heavy grid lines, a numbered border and the angle guides.
// It is drawn in the world, so it pans and zooms with the canvas.
const MAT = (() => {
  const U = 40, [x0, y0, x1, y1] = [-160, -200, 2000, 1360], far = [-2400, -1800, 4200, 3200];
  const lines = (gap, [l, t, r, b]) => { let d = ''; for (let x = l; x <= r; x += gap) d += `M${x} ${t}V${b}`; for (let y = t; y <= b; y += gap) d += `M${l} ${y}H${r}`; return d; };
  const nums = []; let ticks = '';
  for (let x = x0, n = 0; x <= x1; x += U, n++) { ticks += `M${x} ${y0}v${n % 5 ? -10 : -20}M${x} ${y1}v${n % 5 ? 10 : 20}`; if (n % 5 === 0) nums.push([x, y0 - 28, n], [x, y1 + 46, n]); }
  for (let y = y1, n = 0; y >= y0; y -= U, n++) { ticks += `M${x0} ${y}h${n % 5 ? -10 : -20}M${x1} ${y}h${n % 5 ? 10 : 20}`; if (n % 5 === 0) nums.push([x0 - 40, y + 8, n], [x1 + 40, y + 8, n]); }
  const tall = y1 - y0, slope = (deg) => `M${x0} ${y1}l${tall / Math.tan(deg * Math.PI / 180)} ${-tall}`;
  return `<svg class="mat" aria-hidden="true" viewBox="${far[0]} ${far[1]} ${far[2] - far[0]} ${far[3] - far[1]}" style="left:${far[0]}px;top:${far[1]}px;width:${far[2] - far[0]}px;height:${far[3] - far[1]}px">
    <path class="fine" d="${lines(U, [x0, y0, x1, y1])}"/><path class="bold" d="${lines(U * 5, [x0, y0, x1, y1])}${ticks}"/><path class="bold" d="${slope(45)}${slope(60)}M${x1} ${y1}l${-tall} ${-tall}"/>
    ${[200, 400, 600].map((r) => `<circle class="bold" cx="920" cy="560" r="${r}"/>`).join('')}<rect class="edge" x="${x0}" y="${y0}" width="${x1 - x0}" height="${y1 - y0}"/>
    ${nums.map(([x, y, n]) => `<text x="${x}" y="${y}">${n}</text>`).join('')}<text x="${x0 + 560}" y="${y1 - 520}" transform="rotate(-45 ${x0 + 560} ${y1 - 520})">45°</text><text x="${x0 + 400}" y="${y1 - 640}" transform="rotate(-60 ${x0 + 400} ${y1 - 640})">60°</text></svg>`;
})();
function orchestrator() {
  const box = $('#orchestrator .plate'), desk = $('.desk', box);
  const panes = { mail: { x: 650, y: -70, w: 560, h: 560, agent: 'claude', sub: 'receipt email' }, types: { x: 0, y: 0, w: 570, h: 560, agent: 'codex', sub: 'strict mode' }, flaky: { x: 90, y: 640, w: 578, h: 560, agent: 'codex', sub: 'refund test' },
    tests: { x: 760, y: 570, w: 420, h: 266, icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') }, phone: { x: 1290, y: -60, w: 380, h: 762, ...phone(.775) } };
  desk.innerHTML = `<div class="canvas"></div>${P.lights}${P.tabs([['canvas', 'i-canvas', 'Canvas'], ['compose.yml', 'f-toml', 'compose.yml']], 'canvas')}${P.chat('', 4)}${P.toolbar}`;
  const root = $('.canvas', desk), session = (id) => $(`[data-id="${id}"] .tui`, desk).tui, view = [-60, -130, 1790, 1390];
  const canvas = plate(root, { panes, wires: [['mail', 'phone'], ['flaky', 'tests']], view });
  $('.world', root).insertAdjacentHTML('afterbegin', MAT);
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
    box.parentElement.style.setProperty('--shot', `${h}px`); // the words beside it are sized to fit its height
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
    does.forEach((d) => d.classList.remove('on'));
    talk.innerHTML = `<p class="me">put Codex on strict mode in the driver app</p>${P.did('Started Codex')}<p>${P.mention(2, 'codex', 'strict mode')} has started. 41 errors to go through, most of them in the map.</p>`; type.textContent = ''; root.classList.remove('matted'); name('refund test'); count.textContent = '4 on canvas';
    extra.forEach((id) => show(id, 0)); draw(0);
    gsap.killTweensOf(grid); grid.p = 0; shut(0);
    for (const [id, p] of Object.entries(home)) { Object.assign(canvas.panes[id], p); sizePane(canvas.panes[id]); }
    place();
  };
  const tile = () => gsap.to(grid, { p: 1, delay: 1.6, duration: 1, ease: 'power3.inOut', onUpdate: () => shut(grid.p) }); // late enough to read the reply
  const name = (to) => { $('[data-id="flaky"] .sub', desk).textContent = to; };
  // The answer arrives a word at a time, pills whole.
  const speak = (html) => {
    talk.insertAdjacentHTML('beforeend', `<p>${html}</p>`);
    const p = talk.lastChild;
    for (const t of [...p.childNodes]) if (t.nodeType === 3) t.replaceWith(...t.data.split(/(?<=\s)/).map((w) => Object.assign(document.createElement('span'), { textContent: w })));
    gsap.fromTo(p.childNodes, { opacity: 0 }, { opacity: 1, duration: .25, stagger: .07 });
    trim(2);
  };
  const trim = (keep) => { while (talk.scrollHeight > talk.clientHeight && talk.childElementCount > keep) talk.firstChild.remove(); };
  const lit = (id) => { for (const [k, p] of Object.entries(canvas.panes)) p.el.classList.toggle('lit', k === id); };
  const mail = P.mention(1, 'claude', 'receipt email'), strict = P.mention(2, 'codex', 'strict mode'), race = P.mention(3, 'codex', 'refund race');
  const PROMPTS = [
    ['make the canvas look like a green cutting mat', [P.did('Restyled the canvas')], 'Done, with a grid, rulers and angle lines. It is saved in your settings.', () => root.classList.add('matted')],
    ['open an iPhone and wire it to Claude', [P.did('Opened iPhone 17 Pro'), P.did('Wired it to Claude Code')], `${mail} can now tap, type and look at it.`, () => { pop('phone'); gsap.to({ p: 0 }, { p: 1, delay: .5, duration: .8, onUpdate() { draw(this.targets()[0].p); } }); }],
    ['call the refund one "refund race"', [P.did('Renamed Codex')], `It goes by ${race} now.`, () => { name('refund race'); lit('flaky'); gsap.delayedCall(2.4, lit, [null]); }],
    // The refund agent is put at its question first, so the answer is true.
    ['how is everyone doing?', [], `Good. ${mail} has the totals lining up in Outlook and is on to Gmail. ${strict} is through most of its 41 errors. ${race} is the one waiting for you, it wants to run the test on staging.`, () => { const s = session('flaky'); s.seek(s.when(/env staging/)); ['mail', 'types', 'flaky', null].forEach((id, i) => gsap.delayedCall(1.2 + i * 1.5, lit, [id])); }, 3],
    ['put everything in a grid', [P.did('Tiled 5 panes')], 'All in view. Say undo to get your mess back.', tile],
  ];
  const does = [...document.querySelectorAll('#orchestrator .does')]; // one for each prompt, in order
  const tl = gsap.timeline({ repeat: -1, defaults: { ease: 'power3.inOut' } });
  PROMPTS.forEach(([ask, did, say, act, more = 0], i) => {
    const t = tl.duration(), typing = ask.length * .045;
    tl.addLabel(`p${i}`, t);
    if (!i) tl.call(reset, null, t);
    tl.call(() => { orch.classList.add('typing'); type.textContent = ''; }, null, t)
      .fromTo({ n: 0 }, { n: 0 }, { n: ask.length, duration: typing, ease: 'none', onUpdate() { type.textContent = ask.slice(0, Math.round(this.targets()[0].n)); } }, t + .3)
      .fromTo(send, { scale: 1 }, { scale: .82, duration: .1, repeat: 1, yoyo: true, ease: 'none' }, `>.25`)
      .call(() => { orch.classList.remove('typing'); type.textContent = ''; does[i].classList.add('on'); talk.insertAdjacentHTML('beforeend', `<p class="me">${ask}</p>`); trim(1); })
      .call(() => { act(); talk.insertAdjacentHTML('beforeend', did.join('')); }, null, '>.6')
      .call(speak, [say], '>.8');
    tl.set({}, {}, tl.duration() + (i === PROMPTS.length - 1 ? 5 : 3.2 + more));
  });
  if (calm) { tl.kill(); reset(); does.forEach((d) => d.classList.add('on')); show('phone', 1); draw(1); root.classList.add('matted'); name('refund race'); talk.innerHTML = [0, 1, 3].map((i) => `<p class="me">${PROMPTS[i][0]}</p>${PROMPTS[i][1].join('')}<p>${PROMPTS[i][2]}</p>`).join(''); return trim(1); }
  whileSeen(box, tl);
}

/* ---------- which agent needs you ---------- */
// The lower half of the window, very close: the pane list, the agent it speaks for, and the edges of the files and
// the orchestrator on either side. Everything follows the clock of the Codex pane.
function status() {
  const box = $('#status .plate'), app = $('.app', box);
  app.innerHTML = `<div class="canvas"></div>${P.side}${P.chips(['work', 'work', 'work', '', 'work', ''], { 3: 'Claude Code' }, 4)}
    ${P.chat(`<p class="me">tell me when somebody needs me</p><p>I will. ${P.mention(1, 'claude', 'receipt email')} is close to done and ${P.mention(2, 'codex', 'refund search')} is testing.</p>`, 6)}<div class="tip"><b></b><span></span><i></i></div>`;
  const root = $('.canvas', app);
  plate(root, { panes: { refunds: { x: 200, y: 0, w: 560, h: 480, agent: 'codex', sub: 'refund search', session: 'migrate' } }, view: [-54, -96, 882, 645], drive: { migrate: 1 } });
  const tip = $('.tip', app), chip = (n) => $(`[data-chip="${n}"]`, app), self = $('[data-tui="migrate"]', root).tui;
  macro(app, narrow() ? 380 : 440);
  const set = (n, s) => { chip(n).className = `chip ${s}${n === 4 ? ' on' : ''}`; };
  // The tooltip hangs over the pane it speaks for: the box keeps inside the picture, the snout keeps on the number.
  const say = (n, who, what) => {
    $('b', tip).textContent = who; $('span', tip).textContent = what;
    const c = chip(n), at = c.parentElement.offsetLeft + c.offsetLeft + c.offsetWidth / 2, left = Math.max(208, at - 44);
    tip.style.left = `${left}px`; tip.style.setProperty('--at', `${at - left}px`);
  };
  const asks = self.when(/pnpm migrate/), answered = self.when(/pnpm migrate/, true);
  let now = '';
  const at = (t) => {
    self.seek(t);
    const next = t < self.here + .6 ? 'none' : t < asks - .7 ? 'done' : t < asks + .5 ? 'gap' : t < answered ? 'need' : 'after';
    if (next === now) return;
    now = next;
    set(1, now === 'none' ? 'work' : 'done');
    set(2, now === 'need' || now === 'gap' && t >= asks ? 'need' : 'work');
    if (now === 'done') say(1, 'Claude Code is done', 'The receipt email holds together in Outlook.');
    if (now === 'need') say(2, 'Codex needs you', 'Can I run the migration on staging?');
    const on = now === 'done' || now === 'need';
    gsap.to(tip, { opacity: +on, y: on ? 0 : 6, scale: on ? 1 : .97, duration: on ? .3 : .18, ease: 'power3.out' });
  };
  if (calm) return at(asks + 1);
  const o = { t: self.here };
  at(o.t);
  whileSeen(box, gsap.to(o, { t: self.end + 2, duration: self.end + 2 - self.here, ease: 'none', repeat: -1, onUpdate: () => at(o.t) }));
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
// Claude Code is deep in plan mode: it reads, sends two agents out and thinks. When its plan is written, the page
// opens beside it in tile view; a comment goes back and the plan is revised.
function plan() {
  const box = $('#plan .plate');
  const canvas = plate(box, { panes: { plan: { x: 0, y: 0, w: 760, h: 660, agent: 'claude', sub: 'partial refunds' }, page: { x: 800, y: 0, w: 640, h: 660, icon: 'f-md', title: 'partial-refunds.md', sub: 'plan', body: P.plan + P.comment('Also refuse it after 90 days.', 'claude') } }, view: [-40, -40, 840, 740], drive: { plan: 1 } });
  const tiles = tiler(canvas, ['plan', 'page'], () => canvas.fit([-40, -40, 840, 740], {}, 3), { zoom: (W) => Math.min(1, W / (narrow() ? 600 : 1000)), columns: () => (narrow() ? 1 : 2) });
  const self = $('.tui', box).tui, { el } = canvas.panes.page, mark = $('[data-mark]', el), card = $('.cm', el);
  $('ol', el).insertAdjacentHTML('beforeend', '<li class="late">Refuse a refund after 90 days.</li>');
  const added = $('ol', el).lastElementChild, begin = self.here, ready = self.when(/^planned$/), sent = self.when(/after 90 days/), revised = sent + 3.9, end = revised + 4.5;
  const at = (t) => {
    const open = step(t, ready + .3, ready + .9), say = step(t, ready + 3.6, ready + 4) * (1 - step(t, sent - .2, sent));
    tiles(open);
    el.style.opacity = open;
    self.seek(t);
    mark.style.setProperty('--m', `${step(t, ready + 2.4, ready + 3.2) * 100}%`);
    card.style.opacity = say; card.style.top = `${mark.offsetTop + 44}px`; card.style.right = '26px';
    added.style.display = t > revised ? '' : 'none';
  };
  addEventListener('resize', () => { tiles(0); at(o.t); });
  const o = { t: calm ? end : begin };
  at(o.t);
  if (calm) return;
  whileSeen(box, gsap.fromTo(o, { t: begin }, { t: end, duration: end - begin, ease: 'none', repeat: -1, onUpdate: () => at(o.t) }));
}

/* ---------- a plain grid ---------- */
let flip = () => {};
function grid() {
  const box = $('#grid .plate'), key = $('.keycaps', box);
  const panes = { images: { x: -30, y: 20, w: 544, h: 520, agent: 'claude', sub: 'photos' }, web: { x: 420, y: -60, w: 760, h: 560, ...web() }, phone: { x: 1290, y: 0, w: 340, h: 670, ...phone(.67) }, compose: { x: 1560, y: -80, w: 620, h: 330, icon: 'i-docker', title: 'docker compose', sub: '4 services', st: 'work', body: P.logBody('compose') },
    note: { x: 250, y: 610, w: 360, h: 380, icon: 'i-note', title: 'Release notes', body: P.noteBody }, copy: { x: 700, y: 560, w: 544, h: 480, agent: 'codex', sub: 'Portuguese' }, linear: { x: 1180, y: 740, w: 520, h: 420, icon: 'i-check', title: 'My issues', sub: 'Linear, your mod', body: P.issues }, file: { x: 1640, y: 330, w: 500, h: 470, icon: 'f-ts', title: 'search.ts', sub: 'services/api', body: P.file('search.ts') },
    tests: { x: 230, y: 1040, w: 440, h: 266, icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') }, types: { x: 1760, y: 850, w: 520, h: 460, agent: 'codex', sub: 'strict mode' } };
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
