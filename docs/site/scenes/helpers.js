import { bare, lay, P } from './kit.js';

const log = (lines) => `<div class="log">${lines.map(P.logLine).join('')}</div>`;
const PANES = {
  parent: { agent: 'claude', sub: '~/wren', x: 35, y: 215, w: 390, h: 385, body: log(['❯ Check the refund change.', '', '● Bash(canopy spawn codex', '  --name api -- Check the refund', '  API.)', '● Bash(canopy spawn codex', '  --name web -- Check the refund', '  dialog.)', '', '{g|●} Two helpers are checking the change.', '', '<hc from="t2 codex">', 'API refund checks pass.', '</hc>']) },
  api: { agent: 'codex', sub: '~/wren', x: 475, y: 35, w: 390, h: 310, body: log(['❯ Check the refund API.', '', '● Read services/api/refund.ts', '● Run API tests', '', 'API refund checks pass.', '', '$ canopy send t1', '  "API refund checks pass."']) },
  web: { agent: 'codex', sub: '~/wren', x: 475, y: 450, w: 390, h: 310, body: log(['❯ Check the refund dialog.', '', '● Read apps/web/orders/refund.tsx', '● Run web tests', '', 'Checking the amount field.']) },
};
export default function helpers(root) {
  root.classList.add('helpers-scene');
  root.innerHTML = bare(PANES);
  lay(root, PANES, [['parent', 'api'], ['parent', 'web']]);
  return () => {};
}
