// What happens inside panes while an agent works: somebody points at a mistake and sends it, an agent taps
// through the phone. Each scene is a function of its agent's clock, so the two can never drift apart.
import { SESSIONS, COMPOSE, NEXT, TESTS } from './content.js';
import { calm, tui } from './tui.js';
import { comment, logLine } from './parts.js';

export const clamp = (n, a = 0, b = 1) => Math.min(b, Math.max(a, n));
export const step = (t, a, b) => { const p = clamp((t - a) / (b - a)); return p * p * (3 - 2 * p); };
const mix = (a, b, p) => a + (b - a) * p;
const POINTER = '<svg class="ptr" viewBox="0 0 22 22" aria-hidden="true"><path d="M4 2.500v14.200l3.700-3.300 2.500 5.700 2.800-1.200-2.500-5.600h5z"/></svg>';

// Where `el` sits inside `root`, in root's own pixels, whatever the zoom.
const spot = (el, root) => {
  const a = el.getBoundingClientRect(), b = root.getBoundingClientRect(), k = root.offsetWidth / b.width;
  return { x: (a.left - b.left) * k, y: (a.top - b.top) * k, w: a.width * k, h: a.height * k };
};

/* A person marks `target` in one pane, says what is wrong and sends it down the wire. The agent has it at 6 s after
   `lead`, which is counted back from the prompt that carries it. */
function point(self, canvas, { from, to, target, text, agent, mark, fixed, on, sent }) {
  const body = canvas.panes[from].el.querySelector('.body');
  body.insertAdjacentHTML('beforeend', comment(text, agent) + POINTER);
  const card = body.querySelector('.cm'), words = card.querySelector('p'), send = card.querySelector('[data-send]'), ptr = body.querySelector('.ptr');
  words.innerHTML = '<span></span><i class="caret"></i>';
  const lead = self.lead = self.when(sent) - 6.6;
  let at, go;
  return (now) => {
    const t = now - lead;
    if (!at && body.getBoundingClientRect().width) {
      at = spot(body.querySelector(target), body);
      const w = body.offsetWidth, below = at.y + at.h + 150 < body.offsetHeight;
      card.style.left = `${clamp(at.x + at.w - 250, 10, w - 280)}px`;
      card.style.top = `${below ? at.y + at.h + 12 : at.y - 112}px`;
      go = spot(send, body);
    }
    if (!at) return;
    const shown = step(t, 2.3, 2.6) * (1 - step(t, 5.5, 5.8)), aim = step(t, .3, 1.4), press = step(t, 4.7, 5.2);
    mark(body, step(t, 1.4, 2.2), at, t);
    card.style.opacity = shown;
    card.style.transform = `translateY(${(1 - shown) * 8}px)`;
    words.firstChild.textContent = text.slice(0, Math.round(text.length * clamp((t - 2.6) / 2)));
    ptr.style.opacity = step(t, .2, .6) * (1 - step(t, 5.6, 6));
    const tx = at.x + at.w * .8, ty = at.y + at.h * .7;
    ptr.style.transform = `translate(${mix(mix(body.offsetWidth * .7, tx, aim), go.x + go.w * .6, press)}px,${mix(mix(body.offsetHeight * .8, ty, aim), go.y + go.h * .5, press)}px)`;
    canvas.send(`${from}-${to}`, t > 5.35 && t < 6.3 ? step(t, 5.35, 6.3) : null);
    on(body, now > self.when(fixed, true));
  };
}

const HOOKS = {
  eta: (self, canvas) => {
    const badge = canvas.panes.web.el.querySelector('[data-pick]');
    badge.innerHTML = '<span></span><i class="pick"></i>';
    return point(self, canvas, { from: 'web', to: 'eta', target: '[data-pick]', agent: 'claude', text: 'Marta is 12 minutes behind. This should say late.', sent: /span.badge/, fixed: /test eta/,
      mark: (b, p, at, t) => { badge.lastChild.style.opacity = p * (1 - step(t, 6, 6.5)); },
      on: (b, done) => { badge.firstChild.textContent = done ? '12 min late' : 'on time'; badge.classList.toggle('late', done); } });
  },
  slide: (self, canvas) => {
    const body = canvas.panes.phone.el.querySelector('.body');
    body.insertAdjacentHTML('beforeend', '<i class="box"></i>');
    const box = body.lastChild, move = slider(body), a = self.when(/pane swipe/);
    const run = point(self, canvas, { from: 'phone', to: 'slide', target: '.slide', agent: 'claude', text: 'Too easy to hit by accident. Make it a slide.', sent: /marked area/, fixed: /apps\/driver\/stop.tsx/,
      mark: (b, p, at, t) => { Object.assign(box.style, { opacity: p ? 1 - step(t, 6, 6.5) : 0, left: `${at.x - 6}px`, top: `${at.y - 6}px`, width: `${(at.w + 12) * p}px`, height: `${(at.h + 12) * p}px` }); },
      on: (b, done) => b.classList.toggle('slid', done && self.now > self.when(/pane swipe/) - .4) });
    return (t) => { self.now = t; run(t); move(step(t, a + .3, a + 1.2)); };
  },
  resume: (self, canvas) => {
    const m = canvas.panes.pdf.el.querySelector('mark');
    return point(self, canvas, { from: 'pdf', to: 'resume', target: '[data-line]', agent: 'claude', text: 'Says nothing. Use the real numbers.', sent: /page 1/, fixed: /typst compile/,
      mark: (b, p, at, t) => m.style.setProperty('--m', `${p * (1 - step(t, 7, 7.6)) * 100}%`),
      on: (b, done) => b.classList.toggle('new', done) });
  },
  gauges: (self, canvas) => {
    const body = canvas.panes.dials.el, a = self.when(/pane new mod/, true), set = dials(body);
    return (t) => set(t < a ? 0 : t < a + 1.6 ? Math.sin(step(t, a, a + 1.6) * Math.PI) : step(t, a + 1.6, a + 2.6) * (.52 + .05 * Math.sin(t * 1.7) + .03 * Math.sin(t * 4.1)));
  },
  worker: (self, canvas) => { const a = self.when(/pane read/); return (t) => canvas.send('compose-worker', t > a && t < a + 1.3 ? step(t, a, a + 1.3) : null); },

  // An agent using the simulator: every tap lands where its command says, in device points.
  tester: (self, canvas) => {
    const body = canvas.panes.phone.el, scr = body.querySelector('.screen'), dot = body.querySelector('.tap'), note = body.querySelector('[data-note]'), old = note.textContent, said = 'left with neighbour';
    body.classList.add('slid');
    const move = slider(body), tap = self.when(/pane tap/), type = self.when(/pane type/), swipe = self.when(/pane swipe/), read = self.when(/pane read/), fixed = self.when(/note.tsx/, true);
    return (t) => {
      const s = step(t, swipe + .4, swipe + 1.5), near = t < type ? tap : swipe, on = t < type ? step(t, tap + .3, tap + .7) * (1 - step(t, tap + 1.2, tap + 1.6)) : step(t, swipe, swipe + .3) * (1 - step(t, swipe + 1.6, swipe + 1.9));
      dot.style.opacity = near ? on : 0;
      dot.style.transform = `translate(${t < type ? 201 : mix(60, 340, s)}px,${t < type ? 604 : 798}px) scale(${1.25 - .25 * on})`;
      move(s);
      const n = Math.round(said.length * clamp((t - type - .2) / 1.6)), typed = said.slice(0, n);
      note.textContent = t < tap + .8 ? old : t > fixed ? said : typed.length > 12 ? `${typed.slice(0, 12)}…` : typed || ' ';
      scr.style.filter = t > read && t < read + .25 ? 'brightness(1.5)' : '';
      canvas.send('tester-phone', wave(t, [tap, type, swipe, read]));
    };
  },
  webtester: (self, canvas) => {
    const web = canvas.panes.web.el.querySelector('.web'), small = self.when(/viewport/), fix = self.when(/table.css/, true), shots = [small + 2.6, fix + .6];
    return (t) => {
      const on = t > small + .4;
      web.classList.toggle('narrow', on);
      web.classList.toggle('stacked', t > fix + .2);
      web.style.filter = shots.some((s) => t > s && t < s + .22) ? 'brightness(1.4)' : '';
      canvas.send('webtester-web', wave(t, [self.when(/pane open/), small, ...shots]));
    };
  },
  // The reviewer is played from the writer's clock, so a message leaves one and lands in the other.
  writer: (self, canvas) => {
    const other = () => canvas.panes.reviewer.el.querySelector('.tui').tui, out = [self.when(/pane send|send t2 "Please/), self.when(/Fixed, please/)];
    return (t) => {
      other().seek(t);
      const back = other().when(/send t1/), go = out.find((a) => t > a + .6 && t < a + 2);
      canvas.send('writer-reviewer', go ? step(t, go + .6, go + 2) : t > back + .4 && t < back + 1.8 ? 1 - step(t, back + .4, back + 1.8) : null);
    };
  },
};
const wave = (t, starts) => { const a = starts.find((s) => t > s && t < s + .8); return a === undefined ? null : step(t, a, a + .8); };
const slider = (root) => {
  const knob = root.querySelector('.knob'), words = root.querySelector('.slide .new');
  return (p) => { knob.style.transform = `translateX(${p * 290}px)`; words.textContent = p > .95 ? 'Delivered' : 'Slide when delivered'; };
};
const dials = (root) => {
  const all = [...root.querySelectorAll('.dial')].map((d) => ({ max: +d.dataset.max, needle: d.querySelector('.needle'), val: d.querySelector('.val') }));
  return (p) => all.forEach((d, i) => { const q = clamp(i ? p * .62 : p); d.needle.style.transform = `rotate(${-135 + 270 * q}deg)`; d.val.textContent = Math.round(d.max * q); });
};

/* Starts every agent and log inside a canvas. */
export function play(canvas, { drive = {}, onState } = {}) {
  const ready = []; // scenes start once every agent is there: one may drive another
  for (const el of canvas.root.querySelectorAll('[data-tui]')) {
    const name = el.dataset.tui, pane = el.closest('.pane'), dot = pane.querySelector('.st'), p = canvas.panes[pane.dataset.id];
    let hook, self;
    self = tui(el, { ...SESSIONS[name], cols: Math.floor((p.w - 34) / 8.5), rows: Math.floor((p.h - 52) / 18.5), driven: name in drive, focused: pane.classList.contains('lit'),
      onState: (s) => { dot.className = `st ${s}`; onState?.(pane.dataset.id, s); },
      onFrame: (t) => hook?.(t) });
    ready.push(() => { hook = HOOKS[name]?.(self, canvas); if (self.lead && !calm) self.seek(self.lead); else self.draw(); });
  }
  ready.forEach((start) => start());
  for (const el of canvas.root.querySelectorAll('[data-log]')) log(el);
  if (!canvas.root.querySelector('[data-tui="gauges"]')) for (const el of canvas.root.querySelectorAll('.dials')) dials(el)(.5);
}

/* Servers that keep printing. The first lines are a start-up; the rest repeat. */
const LOGS = { compose: [COMPOSE, 4, 900], next: [NEXT, 9, 1700], tests: [TESTS, 99, 0] };
function log(el) {
  const [lines, from, every] = LOGS[el.dataset.log];
  el.innerHTML = lines.map(logLine).join('');
  if (!every || calm) return;
  let i = from, timer = 0;
  new IntersectionObserver(([e]) => {
    clearInterval(timer);
    timer = e.isIntersecting && setInterval(() => { el.insertAdjacentHTML('beforeend', logLine(lines[i])); el.firstChild.remove(); i = i + 1 < lines.length ? i + 1 : from; }, every);
  }).observe(el);
}
