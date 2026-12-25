// Modified for Canopy.
// App-owned settings mod. Writes changes immediately; no Save step.

import { View, div, svg, image } from "gpui-kit";
import { v_flex, h_flex, Scrollbar, InputState, Input, Popup } from "gpui-base";
import { commands, keys, nextCommand, openOverlay, setShared, notify, run, theme, themes, fonts, settings, exec, layouts, shared, appHome, readTextFile, writeTextFile, configSettings, withSettings, configKeys, withKeys, playSound, props, closeOverlay, window, ui } from "canopy";

const I = (name) => `frame/settings/${name}.svg`;

const SECTIONS = [
  { id: "look", title: "Look", icon: "palette" },
  ...(window()?.platform === "macos" ? [{ id: "keyboard", title: "Keyboard", icon: "keyboard" }] : []),
  { id: "shortcuts", title: "Shortcuts", icon: "keyboard" },
  { id: "voice", title: "Voice", icon: "mic" },
  { id: "alerts", title: "Alerts", icon: "bell" },
];

// Who turns speech into text. `keys` and `models` are where the provider gives them out.
const ENGINES = [
  { id: "apple", name: "Apple", about: "Free. Your voice stays on this Mac." },
  { id: "openai", name: "OpenAI", about: "About $0.02 a minute. Needs an API key.", keys: "https://platform.openai.com/api-keys", models: "https://platform.openai.com/docs/models" },
  { id: "elevenlabs", name: "ElevenLabs", about: "About $0.22 an hour. Needs an API key.", keys: "https://elevenlabs.io/app/settings/api-keys", models: "https://elevenlabs.io/docs/overview/models" },
  { id: "local", name: "Local server", about: "Your own server that speaks OpenAI's API." },
];

const LOOKS = { main: "Canopy", terminals: "Terminals" };
const APPEARANCES = [
  ["system", "System"],
  ["light", "Light"],
  ["dark", "Dark"],
];

// What the app uses when config.toml names no font (settings.rs).
const DEFAULT_FONT = "JetBrains Mono";
const DEFAULT_UI_FONT = "Geist";

// Keep argument-bearing actions distinct, including object bindings.
function actionName(action) {
  return typeof action === "string" ? action : JSON.stringify(action);
}

function commandName(action) {
  return typeof action === "string" ? action.split(":")[0] : action.command;
}

function normalizedKey(key, secondary) {
  return key.trim().split(/\s+/).map(chord => {
    const parts = chord.split("-");
    const key = parts.pop();
    if (/^[A-Z]$/.test(key)) parts.push("shift");
    const modifiers = parts.map(p => ({ super: "cmd", win: "cmd", secondary })[p.toLowerCase()] ?? p.toLowerCase());
    return [...new Set(modifiers)].sort().concat(key.toLowerCase()).join("-");
  }).join(" ");
}

function shortcutIndex(bindings, secondary) {
  const keys = new Map(), actions = new Map();
  for (const [key, action] of Object.entries(bindings)) {
    const normalized = normalizedKey(key, secondary);
    keys.set(key, normalized);
    if (!actions.has(normalized)) actions.set(normalized, []);
    actions.get(normalized).push(actionName(action));
  }
  return { keys, actions };
}

function parseShortcuts(raw) {
  const value = JSON.parse(raw);
  const object = v => v !== null && typeof v === "object" && !Array.isArray(v);
  if (!object(value) || Object.values(value).some(section => !object(section) || Object.values(section).some(action => typeof action !== "string" && !(object(action) && typeof action.command === "string")))) {
    throw new Error("Shortcuts must be sections of key actions.");
  }
  return value;
}

function matchesShortcut(row, query) {
  return `${row.name} ${row.about} ${row.current.join(" ")} ${row.defaults.join(" ")}`.toLowerCase().includes(query.trim().toLowerCase());
}

// Replace only this action; a collision never takes another action's key away.
function bindShortcut(current, row, nextKeys, secondary) {
  const bindings = current[row.section] ?? (current[row.section] = {});
  for (const [key, action] of Object.entries(bindings)) {
    if (actionName(action) === row.name) delete bindings[key];
  }
  const { actions } = shortcutIndex(bindings, secondary);
  for (const key of nextKeys) {
    const normalized = normalizedKey(key, secondary);
    if (normalized === "alt-ctrl-shift-escape") throw new Error("Ctrl+Alt+Shift+Esc is reserved for restoring Canopy.");
    const other = actions.get(normalized) ?? [];
    if (other.length) throw new Error(`${row.section}: ${key} already binds ${other.join(", ")}. Clear that binding first.`);
    bindings[key] = row.action;
  }
}

function resetShortcuts(current, defaults, catalog, secondary, row = null) {
  if (row) {
    const keys = Object.entries(defaults[row.section] ?? {}).filter(([, action]) => actionName(action) === row.name).map(([key]) => key);
    bindShortcut(current, row, keys, secondary);
    return;
  }
  const known = new Set(catalog.map(c => c.name));
  for (const [section, bindings] of Object.entries(current)) {
    const shipped = new Set(Object.values(defaults[section] ?? {}).map(actionName));
    for (const [key, action] of Object.entries(bindings)) {
      if (known.has(commandName(action)) || shipped.has(actionName(action))) delete bindings[key];
    }
  }
  for (const row of shortcutRows({}, defaults, [])) bindShortcut(current, row, row.defaults, secondary);
}

// Prepare descriptions and collision warnings once per revision.
function shortcutRows(current, defaults, catalog, secondary) {
  const about = new Map(catalog.map(c => [c.name, c.about]));
  const represented = new Set();
  const indexes = new Map(Object.entries(current).map(([section, bindings]) => [section, shortcutIndex(bindings, secondary)]));
  const rows = new Map();
  for (const [source, field] of [[current, "current"], [defaults, "defaults"]]) {
    for (const [section, bindings] of Object.entries(source)) {
      for (const [key, action] of Object.entries(bindings)) {
        const id = JSON.stringify([section, actionName(action)]);
        represented.add(commandName(action));
        if (!rows.has(id)) rows.set(id, { id, section, action, name: actionName(action), about: about.get(commandName(action)) ?? "Custom key action", current: [], defaults: [], warnings: [] });
        const row = rows.get(id);
        row[field].push(key);
        if (field === "current") {
          const { keys, actions } = indexes.get(section);
          for (const other of actions.get(keys.get(key))) if (other !== row.name) row.warnings.push(`${key} also binds ${other}`);
        }
      }
    }
  }
  for (const c of catalog) {
    if (represented.has(c.name)) continue;
    const id = JSON.stringify(["global", c.name]);
    rows.set(id, { id, section: "global", action: c.name, name: c.name, about: c.about, current: [], defaults: [], warnings: [] });
  }
  return [...rows.values()].sort((a, b) => a.section.localeCompare(b.section) || a.name.localeCompare(b.name));
}

export default class Settings extends View {
  init(_props, cx) {
    const asked = props()?.section;
    this.section = SECTIONS.some((s) => s.id === asked) ? asked : "look";
    this.picking = null; // "font" | "ui_font" while its list is open
    this.filter = "";
    this.fontInput = InputState.new({ placeholder: "Type to search fonts" });
    this.fontInput.on("change", (_e, cx) => { this.filter = this.fontInput.value(); cx.notify(); });
    this.canvasColorInput = InputState.new({ placeholder: "#1E1E1E" });
    this.canvasColorInput.on("change", (_e, cx) => { const color = this.canvasColorInput.value(); if (/^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(color)) this.change((q) => { q.canvas_color = color; }, cx); });
    this.secondary = window()?.platform === "macos" ? "cmd" : "ctrl";
    this.shortcutQuery = "";
    this.shortcutInput = InputState.new({ placeholder: "Search actions, descriptions or keys" });
    this.shortcutInput.on("change", (_e, cx) => { this.shortcutQuery = this.shortcutInput.value(); cx.notify(); });
    this.shortcutInput.on("focus", (_e, cx) => { this.cancelShortcut(); cx.notify(); });
    this.voice = null; // what `voice.status` answered
    this.downloading = false;
    this.replacingKey = false;
    this.keyInput = InputState.new({ placeholder: "Paste your API key" });
    this.keyInput.set_masked(true);
    this.keyInput.on("submit", (_e, cx) => this.saveKey(cx));
    this.voiceInputs = {};
    for (const [key, placeholder] of [["voice_base_url", "http://localhost:8000/v1"], ["voice_model", "Model name"], ["voice_language", "Automatic"]]) {
      const input = InputState.new({ placeholder });
      const save = (_e, cx) => {
        const text = input.value().trim();
        if (text !== (this.person[key] ?? "")) this.setVoice(key, text, "", cx);
      };
      input.on("submit", save);
      input.on("blur", save);
      this.voiceInputs[key] = input;
    }
    // Saved as you type once it is a number the app takes, so closing the page loses nothing.
    this.stopInput = InputState.new({ placeholder: "60" });
    const stopAfter = () => { const text = this.stopInput.value().trim(); return text === "" ? 60 : /^\d+$/.test(text) && (+text === 0 || (+text >= 5 && +text <= 3600)) ? +text : null; };
    this.stopInput.on("change", (_e, cx) => {
      const seconds = stopAfter();
      if (seconds !== null && seconds !== (this.person.voice_stop_after ?? 60)) this.setVoice("voice_stop_after", seconds, 60, cx);
    });
    this.stopInput.on("blur", () => {
      if (stopAfter() !== null) return;
      notify({ title: "That time was not saved", body: "Type 5 to 3600 seconds, or 0 to never stop.", level: "error" });
      this.stopInput.set_value(String(this.person.voice_stop_after ?? 60));
    });
    this.recording = null;
    this.shortcutBusy = false;
    this.shortcutRevision = null;
    this.preparedShortcuts = null;
    this.shortcutDefaults = {};
    this.shortcutError = null;
    this.person = {};
    this.raw = null;
    this.previews = {}; // layout name -> its "preview" picture
    this.previewsOf = "";
    this.handle = cx.focus_handle();
    this.handle.focus();
    this.cancelShortcut();
    cx.spawn(async (cx) => {
      await this.load();
      if (this.section === "shortcuts") await this.loadShortcuts();
      if (this.section === "voice") this.openVoice();
      cx.notify();
    });
    cx.spawn(async (cx) => {
      for (;;) {
        const command = await nextCommand();
        if (command === "reset_shortcuts") this.saveShortcuts(current => resetShortcuts(current, this.shortcutDefaults, commands(), this.secondary), cx);
        else if (command === "focus" && this.section === "shortcuts") { await this.loadShortcuts(); cx.notify(); }
        else if (command.startsWith('{"shortcut":')) this.captureShortcut(JSON.parse(command).shortcut, cx);
        else if (command.startsWith('{"voice":')) {
          this.voice = JSON.parse(command).voice;
          if (this.voice.apple !== "needs_download") this.downloading = false;
          cx.notify();
        }
      }
    });
  }

  // Settings and shortcuts both live in config.toml.
  file() {
    return `${appHome()}/config.toml`;
  }

  // Each layout file may name a picture of itself (`"preview"` on its root).
  loadPreviews(names, cx) {
    this.previewsOf = names.join("\n");
    cx.spawn(async (cx) => {
      const found = {};
      for (const name of names) {
        try {
          const preview = JSON.parse((await readTextFile(`${appHome()}/layouts/${name}.json`)) ?? "{}").preview;
          if (typeof preview === "string" && preview) found[name] = preview;
        } catch {}
      }
      this.previews = found;
      cx.notify();
    });
  }

  async load() {
    this.raw = await readTextFile(this.file());
    try {
      this.person = configSettings(this.raw ?? "");
    } catch {
      this.person = {};
    }
  }

  // Changes config.toml the way an agent would: read, change, write back
  // only if nobody changed it meanwhile (else read again and redo).
  change(edit, cx) {
    cx.spawn(async (cx) => {
      try {
        for (let attempt = 0; attempt < 3; attempt++) {
          await this.load();
          const next = JSON.parse(JSON.stringify(this.person));
          edit(next);
          try {
            await writeTextFile(this.file(), withSettings(this.raw ?? "", next), this.raw);
            this.person = next;
            break;
          } catch (e) {
            if (attempt === 2) throw e;
          }
        }
      } catch (e) {
        notify({ title: "Couldn't save settings", body: String(e), level: "error" });
      }
      cx.notify();
    });
  }

  close() {
    this.cancelShortcut();
    closeOverlay(props().overlay);
  }

  // Pieces ---------------------------------------------------------------

  heading(t, text) {
    return div().pt(6).pb(8).text_size(12).font_semibold().text_color(t.dim).child(text.toUpperCase());
  }

  // One setting: what it is on the left, the control on the right.
  row(t, title, about, control) {
    return h_flex()
      .w_full()
      .gap(16)
      .py(12)
      .items_center()
      .border_b(1)
      .border_color(t.border)
      .child(
        v_flex()
          .flex_1()
          .min_w(0)
          .gap(3)
          .child(div().text_size(14).text_color(t.foreground).child(title))
          .when(Boolean(about), (el) => el.child(div().text_size(12.5).line_height("18px").text_color(t.dim).child(about))),
      )
      .child(div().flex_none().child(control));
  }

  button(t, id, label, onClick) {
    return div()
      .id(id)
      .px(12)
      .py(5)
      .rounded(ui.size.radiusSm)
      .border_1()
      .border_color(t.border)
      .bg(t.raised)
      .cursor_pointer()
      .text_size(13)
      .text_color(t.foreground)
      .hover((s) => s.bg(t.hover))
      .on_click(onClick)
      .child(label);
  }

  // − value +
  stepper(t, id, value, onMinus, onPlus) {
    const b = (k, label, f) =>
      div()
        .id(`${id}-${k}`)
        .w(28)
        .h(28)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_size(15)
        .text_color(t.muted)
        .hover((s) => s.bg(t.hover).text_color(t.foreground))
        .on_click(f)
        .child(label);
    return h_flex()
      .items_center()
      .rounded(ui.size.radiusSm)
      .border_1()
      .border_color(t.border)
      .bg(t.raised)
      .overflow_hidden()
      .child(b("minus", "\u2212", onMinus))
      .child(div().w(54).text_size(13).text_color(t.foreground).flex().justify_center().child(value))
      .child(b("plus", "+", onPlus));
  }

  toggle(t, id, on, onClick) {
    return div()
      .id(id)
      .w(36)
      .h(20)
      .rounded(10)
      .p(2)
      .cursor_pointer()
      .bg(on ? t.accent : t.hover)
      .flex()
      .when(on, (el) => el.justify_end())
      .on_click(onClick)
      .child(div().w(16).h(16).rounded(ui.size.radius).bg(on ? t.accent_foreground : t.muted));
  }

  // Look -----------------------------------------------------------------

  // A small drawing of each layout, in the theme's colors (as the welcome draws them).
  preview(t, name) {
    const row = () => div().flex().flex_row();
    const col = () => div().flex().flex_col();
    const term = (bg = t.background, edge = t.border) => div().flex_1().rounded(2).bg(bg).border_1().border_color(edge);
    const line = (w, c = t.dim) => div().h(3).w(w).flex_none().rounded(2).bg(c);
    const lines = (n, c) => col().gap(4).p(5).children([...Array(n)].map((_, i) => line(i % 2 ? 22 : 32, c)));
    const frame = (el) => el.size_full().rounded(6).overflow_hidden().border_1().border_color(t.border).bg(t.surface);
    if (name === "main")
      return frame(row())
        .child(col().w(42).border_r(1).border_color(t.border).child(lines(4)))
        .child(
          col()
            .flex_1()
            .child(row().h(11).gap(2).p(2).border_b(1).border_color(t.border).child(div().w(20).rounded(2).bg(t.accent)).child(div().w(16).rounded(2).bg(t.raised)).child(div().w(16).rounded(2).bg(t.raised)))
            .child(row().flex_1().p(4).gap(3).child(term()).child(term())),
        );
    if (name === "terminals") {
      const card = () => col().flex_1().rounded(4).border_1().border_color("#2c2f34").bg("#17191c").child(row().h(7).px(3).items_center().border_b(1).border_color("#25282c").child(line(14, "#5d6168")));
      return frame(col())
        .bg("#131619")
        .p(4)
        .gap(4)
        .child(row().h(10).gap(3).p(1).rounded(4).bg("#1d1f22").child(div().w(30).rounded(3).bg("#34373c").border_1().border_color("#4a4d53")).child(div().w(30)))
        .child(row().flex_1().gap(4).child(card()).child(card()));
    }
    // A layout of the person's own: a plain frame.
    return frame(col()).child(row().h(11).border_b(1).border_color(t.border)).child(row().flex_1().p(4).child(term()));
  }

  layoutPicker(t, cx) {
    const current = shared("layout") ?? "main";
    // Shipped looks in the welcome's order, then the person's own; new files show up by themselves.
    const shipped = Object.keys(LOOKS);
    const rank = (n) => (shipped.includes(n) ? shipped.indexOf(n) : shipped.length);
    const names = [...layouts()].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
    if (names.join("\n") !== this.previewsOf) this.loadPreviews(names, cx);
    return h_flex()
      .w_full()
      .flex_wrap()
      .gap(8)
      .children(
        names.map((name) => {
          const on = name === current;
          const preview = this.previews[name];
          const picture = name === "main" && preview === "layouts/main.svg" && !settings().dark
            ? "layouts/main-light.svg"
            : preview;
          return v_flex()
            .id(`st-l-${name}`)
            .w(124)
            .gap(6)
            .p(6)
            .rounded(10)
            .border_2()
            .border_color(on ? t.accent : "#00000000")
            .bg(on ? t.raised : "#00000000")
            .cursor_pointer()
            .hover((s) => s.bg(t.raised))
            .on_click((_e, cx) => {
              run("layout.switch", { name });
              cx.notify();
            })
            .child(
              div()
                .h(62)
                .w_full()
                .overflow_hidden()
                .child(
                  picture
                    ? image(picture).w_full().h(62).rounded(6).border_1().border_color(t.border)
                    : this.preview(t, name),
                ),
            )
            .child(
              h_flex()
                .gap(5)
                .items_center()
                .child(div().text_size(12.5).text_color(on ? t.foreground : t.muted).child(LOOKS[name] ?? name))
                .when(on, (el) => el.child(svg(I("check")).size(12).text_color(t.accent))),
            );
        }),
      );
  }

  // The first choice is the default unless `defaultValue` names another.
  settingPicker(t, key, choices, defaultValue = choices[0][0]) {
    const now = this.person[key] ?? defaultValue;
    return h_flex()
      .p(2)
      .gap(2)
      .rounded(ui.size.radius)
      .border_1()
      .border_color(t.border)
      .bg(t.background)
      .children(
        choices.map(([value, label]) =>
          div()
            .id(`st-${key}-${value}`)
            .px(12)
            .py(4)
            .rounded(6)
            .text_size(13)
            .cursor_pointer()
            .when(now === value, (el) => el.bg(t.raised).text_color(t.foreground).border_1().border_color(t.border))
            .when(now !== value, (el) => el.text_color(t.muted).hover((s) => s.text_color(t.foreground)))
            .on_click((_e, cx) =>
              this.change((p) => {
                if (value === defaultValue) delete p[key];
                else p[key] = value;
              }, cx),
            )
            .child(label),
        ),
      );
  }

  themePicker(t, light) {
    const s = settings();
    const current = light ? s.theme_light : s.theme_dark;
    return h_flex()
      .w_full()
      .flex_wrap()
      .gap(8)
      .children(
        // A theme named like a layout is that layout's own.
        themes()
          .filter((x) => Boolean(x.light) === light && (x.name === shared("layout") || !layouts().includes(x.name)))
          .map(({ name, colors: c }) => {
          const on = name === current || (current === "herdr-dark" && name === "graphite") || (current === "herdr-light" && name === "paper");
          const label = ["canopy-vivid-dark", "canopy-vivid-light", "canopy-dark", "canopy-light"].includes(name)
            ? name.split("-").map(word => word[0].toUpperCase() + word.slice(1)).join(" ")
            : name.replace(/-/g, " ");
          const dot = (color) => div().w(8).h(8).rounded(4).bg(color);
          return v_flex()
            .id(`st-t-${name}`)
            .w(124)
            .gap(6)
            .p(6)
            .rounded(10)
            .border_2()
            .border_color(on ? t.accent : "#00000000")
            .cursor_pointer()
            .hover((s) => s.bg(t.raised))
            .on_click((_e, cx) => {
              run("app.theme", { name });
              cx.notify();
            })
            .child(
              v_flex()
                .h(46)
                .w_full()
                .p(7)
                .gap(6)
                .rounded(6)
                .border_1()
                .border_color(t.border)
                .bg(c.background)
                .child(div().h(4).w(44).rounded(2).bg(c.terminal_foreground))
                .child(h_flex().gap(4).child(dot(c.accent)).child(dot(c.ansi1)).child(dot(c.ansi2)).child(dot(c.ansi3)).child(dot(c.ansi5))),
            )
            .child(
              h_flex()
                .w_full()
                .min_w(0)
                .gap(5)
                .items_center()
                .child(div().min_w(0).truncate().tooltip(label).text_size(12.5).text_color(on ? t.foreground : t.muted).child(label))
                .when(on, (el) => el.child(svg(I("check")).size(12).flex_none().text_color(t.accent))),
            );
        }),
      );
  }

  // The font in use, written in itself; a click opens the list.
  fontButton(t, which, family, def) {
    const open = this.picking === which;
    const trigger = div()
      .id(`st-f-${which}`)
      .w(220)
      .px(12)
      .py(6)
      .rounded(ui.size.radiusSm)
      .border_1()
      .border_color(open ? t.accent : t.border)
      .bg(t.raised)
      .cursor_pointer()
      .hover((s) => s.bg(t.hover))
      .on_click((_e, cx) => {
        this.picking = open ? null : which;
        this.filter = "";
        this.fontInput.set_value("");
        if (this.picking) this.fontInput.focus();
        else this.handle.focus();
        cx.notify();
      })
      .child(div().font_family(family).text_size(13.5).text_color(t.foreground).child(family));
    return Popup.new(`st-fp-${which}`, trigger)
      .when(open, (el) => el.content(this.fontList(t, which, def)));
  }

  fontList(t, which, def) {
    const q = this.filter.toLowerCase();
    const matches = fonts().filter((f) => f.toLowerCase().includes(q)).slice(0, 200);
    const choose = (name, cx) => {
      this.change((p) => {
        if (name === null) delete p[which];
        else p[which] = name;
      }, cx);
      this.picking = null;
      this.handle.focus();
      cx.notify();
    };
    const item = (id, label, family, onClick) =>
      div()
        .id(id)
        .px(10)
        .py(5)
        .rounded(6)
        .cursor_pointer()
        .hover((s) => s.bg(t.hover))
        .on_click(onClick)
        .child(div().font_family(family).text_size(13.5).text_color(t.foreground).child(label));
    return v_flex()
      .id(`st-font-list-${which}`)
      .w(360)
      .on_mouse_down_out((_e, cx) => {
        this.picking = null;
        this.handle.focus();
        cx.notify();
      })
      .rounded(ui.size.radius)
      .border_1()
      .border_color(t.border)
      .bg(t.background)
      // Let the child's native scroll run before stopping the page's wheel event.
      .on_scroll_wheel((_e, cx) => cx.stop_propagation())
      .child(
        div()
          .px(12)
          .py(8)
          .border_b(1)
          .border_color(t.border)
          .text_size(13)
          .child(Input.new(this.fontInput).h(28).text_color(t.foreground)),
      )
      .child(
        div()
          .id(`st-fl-${which}`)
          .h(200)
          .p(4)
          .overflow_y_scrollbar()
          .when(!q, (el) => el.child(item(`st-fd-${which}`, `Default (${def})`, def, (_e, cx) => choose(null, cx))))
          .children(matches.map((f, i) => item(`st-fi-${which}-${i}`, f, f, (_e, cx) => choose(f, cx)))),
      );
  }

  look(t, cx) {
    const s = settings();
    const p = this.person;
    // Numbers come back from the host as 32-bit floats: 1.1 reads as 1.100000023841858.
    const same = (a, b) => (typeof a === "number" && typeof b === "number" ? Math.abs(a - b) < 1e-4 : a === b);
    const own = (key, composed, def) => !same(p[key] ?? def, composed);
    const size = (key, value, d, cx) => this.change((q) => (q[key] = Math.max(8, Math.min(32, (q[key] ?? value) + d))), cx);
    const fontRow = (which, sizeKey, title, family, def, sizeNow) =>
      v_flex()
        .w_full()
        .child(
          this.row(
            t,
            title,
            own(which, family, def) ? "This layout sets its own; yours shows in the others." : null,
            h_flex()
              .gap(8)
              .items_center()
              .child(this.fontButton(t, which, family, def))
              // The panels' text follows zoom: they size their rows to it.
              .when(Boolean(sizeKey), (el) => el.child(this.stepper(t, `st-${sizeKey}`, `${Math.round(sizeNow)}`, (_e, cx) => size(sizeKey, sizeNow, -1, cx), (_e, cx) => size(sizeKey, sizeNow, 1, cx)))),
          ),
        );
    return v_flex()
      .w_full()
      .child(this.heading(t, "Layout"))
      .child(this.layoutPicker(t, cx))
      .child(div().h(18))
      .child(this.heading(t, "Theme"))
      .child(this.row(t, "Appearance", "Light or dark, or as your system is now.", this.settingPicker(t, "appearance", APPEARANCES)))
      .child(div().pt(12).pb(8).text_size(12.5).text_color(t.dim).child("For the layout you're in: each layout keeps its own light and dark theme."))
      .child(div().pb(6).text_size(12.5).font_medium().text_color(t.muted).child("Dark"))
      .child(this.themePicker(t, false))
      .child(div().pt(10).pb(6).text_size(12.5).font_medium().text_color(t.muted).child("Light"))
      .child(this.themePicker(t, true))
      .child(div().h(18))
      .child(this.row(t, "Canvas color", "Hex color or theme default.", h_flex().gap(8).child(Input.new(this.canvasColorInput).w(120).h(28)).child(this.button(t, "canvas-color-default", "Default", (_e, cx) => this.change((q) => { q.canvas_color = null; }, cx)))))
      .child(this.heading(t, "Canvas"))
      .child(this.row(t, "Push neighbours", "Cells nudge each other apart. Off lets them overlap. For drop-on-release, set push = \"drop\" under [canvas] in config.toml.", this.toggle(t, "st-canvas-push", this.person.canvas_push !== "off", (_e, cx) => this.change((q) => { if (q.canvas_push === "off") delete q.canvas_push; else q.canvas_push = "off"; }, cx))))
      .child(this.row(t, "Focused tile grows", "In tile view the selected tile takes more room. Off keeps every tile the same size.", this.toggle(t, "st-tile-grows", this.person.tile_focus_grows === true, (_e, cx) => this.change((q) => { if (q.tile_focus_grows) delete q.tile_focus_grows; else q.tile_focus_grows = true; }, cx))))
      .child(this.row(t, "Zoom on pane entry", "Zoom to 100% when you enter a pane, then restore your previous view when you leave.", this.toggle(t, "st-zoom-on-enter", this.person.zoom_on_enter !== false, (_e, cx) => this.change((q) => { if (q.zoom_on_enter === false) delete q.zoom_on_enter; else q.zoom_on_enter = false; }, cx))))
      .child(this.row(t, "Open plans in Canopy", "Show plans from supported agents in the right panel.", this.toggle(t, "st-open-plans", this.person.open_plans_in_canopy !== false, (_e, cx) => this.change((q) => { if (q.open_plans_in_canopy === false) delete q.open_plans_in_canopy; else q.open_plans_in_canopy = false; }, cx))))
      .child(this.heading(t, "Browser"))
      .child(this.row(t, "Keep cookies", "Until quit deletes cookies and site data when Canopy quits. Kept between runs on macOS 14 or later.", this.settingPicker(t, "browser_keep_cookies", [["until_quit", "Until quit"], ["forever", "Forever"]])))
      .child(this.row(t, "Open links", "Open web links clicked in terminals in a new browser tab or in the system browser.", this.settingPicker(t, "browser_open_links", [["built_in", "Built-in browser"], ["default", "Default browser"]])))
      .when(window()?.platform === "macos", (el) => el
        .child(this.heading(t, "App"))
        .child(this.row(t, "Run in Background", "Keep the Canopy Dock tile after Quit while terminals run.",
          this.toggle(t, "st-run-in-background", this.person.run_in_background === true, (_e, cx) => this.change((p) => {
            if (p.run_in_background === true) delete p.run_in_background;
            else p.run_in_background = true;
          }, cx)))))
      .child(this.heading(t, "Size and fonts"))
      .child(
        this.row(
          t,
          "Zoom",
          "Everything: terminals, panels, text.",
          h_flex()
            .gap(8)
            .items_center()
            .child(this.stepper(t, "st-zoom", `${Math.round(s.zoom * 100)}%`, () => run("app.zoom_out"), () => run("app.zoom_in")))
            .child(this.button(t, "st-zoom-reset", "Reset", () => run("app.zoom_reset"))),
        ),
      )
      .child(fontRow("font", "font_size", "Terminal font", s.font_family, DEFAULT_FONT, s.font_size))
      .children([
        ["terminal_line_height", "Terminal line height", 0.8, 2],
        ["terminal_scroll_speed", "Terminal scroll speed", 0.1, 5],
      ].map(([key, title, min, max]) => this.row(
        t, title,
        own(key, s[key], 1) ? "This layout sets its own; yours shows in the others." : null,
        this.stepper(t, `st-${key}`, `${Math.round(s[key] * 100)}%`,
          (_e, cx) => this.change((q) => (q[key] = Math.max(min, Math.min(max, Math.round(((q[key] ?? s[key]) - 0.1) * 10) / 10))), cx),
          (_e, cx) => this.change((q) => (q[key] = Math.max(min, Math.min(max, Math.round(((q[key] ?? s[key]) + 0.1) * 10) / 10))), cx)),
      )))
      .child(fontRow("ui_font", null, "Interface font", s.ui_font_family, DEFAULT_UI_FONT))
      .child(this.configFile(t));
  }

  // Edit config.toml by hand: in the Files panel, the system's default app or its folder.
  configFile(t) {
    const path = this.file();
    return this.row(
      t,
      "Config file",
      path,
      h_flex()
        .gap(8)
        .child(this.button(t, "st-config-canopy", "Open in Canopy", () => run("app.open_config")))
        .child(this.button(t, "st-config-default", "Open in default app", () => run("file.open", { path })))
        .child(this.button(t, "st-config-reveal", window()?.platform === "macos" ? "Reveal in Finder" : "Show in folder", () => run("file.reveal", { path }))),
    );
  }

  async loadShortcuts() {
    try {
      const name = this.secondary === "cmd" ? "keys.macos.json" : "keys.json";
      const shipped = await readTextFile(`${appHome()}/frame/settings/${name}`);
      if (shipped === null) throw new Error("Shipped shortcuts are missing. Restart Canopy to install them.");
      this.shortcutDefaults = parseShortcuts(shipped);
      this.prepareShortcuts(parseShortcuts(JSON.stringify(configKeys((await readTextFile(this.file())) ?? ""))));
      this.shortcutRevision = JSON.stringify(keys());
      this.shortcutError = null;
    } catch (e) {
      this.preparedShortcuts = null;
      this.shortcutError = String(e);
      notify({ title: "Couldn't read shortcuts", body: String(e), level: "error" });
    }
  }

  prepareShortcuts(current) {
    this.preparedShortcuts = shortcutRows(current, this.shortcutDefaults, commands(), this.secondary);
  }

  cancelShortcut() {
    this.recording = null;
    if (shared("settings.record-shortcut") === props().overlay) setShared("settings.record-shortcut", null);
  }

  captureShortcut(key, cx) {
    const row = this.recording;
    this.cancelShortcut();
    if (row && key !== "escape") this.saveShortcuts(current => bindShortcut(current, row, key === "backspace" ? [] : [key], this.secondary), cx);
    cx.notify();
  }

  // Re-read before every edit, then use the existing atomic, expected-text write.
  saveShortcuts(edit, cx) {
    if (this.shortcutBusy) return;
    this.shortcutBusy = true;
    this.cancelShortcut();
    cx.notify();
    cx.spawn(async (cx) => {
      try {
        const file = this.file();
        for (let attempt = 0; ; attempt++) {
          const raw = await readTextFile(file);
          const current = parseShortcuts(JSON.stringify(configKeys(raw ?? "")));
          edit(current);
          try {
            await writeTextFile(file, withKeys(raw ?? "", current), raw);
            this.prepareShortcuts(current);
            this.shortcutRevision = JSON.stringify(keys());
            break;
          } catch (e) {
            if (attempt === 2 || await readTextFile(file) === raw) throw e;
          }
        }
        this.shortcutError = null;
      } catch (e) {
        this.shortcutError = String(e);
        notify({ title: "Couldn't save shortcuts", body: String(e), level: "error" });
      } finally {
        this.shortcutBusy = false;
        cx.notify();
      }
    });
  }

  shortcuts(t, cx) {
    // Config reloads already redraw mods. Compare the listing instead of adding a watcher.
    if (this.shortcutRevision !== null && !this.shortcutBusy && this.shortcutRevision !== JSON.stringify(keys())) {
      this.shortcutRevision = JSON.stringify(keys());
      cx.spawn(async (cx) => { await this.loadShortcuts(); cx.notify(); });
    }
    const page = v_flex().w_full().gap(8)
      .child(Input.new(this.shortcutInput).h(32).text_color(t.foreground))
      .child(this.heading(t, "Shortcuts"));
    if (!this.preparedShortcuts) return page.child(div().text_color(t.dim).child(this.shortcutError ?? "Reading shortcuts"));
    const rows = this.preparedShortcuts.filter(row => matchesShortcut(row, this.shortcutQuery));
    return page
      .child(this.button(t, "st-shortcuts-reset-all", this.shortcutBusy ? "Saving shortcuts" : "Reset all shortcuts", () => {
        if (this.shortcutBusy) return;
        this.cancelShortcut();
        openOverlay({ mod: "confirm", kind: "dialog", width: 400, props: {
          title: "Reset all shortcuts?", detail: "Restore shipped keys for this OS. Custom mod actions and unrelated sections are kept. Conflicting custom keys must be cleared first.",
          accept: "Reset all shortcuts", destructive: true, command: { name: "frame-settings.reset_shortcuts" },
        } });
      }))
      .child(div().text_size(12).text_color(t.dim).child("Click a key, then press a combination. Esc cancels; Backspace clears."))
      .when(Boolean(this.shortcutError), el => el.child(div().text_size(12).text_color(t.blocked).child(this.shortcutError)))
      .when(rows.length === 0, el => el.child(div().text_color(t.dim).child("No matching shortcuts")))
      .children(rows.map((row, i) => {
        return this.row(t, row.name, `${row.section}: ${row.about}`,
          v_flex().w(210).gap(4)
            .child(this.button(t, `st-shortcut-key-${i}`, this.recording?.id === row.id ? "Press a key (Esc cancels)" : row.current.join(", ") || "Unbound", (_e, cx) => {
              if (this.shortcutBusy) return;
              this.recording = row;
              this.handle.focus();
              setShared("settings.record-shortcut", props().overlay);
              cx.notify();
            }))
            .child(div().text_size(12).text_color(t.dim).child(`Default: ${row.defaults.join(", ") || "Unbound"}`))
            .child(this.button(t, `st-shortcut-reset-${i}`, "Reset to default", (_e, cx) => this.saveShortcuts(current => resetShortcuts(current, this.shortcutDefaults, commands(), this.secondary, row), cx)))
            .when(row.warnings.length > 0, el => el.child(div().text_size(12).text_color(t.blocked).child(row.warnings.join("; ")))));
      }));
  }

  keyboard(t) {
    const choices = [
      ["auto", "Automatic (Alt on US keyboards)"],
      ["on", "Alt"],
      ["off", "Types characters"],
      ["left", "Left Option is Alt"],
      ["right", "Right Option is Alt"],
    ];
    return v_flex()
      .w_full()
      .child(this.heading(t, "Option key"))
      .child(div().pb(12).text_size(13).text_color(t.dim).child("Use Option for terminal shortcuts or to type accents and special characters."))
      .children(choices.map(([value, label]) => {
        const on = (this.person.option_as_alt ?? "auto") === value;
        return h_flex()
          .id(`st-option-${value}`)
          .gap(10)
          .px(12)
          .py(10)
          .rounded(ui.size.radiusSm)
          .items_center()
          .cursor_pointer()
          .hover((s) => s.bg(t.hover))
          .on_click((_e, cx) => this.change((p) => { p.option_as_alt = value; }, cx))
          .child(div().text_color(on ? t.accent : t.muted).child(on ? "◉" : "○"))
          .child(div().text_size(14).text_color(t.foreground).child(label));
      }));
  }

  // Voice ----------------------------------------------------------------

  // Keys, models and microphones are looked up only when this page opens or changes something.
  openVoice() {
    for (const [key, input] of Object.entries(this.voiceInputs)) input.set_value(this.person[key] ?? "");
    this.stopInput.set_value(String(this.person.voice_stop_after ?? 60));
    run("voice.status");
  }

  setVoice(key, value, def, cx) {
    this.change((p) => {
      if (value === def) delete p[key];
      else p[key] = value;
      // A model name means nothing to another provider.
      if (key === "voice_provider") delete p.voice_model;
    }, cx);
    if (key === "voice_provider") { this.voiceInputs.voice_model.set_value(""); this.keyInput.set_value(""); this.replacingKey = false; }
  }

  saveKey(cx) {
    const key = this.keyInput.value().trim();
    if (!key) return;
    run("voice.key", { provider: this.person.voice_provider ?? this.voice?.provider, key });
    this.keyInput.set_value("");
    this.replacingKey = false;
    cx.notify();
  }

  // Provider pages open where the user is signed in: their own browser.
  link(t, id, label, url) {
    return div().id(id).text_size(12.5).text_color(t.muted).underline().cursor_pointer().hover((s) => s.text_color(t.foreground))
      .on_click((_e, cx) => cx.spawn(async () => {
        try {
          const result = await exec(window()?.platform === "macos" ? "/usr/bin/open" : "xdg-open", [url]);
          if (result.code !== 0) throw new Error(result.stderr.trim() || url);
        } catch (e) {
          notify({ title: "Couldn't open the page", body: String(e), level: "error" });
        }
      }))
      .child(label);
  }

  // One question of the page: its title, what it means, then its controls.
  group(t, title, about, body) {
    return v_flex().w_full().pb(32)
      .child(div().text_size(15).font_semibold().text_color(t.foreground).child(title))
      .when(Boolean(about), (el) => el.child(div().pt(4).text_size(12.5).line_height("18px").text_color(t.dim).child(about)))
      .child(div().h(12))
      .child(body);
  }

  // One of several, a line each: [value, label].
  oneOf(t, id, now, choices, pick) {
    return v_flex().w_full().gap(2).children(choices.map(([value, label]) =>
      h_flex().id(`${id}-${value}`).w_full().gap(10).px(12).py(9).rounded(ui.size.radiusSm).items_center().cursor_pointer()
        .hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => pick(value, cx))
        .child(div().text_color(now === value ? t.accent : t.muted).child(now === value ? "◉" : "○"))
        .child(div().flex_1().min_w(0).truncate().text_size(13.5).text_color(t.foreground).child(label))));
  }

  voicePage(t) {
    const v = this.voice;
    if (!v) return div().text_size(13).text_color(t.dim).child("Looking for microphones and keys...");
    const p = this.person;
    const chosen = p.voice_provider ?? v.provider;
    const engine = ENGINES.find((e) => e.id === chosen);
    const engines = ENGINES.filter((e) => e.id !== "apple" || v.apple_supported);
    const card = (e) => v_flex().id(`st-voice-${e.id}`).flex_1().min_w(0).gap(6).p(16).rounded(ui.size.radius).border_1().cursor_pointer()
      .border_color(e.id === chosen ? t.accent : t.border)
      .bg(e.id === chosen ? t.raised : t.background)
      .hover((s) => s.bg(t.raised))
      .on_click((_e, cx) => this.setVoice("voice_provider", e.id, null, cx))
      .child(div().text_size(14).font_medium().text_color(t.foreground).child(e.name))
      .child(div().text_size(12.5).line_height("18px").text_color(t.dim).child(e.about));
    const rows = [];
    for (let i = 0; i < engines.length; i += 2) rows.push(h_flex().w_full().gap(12).items_stretch().children(engines.slice(i, i + 2).map(card)));
    const flip = (key, def) => this.toggle(t, `st-${key}`, p[key] ?? def, (_e, cx) => this.setVoice(key, !(p[key] ?? def), def, cx));
    const field = (key, w) => Input.new(this.voiceInputs[key]).w(w).h(30);
    const microphones = [["", "System default"], ...v.microphones.map((m) => [m.id, m.name])];
    const microphone = p.voice_microphone ?? "";
    if (!microphones.some(([id]) => id === microphone)) microphones.push([microphone, "Your microphone (not connected, the default is used)"]);
    return v_flex().w_full()
      .child(this.group(t, "Dictation", "Press the microphone in a message box and speak. Pick who turns your speech into text.",
        v_flex().w_full().gap(12).children(rows)))
      .when(Boolean(engine), (el) => el.child(this.group(t, `Set up ${engine.name}`, null, this.voiceSetup(t, engine, v, field))))
      .child(this.group(t, "Microphone", null,
        this.oneOf(t, "st-voice-mic", microphone, microphones, (id, cx) => this.setVoice("voice_microphone", id, "", cx))))
      .child(this.group(t, "While you speak", null, v_flex().w_full()
        .child(this.row(t, "Language", `A code such as en, en-GB or ta. Empty ${chosen === "apple" ? "uses your Mac's language" : "detects it"}.`, field("voice_language", 130)))
        .when(chosen === "openai", (el) => el.child(this.row(t, "Speed or accuracy", "How long OpenAI waits before it writes a word. Longer is more accurate.",
          this.settingPicker(t, "voice_delay", [["minimal", "Fastest"], ["low", "Fast"], ["medium", "Medium"], ["high", "High"], ["xhigh", "Highest"]], "low"))))
        .child(this.row(t, "Name hints", `Send the names of your open panes, spaces and agents along, so they are spelled right.${chosen === "elevenlabs" ? " Adds $0.05 an hour." : ""}`, flip("voice_hints", true)))
        .child(this.row(t, "Stop after silence", "Seconds without a new word before the microphone turns itself off, from 5 to 3600. 0 never stops.",
          h_flex().gap(8).items_center().child(Input.new(this.stopInput).w(70).h(30)).child(div().text_size(13).text_color(t.dim).child("seconds"))))))
      .child(this.group(t, "Controls", null, v_flex().w_full()
        .child(this.row(t, "Shortcut", "Press once to start and again to stop, or hold it while you speak.",
          this.settingPicker(t, "voice_key_mode", [["toggle", "Press"], ["hold", "Hold"]])))
        .child(this.row(t, "When I stop", "Leave the text for you to check, or send it. The same when silence stops it.",
          this.settingPicker(t, "voice_send", [["review", "Let me check"], ["auto", "Send"]])))
        .child(this.row(t, "Sounds", "A short sound when it starts listening and when it stops.", flip("voice_sounds", true)))
        .child(this.row(t, "Show the microphone button", "The shortcut works either way.", flip("voice_button", true)))));
  }

  // Only what the chosen provider needs.
  voiceSetup(t, engine, v, field) {
    if (engine.id === "apple") {
      const [title, about] = {
        ready: ["Ready", "The speech model is on this Mac."],
        needs_download: ["Download the speech model", "macOS downloads and keeps it. You need it once per language."],
        downloading: ["Downloading", "macOS is downloading the speech model."],
        unsupported: ["Not available in this language", "Pick another language below, or another provider."],
      }[this.downloading ? "downloading" : v.apple];
      return this.row(t, title, about, v.apple === "needs_download" && !this.downloading
        ? this.button(t, "st-voice-download", "Download", (_e, cx) => { this.downloading = true; run("voice.download"); cx.notify(); })
        : div());
    }
    const saved = v.keys[engine.id];
    const editing = !saved || this.replacingKey;
    const key = editing
      ? h_flex().gap(8).items_center().child(Input.new(this.keyInput).w(230).h(30)).child(this.button(t, "st-voice-key", "Save", (_e, cx) => this.saveKey(cx)))
      : h_flex().gap(8)
        .child(this.button(t, "st-voice-replace", "Replace", (_e, cx) => { this.replacingKey = true; this.keyInput.focus(); cx.notify(); }))
        .child(this.button(t, "st-voice-remove", "Remove", () => run("voice.key_remove", { provider: engine.id })));
    const about = saved ? "Saved in your system keychain." : engine.id === "local" ? "Only if your server asks for one." : "Kept in your system keychain, never in a file.";
    const page = v_flex().w_full();
    if (engine.id === "local")
      return page
        .child(this.row(t, "Server address", "Without live transcription on the server, words appear at each pause.", field("voice_base_url", 260)))
        .child(this.row(t, "Model", "As your server names it.", field("voice_model", 260)))
        .child(this.row(t, "API key", about, key));
    const models = v.models[engine.id];
    const best = v.recommended[engine.id];
    const model = this.person.voice_model ?? best;
    return page
      .child(this.row(t, "API key", engine.id === "openai" ? `${about} It also adds OpenAI's chat models to the model menu.` : about, key))
      .child(h_flex().pt(10).gap(16)
        .child(this.link(t, "st-voice-keys", `Get a key from ${engine.name}`, engine.keys))
        .child(this.link(t, "st-voice-models", "See its models", engine.models)))
      .child(div().pt(20).pb(6).text_size(14).text_color(t.foreground).child("Model"))
      .child(this.oneOf(t, "st-voice-model", model, [...new Set([best, ...models, model])].map((m) => [m, m === best ? `${m} (recommended)` : m]),
        (m, cx) => this.setVoice("voice_model", m, best, cx)))
      .when(Boolean(v.models_problem), (el) => el.child(div().pt(6).text_size(12.5).text_color(t.dim).child(`Could not list your models: ${v.models_problem}`)));
  }

  // Machines -------------------------------------------------------------

  alerts(t) {
    const sounds = this.person.sounds ?? {};
    const on = sounds.enabled !== false;
    const file = (f) => (f ? f.split(/[\\/]/).pop() : "Canopy's sound");
    const desktop = this.person.desktop_notifications !== false;
    const page = v_flex().w_full();
    if (window()?.platform === "macos") {
      page.child(this.heading(t, "Notifications"))
        .child(this.row(t, "Desktop notifications", "Show agent alerts while Canopy is in the background.",
          this.toggle(t, "st-desktop-notifications", desktop, (_e, cx) => this.change((p) => (p.desktop_notifications = !desktop), cx))))
        .child(this.row(t, "macOS notification style", "Banners disappear automatically. Alerts stay until you dismiss them.",
          this.button(t, "st-notification-style", "Notification style", (_e, cx) => cx.spawn(async () => {
            try {
              const result = await exec("/usr/bin/open", ["x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=dev.canopy.app"]);
              if (result.code !== 0) throw new Error(result.stderr.trim() || "System Settings could not be opened.");
            } catch (e) {
              notify({ title: "Couldn't open notification settings", body: String(e), level: "error" });
            }
          }))))
        .child(div().pt(12).text_size(12.5).line_height("18px").text_color(t.dim)
          .child("Agents include a message when their own terminal notifications are on."));
    }
    return page
      .child(this.heading(t, "Sounds"))
      .child(
        this.row(
          t,
          "Play sounds",
          "When an agent needs you, and when one finishes while you're not looking.",
          this.toggle(t, "st-sounds", on, (_e, cx) => this.change((p) => (p.sounds = { ...(p.sounds ?? {}), enabled: !on }), cx)),
        ),
      )
      .child(this.row(t, "An agent needs you", file(sounds.blocked), this.button(t, "st-play-blocked", "Play", () => playSound("blocked"))))
      .child(this.row(t, "An agent finished", file(sounds.done), this.button(t, "st-play-done", "Play", () => playSound("done"))))
      .child(div().pt(12).text_size(12.5).line_height("18px").text_color(t.dim).child("Want your own sounds? Ask your agent to set sounds.done and sounds.blocked under [app.sounds] in config.toml to an MP3."));
  }

  // ----------------------------------------------------------------------

  render(cx) {
    const t = theme();
    const nav = v_flex()
      .flex_none()
      .w(190)
      .p(10)
      .gap(2)
      .border_r(1)
      .border_color(t.border)
      .child(div().px(10).pt(6).pb(12).text_size(16).font_semibold().text_color(t.foreground).child("Settings"))
      .children(
        SECTIONS.map((s) => {
          const on = s.id === this.section;
          return h_flex()
            .id(`st-s-${s.id}`)
            .gap(10)
            .px(10)
            .py(7)
            .items_center()
            .rounded(ui.size.radiusSm)
            .cursor_pointer()
            .bg(on ? t.raised : "#00000000")
            .hover((st) => st.bg(t.raised))
            .on_click((_e, cx) => {
              this.cancelShortcut();
              this.section = s.id;
              this.picking = null;
              this.handle.focus();
              if (s.id === "voice") this.openVoice();
              if (s.id === "shortcuts") cx.spawn(async (cx) => { await this.loadShortcuts(); cx.notify(); });
              cx.notify();
            })
            .child(svg(I(s.icon)).size(15).text_color(on ? t.accent : t.dim))
            .child(div().flex_1().text_size(13.5).text_color(on ? t.foreground : t.muted).child(s.title))
        }),
      );
    return h_flex()
      .id("settings")
      .track_focus(this.handle)
      .when(Boolean(this.picking) && !this.recording, (el) => el.on_action("overlay.close", (_e, cx) => {
        this.picking = null;
        this.handle.focus();
        cx.stop_propagation();
        cx.notify();
      }))
      .w_full()
      .h(620)
      .min_h(0)
      .items_start()
      .on_key_down((e, cx) => {
        if (this.recording) { cx.stop_propagation(); return; }
        const k = e.key;
        if (k === "escape") {
          if (this.picking) this.picking = null;
          else return this.close();
          this.handle.focus();
        } else return;
        cx.stop_propagation();
        cx.notify();
      })
      .child(nav.h_full().child(div().flex_1()))
      .child(
        // A bar that always shows: the pages are taller than the dialog and
        // people should see that they scroll.
        div()
          .relative()
          .flex_1()
          .min_w(0)
          .h_full()
          .child(
            div()
              .id("st-body")
              .size_full()
              .overflow_y_scroll()
              // Padding inside, not on the scroll area: there it counts as
              // content and a page that fits still shows a bar.
              .child(
                div()
                  .px(28)
                  .py(22)
                  .child(
                    this.section === "look"
                      ? this.look(t, cx)
                      : this.section === "shortcuts"
                        ? this.shortcuts(t, cx)
                      : this.section === "keyboard"
                        ? this.keyboard(t)
                      : this.section === "voice"
                        ? this.voicePage(t)
                      : this.section === "alerts"
                        ? this.alerts(t)
                        : this.look(t, cx),
                  ),
              ),
          )
          .child(Scrollbar.vertical("st-body").mode("always").absolute().inset_0()),
      );
  }
}
