import { P } from './kit.js';

export default function toolbar(root) {
  root.classList.add('toolbar-scene');
  root.innerHTML = `<div class="ui">${P.toolbar}</div>`;
  root.querySelectorAll('.tools .ib').forEach((tool) => {
    tool.insertAdjacentHTML('beforeend', `<span>${tool.title}</span>`);
  });
  return () => {};
}
