// What happens inside panes while an agent works: somebody points at a mistake and sends it, an agent taps
// through the phone. Each scene is a function of its agent's clock, so the two can never drift apart.
import { SESSIONS, COMPOSE, NEXT, TESTS } from './content.js';
import { calm, tui } from './tui.js';
import { comment, logLine, pointer } from './parts.js';

export const clamp = (n, a = 0, b = 1) => Math.min(b, Math.max(a, n));
export const step = (t, a, b) => { const p = clamp((t - a) / (b - a)); return p * p * (3 - 2 * p); };
const mix = (a, b, p) => a + (b - a) * p;

// Where `el` sits inside `root`, in root's own pixels, whatever the zoom.
export const spot = (el, root) => {
  const a = el.getBoundingClientRect(), b = root.getBoundingClientRect(), k = root.offsetWidth / b.width;
  return { x: (a.left - b.left) * k, y: (a.top - b.top) * k, w: a.width * k, h: a.height * k };
};

const inside = (r, x, y) => x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h;

/* The user marks `target` in one pane, says what is wrong and sends it down the wire while the agent finishes what
   it was doing. `drag` is how they mark it: along the 'text', or a 'box' from corner to corner; otherwise a click.
   The agent has it at 6 s after `lead`, which is counted back from the prompt that carries it. */
function point(self, canvas, { from, to, target, drag, text, agent, mark, fixed, on, sent, tour = [] }) {
  const body = canvas.panes[from].el.querySelector('.body');
  body.insertAdjacentHTML('beforeend', comment(text, agent) + pointer + (tour.length ? '<i class="hover"><b></b></i>' : ''));
  const card = body.querySelector('.cm'), words = card.querySelector('p'), send = card.querySelector('[data-send]'), ptr = body.querySelector('.ptr');
  words.innerHTML = '<span></span><i class="caret"></i>';
  // Before it marks anything the pointer rests on each `tour` element in turn, which lights up with its name, as an inspector does.
  const hover = body.querySelector('.hover'), dwell = .9, first = .4 - tour.length * dwell;
  const lead = self.when(sent) - 6.6;
  let at, go, field, lines, stops, inner;
  return (now) => {
    const t = now - lead;
    on(body, now > self.when(fixed, true));
    // Read off the page on every frame of the scene: the pane changes size as the panes line up.
    if (t > Math.min(first, 0) - .2 && t < 6.2 && body.getBoundingClientRect().width) {
      if (!inner) {
        words.firstChild.textContent = text; // the card at its full size, with the button where the whole comment leaves it
        inner = { h: card.offsetHeight, go: spot(send, card), field: spot(words, card) };
      }
      at = spot(body.querySelector(target), body);
      const below = at.y + at.h + 12 + inner.h < body.offsetHeight - 6, x = clamp(at.x + at.w - 250, 10, body.offsetWidth - 280), y = below ? at.y + at.h + 12 : at.y - inner.h - 12;
      card.style.left = `${x}px`;
      card.style.top = `${y}px`;
      [go, field] = [inner.go, inner.field].map((r) => ({ ...r, x: r.x + x, y: r.y + y }));
      lines = drag === 'text' ? [...body.querySelectorAll(':is(.md, .paper) :is(h1, h2, h3, h5, p, li, td, .job)')].map((l) => spot(l, body)) : [];
      stops = [...tour, target].map((q) => { const el = body.querySelector(q); return { ...spot(el, body), name: [el.localName, ...el.classList].slice(0, 2).join('.') }; });
    }
    if (!at) return;
    const shown = step(t, 2.3, 2.6) * (1 - step(t, 5.6, 5.9)), aim = step(t, .4, 1.1), p = step(t, 1.2, 2.2), press = step(t, 4.6, 5.2);
    mark(body, p, at, t);
    card.style.opacity = shown;
    card.style.transform = `translateY(${(1 - shown) * 8}px)`;
    words.firstChild.textContent = text.slice(0, Math.round(text.length * clamp((t - 2.6) / 1.9)));
    send.style.scale = 1 - .08 * step(t, 5.25, 5.33) * (1 - step(t, 5.38, 5.5));
    const appear = tour.length ? first : .2;
    ptr.style.opacity = step(t, appear, appear + .3) * (1 - step(t, 5.7, 6));
    const rest = (q) => [q.x + q.w * .62, q.y + q.h * .6];
    let [x0, y0] = [body.offsetWidth * .7, body.offsetHeight * .8];
    const [a, b] = drag === 'text' ? [[at.x, at.y + at.h / 2], [at.x + at.w, at.y + at.h / 2]] : drag === 'box' ? [[at.x - 6, at.y - 6], [at.x + at.w + 6, at.y + at.h + 6]] : [rest(at), rest(at)];
    if (hover) {
      const i = Math.floor(clamp((t - first) / dwell, 0, tour.length)), q = stops[i], move = step(t, first + i * dwell, first + i * dwell + .45);
      const [ax, ay] = i ? rest(stops[i - 1]) : [x0, y0];
      [x0, y0] = i < tour.length ? [mix(ax, rest(q)[0], move), mix(ay, rest(q)[1], move)] : rest(stops[i - 1]);
      // The last name is the marked element's own; it stays until the comment opens.
      const seen = i < tour.length ? (move > .7 ? q : stops[i - 1]) : aim > .8 ? q : stops[i - 1];
      hover.style.opacity = seen && t < 2.3 ? 1 : 0;
      if (seen) { Object.assign(hover.style, { left: `${seen.x}px`, top: `${seen.y}px`, width: `${seen.w}px`, height: `${seen.h}px` }); hover.firstChild.textContent = seen.name; hover.classList.toggle('low', seen.y < 24); }
    }
    const [x, y] = [0, 1].map((i) => mix(mix(mix([x0, y0][i], a[i], aim), b[i], p), [go.x + go.w * .6, go.y + go.h * .5][i], press));
    ptr.style.transform = `translate(${x}px,${y}px)`;
    // Its shape follows what is under it: a button, the comment's field, the text of the page.
    const open = t > 2.4, covered = open && x > field.x - 14 && x < field.x + field.w + 14 && y > field.y - 12 && y < go.y + go.h + 12;
    ptr.classList.toggle('link', open && inside(go, x, y));
    ptr.classList.toggle('beam', covered ? inside(field, x, y) : lines.some((l) => inside(l, x, y)));
    canvas.send(`${from}-${to}`, t > 5.45 && t < 6.4 ? step(t, 5.45, 6.4) : null);
  };
}

const HOOKS = {
  eta: (self, canvas) => {
    const web = canvas.panes.web.el.querySelector('.web'), badge = web.querySelector('[data-pick]');
    badge.innerHTML = '<span></span>';
    const row = badge.closest('tr');
    const small = self.when(/viewport/), fix = self.when(/table.css/, true), shots = [self.when(/pane shot/) + .6, fix + .6];
    const run = point(self, canvas, { from: 'web', to: 'eta', target: 'tr:has([data-pick])', tour: ['.bar1', '.kpis', '.mapbox'], agent: 'claude', text: 'Marta is 12 minutes behind. This should say late.', sent: /board\.tsx:12/, fixed: /test eta/,
      mark: (b, p, at, t) => { row.style.setProperty('--picked', p * (1 - step(t, 6, 6.5))); },
      on: (b, done) => { badge.firstChild.textContent = done ? '12 min late' : 'on time'; badge.classList.toggle('late', done); } });
    // Then the same page at a phone's size.
    return (t) => {
      web.classList.toggle('narrow', t > small + .4);
      web.classList.toggle('stacked', t > fix + .2);
      run(t); // after the page has its size back, it is measured
      web.style.filter = shots.some((s) => t > s && t < s + .22) ? 'brightness(1.4)' : '';
    };
  },
  slide: (self, canvas) => {
    const phone = canvas.panes.phone.el, body = phone.querySelector('.body');
    body.insertAdjacentHTML('beforeend', '<i class="box"></i>');
    const box = body.lastChild, move = slider(body), scr = body.querySelector('.screen'), dot = body.querySelector('.tap'), note = body.querySelector('[data-note]'), old = note.textContent, said = 'left with neighbour';
    const swipe = self.when(/pane swipe/), tap = self.when(/pane tap/), type = self.when(/pane type/), seen = self.when(/pane type/, true), fixed = self.when(/note.tsx/, true);
    const run = point(self, canvas, { from: 'phone', to: 'slide', target: '.slide', drag: 'box', agent: 'claude', text: 'Too easy to hit by accident. Make it a slide.', sent: /Annotated screenshot/, fixed: /apps\/driver\/stop.tsx/,
      mark: (b, p, at, t) => { Object.assign(box.style, { opacity: p ? 1 - step(t, 6, 6.5) : 0, left: `${at.x - 6}px`, top: `${at.y - 6}px`, width: `${(at.w + 12) * p}px`, height: `${(at.h + 12) * p}px` }); },
      on: (b, done) => b.classList.toggle('slid', done && self.now > swipe - .4) });
    // After the fix it goes through the stop like a driver: every tap lands where its command says, in device points.
    return (t) => {
      self.now = t;
      run(t);
      const s = step(t, swipe + .4, swipe + 1.5), tapping = t > tap && t < type;
      const on = tapping ? step(t, tap + .3, tap + .7) * (1 - step(t, tap + 1.2, tap + 1.6)) : step(t, swipe, swipe + .3) * (1 - step(t, swipe + 1.6, swipe + 1.9));
      move(s);
      dot.style.opacity = on;
      dot.style.transform = `translate(${tapping ? 201 : mix(60, 340, s)}px,${tapping ? 604 : 798}px) scale(${1.25 - .25 * on})`;
      const typed = said.slice(0, Math.round(said.length * clamp((t - type - .2) / 1.6)));
      note.textContent = t < tap + .8 ? old : t > fixed ? said : typed.length > 12 ? `${typed.slice(0, 12)}…` : typed || ' ';
      scr.style.filter = t > seen && t < seen + .25 ? 'brightness(1.5)' : '';
      if (t > tap) canvas.send('phone-slide', wave(t, [tap, type]));
    };
  },
  // The plan opens as a pane beside its agent, takes a comment on one line and comes back with a step more.
  plan: (self, canvas) => {
    const { el } = canvas.panes.page, wire = canvas.wires['page-plan'].g, m = el.querySelector('[data-mark]'), open = self.when(/partial-refunds\.md/) + .4;
    const run = point(self, canvas, { from: 'page', to: 'plan', target: '[data-mark]', drag: 'text', agent: 'claude', text: 'Also refuse it after 90 days.', sent: /after 90 days/, fixed: /orders\.ts/,
      mark: (b, p, at, t) => m.style.setProperty('--m', `${p * (1 - step(t, 7, 7.6)) * 100}%`),
      on: (b, done) => b.classList.toggle('revised', done) });
    return (t) => {
      const p = calm ? 1 : step(t, open, open + .5);
      el.style.opacity = wire.style.opacity = p;
      el.style.scale = .96 + .04 * p;
      run(t);
    };
  },
  resume: (self, canvas) => {
    const page = canvas.panes.pdf.el.querySelector('.paper'), m = page.querySelector('mark'), first = self.when(/compile resume\.typ$/, true), more = self.when(/--pages/, true);
    const run = point(self, canvas, { from: 'pdf', to: 'resume', target: '[data-line] mark', drag: 'text', agent: 'claude', text: 'I moved 178 endpoints from Flask to FastAPI in three weeks. Write that here.', sent: /page 1/, fixed: /compile resume\.typ$/,
      mark: (b, p, at, t) => m.style.setProperty('--m', `${p * 100}%`),
      on: () => { page.dataset.v = self.now > more ? 2 : self.now > first ? 1 : 0; } });
    // Zoomed in on the line, so what changes in it can be read.
    const zoom = self.when(/page 1/) - 7.1;
    return (t) => { self.now = t; page.style.scale = 1 + .4 * (calm ? 1 : step(t, zoom, zoom + .7)); run(t); };
  },
  worker: (self, canvas) => { const a = self.when(/pane read/); return (t) => canvas.send('compose-worker', t > a && t < a + 1.3 ? step(t, a, a + 1.3) : null); },

  // The wire is drawn as the page opens, then Codex is played from Claude's clock, so a message leaves one and
  // lands in the other.
  release: (self, canvas) => {
    const other = () => canvas.panes.search.el.querySelector('.tui').tui, out = [self.when(/send t2 "Review/), self.when(/send t2 "Fixed/)];
    const { path, from, to } = canvas.wires['release-search'];
    let shift, back;
    return (t) => {
      const p = step(t, self.here + .2, self.here + 1.5);
      path.style.strokeDasharray = 1;
      path.style.strokeDashoffset = 1 - p;
      from.style.opacity = p > 0 ? 1 : 0;
      to.style.opacity = p === 1 ? 1 : 0;
      if (shift === undefined) {
        shift = out[0] + 1.6 - other().when(/Review my refund/);
        back = [other().when(/send t1 "Lock/) + shift, other().when(/send t1 "No findings/) + shift];
      }
      other().seek(t - shift);
      const go = out.find((a) => t > a + .4 && t < a + 1.6), home = back.find((a) => t > a + .4 && t < a + 1.6);
      canvas.send('release-search', go ? step(t, go + .4, go + 1.6) : home ? 1 - step(t, home + .4, home + 1.6) : null);
    };
  },
};
const wave = (t, starts) => { const a = starts.find((s) => t > s && t < s + .8); return a === undefined ? null : step(t, a, a + .8); };
const slider = (root) => {
  const knob = root.querySelector('.knob'), words = root.querySelector('.slide .new');
  return (p) => { knob.style.transform = `translateX(${p * 290}px)`; words.textContent = p > .95 ? 'Delivered' : 'Slide when delivered'; };
};
// How many terminal cells a pane of this size holds.
const grid = (w, h) => [Math.floor((w - 34) / 8.5), Math.floor((h - 52) / 18.5)];
// Draws a pane at its new size: the phone scales with it and an agent's terminal reflows.
export function sizePane(p) {
  Object.assign(p.el.style, { width: `${p.w}px`, height: `${p.h}px` });
  p.el.querySelector('.sim')?.style.setProperty('--k', Math.min((p.h - 60) / 904, (p.w - 20) / 432));
  p.el.querySelector('.tui')?.tui.resize(...grid(p.w, p.h));
}

/* Starts every agent and log inside a canvas. */
export function play(canvas, { drive = {}, onState } = {}) {
  const ready = []; // scenes start once every agent is there: one may drive another
  for (const el of canvas.root.querySelectorAll('[data-tui]')) {
    const name = el.dataset.tui, pane = el.closest('.pane'), dot = pane.querySelector('.st'), p = canvas.panes[pane.dataset.id];
    let hook, self;
    self = tui(el, { ...SESSIONS[name], cols: grid(p.w, p.h)[0], rows: grid(p.w, p.h)[1], driven: name in drive, focused: pane.classList.contains('lit'),
      onState: (s) => { dot.className = `st ${s}`; onState?.(pane.dataset.id, s); },
      onFrame: (t) => hook?.(t) });
    ready.push(() => { hook = HOOKS[name]?.(self, canvas); self.draw(); });
  }
  ready.forEach((start) => start());
  for (const el of canvas.root.querySelectorAll('[data-log]')) log(el);
}

/* Servers that keep printing. The first lines are a start-up; the rest repeat. */
const LOGS = { compose: [COMPOSE, 13, 1500], next: [NEXT, 5, 1900], tests: [TESTS, 12, 1300] };
function log(el) {
  const [lines, from, every] = LOGS[el.dataset.log];
  el.innerHTML = lines.map(logLine).join('');
  if (calm) return;
  let i = from, timer = 0;
  new IntersectionObserver(([e]) => {
    clearInterval(timer);
    timer = e.isIntersecting && setInterval(() => { el.insertAdjacentHTML('beforeend', logLine(lines[i])); el.firstChild.remove(); i = i + 1 < lines.length ? i + 1 : from; }, every);
  }).observe(el);
}
