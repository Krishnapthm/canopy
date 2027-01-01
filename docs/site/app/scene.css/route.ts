import { readFileSync } from "node:fs";

export const dynamic = "force-static";

/** The styles inside a picture's shadow root: the landing page's app styles, then what only the docs draw. */
export const GET = () =>
  new Response(["../../site/app.css", "scenes/scene.css"].map((f) => readFileSync(f, "utf8")).join("\n"), { headers: { "content-type": "text/css" } });
