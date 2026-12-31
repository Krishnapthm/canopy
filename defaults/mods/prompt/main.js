// Modified for Canopy.
// A text prompt. Enter saves, Esc cancels. props: title, value, hint, command {name, args};
// secret: true masks what is typed (a key); optional label (default "Name"), field (the argument the text goes in, default "name")
// and submit (the button, default "Save").
// A form instead: fields, a list of {field, label, value, hint, secret}; one with choices: [..]
// is a row of buttons to pick from. Saving runs the command with every field.
// Also: detail, note and fine (text around the question), pick: true (buttons stacked, and pressing one
// saves). A question an agent waits on (command.args.ask) stays up until the window takes the answer.
import { View, div } from "gpui-kit";
import { v_flex, h_flex, InputState } from "gpui-base";
import { run, props, shared, closeOverlay, theme, ui } from "canopy";

export default class Prompt extends View {
  init(_props, cx) {
    const p = props() ?? {};
    this.fields = (p.fields ?? [{ field: p.field ?? "name", label: p.label ?? "Name", value: p.value, hint: p.hint, secret: p.secret }])
      .map((f) => ({ ...f, text: f.value ?? "" }));
    const typed = this.fields.filter((f) => !f.choices);
    for (const f of typed) {
      f.input = InputState.new({ value: f.text });
      if (f.secret) f.input.set_masked(true);
      f.input.on("change", (_e, cx) => { f.text = f.input.value(); cx.notify(); });
      f.input.on("submit", () => this.submit());
      f.input.on("focus", (_e, cx) => { f.focused = true; cx.notify(); });
      f.input.on("blur", (_e, cx) => { f.focused = false; cx.notify(); });
    }
    const first = typed[0];
    if (first) {
      if (first.text) first.input.set_selected_range({ start: 0, end: first.text.length });
      first.focused = true;
      first.input.focus();
      cx.timer.after(600, () => first.input.focus());
    }
    this.handle = cx.focus_handle();
    if (!first) this.handle.focus();
  }

  submit() {
    const p = props();
    // Closing a question first would read as declining it; the window closes it.
    if (!p.command.args?.ask) closeOverlay(p.overlay);
    run(p.command.name, { ...(p.command.args ?? {}), ...Object.fromEntries(this.fields.map((f) => [f.field, f.text])) });
  }

  key(e, cx) {
    if (e.key === "escape") { closeOverlay(props().overlay); cx.stop_propagation(); }
  }

  field(f) {
    const pick = props().pick;
    const control = f.choices
      ? (pick ? v_flex() : h_flex()).gap(6).children(f.choices.map((choice) =>
        ui.button(`pm-${f.field}-${choice}`, choice, choice === f.text ? "primary" : "secondary")
          .on_click((_e, cx) => { f.text = choice; if (pick) this.submit(); else cx.notify(); })))
      : ui.input(f.input, f.focused);
    return v_flex().gap(6).child(ui.label(f.label)).child(control)
      .when(Boolean(f.hint), (el) => el.child(div().text_size(ui.size.small).text_color(theme().dim).child(f.hint)));
  }

  render() {
    const p = props() ?? {};
    return ui.panel("prompt").track_focus(this.handle).on_key_down((e, cx) => this.key(e, cx))
      .child(ui.title((p.title ?? "").replace(/^./, (c) => c.toUpperCase())))
      .when(Boolean(p.detail), (el) => el.child(div().id("pm-detail").max_h(200).overflow_y_scroll().child(ui.description(p.detail))))
      .when(Boolean(p.fine), (el) => el.child(div().id("pm-fine").max_h(80).overflow_y_scroll().child(ui.label(p.fine))))
      .when(Boolean(p.note), (el) => el.child(ui.description(p.note)))
      .child(v_flex().gap(12).children(this.fields.map((f) => this.field(f))))
      .when(Boolean(p.command.args?.ask && shared("confirm.waiting")), (el) => el.child(ui.label(`${shared("confirm.waiting")} more waiting`)))
      .child(ui.footer(
        ui.button("pm-cancel", "Cancel").on_click(() => closeOverlay(p.overlay)),
        ...(p.pick ? [] : [ui.button("pm-save", p.submit ?? "Save", "primary").on_click(() => this.submit())])));
  }
}
