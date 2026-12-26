// The window visitors can play with: drag a pane by its header and the others make room, or pan the
// canvas. Positions are app pixels, set as --x, --y (a pane) and --px, --py (the canvas); claude.css turns
// them into places, so nothing is scaled and the text stays sharp. The page already shows every pane in
// place, so without this script the window is a picture.
const app = document.querySelector("[data-app]");
const stage = app.parentElement;
const GAP = 24;
const narrow = matchMedia("(max-width: 720px)");
const still = matchMedia("(prefers-reduced-motion: reduce)");
const LINKS = [["claude", "codex"], ["docs", "browser"], ["docs", "sim"]];

const panes = [...app.querySelectorAll("[data-pane]")].map((el) => ({ el, id: el.dataset.pane }));
const byId = Object.fromEntries(panes.map((p) => [p.id, p]));
const view = { x: 0, y: 0 };
let bounds, zoom, names;

// --- wires --------------------------------------------------------------------------------------------
const NS = "http://www.w3.org/2000/svg";
const edges = app.querySelector("[data-edges]");
edges.replaceChildren(); // the page draws the first wire itself, for when this script does not run
const links = LINKS.map(([a, b]) => {
  const add = (tag, attrs) => {
    const el = edges.appendChild(document.createElementNS(NS, tag));
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
    return el;
  };
  return { a: byId[a], b: byId[b], path: add("path", { class: "wire" }), ends: [0, 1].map(() => add("circle", { class: "wire-end", r: 3 })) };
});
// A wire leaves the side of one pane that faces the other, level at both ends. Panes that share a column
// are joined bottom to top.
function drawLinks() {
  for (const { a, b, path, ends } of links) {
    const A = a.drawn, B = b.drawn, across = B.x >= A.x + a.w - 40 || A.x >= B.x + b.w - 40;
    const [axis, size, other, breadth] = across ? ["x", "w", "y", "h"] : ["y", "h", "x", "w"];
    const flip = B[axis] < A[axis];
    const end = (p, at, out) => ({ [axis]: at[axis] + (out ? p[size] : 0), [other]: at[other] + p[breadth] / 2 });
    const p1 = end(a, A, !flip), p2 = end(b, B, flip);
    const pull = Math.max(Math.abs(p2[axis] - p1[axis]) / 2, 16) * (flip ? -1 : 1);
    const c1 = { ...p1, [axis]: p1[axis] + pull }, c2 = { ...p2, [axis]: p2[axis] - pull };
    path.setAttribute("d", `M${p1.x} ${p1.y}C${c1.x} ${c1.y} ${c2.x} ${c2.y} ${p2.x} ${p2.y}`);
    [p1, p2].forEach((p, i) => { ends[i].setAttribute("cx", p.x); ends[i].setAttribute("cy", p.y); });
  }
}

// --- placing ------------------------------------------------------------------------------------------
// The pane's drawn position, which GSAP tweens while it glides, so wires follow it.
function paint(p) {
  p.el.style.setProperty(names[0], p.drawn.x);
  p.el.style.setProperty(names[1], p.drawn.y);
}
function place(p) {
  gsap.killTweensOf(p.drawn);
  p.drawn.x = p.x;
  p.drawn.y = p.y;
  paint(p);
}
function glide(p) {
  if (still.matches) { place(p); drawLinks(); return; }
  gsap.to(p.drawn, { x: p.x, y: p.y, duration: .32, ease: "power3.out", overwrite: true, onUpdate: () => { paint(p); drawLinks(); } });
}
function pan(x, y) {
  const room = (at, size) => Math.max(-size * .6, Math.min(size * .6, at));
  view.x = room(x, bounds.x1 * zoom);
  view.y = room(y, bounds.y1 * zoom);
  app.style.setProperty("--px", view.x);
  app.style.setProperty("--py", view.y);
}
// Screen px per app pixel.
const unit = () => app.offsetWidth / (narrow.matches ? 420 : 1440);

// Reads the layout for this width from the page: the wide and the narrow window have their own.
function setup() {
  names = narrow.matches ? ["--nx", "--ny"] : ["--x", "--y"];
  zoom = +getComputedStyle(stage).getPropertyValue("--z");
  for (const p of panes) {
    const { style } = [...p.el.querySelectorAll("svg.ui")].find((el) => getComputedStyle(el).display !== "none");
    p.w = +style.getPropertyValue("--w");
    p.h = +style.getPropertyValue("--h");
    p.x = +p.el.style.getPropertyValue(names[0]);
    p.y = +p.el.style.getPropertyValue(names[1]);
    p.drawn = { x: p.x, y: p.y };
  }
  bounds = { x0: -300, y0: -200, x1: Math.max(...panes.map((p) => p.x + p.w)) + 300, y1: Math.max(...panes.map((p) => p.y + p.h)) + 200 };
  pan(0, 0);
  drawLinks();
}

// --- making room: no two panes overlap ------------------------------------------------------------------
// True when `a` and `b` (plus the gap) overlap.
const touching = (a, b) =>
  Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x) + GAP > 0 &&
  Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) + GAP > 0;
// The free spot nearest (x, y) for pane `p`, clear of every `settled` box and inside the bounds, or null.
// The candidates are (x, y) itself and positions flush against each settled box or the canvas edge.
function nearestFree(p, x, y, settled) {
  const b = bounds;
  const free = (cx, cy) => cx >= b.x0 && cx + p.w <= b.x1 && cy >= b.y0 && cy + p.h <= b.y1 &&
    !settled.some((s) => touching(s, { x: cx, y: cy, w: p.w, h: p.h }));
  if (free(x, y)) return [x, y];
  const xs = [x, b.x0, b.x1 - p.w, ...settled.flatMap((s) => [s.x + s.w + GAP, s.x - GAP - p.w, s.x])];
  const ys = [y, b.y0, b.y1 - p.h, ...settled.flatMap((s) => [s.y + s.h + GAP, s.y - GAP - p.h, s.y])];
  let best = null, cost = Infinity;
  for (const cx of xs) for (const cy of ys) {
    const c = Math.hypot(cx - x, cy - y);
    if (c < cost && free(cx, cy)) { best = [cx, cy]; cost = c; }
  }
  return best;
}
const orders = (list) => list.length < 2 ? [list] :
  list.flatMap((p, i) => orders([...list.slice(0, i), ...list.slice(i + 1)]).map((rest) => [p, ...rest]));

// Lays the other panes out around `dragged`, starting from `home`. Every order is tried (at most four
// neighbours), so the arrangement that moves them least wins. Returns false, changing nothing, when no
// order leaves every pane clear.
function makeRoom(dragged, home) {
  let best = null;
  for (const order of orders(panes.filter((p) => p !== dragged))) {
    const settled = [dragged], spots = [];
    let cost = 0;
    for (const p of order) {
      const [hx, hy] = home.get(p);
      const spot = nearestFree(p, hx, hy, settled);
      if (!spot) { cost = Infinity; break; }
      cost += Math.hypot(spot[0] - hx, spot[1] - hy);
      if (cost >= (best?.cost ?? Infinity)) break; // already worse than the best order
      spots.push([p, spot]);
      settled.push({ x: spot[0], y: spot[1], w: p.w, h: p.h });
    }
    if (cost < (best?.cost ?? Infinity)) best = { cost, spots };
  }
  if (!best) return false;
  for (const [p, [x, y]] of best.spots) { p.x = x; p.y = y; }
  return true;
}

// --- input --------------------------------------------------------------------------------------------
// The primary button drags a pane by its header, or pans from anywhere else. The middle button always pans.
let active = false;
app.addEventListener("pointerdown", (event) => {
  if (active || !event.isPrimary || (event.button !== 0 && event.button !== 1)) return;
  const head = event.button === 0 && event.target.closest(".pane-head");
  const { clientX: sx, clientY: sy, pointerId } = event;
  const move = head ? dragPane(byId[head.parentElement.dataset.pane], sx, sy) : dragCanvas(sx, sy);
  if (event.button === 1) event.preventDefault();
  active = true;
  app.setPointerCapture(pointerId);
  const update = (e) => { if (e.pointerId === pointerId) move.update(e); };
  const end = (e) => {
    if (e.pointerId !== pointerId) return;
    move.end();
    active = false;
    app.removeEventListener("pointermove", update);
    app.removeEventListener("lostpointercapture", end);
  };
  app.addEventListener("pointermove", update);
  app.addEventListener("lostpointercapture", end);
});
for (const type of ["mousedown", "auxclick"]) app.addEventListener(type, (event) => { if (event.button === 1) event.preventDefault(); });

function dragCanvas(sx, sy) {
  const { x, y } = view, k = unit();
  app.classList.add("panning");
  return {
    update: (e) => pan(x + (e.clientX - sx) / k, y + (e.clientY - sy) / k),
    end: () => app.classList.remove("panning"),
  };
}

function dragPane(pane, sx, sy) {
  const { x: ox, y: oy } = pane.drawn, k = unit() * zoom;
  // Each move starts from the original layout, so neighbours return as the dragged pane moves on.
  const home = new Map(panes.map((p) => [p, [p.x, p.y]]));
  let good = home, fits = true;
  pane.el.classList.add("lifted");
  gsap.killTweensOf(pane.drawn);
  return {
    update(e) {
      pane.x = Math.min(Math.max(ox + (e.clientX - sx) / k, bounds.x0), bounds.x1 - pane.w);
      pane.y = Math.min(Math.max(oy + (e.clientY - sy) / k, bounds.y0), bounds.y1 - pane.h);
      const previous = panes.map((p) => [p.x, p.y]);
      fits = makeRoom(pane, home);
      if (fits) good = new Map(panes.map((p) => [p, [p.x, p.y]]));
      else for (const p of panes) if (p !== pane) [p.x, p.y] = good.get(p);
      place(pane);
      panes.forEach((p, i) => { if (p !== pane && (p.x !== previous[i][0] || p.y !== previous[i][1])) glide(p); });
      drawLinks();
    },
    end() {
      if (!fits) { [pane.x, pane.y] = good.get(pane); glide(pane); }
      pane.el.classList.remove("lifted");
    },
  };
}

// Horizontal trackpad and Shift-scroll pan. Plain vertical scroll stays with the page.
app.addEventListener("wheel", (event) => {
  const { deltaX, deltaY, deltaMode, shiftKey, ctrlKey, metaKey } = event;
  if (active || ctrlKey || metaKey || (!shiftKey && Math.abs(deltaX) <= Math.abs(deltaY))) return;
  const dx = deltaX || deltaY;
  if (!dx) return;
  event.preventDefault();
  event.stopPropagation(); // keep diagonal trackpad gestures away from the page's Lenis handler
  pan(view.x - dx * (deltaMode === 1 ? 16 : deltaMode === 2 ? app.offsetWidth : 1) / unit(), view.y);
}, { passive: false });

app.addEventListener("keydown", (event) => {
  const offset = { ArrowLeft: [80, 0], ArrowRight: [-80, 0], ArrowUp: [0, 80], ArrowDown: [0, -80] }[event.key];
  if (!offset || active || event.ctrlKey || event.metaKey || event.altKey) return;
  event.preventDefault();
  pan(view.x + offset[0], view.y + offset[1]);
});

narrow.addEventListener("change", setup);
setup();
