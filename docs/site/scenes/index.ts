/** The pictures drawn live from the landing page's parts, by the name a page uses: `![what it shows](shots/wire)`.
 *  `size` is in app pixels. A name that is not here is an image file in public/shots. */
export const scenes = {
  parts: { size: [940, 1020], load: () => import("./parts.js") },
  terminal: { size: [900, 560], load: () => import("./terminal.js") },
  wire: { size: [900, 920], load: () => import("./wire.js") },
} satisfies Record<string, { size: [number, number]; load: () => Promise<{ default: (root: HTMLElement) => () => void }> }>;

export type SceneName = keyof typeof scenes;
export const isScene = (name: string): name is SceneName => Object.hasOwn(scenes, name);
