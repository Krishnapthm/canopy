export default function toast(root) {
  root.innerHTML = `<div class="ui"><div class="canvas"></div><div class="card toast-scene"><i></i><div>Claude Code is waiting for you<span>in wren / Canvas</span></div></div></div>`;
  return () => {};
}
