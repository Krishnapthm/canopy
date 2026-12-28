import { View, div } from "gpui-kit";
import { h_flex, v_flex, InputState } from "gpui-base";
import { appHome, readTextFile, writeTextFile, exec, hc, home, terminals, spaces, canvasPanes, props, shared, setShared, nextCommand, notify, run, closeOverlay, theme, ui, settings } from "canopy";

const REV = "quick-commands.rev";
const NAME_FADE = 18;
/** Where a space keeps its own commands, relative to the space's folder. */
export const SPACE_FILE = ".canopy/commands.json";
/** Exit codes of a job the user interrupted (Ctrl+C, SIGTERM): stopped, not failed. */
const STOPPED = new Set([130, 143]);

// Validate one commands file and normalize the editable fields. `file` names it in errors;
// only global commands (app home) may restart on their own, never ones from a project folder.
export function parseCommands(text, { file = "quick-commands.json", global = true } = {}) {
  if (text === null) return { commands: [], error: null };
  const invalid = (error) => ({ commands: [], error: file + ": " + error });
  let data;
  try {
    data = JSON.parse(text);
  } catch (e) {
    return invalid(e.message);
  }
  if (!Array.isArray(data?.commands)) return invalid('expected {"commands": [...]}');

  const commands = [], ids = new Set(), names = new Set();
  for (const [i, item] of data.commands.entries()) {
    const field = "commands[" + i + "]";
    if (!item || typeof item !== "object" || Array.isArray(item)) return invalid(field + ": expected an object");
    const { id, restart } = item;
    const name = typeof item.name === "string" ? item.name.trim() : "";
    const run = typeof item.run === "string" ? item.run.trim() : "";
    if (typeof id !== "string" || !/^[a-z0-9][a-z0-9-]{0,31}$/.test(id))
      return invalid(field + ".id: must be 1-32 lowercase letters, digits or dashes, starting with a letter or digit");
    if (!name || name.length > 40 || /[\r\n]/.test(name))
      return invalid(field + ".name: must be one line, 1-40 characters");
    if (!run || run.length > 1000 || /[\r\n]/.test(run))
      return invalid(field + ".run: must be one line, 1-1000 characters");
    if (restart !== undefined && typeof restart !== "boolean") return invalid(field + ".restart: must be true or false");
    if (restart && !global) return invalid(field + ".restart: only global commands restart on their own");
    if (ids.has(id)) return invalid(field + ".id: duplicate " + JSON.stringify(id));
    const lowerName = name.toLowerCase();
    if (names.has(lowerName)) return invalid(field + ".name: duplicate " + JSON.stringify(name));
    ids.add(id);
    names.add(lowerName);
    commands.push(restart ? { id, name, run, restart } : { id, name, run });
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

// "global" or "space". Terminals started before scopes existed carry no scope and came from the global file.
export function scopeOf(t) {
  return t.labels?.["canopy.command.scope"] === "space" ? "space" : "global";
}

// Whether terminal `t` belongs to command `ref` ({id, scope, space}): a global command anywhere,
// a space command only in its own space.
export function owns(t, ref) {
  return t.labels["canopy.command"] === ref.id && scopeOf(t) === ref.scope
    && (ref.scope === "global" || t.labels["canopy.command.space"] === ref.space);
}

// The oldest live terminal of command `ref`, or null.
export function terminalFor(list, ref) {
  let oldest = null;
  for (const t of commandTerminals(list)) {
    if (owns(t, ref) && (!oldest || t.created_ms < oldest.created_ms)) oldest = t;
  }
  return oldest;
}

// The terminal a command's row controls: a running one first, else the oldest.
export function commandTerminal(list, ref) {
  return commandTerminals(list).find(t => owns(t, ref) && running(t)) ?? terminalFor(list, ref);
}

// The exit code the wrapper recorded for the last run, or null while running or never recorded.
export function exitCode(t) {
  const v = t?.labels?.["canopy.command.exit"];
  const n = v ? Number(v) : NaN;
  return Number.isInteger(n) ? n : null;
}

// A run that ended with an error, not one the user interrupted.
export function failed(t) {
  const code = exitCode(t);
  return code !== null && code !== 0 && !STOPPED.has(code);
}

// Report whether a command has a job, ended with an error, an idle shell or no terminal.
export function stateOf(t) {
  return !t ? "off" : running(t) ? "running" : failed(t) ? "failed" : "done";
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

// Runs that ended since the last listing: their exit label appeared. Keyed by the start stamp
// too, so the same exit code twice in a row still counts. `prev` null sets the baseline.
export function exits(prev, list) {
  const next = new Map(), ended = [];
  for (const t of commandTerminals(list)) {
    const code = t.labels["canopy.command.exit"];
    const key = code ? t.labels["canopy.command.started"] + ":" + code : null;
    next.set(t.address, key);
    if (prev && key && prev.get(t.address) !== key) ended.push(t);
  }
  return { next, ended };
}

// The space a command from `args` runs in, in caller priority order: explicit, the calling
// terminal's, the calling pane's, then the active one. Undefined when there is none.
export function pickSpace(args, spaceList, list, panes) {
  const caller = list.find(t => t.address === args.terminal);
  const pane = panes.find(p => p.id === args.terminal);
  return [args.space, caller?.labels?.["herdr.space"], pane?.space]
    .find(id => spaceList.some(s => s.id === id)) ?? spaceList.find(s => s.active)?.id;
}

// Find a command by id or case-insensitive name. `lists` is [{scope, commands}] in lookup order
// (the space's own first, so a project can override a global name).
export function findCommand(args, lists) {
  const name = typeof args.name === "string" ? args.name.toLowerCase() : undefined;
  for (const { scope, commands } of lists) {
    const command = commands.find(c => c.id === args.id) ?? commands.find(c => c.name.toLowerCase() === name);
    if (command) return { command, scope };
  }
  return { error: "No quick command named " + (args.name ?? args.id) };
}

// Shell code that records the last exit status on this terminal, so a failure shows up.
// It needs `hc` on PATH; without it the label is missing and the run shows as done.
function recordExit(fish) {
  return fish
    ? "hc label $HC_TERMINAL_ID canopy.command.exit=$status >/dev/null 2>&1"
    : 'hc label "$HC_TERMINAL_ID" canopy.command.exit=$? >/dev/null 2>&1';
}

const isFish = (shell) => shell.split("/").pop() === "fish";

// Load shell startup files for the saved command, record its exit and leave its output in a shell.
// The command runs in a subshell (fish: a child fish), so an `exit` in it ends only the command.
export function shellArgv(shell, run) {
  return isFish(shell)
    ? [shell, "-lic", "fish -c $argv[1]; " + recordExit(true) + "; exec (status fish-path) -li", run]
    : [shell, "-lic", '( eval "$1" ); ' + recordExit(false) + '; exec "$0" -li', shell, run];
}

// The line typed into a command's idle shell to run it again, quoted so a comment, quote or
// `exit` in the command can't swallow the exit recording.
export function rerunLine(shell, run) {
  return isFish(shell)
    ? "fish -c '" + run.replace(/[\\']/g, "\\$&") + "'; " + recordExit(true)
    : "( eval '" + run.replaceAll("'", "'\\''") + "' ); " + recordExit(false);
}

// The labels that mark a new command terminal.
export function commandLabels(ref, name, now) {
  return [
    "canopy.command=" + ref.id, "canopy.command.name=" + name, "canopy.command.scope=" + ref.scope,
    ...(ref.scope === "space" ? ["canopy.command.space=" + ref.space] : []),
    "canopy.command.started=" + now,
  ].flatMap(label => ["--label", label]);
}

// A kept terminal has a space label, which parking clears.
export function hasPane(t) {
  return Boolean(t.labels?.["herdr.space"]);
}

// A space whose own commands can be read and run here: local, with a folder.
const localSpace = (space) => Boolean(space && !space.machine && space.folder);

export default class QuickCommands extends View {
  // Load each copy; only the floating host copy receives mod commands.
  init(_props, cx) {
    this.global = { text: null, commands: [], error: null };
    // The active space's own commands; `folder` says which space folder they came from.
    this.local = { folder: null, text: null, commands: [], error: null };
    this.rev = shared(REV) ?? 0;
    this.starting = new Set();
    this.prev = null;
    this.form = null;
    this.hovered = null;
    // Every start waits for the real login shell, so an early start never runs in /bin/sh.
    this.shell = exec("sh", ["-c", 'printf %s "${SHELL:-/bin/sh}"'])
      .then(({ stdout }) => stdout.trim() || "/bin/sh", () => "/bin/sh");
    cx.spawn(cx => this.load(cx));

    if (props()?.list) {
      this.handle = cx.focus_handle();
      // Opened by the pointer resting on its button, the list leaves the keyboard where it is.
      if (!props().hovered) this.handle.focus();
      return;
    }
    cx.spawn(cx => this.restartAll(cx));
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

  // The file a scope's commands live in. `space` is the space object for scope "space".
  source(scope, space) {
    return scope === "global"
      ? { path: appHome() + "/quick-commands.json", file: "quick-commands.json", global: true }
      : { path: space.folder + "/" + SPACE_FILE, file: SPACE_FILE, global: false };
  }

  // The cached list for a scope (the space one only when it belongs to `space`).
  cache(scope, space) {
    return scope === "global" ? this.global : this.local.folder === space?.folder ? this.local : null;
  }

  // Read a scope's file into its cache. A bad file keeps the last good list and is reported once.
  async loadScope(scope, space, cx) {
    const rev = this.rev;
    const src = this.source(scope, space);
    let text;
    try {
      text = await readTextFile(src.path);
    } catch (e) {
      notify({ level: "error", title: "Quick commands", body: String(e?.message ?? e) });
      return;
    }
    // A newer save, or a switch to another space, made this read stale.
    if (rev !== this.rev || (scope === "space" && this.local.folder !== space.folder)) return;
    const { commands, error } = parseCommands(text, src);
    const cache = scope === "global" ? this.global : this.local;
    if (error && cache.error !== error) notify({ level: "error", title: "Quick commands", body: error });
    cache.text = text;
    cache.error = error;
    if (!error) cache.commands = commands;
    cx.notify();
  }

  // Load the global list and the active space's own list.
  async load(cx) {
    await this.loadScope("global", null, cx);
    const space = spaces().find(s => s.active);
    if (localSpace(space) && this.local.folder === space.folder) await this.loadScope("space", space, cx);
  }

  // A scope's commands as they are on disk now. Throws when the file is invalid, so a start
  // never runs a cached command the file no longer has (the menu bar reads the file directly).
  async fresh(scope, space) {
    const src = this.source(scope, space);
    const text = await readTextFile(src.path);
    const { commands, error } = parseCommands(text, src);
    if (error) throw new Error(error);
    const cache = this.cache(scope, space);
    if (cache) Object.assign(cache, { text, commands, error: null });
    return commands;
  }

  // Save against the exact file snapshot and refresh the other copy on success.
  async save(scope, space, commands, cx) {
    const cache = this.cache(scope, space);
    const src = this.source(scope, space);
    if (!cache) return false;
    if (cache.error) {
      notify({ level: "error", title: "Quick commands", body: "Fix " + src.file + " first: " + cache.error });
      return false;
    }
    const text = serialize(commands);
    try {
      if (cache.text === null && scope === "space") await exec("mkdir", ["-p", space.folder + "/.canopy"]);
      await writeTextFile(src.path, text, cache.text);
    } catch {
      await this.loadScope(scope, space, cx);
      notify({ level: "warning", title: "Quick commands", body: src.file + " changed on disk; try again" });
      return false;
    }
    cache.text = text;
    cache.commands = commands;
    this.rev = (shared(REV) ?? 0) + 1;
    setShared(REV, this.rev);
    cx.notify();
    return true;
  }

  // Show an active job, rerun in its idle shell, or start a headless terminal. Global commands
  // run in the home folder, space commands in their space's folder. True when it started or showed.
  async start(saved, scope, space, cx) {
    // shortcut: local spaces only, add --on <machine> once remote runs are enabled (src/hc.rs REMOTE_ENABLED).
    if (scope === "space" && !localSpace(space)) {
      notify({ level: "warning", title: saved.name, body: "Space commands run in a space on this computer" });
      return false;
    }
    const file = this.source(scope, space).file;
    let cmd;
    try {
      cmd = (await this.fresh(scope, space)).find(c => c.id === saved.id);
    } catch (e) {
      notify({ level: "error", title: "Could not start " + saved.name, body: String(e?.message ?? e) });
      return false;
    }
    if (!cmd) {
      notify({ level: "error", title: "Could not start " + saved.name, body: "It was removed from " + file });
      return false;
    }
    const ref = { id: cmd.id, scope, space: space?.id };
    const key = scope + "\0" + cmd.id + "\0" + (ref.space ?? "");
    if (this.starting.has(key)) return false;
    this.starting.add(key);
    try {
      const t = terminalFor(terminals(), ref);
      if (t && running(t)) {
        this.show(t, cx);
        return true;
      }
      const title = (t ? "Could not run " : "Could not start ") + cmd.name;
      const shell = await this.shell;
      try {
        // Clear the last exit first, so a fast failure is not wiped. hc send waits while the shell
        // holds a half-typed line and submits only after it (checked with hc 0.1.23).
        const result = t
          ? await hc(["label", t.address, "canopy.command.exit=", "canopy.command.started=" + Date.now()])
            .then(r => r.code === 0 ? hc(["send", t.address, rerunLine(shell, cmd.run)]) : r)
          : await hc([
            "run", "--bg", "--json", "--no-parent", "--cwd", scope === "space" ? space.folder : home(),
            ...commandLabels(ref, cmd.name, Date.now()),
            "--", ...shellArgv(shell, cmd.run),
          ]);
        if (result.code === 0) return true;
        notify({ level: "error", title, body: result.stderr || "hc exited with code " + result.code });
      } catch (e) {
        notify({ level: "error", title, body: String(e?.message ?? e) });
      }
      return false;
    } finally {
      this.starting.delete(key);
    }
  }

  // Start each global command marked `restart` that has no live terminal: after a reboot or a
  // core restart they come back. Runs once per launch and asks the core, not a listing that may
  // not have arrived yet.
  async restartAll(cx) {
    let commands;
    try {
      commands = (await this.fresh("global", null)).filter(c => c.restart);
    } catch {
      return; // load() reports the bad file.
    }
    const restarted = [];
    for (const cmd of commands) {
      try {
        const r = await hc(["ls", "--json", "--label", "canopy.command=" + cmd.id]);
        if (r.code !== 0) throw new Error(r.stderr || "hc exited with code " + r.code);
        // hc ls carries no labels; read each one so a space command with the same id doesn't count.
        let live = false;
        for (const t of JSON.parse(r.stdout).terminals ?? []) {
          const g = await hc(["get", t.address, "--json"]);
          if (g.code === 0 && scopeOf(JSON.parse(g.stdout)) === "global") live = true;
        }
        if (!live && await this.start(cmd, "global", null, cx)) restarted.push(cmd);
      } catch (e) {
        notify({ level: "error", title: "Could not restart " + cmd.name, body: String(e?.message ?? e) });
      }
    }
    if (restarted.length === 0) return;
    const first = restarted[0];
    notify({ title: "Restarted " + restarted.map(c => c.name).join(", "), body: "Quick commands set to restart",
      action: { name: "quick-commands.show", args: { id: first.id, scope: "global" } } });
  }

  // Show a command's output. A global command without a pane opens over the current view;
  // one with a pane, or a space command, opens in its space.
  show(t, _cx) {
    if (scopeOf(t) === "global" && !hasPane(t)) {
      run("terminal.peek", { terminal: t.address });
    } else {
      const space = t.labels["herdr.space"] || t.labels["canopy.command.space"];
      if (spaces().some(s => s.id === space && !s.active)) run("space.select", { id: space });
      run("terminal.keep", { terminal: t.address });
      run("agent.focus", { terminal: t.address });
    }
    if (props()?.list) closeOverlay(props().overlay);
  }

  // End the terminal and its job.
  stop(t) {
    run("terminal.kill", { terminal: t.address });
  }

  // Handle `canopy do quick-commands.<run|show|stop>`, key bindings, the menu bar and toast actions.
  // `scope` ("global" or "space") narrows the lookup; without it the space's own commands win.
  async command(name, args, cx) {
    if (name !== "run" && name !== "show" && name !== "stop") throw new Error("Unknown quick-commands command: " + name);
    const list = terminals();
    let t;
    if (name !== "run" && args.terminal) {
      t = commandTerminals(list).find(t => t.address === args.terminal);
    } else {
      const spaceList = spaces();
      const space = spaceList.find(s => s.id === pickSpace(args, spaceList, list, canvasPanes()));
      // Read the files now: this copy may not have loaded a space it never showed. A bad file
      // blocks run; show and stop skip it, so a running command can still be reached.
      const read = (scope) => name === "run" ? this.fresh(scope, space) : this.fresh(scope, space).catch(() => []);
      const lists = [];
      if (args.scope !== "global" && localSpace(space)) lists.push({ scope: "space", commands: await read("space") });
      if (args.scope !== "space") lists.push({ scope: "global", commands: await read("global") });
      const r = findCommand(args, lists);
      if (r.error) throw new Error(r.error);
      if (name === "run") {
        await this.start(r.command, r.scope, space, cx);
        return;
      }
      t = commandTerminal(list, { id: r.command.id, scope: r.scope, space: space?.id });
    }
    if (!t) throw new Error((args.name ?? args.id ?? args.terminal) + " is not running");
    if (name === "show") this.show(t, cx);
    else this.stop(t);
  }

  // Create fresh inputs for a new command or the saved values being edited, in one scope.
  edit(cmd, scope, space, cx) {
    this.form = {
      id: cmd?.id ?? null,
      scope,
      space,
      restart: Boolean(cmd?.restart),
    };
    this.nameInput = InputState.new({ value: cmd?.name ?? "" });
    this.runInput = InputState.new({ value: cmd?.run ?? "" });
    if (cmd) this.nameInput.set_selected_range({ start: 0, end: cmd.name.length });
    this.runInput.on("submit", (_e, cx) => cx.spawn(cx => this.submit(cx)));
    this.nameInput.focus();
    cx.notify();
  }

  // Validate edits before saving, then update the display name on live terminals.
  async submit(cx) {
    const form = this.form;
    if (!form) return;
    const cache = this.cache(form.scope, form.space);
    const src = this.source(form.scope, form.space);
    if (!cache) {
      notify({ level: "error", title: "Quick commands", body: "The space changed; open its commands again" });
      return;
    }
    const name = this.nameInput.value(), run = this.runInput.value();
    const old = cache.commands.find(c => c.id === form.id);
    if (form.id !== null && !old) {
      notify({ level: "error", title: "Quick commands", body: "This quick command was removed" });
      return;
    }
    const id = old?.id ?? newId(name, cache.commands.map(c => c.id));
    const edited = { id, name, run, ...(form.restart ? { restart: true } : {}) };
    const list = old ? cache.commands.map(c => c.id === id ? edited : c) : [...cache.commands, edited];
    const { commands, error } = parseCommands(serialize(list), src);
    if (error) {
      notify({ level: "error", title: "Quick commands", body: error });
      return;
    }
    if (!await this.save(form.scope, form.space, commands, cx)) return;
    if (this.form === form) {
      this.form = null;
      this.handle.focus();
      cx.notify();
    }
    const newName = name.trim();
    if (old && old.name !== newName) {
      const ref = { id, scope: form.scope, space: form.space?.id };
      for (const t of commandTerminals(terminals()).filter(t => owns(t, ref))) {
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

  // One command: its dot (pulsing while it runs, red when it failed), name and one Start or Stop
  // button. Hovering adds Open and Remove over the end of the name, like a pane header's buttons.
  row(cmd, scope, space, list, t, now) {
    const ref = { id: cmd.id, scope, space: space?.id };
    const key = scope + "-" + cmd.id;
    const lit = this.hovered === key;
    const inUse = commandTerminals(list).some(term => owns(term, ref));
    const term = commandTerminal(list, ref);
    const state = stateOf(term);
    const busy = state === "running";
    const tip = runningFor(term, now) ?? {
      failed: "Failed with exit code " + exitCode(term) + ", shell still open",
      done: "Finished, shell still open",
      off: "Not run yet",
    }[state] ?? "Running";
    const dot = div().size(7).rounded(4).flex_none()
      .bg(busy ? t.accent : state === "failed" ? t.red : state === "done" ? t.dim : t.border);
    return ui.row("qc-" + key).flex_none()
      .on_hover((hovered, cx) => {
        if (hovered) this.hovered = key;
        else if (this.hovered === key) this.hovered = null;
        cx.notify();
      })
      .child(busy && settings().quick_commands_pulse !== false ? dot.loop("opacity", { from: 0.35, to: 1, period: 1600 }) : dot)
      .child(h_flex().id("qc-name-" + key).flex_1().min_w(0).h_full().items_center().tooltip(tip)
        .on_click((_e, cx) => this.edit(cmd, scope, space, cx)).child(this.fadedName(cmd.name, t, lit)))
      .when(state === "failed" && !lit, el => el.child(div().flex_none().text_size(ui.size.small).text_color(t.red)
        .child("exit " + exitCode(term))))
      .when(lit, el => el
        .child(ui.iconButton("qc-pane-" + key, "icons/square-terminal.svg", 24).tooltip("Open")
          .when(!term, b => b.opacity(0.45)).when(Boolean(term), b => b.on_click((_e, cx) => this.show(term, cx))))
        .child(ui.iconButton("qc-remove-" + key, "icons/trash-2.svg", 24).tooltip(inUse ? "Stop it first" : "Remove")
          .when(inUse, b => b.opacity(0.45))
          .when(!inUse, b => b.on_click((_e, cx) => cx.spawn(cx => this.remove(cmd, scope, space, cx))))))
      .child(busy
        ? ui.iconButton("qc-stop-" + key, "icons/square.svg", 24).tooltip("Stop").on_click(() => this.stop(term))
        : ui.iconButton("qc-start-" + key, "icons/play.svg", 24).tooltip("Start")
          .on_click((_e, cx) => cx.spawn(cx => this.start(cmd, scope, space, cx))));
  }

  // Drop a command from its file.
  async remove(cmd, scope, space, cx) {
    const cache = this.cache(scope, space);
    return cache ? this.save(scope, space, cache.commands.filter(c => c.id !== cmd.id), cx) : false;
  }

  // The editor that replaces the list: name and command, restart for a global one, Remove
  // (not while it runs), Cancel and Save.
  editor(t, list) {
    const { scope, space } = this.form;
    const cmd = this.cache(scope, space)?.commands.find(c => c.id === this.form.id);
    const inUse = cmd && commandTerminals(list).some(term => owns(term, { id: cmd.id, scope, space: space?.id }));
    const close = (_e, cx) => {
      this.form = null;
      this.handle.focus();
      cx.notify();
    };
    const where = scope === "global" ? "Global" : space.name;
    return v_flex().size_full().min_h(0).id("quick-commands").bg(t.popover).p(5).gap(6).text_size(ui.size.text)
      .track_focus(this.handle).on_key_down((e, cx) => this.key(e, cx))
      .child(v_flex().px(9).pt(3).flex_none()
        .child(div().text_size(15).font_semibold().child(cmd ? cmd.name : "New command"))
        .child(ui.label(where)))
      .child(v_flex().px(9).gap(4).flex_none()
        .child(ui.label("Name")).child(ui.input(this.nameInput))
        .child(ui.label("Command")).child(ui.input(this.runInput)))
      .when(scope === "global", el => el.child(div().px(9).py(2).flex_none()
        .child(ui.checkbox("qc-restart", this.form.restart, "Start again when Canopy opens", (checked, cx) => {
          this.form.restart = checked;
          cx.notify();
        }))))
      .child(div().flex_1())
      .child(h_flex().px(9).gap(8).items_center().flex_none()
        .when(Boolean(cmd), row => row.child(ui.button("qc-remove", "Remove", "ghost")
          .tooltip(inUse ? "Stop it first" : "Remove").when(inUse, b => b.opacity(0.45))
          .when(!inUse, b => b.on_click((_e, cx) => cx.spawn(async cx => {
            if (await this.remove(cmd, scope, space, cx)) close(null, cx);
          })))))
        .child(div().flex_1())
        .child(ui.button("qc-cancel", "Cancel").on_click(close))
        .child(ui.button("qc-save", "Save", "primary").on_click((_e, cx) => cx.spawn(cx => this.submit(cx)))));
  }

  // One section of the list: a small heading, a file error, the rows and a New row.
  section(id, heading, scope, space, cache, empty, list, t, now) {
    const file = this.source(scope, space).file;
    return v_flex().flex_none()
      .child(div().px(9).h(24).flex().items_center().text_size(ui.size.small).text_color(t.dim).child(heading))
      .when(Boolean(cache.error), el => el.child(div().px(9).text_color(t.red).child(cache.error))
        .child(div().px(9).text_color(t.dim).child("Fix it in " + file)))
      .when(cache.commands.length === 0 && !cache.error, el => el.child(div().px(9).py(4).text_color(t.dim).child(empty)))
      .children(cache.commands.map(cmd => this.row(cmd, scope, space, list, t, now)))
      .child(ui.row("qc-new-" + id).flex_none().text_color(t.dim).on_click((_e, cx) => this.edit(null, scope, space, cx))
        .child(div().w(14).child("+")).child("New command"));
  }

  // Render the command list inside the popup: global commands, a separator, then the active
  // space's own commands (from <space folder>/.canopy/commands.json).
  popup(list, activeSpace) {
    const t = theme();
    if (this.form) return this.editor(t, list);
    const now = Date.now();
    const local = localSpace(activeSpace);
    return v_flex().size_full().min_h(0).id("quick-commands").bg(t.popover).p(5).text_size(ui.size.text)
      .track_focus(this.handle).on_key_down((e, cx) => this.key(e, cx))
      .child(v_flex().id("qc-list").flex_1().min_h(0).overflow_y_scroll()
        .child(div().px(9).h(24).flex().items_center().text_size(15).font_semibold().child("Commands"))
        .child(this.section("global", "Global", "global", null, this.global, "No global commands yet", list, t, now))
        .child(div().h(1).mx(14).my(5).flex_none().bg(t.border))
        .child(local
          ? this.section("space", activeSpace.name, "space", activeSpace, this.local, "No commands for this space yet", list, t, now)
          : div().px(9).py(6).text_color(t.dim).child(
            !activeSpace ? "Open a space to see its commands"
              : activeSpace.machine ? "Space commands run in a space on this computer"
              : "This space has no folder for its commands")));
  }

  // Refresh saved commands on revision or space changes, and toast runs that ended out of sight.
  render(cx) {
    const list = terminals(), spaceList = spaces();
    const activeSpace = spaceList.find(s => s.active);
    const rev = shared(REV) ?? 0;
    const folder = localSpace(activeSpace) ? activeSpace.folder : null;
    if (rev !== this.rev || folder !== this.local.folder) {
      this.rev = rev;
      // Claim the new folder now, so the next render doesn't read again or show the old space's list.
      if (folder !== this.local.folder) this.local = { folder, text: null, commands: [], error: null };
      cx.spawn(cx => this.load(cx));
    }
    if (props()?.list) return this.popup(list, activeSpace);

    const live = commandTerminals(list);
    const shown = new Set(live.filter(hasPane).map(t => t.address));
    const { next, ended } = exits(this.prev, list);
    this.prev = next;
    for (const t of ended) {
      const name = t.labels["canopy.command.name"] ?? "Command";
      const where = scopeOf(t) === "global" ? "Global"
        : spaceList.find(s => s.id === t.labels["canopy.command.space"])?.name ?? "closed space";
      const action = { name: "quick-commands.show", args: { terminal: t.address } };
      // A failure always toasts; a clean finish only when its output is out of sight.
      if (failed(t)) notify({ level: "error", title: name + " failed", body: "Exit code " + exitCode(t) + " in " + where, action });
      else if (exitCode(t) === 0 && !shown.has(t.address) && settings().quick_commands_finish_toast !== false)
        notify({ title: name + " finished", body: where, action });
    }

    // The strip button (src/window/canvas_view.rs) opens the dropdown; this copy only hosts the commands
    // and the toasts, so it draws nothing.
    return div();
  }
}
