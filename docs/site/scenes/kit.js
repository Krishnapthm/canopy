// What every picture in the docs is built from: the landing page's parts, the docked window and one clock.
import { Canvas } from '../../../site/js/canvas.js';
import * as P from '../../../site/js/parts.js';
import { calm, tui } from '../../../site/js/tui.js';

export { calm, P };

const SPACES = [['We', 'wren', 1], ['Ca', 'canopy'], ['Bl', 'blog'], ['No', 'notes']];
const spaces = `<nav class="strip"><span class="space"><b>${P.icon('i-home')}</b>Home</span>${SPACES.map(([mark, name, on]) => `<span class="space ${on ? 'on' : ''}"><b>${mark}</b>${name}</span>`).join('')}<span class="space"><b class="ghost">${P.icon('i-plus')}</b>New</span></nav>`;
const world = (panes) => `<div class="world">${Object.entries(panes).map(([id, p], i) => P.pane({ id, n: i + 1, body: p.agent && P.agentBody(id), ...p })).join('')}</div>`;

/** The docked window around `panes` ({ id: { x, y, w, h, ...pane options } }). */
export const docked = (panes, panel = false) => `<div class="ui docked${panel ? ' with-panel' : ''}"><div class="lamps"><b></b><b></b><b></b></div>
  <div class="top"><span class="ib">${P.icon('i-folder')}</span><span class="tab on">${P.icon('i-canvas')}<span>Canvas</span></span><span class="ib">${P.icon('i-plus')}</span><span class="grow"></span><span class="ib">${P.icon('i-down')}</span><span class="ib">${P.icon('i-chat')}</span></div>
  ${spaces}${panel ? `<div class="files"><div class="seg"><span class="on">Files</span><span>Changes</span><span>Comments</span></div><div class="rows">${P.tree()}</div></div>` : ''}<div class="view"><div class="canvas">${world(panes)}</div>${P.toolbar}</div>
  <div class="foot">${Object.entries(panes).map(([id, p], i) => `<span data-foot="${id}">${i + 1}<i class="st"></i>${P.nameOf(p)}</span>`).join('')}<span class="grow"></span>100%</div></div>`;

/** Only the canvas, for a close-up. */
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
export const agents = (root, panes, scripts) => Object.entries(scripts).map(([id, script]) => {
  const { agent, w, h } = panes[id];
  const marks = root.querySelectorAll(`[data-id="${id}"] .st, [data-foot="${id}"] .st`);
  return tui(root.querySelector(`[data-tui="${id}"]`), { kind: agent, script, cols: Math.floor((w - 34) / 8.5), rows: Math.floor((h - 52) / 18.5), banner: false, driven: true, loop: false,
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
