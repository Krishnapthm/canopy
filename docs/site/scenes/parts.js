// The words for the parts of a docked window, one at a time.
import { agents, docked, lay, loop } from './kit.js';

const PANES = {
  writer: { agent: 'claude', sub: '~/wren', x: 30, y: 55, w: 500, h: 300 },
  reviewer: { agent: 'codex', sub: '~/wren', x: 90, y: 465, w: 500, h: 300 },
};
const SCRIPTS = {
  writer: `> Add a limit to login attempts.
edit src/routes/login.ts
* Login now limits attempts per account.
done
wait 1
here`,
  reviewer: `> Review the login change.
read src/routes/login.ts
* The limit is per account. The change looks good.
done
wait 1
here`,
};
const LABELS = [
  ['space', 12, 186, '.space.on'],
  ['canvas', 555, 53, '.canvas'],
  ['pane', 826, 230, '[data-id="writer"]'],
  ['wire', 652, 436, '.wires path'],
  ['tab', 270, 10, '.top .tab.on'],
  ['side panel', 298, 450, '.files'],
];

export default function parts(root) {
  root.classList.add('parts');
  root.innerHTML = docked(PANES, true);
  root.querySelector('.docked').insertAdjacentHTML('beforeend', LABELS.map(([name, x, y]) => `<span class="label" style="left:${x}px;top:${y}px">${name}</span>`).join(''));
  lay(root, PANES, [['writer', 'reviewer']]);
  for (const agent of agents(root, PANES, SCRIPTS)) agent.seek(agent.here);
  const labels = root.querySelectorAll('.label');
  const targets = LABELS.map(([, , , selector]) => root.querySelector(selector));
  let before;
  return loop(root, 16, 14, (t) => {
    const at = t < 12 ? Math.floor(t / 2) : -1;
    if (at === before) return;
    labels.forEach((label, i) => label.classList.toggle('on', at === -1 || i === at));
    targets.forEach((target, i) => target.classList.toggle('focus', i === at));
    before = at;
  });
}
