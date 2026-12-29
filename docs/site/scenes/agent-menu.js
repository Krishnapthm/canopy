import { P } from './kit.js';

export default function agentMenu(root) {
  root.classList.add('agent-menu-scene');
  root.innerHTML = `<div class="ui"><div class="canvas"></div><div class="card agent-menu-popup"><div class="agent-menu-row on">${P.icon('i-claude', 'mark')}<span>Claude Code</span><em>1</em></div><div class="agent-menu-row">${P.icon('i-codex', 'mark')}<span>Codex</span><em>2</em></div></div>${P.toolbar}</div>`;
  return () => {};
}
