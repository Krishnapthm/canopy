const SPACES = [['wren', '3 terminals · 2 working', true], ['canopy', '2 terminals · 1 working'], ['blog', '1 terminal'], ['notes', 'Empty']];
export default function home(root) {
  root.classList.add('home-scene');
  root.innerHTML = `<div class="ui"><div class="canvas"></div><div class="space-cards">${SPACES.map(([name, summary, blocked]) => `<div class="space-card"><div class="space-name"><i></i>${name}</div><span>${blocked ? '<i class="space-need"></i>' : ''}${summary}</span></div>`).join('')}</div></div>`;
  return () => {};
}
