// Review uncommitted Git changes by expanding files in place.
import { View, div, svg } from "gpui-kit";
import { v_flex, h_flex, Scrollbar, v_virtual_list } from "gpui-base";
import { spaces, panes, focused, exec, readTextFile, watchFolder, theme, settings, props, run } from "canopy";

function location() {
  // Opened for one helper (`agent.changes`): its repository, against where it stood then.
  const { folder, base } = props() ?? {};
  if (base) return { cwd: folder, on: null, base };
  const space = spaces().find((s) => s.active), f = focused();
  const pane = f?.pane ? panes().find(p => p.pane === f.pane) : null;
  const on = f?.pane === null ? (f.terminal?.includes("/") ? f.terminal.split("/")[0] : null) : space?.machine ?? null;
  return { cwd: pane?.cwd || f?.cwd || space?.folder, on };
}
const key = () => JSON.stringify(location());
const countLines = (text) => text ? text.split("\n").length - Number(text.endsWith("\n")) : 0;

// Shared with the files and changes mods (a mod is one file): keep the two copies identical.
// Reads write nothing under .git (no index refresh or lock, no fsmonitor cookie):
// the folder watch would see it, and every refresh would start the next one.
const READ = ["--no-optional-locks", "--literal-pathspecs", "-c", "core.fsmonitor=false", "-c", "diff.autoRefreshIndex=false"];

// The `-c` overrides that empty every configured filter: status and diff would run the programs
// a repository's config names (src/changes.rs does the same).
async function filtersOff(cwd, on) {
  const r = await exec("git", ["config", "-z", "--name-only", "--get-regexp", "^filter\\..*\\.(clean|smudge|process|required)$"], { cwd, on });
  // 1: no filter is configured.
  if (r.code !== 0 && r.code !== 1) throw new Error(r.stderr);
  return r.stdout.split("\0").filter(Boolean).flatMap((name) => {
    // `-c` splits at the first `=`, so such a name cannot be overridden.
    if (name.includes("=")) throw new Error("This repository's git filters cannot be turned off, so its changes are not read");
    return ["-c", `${name}=${name.endsWith(".required") ? "false" : ""}`];
  });
}
// A submodule's work tree has filters of its own config: it is not looked into.
const IGNORE = "--ignore-submodules=dirty";
// End of the shared block.

// What changed against `base`, committed or not, in `git status --porcelain -z` entries.
async function changedSince(git, base) {
  const diff = await git(["diff", base, "--name-status", "-z", "--no-renames", IGNORE]);
  if (diff.code !== 0) return diff;
  const fresh = await git(["ls-files", "--others", "--exclude-standard", "-z"]);
  if (fresh.code !== 0) return fresh;
  const fields = diff.stdout.split("\0").filter(Boolean);
  const tracked = fields.flatMap((status, i) => i % 2 ? [] : [`${status}  ${fields[i + 1]}`]);
  return { code: 0, stdout: [...tracked, ...fresh.stdout.split("\0").filter(Boolean).map(path => `?? ${path}`)].join("\0") };
}

// Text draws a tab as nothing: pad each to the next 4-column stop.
const untab = (text) => {
  if (!text.includes("\t")) return text;
  const [first, ...rest] = text.split("\t");
  return rest.reduce((line, part) => line + " ".repeat(4 - line.length % 4) + part, first);
};

// Numbers each diff line once, so a frame only draws the rows on screen.
function diffRows(lines) {
  let old = 0, next = 0;
  return lines.map((line) => {
    const match = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(line);
    if (match) { old = +match[1]; next = +match[2]; return { kind: "@", text: line }; }
    const kind = line[0];
    if (kind === "-") return { kind, number: old++, text: untab(line.slice(1)) || " " };
    if (kind === "+") return { kind, number: next++, text: untab(line.slice(1)) || " " };
    if (kind === " ") { old++; return { kind, number: next++, text: untab(line.slice(1)) || " " }; }
    return { kind: "", text: line };
  });
}

// Flatten file headings and loaded diff lines into one scrolling surface.
function reviewRows(files, open) {
  const rows = [], sections = [];
  for (const file of files) {
    const start = rows.length;
    rows.push({ key: `file:${file.path}`, file });
    const entry = open.get(file.path);
    if (!entry) continue;
    entry.rows.forEach((line, index) => rows.push({ key: `diff:${index}:${file.path}`, line }));
    sections.push([start, rows.length]);
  }
  return { rows, sections };
}

export default class Changes extends View {
  init(_props, cx) {
    this.pane = props()?.pane;
    this.files = [];
    this.open = new Map();
    this.refresh(cx);
    cx.timer.every(10000, (cx) => this.refresh(cx));
  }

  // The canvas and dock use their own chrome around this same body.
  publishSummary() {
    if (!this.pane) return;
    const summary = this.root ? {
      files: this.fileCount,
      add: this.files.reduce((n, file) => n + file.add, 0),
      del: this.files.reduce((n, file) => n + file.del, 0),
    } : null;
    const next = JSON.stringify(summary);
    if (this.summary === next) return;
    this.summary = next;
    run("canvas.pane_set", { pane: this.pane, props: { changes_summary: summary } });
  }

  watch(root, cx) {
    if (this.on || this.watched === root) return;
    this.watched = root;
    cx.spawn(async (cx) => {
      try {
        while (this.watched === root) {
          await watchFolder(root);
          if (this.watched === root) this.refresh(cx);
        }
      } catch { this.watched = null; }
    });
  }

  refresh(cx) {
    if (this.loading) return;
    const { cwd, on, base } = location(), context = key();
    if (context !== this.context) {
      this.context = context;
      this.root = null;
      this.files = [];
      this.open.clear();
      this.error = null;
      this.watched = null;
      this.fileCount = 0;
      this.publishSummary();
    }
    if (!cwd) return;
    this.loading = true;
    cx.spawn(async (cx) => {
      try {
        const top = await exec("git", ["rev-parse", "--show-toplevel"], { cwd, on });
        if (key() !== context) return;
        if (top.code !== 0) { this.root = null; this.files = []; this.open.clear(); this.fileCount = 0; this.publishSummary(); this.error = "Not a git repository"; return; }
        const root = top.stdout.trim(), off = await filtersOff(root, on), git = (args) => exec("git", [...READ, ...off, ...args], { cwd: root, on });
        const status = base ? await changedSince(git, base) : await git(["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=all", IGNORE]);
        if (status.code !== 0) throw new Error(status.stderr);
        const head = await git(["rev-parse", "--verify", "HEAD"]);
        const ref = base ?? (head.code === 0 ? "HEAD" : null);
        const stats = Object.create(null);
        const results = ref ? [await git(["diff", ref, "--numstat", "-z", "--no-renames", IGNORE])] : [await git(["diff", "--cached", "--numstat", "-z", "--no-renames", IGNORE]), await git(["diff", "--numstat", "-z", "--no-renames", IGNORE])];
        for (const result of results) {
          if (result.code !== 0) throw new Error(result.stderr);
          for (const entry of result.stdout.split("\0")) {
            const [a, d, ...parts] = entry.split("\t");
            if (!parts.length) continue;
            const path = parts.join("\t"), old = stats[path] ?? { add: 0, del: 0 };
            stats[path] = { add: old.add + (Number(a) || 0), del: old.del + (Number(d) || 0), binary: a === "-" };
          }
        }
        const files = [];
        const entries = status.stdout.split("\0").filter(Boolean);
        for (const entry of entries.slice(0, 1000)) {
          const xy = entry.slice(0, 2), path = entry.slice(3), fresh = xy === "??";
          const conflict = xy.includes("U") || xy === "AA" || xy === "DD";
          const s = conflict ? "U" : xy.includes("D") ? "D" : fresh || xy.includes("A") ? "A" : "M";
          const stat = stats[path] ?? { add: 0, del: 0 };
          files.push({ path, status: s, fresh, ...stat });
        }
        if (key() !== context) return;
        this.root = root; this.on = on; this.ref = ref; this.off = off;
        this.fileCount = entries.length; this.files = files; this.error = null;
        this.watch(root, cx);
        for (const path of this.open.keys()) {
          if (!files.some(file => file.path === path)) this.open.delete(path);
        }
        for (const [path, entry] of this.open) {
          if (key() !== context) return;
          await this.load(path, entry);
        }
        this.publishSummary();
      } catch (e) { if (key() === context) this.error = String(e); }
      finally { this.loading = false; cx.notify(); }
    });
  }

  async load(path, entry) {
    const file = this.files.find(f => f.path === path);
    if (!file) return;
    const { root, on, off, context } = this;
    const request = {};
    entry.request = request;
    let add = file.add;
    let rows;
    try {
      let lines;
      if (file.fresh || (!this.ref && file.status === "A")) {
        const text = await readTextFile(`${root}/${path}`, { on }).catch(() => null);
        if (text === null) lines = ["Cannot preview this file (binary, too large, or unreadable)"];
        else if (text.includes("\0")) lines = ["Binary file · no text diff"];
        else {
          add = countLines(text);
          lines = [`@@ -0,0 +1,${add} @@`, ...text.slice(0, 400000).replace(/\n$/, "").split("\n").slice(0, 1500).map(l => `+${l}`)];
        }
      } else {
        const r = await exec("git", [...READ, ...off, "diff", IGNORE, ...(this.ref ? [this.ref] : []), "--no-ext-diff", "--no-textconv", "--no-color", "--", path], { cwd: root, on });
        if (r.code !== 0) throw new Error(r.stderr);
        const all = r.stdout.replace(/\n$/, "").split("\n"), first = all.findIndex((l) => l.startsWith("@@"));
        lines = first < 0 ? [file.binary ? "Binary file changed" : "No text diff available"] : all.slice(first);
      }
      rows = diffRows(lines.slice(0, 1500).map(line => line.length > 4000 ? line.slice(0, 4000) + "… (line truncated)" : line));
      if (lines.length > 1500) rows.push({ kind: "", text: "Showing the first 1,500 lines" });
    } catch {
      rows = [{ kind: "", text: "Cannot preview this diff (too large or unreadable)" }];
    }
    if (key() !== context || this.open.get(path) !== entry || entry.request !== request || !this.files.includes(file)) return;
    entry.rows = rows;
    file.add = add;
  }

  pick(path, cx) {
    if (this.open.delete(path)) {
      cx.notify();
      return;
    }
    const entry = { rows: [{ kind: "", text: "Loading diff…" }] };
    this.open.set(path, entry);
    cx.spawn(async (cx) => {
      await this.load(path, entry);
      this.publishSummary();
      cx.notify();
    });
    cx.notify();
  }

  diffRow({ kind, number, text }, t) {
    if (kind === "@") return div().w_full().px(12).h(20).flex_none().truncate().bg(t.raised).text_color(t.accent).child(text);
    return h_flex().w_full().h(20).flex_none().gap(10).when(kind === "+", (e) => e.bg(t["diff-added"])).when(kind === "-", (e) => e.bg(t["diff-removed"]))
      .child(div().w(30).flex_none().text_right().text_color(kind === "+" ? t.ansi2 : kind === "-" ? t.ansi1 : t.muted).child(number === undefined ? "" : String(number)))
      .child(div().flex_1().min_w(0).truncate().child(text));
  }

  fileRow(file, t) {
    const parts = file.path.split("/"), name = parts.pop();
    const expanded = this.open.has(file.path);
    return h_flex().h(30).w_full().when(this.width > 0, el => el.w(this.width)).flex_none().px(10).gap(8).items_center()
      .cursor_pointer().role("button").accessibility_label(`${expanded ? "Collapse" : "Expand"} diff for ${file.path}`)
      .bg(expanded ? t.selected : t.background)
      .child(svg(expanded ? "icons/chevron-down.svg" : "icons/chevron-right.svg").size(12).flex_none().text_color(t.dim))
      .child(div().w(12).flex_none().text_size(11).text_color(file.status === "A" ? t.ansi2 : file.status === "M" ? t.blocked : t.ansi1).child(file.status))
      .child(h_flex().flex_1().min_w(0).gap(6)
        .child(div().min_w(0).truncate().child(name))
        .when(parts.length > 0, el => el.child(div().min_w(0).text_color(t.dim).truncate().child(parts.join("/")))))
      .when(file.add > 0, el => el.child(div().flex_none().text_size(11).text_color(t.ansi2).child(`+${file.add}`)))
      .when(file.del > 0, el => el.child(div().flex_none().text_size(11).text_color(t.ansi1).child(`−${file.del}`)));
  }

  render(cx) {
    if (key() !== this.context) this.refresh(cx);
    const t = theme();
    const root = v_flex().id("changes").size_full().min_h(0).overflow_hidden().bg(t.background).text_color(t.foreground).text_size(13)
      .on_size_change(({width}, cx) => {
        if (width === this.width) return;
        this.width = width;
        cx.notify();
      });
    if (!this.files.length) {
      const none = props()?.base ? `Nothing changed in this repository since ${props().since} started` : "No uncommitted changes";
      return root.child(div().p(10).text_color(t.dim).child(this.error || (this.loading ? "Loading changes…" : this.root ? none : "No folder")));
    }
    const { rows, sections } = reviewRows(this.files, this.open);
    const font = settings().font_family ?? "JetBrains Mono";
    let list = v_virtual_list("changes-list", rows.length, rows.map(row => row.file ? 30 : 20),
      i => rows[i].key, ({start, end}) => rows.slice(start, end).map(row =>
        row.file ? this.fileRow(row.file, t) : div().size_full().font_family(font).text_size(11).child(this.diffRow(row.line, t))))
      .size_full()
      .on_item_click((rowKey, cx) => {
        if (rowKey.startsWith("file:") && key() === this.context) this.pick(rowKey.slice(5), cx);
      });
    for (const [start, end] of sections) list = list.sticky_section(start, end);
    const diffWidth = rows.reduce((width, row) => row.line ? Math.max(width, row.line.text.length * 7 + 50) : width, 0);
    return root
      .when(Boolean(props()?.base), el => el.child(div().px(10).py(4).text_size(11).text_color(t.dim).child(`Everything changed in this repository since ${props().since} started, by anyone, with anything uncommitted before`)))
      .when(this.fileCount > 1000, el => el.child(div().px(10).py(4).text_size(11).text_color(t.dim).child("Showing the first 1,000 changed files")))
      .child(div().relative().flex_1().min_h(0)
        .child(div().id("changes-x").size_full().overflow_x_scrollbar()
          .child(div().w_full().min_w(diffWidth).h_full().child(list)))
        .child(Scrollbar.vertical("changes-list").absolute().inset_0()));
  }
}
