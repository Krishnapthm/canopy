import { agents, bare, lay } from './kit.js';

const PANES = {
  pdf: { icon: 'f-pdf', title: 'dispatch-spec.pdf', sub: '~/wren/docs', x: 80, y: 35, w: 540, h: 620, body: `<div class="pdf-scene-page"><h3>Dispatch</h3><p>Delivery screen specification</p><h4>Active orders</h4><p>Show each active delivery with its driver and current status.</p><h4>Confirming a delivery</h4><p><mark>Drivers slide to confirm a delivery when it reaches its destination.</mark></p><h4>Updates</h4><p>Keep the dispatch screen current as drivers report progress.</p></div>` },
  agent: { agent: 'claude', sub: '~/wren', x: 100, y: 735, w: 500, h: 300 },
};
const SCRIPT = `> Read docs/dispatch-spec.pdf.
read docs/dispatch-spec.pdf
* The spec says drivers slide to confirm a delivery.
done
wait 1
here`;
export default function pdf(root) {
  root.classList.add('pdf-scene');
  root.innerHTML = bare(PANES);
  lay(root, PANES, [['pdf', 'agent']]);
  for (const agent of agents(root, PANES, { agent: SCRIPT })) agent.seek(agent.here);
  return () => {};
}
