// The canvas's floating bottom toolbar: tools and new panes. Mouse first; docs/site/content/panes.md.
import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { run, theme, ui, paneKinds, openMenu, spaces, window, keys, placement } from "canopy";

// Object bindings are serialized by serde_json with sorted field names.
function key(action, args) {
  const object = JSON.stringify({ args, command: action });
  const rows = keys().filter(b => b.action === action || b.action === object);
  const rank = section => ({ "canvas-mode": 0, "canvas": 1, global: 2 }[section] ?? 3);
  rows.sort((a, b) => rank(a.section) - rank(b.section));
  return rows[0]?.label ?? "";
}

export default class Toolbar extends View {
  init() {
    // paneKinds() scans the mods folder: read it once, not every render.
    const kinds = paneKinds();
    // paneKinds() lists only what this computer has. Dockable mod panes (Changes) open from the tab row.
    const builtin = [["browser", "Browser", "icons/globe.svg"], ["sim", "Simulator", "icons/smartphone.svg"]]
      .filter(([kind]) => kinds.some(p => p.kind === kind))
      .map(([kind, label, icon]) => ({ kind, label, icon, args: { kind, place: "canvas" } }));
    this.kinds = [...builtin, ...kinds.filter(p => p.kind.startsWith("mod:") && !p.dock).map(p => ({ ...p, args: { kind: p.kind } }))];
  }
  render(cx) {
    const t = theme();
    const win = window() ?? {};
    const space = spaces().find(s => s.active);
    const button = (id, icon, label, action, hint) => ui.iconButton(id, icon, 28)
      .tooltip(hint ? `${label}  ${hint}` : label).on_click(action)
      .when(win.keys && Boolean(hint), el => el.w_auto().px(4).gap(4)
        .child(div().text_size(11).text_color(t.muted).child(hint)));
    const tool = (name, icon, label) => button(name, icon, label,
      () => run("canvas.hand", { on: name === "hand" }),
      name === "hand" ? "Space" : key("canvas.hand", { on: false }))
      .when(win.hand === (name === "hand"), el => el.bg(t.selected).text_color(t.foreground));
    const vertical = Boolean(placement()?.vertical);
    const divider = () => vertical ? div().w(18).h(1).my(5).bg(t.border) : div().w(1).h(18).mx(5).bg(t.border);
    return h_flex().when(vertical, el => el.flex_col()).gap(2).items_center()
      .child(tool("select", "mods/toolbar/pointer.svg", "Select"))
      .child(tool("hand", "mods/toolbar/hand.svg", "Hand (pan)"))
      .child(divider())
      .child(button("terminal", "icons/square-terminal.svg", "Terminal", () => run("canvas.new"), key("canvas.new")))
      .child(button("agent", "icons/bot.svg", "Agent", () => openMenu({ tab: "canvas-agents", at: "above", target: { ...(space ? { space: space.id } : {}), ...(space?.machine ? { machine: space.machine } : {}) } }), key("canvas.agents")))
      .children(this.kinds.map(p => button(p.kind, p.icon, p.label, () => run("canvas.pane_new", p.args), key("canvas.pane_new", p.args))))
      .child(divider())
      .child(button("wire", "icons/link.svg", "Connect (select a pane first)", () => run("canvas.connect", {}), key("canvas.connect")))
      .child(button("grid", "icons/layout-grid.svg", "Grid", () => run("canvas.tile", {}), key("canvas.tile"))
        .when(win.tiled, el => el.bg(t.selected).text_color(t.foreground)))
      .when(win.tiled, el => el.child(button("grid-even", "icons/even-grid.svg", "Even out the grid", () => run("pane.equalize", {}), key("pane.equalize"))))
      .when(win.tiled, el => el.child(button("grid-out", "icons/zoom-out.svg", "Zoom out, keep the grid", () => run("canvas.fit_all", {}), key("canvas.fit_all"))));
  }
}
