// The orchestrator's memory: the files under <app home>/memory, grouped, with the review list.
// The app builds the index (src/memory.rs `index`) and pushes it through nextCommand() as
// {name: "index", args}; this pane asks for it with `memory.refresh` when it opens and again
// whenever its folder watch fires, so an edit in any editor shows up with no timer. Opening
// a file is the ordinary file pane; forgetting and answering review items are app commands
// (`memory.forget`, `memory.review`) that run the same code as `canopy memory`.
// Memory text is shown as text only.
import { View, div, svg } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { appHome, watchFolder, theme, ui, run, openMenu, nextCommand } from "canopy";

// A file's name in the list: `notes/db-choice.md` is "db-choice", `profile.md` is "profile".
export const label = (rel) => rel.slice(rel.lastIndexOf("/") + 1).replace(/\.md$/, "");

export const size = (bytes) => bytes < 1024 ? `${bytes} B` : `${(bytes / 1024).toFixed(bytes < 10240 ? 1 : 0)} KB`;

export default class Memory extends View {
  init(_props, cx) {
    this.index = null;
    this.watching = false;
    run("memory.refresh", {});
    cx.spawn(async (cx) => {
      for (;;) {
        const raw = await nextCommand();
        let message;
        try { message = JSON.parse(raw); } catch { continue; }
        if (message.name !== "index") continue;
        this.index = message.args;
        if (this.index.enabled) this.watch(this.index.root, cx);
        cx.notify();
      }
    });
  }

  // One watch per pane; a change anywhere in the folder asks for a fresh index.
  watch(root, cx) {
    if (this.watching) return;
    this.watching = true;
    cx.spawn(async (cx) => {
      try { for (;;) { await watchFolder(root); run("memory.refresh", {}); } }
      catch { this.watching = false; }
    });
  }

  menu(rel) {
    const path = `${this.index.root}/${rel}`;
    openMenu({ tab: "primary", target: { items: [
      ["Open", "canvas.pane_new", { kind: "file", path }],
      ["Forget", "memory.forget", { file: rel }],
    ] } });
  }

  button(id, text, t, onClick) {
    return div().id(id).px(8).py(3).rounded(ui.size.radiusSm).border_1().border_color(t.border).text_size(12)
      .cursor_pointer().hover((s) => s.bg(t.hover)).on_click(onClick).child(text);
  }

  fileRow(file, t) {
    return h_flex().id(`memory-${file.rel}`).h(28).flex_none().px(8).gap(7).items_center().rounded(7).cursor_pointer().hover((s) => s.bg(t.hover))
      .on_click(() => run("canvas.pane_new", { kind: "file", path: `${this.index.root}/${file.rel}` }))
      .on_mouse_down("right", (_e, cx) => { cx.stop_propagation(); this.menu(file.rel); })
      .child(svg("mods/files/sticky-note.svg").size(14).flex_none().text_color(t.muted))
      .child(div().flex_1().min_w(0).truncate().child(label(file.rel)))
      .child(div().flex_none().text_size(11).text_color(t.dim).child(size(file.bytes)))
      .child(div().id(`memory-more-${file.rel}`).flex_none().px(6).rounded(ui.size.radiusSm).text_color(t.muted).hover((s) => s.bg(t.raised))
        .tooltip("Open or forget").on_click((_e, cx) => { cx.stop_propagation(); this.menu(file.rel); }).child("…"));
  }

  reviewRow(item, t) {
    return v_flex().id(`memory-review-${item.n}`).flex_none().px(8).py(6).gap(6).rounded(7).border_1().border_color(t.border)
      .child(div().text_size(12).child(item.summary))
      .child(h_flex().gap(8).items_center()
        .child(div().flex_1().min_w(0).truncate().text_size(11).text_color(t.dim).child(`${item.source} · ${item.date}`))
        .child(this.button(`memory-reject-${item.n}`, "Reject", t, () => run("memory.review", { action: "reject", n: item.n })))
        .child(this.button(`memory-accept-${item.n}`, "Accept", t, () => run("memory.review", { action: "accept", n: item.n }))));
  }

  heading(text, t) {
    return div().px(8).pt(10).pb(4).flex_none().text_size(11).text_color(t.dim).child(text);
  }

  render(cx) {
    const t = theme();
    const root = v_flex().id("memory").size_full().min_h(0).overflow_hidden().bg(t.background).text_color(t.foreground).text_size(13);
    const note = (text) => root.child(div().p(10).text_color(t.dim).child(text));
    if (!this.index) return note("Loading memory");
    if (!this.index.enabled) return note("Memory is off. Set enabled = true in the [memory] section of config.toml.");
    const { groups, review } = this.index;
    if (!groups.length && !review.length) return note("Nothing remembered yet. The orchestrator saves what it learns here, or run: canopy memory remember <text>");
    return root.child(v_flex().id("memory-list").flex_1().min_h(0).overflow_y_scrollbar().p(6).gap(2)
      .when(review.length > 0, (el) => el.child(this.heading(`Review (${review.length})`, t)).child(v_flex().gap(6).children(review.map((item) => this.reviewRow(item, t)))))
      .children(groups.flatMap((group) => [this.heading(group.title, t), ...group.files.map((file) => this.fileRow(file, t))])));
  }
}
