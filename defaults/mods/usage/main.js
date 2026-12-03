// Local usage readings are supplied by the host when the strip button opens this popup.
import { View, div } from "gpui-kit";
import { openOverlay, props, theme, ui } from "herdr";

export default class Usage extends View {
  render() {
    const t = theme();
    const c = (name) => t[name];
    const row = () => div().flex().items_center().justify_between().gap(8);
    const muted = (text) => div().text_sm().text_color(c("muted")).child(text);
    const { readings = [], everywhere, confirmation } = props() ?? {};
    const track = () => div().h(6).w_full().rounded_full().bg(c("hover"));
    const windowUsage = (title, limit) => div().flex().flex_col().gap(4)
      .child(row().child(title).child(muted(limit.label)))
      .child(track()
        .child(div().h_full().w(`${limit.percent}%`).rounded_full().bg(c("muted"))));
    return div().flex().flex_col().gap(8).p(8).text_color(c("foreground"))
      .children(readings.map((agent) => div().id(agent.agent)
        .flex().flex_col().gap(8).p(10).rounded_md().border_1().border_color(c("border"))
        .child(row().child(div().font_semibold().child(agent.name)).child(muted(agent.summary)))
        .when(Boolean(agent.fiveHour), (d) => d.child(windowUsage("5 hour", agent.fiveHour)))
        .when(agent.limitsPossible && !agent.fiveHour, (d) => d
          .child(track())
          .child(muted(everywhere
            ? "Limits appear after your next Claude reply"
            : "Limits appear after a Claude session in Canopy"))
          .when(!everywhere, (el) => el.child(ui.button("track-all-sessions", "Track all sessions", "ghost")
            .text_sm().self_start().on_click(() => openOverlay(confirmation)))))
        .when(Boolean(agent.week), (d) => d.child(windowUsage("Week", agent.week)))
        .child(muted(`${agent.tokens} tokens today`))));
  }
}
