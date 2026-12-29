import { P } from './kit.js';

export default function undo(root) {
  root.classList.add('action-closeup');
  root.innerHTML = `<div class="ui"><div class="action-subject">${P.did('Started Codex, wired 1 to 2')}</div></div>`;
  return () => {};
}
