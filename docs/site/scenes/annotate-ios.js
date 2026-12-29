import { bare, lay, P } from './kit.js';

const mark = `<div class="ios-mark"><span>Make this a slide</span></div>`;
const PANES = { phone: { icon: 'i-phone', title: 'iPhone 17 Pro', sub: 'iOS 27', x: 40, y: 40, w: 480, h: 1030, body: `<div class="sim" style="--k:1">${P.driver(mark)}</div>${P.annotate('codex').replace('</div>', `<span class="ib" title="Stop annotating">${P.icon('i-x')}</span></div>`)}` } };

export default function annotateIos(root) {
  root.classList.add('annotate-ios-scene');
  root.innerHTML = bare(PANES);
  lay(root, PANES);
  return () => {};
}
