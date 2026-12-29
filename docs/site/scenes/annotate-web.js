import { bare, lay, P } from './kit.js';

const PANES = { web: { icon: 'i-globe', title: 'Dispatch', sub: 'localhost:3000/dispatch', acts: P.webActs, x: 40, y: 40, w: 820, h: 650, body: `<div class="web">${P.dispatch}</div>${P.annotate('claude').replace('<span class="ib " title="Pen">', `<span class="ib on" title="Select">${P.icon('i-cursor')}</span><span class="ib " title="Pen">`).replace('Send</span>', 'Send all</span>') .replace('</div>', `<span class="ib" title="Stop annotating">${P.icon('i-x')}</span></div>`)}` } };

export default function annotateWeb(root) {
  root.classList.add('annotate-web-scene');
  root.innerHTML = bare(PANES);
  lay(root, PANES);
  const button = root.querySelector('.bar1 .solid');
  button.insertAdjacentHTML('beforeend', '<span class="web-pin">1</span>');
  button.insertAdjacentHTML('afterend', P.comment('Add a keyboard shortcut for this button.', 'claude'));
  return () => {};
}
