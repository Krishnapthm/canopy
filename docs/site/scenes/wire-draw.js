// Drawing a wire: the pointer finds a + dot on one pane and drags it onto the other.
import { agents, bare, lay, loop, P } from './kit.js';

const PANES = {
  writer: { agent: 'claude', sub: '~/wren', x: 50, y: 60, w: 330, h: 250 },
  reviewer: { agent: 'codex', sub: '~/wren', x: 520, y: 100, w: 330, h: 250 },
};
const ease = (t, a, b) => { const p = Math.min(1, Math.max(0, (t - a) / (b - a))); return p * p * (3 - 2 * p); };
const between = ([x, y], [u, v], p) => [x + (u - x) * p, y + (v - y) * p];
const REST = [450, 370], INSIDE = [300, 235], DOT = [381, 185], DROP = [640, 250];

export default function wireDraw(root) {
  root.innerHTML = bare(PANES);
  const canvas = lay(root, PANES, [['writer', 'reviewer']]);
  for (const a of agents(root, PANES, { writer: '', reviewer: '' })) a.seek(0);
  const world = root.querySelector('.world'), wire = canvas.wires['writer-reviewer'].g;
  world.insertAdjacentHTML('beforeend', P.pointer);
  const pointer = world.querySelector('.ptr'), panes = Object.keys(PANES).map((id) => canvas.panes[id].el);
  const line = canvas.svg.appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'path'));
  line.setAttribute('class', 'live');
  pointer.style.opacity = 1;
  return loop(root, 7.5, 7, (t) => {
    const at = t < 1.1 ? between(REST, INSIDE, ease(t, .2, 1.1)) : t < 2 ? between(INSIDE, DOT, ease(t, 1.3, 2)) : t < 5 ? between(DOT, DROP, ease(t, 2.4, 3.7)) : between(DROP, REST, ease(t, 5.2, 6.2));
    const dragging = t >= 2.4 && t < 3.9, wired = t >= 3.9;
    pointer.style.transform = `translate(${at[0]}px,${at[1]}px)`;
    pointer.classList.toggle('link', t >= 1.9 && t < 3.9);
    // The dots show on the pane under the pointer, as in the app.
    panes[0].classList.toggle('hot', t > .8 && t < 2.6);
    panes[1].classList.toggle('hot', wired && t < 5.7);
    wire.style.display = wired ? '' : 'none';
    const middle = (DOT[0] + at[0]) / 2;
    line.setAttribute('d', dragging ? `M${DOT}C${middle},${DOT[1]} ${middle},${at[1]} ${at}` : '');
  });
}
