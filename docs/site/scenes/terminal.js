// A plain zsh terminal, selected: an empty prompt, then one command and its output.
import { agents, bare, lay, loop, P } from './kit.js';

const PANES = { shell: { agent: 'zsh', sub: '~/projects/wren \u00b7 main', acts: P.paneActs, cls: 'on', x: 36, y: 36, w: 1108, h: 488 } };
const SCRIPT = `$ git log --oneline -3
{y|4be19c2 (}{c|HEAD -> }{g|main}{y|)} Refuse refunds over the order total
{y|a07d3f8} Queue driver updates without signal
{y|91c55e0} Slide to confirm a delivery`;

export default function terminal(root) {
  root.innerHTML = bare(PANES);
  lay(root, PANES);
  const [shell] = agents(root, PANES, { shell: SCRIPT }, { focused: true, cwd: '~/projects/wren' });
  return loop(root, shell.end + 7, shell.end + 1, (t) => shell.seek(t));
}
