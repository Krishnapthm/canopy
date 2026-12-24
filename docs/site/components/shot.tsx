import { existsSync } from "node:fs";

const find = (name: string) => ["png", "jpg", "webp"].map((e) => `${name}.${e}`).find((f) => existsSync(`public/shots/${f}`));

/** A picture of the app: public/shots/<name>.<ext>, and <name>-dark.<ext> for the dark theme when there is one. */
export function Shot({ name, alt }: { name: string; alt: string }) {
  const [light, dark] = [find(name), find(`${name}-dark`)];
  if (!light) throw new Error(`no picture called "${name}": add public/shots/${name}.png`);
  const img = (file: string, on?: string) => <img className={on} src={`/canopy/docs/shots/${file}`} alt={alt} loading="lazy" />;
  return <figure className="shot">{dark ? <>{img(light, "on-light")}{img(dark, "on-dark")}</> : img(light)}</figure>;
}
