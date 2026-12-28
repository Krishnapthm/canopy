// The canvas: a camera over a world of panes and the wires between them. Sections move the camera and the
// panes and call render(); with `live`, a mouse can drag panes, pan and pinch too.
const SVG = 'http://www.w3.org/2000/svg';
export const lerp = (a, b, p) => a + (b - a) * p;
// Zoom changes by ratio, so a camera move looks even all the way.
export const mixCam = (a, b, p) => ({ x: lerp(a.x, b.x, p), y: lerp(a.y, b.y, p), z: a.z * (b.z / a.z) ** p });

export class Canvas {
  // panes: { id: { x, y, w, h } } in world pixels; wires: [[from, to], ...].
  constructor(root, panes, wires = []) {
    this.root = root;
    this.world = root.querySelector('.world');
    this.cam = { x: 0, y: 0, z: 1 }; // the world point at the middle of the view, and the zoom
    this.panes = panes;
    for (const [id, p] of Object.entries(panes)) { p.el = this.world.querySelector(`[data-id="${id}"]`); p.s = 1; }
    this.svg = document.createElementNS(SVG, 'svg');
    this.svg.setAttribute('class', 'wires');
    this.svg.setAttribute('aria-hidden', 'true');
    this.world.prepend(this.svg);
    this.wires = {};
    for (const [a, b] of wires) this.wire(a, b);
  }
  wire(a, b) {
    const g = this.svg.appendChild(document.createElementNS(SVG, 'g'));
    g.innerHTML = '<path pathLength="1"/><circle r="3.500"/><circle r="3.500"/><circle class="msg" r="8"/>';
    const [path, from, to, msg] = g.children;
    return this.wires[`${a}-${b}`] = { a, b, g, path, from, to, msg, at: null };
  }
  // Puts a message on a wire, 0 at its start and 1 at its end; null takes it off.
  send(key, at) { const w = this.wires[key]; w.at = at; this.place(w); }
  place(w) {
    w.msg.style.opacity = w.at === null ? 0 : 1;
    if (w.at === null) return;
    const p = w.path.getPointAtLength(w.path.getTotalLength() * w.at);
    w.msg.setAttribute('transform', `translate(${p.x} ${p.y})`);
  }
  // The camera that shows a world rectangle inside the view, clear of `pad` {l, r, t, b}.
  fit([x, y, w, h], pad = {}, max = 1.2) {
    const { l = 0, r = 0, t = 0, b = 0 } = pad, W = this.root.clientWidth, H = this.root.clientHeight;
    const z = Math.min(max, (W - l - r) / w, (H - t - b) / h);
    return { x: x + w / 2 - (l - r) / 2 / z, y: y + h / 2 - (t - b) / 2 / z, z };
  }
  bounds(ids = Object.keys(this.panes)) {
    const ps = ids.map((id) => this.panes[id]), x = Math.min(...ps.map((p) => p.x)), y = Math.min(...ps.map((p) => p.y));
    return [x, y, Math.max(...ps.map((p) => p.x + p.w)) - x, Math.max(...ps.map((p) => p.y + p.h)) - y];
  }
  render() {
    const { x, y, z } = this.cam, tx = this.root.clientWidth / 2 - x * z, ty = this.root.clientHeight / 2 - y * z;
    this.world.style.transform = `translate(${tx}px,${ty}px) scale(${z})`;
    const dot = 22 * (z < .55 ? z * 2 : z);
    this.root.style.backgroundSize = `${dot}px ${dot}px`;
    this.root.style.backgroundPosition = `${tx}px ${ty}px`;
    for (const p of Object.values(this.panes)) p.el.style.transform = `translate(${p.x}px,${p.y}px)`;
    for (const w of Object.values(this.wires)) {
      const a = this.panes[w.a], b = this.panes[w.b], dx = b.x + b.w / 2 - a.x - a.w / 2, dy = b.y + b.h / 2 - a.y - a.h / 2;
      const gapX = Math.abs(dx) - (a.w + b.w) / 2, gapY = Math.abs(dy) - (a.h + b.h) / 2, flat = gapX > gapY; // leave from the sides that face
      const s = Math.sign(flat ? dx : dy) || 1;
      const p = flat ? [a.x + (s > 0 ? a.w : 0), a.y + a.h / 2] : [a.x + a.w / 2, a.y + (s > 0 ? a.h : 0)];
      const q = flat ? [b.x + (s > 0 ? 0 : b.w), b.y + b.h / 2] : [b.x + b.w / 2, b.y + (s > 0 ? 0 : b.h)];
      const c = Math.max(24, Math.abs(flat ? q[0] - p[0] : q[1] - p[1]) / 2) * s;
      w.path.setAttribute('d', flat ? `M${p}C${p[0] + c},${p[1]} ${q[0] - c},${q[1]} ${q}` : `M${p}C${p[0]},${p[1] + c} ${q[0]},${q[1] - c} ${q}`);
      w.from.setAttribute('cx', p[0]); w.from.setAttribute('cy', p[1]); w.to.setAttribute('cx', q[0]); w.to.setAttribute('cy', q[1]);
      if (w.at !== null) this.place(w);
    }
  }
  // Mouse only: a finger on the canvas scrolls the page. `can()` says whether it is the visitor's turn.
  live(can, changed) {
    this.root.addEventListener('pointerdown', (e) => {
      if (e.pointerType !== 'mouse' || e.button || !can() || e.target.closest('button')) return;
      const id = e.target.closest('.pane')?.dataset.id, what = id ? this.panes[id] : this.cam, k = id ? 1 : -1;
      const x0 = e.clientX, y0 = e.clientY, { x, y } = what;
      e.preventDefault();
      this.root.setPointerCapture(e.pointerId);
      if (id) { what.el.classList.add('held'); what.el.style.zIndex = this.top = (this.top || 1) + 1; }
      const move = (m) => { what.x = x + k * (m.clientX - x0) / this.cam.z; what.y = y + k * (m.clientY - y0) / this.cam.z; changed(); };
      const up = () => { this.root.removeEventListener('pointermove', move); what.el?.classList.remove('held'); };
      this.root.addEventListener('pointermove', move);
      this.root.addEventListener('lostpointercapture', up, { once: true });
    });
    this.root.addEventListener('wheel', (e) => { // a pinch arrives as ctrl+wheel; plain scrolling stays the page's
      if (!(e.ctrlKey || e.metaKey) || !can()) return;
      e.preventDefault();
      e.stopPropagation();
      const box = this.root.getBoundingClientRect(), px = e.clientX - box.left - box.width / 2, py = e.clientY - box.top - box.height / 2;
      const z = Math.min(1.6, Math.max(.2, this.cam.z * Math.exp(-e.deltaY * .008)));
      this.cam.x += px / this.cam.z - px / z; this.cam.y += py / this.cam.z - py / z; this.cam.z = z;
      changed();
    }, { passive: false });
  }
}
