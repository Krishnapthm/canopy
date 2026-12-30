import { existsSync, readFileSync } from "node:fs";
import { imageSize } from "image-size";

export const find = (name: string) => ["png", "jpg", "webp"].map((e) => `${name}.${e}`).find((f) => existsSync(`public/shots/${f}`));

/** The file of a picture called `name` in public/shots. The site is dark only, so `<name>-dark` wins when there is one. */
export function shotFile(name: string): string {
  const file = find(`${name}-dark`) ?? find(name);
  if (!file) throw new Error(`no picture called "${name}": add public/shots/${name}.png`);
  return file;
}

/** Its size in pixels, so the page keeps the space and does not jump when the picture arrives. */
export function shotSize(file: string) {
  const { width, height } = imageSize(readFileSync(`public/shots/${file}`));
  return { width, height };
}
