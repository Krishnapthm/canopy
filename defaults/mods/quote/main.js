// Opens the shared inline editor for the selected pane anchor.
import { View, div } from "gpui-kit";
import { v_flex } from "gpui-base";
import { addPaneComment, props, closeOverlay, theme, ui } from "canopy";

export default class Quote extends View {
  add() {
    const { target, anchor } = props()?.quote ?? {};
    if (target && anchor) addPaneComment(target, anchor, "");
    closeOverlay(props().overlay);
  }

  render() {
    const t = theme();
    return v_flex().id("quote").w_full().p(5).bg(t.popover).text_color(t.foreground)
      .child(div().id("add-comment").px(10).py(7).rounded(ui.size.radiusSm).cursor_pointer()
        .hover(s => s.bg(t.hover)).on_click(() => this.add()).child("Add comment"));
  }
}
