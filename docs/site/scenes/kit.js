// What the moving pictures are built from: the landing page's parts and one clock.
import { Canvas } from '../../../site/js/canvas.js';
import * as P from '../../../site/js/parts.js';
import { calm, tui } from '../../../site/js/tui.js';

export { calm, P };

const world = (panes) => `<div class="world">${Object.entries(panes).map(([id, p], i) => P.pane({ id, n: i + 1, body: p.agent && P.agentBody(id), ...p })).join('')}</div>`;

/** The canvas around `panes` ({ id: { x, y, w, h, ...pane options } }). */
export const bare = (panes) => `<div class="ui"><div class="canvas">${world(panes)}</div></div>`;

/** Puts the panes where they belong, at full size: a pane's x and y count from the canvas's top left corner. */
export function lay(root, panes, wires) {
  const view = root.querySelector('.canvas');
  const canvas = new Canvas(view, Object.fromEntries(Object.entries(panes).map(([id, { x, y, w, h }]) => [id, { x, y, w, h }])), wires);
  canvas.cam = { x: view.clientWidth / 2, y: view.clientHeight / 2, z: 1 };
  canvas.render();
  return canvas;
}

/** Starts the agent in each pane named in `scripts` (the script language is in site/js/tui.js). They move only by step(). */
export const agents = (root, panes, scripts, more) => Object.entries(scripts).map(([id, script]) => {
  const { agent } = panes[id];
  const marks = root.querySelectorAll(`[data-id="${id}"] .st`);
  return tui(root.querySelector(`[data-tui="${id}"]`), { kind: agent, script, banner: false, driven: true, loop: false, ...more,
    onState: (s) => marks.forEach((m) => { m.className = `st ${s}`; }) });
});

/** Runs `frame(t, dt)` for `length` seconds, over and over, while the picture is on screen. A reader who asked for
 *  less motion gets the frame at `still` seconds. Returns what stops it. */
export function loop(root, length, still, frame) {
  if (calm) { frame(still, still); return () => {}; }
  let t = 0, last = 0, id = 0;
  const tick = (now) => {
    id = requestAnimationFrame(tick);
    const dt = Math.min(0.1, (now - last) / 1000);
    last = now;
    t += dt;
    if (t >= length) t = 0;
    frame(t, dt);
  };
  const seen = new IntersectionObserver(([e]) => { cancelAnimationFrame(id); if (e.isIntersecting) { last = performance.now(); id = requestAnimationFrame(tick); } });
  frame(0, 0);
  seen.observe(root);
  return () => { seen.disconnect(); cancelAnimationFrame(id); };
}
