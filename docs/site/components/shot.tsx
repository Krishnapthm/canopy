import { shotFile, shotSize } from "@/lib/shots";

/** A picture of the app. Pages have two at most, so they load with the page instead of when scrolled to. */
export function Shot({ name, alt }: { name: string; alt: string }) {
  const file = shotFile(name);
  return <figure className="shot"><img src={`/canopy/docs/shots/${file}`} alt={alt} {...shotSize(file)} decoding="async" /></figure>;
}
