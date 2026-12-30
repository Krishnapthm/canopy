import frames from "../public/designs/frames.json";

/** Which part of an approved design a picture shows. `layout` is a file in public/designs, `scene` a state it has,
 *  `state` more of that state, and `crop` is x, y, width and height in its 1440x900 window. `agents` is the session in
 *  each agent pane, by pane number, in the script language of site/js/tui.js. The picture stops a second after `here`. */
export type Recipe = { layout: string; scene?: string; theme?: string; state?: object; crop: number[]; agents?: Record<string, string> };

export type FrameName = keyof typeof frames;
export const isFrame = (name: string): name is FrameName => Object.hasOwn(frames, name);
export const recipe = (name: FrameName): Recipe => frames[name];

export const address = ({ layout, scene = "all", theme = "dark", state = {} }: Recipe) =>
  `/canopy/docs/designs/view.html?${new URLSearchParams({ layout, scene, theme, state: JSON.stringify(state) })}`;
