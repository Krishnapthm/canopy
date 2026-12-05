import { View, div } from "gpui-kit";
import { h_flex, v_flex, InputState } from "gpui-base";
import { appHome, readTextFile, writeTextFile, exec, hc, home, terminals, spaces, canvasPanes, placement, props, shared, setShared, nextCommand, notify, run, openOverlay, closeOverlay, theme, ui } from "canopy";

const REV = "quick-commands.rev";

// Validate the saved file and normalize the editable fields.
export function parseCommands(text) {
  if (text === null) return { commands: [], error: null };
  const invalid = (error) => ({ commands: [], error });
  let data;
  try {
    data = JSON.parse(text);
  } catch (e) {
    return invalid("quick-commands.json: " + e.message);
  }
  if (!Array.isArray(data?.commands)) return invalid('quick-commands.json: expected {"commands": [...]}');

  const commands = [], ids = new Set(), names = new Set();
  for (const [i, item] of data.commands.entries()) {
    const field = "commands[" + i + "]";
    if (!item || typeof item !== "object" || Array.isArray(item)) return invalid(field + ": expected an object");
    const { id, pinned = false } = item;
    const name = typeof item.name === "string" ? item.name.trim() : "";
    const run = typeof item.run === "string" ? item.run.trim() : "";
    if (typeof id !== "string" || !/^[a-z0-9][a-z0-9-]{0,31}$/.test(id))
      return invalid(field + ".id: must be 1-32 lowercase letters, digits or dashes, starting with a letter or digit");
    if (!name || name.length > 40 || /[\r\n]/.test(name))
      return invalid(field + ".name: must be one line, 1-40 characters");
    if (!run || run.length > 1000 || /[\r\n]/.test(run))
      return invalid(field + ".run: must be one line, 1-1000 characters");
    if (typeof pinned !== "boolean") return invalid(field + ".pinned: must be a boolean");
    if (ids.has(id)) return invalid(field + ".id: duplicate " + JSON.stringify(id));
    const lowerName = name.toLowerCase();
    if (names.has(lowerName)) return invalid(field + ".name: duplicate " + JSON.stringify(name));
    ids.add(id);
    names.add(lowerName);
    commands.push({ id, name, run, pinned });
  }
  return { commands, error: null };
}

// Write the same readable JSON format on every save.
export function serialize(commands) {
  return JSON.stringify({ commands }, null, 2) + "\n";
}

// Allocate a stable id even when multiple names have the same slug.
export function newId(name, taken) {
  const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 24) || "cmd";
  let id = slug;
  for (let n = 2; taken.includes(id); n++) id = slug + "-" + n;
  return id;
}

// Distinguish a foreground job from the shell left open for its output.
export function running(t) {
  const fg = t.foreground;
  if (!fg) return false;
  if (fg.pid != null && t.pid != null) return fg.pid !== t.pid;
  return t.program?.shell === false;
}

// Find live terminals owned by quick commands.
export function commandTerminals(list) {
  return list.filter(t => t.state === "live" && t.labels?.["canopy.command"]);
}

// Reuse the oldest live terminal for this command in this space.
export function terminalFor(list, id, space) {
  let oldest = null;
  for (const t of commandTerminals(list)) {
    if (t.labels["canopy.command"] === id && t.labels["canopy.command.space"] === space
      && (!oldest || t.created_ms < oldest.created_ms)) oldest = t;
  }
  return oldest;
}

// Report whether a command has a job, an idle shell or no terminal.
export function stateOf(t) {
  return !t ? "off" : running(t) ? "running" : "done";
}

// Detect completions whose output the user cannot already see.
export function finishes(prev, list, shown) {
  const next = new Map(), done = [];
  for (const t of commandTerminals(list)) {
    const busy = running(t);
    next.set(t.address, busy);
    if (prev?.get(t.address) === true && !busy && !shown.has(t.address)) done.push(t);
  }
  return { next, done };
}

// Resolve a saved command and the first available space in caller priority order.
export function resolve(args, commands, spaceList, list, panes) {
  const name = typeof args.name === "string" ? args.name.toLowerCase() : undefined;
  const command = commands.find(c => c.id === args.id)
    ?? commands.find(c => c.name.toLowerCase() === name);
  if (!command) return { error: "No quick command named " + (args.name ?? args.id) };
  const caller = list.find(t => t.address === args.terminal);
  const pane = panes.find(p => p.id === args.terminal);
  const space = [args.space, caller?.labels?.["herdr.space"], pane?.space]
    .find(id => spaceList.some(s => s.id === id)) ?? spaceList.find(s => s.active)?.id;
  return space === undefined ? { error: "No space to run it in" } : { command, space };
}

// Load shell startup files for the saved command and leave its output in a shell.
export function shellArgv(shell, run) {
  return shell.split("/").pop() === "fish"
    ? [shell, "-lic", "eval $argv[1]; exec (status fish-path) -li", run]
    : [shell, "-lic", 'eval "$1"; exec "$0" -li', shell, run];
}

// A kept terminal has a space label, which parking clears.
export function hasPane(t) {
  return Boolean(t.labels?.["herdr.space"]);
}

export default class QuickCommands extends View {
  // Load each copy and let only the floating pill receive mod commands.
  init(_props, cx) {
    this.commands = [];
    this.error = null;
    this.text = null;
    this.rev = shared(REV) ?? 0;
    this.starting = new Set();
    this.prev = null;
    this.count = null;
    this.pulse = false;
    this.shell = null;
    this.form = null;
    this.path = appHome() + "/quick-commands.json";
    cx.spawn(cx => this.load(cx));
    cx.spawn(async () => {
      try {
        const { stdout } = await exec("sh", ["-c", 'printf %s "${SHELL:-/bin/sh}"']);
        this.shell = stdout.trim() || "/bin/sh";
      } catch {
        this.shell = "/bin/sh";
      }
    });

    if (props()?.list) {
      this.handle = cx.focus_handle();
      this.handle.focus();
      return;
    }
    cx.spawn(async cx => {
      for (;;) {
        const message = await nextCommand();
        try {
          const { name, args = {} } = message.startsWith("{") ? JSON.parse(message) : { name: message };
          await this.command(name, args, cx);
        } catch (e) {
          notify({ level: "error", title: "Quick commands", body: String(e?.message ?? e) });
        }
        cx.notify();
      }
    });
  }

  // Keep the last valid list available when the file cannot be read or parsed.
  async load(cx) {
    const rev = this.rev;
    let text;
    try {
      text = await readTextFile(this.path);
    } catch (e) {
      notify({ level: "error", title: "Quick commands", body: String(e?.message ?? e) });
      return;
    }
    if (rev !== this.rev) return;
    this.text = text;
    const { commands, error } = parseCommands(text);
    this.error = error;
    if (error) notify({ level: "error", title: "Quick commands", body: error });
    else this.commands = commands;
    cx.notify();
  }

  // Save against the exact file snapshot and refresh the other copy on success.
  async save(commands, cx) {
    if (this.error) {
      notify({ level: "error", title: "Quick commands", body: "Fix quick-commands.json first: " + this.error });
      return false;
    }
    const text = serialize(commands);
    try {
      await writeTextFile(this.path, text, this.text);
    } catch {
      await this.load(cx);
      notify({ level: "warning", title: "Quick commands", body: "quick-commands.json changed on disk; try again" });
      return false;
    }
    this.text = text;
    this.commands = commands;
    this.rev = (shared(REV) ?? 0) + 1;
    setShared(REV, this.rev);
    cx.notify();
    return true;
  }

  // Show an active job, reuse its idle shell, or start a headless terminal.
  async start(cmd, space, cx) {
    // shortcut: local spaces only, add --on <machine> once remote runs are enabled (src/hc.rs REMOTE_ENABLED).
    if (space.machine) {
      notify({ level: "warning", title: cmd.name, body: "Quick commands run on this computer only" });
      return;
    }
    const key = cmd.id + "\0" + space.id;
    if (this.starting.has(key)) return;
    this.starting.add(key);
    try {
      const t = terminalFor(terminals(), cmd.id, space.id);
      if (t && running(t)) {
        this.show(t, cx);
        return;
      }
      const title = (t ? "Could not run " : "Could not start ") + cmd.name;
      try {
        const result = t ? await hc(["send", t.address, cmd.run]) : await hc([
          "run", "--bg", "--json", "--no-parent", "--cwd", space.folder || home(),
          "--label", "canopy.command=" + cmd.id,
          "--label", "canopy.command.name=" + cmd.name,
          "--label", "canopy.command.space=" + space.id,
          "--", ...shellArgv(this.shell ?? "/bin/sh", cmd.run),
        ]);
        if (result.code !== 0) notify({ level: "error", title, body: result.stderr || "hc exited with code " + result.code });
      } catch (e) {
        notify({ level: "error", title, body: String(e?.message ?? e) });
      }
    } finally {
      this.starting.delete(key);
    }
  }

  // Attach the terminal to a pane and show it in its space.
  show(t, _cx) {
    const space = t.labels["canopy.command.space"];
    if (spaces().some(s => s.id === space && !s.active)) run("space.select", { id: space });
    run("terminal.keep", { terminal: t.address });
    run("agent.focus", { terminal: t.address });
    if (props()?.list) closeOverlay(props().overlay);
  }

  // End the terminal and its job.
  stop(t) {
    run("terminal.kill", { terminal: t.address });
  }

  // Handle key bindings and toast actions addressed to the pill.
  async command(name, args, cx) {
    if (name === "open") {
      this.open();
      return;
    }
    if (name === "run" || name === "show" || name === "stop") {
      const list = terminals();
      const spaceList = spaces();
      let t;
      if (name !== "run" && args.terminal) {
        t = commandTerminals(list).find(t => t.address === args.terminal);
      } else {
        const r = resolve(args, this.commands, spaceList, list, canvasPanes());
        if (name === "run") {
          if (r.error) throw new Error(r.error);
          await this.start(r.command, spaceList.find(s => s.id === r.space), cx);
          return;
        }
        if (!r.error) t = terminalFor(list, r.command.id, r.space);
      }
      if (!t) throw new Error((args.name ?? args.id ?? args.terminal) + " is not running");
      if (name === "show") this.show(t, cx);
      else this.stop(t);
      return;
    }
    throw new Error("Unknown quick-commands command: " + name);
  }

  // Size the popup for the current rows, within its scrollable height.
  open() {
    const live = commandTerminals(terminals());
    const rows = live.length + this.commands.length;
    const height = Math.min(520, 96 + rows * 32 + (live.length ? 28 : 0) + (this.commands.length ? 28 : 0));
    openOverlay({ mod: "quick-commands", kind: "popup", width: 340, height, props: { list: true } });
  }

  // Create fresh inputs for a new command or the saved values being edited.
  edit(cmd, cx) {
    this.form = {
      id: cmd?.id ?? null,
      name: cmd?.name ?? "",
      run: cmd?.run ?? "",
    };
    this.nameInput = InputState.new({ value: this.form.name });
    this.runInput = InputState.new({ value: this.form.run });
    if (cmd) this.nameInput.set_selected_range({ start: 0, end: cmd.name.length });
    this.runInput.on("submit", (_e, cx) => cx.spawn(cx => this.submit(cx)));
    this.nameInput.focus();
    cx.notify();
  }

  // Validate edits before saving, then update the display name on live terminals.
  async submit(cx) {
    const form = this.form;
    if (!form) return;
    const name = this.nameInput.value(), run = this.runInput.value();
    const old = this.commands.find(c => c.id === form.id);
    if (form.id !== null && !old) {
      notify({ level: "error", title: "Quick commands", body: "This quick command was removed" });
      return;
    }
    const id = old?.id ?? newId(name, this.commands.map(c => c.id));
    const list = old
      ? this.commands.map(c => c.id === id ? { ...c, name, run } : c)
      : [...this.commands, { id, name, run, pinned: false }];
    const { commands, error } = parseCommands(serialize(list));
    if (error) {
      notify({ level: "error", title: "Quick commands", body: error });
      return;
    }
    if (!await this.save(commands, cx)) return;
    if (this.form === form) {
      this.form = null;
      this.handle.focus();
      cx.notify();
    }
    const newName = name.trim();
    if (old && old.name !== newName) {
      for (const t of commandTerminals(terminals()).filter(t => t.labels["canopy.command"] === id)) {
        const title = "Could not rename " + old.name;
        try {
          const result = await hc(["label", t.address, "canopy.command.name=" + newName]);
          if (result.code !== 0) notify({ level: "error", title, body: result.stderr || "hc exited with code " + result.code });
        } catch (e) {
          notify({ level: "error", title, body: String(e?.message ?? e) });
        }
      }
    }
  }

  // Let Escape dismiss the popup even while editing a field.
  key(e, cx) {
    if (e.key === "escape") {
      closeOverlay(props().overlay);
      cx.stop_propagation();
    }
  }

  // Render the saved list and the live terminals inside the popup.
  popup(list, live, spaceList, activeSpace) {
    const t = theme();
    const header = (text) => div().px(9).pt(8).pb(4).text_size(11).text_color(t.dim).child(text);
    return v_flex().w_full().min_h(0).id("quick-commands").bg(t.popover).p(5).text_size(ui.size.text)
      .track_focus(this.handle).on_key_down((e, cx) => this.key(e, cx))
      .child(v_flex().id("qc-list").flex_1().min_h(0).overflow_y_scroll()
        .when(Boolean(this.error), el => el.child(div().px(9).text_color(t.red).child(this.error))
          .child(div().px(9).text_color(t.dim).child("Fix it in quick-commands.json")))
        .when(live.length > 0, el => el.child(header("Running"))
          .children([...live].sort((a, b) => a.created_ms - b.created_ms).map(term => {
            const space = term.labels["canopy.command.space"];
            const show = (_e, cx) => this.show(term, cx);
            return ui.row("qc-live-" + term.address).flex_none()
              .child(h_flex().id("qc-output-" + term.address).flex_1().min_w(0).h_full().gap(8).items_center().on_click(show)
                .child(div().size(6).rounded(3).flex_none().bg(running(term) ? t.accent : t.dim))
                .child(div().flex_1().min_w(0).truncate().child(term.labels["canopy.command.name"] ?? "Command"))
                .when(space !== activeSpace?.id, body => body.child(div().max_w(100).truncate().text_color(t.dim)
                  .child(spaceList.find(s => s.id === space)?.name ?? "closed space"))))
              .child(ui.iconButton("qc-show-" + term.address, "icons/eye.svg", 24).tooltip("Show output").on_click(show))
              .child(ui.iconButton("qc-stop-" + term.address, "icons/square.svg", 24).tooltip("Stop").on_click(() => this.stop(term)));
          })))
        .child(header("Saved"))
        .when(this.commands.length === 0, el => el.child(div().px(9).py(6).text_color(t.dim).child("No saved commands yet")))
        .children(this.commands.map(cmd => {
          const state = stateOf(terminalFor(list, cmd.id, activeSpace?.id));
          const inUse = live.some(term => term.labels["canopy.command"] === cmd.id);
          return ui.row("qc-saved-" + cmd.id).flex_none()
            .child(h_flex().id("qc-run-" + cmd.id).flex_1().min_w(0).h_full().gap(8).items_center()
              .on_click((_e, cx) => {
                if (!activeSpace) {
                  notify({ level: "error", title: "Quick commands", body: "No space to run it in" });
                  return;
                }
                const overlay = props().overlay;
                cx.spawn(async cx => {
                  await this.start(cmd, activeSpace, cx);
                  closeOverlay(overlay);
                });
              })
              .child(div().flex_1().min_w(0).truncate().child(cmd.name))
              .when(state !== "off", body => body.child(div().text_color(t.dim).child(state))))
            .child(ui.iconButton("qc-pin-" + cmd.id, cmd.pinned ? "icons/pin-off.svg" : "icons/pin.svg", 24)
              .tooltip(cmd.pinned ? "Unpin" : "Pin to the top bar").on_click((_e, cx) =>
                cx.spawn(cx => this.save(this.commands.map(c => c.id === cmd.id ? { ...c, pinned: !c.pinned } : c), cx))))
            .child(ui.iconButton("qc-edit-" + cmd.id, "icons/pencil.svg", 24).tooltip("Edit").on_click((_e, cx) => this.edit(cmd, cx)))
            .child(ui.iconButton("qc-remove-" + cmd.id, "icons/trash-2.svg", 24)
              .tooltip(inUse ? "Stop it first" : "Remove").when(inUse, button => button.opacity(0.45))
              .when(!inUse, button => button.on_click((_e, cx) =>
                cx.spawn(cx => this.save(this.commands.filter(c => c.id !== cmd.id), cx)))));
        }))
        .child(div().h(1).mx(4).my(5).flex_none().bg(t.border))
        .child(this.form
          ? v_flex().px(9).gap(4).flex_none()
            .child(ui.label("Name")).child(ui.input(this.nameInput))
            .child(ui.label("Command")).child(ui.input(this.runInput))
            .child(ui.footer(ui.button("qc-cancel", "Cancel").on_click((_e, cx) => {
              this.form = null;
              this.handle.focus();
              cx.notify();
            }), ui.button("qc-save", "Save", "primary").on_click((_e, cx) => cx.spawn(cx => this.submit(cx)))))
          : ui.row("qc-new").flex_none().on_click((_e, cx) => this.edit(null, cx))
            .child(div().w(14).child("+")).child("New command")));
  }

  // Refresh saved commands on revision changes and keep the pill in sync with live jobs.
  render(cx) {
    const rev = shared(REV) ?? 0;
    if (rev !== this.rev) {
      this.rev = rev;
      cx.spawn(cx => this.load(cx));
    }
    const list = terminals(), live = commandTerminals(list), spaceList = spaces();
    const activeSpace = spaceList.find(s => s.active);
    if (props()?.list) return this.popup(list, live, spaceList, activeSpace);

    const shown = new Set(live.filter(hasPane).map(t => t.address));
    const { next, done } = finishes(this.prev, list, shown);
    this.prev = next;
    for (const t of done) {
      const spaceName = spaceList.find(s => s.id === t.labels["canopy.command.space"])?.name ?? "closed space";
      notify({ title: (t.labels["canopy.command.name"] ?? "Command") + " finished", body: spaceName,
        action: { name: "quick-commands.show", args: { terminal: t.address } } });
    }

    const count = live.filter(running).length;
    if (this.count !== null && count !== this.count) {
      this.pulse = true;
      this.pulseTimer?.cancel();
      this.pulseTimer = cx.timer.after(2000, cx => { this.pulse = false; cx.notify(); });
    }
    this.count = count;
    const t = theme();
    const pulse = (el) => el.loop("opacity", { from: 0.35, to: 1, period: 500 });
    return h_flex().when(Boolean(placement()?.vertical), el => el.flex_col()).gap(4).items_center()
      .children(this.commands.filter(cmd => cmd.pinned).map(cmd => {
        const term = terminalFor(list, cmd.id, activeSpace?.id);
        const state = stateOf(term);
        const label = h_flex().gap(6).items_center()
          .when(state !== "off", el => el.child(div().size(6).rounded(3).bg(state === "running" ? t.accent : t.dim)))
          .child(div().max_w(140).truncate().child(cmd.name));
        return ui.button("chip-" + cmd.id, label, "ghost").h(28).px(8)
          .tooltip((state === "running" ? "Show " : "Run ") + cmd.name)
          .when(!activeSpace, el => el.opacity(0.45))
          .when(Boolean(activeSpace), el => el.on_click((_e, cx) => {
            if (state === "running") this.show(term, cx);
            else cx.spawn(cx => this.start(cmd, activeSpace, cx));
          }));
      }))
      .child(div().relative()
        .child(ui.iconButton("qc-open", "icons/zap.svg", 28).tooltip("Quick commands").on_click(() => this.open())
          .when(this.pulse && count === 0, pulse))
        .when(count > 0, el => el.child(h_flex().absolute().top(0).right(0).min_w(14).h(14).rounded(7)
          .bg(t.accent).text_color(t.background).text_size(10).items_center().justify_center()
          .when(this.pulse, pulse).child(String(count)))));
  }
}
