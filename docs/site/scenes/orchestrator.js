import { agents, bare, lay, P } from './kit.js';

const PANES = {
  writer: { agent: 'claude', sub: '~/wren', x: 25, y: 32, w: 480, h: 290 },
  reviewer: { agent: 'codex', sub: '~/wren', x: 25, y: 350, w: 480, h: 418 },
};
const SCRIPTS = {
  writer: `> Fix the refund limit.\nread src/routes/refunds.ts\nedit src/routes/refunds.ts\n* Refunds cannot exceed the order total.\ndone\nwait 1\nhere`,
  reviewer: `> Review the refund change.\nread src/routes/refunds.ts\n* Checking the limit and its tests.\ndone\nwait 1\nhere`,
};
export default function orchestrator(root) {
  root.classList.add('orchestrator-scene');
  root.innerHTML = bare(PANES);
  root.querySelector('.ui').insertAdjacentHTML('beforeend', P.chat(`<p class="me">Fix the refund limit and get a review.</p>${P.did('Started Claude Code')}${P.did('Started Codex')}<p>Claude Code is fixing the refund limit. Codex is reviewing the change.</p>`, 2));
  lay(root, PANES);
  for (const agent of agents(root, PANES, SCRIPTS)) agent.seek(agent.here);
  return () => {};
}
