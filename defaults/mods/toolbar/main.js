// The canvas's floating bottom toolbar: tools and new panes. Mouse first; docs/wiki/Toolbar-and-Helper-Bar.md.
import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { run, theme, ui, paneKinds, openMenu, spaces, window, keys, placement } from "canopy";

// Object bindings are serialized by serde_json with sorted field names.
function key(action, args) {
  const object = JSON.stringify({ args, command: action });
  const rows = keys().filter(b => b.action === action || b.action === object);
  const rank = section => ({ "canvas-mode": 0, "layout:main": 1, global: 2 }[section] ?? 3);
  rows.sort((a, b) => rank(a.section) - rank(b.section));
  return rows[0]?.label ?? "";
}

export default class Toolbar extends View {
  init() {
    // paneKinds() scans the mods folder: read it once, not every render.
    const kinds = paneKinds();
    // Browser, simulator and dockable mod panes (Changes) open from the canvas's top strip.
    this.kinds = kinds.filter(p => p.kind.startsWith("mod:") && !p.dock);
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
    const divider = () => vertical ? div().w(18).h(1).my(2).bg(t.border) : div().w(1).h(18).mx(2).bg(t.border);
    return h_flex().when(vertical, el => el.flex_col()).gap(2).items_center()
      .child(tool("select", "mods/toolbar/pointer.svg", "Select"))
      .child(tool("hand", "mods/toolbar/hand.svg", "Hand (pan)"))
      .child(divider())
      .child(button("terminal", "icons/square-terminal.svg", "Terminal", () => run("canvas.new"), key("canvas.new")))
      .child(button("agent", "icons/bot.svg", "Agent", () => openMenu({ tab: "canvas-agents", at: "above", target: { ...(space ? { space: space.id } : {}), ...(space?.machine ? { machine: space.machine } : {}) } }), key("canvas.agents")))
      .child(button("file", "mods/toolbar/file-plus.svg", "Open file", () => run("preview.open", { place: "canvas" }), key("preview.open", { place: "canvas" })))
      .children(this.kinds.map(p => button(p.kind, p.icon, p.label, () => run("canvas.pane_new", { kind: p.kind }), key("canvas.pane_new", { kind: p.kind }))))
      .child(divider())
      .child(button("wire", "icons/link.svg", "Connect (select a pane first)", () => run("canvas.connect", {}), key("canvas.connect")));
  }
}
