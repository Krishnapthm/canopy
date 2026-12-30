// Only for a browser: the terminal engine asks about the screen as it loads.
import { tui } from "../../../site/js/tui.js";

/** Puts the real agent screens in the design's panes, which come with plain lines of text. */
export function fillAgents(page: Document, agents: Record<string, string> = {}) {
  const style = page.head.appendChild(page.createElement("style"));
  style.textContent = `@font-face { font-family: "JetBrains Mono"; src: url(JetBrainsMono.woff2) format("woff2"); font-weight: 100 800; }
.agent { position: relative; flex: 1; min-height: 0; overflow: hidden; }
.tui { position: absolute; inset: 0; font: 400 14px/18.5px "JetBrains Mono", ui-monospace, Menlo, monospace; letter-spacing: .1px; font-variant-ligatures: none; }
.tui :is(i, span) { position: absolute; box-sizing: border-box; white-space: pre; }
.pane:has(.agent) .term { display: none; }`;
  for (const [n, script] of Object.entries(agents)) {
    const pane = page.querySelector<HTMLElement>(`.pane[data-n="${n}"]`);
    if (!pane) throw new Error(`the design shows no pane ${n}`);
    const body = pane.appendChild(page.createElement("div"));
    body.className = "agent";
    const screen = body.appendChild(page.createElement("div"));
    const kind = pane.ariaLabel === "Codex" ? "codex" : "claude";
    // One character is 8.5 by 18.5, inside the padding the engine leaves.
    const session = tui(screen, { kind, script, cwd: "~/canopy", cols: Math.floor((body.clientWidth - 33) / 8.5), rows: Math.floor((body.clientHeight - 8) / 18.5), banner: false, driven: true, onFrame: undefined, onState: undefined });
    session.seek(session.here + 1);
  }
}
