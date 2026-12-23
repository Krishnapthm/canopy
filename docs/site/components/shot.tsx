import { existsSync } from "node:fs";
import { mocks } from "./mocks";

/**
 * A picture of the app. A screenshot in public/shots/<name>.<ext> wins; without one the page shows
 * the drawn mock of that name. To replace a mock, drop the screenshot in and rebuild.
 */
export function Shot({ name, alt }: { name: string; alt: string }) {
  const ext = ["png", "jpg", "webp"].find((e) => existsSync(`public/shots/${name}.${e}`));
  if (ext) return <figure className="shot"><img src={`/canopy/docs/shots/${name}.${ext}`} alt={alt} loading="lazy" /></figure>;
  const Mock = mocks[name];
  if (!Mock) throw new Error(`no picture called "${name}": add public/shots/${name}.png or a mock in components/mocks.tsx`);
  return <figure className="shot" role="img" aria-label={alt}><Mock /></figure>;
}
