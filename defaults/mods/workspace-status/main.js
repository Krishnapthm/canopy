import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import { spaces, agents, panes, props, theme, ui, run, openOverlay } from "canopy";

const RANK = { blocked: 4, done: 3, working: 2, idle: 1 };

// The agents to show as chips: needs-you first, then most recently changed; the rest are counted.
function chips(list, space, max = 6) {
  const sorted = list.filter(a => space != null && a.space === space).sort((a, b) => (RANK[b.status] ?? 0) - (RANK[a.status] ?? 0) || b.seq - a.seq);
  return { shown: sorted.slice(0, max), more: Math.max(0, sorted.length - max) };
}

export default class WorkspaceStatus extends View {
  render() {
    const t = theme();
    const space = spaces().find(s => s.active);
    const { shown, more } = chips(agents(), space?.id);
    const allPanes = panes();
    const tint = (color) => color?.startsWith("#") ? color : color ? t[`tint-${color}`] : undefined;
    const dot = { blocked: t.blocked, working: t.working, done: t.done ?? t.accent, idle: t.dim };
    // Working and waiting dots blink (waiting faster); idle and done stay still. Runs natively, only while drawn.
    const BLINK = { working: 1400, blocked: 800 };
    const colorDot = (color, status) => div().size(6).rounded(3).flex_none().bg(color)
      .when(status in BLINK, el => el.loop("opacity", { from: 1, to: 0.25, period: BLINK[status] }));
    const chip = (id) => h_flex().id(id).gap(6).items_center().px(6).h(18).rounded(ui.size.radiusSm).cursor_pointer().hover(s => s.bg(t.hover));
    // In the canvas's bottom bar (`canvas` prop) the chips stand between other controls; as a block they fill it.
    return h_flex().when(!props()?.canvas, el => el.size_full().px(12)).gap(12).items_center().text_size(11.8).text_color(t.muted)
      .children(shown.map(a => {
        const paneTint = tint(allPanes.find(p => p.pane === a.pane)?.color);
        return chip(`agent-${a.address}`)
          .tooltip(`${a.space_name} · ${a.tab_name}`)
          .on_click(() => run("agent.focus", { terminal: a.address }))
          .child(colorDot(paneTint ?? dot[a.status] ?? t.dim, a.status))
          .child(div().max_w(120).truncate().text_color(paneTint ?? (a.status === "blocked" ? t.blocked : t.muted)).child(a.program?.name || a.title || a.address));
      }))
      .when(more > 0, el => el.child(chip("agents-more").on_click(() => openOverlay({ mod: "picker", kind: "popup", width: 460, props: { agentSpace: space.id } })).child(`+${more}`)));
  }
}
