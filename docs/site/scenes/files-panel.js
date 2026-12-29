import { P } from './kit.js';

export default function filesPanel(root) {
  root.classList.add('files-scene');
  root.innerHTML = `<div class="ui"><div class="files-subject"><aside class="files"><div class="seg"><span class="on">Files</span><span>Changes</span><span>Comments</span></div><div class="rows">${P.tree(new Set(), 'search.ts')}</div></aside><section class="file-view"><div class="file-tabs">${P.tabs([['canvas', 'i-canvas', 'Canvas'], ['search.ts', 'f-ts', 'search.ts']], 'search.ts', true)}</div><div class="crumb">services &nbsp; › &nbsp; api &nbsp; › &nbsp; search.ts</div>${P.file('search.ts')}</section></div></div>`;
  return () => {};
}
