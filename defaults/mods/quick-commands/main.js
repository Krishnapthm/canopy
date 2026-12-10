import { View, div } from "gpui-kit";
import { h_flex, v_flex, InputState } from "gpui-base";
import { appHome, readTextFile, writeTextFile, exec, hc, home, terminals, spaces, canvasPanes, props, shared, setShared, nextCommand, notify, run, closeOverlay, theme, ui, settings } from "canopy";

const REV = "quick-commands.rev";
const NAME_FADE = 18;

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
    const { id } = item;
    const name = typeof item.name === "string" ? item.name.trim() : "";
    const run = typeof item.run === "string" ? item.run.trim() : "";
    if (typeof id !== "string" || !/^[a-z0-9][a-z0-9-]{0,31}$/.test(id))
      return invalid(field + ".id: must be 1-32 lowercase letters, digits or dashes, starting with a letter or digit");
    if (!name || name.length > 40 || /[\r\n]/.test(name))
      return invalid(field + ".name: must be one line, 1-40 characters");
    if (!run || run.length > 1000 || /[\r\n]/.test(run))
      return invalid(field + ".run: must be one line, 1-1000 characters");
    if (ids.has(id)) return invalid(field + ".id: duplicate " + JSON.stringify(id));
    const lowerName = name.toLowerCase();
    if (names.has(lowerName)) return invalid(field + ".name: duplicate " + JSON.stringify(name));
    ids.add(id);
    names.add(lowerName);
    commands.push({ id, name, run });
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

// The terminal a command's row controls: a running one in any space, else the one in `space`.
export function commandTerminal(list, id, space) {
  const mine = commandTerminals(list).filter(t => t.labels["canopy.command"] === id);
  return mine.find(running) ?? terminalFor(list, id, space);
}

// "Running for 12 min" from the start stamp Canopy put on the terminal; null when it has none.
export function runningFor(t, now) {
  if (!t || !running(t)) return null;
  const started = Number(t.labels?.["canopy.command.started"]);
  if (!Number.isFinite(started) || started <= 0) return null;
  const s = Math.max(0, Math.floor((now - started) / 1000));
  const text = s < 60 ? s + " sec" : s < 3600 ? Math.floor(s / 60) + " min" : Math.floor(s / 3600) + " h " + Math.floor(s % 3600 / 60) + " min";
  return "Running for " + text;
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
  // Load each copy; only the floating host copy receives mod commands.
  init(_props, cx) {
    this.commands = [];
    this.error = null;
    this.text = null;
    this.rev = shared(REV) ?? 0;
    this.starting = new Set();
    this.prev = null;
    this.shell = null;
    this.form = null;
    this.hovered = null;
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

  // The saved commands as they are on disk now. Throws when the file is invalid, so a start
  // never runs a cached command the file no longer has (the menu bar reads the file directly).
  async fresh() {
    const text = await readTextFile(this.path);
    const { commands, error } = parseCommands(text);
    if (error) throw new Error(error);
    this.text = text;
    this.commands = commands;
    this.error = null;
    return commands;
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
  async start(saved, space, cx) {
    // shortcut: local spaces only, add --on <machine> once remote runs are enabled (src/hc.rs REMOTE_ENABLED).
    if (space.machine) {
      notify({ level: "warning", title: saved.name, body: "Quick commands run on this computer only" });
      return;
    }
    let cmd;
    try {
      cmd = (await this.fresh()).find(c => c.id === saved.id);
    } catch (e) {
      notify({ level: "error", title: "Could not start " + saved.name, body: String(e?.message ?? e) });
      return;
    }
    if (!cmd) {
      notify({ level: "error", title: "Could not start " + saved.name, body: "It was removed from quick-commands.json" });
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
        // hc send waits while the shell holds a half-typed line and submits only after it
        // (checked with hc 0.1.23), so a rerun never joins the user's input.
        const result = t ? await hc(["send", t.address, cmd.run]).then(async r => {
          if (r.code === 0) await hc(["label", t.address, "canopy.command.started=" + Date.now()]);
          return r;
        }) : await hc([
          "run", "--bg", "--json", "--no-parent", "--cwd", space.folder || home(),
          "--label", "canopy.command=" + cmd.id,
          "--label", "canopy.command.name=" + cmd.name,
          "--label", "canopy.command.space=" + space.id,
          "--label", "canopy.command.started=" + Date.now(),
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
    if (name === "run" || name === "show" || name === "stop") {
      const list = terminals();
      const spaceList = spaces();
      let t;
      if (name !== "run" && args.terminal) {
        t = commandTerminals(list).find(t => t.address === args.terminal);
      } else {
        const r = resolve(args, name === "run" ? await this.fresh() : this.commands, spaceList, list, canvasPanes());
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
      : [...this.commands, { id, name, run }];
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

  // A name that never wraps: it clips, and the last NAME_FADE px fade into the row's color.
  // Mods can't give a div a gradient, so the fade is thin strips of that color (see files/main.js);
  // a hovered row's color is the translucent hover tint over the popover, so `lit` strips carry both.
  fadedName(text, t, lit) {
    const steps = NAME_FADE / 2;
    return div().relative().flex_1().min_w(0).overflow_hidden().child(div().whitespace_nowrap().child(text))
      .child(h_flex().absolute().top_0().bottom_0().right_0().w(NAME_FADE)
        .children(Array.from({ length: steps }, (_, i) => div().w(2).h_full().flex_none().bg(t.popover).opacity((i + 1) / steps)
          .when(lit, s => s.child(div().size_full().bg(t.hover))))));
  }

  // One command: its dot (pulsing while it runs), name and one Start or Stop button. Hovering adds
  // Open in a pane and Remove over the end of the name, like a pane header's buttons.
  row(cmd, list, activeSpace, t, now) {
    const lit = this.hovered === cmd.id;
    const inUse = commandTerminals(list).some(term => term.labels["canopy.command"] === cmd.id);
    const term = commandTerminal(list, cmd.id, activeSpace?.id);
    const state = stateOf(term);
    const busy = state === "running";
    const tip = runningFor(term, now) ?? (state === "done" ? "Finished, shell still open" : "Not run yet");
    const dot = div().size(7).rounded(4).flex_none().bg(busy ? t.accent : state === "done" ? t.dim : t.border);
    return ui.row("qc-" + cmd.id).flex_none()
      .on_hover((hovered, cx) => {
        if (hovered) this.hovered = cmd.id;
        else if (this.hovered === cmd.id) this.hovered = null;
        cx.notify();
      })
      .child(busy && settings().quick_commands_pulse !== false ? dot.loop("opacity", { from: 0.35, to: 1, period: 1600 }) : dot)
      .child(h_flex().id("qc-name-" + cmd.id).flex_1().min_w(0).h_full().items_center().tooltip(tip)
        .on_click((_e, cx) => this.edit(cmd, cx)).child(this.fadedName(cmd.name, t, lit)))
      .when(lit, el => el
        .child(ui.iconButton("qc-pane-" + cmd.id, "icons/square-terminal.svg", 24).tooltip("Open in a pane")
          .when(!term, b => b.opacity(0.45)).when(Boolean(term), b => b.on_click((_e, cx) => this.show(term, cx))))
        .child(ui.iconButton("qc-remove-" + cmd.id, "icons/trash-2.svg", 24).tooltip(inUse ? "Stop it first" : "Remove")
          .when(inUse, b => b.opacity(0.45))
          .when(!inUse, b => b.on_click((_e, cx) => cx.spawn(cx => this.save(this.commands.filter(c => c.id !== cmd.id), cx))))))
      .child(busy
        ? ui.iconButton("qc-stop-" + cmd.id, "icons/square.svg", 24).tooltip("Stop").on_click(() => this.stop(term))
        : ui.iconButton("qc-start-" + cmd.id, "icons/play.svg", 24).tooltip("Start").when(!activeSpace, b => b.opacity(0.45))
          .when(Boolean(activeSpace), b => b.on_click((_e, cx) => cx.spawn(cx => this.start(cmd, activeSpace, cx)))));
  }

  // The editor that replaces the list: name and command, Remove (not while it runs), Cancel and Save.
  editor(t, list) {
    const cmd = this.commands.find(c => c.id === this.form.id);
    const inUse = cmd && commandTerminals(list).some(term => term.labels["canopy.command"] === cmd.id);
    const close = (_e, cx) => {
      this.form = null;
      this.handle.focus();
      cx.notify();
    };
    return v_flex().w_full().min_h(0).id("quick-commands").bg(t.popover).p(5).gap(6).text_size(ui.size.text)
      .track_focus(this.handle).on_key_down((e, cx) => this.key(e, cx))
      .child(div().px(9).h(24).flex().items_center().text_size(15).font_semibold().child(cmd ? cmd.name : "New command"))
      .child(v_flex().px(9).gap(4).flex_none()
        .child(ui.label("Name")).child(ui.input(this.nameInput))
        .child(ui.label("Command")).child(ui.input(this.runInput)))
      .child(h_flex().px(9).gap(8).items_center().flex_none()
        .when(Boolean(cmd), row => row.child(ui.button("qc-remove", "Remove", "ghost")
          .tooltip(inUse ? "Stop it first" : "Remove").when(inUse, b => b.opacity(0.45))
          .when(!inUse, b => b.on_click((_e, cx) => cx.spawn(async cx => {
            if (await this.save(this.commands.filter(c => c.id !== cmd.id), cx)) close(null, cx);
          })))))
        .child(div().flex_1())
        .child(ui.button("qc-cancel", "Cancel").on_click(close))
        .child(ui.button("qc-save", "Save", "primary").on_click((_e, cx) => cx.spawn(cx => this.submit(cx)))));
  }

  // Render the command list inside the popup, in the Usage popup's layout.
  popup(list, activeSpace) {
    const t = theme();
    if (this.form) return this.editor(t, list);
    const now = Date.now();
    return v_flex().w_full().min_h(0).id("quick-commands").bg(t.popover).p(5).text_size(ui.size.text)
      .track_focus(this.handle).on_key_down((e, cx) => this.key(e, cx))
      .child(v_flex().id("qc-list").flex_1().min_h(0).overflow_y_scroll()
        .when(Boolean(this.error), el => el.child(div().px(9).text_color(t.red).child(this.error))
          .child(div().px(9).text_color(t.dim).child("Fix it in quick-commands.json")))
        .child(div().px(9).h(24).flex().items_center().text_size(15).font_semibold().child("Commands"))
        .when(this.commands.length === 0, el => el.child(div().px(9).py(6).text_color(t.dim).child("No saved commands yet")))
        .children(this.commands.map(cmd => this.row(cmd, list, activeSpace, t, now)))
        .child(div().h(1).mx(14).my(5).flex_none().bg(t.border))
        .child(ui.row("qc-new").flex_none().on_click((_e, cx) => this.edit(null, cx))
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
    if (props()?.list) return this.popup(list, activeSpace);

    const shown = new Set(live.filter(hasPane).map(t => t.address));
    const { next, done } = finishes(this.prev, list, shown);
    this.prev = next;
    for (const t of settings().quick_commands_finish_toast === false ? [] : done) {
      const spaceName = spaceList.find(s => s.id === t.labels["canopy.command.space"])?.name ?? "closed space";
      notify({ title: (t.labels["canopy.command.name"] ?? "Command") + " finished", body: spaceName,
        action: { name: "quick-commands.show", args: { terminal: t.address } } });
    }

    // The strip button (src/window/canvas_view.rs) opens the dropdown; this copy only hosts the commands
    // and the finish toasts, so it draws nothing.
    return div();
  }
}
