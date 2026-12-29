import { P } from './kit.js';

export default function planReview(root) {
  root.classList.add('plan-review-scene');
  root.innerHTML = `<div class="ui"><div class="plan-subject"><div class="plan-actions"><span>Select any text to leave a comment for Claude Code</span><span class="grow"></span><span class="plan-split"><span>Approve with comments</span><span>${P.icon('i-down')}</span></span></div><div class="md"><h1>Partial refunds</h1><p>Support can refund part of an order, more than once, and never more than was paid.</p><h2>Steps</h2><ol><li>Store an amount with every refund.</li><li>Lock the order while a refund runs.</li><li><mark>Refuse a refund larger than what is left.</mark><div class="card plan-comment">Also refuse it after 90 days.</div></li><li>Add an amount field to the refund dialog.</li><li>Show past refunds on the order page.</li></ol><h2>How to check it</h2><p>Refund 10 of a 45 order twice, then try 30. The last one must be refused.</p></div></div></div>`;
  return () => {};
}
