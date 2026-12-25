// A note pane: plain text the user types, saved in the pane and readable by wired agents. Text
// written by someone else (an agent, the orchestrator, its undo) shows in the open editor.
import { View, div } from "gpui-kit";
import { Editor, EditorState } from "gpui-base";
import { canvasPanes, props, run, settings, theme } from "canopy";

export default class Note extends View {
  init(_props, cx) {
    this.pane = props()?.pane;
    this.seen = this.saved();
    // What this editor saved and the pane list has not shown back yet: the list lags the typing.
    this.mine = [];
    this.code = EditorState.new({ language: "markdown", value: this.seen, font_family: settings().ui_font_family,
      font_size: 13, line_numbers: false, folding: false, soft_wrap: true });
    // Each edit saves into the pane; the app debounces the canvas.json write.
    this.code.on("change", () => {
      if (!this.pane) return;
      const text = this.code.value();
      this.mine.push(text);
      run("canvas.pane_set", { pane: this.pane, props: { text } });
    });
  }
  saved() { return canvasPanes().find(p => p.id === this.pane)?.props?.text ?? ""; }
  // Takes over text someone else wrote, and never an older save of its own.
  follow() {
    const text = this.saved();
    if (text === this.seen) return;
    this.seen = text;
    const own = this.mine.lastIndexOf(text);
    if (own >= 0) { this.mine.splice(0, own + 1); return; }
    this.mine = [];
    if (text !== this.code.value()) this.code.set_value(text);
  }
  render() {
    this.follow();
    const t = theme();
    return div().size_full().min_h(0).pt(4).px(16).text_color(t.foreground)
      .child(Editor.new(this.code).size_full().line_height(1.6));
  }
}
