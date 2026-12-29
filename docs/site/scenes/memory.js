import { P } from './kit.js';

export default function memory(root) {
  root.classList.add('memory-scene');
  const groups = [['Profile', [['profile', '123 B']]], ['Projects', [['wren', '77 B']]], ['Notes', [['refund-limit', '63 B'], ['driver-offline', '69 B']]]];
  root.innerHTML = `<div class="ui"><section class="memory-subject"><header>Memory</header><div class="memory-list">${groups.map(([title, rows]) => `<div class="memory-heading">${title}</div>${rows.map(([name, size]) => `<div class="memory-row">${P.icon('i-note')}<span>${name}</span><small>${size}</small><b>...</b></div>`).join('')}`).join('')}</div></section></div>`;
  return () => {};
}
