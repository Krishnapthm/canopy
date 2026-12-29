import { loop, P } from './kit.js';

export default function comment(root) {
  root.classList.add('comment-scene');
  root.innerHTML = `<div class="ui"><div class="comment-file"><div class="crumb">services &nbsp; › &nbsp; api &nbsp; › &nbsp; refund.ts</div>${P.file('refund.ts')}</div></div>`;
  const lines = root.querySelectorAll('.ln');
  const line = Array.from(lines).find((el) => el.textContent.includes('stripe.refund')) || lines[3];
  line.insertAdjacentHTML('afterend', `<div class="comment-inset"><div class="card"><p class="comment-text"></p><div class="cf"><span class="comment-place">Line ${Array.from(lines).indexOf(line) + 1}</span><span class="grow"></span><span class="btn cancel">Cancel</span><span class="btn solid action">Add comment</span></div></div></div>`);
  const text = root.querySelector('.comment-text'), action = root.querySelector('.action'), cancel = root.querySelector('.cancel');
  const message = 'Tell support how much is left.';
  return loop(root, 13, 8, (t) => {
    text.textContent = message.slice(0, Math.max(0, Math.min(message.length, Math.floor((t - 1) * 18))));
    action.textContent = t < 4 ? 'Add comment' : 'Send to Claude Code';
    cancel.style.display = t < 4 ? '' : 'none';
    root.querySelector('.comment-inset').style.opacity = t >= 9 ? '0' : '1';
  });
}
