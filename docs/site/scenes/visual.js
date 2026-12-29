import { agents, bare, lay, P } from './kit.js';

const PANES = {
  agent: { agent: 'claude', sub: '~/wren', x: 140, y: 690, w: 500, h: 300 },
  visual: { icon: 'i-canvas', title: 'dispatch', sub: 'latest', x: 40, y: 40, w: 700, h: 570, body: `<div class="web">${P.dispatch}</div>` },
};
const SCRIPT = `> Draw a mockup of the dispatch screen.
read src/routes/dispatch.ts
$ write .canopy/visuals/dispatch/index.html
* The dispatch mockup is ready to review.
done
wait 1
here`;
export default function visual(root) {
  root.classList.add('visual-scene');
  root.innerHTML = bare(PANES);
  lay(root, PANES, [['agent', 'visual']]);
  for (const agent of agents(root, PANES, { agent: SCRIPT })) agent.seek(agent.here);
  return () => {};
}
