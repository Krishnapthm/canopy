/** The two pictures that move, drawn from the landing page's parts, by the name a page uses: `![what it shows](shots/wire)`.
 *  `size` is in app pixels. Every other picture is a frame in public/designs/frames.json. */
export const scenes = {
  terminal: { size: [1180, 560], load: () => import("./terminal.js") },
  wire: { size: [900, 920], load: () => import("./wire.js") },
} satisfies Record<string, { size: [number, number]; load: () => Promise<{ default: (root: HTMLElement) => () => void }> }>;

export type SceneName = keyof typeof scenes;
export const isScene = (name: string): name is SceneName => Object.hasOwn(scenes, name);
