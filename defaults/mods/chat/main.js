// The orchestrator's chat pane: one conversation that runs Canopy.
// The app owns the brain process and the thread (src/chat.rs); this pane only draws what it
// is told and sends what you type. Events arrive through nextCommand() as JSON
// {name, args}: state, history, entry, delta, turn. Everything the brain writes is shown as
// plain text, never as markup or commands.
import { View, div, svg, image } from "gpui-kit";
import { v_flex, h_flex, InputState } from "gpui-base";
import { run, props, theme, ui, nextCommand } from "canopy";

const EXAMPLES = [
  "What is every agent on the canvas doing right now?",
  "The login screen breaks on small phones. Find out why, fix it, and show me it working.",
  "Start a reviewer for the open diff and tell me when it has notes.",
];

// A brain's or helper's icon: tinted svgs follow the text color, branded ones draw as images.
const icon = (p, size, color) => !p?.icon ? div().size(size).flex_none()
  : p.tint === false ? image(p.icon).w(size).h(size).flex_none() : svg(p.icon).size(size).flex_none().text_color(color);

// Code fences stay text: they only switch to the monospace font, nothing runs or renders.
function blocks(text) {
  const out = [];
  let mono = false, lines = [];
  const flush = () => { if (lines.length) out.push({ mono, text: lines.join("\n") }); lines = []; };
  for (const line of String(text ?? "").split("\n")) {
    if (line.trimStart().startsWith("```")) { flush(); mono = !mono; continue; }
    lines.push(line);
  }
  flush();
  return out;
}

const dot = (status, t) => ({ working: t.working, blocked: t.blocked, done: t.done, error: t.red }[status] ?? t.muted);

export default class Chat extends View {
  init(_props, cx) {
    this.pane = props()?.pane;
    this.state = null;
    this.entries = [];
    this.live = "";
    this.menu = null; // "project" | "brain" | "model" | "effort"
    this.input = InputState.new({ placeholder: "Ask the orchestrator" });
    this.focused = false;
    this.input.on("submit", (_e, cx) => this.send(cx));
    this.input.on("focus", (_e, cx) => { this.focused = true; cx.notify(); });
    this.input.on("blur", (_e, cx) => { this.focused = false; cx.notify(); });
    cx.spawn(async (cx) => {
      for (;;) {
        const raw = await nextCommand();
        let c;
        try { c = JSON.parse(raw); } catch { continue; }
        this.receive(c.name, c.args ?? {});
        cx.notify();
      }
    });
    run("chat.hello", {});
  }

  receive(name, a) {
    switch (name) {
      case "state": this.state = a; break;
      case "history": this.entries = a.entries ?? []; this.live = ""; break;
      case "entry":
        if (a.entry?.kind === "assistant") this.live = "";
        // An approval or helper updates in place by id.
        if (a.entry?.id && this.entries.some(e => e.id === a.entry.id && e.kind === a.entry.kind)) {
          this.entries = this.entries.map(e => e.id === a.entry.id && e.kind === a.entry.kind ? a.entry : e);
        } else this.entries = [...this.entries, a.entry];
        break;
      case "delta": this.live += a.text ?? ""; break;
      case "turn": if (this.state) this.state = { ...this.state, running: !!a.running }; if (!a.running) this.live = ""; break;
      default: break;
    }
  }

  send(cx, text) {
    const body = (text ?? this.input.value()).trim();
    if (!body) return;
    run("chat.send", { text: body });
    if (text === undefined) this.input.set_value("");
    cx.notify();
  }

  // ---- header ---------------------------------------------------------------

  pill(id, children, onClick, t, active) {
    return h_flex().id(id).gap(6).items_center().h(24).px(8).rounded(ui.size.radiusSm)
      .border_1().border_color(active ? t.accent : t.border).bg(active ? t.selected : t.input)
      .text_size(ui.size.small).text_color(t.foreground).cursor_pointer().hover(s => s.bg(t.hover))
      .on_click((_e, cx) => { onClick(); cx.notify(); }).children(children);
  }

  header(s, t) {
    const toggle = (m) => () => { this.menu = this.menu === m ? null : m; };
    const project = s.project?.name ?? "General";
    return h_flex().id("chat-head").flex_none().gap(6).items_center().px(10).py(8)
      .border_b_1().border_color(t.border)
      .child(this.pill("chat-project", [
        div().size(8).rounded_full().bg(dot(s.project?.status, t)),
        div().child(project).truncate().max_w(180),
        div().text_color(t.dim).child(s.follow ? "follows space" : "pinned"),
      ], toggle("project"), t, this.menu === "project"))
      .child(div().flex_1())
      .child(this.pill("chat-brain", [icon(s.brain, 14, t.foreground), div().child(s.brain?.label ?? "No brain")], toggle("brain"), t, this.menu === "brain"))
      .when(!!(s.models?.length), el => el.child(this.pill("chat-model", [div().child(s.model || "default model")], toggle("model"), t, this.menu === "model")))
      .when(!!(s.efforts?.length), el => el.child(this.pill("chat-effort", [div().child(s.effort || "default effort")], toggle("effort"), t, this.menu === "effort")));
  }

  // The open picker: a short list under the header.
  picker(s, t) {
    const rows = {
      project: [{ id: "follow", label: "Follow the active space", on: s.follow }, ...(s.threads ?? []).map(p => ({ id: p.slug, label: p.name, status: p.status, on: !s.follow && p.slug === s.project?.slug }))],
      brain: [
        ...(s.brains ?? []).map(b => ({ id: b.name, label: b.label, icon: b, on: b.name === s.brain?.name, note: b.kind === "api" ? b.model : null })),
        // The key of the api brain in use lives in the system keychain, never in config.toml.
        ...(s.brain?.kind === "api" ? [{ id: "@key", label: "Set API key…" }, { id: "@key-remove", label: "Remove API key" }] : []),
      ],
      model: ["", ...(s.models ?? [])].map(m => ({ id: m, label: m || "CLI default", on: m === (s.model ?? "") })),
      effort: ["", ...(s.efforts ?? [])].map(m => ({ id: m, label: m || "CLI default", on: m === (s.effort ?? "") })),
    }[this.menu] ?? [];
    const pick = (r) => {
      const m = this.menu;
      this.menu = null;
      if (m === "project") run("chat.project", r.id === "follow" ? { follow: true } : { slug: r.id });
      else if (r.id === "@key") run("chat.api_key", {});
      else if (r.id === "@key-remove") run("chat.api_key_remove", {});
      else if (m === "brain") run("chat.brain", { name: r.id });
      else if (m === "model") run("chat.model", { model: r.id });
      else run("chat.effort", { effort: r.id });
    };
    return v_flex().id("chat-picker").flex_none().mx(10).mb(6).p(4).gap(2).rounded(ui.size.radius)
      .bg(t.popover).border_1().border_color(t.border).max_h(220).overflow_y_scroll()
      .children(rows.map((r, i) => ui.row(`chat-pick-${i}`, r.on).gap(8).items_center()
        .on_click((_e, cx) => { pick(r); cx.notify(); })
        .when(!!r.icon, el => el.child(icon(r.icon, 14, t.foreground)))
        .when(r.status !== undefined, el => el.child(div().size(8).rounded_full().bg(dot(r.status, t))))
        .child(div().flex_1().truncate().child(r.label))
        .when(!!r.note, el => el.child(div().text_color(t.dim).text_size(ui.size.small).child(r.note)))));
  }

  // ---- transcript -----------------------------------------------------------

  text(body, t) {
    return v_flex().gap(6).children(blocks(body).map(b => b.mono
      ? div().p(8).rounded(ui.size.radiusSm).bg(t.input).border_1().border_color(t.border).font_family("monospace").text_size(ui.size.small).child(b.text)
      : div().child(b.text)));
  }

  chip(id, glyph, label, detail, t, color) {
    return h_flex().id(id).gap(6).items_center().text_size(ui.size.small).text_color(t.dim)
      .child(div().flex_none().text_color(color ?? t.muted).child(glyph))
      .child(div().flex_none().text_color(t.foreground).child(label))
      .when(!!detail, el => el.child(div().truncate().child(detail)));
  }

  card(id, t, border) {
    return v_flex().id(id).gap(8).p(10).rounded(ui.size.radius).bg(t.raised ?? t.popover).border_1().border_color(border ?? t.border);
  }

  entry(e, i, t) {
    const id = `chat-e-${i}`;
    switch (e.kind) {
      case "user":
        return h_flex().id(id).justify_end().child(div().max_w(420).px(10).py(6).rounded(ui.size.radius).bg(t.selected).child(this.text(e.text, t)));
      case "assistant":
        return div().id(id).child(this.text(e.text, t));
      case "tool":
        return this.chip(id, e.ok === false ? "✕" : "›", e.name, e.summary, t, e.ok === false ? t.red : t.muted);
      case "helper":
        return h_flex().id(id).gap(8).items_center().px(8).py(6).rounded(ui.size.radiusSm).border_1().border_color(t.border)
          .cursor_pointer().hover(s => s.bg(t.hover)).on_click(() => run("pane.focus", { pane: e.terminal }))
          .child(icon(e.program, 14, t.foreground))
          .child(div().font_medium().child(e.name ?? e.terminal))
          .child(div().text_color(t.dim).text_size(ui.size.small).child(e.terminal))
          .child(div().flex_1())
          .child(div().size(8).rounded_full().bg(dot(e.status, t)))
          .child(div().text_color(t.dim).text_size(ui.size.small).child(e.status ?? ""));
      case "approval": {
        const pending = e.state === "pending";
        return this.card(id, t, pending ? t.blocked : t.border)
          .child(h_flex().gap(6).items_center().child(div().font_semibold().child(pending ? "Approve?" : e.state === "denied" ? "Denied" : "Allowed")).child(div().text_color(t.dim).child(e.tool)))
          .when(!!e.detail, el => el.child(div().p(8).rounded(ui.size.radiusSm).bg(t.input).font_family("monospace").text_size(ui.size.small).child(e.detail)))
          .when(pending, el => el.child(h_flex().gap(6).justify_end()
            .child(ui.button(`${id}-deny`, "Deny", "ghost").on_click(() => run("chat.approve", { id: e.id, decision: "deny" })))
            .child(ui.button(`${id}-always`, "Always allow", "secondary").on_click(() => run("chat.approve", { id: e.id, decision: "always" })))
            .child(ui.button(`${id}-allow`, "Allow", "primary").on_click(() => run("chat.approve", { id: e.id, decision: "allow" })))));
      }
      case "verify":
        // A helper's report: plain text only. A screenshot path opens as an image pane.
        return this.card(id, t, e.ok ? t.done : t.red)
          .child(h_flex().gap(6).items_center()
            .child(div().font_semibold().text_color(e.ok ? t.done : t.red).child(e.ok ? "PASS" : "FAIL"))
            .child(div().min_w(0).truncate().child(e.check ?? "")))
          .when(!!e.steps, el => el.child(div().text_size(ui.size.small).text_color(t.dim).child(e.steps)))
          .children((e.shots ?? []).map((p, j) => h_flex().id(`${id}-s${j}`).gap(6).items_center().text_size(ui.size.small).text_color(t.accent ?? t.foreground)
            .cursor_pointer().hover(s => s.bg(t.hover)).on_click(() => run("canvas.pane_new", { kind: "file", path: p }))
            .child(div().truncate().child(p))))
          .when(!(e.shots?.length), el => el.child(div().text_color(t.blocked).text_size(ui.size.small).child("No screenshot attached: no evidence")));
      case "error":
        return this.card(id, t, t.red).child(div().text_color(t.red).font_medium().child(e.message ?? "Something went wrong"))
          .when(!!e.fix, el => el.child(div().text_color(t.dim).child(e.fix)))
          .when(!!e.action, el => el.child(h_flex().justify_end().child(ui.button(`${id}-act`, e.action.label, "secondary").on_click(() => run(e.action.command, e.action.args ?? {})))));
      case "notice":
        return h_flex().id(id).gap(8).items_center().text_size(ui.size.small).text_color(t.dim)
          .child(div().h(1).flex_1().bg(t.border)).child(div().child(e.text)).child(div().h(1).flex_1().bg(t.border));
      default:
        return div().id(id);
    }
  }

  empty(s, t) {
    return v_flex().id("chat-empty").flex_1().gap(10).justify_center().items_center().p(24)
      .child(div().text_size(ui.size.title).font_semibold().child("One chat that runs Canopy"))
      .child(div().max_w(380).text_color(t.dim).child("The orchestrator reads every pane, starts helper agents you can watch, and checks their work. It never edits files itself."))
      .child(v_flex().gap(6).pt(6).children(EXAMPLES.map((x, i) => div().id(`chat-ex-${i}`).max_w(380).px(10).py(6)
        .rounded(ui.size.radiusSm).border_1().border_color(t.border).cursor_pointer().hover(st => st.bg(t.hover))
        .on_click((_e, cx) => this.send(cx, x)).child(x))))
      .when(!s?.brain, el => el.child(div().pt(6).text_color(t.blocked).child("No brain is set up. Add one under [brain] in config.toml.")));
  }

  composer(s, t) {
    const running = !!s?.running;
    return v_flex().id("chat-compose").flex_none().gap(6).p(10).border_t_1().border_color(t.border)
      .child(h_flex().gap(6).items_center()
        .child(div().flex_1().child(ui.input(this.input, this.focused)))
        .child(running
          ? ui.button("chat-stop", "Stop", "destructive").on_click(() => run("chat.stop", {}))
          : ui.button("chat-send", "Send", "primary").on_click((_e, cx) => this.send(cx))))
      .child(h_flex().gap(8).text_size(ui.size.small).text_color(t.dim)
        .child(div().child(running ? (s?.steer ? "Working. Send to steer this turn." : "Working. Messages wait for this turn.") : "Enter sends."))
        .child(div().flex_1())
        .when(!!s?.usage, el => el.child(div().child(s.usage))));
  }

  render() {
    const t = theme(), s = this.state ?? {};
    const shown = this.entries.slice(-400);
    const body = shown.length === 0 && !this.live
      ? this.empty(this.state, t)
      : v_flex().id("chat-log").flex_1().min_h(0).overflow_y_scroll().gap(10).px(12).py(10)
        .children(shown.map((e, i) => this.entry(e, i, t)))
        .when(!!this.live, el => el.child(div().id("chat-live").child(this.text(this.live, t))))
        .when(!!s.running && !this.live, el => el.child(div().text_color(t.dim).text_size(ui.size.small).child("Thinking…")));
    return v_flex().size_full().min_h(0).bg(t.page ?? t.background).text_color(t.foreground).text_size(ui.size.text)
      .child(this.header(s, t))
      .when(!!this.menu, el => el.child(this.picker(s, t)))
      .child(body)
      .child(this.composer(s, t));
  }
}
