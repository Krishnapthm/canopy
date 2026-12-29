import { agents, bare, lay, P } from './kit.js';

const PANES = {
  writer: { agent: 'claude', sub: '~/wren', x: 25, y: 25, w: 425, h: 385 },
  reviewer: { agent: 'codex', sub: '~/wren', x: 450, y: 25, w: 425, h: 385 },
  shell: { icon: 'i-term', title: 'zsh', sub: '~/wren', x: 25, y: 410, w: 425, h: 215, body: `<div class="log">${['sam@MacBook-Air wren % bun test', '', '✓ login limits attempts per account', '✓ dispatch shows active orders', '', '2 pass, 0 fail'].map(P.logLine).join('')}</div>` },
  server: { icon: 'i-term', title: 'zsh', sub: '~/wren', x: 450, y: 410, w: 425, h: 215, body: `<div class="log">${['sam@MacBook-Air wren % bun run dev', '', '  Local: http://localhost:3000', '  Ready', '  GET /dispatch 200', '  GET /orders 200'].map(P.logLine).join('')}</div>` },
};
const SCRIPTS = {
  writer: `> Add a limit to login attempts.\nedit src/routes/login.ts\n* Login now limits attempts per account.\ndone\nwait 1\nhere`,
  reviewer: `> Review the login change.\nread src/routes/login.ts\n* The limit is per account. The change looks good.\ndone\nwait 1\nhere`,
};
export default function tileView(root) {
  root.classList.add('tile-scene');
  root.innerHTML = bare(PANES);
  lay(root, PANES);
  for (const agent of agents(root, PANES, SCRIPTS)) agent.seek(agent.here);
  return () => {};
}
