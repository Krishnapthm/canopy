// A plain zsh terminal, entered: an empty prompt, then one command and its output.
import { bare, lay, loop, P } from './kit.js';

const PANES = { shell: { icon: 'i-term', title: 'zsh', sub: '~/wren \u00b7 main', acts: P.paneActs, x: 40, y: 40, w: 820, h: 480, body: P.shellBody() } };
const COMMAND = 'git log --oneline -3';
const OUTPUT = [P.PROMPT + COMMAND,
  '{y|4be19c2 (}{c|HEAD -> }{g|main}{y|)} Refuse refunds over the order total',
  '{y|a07d3f8} Queue driver updates without signal',
  '{y|91c55e0} Slide to confirm a delivery'];
const TYPE = 2.4, KEY = .09, ENTER = TYPE + COMMAND.length * KEY + .5;

export default function terminal(root) {
  root.innerHTML = bare(PANES);
  lay(root, PANES);
  const screen = root.querySelector('.shell');
  let shown = '';
  return loop(root, ENTER + 7, ENTER + 1, (t) => {
    const typed = COMMAND.slice(0, Math.max(0, Math.floor((t - TYPE) / KEY)));
    const next = t < ENTER ? P.shell([], typed) : P.shell(OUTPUT);
    if (next !== shown) screen.innerHTML = shown = next;
  });
}
