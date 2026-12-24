// Modified for Canopy.
// New space dialog, props { args, folders }: the folders of earlier spaces, searchable,
// and "Add folder" for the system's folder picker. A choice makes the space at once,
// named after its folder. With no earlier folders the picker opens right away.
import { View, div, svg } from "gpui-kit";
import { v_flex, h_flex, InputState, ScrollHandle } from "gpui-base";
import { run, props, closeOverlay, theme, pickFolder, spaces, ui } from "canopy";
const basename = path => path.split(/[\\/]/).filter(Boolean).pop() ?? "";
export default class SpaceNew extends View {
  init(_props, cx) {
    this.cx = cx;
    this.at = 0; // the highlighted row; the one after the matches is "Add folder"
    this.picking = false;
    this.find = InputState.new({ placeholder: "Search spaces" });
    this.find.on("change", () => { this.at = 0; cx.notify(); });
    this.find.on("submit", () => this.choose(this.at));
    this.find.focus();
    this.scroll = ScrollHandle.new();
    this.handle = cx.focus_handle();
    if ((props().folders ?? []).length === 0) this.add();
  }
  matches() {
    const q = this.find.value().toLowerCase();
    return (props().folders ?? []).filter(f => f.toLowerCase().includes(q));
  }
  choose(i) {
    const folder = this.matches()[i];
    if (folder === undefined) this.add();
    else if (!this.picking) this.make(folder);
  }
  make(folder) {
    run("canvas.create", { ...props().args, kind: "space", folder });
    closeOverlay(props().overlay);
  }
  add() {
    if (this.picking) return;
    this.picking = true;
    this.cx.notify();
    // Opening the system panel blocks the window for a moment: draw the busy row first.
    this.cx.timer.after(32, async (cx) => {
      let folder = null;
      try { folder = await pickFolder({ prompt: "Select folder" }); }
      finally { this.picking = false; cx.notify(); }
      if (folder) this.make(folder);
      else this.find.focus();
    });
  }
  key(e, cx) {
    const n = this.matches().length + 1;
    if (e.key === "escape") { if (!this.picking) closeOverlay(props().overlay); }
    else if (e.key === "down" || e.key === "up") {
      this.at = (this.at + (e.key === "down" ? 1 : n - 1)) % n;
      if (this.at < n - 1) this.scroll.scroll_to_item(this.at);
      cx.notify();
    } else return;
    cx.stop_propagation();
  }
  render() {
    const t = theme();
    const list = this.matches();
    // Names of the spaces already on a folder; two spaces may share one.
    const using = folder => spaces().filter(s => s.folder === folder).map(s => s.name).join(", ");
    return v_flex().id("space-new").track_focus(this.handle).on_key_down((e, cx) => this.key(e, cx))
      .w_full().rounded(ui.size.radius).bg(t.popover).text_color(t.foreground).text_size(ui.size.text).p(6).gap(2)
      .child(ui.input(this.find).border_color(t.popover).bg(t.popover))
      .child(div().h(1).mx(4).bg(t.input))
      .child(v_flex().id("space-recent").max_h(280).overflow_y_scroll().track_scroll(this.scroll).gap(2).pt(4)
        .children(list.map((f, i) => ui.row(`space-recent-${i}`, i === this.at).flex_none().on_click(() => this.choose(i))
          .child(div().flex_none().child(basename(f) || f))
          .child(div().flex_1().min_w(0).truncate().text_size(11).text_color(t.dim).child(f))
          .when(Boolean(using(f)), el => el.child(div().flex_none().text_size(11).text_color(t.dim).child(`space ${using(f)}`)))))
        .when(list.length === 0 && this.find.value() !== "", el => el.child(div().px(8).py(8).text_color(t.dim).child("No matching spaces"))))
      .child(div().h(1).mx(4).my(2).bg(t.input))
      .child(ui.row("space-add", this.at === list.length).on_click(() => this.add())
        .when(this.picking, el => el.bg(t.selected).opacity(0.6))
        .child(svg("mods/workspace-chrome/plus.svg").size(14))
        .child(this.picking ? "Opening folder picker…" : "Add folder"));
  }
}
