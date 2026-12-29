import { P } from './kit.js';

export default function question(root) {
  root.classList.add('chat-closeup');
  root.innerHTML = `<div class="ui">${P.chat(`<p class="me">Get someone to review the refund change.</p><div class="question-card"><div>Who should review it?</div><div class="question-choice">Codex<small>Fresh eyes on the refund code</small></div><div class="question-choice">Claude Code<small>Already worked on refunds</small></div></div><p class="t3">Thinking...</p>`, 2)}</div>`;
  root.querySelector('.ph em').textContent = 'Type your own answer';
  return () => {};
}
