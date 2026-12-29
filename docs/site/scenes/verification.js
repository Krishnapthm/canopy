import { P } from './kit.js';

export default function verification(root) {
  root.classList.add('verification-scene');
  root.innerHTML = `<div class="ui">${P.chat(`<p class="me">Check the refund dialog on a phone, and show me.</p>${P.did('Started a helper on an iPhone simulator')}<div class="verify-card"><div class="verify-title">${P.icon('i-check')}<b>Refund dialog fits a phone screen</b><span class="verify-done">${P.icon('i-check')} Completed</span>${P.icon('i-up')}</div><div class="verify-body">1. Opened the order<br>2. Entered a partial refund<br>3. Checked the confirmation<div class="verify-shots"><span class="btn"><svg class="i" viewBox="0 0 16 16" fill="none" stroke="currentColor"><rect x="2" y="2" width="12" height="12" rx="2"/><circle cx="5.5" cy="5.5" r="1"/><path d="m3 12 3.5-3.5 2 2 1.5-1.5 3 3"/></svg> refund.png</span><span class="btn"><svg class="i" viewBox="0 0 16 16" fill="none" stroke="currentColor"><rect x="2" y="2" width="12" height="12" rx="2"/><circle cx="5.5" cy="5.5" r="1"/><path d="m3 12 3.5-3.5 2 2 1.5-1.5 3 3"/></svg> confirmation.png</span></div></div></div>`)}</div>`;
  return () => {};
}
