import { P } from './kit.js';

export default function approval(root) {
  root.classList.add('action-closeup');
  root.innerHTML = `<div class="ui"><div class="approval-subject"><div>Allow the orchestrator to do this?</div><div class="approval-detail">close terminal t3 (bun run dev)<br>close terminal t5 (bun run dev)</div><div class="approval-actions"><span class="btn solid">Allow</span><span class="btn">Deny</span><span class="grow"></span><span class="btn ghost">Always allow</span></div></div></div>`;
  return () => {};
}
