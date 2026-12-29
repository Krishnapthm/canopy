import { P } from './kit.js';

export default function quickCommands(root) {
  root.classList.add('commands-scene');
  const row = (name) => `<div class="command-row"><i></i><span>${name}</span>${P.icon('i-play')}</div>`;
  root.innerHTML = `<div class="ui"><div class="card commands-popup"><strong>Commands</strong><div class="command-heading">Global</div>${row('System status')}<div class="command-new">+ &nbsp; New command</div><hr><div class="command-heading">wren</div>${row('Dev server')}${row('Tests')}<div class="command-new">+ &nbsp; New command</div></div></div>`;
  return () => {};
}
