// Plan limits, drawn like the macOS menu bar dropdown (macos.rs usage_section) so both surfaces match.
// The host supplies the readings, already worded, when the strip button opens this popup.
import { View, div } from "gpui-kit";
import { props, run, theme, ui } from "canopy";

export default class Usage extends View {
  render() {
    const t = theme();
    const { readings = [] } = props() ?? {};
    const line = () => div().h(17).flex().items_center().text_size(11);
    const limit = (agent, l) => div().id(`${agent.agent}-${l.title}`).flex().flex_col().mt(6)
      .child(line().justify_between()
        .child(div().child(l.title))
        .child(div().flex().gap(8).text_color(t.muted).child(l.reset).child(l.value)))
      .child(div().h(10).mt(2).flex().items_center()
        .child(div().h(6).w_full().rounded_full().bg(t.hover)
          .child(div().h_full().w(`${l.percent}%`).rounded_full().bg(t.accent))));
    // One refresh for every agent, at the top right like the menu bar's.
    const refresh = () => ui.iconButton("usage-refresh", "icons/rotate-cw.svg", 20)
      .tooltip("Refresh").on_click(() => run("usage.refresh"));
    const section = (agent, first) => div().id(agent.agent).flex().flex_col().px(14).py(8)
      .child(div().h(17).flex().items_center().justify_between()
        .child(div().text_size(13).font_semibold().child(agent.name))
        .when(first, (d) => d.child(refresh())))
      .when(Boolean(agent.hint), (d) => d.child(line().mt(6).text_color(t.muted).child(agent.hint)))
      .children(agent.limits.map((l) => limit(agent, l)));
    return div().flex().flex_col().py(5).text_color(t.foreground)
      .children(readings.flatMap((agent, i) => [
        ...(i > 0 ? [div().h(1).mx(10).my(5).bg(t.border)] : []),
        section(agent, i === 0),
      ]));
  }
}
