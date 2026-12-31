// Modified for Canopy.
// Asks before something destructive, e.g. "Delete space?". Opened as a dialog.
// Props: title, detail, fine? (small print under it), panes? (icon, tint, name), command?, accept?, cancel?, destructive?, dontAsk? (dontAskLabel? names the box),
// alternate? ({ label, command, destructive? }: a second action, left of the main one),
// changes? (title, note?, diff?: a proposal's rows), clickOnly? (Enter does not confirm).
// Enter confirms (runs the command), Esc cancels. A question an agent waits on shows one at a
// time and says how many more are in line (the window's `confirm.waiting`).

import { View, div, svg, image } from "gpui-kit";
import { run, props, shared, closeOverlay, theme, ui } from "canopy";
import { Diff } from "canopy-ui";

export default class Confirm extends View {
  init(_props, cx) {
    this.dontAsk = false;
    this.handle = cx.focus_handle();
    this.handle.focus();
  }

  yes() {
    const p = props();
    const accept = () => {
      if (p.command) run(p.command.name, { ...(p.command.args ?? {}), ...(p.dontAsk && this.dontAsk ? { dont_ask: true } : {}) });
    };
    // An agent waiting for this answer reads a close before it as a no.
    if (p.command?.args?.ask) {
      accept();
      closeOverlay(p.overlay);
    } else {
      closeOverlay(p.overlay);
      accept();
    }
  }

  // The second action never takes Enter: only a click picks it.
  other() {
    const p = props();
    closeOverlay(p.overlay);
    run(p.alternate.command.name, p.alternate.command.args ?? {});
  }

  render() {
    const p = props() ?? {};
    const close = () => closeOverlay(props().overlay);
    const waiting = p.command?.args?.ask ? shared("confirm.waiting") : 0;
    return ui.panel("confirm")
      .track_focus(this.handle)
      .on_key_down((e, cx) => {
        // Code and settings are applied by a click: a key typed as the card opens must not.
        if (e.key === "enter" && !p.clickOnly) this.yes();
        else if (e.key === "escape") close();
        else return;
        cx.stop_propagation();
      })
      .child(ui.title(p.title ?? "Are you sure?"))
      .when(Boolean(p.detail), (el) => el.child(ui.description(p.detail)))
      .when(Boolean(p.fine), (el) => el.child(ui.label(p.fine)))
      .when(Boolean(p.panes?.length), el => el.child(div().id("confirm-panes").max_h(320).overflow_y_scroll()
        .children(p.panes.map((pane, i) => div().id(`confirm-pane-${i}`).flex().items_center().gap(8).py(4)
          .child(pane.tint ? svg(pane.icon).size(16).flex_none().text_color(theme().muted) : image(pane.icon).w(16).h(16).flex_none())
          .child(div().flex_1().min_w(0).child(pane.name))))))
      .when(Boolean(p.changes?.length), el => el.child(div().id("confirm-changes").max_h(420).overflow_y_scroll()
        .children(p.changes.map((change, i) => div().id(`change-${i}`).flex().flex_col().gap(4).py(6)
          .child(div().child(change.title))
          .when(Boolean(change.note), (row) => row.child(ui.label(change.note)))
          .when(Boolean(change.diff), (row) => row.child(Diff(`diff-${i}`, change.diff)))))))
      .when(p.dontAsk, (el) => el.child(ui.checkbox("dont-ask", this.dontAsk, p.dontAskLabel ?? "Don't ask again", (checked, cx) => { this.dontAsk = checked; cx.notify(); })))
      .when(Boolean(waiting), (el) => el.child(ui.label(`${waiting} more waiting`)))
      .child(ui.footer(
        ui.button("no", p.cancel ?? (p.command ? "Cancel" : "Close")).on_click(close),
        ...(p.alternate ? [ui.button("other", p.alternate.label, p.alternate.destructive ? "destructive" : "secondary").on_click(() => this.other())] : []),
        ...(p.command ? [ui.button("yes", p.accept ?? "Confirm", p.destructive ? "destructive" : "primary").on_click(() => this.yes())] : []),
      ));
  }
}
