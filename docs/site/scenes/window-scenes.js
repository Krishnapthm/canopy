import { agents, docked, lay, P } from './kit.js';

const panes = (closed, islands) => ({
  writer: { agent: 'claude', sub: '~/wren', x: 14, y: 20, w: closed ? 900 : islands ? 395 : 420, h: 380 },
  reviewer: { agent: 'codex', sub: '~/wren', x: 14, y: 430, w: closed ? 900 : islands ? 395 : 420, h: 380 },
});
const scripts = {
  writer: `> Fix the refund limit.\nread src/routes/refunds.ts\nedit src/routes/refunds.ts\n* Refunds cannot exceed the order total.\ndone\nwait 1\nhere`,
  reviewer: `> Review the refund change.\nread src/routes/refunds.ts\n* The limit is per order. The change looks good.\ndone\nwait 1\nhere`,
};
const chat = () => P.chat(`<p class="me">Fix the refund limit and get a review.</p>${P.did('Started Claude Code')}${P.did('Started Codex')}<p>Claude Code fixed the limit. Codex reviewed the change.</p>`, 2);
const hints = `<div class="empty-hints"><div>New terminal <kbd>N</kbd></div><div>New agent <kbd>⇧</kbd> <kbd>N</kbd></div><div>Go to pane <kbd>⌘</kbd> <kbd>K</kbd></div><div>Command palette <kbd>⇧</kbd> <kbd>⌘</kbd> <kbd>P</kbd></div><div>Fit all panes <kbd>F</kbd></div></div>`;

export function windowScene(root, mode) {
  const empty = mode === 'empty-space', islands = mode.startsWith('islands'), closed = mode === 'islands-closed';
  const shown = empty ? {} : panes(closed, islands);
  root.classList.add('window-scene', mode);
  root.innerHTML = docked(shown, !closed);
  const ui = root.querySelector('.ui');
  ui.querySelector('.lamps').replaceChildren();
  if (islands) {
    ui.classList.add('island-window');
    if (closed) ui.querySelector('.strip').remove();
  }
  if (empty) {
    ui.querySelector('.view').insertAdjacentHTML('beforeend', hints);
    [...ui.querySelector('.rows').children].slice(12).forEach((row) => row.remove());
  }
  if (!empty && !closed) ui.insertAdjacentHTML('beforeend', chat());
  if (!empty) {
    lay(root, shown);
    for (const agent of agents(root, shown, scripts)) agent.seek(agent.here);
  }
  return () => {};
}
