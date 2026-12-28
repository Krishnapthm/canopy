// Plan limits, drawn like the macOS menu bar dropdown (macos.rs fill) so both surfaces match:
// a header per agent, a row per limit, then Refresh with a tag saying when the newest reading was taken.
// The host supplies the readings, already worded, when the spaces strip opens this popup.
import { View, div } from "gpui-kit";
import { props, run, theme } from "canopy";

export default class Usage extends View {
  render() {
    const t = theme();
    const { readings = [], updated } = props() ?? {};
    const row = () => div().mx(5).px(9).rounded(6);
    const rule = () => div().h(1).mx(14).my(5).bg(t.border);
    const header = (text) => row().h(24).flex().items_center().text_size(15).font_semibold().child(text);
    const limit = (agent, l) => row().id(`${agent.agent}-${l.title}`).h(50).pt(6).flex().flex_col()
      .child(div().h(17).flex().items_center().justify_between().text_size(13)
        .text_color(t.muted)
        .child(div().child(l.title))
        .child(div().child(`${l.value} · ${l.reset}`)))
      .child(div().h(8).mt(8).w_full().rounded_full().bg(t.hover)
        .child(div().h_full().w(`${l.percent}%`).rounded_full().bg(t.accent)));
    const section = (agent) => [
      header(agent.name),
      ...(agent.hint ? [row().py(2).flex().text_size(13).text_color(t.muted).child(div().flex_1().min_w(0).child(agent.hint))] : []),
      ...agent.limits.map((l) => limit(agent, l)),
    ];
    const refresh = row().id("usage-refresh").h(24).flex().items_center().justify_between().text_size(13)
      .hover((s) => s.bg(t.hover)).on_click(() => run("usage.refresh"))
      .child(div().child("Refresh"))
      .when(Boolean(updated), (d) => d.child(div().px(8).h(18).flex().items_center().rounded_full()
        .bg(t.hover).text_size(11).font_semibold().text_color(t.muted).child(updated)));
    // The popup is always as tall: Refresh stays at its foot, and more agents than fit scroll.
    return div().size_full().flex().flex_col().py(5).text_color(t.foreground)
      .child(div().id("usage-list").flex_1().min_h(0).overflow_y_scroll()
        .children(readings.flatMap((agent, i) => [...(i ? [rule()] : []), ...section(agent)])))
      .when(readings.length > 0, (d) => d.child(rule()).child(refresh));
  }
}
