/** The pictures drawn live from the landing page's parts, by the name a page uses: `![what it shows](shots/wire)`.
 *  `size` is in app pixels. A name that is not here is an image file in public/shots. */
export const scenes = {
  canvas: { size: [1000, 1050], load: () => import("./canvas.js") },
  "empty-space": { size: [1000, 700], load: () => import("./empty-space.js") },
  islands: { size: [1000, 1050], load: () => import("./islands.js") },
  "islands-closed": { size: [1000, 1050], load: () => import("./islands-closed.js") },
  "orchestrator-undo": { size: [600, 130], load: () => import("./orchestrator-undo.js") },
  "orchestrator-approval": { size: [600, 240], load: () => import("./orchestrator-approval.js") },
  memory: { size: [700, 390], load: () => import("./memory.js") },
  settings: { size: [950, 1000], load: () => import("./settings.js") },
  orchestrator: { size: [900, 800], load: () => import("./orchestrator.js") },
  question: { size: [600, 540], load: () => import("./question.js") },
  attachments: { size: [600, 470], load: () => import("./attachments.js") },
  "model-menu": { size: [600, 560], load: () => import("./model-menu.js") },
  helpers: { size: [900, 795], load: () => import("./helpers.js") },
  comment: { size: [800, 520], load: () => import("./comment.js") },
  "plan-review": { size: [900, 650], load: () => import("./plan-review.js") },
  verification: { size: [600, 620], load: () => import("./verification.js") },
  pdf: { size: [700, 1070], load: () => import("./pdf.js") },
  visual: { size: [780, 1030], load: () => import("./visual.js") },
  "agent-menu": { size: [480, 220], load: () => import("./agent-menu.js") },
  toast: { size: [500, 180], load: () => import("./toast.js") },
  "files-panel": { size: [940, 800], load: () => import("./files-panel.js") },
  "quick-commands": { size: [520, 420], load: () => import("./quick-commands.js") },
  "annotate-web": { size: [900, 730], load: () => import("./annotate-web.js") },
  "annotate-ios": { size: [560, 1110], load: () => import("./annotate-ios.js") },
  "tile-view": { size: [900, 650], load: () => import("./tile-view.js") },
  toolbar: { size: [640, 130], load: () => import("./toolbar.js") },
  switcher: { size: [700, 260], load: () => import("./switcher.js") },
  home: { size: [700, 450], load: () => import("./home.js") },
  parts: { size: [940, 1020], load: () => import("./parts.js") },
  terminal: { size: [900, 560], load: () => import("./terminal.js") },
  wire: { size: [900, 920], load: () => import("./wire.js") },
} satisfies Record<string, { size: [number, number]; load: () => Promise<{ default: (root: HTMLElement) => () => void }> }>;

export type SceneName = keyof typeof scenes;
export const isScene = (name: string): name is SceneName => Object.hasOwn(scenes, name);
