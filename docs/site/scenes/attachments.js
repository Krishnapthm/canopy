import { P } from './kit.js';

export default function attachments(root) {
  root.classList.add('chat-closeup');
  root.innerHTML = `<div class="ui">${P.chat(`<div class="attachment-row"><div class="attachment-pdf"><div class="pdf-preview"><b>Refunds</b><i></i><i></i><i></i></div><span><b>refund-spec.pdf</b><small>1 page</small></span></div><div class="attachment-image"><div class="attachment-image-inner">${P.dispatch}</div></div></div><p class="me">Does the refund screen match the spec?</p><p>The amounts match, but the confirmation button needs a clearer label.</p>`, 2)}</div>`;
  return () => {};
}
