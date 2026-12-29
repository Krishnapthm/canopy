import { P } from './kit.js';

export default function modelMenu(root) {
  root.classList.add('chat-closeup', 'model-scene');
  const rows = [['GPT-6.1-Codex', '1'], ['GPT-6.1-Codex-Mini', '2'], ['Opus 5.6', '✓'], ['Sonnet 5.6', '4'], ['Haiku 5.5', '5']];
  root.innerHTML = `<div class="ui">${P.chat('', 2)}<div class="card model-popup">${rows.map(([name, key], i) => `<div class="model-row ${i === 2 ? 'on group' : ''}"><span>${name}</span>${key}</div>`).join('')}<div class="model-row group"><span>Effort</span>High ${P.icon('i-right')}</div></div><div class="card effort-popup"><div class="effort-note">Higher effort means more thorough responses, but takes longer and uses more tokens.</div>${['Low', 'Medium', 'High', 'xHigh', 'Max'].map((level) => `<div class="model-row ${level === 'High' ? 'on' : ''}"><span>${level}</span>${level === 'High' ? '✓' : ''}</div>`).join('')}</div></div>`;
  root.querySelector('.ft > span').innerHTML = 'Opus 5.6 <span class="t3">High</span>';
  return () => {};
}
