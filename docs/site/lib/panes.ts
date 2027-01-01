// Only for a browser: the terminal engine asks about the screen as it loads.
import { tui } from "../../../site/js/tui.js";
import type { Recipe } from "./frames";
import { css, parts } from "./parts";

const KINDS: Record<string, string> = { "Claude Code": "claude", Codex: "codex", zsh: "zsh" };
type Pane = { n: number; sub: string; st: string };
type Design = Window & { app: { state: { panes: Pane[] }; setState(state: { panes: Pane[] }, done: () => void): void } };

/** Puts real terminals in the design's panes, which come with plain lines of text, and adds what the design does not have. */
export async function fillPanes(page: Document, name: string, { panes = {} }: Recipe, sub = "~/projects/canopy \u00b7 feat/canvas-smart-fit") {
  const { app } = page.defaultView as unknown as Design;
  await new Promise<void>((done) => app.setState({ panes: app.state.panes.map((p) => (panes[p.n] ? { ...p, sub, st: panes[p.n].st ?? p.st } : p)) }, done));
  const style = page.head.appendChild(page.createElement("style"));
  // Panes glide to their size in the design; a terminal has to measure the size they end at.
  style.textContent = `.pane { transition: none !important; }
@font-face { font-family: "JetBrains Mono"; src: url(JetBrainsMono.woff2) format("woff2"); font-weight: 100 800; }
.screen { position: relative; flex: 1; min-height: 0; overflow: hidden; }
.tui { position: absolute; inset: 0; font: 500 14px/18.5px "JetBrains Mono", ui-monospace, Menlo, monospace; letter-spacing: .1px; font-variant-ligatures: none; }
.tui :is(i, span) { position: absolute; box-sizing: border-box; white-space: pre; }
.pane:has(.screen) .term { display: none; }${css}`;
  // The app asks in its own words (src/window/chat_view.rs).
  const words = ["Allow the orchestrator to do this?", "close terminal t3 (just test canophy)", "Allow", "Deny", "Always allow"];
  page.querySelectorAll(".chat > .card :is(p, button)").forEach((el, i) => { el.textContent = words[i]; });
  parts[name]?.(page);
  for (const [n, { script }] of Object.entries(panes)) {
    const pane = page.querySelector<HTMLElement>(`.pane[data-n="${n}"]`);
    const kind = KINDS[pane?.ariaLabel ?? ""];
    if (!pane || !kind) throw new Error(`the design shows no terminal in pane ${n}`);
    const body = pane.appendChild(page.createElement("div"));
    body.className = "screen";
    const screen = body.appendChild(page.createElement("div"));
    screen.className = "tui"; // tui() measures it
    const session = tui(screen, { kind, script, cwd: "~/projects/canopy", banner: false, driven: true, onFrame: undefined, onState: undefined });
    session.seek(session.here + 1);
  }
}
