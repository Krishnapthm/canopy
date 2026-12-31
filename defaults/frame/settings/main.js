// Modified for Canopy.
// App-owned settings mod. Writes changes immediately; no Save step.

import { View, div, svg, image } from "gpui-kit";
import { v_flex, h_flex, InputState, Input, Popup } from "gpui-base";
import { Button, Card, ChoiceCard, Field, ListRow, ScrollFade, Segments, Drawing } from "canopy-ui";
import { commands, keys, nextCommand, openOverlay, setShared, notify, run, theme, themes, drawings, fonts, settings, exec, layouts, shared, appHome, readTextFile, writeTextFile, configSettings, withSettings, configKeys, withKeys, playSound, props, closeOverlay, window } from "canopy";

const I = (name) => `frame/settings/${name}.svg`;

const SECTIONS = [
  { id: "look", title: "Look", icon: I("palette") },
  { id: "canvas", title: "Canvas", icon: "canvas-tab" },
  { id: "simulator", title: "Simulator", icon: "smartphone" },
  { id: "general", title: "General", icon: I("sliders") },
  ...(window()?.platform === "macos" ? [{ id: "keyboard", title: "Keyboard", icon: I("keyboard") }] : []),
  { id: "shortcuts", title: "Shortcuts", icon: "frame/palette/command.svg" },
  { id: "voice", title: "Voice", icon: I("mic") },
  { id: "alerts", title: "Alerts", icon: I("bell") },
];

// Who turns speech into text. `keys` and `models` are where the provider gives them out.
const ENGINES = [
  { id: "apple", name: "Apple", about: "Free. Your voice stays on this Mac." },
  { id: "openai", name: "OpenAI", about: "About $0.02 a minute. Needs an API key.", keys: "https://platform.openai.com/api-keys", models: "https://platform.openai.com/docs/models" },
  { id: "elevenlabs", name: "ElevenLabs", about: "About $0.22 an hour. Needs an API key.", keys: "https://elevenlabs.io/app/settings/api-keys", models: "https://elevenlabs.io/docs/overview/models" },
  { id: "local", name: "Local server", about: "Your own OpenAI compatible API URL." },
];

const FITS = [["fill", "Fill"], ["contain", "Fit"], ["tile", "Tile"]];

// Tools agents may use on a device, in the order Settings shows them.
const DEVICE_TOOLS = [
  ["tap", "Tap"], ["swipe", "Swipe"], ["type", "Type text"], ["press", "Press buttons"],
  ["open", "Open addresses"], ["launch", "Launch apps"], ["stop", "Stop apps"], ["install", "Install apps"],
];
// Where each platform's switch starts when config.toml names nothing.
const DEVICE_START = { ios: "act", android: "look" };

// The shipped layouts in order, with what each does.
const LAYOUTS = { docked: ["Docked", "Panels beside the canvas"], islands: ["Islands", "Panels float over the canvas"] };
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
    this.device = "ios"; // the Simulator page's tab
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
    this.problem = null; // why the app did not apply config.toml
    this.previews = {}; // layout name -> its "preview" picture
    this.previewsOf = "";
    this.drawIn = null; // whether the gallery sets this space's drawing; null follows what it has
    this.fits = {}; // the shown picture's file and fit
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
        else if (command === "config") { await this.load(); cx.notify(); }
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
    // The app writes why it kept the old settings; the file may no longer match this page.
    this.problem = ((await readTextFile(`${appHome()}/settings.error`)) ?? "").trim() || null;
    await this.readFit();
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

  text(color, child) {
    return div().text_color(color).line_height("18px").child(child);
  }

  // A named block: its rows sit in one card with a line between them.
  group(t, title, rows, about) {
    return v_flex().w_full().flex_none().gap(8).pb(24)
      .when(Boolean(title), (el) => el.child(v_flex().gap(2)
        .child(this.text(t.foreground, title).font_medium())
        .when(Boolean(about), (e) => e.child(this.text(t.dim, about)))))
      .child(Card().w_full().children(rows.filter(Boolean).map((row, i) => div().w_full().when(i > 0, (el) => el.border_t_1().border_color(t.border)).child(row))));
  }

  // One setting: what it is on the left, the control on the right.
  row(t, title, about, control) {
    return h_flex()
      .w_full()
      .gap(16)
      .px(12)
      .py(10)
      .items_center()
      .child(
        v_flex()
          .flex_1()
          .min_w(0)
          .gap(2)
          .child(this.text(t.foreground, title))
          .when(Boolean(about), (el) => el.child(this.text(t.dim, about))),
      )
      .child(div().flex_none().child(control));
  }

  button(id, label, onClick, variant) {
    return Button(id, label, variant).on_click(onClick);
  }

  // − value +
  stepper(t, id, value, onMinus, onPlus) {
    return h_flex()
      .items_center()
      .gap(4)
      .child(this.button(`${id}-minus`, "\u2212", onMinus))
      .child(div().w(52).text_color(t.foreground).flex().justify_center().child(value))
      .child(this.button(`${id}-plus`, "+", onPlus));
  }

  // Writes one setting; its default is left out of config.toml.
  pick(key, value, def, cx) {
    this.change((p) => {
      if (value === def) delete p[key];
      else p[key] = value;
    }, cx);
  }

  // The first choice is the default unless `def` names another.
  choice(key, choices, def = choices[0][0]) {
    const at = choices.findIndex(([value]) => value === (this.person[key] ?? def));
    return Segments(`st-${key}`, at, choices.map(([, label]) => label), (i, cx) => this.pick(key, choices[i][0], def, cx));
  }

  onOff(key, def) {
    return this.choice(key, [[true, "On"], [false, "Off"]], def);
  }

  // A number moved in steps between two ends, `def` when config.toml names none.
  number(t, key, def, step, min, max, show) {
    const now = this.person[key] ?? def;
    const move = (d, cx) => this.change((p) => {
      // Rounded: the host's 32-bit floats and repeated steps would write 0.8999999.
      const next = Math.max(min, Math.min(max, Math.round(((p[key] ?? def) + d) * 100) / 100));
      if (next === def) delete p[key];
      else p[key] = next;
    }, cx);
    return this.stepper(t, `st-${key}`, show(now), (_e, cx) => move(-step, cx), (_e, cx) => move(step, cx));
  }

  // Look -----------------------------------------------------------------

  // A card for each layout: Canopy's two, then the user's own as their files appear.
  layoutPicker(t, cx) {
    const current = shared("layout");
    const names = layouts();
    if (names.join("\n") !== this.previewsOf) this.loadPreviews(names, cx);
    return h_flex()
      .w_full()
      .flex_none()
      .flex_wrap()
      .gap(12)
      .pb(24)
      .children(
        names.map((name) => {
          const [title, detail] = LAYOUTS[name] ?? [name, "Your layout"];
          const preview = this.previews[name];
          const picture = LAYOUTS[name] && preview && !settings().dark ? preview.replace(".svg", "-light.svg") : preview;
          return ChoiceCard(`st-l-${name}`, title, name === current)
            .w(214)
            .on_click((_e, cx) => {
              run("layout.switch", { name });
              cx.notify();
            })
            .child(
              // Tall enough for a 320 x 200 picture at this width, plus the border.
              div()
                .h(126)
                .w_full()
                .rounded(8)
                .overflow_hidden()
                .border_1()
                .border_color(t.border)
                .bg(t.canvas)
                .when(Boolean(picture), (el) => el.child(image(picture).w_full().h(124).rounded(7))),
            )
            .child(v_flex().px(4).pb(2).child(this.text(t.foreground, title)).child(this.text(t.dim, detail)));
        }),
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
          const label = ["canopy-dark", "canopy-light", "canopy-vivid-dark", "canopy-vivid-light"].includes(name)
            ? name.split("-").map(word => word[0].toUpperCase() + word.slice(1)).join(" ")
            : name.replace(/-/g, " ");
          const dot = (color) => div().w(8).h(8).rounded(4).bg(color);
          return ChoiceCard(`st-t-${name}`, label, on)
            .w(140)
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
                .rounded(8)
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
                .px(2)
                .items_center()
                .child(div().min_w(0).truncate().tooltip(label).text_color(on ? t.foreground : t.muted).child(label))
                .when(on, (el) => el.child(svg(I("check")).size(12).flex_none().text_color(t.foreground))),
            );
        }),
      );
  }

  // The font in use, written in itself; a click opens the list.
  fontButton(t, which, family, def) {
    const open = this.picking === which;
    const trigger = this.button(`st-f-${which}`, family, (_e, cx) => {
      this.picking = open ? null : which;
      this.filter = "";
      this.fontInput.set_value("");
      if (this.picking) this.fontInput.focus();
      else this.handle.focus();
      cx.notify();
    }).font_family(family);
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
    const item = (id, label, family, value) => ListRow(id, label, false, null, family).on_click((_e, cx) => choose(value, cx));
    return v_flex()
      .id(`st-font-list-${which}`)
      .w(360)
      .p(6)
      .gap(6)
      .on_mouse_down_out((_e, cx) => {
        this.picking = null;
        this.handle.focus();
        cx.notify();
      })
      .rounded(13)
      .border_1()
      .border_color(t.border)
      .bg(t.raised)
      .shadow_lg()
      // Let the list's own scroll run before stopping the page's wheel event.
      .on_scroll_wheel((_e, cx) => cx.stop_propagation())
      .child(Field().w_full().child(Input.new(this.fontInput).w_full()))
      .child(
        ScrollFade(`st-fl-${which}`)
          .h(210)
          .when(!q, (el) => el.child(item(`st-fd-${which}`, `Default (${def})`, def, null)))
          .children(matches.map((f, i) => item(`st-fi-${which}-${i}`, f, f, f))),
      );
  }

  look(t, cx) {
    const s = settings();
    const p = this.person;
    // Numbers come back from the host as 32-bit floats: 1.1 reads as 1.100000023841858.
    const same = (a, b) => (typeof a === "number" && typeof b === "number" ? Math.abs(a - b) < 1e-4 : a === b);
    const own = (key, composed, def) => (same(p[key] ?? def, composed) ? null : "This layout sets its own; yours shows in the others.");
    const size = (key, value, d, cx) => this.change((q) => (q[key] = Math.max(8, Math.min(32, (q[key] ?? value) + d))), cx);
    const fontRow = (which, sizeKey, title, family, def, sizeNow) =>
      this.row(
        t,
        title,
        own(which, family, def),
        h_flex()
          .gap(8)
          .items_center()
          .child(this.fontButton(t, which, family, def))
          // The panels' text follows zoom: they size their rows to it.
          .when(Boolean(sizeKey), (el) => el.child(this.stepper(t, `st-${sizeKey}`, `${Math.round(sizeNow)}`, (_e, cx) => size(sizeKey, sizeNow, -1, cx), (_e, cx) => size(sizeKey, sizeNow, 1, cx)))),
      );
    // A terminal's measure that a layout may set itself, moved in tenths.
    const scale = (key, title, min, max) => this.row(
      t, title,
      own(key, s[key], 1),
      this.stepper(t, `st-${key}`, `${Math.round(s[key] * 100)}%`,
        (_e, cx) => this.change((q) => (q[key] = Math.max(min, Math.min(max, Math.round(((q[key] ?? s[key]) - 0.1) * 10) / 10))), cx),
        (_e, cx) => this.change((q) => (q[key] = Math.max(min, Math.min(max, Math.round(((q[key] ?? s[key]) + 0.1) * 10) / 10))), cx)),
    );
    const themeRow = (title, light) => v_flex().w_full().px(12).py(10).gap(8)
      .child(this.text(t.foreground, title))
      .child(this.themePicker(t, light));
    return v_flex()
      .w_full()
      .child(v_flex().flex_none().pb(8).child(this.text(t.foreground, "Layout").font_medium()))
      .child(this.layoutPicker(t, cx))
      .child(this.group(t, "Theme", [
        this.row(t, "Appearance", "Light or dark, or as your system is now.", this.choice("appearance", APPEARANCES)),
        themeRow("Dark", false),
        themeRow("Light", true),
        this.row(t, "Canvas color", "Hex color or theme default.", h_flex().gap(8).items_center()
          .child(Field().w(120).child(Input.new(this.canvasColorInput).w_full()))
          .child(this.button("canvas-color-default", "Default", (_e, cx) => this.change((q) => { q.canvas_color = null; }, cx)))),
        this.row(t, "Canvas dots", "A dot grid on the canvas. A drawing takes its place.", this.onOff("canvas_dots", true)),
      ], "Each layout keeps its own light and dark theme: these are for the one you're in."))
      .child(this.group(t, "Size and fonts", [
        this.row(t, "Zoom", "Everything: terminals, panels, text.", h_flex().gap(8).items_center()
          .child(this.stepper(t, "st-zoom", `${Math.round(s.zoom * 100)}%`, () => run("app.zoom_out"), () => run("app.zoom_in")))
          .child(this.button("st-zoom-reset", "Reset", () => run("app.zoom_reset")))),
        fontRow("font", "font_size", "Terminal font", s.font_family, DEFAULT_FONT, s.font_size),
        scale("terminal_line_height", "Terminal line height", 0.8, 2),
        scale("terminal_scroll_speed", "Terminal scroll speed", 0.1, 5),
        fontRow("ui_font", null, "Interface font", s.ui_font_family, DEFAULT_UI_FONT),
      ]));
  }

  // Canvas ---------------------------------------------------------------

  // The gallery: Canopy's drawings, then the person's own, each drawn by the canvas's own painter.
  drawingPicker(t) {
    const here = window()?.drawing?.space ?? null;
    const inSpace = Boolean(here) && (this.drawIn ?? here.drawing !== "default");
    const everywhere = this.person.canvas_drawing ?? "none";
    const current = inSpace ? here.drawing : everywhere;
    const space = inSpace ? { space: here.id } : {};
    const all = drawings();
    const own = all.filter((d) => d.own);
    const chosen = own.find((d) => d.name === current);
    const tile = (name, title, detail) => ChoiceCard(`st-d-${name}`, title, name === current)
      .w(146)
      .on_click(() => run("canvas.draw", { drawing: name, ...space }))
      .child(Drawing(`st-d-${name}-art`, name === "default" ? everywhere : name).h(88).w_full().rounded(8).border_1().border_color(t.border))
      .child(v_flex().px(4).pb(2).child(this.text(t.foreground, title).truncate()).when(Boolean(detail), (el) => el.child(this.text(t.dim, detail).truncate())));
    const tiles = (list) => h_flex().w_full().flex_none().flex_wrap().gap(12).children(list);
    const about = (d) => (d.error ? "Cannot be shown" : d.title ? d.name : null);
    return v_flex().w_full().flex_none().gap(12)
      .child(h_flex().w_full().items_center().justify_between()
        .child(v_flex().gap(2)
          .child(this.text(t.foreground, "Drawing").font_medium())
          .child(this.text(t.dim, "Artwork under the panes. The orchestrator can draw one for you.")))
        .when(Boolean(here), (el) => el.child(Segments("st-draw-in", inSpace ? 1 : 0, ["Everywhere", "This space"], (i, cx) => { this.drawIn = i === 1; cx.notify(); }))))
      .child(tiles([
        ...(inSpace ? [tile("default", "Same as everywhere")] : []),
        tile("none", "None"),
        ...all.filter((d) => !d.own).map((d) => tile(d.name, d.title ?? d.name)),
      ]))
      .child(h_flex().w_full().pt(4).items_center().justify_between()
        .child(this.text(t.foreground, "Yours").font_medium())
        .child(this.button("st-draw-add", "Add picture", () => run("canvas.drawing_image", space))))
      .child(own.length ? tiles(own.map((d) => tile(d.name, d.title ?? d.name, about(d))))
        : this.text(t.dim, "Pictures you add and drawings the orchestrator makes show up here."))
      .when(Boolean(chosen), (el) => el.child(this.drawingActions(chosen)))
      .child(this.group(t, null, [
        this.row(t, "Scenes and pictures", "Pan and zoom with your panes, or stay still and always fill the canvas.",
          this.choice("canvas_drawing_moves", [[true, "Move"], [false, "Stay still"]])),
        this.row(t, "Strength", "How strongly its lines and shapes show.",
          this.number(t, "canvas_drawing_opacity", 1, 0.1, 0.1, 1, (v) => `${Math.round(v * 100)}%`)),
      ]));
  }

  // What can be done with the person's own drawing that is chosen.
  drawingActions({ name, title }) {
    const fit = this.fits.name === name ? FITS.findIndex(([id]) => id === this.fits.fit) : -1;
    const edit = () => run("canvas.pane_new", { kind: "file", path: `${appHome()}/drawings/${name}.json` });
    const remove = () => openOverlay({ mod: "confirm", kind: "dialog", width: 400, props: {
      title: `Delete ${title ?? name}?`, detail: "Its file goes too. Spaces that show it follow the one everywhere.",
      accept: "Delete", destructive: true, command: { name: "canvas.drawing_remove", args: { name } },
    } });
    return h_flex().w_full().gap(8).items_center().justify_between()
      .child(fit < 0 ? div() : Segments("st-draw-fit", fit, FITS.map(([, label]) => label), (i, cx) => this.setFit(name, FITS[i][0], cx)))
      .child(h_flex().gap(8)
        .child(this.button("st-draw-rename", "Rename", () => run("canvas.drawing_rename", { name })))
        .child(this.button("st-draw-edit", "Edit file", edit))
        .child(this.button("st-draw-delete", "Delete", remove)));
  }

  // How the shown picture sits, read from its file. Only a drawing that is one picture has this choice.
  async readFit() {
    const space = window()?.drawing?.space;
    const name = space && space.drawing !== "default" ? space.drawing : this.person.canvas_drawing;
    this.fits = {};
    if (!drawings().some((d) => d.name === name && d.own && d.picture)) return;
    try {
      const file = JSON.parse(await readTextFile(`${appHome()}/drawings/${name}.json`));
      if (file.layers.length === 1) this.fits = { name, file, fit: file.layers[0].fit ?? "fill" };
    } catch {}
  }

  setFit(name, fit, cx) {
    const { file } = this.fits;
    const space = window()?.drawing?.space;
    const drawing = { ...file, layers: [{ ...file.layers[0], fit }] };
    run("canvas.draw", { drawing, name, replace: true, ...(space?.drawing === name ? { space: space.id } : {}) });
    this.fits = { name, file: drawing, fit };
    cx.notify();
  }

  canvasPage(t) {
    return v_flex().w_full()
      .child(this.drawingPicker(t))
      .child(this.group(t, "Panes", [
        this.row(t, "Pane numbers", "Each pane's number at the start of its header.", this.choice("pane_header_show_number", [[true, "Shown"], [false, "Hidden"]])),
        this.row(t, "Bottom list", "What the numbered list at the bottom shows.", this.choice("bar_panes", [["agents", "Agents"], ["all", "All panes"]])),
        this.row(t, "New browser or simulator", "Where one opens when nothing says where.", this.choice("canvas_new_browser", [["tab", "As a tab"], ["canvas", "On the canvas"]])),
        this.row(t, "Fit padding", "The most room beside a fitted pane.", this.number(t, "canvas_fit_padding", 64, 8, 0, 256, (v) => `${Math.round(v)} px`)),
        this.row(t, "Fit on pane entry", "A pane you enter fills the space between the sides. Your view comes back when you leave.", this.onOff("zoom_on_enter", true)),
        this.row(t, "Push neighbours", "Panes move each other apart: as you drag, when you drop, or never, so they overlap.", this.choice("canvas_push", [["live", "Live"], ["drop", "On drop"], ["off", "Off"]])),
        this.row(t, "Pane color", "How a pane's color shows. Auto follows the layout.", this.choice("canvas_pane_color", [["auto", "Auto"], ["border", "Border"], ["haze", "Haze"]])),
      ]))
      .child(this.group(t, "Grid", [
        this.row(t, "Toolbar in grid mode", "Tucked away, it comes up at the bottom edge.", this.choice("tile_toolbar", [["tucked", "Tucked away"], ["shown", "Always shown"]])),
        this.row(t, "Focused tile grows", "The selected tile takes more room.", this.onOff("tile_focus_grows", false)),
        this.row(t, "Pane color", "How a pane's color shows in the grid.", this.choice("tile_pane_color", [["off", "Off"], ["border", "Border"], ["haze", "Haze"]])),
      ]));
  }

  // Simulator ------------------------------------------------------------

  simulator(t) {
    const android = this.device === "android";
    return v_flex().w_full()
      .child(h_flex().pb(16).gap(10).items_center()
        .child(Segments("st-device", android ? 1 : 0, ["iOS", "Android"], (i, cx) => { this.device = i ? "android" : "ios"; cx.notify(); }))
        .when(android, (el) => el.child(this.text(t.dim, "Experimental"))))
      .child(this.group(t, "Agents", [
        this.row(t, "Agents start in", "Look: they see the device. Act: they can use it. The switch in the pane's header changes it for one device.",
          this.choice(`simulator_${this.device}_agents`, [["look", "Look"], ["act", "Act"]], DEVICE_START[this.device])),
      ]))
      .children(android ? this.androidPage(t) : this.iosPage(t))
      .child(this.group(t, "Tools", DEVICE_TOOLS.map(([id, title]) => this.row(t, title, null, this.toolSwitch(id))),
        "What agents may use in Act. Tools that erase things are off, and only config.toml can turn them on (simulator.risky_tools)."));
  }

  // One entry of the platform's `tools` list. All on is the default and leaves config.toml.
  toolSwitch(id) {
    const key = `simulator_${this.device}_tools`;
    const all = DEVICE_TOOLS.map(([tool]) => tool);
    const on = this.person[key] ?? all;
    return Segments(`st-${key}-${id}`, on.includes(id) ? 0 : 1, ["On", "Off"], (i, cx) => this.change((p) => {
      const next = all.filter((tool) => (tool === id ? i === 0 : on.includes(tool)));
      if (next.length === all.length) delete p[key];
      else p[key] = next;
    }, cx));
  }

  iosPage(t) {
    return [this.group(t, "Helpers", [
      this.row(t, "A helper's device", "Its own simulator, or one it shares with the others.", this.choice("verify_devices", [["per-helper", "Its own"], ["shared", "Shared"]])),
      this.row(t, "Release when idle", "A helper that stops using its device gives it back after this.", this.number(t, "verify_lease_timeout", 300, 60, 60, 3600, (v) => `${Math.round(v / 60)} min`)),
      this.row(t, "Low memory warning", "Ask before a simulator starts when memory is short.", this.onOff("verify_memory_warning", true)),
    ])];
  }

  androidPage(t) {
    const phones = shared("phones") ?? [];
    return [
      this.group(t, "Picture", [
        this.row(t, "Resolution", "The longer side.", this.choice("simulator_android_max_size", [[1024, "1024"], [1600, "1600"], [2400, "2400"]], 1600)),
        this.row(t, "Frame rate", null, this.choice("simulator_android_max_fps", [[30, "30"], [60, "60"], [120, "120"]], 60)),
        this.row(t, "Quality", "More needs a better connection.", this.number(t, "simulator_android_mbps", 8, 2, 2, 64, (v) => `${v} Mb/s`)),
        this.row(t, "Rotation", "Turn with the phone, or stay as it was.", this.choice("simulator_android_rotation", [["follow", "Follow"], ["locked", "Locked"]])),
        this.row(t, "Keep awake", "While it is shown and charging.", this.onOff("simulator_android_keep_awake", true)),
        this.row(t, "Phone display off", "Only the picture here stays on.", this.onOff("simulator_android_screen_off", false)),
        this.row(t, "Show touches", "A dot on the phone where it is touched.", this.onOff("simulator_android_show_touches", false)),
        this.row(t, "These apply when the phone reconnects", "Its apps keep running.", this.button("st-phone-reconnect", "Reconnect now", () => run("canvas.sim_reconnect"))),
      ]),
      this.group(t, "Connection", [
        this.row(t, "Pair over Wi-Fi", "Only encrypted connections are used.", this.onOff("simulator_android_wireless", true)),
        this.row(t, "Reconnect", "Try once by itself when a phone drops off.", this.onOff("simulator_android_reconnect", true)),
        this.row(t, "Cut off", "Turning debugging off on the phone also stops every other program using it.",
          this.choice("simulator_android_kill", [["phone", "Turn debugging off"], ["connection", "Only disconnect"]])),
      ]),
      this.group(t, "Phones used before", phones.length === 0
        ? [this.row(t, "None yet", null, div())]
        : phones.map((phone) => this.row(t, phone.name, phone.link === "wifi" ? "Wi-Fi" : "USB",
          this.button(`st-forget-${phone.serial}`, "Forget", () => setShared("phones", phones.filter((p) => p.serial !== phone.serial))))),
      "Forget removes a phone from this list. The phone keeps its own list of paired computers, under Wireless debugging."),
    ];
  }

  // General --------------------------------------------------------------

  general(t) {
    return v_flex().w_full()
      .child(this.group(t, "Files", [
        this.row(t, "Diff view", "How Changes draws a diff.", this.choice("changes_view", [["unified", "Unified"], ["split", "Split"]])),
        this.row(t, "Open plans in Canopy", "Show plans from supported agents in a tab.", this.onOff("open_plans_in_canopy", true)),
      ]))
      .child(this.group(t, "Browser", [
        this.row(t, "Keep cookies", "Until quit deletes cookies and site data when Canopy quits. Kept between runs on macOS 14 or later.", this.choice("browser_keep_cookies", [["until_quit", "Until quit"], ["forever", "Forever"]])),
        this.row(t, "Open links", "Where web links clicked in terminals open.", this.choice("browser_open_links", [["built_in", "In Canopy"], ["default", "Default browser"]])),
      ]))
      .when(window()?.platform === "macos", (el) => el.child(this.group(t, "App", [
        this.row(t, "Run in Background", "Keep the Canopy Dock tile after Quit while terminals run.", this.onOff("run_in_background", false)),
      ])))
      .child(this.configFile(t));
  }

  // Edit config.toml by hand: in a tab, the system's default app or its folder.
  configFile(t) {
    const path = this.file();
    return this.group(t, "Config file", [v_flex().w_full().px(12).py(10).gap(8)
      .child(this.text(t.dim, path))
      .child(h_flex().gap(8).flex_wrap()
        .child(this.button("st-config-canopy", "Open in Canopy", () => run("app.open_config")))
        .child(this.button("st-config-default", "Open in default app", () => run("file.open", { path })))
        .child(this.button("st-config-reveal", window()?.platform === "macos" ? "Reveal in Finder" : "Show in folder", () => run("file.reveal", { path }))))]);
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
      .child(Field().w_full().flex_none().child(Input.new(this.shortcutInput).w_full()));
    if (!this.preparedShortcuts) return page.child(this.text(t.dim, this.shortcutError ?? "Reading shortcuts"));
    const rows = this.preparedShortcuts.filter(row => matchesShortcut(row, this.shortcutQuery));
    return page
      .child(h_flex().gap(12).items_center()
        .child(this.button("st-shortcuts-reset-all", this.shortcutBusy ? "Saving shortcuts" : "Reset all shortcuts", () => {
          if (this.shortcutBusy) return;
          this.cancelShortcut();
          openOverlay({ mod: "confirm", kind: "dialog", width: 400, props: {
            title: "Reset all shortcuts?", detail: "Restore shipped keys for this OS. Custom mod actions and unrelated sections are kept. Conflicting custom keys must be cleared first.",
            accept: "Reset all shortcuts", destructive: true, command: { name: "frame-settings.reset_shortcuts" },
          } });
        }))
        .child(div().flex_1().min_w(0).child(this.text(t.dim, "Click a key, then press a combination. Esc cancels; Backspace clears."))))
      .when(Boolean(this.shortcutError), el => el.child(this.text(t.blocked, this.shortcutError)))
      .when(rows.length === 0, el => el.child(this.text(t.dim, "No matching shortcuts")))
      .when(rows.length > 0, el => el.child(this.group(t, null, rows.map((row, i) =>
        this.row(t, row.name, `${row.section}: ${row.about}`,
          v_flex().w(240).gap(4).items_end()
            .child(h_flex().gap(4)
              .child(this.button(`st-shortcut-key-${i}`, this.recording?.id === row.id ? "Press a key (Esc cancels)" : row.current.join(", ") || "Unbound", (_e, cx) => {
                if (this.shortcutBusy) return;
                this.recording = row;
                this.handle.focus();
                setShared("settings.record-shortcut", props().overlay);
                cx.notify();
              }))
              .child(this.button(`st-shortcut-reset-${i}`, "Reset", (_e, cx) => this.saveShortcuts(current => resetShortcuts(current, this.shortcutDefaults, commands(), this.secondary, row), cx), "ghost")))
            .child(this.text(t.dim, `Default: ${row.defaults.join(", ") || "Unbound"}`))
            .when(row.warnings.length > 0, el => el.child(this.text(t.blocked, row.warnings.join("; "))))))))) ;
  }

  keyboard(t) {
    const choices = [
      ["auto", "Automatic (Alt on US keyboards)"],
      ["on", "Alt"],
      ["off", "Types characters"],
      ["left", "Left Option is Alt"],
      ["right", "Right Option is Alt"],
    ];
    return this.group(t, "Option key", [this.oneOf("st-option", this.person.option_as_alt ?? "auto", choices, (value, cx) => this.change((p) => { p.option_as_alt = value; }, cx))],
      "Use Option for terminal shortcuts or to type accents and special characters.");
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
    return div().id(id).text_color(t.muted).underline().cursor_pointer().hover((s) => s.text_color(t.foreground))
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

  // One of several, a row each: [value, label].
  oneOf(id, now, choices, pick) {
    return v_flex().w_full().p(4).gap(1).children(choices.map(([value, label]) =>
      ListRow(`${id}-${value}`, label, now === value).on_click((_e, cx) => pick(value, cx))));
  }

  voicePage(t) {
    const v = this.voice;
    if (!v) return div().text_size(13).text_color(t.dim).child("Looking for microphones and keys...");
    const p = this.person;
    const chosen = p.voice_provider ?? v.provider;
    const engine = ENGINES.find((e) => e.id === chosen);
    const engines = ENGINES.filter((e) => e.id !== "apple" || v.apple_supported);
    const card = (e) => ChoiceCard(`st-voice-${e.id}`, e.name, e.id === chosen).w(303)
      .on_click((_e, cx) => this.setVoice("voice_provider", e.id, null, cx))
      .child(v_flex().px(6).py(4).gap(4).child(this.text(t.foreground, e.name).font_medium()).child(this.text(t.dim, e.about)));
    const flip = (key, def) => Segments(`st-${key}`, (p[key] ?? def) ? 0 : 1, ["On", "Off"], (i, cx) => this.setVoice(key, i === 0, def, cx));
    const field = (key, w) => Field().w(w).child(Input.new(this.voiceInputs[key]).w_full());
    const pickOne = (key, choices, def) => Segments(`st-${key}`, choices.findIndex(([value]) => value === (p[key] ?? def)), choices.map(([, label]) => label),
      (i, cx) => this.setVoice(key, choices[i][0], def, cx));
    const microphones = [["", "System default"], ...v.microphones.map((m) => [m.id, m.name])];
    const microphone = p.voice_microphone ?? "";
    if (!microphones.some(([id]) => id === microphone)) microphones.push([microphone, "Your microphone (not connected, the default is used)"]);
    return v_flex().w_full()
      .child(v_flex().w_full().flex_none().gap(8).pb(24)
        .child(v_flex().gap(2).child(this.text(t.foreground, "Dictation").font_medium())
          .child(this.text(t.dim, "Press the microphone in a message box and speak. Pick who turns your speech into text.")))
        .child(h_flex().w_full().flex_wrap().gap(8).items_stretch().children(engines.map(card))))
      .when(Boolean(engine), (el) => el.child(this.group(t, `Set up ${engine.name}`, this.voiceSetup(t, engine, v, field))))
      .child(this.group(t, "Microphone", [this.oneOf("st-voice-mic", microphone, microphones, (id, cx) => this.setVoice("voice_microphone", id, "", cx))]))
      .child(this.group(t, "While you speak", [
        this.row(t, "Language", `A code such as en, en-GB or ta. Empty ${chosen === "apple" ? "uses your Mac's language" : "detects it"}.`, field("voice_language", 130)),
        chosen === "openai" && this.row(t, "Speed or accuracy", "How long OpenAI waits before it writes a word. Longer is more accurate.",
          pickOne("voice_delay", [["minimal", "Fastest"], ["low", "Fast"], ["medium", "Medium"], ["high", "High"], ["xhigh", "Highest"]], "low")),
        this.row(t, "Name hints", `Send the names of your open panes, spaces and agents along, so they are spelled right.${chosen === "elevenlabs" ? " Adds $0.05 an hour." : ""}`, flip("voice_hints", true)),
        this.row(t, "Stop after silence", "Seconds without a new word before the microphone turns itself off, from 5 to 3600. 0 never stops.",
          h_flex().gap(8).items_center().child(Field().w(70).child(Input.new(this.stopInput).w_full())).child(this.text(t.dim, "seconds"))),
      ]))
      .child(this.group(t, "Controls", [
        this.row(t, "Shortcut", "Press once to start and again to stop, or hold it while you speak.", pickOne("voice_key_mode", [["toggle", "Press"], ["hold", "Hold"]], "toggle")),
        this.row(t, "When I stop", "Leave the text for you to check, or send it. The same when silence stops it.", pickOne("voice_send", [["review", "Let me check"], ["auto", "Send"]], "review")),
        this.row(t, "Sounds", "A short sound when it starts listening and when it stops.", flip("voice_sounds", true)),
        this.row(t, "Show the microphone button", "The shortcut works either way.", flip("voice_button", true)),
      ]));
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
      return [this.row(t, title, about, v.apple === "needs_download" && !this.downloading
        ? this.button("st-voice-download", "Download", (_e, cx) => { this.downloading = true; run("voice.download"); cx.notify(); })
        : div())];
    }
    const saved = v.keys[engine.id];
    const editing = !saved || this.replacingKey;
    const key = editing
      ? h_flex().gap(8).items_center().child(Field().w(230).child(Input.new(this.keyInput).w_full())).child(this.button("st-voice-key", "Save", (_e, cx) => this.saveKey(cx)))
      : h_flex().gap(8)
        .child(this.button("st-voice-replace", "Replace", (_e, cx) => { this.replacingKey = true; this.keyInput.focus(); cx.notify(); }))
        .child(this.button("st-voice-remove", "Remove", () => run("voice.key_remove", { provider: engine.id })));
    const about = saved ? "Saved in your system keychain." : engine.id === "local" ? "Only if your server asks for one." : "Kept in your system keychain, never in a file.";
    if (engine.id === "local")
      return [
        this.row(t, "Server address", "Without live transcription on the server, words appear at each pause.", field("voice_base_url", 260)),
        this.row(t, "Model", "As your server names it.", field("voice_model", 260)),
        this.row(t, "API key", about, key),
      ];
    const models = v.models[engine.id];
    const best = v.recommended[engine.id];
    const model = this.person.voice_model ?? best;
    return [
      this.row(t, "API key", engine.id === "openai" ? `${about} It also adds OpenAI's chat models to the model menu.` : about, key),
      h_flex().px(12).py(10).gap(16)
        .child(this.link(t, "st-voice-keys", `Get a key from ${engine.name}`, engine.keys))
        .child(this.link(t, "st-voice-models", "See its models", engine.models)),
      v_flex().w_full()
        .child(div().px(12).pt(10).child(this.text(t.foreground, "Model")))
        .child(this.oneOf("st-voice-model", model, [...new Set([best, ...models, model])].map((m) => [m, m === best ? `${m} (recommended)` : m]),
          (m, cx) => this.setVoice("voice_model", m, best, cx)))
        .when(Boolean(v.models_problem), (el) => el.child(div().px(12).pb(10).child(this.text(t.dim, `Could not list your models: ${v.models_problem}`)))),
    ];
  }

  // Machines -------------------------------------------------------------

  alerts(t) {
    const sounds = this.person.sounds ?? {};
    const on = sounds.enabled !== false;
    const file = (f) => (f ? f.split(/[\\/]/).pop() : "Canopy's sound");
    return v_flex().w_full()
      .when(window()?.platform === "macos", (el) => el.child(this.group(t, "Notifications", [
        this.row(t, "Desktop notifications", "Show agent alerts while Canopy is in the background.", this.onOff("desktop_notifications", true)),
        this.row(t, "macOS notification style", "Banners disappear automatically. Alerts stay until you dismiss them. Agents include a message when their own terminal notifications are on.",
          this.button("st-notification-style", "Notification style", (_e, cx) => cx.spawn(async () => {
            try {
              const result = await exec("/usr/bin/open", ["x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=dev.canopy.app"]);
              if (result.code !== 0) throw new Error(result.stderr.trim() || "System Settings could not be opened.");
            } catch (e) {
              notify({ title: "Couldn't open notification settings", body: String(e), level: "error" });
            }
          }))),
      ])))
      .child(this.group(t, "Sounds", [
        this.row(t, "Play sounds", "When an agent needs you, and when one finishes while you're not looking.",
          Segments("st-sounds", on ? 0 : 1, ["On", "Off"], (i, cx) => this.change((p) => (p.sounds = { ...(p.sounds ?? {}), enabled: i === 0 }), cx))),
        this.row(t, "An agent needs you", file(sounds.blocked), this.button("st-play-blocked", "Play", () => playSound("blocked"))),
        this.row(t, "An agent finished", file(sounds.done), this.button("st-play-done", "Play", () => playSound("done"))),
      ], "Want your own sounds? Ask your agent to set sounds.done and sounds.blocked under [app.sounds] in config.toml to an MP3."));
  }

  // ----------------------------------------------------------------------

  page(t, cx) {
    if (this.section === "canvas") return this.canvasPage(t);
    if (this.section === "simulator") return this.simulator(t);
    if (this.section === "general") return this.general(t);
    if (this.section === "shortcuts") return this.shortcuts(t, cx);
    if (this.section === "keyboard") return this.keyboard(t);
    if (this.section === "voice") return this.voicePage(t);
    if (this.section === "alerts") return this.alerts(t);
    return this.look(t, cx);
  }

  render(cx) {
    const t = theme();
    const head = (title) => h_flex().h(44).flex_none().items_center().px(8).child(this.text(t.foreground, title).font_medium());
    const nav = v_flex()
      .flex_none()
      .w(208)
      .h_full()
      .px(8)
      .border_r(1)
      .border_color(t.border)
      .child(head("Settings"))
      .children(
        SECTIONS.map((s) => div().w_full().pb(1).child(
          ListRow(`st-s-${s.id}`, s.title, s.id === this.section, s.icon).on_click((_e, cx) => {
            this.cancelShortcut();
            this.section = s.id;
            this.picking = null;
            if (s.id === "voice") this.openVoice();
            if (s.id === "shortcuts") cx.spawn(async (cx) => { await this.loadShortcuts(); cx.notify(); });
            cx.notify();
          }))),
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
      .text_size(13)
      .on_key_down((e, cx) => {
        if (this.recording) { cx.stop_propagation(); return; }
        if (e.key !== "escape") return;
        if (this.picking) this.picking = null;
        else return this.close();
        this.handle.focus();
        cx.stop_propagation();
        cx.notify();
      })
      .child(nav)
      .child(
        v_flex()
          .flex_1()
          .min_w(0)
          .h_full()
          // Short of the dialog's round corner: the fade is square.
          .pb(13)
          .child(head(SECTIONS.find((s) => s.id === this.section).title).px(24))
          .when(Boolean(this.problem), (el) => el.child(div().flex_none().px(24).pb(12).child(this.text(t.blocked, this.problem))))
          // One scroll area per section, so each opens at its top.
          .child(ScrollFade(`st-body-${this.section}`).flex_1().min_h(0).child(div().w_full().px(24).pt(4).child(this.page(t, cx)))),
      );
  }
}
