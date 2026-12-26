// The first screen and the long canvas are one scene. As the page scrolls, the window grows until its canvas
// is the whole page, the mess shows, then the panes line up and slide past. All of it is a function of how
// far the page has scrolled, so it runs backwards just as well.
import { Canvas, lerp, mixCam } from './canvas.js';
import { play, step, clamp } from './scenes.js';
import { FILES } from './content.js';
import { calm } from './tui.js';
import * as P from './parts.js';

// id: [mess x, mess y, width, height, caption under it once the panes stand in line]
const PANES = {
  release: [-870, -480, 578, 679, 'these are the real CLIs', 'they use your own login, the way they do in your terminal'],
  search: [-230, -620, 578, 605, 'every agent gets its own pane', 'Claude Code, Codex, or anything that runs in a terminal'],
  eta: [10, -1360, 544, 642, 'it lands with your agent', 'with the element, its styles and a picture'],
  web: [-990, -1240, 920, 640, 'click what is wrong and say why', 'the page stays live, right next to the code behind it'],
  slide: [-1620, -1340, 544, 679, 'it fixes it, then tries it', 'the agent slides the button itself before it says done'],
  phone: [-2080, -1250, 380, 762, 'draw on the bug', 'a real iOS simulator on your canvas. needs Xcode'],
  compose: [400, -610, 560, 330],
  next: [990, -640, 420, 330],
  cmds: [420, -210, 560, 266, 'save the commands you run all day', 'they keep going after you quit canopy'],
  tests: [1010, -250, 420, 266, 'servers next to the code', 'logs, dev server and tests, all in one look'],
  worker: [1480, -740, 544, 642, 'wire the logs to an agent', 'then just ask it what went wrong'],
  pdf: [-2090, -380, 560, 700, 'highlight the line you mean', 'the agent gets the page number too. your PDF is not changed'],
  resume: [-1470, -560, 544, 605, 'it is not only for code', 'the agent rewrites the source, the page beside it updates'],
  note: [620, -1220, 360, 420, 'wire in a note', 'the agent can read and add to it, but can\'t erase your words'],
  file: [1640, -1270, 480, 420, 'and the file it is about', 'open it, edit it, leave it on the canvas'],
  offline: [1040, -1360, 544, 642, 'a wire is all the context it needs', 'the agent sees every pane you connect'],
  gauges: [150, 130, 544, 605, 'make the pane you are missing', 'ask an agent, or clone the repo and write your own'],
  dials: [780, 100, 600, 360, 'it wires like any other', 'other agents find it and read the same numbers you do'],
};
const GROUPS = [['release', 'search'], ['eta', 'web'], ['slide', 'phone'], [['compose', 'cmds'], ['next', 'tests'], 'worker'], ['pdf', 'resume'], ['note', 'file', 'offline'], ['gauges', 'dials']];
const WIRES = [['release', 'search'], ['web', 'eta'], ['phone', 'slide'], ['compose', 'worker'], ['next', 'tests'], ['pdf', 'resume'], ['note', 'offline'], ['file', 'offline'], ['gauges', 'dials']];
const BODY = {
  release: { agent: 'claude', sub: 'release 2.4', st: 'work' }, search: { agent: 'codex', sub: 'slow search' }, eta: { agent: 'claude', sub: 'late badge' }, slide: { agent: 'claude', sub: 'confirm button' },
  worker: { agent: 'codex', sub: 'worker restarts' }, resume: { agent: 'claude', sub: 'resume' }, offline: { agent: 'claude', sub: 'offline updates' }, gauges: { agent: 'claude', sub: 'a new pane' },
  web: { icon: 'i-globe', title: 'Dispatch', sub: 'localhost:3000/dispatch', acts: P.webActs, body: `<div class="web">${P.dispatch}</div>` },
  phone: { icon: 'i-phone', title: 'iPhone 17 Pro', sub: 'iOS 27', body: `<div class="sim" style="--k:.775">${P.driver()}</div>` },
  compose: { icon: 'i-term', title: 'docker compose', sub: '4 services', st: 'work', body: P.logBody('compose') }, next: { icon: 'i-term', title: 'next dev', sub: ':3000', st: 'work', body: P.logBody('next') }, tests: { icon: 'i-term', title: 'pnpm test', sub: 'watching', st: 'done', body: P.logBody('tests') },
  cmds: { icon: 'i-play', title: 'Quick commands', sub: 'wren', body: P.commands }, pdf: { icon: 'f-pdf', title: 'resume.pdf', sub: 'page 1 of 1', body: P.resume }, note: { icon: 'i-note', title: 'Release notes', body: P.noteBody },
  file: { icon: 'f-ts', title: 'queue.ts', sub: 'apps/driver', body: P.file('queue.ts') }, dials: { icon: 'i-gauge', title: 'dials', sub: 'your mod', body: P.dials },
};
const ids = Object.keys(PANES), CLUSTER = ['web', 'eta', 'release', 'search'];
const inOut = (p) => p * p * p * (p * (p * 6 - 15) + 10);

export function run() {
  const run = document.querySelector('#canvas'), pin = run.querySelector('.pin'), win = run.querySelector('.app'), head = run.querySelector('.mess-title');
  win.innerHTML = `<div class="canvas live"><div class="world">${ids.map((id, i) => P.pane({ id, n: i + 1, w: PANES[id][2], h: PANES[id][3], body: P.agentBody(id), ...BODY[id] })).join('')}</div></div>
    ${P.lights}${P.tabs([['canvas', 'i-canvas', 'Canvas']], 'canvas')}${P.side}
    ${P.chat(`<p class="me">What is left before 2.4 goes out?</p><p>Two things. Refunds over the order total still go through, and the confirm button in the driver app is easy to hit by accident.</p><p class="me">Start on the button. Use Claude and wire it to the simulator.</p>${P.did('Started Claude Code')}${P.did('Wired it to iPhone 17 Pro')}<p>Claude is on it, next to the phone. I will tell you when it has tried the new button.</p>`, 18)}
    ${P.toolbar}${P.chips(Array(8).fill(''))}<div class="editor" hidden></div>`;
  const root = win.querySelector('.canvas'), at = {};
  for (const id of ids) { const [x, y, w, h] = PANES[id]; at[id] = { x, y, w, h }; }
  const canvas = new Canvas(root, at, WIRES), mess = Object.fromEntries(ids.map((id) => [id, [PANES[id][0], PANES[id][1]]]));
  const caps = ids.filter((id) => PANES[id][4]).map((id) => {
    const p = pin.appendChild(document.createElement('p'));
    p.className = 'cap';
    p.innerHTML = `${PANES[id][4]} <span class="quiet">${PANES[id][5]}</span>`;
    return [id, p];
  });
  const part = Object.fromEntries(['.side', '.orch', '.tabs', '.lights', '.tools', '.chips', '.editor'].map((s) => [s, win.querySelector(s)]));

  // The line: groups left to right, all standing on y = 0.
  const row = {}, order = [], stops = [];
  let right = 0;
  for (const g of GROUPS) {
    const from = right;
    for (const col of g) {
      const stack = [col].flat();
      let y = 0;
      for (const id of [...stack].reverse()) { row[id] = [right, y - at[id].h]; y -= at[id].h + 44; order.push(id); }
      right += at[stack[0]].w + (stack.length > 1 && col !== g.at(-2) ? 30 : 96);
    }
    right -= 96;
    stops.push((from + right) / 2);
    right += 260;
  }
  right -= 260;

  let W, V, z, hero, heroCam, messCam, plan, small, moved = false, state = {};
  const layout = () => {
    W = innerWidth; V = pin.clientHeight; small = W < 900;
    z = small ? Math.min((V - 210) / 762, (W - 40) / 578) : Math.min(1.12, (V - 226) / 762, (W - 64) / 1610);
    plan = { hold: .12 * V, grow: .75 * V, mess: .7 * V, line: 1.15 * V, pan: small ? right * z * 1.05 : (stops.length - 1) * 1.05 * V, rest: .35 * V };
    run.style.height = `${Object.values(plan).reduce((a, b) => a + b) + V}px`;
    const g = small ? 12 : Math.max(24, Math.min(W * .035, (W - 1720) / 2));
    hero = { x: g, y: 0, w: W - 2 * g, h: small ? V * .62 : Math.min(V - 32, 900) };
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
    Object.assign(win.style, { left: `${lerp(hero.x, 0, grow)}px`, width: `${lerp(hero.w, W, grow)}px`, height: `${lerp(hero.h, V, grow)}px`, borderRadius: `${lerp(20, 0, grow)}px` });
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
    const x = small ? lerp(289, right - 300, pan) : lerp(stops[i], stops[i + 1], lerp(f, inOut(f), .8));
    const rowCam = { x, z, y: -381 + (small ? 80 : 74) / z };
    canvas.cam = line > 0 ? mixCam(messCam, rowCam, inOut(line)) : mixCam(heroCam, messCam, grow);
    canvas.render();

    const title = step(grow, .8, 1) * (1 - step(line, 0, .3));
    head.style.opacity = title;
    head.style.transform = `translateY(${(1 - title) * 20}px)`;
    const show = step(line, .82, 1), floor = V / 2 - canvas.cam.y * canvas.cam.z + 22;
    for (const [id, p] of caps) {
      const left = (at[id].x - canvas.cam.x) * canvas.cam.z + W / 2, on = show && left > -700 && left < W + 100;
      p.style.visibility = on ? '' : 'hidden';
      if (on) { p.style.opacity = show; p.style.width = `${Math.min(at[id].w * canvas.cam.z, small ? W - 48 : 460)}px`; p.style.transform = `translate(${left + 4}px,${floor}px)`; }
    }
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

  play(canvas, { onState: (id, s) => { const c = win.querySelector(`[data-chip="${ids.indexOf(id) + 1}"]`); if (c) c.className = `chip ${s}`; } });
  win.querySelector('.cmds').addEventListener('click', (e) => {
    const b = e.target.closest('button'), c = b?.closest('.cmd');
    if (c) b.textContent = (c.dataset.on = c.dataset.on === '1' ? 0 : 1) === 1 ? 'Stop' : 'Start';
  });

  layout();
  addEventListener('resize', layout);
  addEventListener('scroll', update, { passive: true });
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
    else if (file) { if (!open.includes(file)) open = [...open, file].slice(-3); on = file; } else if (tab) on = tab; else { on = 'canvas'; focus(+chip); }
    show();
  });
}
