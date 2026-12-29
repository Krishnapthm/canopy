import { P } from './kit.js';

const CARDS = [['i-claude', 'Claude Code'], ['i-codex', 'Codex'], ['i-term', 'zsh'], ['i-term', 'zsh']];
export default function switcher(root) {
  root.classList.add('switcher-scene');
  root.innerHTML = `<div class="ui"><div class="canvas"></div><div class="switcher isle">${CARDS.map(([icon, name], i) => `<div class="switch-card ${i === 0 ? 'on' : ''}"><span class="switch-number">${i + 1}</span>${P.icon(icon)}<span>${name}</span></div>`).join('')}</div></div>`;
  return () => {};
}
