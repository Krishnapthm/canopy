// Click a long message or its chevron to read it in place. Open toasts
// have separate controls to jump, copy, or close. Hover pauses the timer.

import { View, div, image, svg } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { props, closeOverlay, keepOverlay, run, theme, ui } from "canopy";

const DOT = { error: "blocked", warning: "attention", success: "done", info: "accent" };

// shortcut: a mod can't measure whether a line was cut off, so this guesses from length at
// the toast's 340 px width; measure the text once gpui-kit reports truncation.
export const long = (p) => (p.title ?? "").length > 38 || (p.body ?? "").length > 38 || /\n/.test(p.body ?? "");

// What Copy puts on the clipboard: the whole message.
const fullText = (p) => [p.title, p.body].filter(Boolean).join("\n");

export default class Toast extends View {
  render(cx) {
    const t = theme();
    const p = props() ?? {};
    const login = /^([a-z0-9][a-z0-9_.-]{0,31}) needs login; run hc machine login \1$/.exec(p.body ?? "");
    const command = login ? `hc machine login ${login[1]}` : null;
    const open = Boolean(this.expanded);
    const expandable = !login && long(p);
    const expand = (cx) => {
      if (!this.kept) keepOverlay(p.overlay);
      this.kept = true;
      this.expanded = true;
      cx.notify();
    };
    const jump = () => {
      if (p.action?.name) run(p.action.name, p.action.args ?? {});
      closeOverlay(p.overlay);
    };
    // The shared button: with `icon`, its square form and `label` as the tooltip.
    const button = (id, label, onClick, icon) => (icon ? ui.iconButton(id, icon) : ui.button(id, label).h(28).px(10))
      .tooltip(label).on_click((_e, cx) => { cx.stop_propagation(); onClick(cx); });
    const line = (el) => open ? el : el.truncate();
    const controls = (el) => el
      // Extra buttons a toast may carry (`actions`: [{label, name, args}]): each runs, then closes the toast.
      .when(Boolean(p.actions?.length), (el) => el.child(h_flex().flex_none().gap(2).items_center()
        .children(p.actions.map((a, i) => button(`toast-act-${i}`, a.label, () => { run(a.name, a.args ?? {}); closeOverlay(p.overlay); })))))
      .when(expandable, (el) => el.child(h_flex().flex_none().gap(2).items_center()
        .when(open && Boolean(p.action?.name), (row) => row.child(button("toast-jump", p.action.label ?? "Go to", jump)))
        .when(open, (row) => row.child(button("toast-copy", this.copied ? "Copied" : "Copy", (cx) => {
          cx.write_to_clipboard(fullText(p));
          this.copied = true;
          cx.notify();
        })))
        .child(button("toast-expand", open ? "Show less" : "Show all", (cx) => {
          if (open) {
            this.expanded = false;
            cx.notify();
          } else {
            expand(cx);
          }
        }, open ? "icons/chevron-up.svg" : "icons/chevron-down.svg"))
        .when(Boolean(this.kept), (row) => row.child(button("toast-close", "Close", () => closeOverlay(p.overlay), "icons/x.svg")))));
    return h_flex()
      .id("toast")
      .pl(14)
      .pr(9)
      .py(9)
      .gap(10)
      // Wrapped text has no width of its own to hug: open takes the whole 340, less the border.
      .when(open, (el) => el.items_start().w(338))
      .when(!open, (el) => el.items_center())
      // The window draws the surface; this rounds only the hover, inside its 1px border.
      .rounded(12)
      .when(!open, (el) => el.cursor_pointer().hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => expandable ? expand(cx) : jump()))
      .child(p.icon ? image(p.icon).w(18).h(18).flex_none() : div().size(8).rounded(4).flex_none().bg(t[DOT[p.level] ?? "accent"]))
      .child(
        v_flex()
          .id("toast-text")
          .min_w(0)
          .when(open, (el) => el.flex_1().max_h(360).overflow_y_scroll().gap(4))
          .when(!open, (el) => el.overflow_hidden())
          .child(line(div().text_size(13).text_color(t.foreground)).child(login ? `${login[1]} needs a login: run` : p.title ?? ""))
          .when(!login && Boolean(p.body), (el) => el.child(line(div().text_size(13).text_color(t.muted)).child(p.body ?? "")))
          .when(Boolean(login), (el) => el.child(h_flex().gap(8).items_center()
            .child(div().flex_1().min_w(0).truncate().tooltip(command).text_size(12).text_color(t.muted).child(command))
            .child(button("toast-login-copy", this.copied ? "Copied" : "Copy",
              (cx) => { cx.write_to_clipboard(command); this.copied = true; cx.notify(); }))))
          .when(open, (el) => el.child(controls(h_flex().pt(4).gap(6).justify_end().items_center()))),
      )
      // Closed, the buttons stand beside the text; open, under it, so the text keeps the width.
      .when(!open, controls);
  }
}
