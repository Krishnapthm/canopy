// Plan limits, drawn like the macOS menu bar dropdown (macos.rs usage_section) so both surfaces match.
// The host supplies the readings, already worded, when the strip button opens this popup.
import { View, div } from "gpui-kit";
import { props, theme } from "herdr";

export default class Usage extends View {
  render() {
    const t = theme();
    const { readings = [] } = props() ?? {};
    const line = () => div().h(17).flex().items_center().text_size(11);
    const section = (agent) => {
      const percent = agent.limits[0]?.percent ?? 0;
      return div().id(agent.agent).flex().flex_col().px(14).py(6).gap(3)
        .child(line().justify_between()
          .child(div().text_size(13).font_semibold().child(agent.name))
          .child(div().child(agent.summary)))
        .child(div().h(10).mt(4).flex().items_center()
          .child(div().h(6).w_full().rounded_full().bg(t.hover)
            .child(div().h_full().w(`${percent}%`).rounded_full().bg(t.accent))))
        .child(agent.hint
          ? line().text_color(t.muted).child(agent.hint)
          : line().children(agent.limits.flatMap((limit, i) => [
            ...(i > 0 ? [div().text_color(t.muted).child(" · ")] : []),
            div().id(`${agent.agent}-${limit.title}`).tooltip(limit.tooltip)
              .child(`${limit.title} ${limit.value}`),
          ])));
    };
    return div().flex().flex_col().py(5).text_color(t.foreground)
      .children(readings.flatMap((agent, i) => [
        ...(i > 0 ? [div().h(1).mx(10).my(5).bg(t.border)] : []),
        section(agent),
      ]));
  }
}
