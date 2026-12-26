// Renders the pictures the app stands on, from arithmetic alone, so they are ours and need no licence:
// a radiator grille and a turned, drilled disc, both seen straight on under a studio softbox. And the 8-bit
// forest the orchestrator puts behind the panes.
//   node site/image.mjs   (needs cwebp; writes site/img/*.webp, which are committed)
import { deflateSync, crc32 } from "node:zlib";
import { writeFileSync, rmSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";

const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const step = (a, b, x) => { const t = clamp((x - a) / (b - a)); return t * t * (3 - 2 * t); };
const mix = (a, b, t) => a + (b - a) * t;
const hash = (n) => { const s = Math.sin(n * 127.1) * 43758.5453; return s - Math.floor(s); };
const noise = (x) => { const i = Math.floor(x), t = x - i; return mix(hash(i), hash(i + 1), t * t * (3 - 2 * t)); };
const noise2 = (x, y) => { const j = Math.floor(y), t = y - j, k = t * t * (3 - 2 * t); return mix(noise(x + j * 57.3), noise(x + (j + 1) * 57.3), k); };

// What a polished surface tilted by `a` degrees towards the ceiling reflects: a softbox overhead, a dark
// room at eye level, a little light back from the floor.
const studio = (a) => .055 + 1.02 * step(8, 30, a) * (1 - .55 * step(46, 78, a)) + .2 * step(-14, -44, a) * (1 - step(-60, -80, a)) + .1 * step(-7, 7, a);

// Lets a shade become a cold metal: shadows lean blue, highlights stay clean.
const metal = (v) => { const t = clamp(v); return [t * mix(.86, .985, t), t * mix(.93, .995, t), t * mix(1.06, 1.0, t)]; };

function render(name, w, h, shade, quality) {
  const raw = Buffer.alloc((w * 3 + 1) * h), sub = [[.25, .25], [.75, .25], [.25, .75], [.75, .75]];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    let r = 0, g = 0, b = 0;
    for (const [dx, dy] of sub) { const c = shade(x + dx, y + dy); r += c[0]; g += c[1]; b += c[2]; }
    const grain = (hash(x * 1.7 + y * 311.7) - .5) * .02, at = y * (w * 3 + 1) + 1 + x * 3;
    [r, g, b].forEach((v, i) => { raw[at + i] = Math.round(255 * clamp(Math.pow(clamp(v / 4), 1 / 1.9) + grain)); });
  }
  save(name, w, h, raw, ["-q", String(quality)]);
}
function save(name, w, h, raw, options) {
  const chunk = (type, data) => { const body = Buffer.concat([Buffer.from(type), data]), len = Buffer.alloc(4), crc = Buffer.alloc(4); len.writeUInt32BE(data.length); crc.writeUInt32BE(crc32(body)); return Buffer.concat([len, body, crc]); };
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head.set([8, 2, 0, 0, 0], 8);
  const png = join(tmpdir(), `canopy-${name}.png`);
  writeFileSync(png, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]));
  execFileSync("cwebp", ["-quiet", ...options, "-m", "6", png, "-o", new URL(`img/${name}.webp`, import.meta.url).pathname]);
  rmSync(png);
}

// The grille: thick satin blades between two moulded rails, dark behind.
{
  const W = 2400, H = 1560, PITCH = 232, RAIL = 38;
  render("grille", W, H, (x, y) => {
    const side = Math.min(x, W - x), t = (((y + 8) % PITCH) + PITCH) % PITCH / PITCH;
    const glow = .5 + .62 * Math.exp(-(((x - W * .3) / (W * .42)) ** 2)) - .16 * y / H;
    const brushed = 1 + .07 * (noise2(x / 420, y * .9) - .5) + .05 * (noise2(x / 90, y * 1.7) - .5);
    // The rail runs down each side, a rounded edge that turns away from the light.
    if (side < RAIL) {
      const u = side / RAIL, tilt = mix(24, -34, step(.1, 1, u));
      return metal((.1 + .34 * step(-10, 26, tilt) * (x < W / 2 ? 1 : .55)) * glow * brushed * (1 - .75 * step(.86, 1, u)));
    }
    const into = step(RAIL, RAIL + 30, side); // the rail's shadow on what lies behind it
    const blade = t / .8;
    if (blade < 1) {
      // From the lit upper edge over a long shallow belly to the lower lip, rolled under.
      const a = blade < .1 ? mix(84, 34, blade / .1) : blade < .86 ? mix(34, -12, Math.pow((blade - .1) / .76, 1.15)) : mix(-12, -78, (blade - .86) / .14);
      return metal(studio(a) * glow * brushed * mix(.35, 1, into) * .82);
    }
    const depth = (t - .8) / .2;
    return metal(.012 + .05 * step(.55, 1, depth) * glow * into);
  }, 72);
}

// The disc: rings cut on a lathe catch the light in two fans; rows of drilled, chamfered holes.
{
  const S = 1900, C = S / 2, HOLES = 30;
  render("disc", S, S, (x, y) => {
    const dx = x - C, dy = y - C, r = Math.hypot(dx, dy) / C, th = Math.atan2(dy, dx);
    const fan = (at, n) => Math.pow(Math.abs(Math.cos(th - at)), n);
    let light = .16 + .62 * fan(-2.2, 9) + .34 * fan(-.75, 16) + .12 * fan(.25, 5);
    light *= .86 + .3 * noise(r * 900) * noise(r * 210 + 9) + .05 * Math.sin(r * 2600);
    // Steps in the casting: [radius, width], each a bevel that is bright towards the lamp and dark away.
    const lamp = Math.cos(th + 2.2);
    for (const [at, wide, dir] of [[.985, .012, 1], [.5, .02, -1], [.455, .012, 1], [.2, .016, -1]]) {
      const k = 1 - Math.abs((r - at) / wide);
      if (k > 0) light = mix(light, .3 + .62 * lamp * dir, step(0, .5, k));
    }
    if (r < .485 && r > .465) light *= .5;
    if (r > .988) return metal(.02);
    // Three staggered rows of holes on spiral arms.
    for (let row = 0; row < 4; row++) {
      const R = .585 + row * .105, twist = row * .085, slot = 2 * Math.PI / HOLES;
      const k = Math.round((th - twist) / slot), hx = Math.cos(k * slot + twist) * R * C, hy = Math.sin(k * slot + twist) * R * C;
      const d = Math.hypot(dx - hx, dy - hy) / C, inside = .0235;
      if (d < inside) {
        const wall = Math.atan2(dy - hy, dx - hx);
        return metal(.012 + .2 * step(.6, 1, d / inside) * clamp(.1 - Math.cos(wall + 2.2)));
      }
      if (d < inside + .008) light = .34 - .55 * Math.cos(Math.atan2(dy - hy, dx - hx) + 2.2);
    }
    return metal(clamp(light, .02, 1) * .92);
  }, 70);
}

// The forest: 320 x 200, sixteen colours, dithered the way a 1980s screen would.
{
  const W = 320, H = 200, BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
  const SKY = ["#070b1e", "#0c1433", "#13214f", "#1c3375", "#274a9f", "#3a66c8", "#6b93e8", "#a9c4f7"], hex = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
  const px = Array.from({ length: H }, (_, y) => Array.from({ length: W }, (_, x) => {
    const at = Math.pow(y / 150, 1.35) * 6.6 + (BAYER[(y % 4) * 4 + x % 4] / 16 - .5) * .95;
    return SKY[clamp(Math.round(at), 0, 7)];
  }));
  const dot = (x, y, c) => { if (px[y]?.[x]) px[y][x] = c; };
  for (let i = 0; i < 120; i++) { const y = Math.floor(hash(i + .3) * 84); dot(Math.floor(hash(i * 3.1) * W), y, i % 5 ? "#6b93e8" : "#f4f7ff"); }
  // The moon, with a dithered rim of light and three seas.
  for (let y = -34; y <= 34; y++) for (let x = -34; x <= 34; x++) {
    const d = Math.hypot(x, y), b = BAYER[((y + 64) % 4) * 4 + (x + 64) % 4] / 16;
    if (d <= 23.5) dot(160 + x, 42 + y, x + y > 15 + b * 8 ? "#a9c4f7" : [[-7, -6, 6], [5, 5, 4], [-4, 10, 3]].some(([a, c, r]) => Math.hypot(x - a, y - c) < r - b) ? "#c9d9fb" : "#f4f7ff");
    else if (d < 34 && b > (d - 21) / 12) dot(160 + x, 42 + y, "#274a9f");
  }
  // Four ranks of firs, each nearer, darker and taller than the last.
  [["#2f569f", 118, 20, 7], ["#1d3b78", 134, 30, 11], ["#112650", 154, 46, 17], ["#081228", 184, 74, 27]].forEach(([c, ground, tall, wide], rank) => {
    for (let x = 0; x < W; x++) for (let y = Math.round(ground + 4 * Math.sin(x / 31 + rank * 2)); y < H; y++) dot(x, y, c);
    for (let i = -1, x = 0; x < W + wide; i++, x += Math.round(wide * (.62 + .5 * hash(i + rank * 40)))) {
      const h = Math.round(tall * (.62 + .5 * hash(i * 7 + rank * 13))), foot = Math.round(ground + 4 * Math.sin(x / 31 + rank * 2)) + 3;
      for (let j = 0; j < h; j++) {
        const tier = 4 + rank * 2, half = Math.floor((j / h) * wide * .34 + (j % tier) * (.35 + rank * .12));
        for (let k = -half; k <= half; k++) dot(x + k, foot - h + j, c);
        if (rank > 1 && half > 1) dot(x - half, foot - h + j, rank > 2 ? "#112650" : "#1d3b78"); // moonlit side
      }
    }
  });
  for (let i = 0; i < 16; i++) dot(Math.floor(hash(i * 9.7) * W), 158 + Math.floor(hash(i * 4.3) * 36), "#e3a94f"); // fireflies
  const raw = Buffer.alloc((W * 3 + 1) * H);
  px.forEach((line, y) => line.forEach((c, x) => raw.set(hex(c), y * (W * 3 + 1) + 1 + x * 3)));
  save("forest", W, H, raw, ["-lossless"]);
}
