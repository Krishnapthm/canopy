// Modified for Canopy.
// A lazy file browser for the focused pane's folder, with bounded read-only previews.
import { View, div, svg } from "gpui-kit";
import { v_flex, h_flex, Editor, EditorState, Input, InputState, ScrollHandle, Scrollbar } from "gpui-base";
import { Name } from "canopy-ui";
import { appHome, spaces, panes, focused, exec, readTextFile, writeTextFile, watchFolder, theme, settings, window, props, run, addPaneComment, openOverlay, openMenu, nextCommand, closeOverlay, shared, setShared, notify, ui } from "canopy";

const autoSave = () => shared("files.auto_save") !== false;

// Zero-context hunk headers describe changes in the working copy's line numbers.
export function lineMarks(diff) {
  const marks = [];
  for (const [, oldCount = "1", start, newCount = "1"] of diff.matchAll(/^@@ -\d+(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/gm)) {
    const line = Number(start), count = Number(newCount);
    if (count === 0) marks.push({ line: line + 1, kind: "removed" });
    else for (let i = 0; i < count; i++) marks.push({ line: line + i, kind: oldCount === "0" ? "added" : "modified" });
  }
  return marks;
}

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

async function fileMarks(file, text, options) {
  try {
    if ((await exec("git", ["rev-parse", "--is-inside-work-tree"], options)).stdout.trim() !== "true") return [];
    const off = await filtersOff(options.cwd, options.on), git = (...args) => exec("git", [...READ, ...off, ...args], options);
    const lines = text.split("\n").length;
    if ((await git("ls-files", "--error-unmatch", "--", file)).code === 1) {
      return Array.from({ length: lines }, (_, i) => ({ line: i + 1, kind: "added" }));
    }
    const diff = await git("diff", IGNORE, "-U0", "--no-color", "--no-ext-diff", "--no-textconv", "--", file);
    return diff.code === 0 ? lineMarks(diff.stdout).map(mark =>
      mark.kind === "removed" ? { ...mark, line: Math.min(mark.line, lines) } : mark) : [];
  } catch {
    // Git is optional for the viewer.
    return [];
  }
}

function location() {
  if (props()?.canvas) return { cwd: props().root, on: props().on ?? null };
  const space = spaces().find(s => s.active), f = focused();
  const pane = f?.pane ? panes().find(p => p.pane === f.pane) : null;
  const on = f?.pane === null ? (f.terminal?.includes("/") ? f.terminal.split("/")[0] : null) : space?.machine ?? null;
  return { cwd: pane?.cwd || f?.cwd || space?.folder, on, space: space?.id };
}
const key = () => JSON.stringify(location());
const LANG = { md: "markdown", mdx: "markdown", ts: "js", tsx: "js", mts: "js", cts: "js", jsx: "js", mjs: "js", toml: "yaml", jsonc: "json", svelte: "html", vue: "html" };
const PER_FOLDER = 500, TOTAL = 5000, HITS = 200;

// Added and removed lines by path, from `git diff --numstat -z`. A binary file counts none.
export function lineCounts(numstat) {
  const counts = new Map();
  for (const entry of numstat.split("\0")) {
    const [add, del, ...path] = entry.split("\t");
    if (path.length) counts.set(path.join("\t"), { add: Number(add) || 0, del: Number(del) || 0 });
  }
  return counts;
}

// Every folder that holds one of `files` (relative paths), parents included.
export function foldersOf(files) {
  const dirs = new Set();
  for (const path of files) for (let cut = path.indexOf("/"); cut > 0; cut = path.indexOf("/", cut + 1)) dirs.add(path.slice(0, cut));
  return dirs;
}

// Files and folders whose name or path holds `query`, best first: an exact name, then a name
// that starts with it, then a name that holds it, then a match elsewhere in the path. Shorter
// paths lead within a rank, so `src` comes before `src/window/src`.
export function rankPaths(files, dirs, query, limit) {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const hits = [];
  const add = (path, dir) => {
    const lower = path.toLowerCase();
    const at = lower.indexOf(q);
    if (at < 0) return;
    const name = lower.slice(lower.lastIndexOf("/") + 1);
    const rank = name === q ? 0 : name.startsWith(q) ? 1 : name.includes(q) ? 2 : 3;
    hits.push({ path, dir, rank });
  };
  for (const path of dirs) add(path, true);
  for (const path of files) add(path, false);
  hits.sort((a, b) => a.rank - b.rank || a.path.length - b.path.length || Number(b.dir) - Number(a.dir) || a.path.localeCompare(b.path));
  return hits.slice(0, limit);
}

// One folder of a branch that is not checked out, from `git ls-tree` run in the tree's root.
async function branchDirectory(path, branch, cwd) {
  const r = await exec("git", ["ls-tree", "-z", `refs/heads/${branch}`, "--", path ? `${path}/` : "."], { cwd });
  if (r.code !== 0) throw new Error(r.stderr || "Cannot list this branch");
  return r.stdout.split("\0").filter(Boolean).slice(0, PER_FOLDER + 1).map(line => {
    const tab = line.indexOf("\t"), name = line.slice(tab + 1);
    return { name: name.slice(name.lastIndexOf("/") + 1), dir: line.slice(0, tab).split(" ")[1] === "tree" };
  });
}

// The icons this folder ships, each with the extensions it stands for. Types the design has no
// icon for borrow the closest one: other code takes html's brackets, the rest takes plain text.
const ICONS = Object.fromEntries(Object.entries({
  rs: "rs", ts: "ts tsx mts cts", js: "js jsx mjs cjs", json: "json jsonc json5", md: "md mdx",
  css: "css scss sass less", sh: "sh bash zsh fish ps1", toml: "toml yaml yml ini cfg conf env",
  html: "html htm xml vue svelte astro c cc cpp cs go h hpp java kt lua php py rb sql swift zig",
  lock: "lock lockb", git: "gitignore gitattributes gitmodules gitkeep", svg: "svg",
  img: "png jpg jpeg gif webp bmp ico icns tif tiff avif", pdf: "pdf",
}).flatMap(([icon, exts]) => exts.split(" ").map(ext => [ext, icon])));
// Lock files whose extension says something else.
const LOCKS = new Set(["package-lock.json", "pnpm-lock.yaml", "go.sum"]);

// The icon for a tree row.
function icon(entry, open) {
  if (entry.dir) return open ? "folder-open" : "folder";
  const name = entry.name.toLowerCase();
  if (LOCKS.has(name)) return "lock";
  const ext = name.includes(".") ? name.split(".").pop() : "";
  return Object.hasOwn(ICONS, ext) ? ICONS[ext] : "file";
}

const byteLength = text => encodeURIComponent(text).replace(/%[0-9A-F]{2}/gi, "x").length;

function fileLineRange(value, text, startLine, endLine) {
  const lines = value.split("\n");
  const first = Math.max(0, startLine - 1);
  const prefix = lines.slice(0, first).join("\n") + (first ? "\n" : "");
  return [byteLength(prefix), byteLength(prefix) + byteLength(text)];
}

function addFileComment(path, text, start, end) {
  addPaneComment({ kind: "file", value: path }, { kind: "text", start, end, quote: text }, "");
}

/** @typedef {{kind: "file" | "dir", path: string, on?: string | null, canvas?: boolean, fixedName?: boolean}} TreeTarget */
/** @type {ReadonlyArray<{id: string, label: string, when: (target: TreeTarget, clip: unknown) => boolean} | null>} */
const TREE_ACTIONS = [
  { id: "copy-path", label: "Copy path", when: () => true },
  { id: "copy-relative", label: "Copy relative path", when: () => true },
  null,
  { id: "copy", label: "Copy", when: () => true },
  { id: "cut", label: "Cut", when: () => true },
  { id: "paste", label: "Paste", when: (_t, clip) => Boolean(clip) },
  null,
  { id: "new-file", label: "New file", when: t => t.kind === "dir" },
  { id: "new-folder", label: "New folder", when: t => t.kind === "dir" },
  { id: "rename", label: "Rename", when: t => !t.fixedName },
  { id: "trash", label: "Move to Trash", when: () => true },
  { id: "collapse", label: "Collapse folders", when: t => t.kind === "dir" },
  null,
  { id: "reveal", label: "Reveal in Finder", when: () => true },
  { id: "terminal", label: "Open terminal here", when: () => true },
  { id: "browser", label: "Open in Canopy browser", when: t => t.canvas && t.kind === "file" },
  { id: "preview", label: "Open in Preview", when: t => t.kind === "file" && /\.(pdf|png|jpe?g|gif|webp)$/i.test(t.path) },
];

export function menuItems(target, clip, platform) {
  return TREE_ACTIONS.flatMap(action => {
    if (!action) return target.on ? [] : [null];
    const { id, label, when } = action;
    if ((target.on && id !== "copy-path" && id !== "copy-relative") || ((id === "preview" || id === "browser") && platform !== "macos") || !when(target, clip)) return [];
    return [{ id, label: id === "reveal" && platform !== "macos" ? "Show in folder" : label }];
  });
}

export function parseFilter(text) {
  return text.startsWith("?") ? { kind: "content", query: text.slice(1).trim() } : { kind: "name", query: text };
}

function matchesFile(entry, filter) {
  return entry.dir || !filter || entry.name.toLowerCase().includes(filter.toLowerCase());
}

async function directory(path, on) {
  const windowsDirectory = async () => {
    // Windows PowerShell otherwise uses the console code page; exec decodes UTF-8.
    // Links keep directory attributes even when dangling; check their target.
    // Other reparse points (OneDrive's folders) have no LinkType and are folders.
    // PowerShell reads curly single quotes as quotes too, so they're doubled like '.
    const r = await exec("powershell", ["-NoProfile", "-Command", "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); & { param($p) @(Get-ChildItem -LiteralPath $p -Force -ErrorAction Stop | Where-Object Name -ne '.git' | Select-Object -First 501 | ForEach-Object { @{ name=$_.Name; dir=($_.PSIsContainer -and (-not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -or -not $_.LinkType -or ($_.Target -and [IO.Directory]::Exists(([IO.Path]::Combine([IO.Path]::GetDirectoryName($_.FullName), $_.Target[0])))))) } }) | ConvertTo-Json -Compress } '" + path.replace(/['‘’‚‛]/g, "$&$&") + "'"], { on });
    if (r.code !== 0) throw new Error(r.stderr || "Cannot list this folder");
    const result = JSON.parse(r.stdout || "[]");
    return Array.isArray(result) ? result : [result];
  };
  if (!on && window()?.platform === "windows") return windowsDirectory();
  const script = 'n=0; for p in "$1"/* "$1"/.[!.]* "$1"/..?*; do [ -e "$p" ] || [ -L "$p" ] || continue; name=${p##*/}; [ "$name" = .git ] && continue; if [ -d "$p" ]; then kind=d; else kind=f; fi; printf "%s\\0%s\\0" "$kind" "$name"; n=$((n+1)); [ "$n" -gt 500 ] && break; done; test -d "$1"';
  let r;
  try { r = await exec("sh", ["-c", script, "files", path], { on }); }
  catch (e) {
    if (on && String(e).includes("cannot start sh: program not found")) return windowsDirectory();
    throw e;
  }
  if (r.code !== 0) throw new Error(r.stderr || "Cannot list this folder");
  const fields = r.stdout.split("\0"), out = [];
  for (let i = 0; i + 1 < fields.length; i += 2) out.push({ name: fields[i + 1], dir: fields[i] === "d" });
  return out;
}

const BRANCH_ROW = 27, BRANCH_ROWS = 8, BRANCH_FADE = 14;

// Exact matches lead, followed by prefixes and other substrings.
export function matchingBranches(branches, query) {
  const literal = query.trim(), q = literal.toLowerCase();
  const score = name => {
    if (name === literal) return 0;
    const folded = name.toLowerCase();
    return folded === q ? 1 : folded.startsWith(q) ? 2 : folded.includes(q) ? 3 : 4;
  };
  return branches.map(name => ({ name, score: score(name) }))
    .filter(row => row.score < 4).sort((a, b) => a.score - b.score).map(row => row.name);
}

export default class Files extends View {
  initBranches(cx) {
    const { root, branch } = props();
    this.branchInput = InputState.new({ placeholder: "Search branches" });
    this.branchScroll = ScrollHandle.new();
    this.branches = [];
    this.branchRows = [];
    this.branchIndex = 0;
    this.branchInput.on("change", (_e, cx) => {
      this.branchRows = matchingBranches(this.branches, this.branchInput.value());
      this.branchIndex = 0;
      this.branchScroll.scroll_to_item(0);
      cx.notify();
    });
    this.branchInput.on("submit", () => this.selectBranch(this.branchRows[this.branchIndex]));
    this.branchInput.focus();
    cx.spawn(async cx => {
      try {
        const result = await exec("git", ["for-each-ref", "--sort=refname", "--format=%(refname:strip=2)", "refs/heads/"], { cwd: root });
        if (result.code !== 0) throw new Error(result.stderr.trim() || "Git could not list branches");
        this.branches = result.stdout.split("\n").filter(Boolean);
        this.branchRows = matchingBranches(this.branches, this.branchInput.value());
        this.branchIndex = this.branchInput.value().trim() ? 0 : Math.max(0, this.branchRows.indexOf(branch));
        this.branchScroll.scroll_to_item(this.branchIndex);
      } catch (e) {
        this.branchError = String(e);
        notify({ title: "Couldn't list branches", body: this.branchError, level: "error" });
      }
      this.branchesLoaded = true;
      cx.notify();
    });
  }

  // Shows the branch in this tree only, read-only; the checkout and its panes stay as they are.
  // Picking the checked-out branch goes back to the working tree.
  selectBranch(branch) {
    if (!this.branches.includes(branch)) return;
    const { overlay, root, branch: current, tree } = props();
    closeOverlay(overlay);
    run("files.view_branch", { root, tree, branch: branch === current ? null : branch });
  }

  branchMenu(t) {
    return v_flex().id("branch-menu").w_full().p(6).gap(4).bg(t.popover).text_color(t.foreground)
      .on_key_down((e, cx) => {
        if (e.key === "escape") closeOverlay(props().overlay);
        else if (this.branchRows.length && (e.key === "up" || e.key === "down")) {
          this.branchIndex = Math.max(0, Math.min(this.branchRows.length - 1, this.branchIndex + (e.key === "up" ? -1 : 1)));
          this.branchScroll.scroll_to_item(this.branchIndex);
          cx.notify();
        } else return;
        cx.stop_propagation();
      })
      .child(Input.new(this.branchInput).w_full().h(30).px(8).gap(6).rounded(ui.size.radiusSm).border_1().border_color(t.border)
        .text_size(12).text_color(t.foreground)
        .child(svg("mods/files/search.svg").size(13).flex_none().text_color(t.dim)))
      .child(this.branchList(t));
  }

  // A popup is as tall as its content, and a scroll area has no content height of its
  // own, so the list gets an explicit one: its rows, up to BRANCH_ROWS of them.
  branchList(t) {
    const rows = this.branchRows, overflows = rows.length > BRANCH_ROWS;
    // When it scrolls, padding as tall as a fade keeps the rows at rest clear of it.
    const pad = overflows ? BRANCH_FADE : 4;
    const height = rows.length ? Math.min(rows.length, BRANCH_ROWS) * BRANCH_ROW + 2 * pad : 36;
    // Edge fades say there is more above or below; they never take clicks. Mods can't
    // give a div a gradient, so each is 2px strips of the popover color, fading inward.
    const steps = BRANCH_FADE / 2;
    const fade = (top) => v_flex().absolute().left_0().right_0().h(BRANCH_FADE).when(top, el => el.top_0()).when(!top, el => el.bottom_0())
      .children(Array.from({ length: steps }, (_, i) => div().h(2).flex_none().bg(t.popover)
        .opacity(((top ? steps - i : i + 1) / steps) ** 1.5)));
    return div().relative().w_full().h(height).flex_none()
      .child(v_flex().id("branch-list").absolute().inset_0().py(pad).overflow_y_scroll().track_scroll(this.branchScroll)
        .when(!rows.length, el => el.child(div().px(8).py(6).text_size(12).text_color(t.dim)
          .child(this.branchError ? "Couldn't list branches" : this.branchesLoaded ? "No matching branches" : "Loading branches")))
        .children(rows.map((name, i) => h_flex().id(`branch-${name}`).h(BRANCH_ROW).flex_none().px(8).gap(8)
          .items_center().cursor_pointer().rounded(ui.size.radiusSm).text_size(12)
          .when(i === this.branchIndex, el => el.bg(t.raised)).hover(el => el.bg(t.hover))
          .on_click(() => this.selectBranch(name))
          .child(div().flex_1().min_w(0).truncate().child(name))
          .when(name === props().branch, el => el.child(div().text_color(t.accent).child("Checked out")))
          .when(name === props().viewing, el => el.child(div().text_color(t.dim).child("Viewing"))))))
      .when(overflows, el => el.child(fade(true)).child(fade(false)))
      .child(Scrollbar.vertical("branch-list").absolute().inset_0());
  }

  init(_props, cx) {
    if (props()?.canvas === "branches") return this.initBranches(cx);
    this.filter = parseFilter("");
    this.treeId = Math.random().toString(36);
    this.input = InputState.new({ placeholder: "Filter, or ? to search in files" });
    this.input.on("change", (_e, cx) => {
      this.filter = parseFilter(this.input.value());
      this.search(cx);
      cx.notify();
    });
    cx.spawn(async cx => {
      while (true) {
        const message = await nextCommand();
        try {
          // A command with arguments arrives as `{"name","args"}` JSON, without them as its name.
          const { name, args = {} } = message.startsWith("{") ? JSON.parse(message) : { name: message };
          if (name === "selected" && args.path !== this.selected) {
            this.selected = args.path;
            cx.notify();
          } else if (name === "collapse_all" && (!args?.treeId || args.treeId === this.treeId)) {
            this.collapse(cx);
          } else if (name === "search") {
            // The column's Search files button: shows the filter, or puts it away.
            this.searching_tree = !this.searching_tree;
            if (this.searching_tree) this.input.focus();
            else this.closeSearch(cx);
            cx.notify();
          } else if (name === "tree_action" && args.treeId === this.treeId && args.context === this.context?.key && this.current(this.context)) {
            this.treeAction(args, cx);
          } else if (name === "preview_changed" && !this.on && props()?.canvas === "viewer" &&
              args.path.replaceAll("\\", "/") === `${this.root}/${this.file}`.replaceAll("\\", "/")) {
            this.reloadPreview(cx);
          } else if (name === "view_branch" && args.tree === this.treeId && args.root === this.repo) {
            this.viewBranch = args.branch;
            this.entries = new Map(); this.all = null; this.dirs = null; this.marks = {};
            this.refreshAfterBranch = this.loading;
            this.refresh(cx);
            if (this.filter.kind === "content") this.search(cx);
            cx.notify();
          } else if (name === "branch_changed" && !this.on) {
            const root = args.root.replaceAll("\\", "/");
            const here = this.root?.replaceAll("\\", "/");
            if (this.repo === args.root || here === root || here?.startsWith(root + "/") || args.paths?.includes(`${this.root}/${this.file}`)) {
              if (props()?.canvas === "viewer") {
                this.reloadPreview(cx);
              } else {
                this.refreshAfterBranch = this.loading;
                this.refresh(cx);
                if (this.filter.kind === "content") this.search(cx);
              }
            }
          } else if (name === "file_changed" && !this.on && props()?.canvas !== "viewer") {
            const clip = shared("files.clipboard");
            if (args.moved && clip?.op === "cut" && clip.paths.includes(args.moved)) {
              const paths = clip.paths.filter(path => path !== args.moved);
              setShared("files.clipboard", paths.length ? { ...clip, paths } : null);
            }
            this.refresh(cx);
          }
        } catch (e) {
          notify({ title: "File action failed", body: String(e), level: "error" });
        }
      }
    });
    this.saved = new Map();
    this.entries = new Map(); this.folders = new Set(); this.pending = new Set(); this.marks = {};
    this.timer = cx.timer;
    this.refresh(cx);
  }

  // Refreshes on every change under the folder, and under its Git directory when that is elsewhere
  // (a worktree's), so a quiet folder costs nothing. At most one refresh a second while files keep changing.
  watch(root, gitDir, cx) {
    if (this.on || this.watched?.root === root) return;
    const watched = this.watched = { root }, context = this.context;
    for (const folder of gitDir && !gitDir.startsWith(`${root}/`) ? [root, gitDir] : [root]) cx.spawn(async cx => {
      try {
        while (this.watched === watched) {
          await watchFolder(folder);
          if (this.watched !== watched) return;
          if (this.current(context)) {
            this.refreshAfterBranch = this.loading;
            this.refresh(cx);
            if (this.file && !props()?.editing) this.show(this.file, cx);
          }
          await new Promise(done => this.timer.after(1000, () => done()));
        }
      } catch { if (this.watched === watched) { this.watched = null; this.retry(); } }
    });
  }

  // Nothing tells of changes on another machine or in a folder that cannot be watched: look again
  // in a while.
  retry() {
    if (this.watched || this.retrying) return;
    this.retrying = this.timer.after(10000, cx => { this.retrying = null; this.refresh(cx); });
  }

  current(context) {
    return this.context === context && key() === context.key;
  }

  // The branch this tree shows instead of the working tree, or null.
  viewing() {
    return this.viewBranch && this.viewBranch !== this.branch ? this.viewBranch : null;
  }

  async loadFolder(path, context) {
    const { on, cwd: root } = context;
    const viewing = this.viewing();
    const entries = viewing ? await branchDirectory(path, viewing, root) : await directory(path ? `${root}/${path}` : root, on);
    if (!this.current(context) || (path && !this.folders.has(path))) return;
    const used = [...this.entries.entries()].filter(([p]) => p !== path).reduce((n, [, e]) => n + e.length, 0);
    this.entries.set(path, entries.slice(0, Math.max(0, Math.min(PER_FOLDER, TOTAL - used))).sort((a, b) => Number(b.dir) - Number(a.dir) || a.name.localeCompare(b.name)));
    if (entries.length > PER_FOLDER || used + entries.length > TOTAL) this.limited = true;
  }

  refresh(cx) {
    const { cwd, on } = location(), next = key();
    if (next !== this.context?.key) {
      if (this.context) this.saved.set(this.context.key, { folders: this.folders, file: this.file });
      const saved = this.saved.get(next);
      this.context = { key: next, cwd, on }; this.root = cwd; this.on = on; this.entries = new Map(); this.folders = new Set(saved?.folders);
      this.pending = new Set(); this.marks = {}; this.changes = []; this.all = null; this.show(null); this.watched = null; this.error = null; this.limited = false;
      this.loading = false; this.refreshAfterBranch = false; this.repo = null; this.branch = null; this.viewBranch = null; this.dirs = null;
      if (props()?.file || saved?.file) this.show(props()?.file || saved.file, cx);
    }
    // The column's Changes segment shows this count.
    if (!cwd && props()?.canvas === "tree") setShared("files.changed", 0);
    if (!cwd || this.loading || props()?.canvas === "viewer") {
      return;
    }
    const context = this.context;
    this.loading = true;
    this.limited = false;
    cx.spawn(async cx => {
      try {
        const top = await exec("git", ["rev-parse", "--show-toplevel", "--absolute-git-dir"], { cwd, on }).catch(() => null);
        const [repo = null, gitDir = null] = top?.code === 0 ? top.stdout.trimEnd().split(/\r?\n/) : [];
        const ref = repo && !on ? await exec("git", ["symbolic-ref", "--quiet", "HEAD"], { cwd }).catch(() => null) : null;
        if (!this.current(context)) return;
        this.repo = on ? null : repo;
        this.branch = ref?.code === 0 ? ref.stdout.trimEnd().replace(/^refs\/heads\//, "") : null;
        cx.notify();
        await this.loadFolder("", context);
        for (const path of this.folders) {
          if (!this.current(context)) return;
          const cut = path.lastIndexOf("/");
          const parent = cut < 0 ? "" : path.slice(0, cut);
          const name = path.slice(cut + 1);
          if (!this.entries.get(parent)?.some(entry => entry.dir && entry.name === name)) {
            this.folders.delete(path);
            this.entries.delete(path);
            continue;
          }
          await this.loadFolder(path, context);
        }
        const marks = {}, changes = [], viewing = this.viewing();
        if (repo && !viewing) {
          // Writes nothing under .git (index lock, fsmonitor cookie): the folder watch would refresh again.
          // Status runs the repository's filters unless they are off: without that, no marks.
          const off = await filtersOff(cwd, on).catch(() => null);
          const status = off && await exec("git", [...READ, ...off, "status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=all", IGNORE], { cwd, on }).catch(() => null);
          // Line counts for the column's Changes list and totals. A repository without a commit has
          // no HEAD to compare with, only its index. Untracked files have no count here.
          let numstat = null;
          if (status?.code === 0 && status.stdout && props()?.canvas === "tree") for (const against of ["HEAD", "--cached"]) {
            numstat = await exec("git", [...READ, ...off, "diff", against, "--numstat", "-z", "--no-renames", IGNORE], { cwd, on }).catch(() => null);
            if (numstat?.code === 0) break;
          }
          const lines = lineCounts(numstat?.code === 0 ? numstat.stdout : "");
          if (status?.code === 0) for (const entry of status.stdout.split("\0").filter(Boolean).slice(0, TOTAL)) {
            const xy = entry.slice(0, 2), path = entry.slice(3);
            const mark = xy === "??" || xy.includes("A") ? "A" : xy.includes("U") ? "U" : xy.includes("D") ? "D" : "M";
            marks[`${repo}/${path}`] = mark;
            changes.push({ path, mark, ...(lines.get(path) ?? { add: 0, del: 0 }) });
          }
        }
        // Search covers every file, not just loaded folders; git lists them fast and honors .gitignore.
        const listed = top?.code !== 0 ? null : viewing
          ? await exec("git", ["ls-tree", "-r", "-z", "--name-only", `refs/heads/${viewing}`, "--", "."], { cwd }).catch(() => null)
          : await exec("git", [...READ, "ls-files", "-z", "--cached", "--others", "--exclude-standard"], { cwd, on }).catch(() => null);
        if (!this.current(context)) return;
        this.all = listed?.code === 0 ? listed.stdout.split("\0").filter(Boolean) : null;
        this.dirs = this.all && foldersOf(this.all); this.ranked = null;
        this.marks = marks; this.changes = changes; this.error = null; this.watch(cwd, gitDir, cx);
        if (props()?.canvas === "tree") setShared("files.changed", changes.length);
      } catch (e) { if (this.current(context)) this.error = String(e); }
      finally {
        if (this.context === context) {
          this.loading = false;
          this.retry();
          if (this.refreshAfterBranch) { this.refreshAfterBranch = false; this.refresh(cx); }
        }
        cx.notify();
      }
    });
  }

  toggle(path, cx) {
    if (this.folders.has(path)) {
      for (const folder of [...this.folders]) if (folder === path || folder.startsWith(path + "/")) {
        this.folders.delete(folder);
        this.entries.delete(folder);
      }
    } else {
      this.folders.add(path);
      if (!this.entries.has(path) && !this.pending.has(path)) {
        const context = this.context;
        this.pending.add(path);
        cx.spawn(async cx => {
          try { await this.loadFolder(path, context); }
          catch (e) { if (this.current(context)) this.error = String(e); }
          finally { if (this.context === context) this.pending.delete(path); cx.notify(); }
        });
      }
    }
    cx.notify();
  }

  // A folder found by search: clear the filter and open the tree down to it.
  reveal(path, cx) {
    this.input.set_value("");
    this.filter = parseFilter("");
    const parts = path.split("/");
    for (let i = 1; i <= parts.length; i++) {
      const folder = parts.slice(0, i).join("/");
      if (!this.folders.has(folder)) this.toggle(folder, cx);
    }
    this.selected = `${this.root}/${path}`;
    cx.notify();
  }

  reloadPreview(cx) {
    if (!this.file || this.saving || (this.code && this.code.value() !== this.original)) return;
    const code = this.code;
    if (!code) { this.show(this.file, cx); return; }
    const load = this.fileLoad, context = this.context, path = this.file, root = this.root;
    const reload = this.previewReload = {};
    cx.spawn(async cx => {
      try {
        const text = await readTextFile(`${root}/${path}`);
        if (text === null || text.includes("\0") || this.previewReload !== reload || this.fileLoad !== load || !this.current(context)
            || this.code !== code || this.saving || code.value() !== this.original || text === this.original) return;
        this.original = text;
        code.set_value(text, true);
        this.reportDirty();
        cx.notify();
        const marks = await fileMarks(path, text, { cwd: root });
        if (this.code === code && this.original === text) code.set_line_marks(marks);
      } catch {
        // Keep the last good editor state while an external save is incomplete.
      }
    });
  }

  show(path, cx) {
    this.saveTimer?.cancel(); this.saveTimer = null;
    this.saveError = null;
    this.planFinish = null;
    const load = this.fileLoad = {};
    this.code?.release(); this.code = null; this.file = path; this.fileError = null; this.reportedDirty = undefined;
    if (!path || !cx) return;
    const context = this.context, root = this.root, on = this.on;
    cx.spawn(async cx => {
      try {
        const text = await readTextFile(`${root}/${path}`, { on });
        if (this.fileLoad !== load || !this.current(context)) return;
        if (text === null) { this.fileError = "File deleted"; return; }
        if (text.includes("\0")) { this.fileError = "Can't preview"; return; }
        const t = theme(), ext = path.includes(".") ? path.split(".").pop() : "txt";
        this.original = text;
        this.conflict = false;
        const viewer = props()?.canvas === "viewer";
        const code = this.code = EditorState.new({ language: LANG[ext] ?? ext, readonly: !props()?.editing,
          value: !props()?.editing && text.length > 400000 ? text.slice(0, 400000) + "\n… (file truncated)" : text,
          font_family: settings().font_family, font_size: 12,
          ...(viewer ? { soft_wrap: true, active_line: true, mark_colors: { added: t.ansi2, modified: t.ansi4, removed: t.ansi1 } } : {}),
          syntax: Object.fromEntries(["keyword", "string", "comment", "function", "type", "number", "constant"].map(k => [k, t[`syntax-${k}`]])) });
        code.on("change", (_e, cx) => {
          this.reportDirty();
          this.saveTimer?.cancel();
          this.saveTimer = null;
          this.queuedSave = null;
          if (viewer && props()?.editing && autoSave() && !this.conflict && (this.saving || code.value() !== this.original)) {
            this.saveTimer = cx.timer.after(1000, cx => {
              this.saveTimer = null;
              if (this.code === code && props()?.editing && autoSave() && !this.conflict) this.save(false, cx);
            });
          }
          cx.notify();
        });
        this.reportDirty();
        if (viewer) {
          code.on("gutter_quote", e => {
            const text = code.value().split("\n").slice(e.start - 1, e.end).join("\n");
            const range = fileLineRange(code.value(), text, e.start, e.end);
            addFileComment(`${root}/${path}`, text, ...range);
          });
          cx.notify();
          const marks = await fileMarks(path, text, { cwd: root, on });
          if (this.code === code && this.original === text) code.set_line_marks(marks);
        }
      } catch { if (this.fileLoad === load && this.current(context)) this.fileError = "Cannot preview this file (binary, too large, or unreadable)"; }
      finally { cx.notify(); }
    });
  }

  // Only transitions reach the native strip, never a timer or the file contents.
  reportDirty() {
    if (props()?.canvas !== "viewer" || !props()?.editing || !this.code) return;
    const dirty = Boolean(this.saving) || this.code.value() !== this.original;
    if (dirty === this.reportedDirty) return;
    this.reportedDirty = dirty;
    run("panel.editor", { path: `${this.root}/${this.file}`, pane: props()?.pane ?? undefined, dirty });
  }

  finishPlanEdit(cx) {
    if (!this.code || (!props()?.plan_source && props()?.plan_edit == null)) return;
    this.planFinish = { code: this.code, id: props().plan_edit };
    this.save(true, cx);
    this.finishSavedPlan();
  }

  finishSavedPlan() {
    const pending = this.planFinish;
    if (!pending || this.saving) return;
    if (pending.code !== this.code || pending.id !== props()?.plan_edit || this.conflict) {
      this.planFinish = null;
    } else if (this.code.value() === this.original) {
      this.planFinish = null;
      run("panel.editor", { path: `${this.root}/${this.file}`, done: true, ...(pending.id == null ? {} : { plan_edit: pending.id }) });
    }
  }

  save(manual, cx) {
    const code = this.code;
    if (!code || !props()?.editing) return;
    this.saveTimer?.cancel();
    this.saveTimer = null;
    if (this.saving) {
      this.queuedSave = { code, manual };
      return;
    }
    const text = code.value();
    if (text === this.original) return;
    const { root, file, on } = this;
    const pane = props()?.pane;
    const path = `${root}/${file}`;
    this.saving = true; this.saveError = null; cx.notify();
    cx.spawn(async cx => {
      try {
        await writeTextFile(path, text, this.original);
        if (this.code !== code) return;
        this.original = text;
        this.conflict = false;
        cx.spawn(async () => {
          const marks = await fileMarks(file, text, { cwd: root, on });
          if (this.code === code && this.original === text) code.set_line_marks(marks);
        });
      } catch (e) {
        // One toast per failure: auto save waits for a manual save or a reload, or every pause would toast again.
        if (this.code === code) {
          this.saveError = String(e);
          this.conflict = true;
        }
        notify({ title: `Could not save ${file.split("/").pop()}`, body: String(e), level: "error",
          action: pane ? { name: "pane.focus", args: { pane } } : { name: "preview.open", args: { path } } });
      } finally {
        this.saving = false;
        this.reportDirty();
        const queued = this.queuedSave;
        this.queuedSave = null;
        if (queued && queued.code === this.code && (queued.manual || (autoSave() && !this.conflict))) this.save(queued.manual, cx);
        this.finishSavedPlan();
        cx.notify();
      }
    });
  }

  collapse(cx) {
    this.folders.clear();
    for (const path of this.entries.keys()) if (path) this.entries.delete(path);
    cx.notify();
  }

  closeSearch(cx) {
    this.searching_tree = false;
    this.input.set_value("");
    this.filter = parseFilter("");
    this.search(cx);
    cx.notify();
  }

  treeAction({ id, path, kind, name }, cx) {
    const prefix = `${this.root}/`;
    if (typeof path !== "string" || !path.startsWith(prefix) || !["file", "dir"].includes(kind)) {
      throw new Error("Select a file or folder in this tree");
    }
    const relative = path.slice(prefix.length);
    if (id === "copy-path" || id === "copy-relative") {
      const text = id === "copy-path" ? path : relative;
      cx.write_to_clipboard(text);
      notify({ title: "Path copied", body: text, level: "success" });
      return;
    }
    if (id === "collapse") return this.collapse(cx);
    if (this.on) return;
    const clip = shared("files.clipboard");
    const leaf = path.split("/").at(-1);
    const parent = path.slice(0, -leaf.length);
    const folder = kind === "dir" ? path : parent;
    if (id === "copy" || id === "cut") {
      setShared("files.clipboard", { op: id, paths: [path] });
    } else if (id === "paste" && clip) {
      for (const from of clip.paths) run(clip.op === "cut" ? "file.move" : "file.copy", { from, into: folder });
    } else if (id === "new-file" || id === "new-folder" || id === "rename") {
      if (name === undefined) {
        openOverlay({ mod: "prompt", kind: "dialog", width: 380, props: {
          title: id === "rename" ? "Rename" : id === "new-file" ? "New file" : "New folder",
          value: id === "rename" ? leaf : "",
          command: { name: "files.tree_action", args: { id, path, kind, treeId: this.treeId, context: this.context.key } },
        } });
        return;
      }
      if (!name.trim() || name === "." || name === ".." || /[\/\\\0]/.test(name) || (window()?.platform === "windows" && name.includes(":"))) {
        notify({ title: "Enter a file or folder name", level: "error" });
        return;
      }
      if (id === "rename" && name !== leaf) run("file.rename", { from: path, to: parent + name });
      if (id !== "rename") run(id === "new-file" ? "file.new" : "file.mkdir", { path: folder + "/" + name });
    } else if (id === "trash") {
      openOverlay({ mod: "confirm", kind: "dialog", width: 380, props: {
        title: `Move ${leaf} to the Trash?`, accept: "Move to Trash", destructive: true,
        command: { name: "file.trash", args: { path } },
      } });
    } else if (id === "reveal") run("file.reveal", { path });
    else if (id === "terminal") run("terminal.open", { folder });
    else if (id === "browser") run("canvas.pane_new", { kind: "browser", url: path });
    else if (id === "preview") run("preview.external", { path });
  }

  search(cx) {
    const request = this.searchRequest = {};
    this.searchTimer?.cancel();
    const filter = this.filter, context = this.searchContext = this.context;
    this.hits = [];
    this.searching = filter.kind === "content" && filter.query.length >= 2 && Boolean(context?.cwd);
    if (!this.searching) return;
    this.searchTimer = cx.timer.after(300, cx => cx.spawn(async cx => {
      const current = () => this.searchRequest === request && this.filter === filter && this.current(context);
      if (!current()) return;
      const { cwd, on } = context;
      try {
        const top = await exec("git", ["rev-parse", "--is-inside-work-tree"], { cwd, on }).catch(() => null);
        if (!current()) return;
        const git = top?.code === 0 && top.stdout.trim() === "true";
        const options = ["--max-count=5", "-e", filter.query];
        // A branch view searches that branch; Git then prefixes each path with `<ref>:`.
        const ref = this.viewing() ? `refs/heads/${this.viewing()}` : null;
        const result = git
          ? await exec("git", ["-c", "core.fsmonitor=false", "grep", "-nzIF", ...options, ...(ref ? [ref] : []), "--", "."], { cwd, on })
          : await exec("grep", ["-rHnIF", "--null", ...options, "."], { cwd, on });
        if (!current()) return;
        if (result.code !== 0 && result.code !== 1) throw new Error(result.stderr || "Cannot search files");
        const pattern = git ? /([^\0]+)\0(\d+)\0([^\n]*)\n?/g : /([^\0]+)\0(\d+):([^\n]*)\n?/g;
        for (const [, path, line, text] of result.stdout.matchAll(pattern)) {
          this.hits.push({ path: (ref && path.startsWith(`${ref}:`) ? path.slice(ref.length + 1) : path).replace(/^\.\//, ""), line, text: text.trim() });
          if (this.hits.length === HITS) break;
        }
      } catch (e) {
        if (current()) notify({ title: "File search failed", body: String(e), level: "error" });
      } finally {
        if (current()) { this.searching = false; cx.notify(); }
      }
    }));
  }

  rows(prefix, depth, out, t) {
    if (out.length >= TOTAL || depth > 40) return out;
    if (this.filter.kind === "content") {
      if (this.searchContext !== this.context) return out;
      if (!this.hits.length) out.push(div().p(8).text_size(12).text_color(t.dim).child(this.searching ? "Searching" : "No matches"));
      for (const { path, line, text } of this.hits) {
        out.push(this.row(path, { name: path, dir: false }, 0, t, `${line}  ${text}`, line));
      }
      return out;
    }
    if (this.filter.query && this.all && !depth) {
      // Outside git there is no full list: the tree filter below applies to loaded folders.
      if (this.ranked?.query !== this.filter.query || this.ranked.all !== this.all) {
        this.ranked = { query: this.filter.query, all: this.all, hits: rankPaths(this.all, this.dirs, this.filter.query, HITS + 1) };
      }
      for (const { path, dir } of this.ranked.hits) {
        if (out.length >= HITS) { out.push(div().p(8).text_size(11).text_color(t.dim).child(`First ${HITS} matches; type more to narrow`)); break; }
        const cut = path.lastIndexOf("/");
        out.push(this.row(path, { name: path.slice(cut + 1), dir }, 0, t, cut > 0 ? path.slice(0, cut) : "", undefined, true));
      }
      return out;
    }
    for (const entry of this.entries.get(prefix) ?? []) {
      if (out.length >= TOTAL) break;
      if (!matchesFile(entry, this.filter.query)) continue;
      const path = prefix ? `${prefix}/${entry.name}` : entry.name;
      out.push(this.row(path, entry, depth, t, ""));
      if (entry.dir && this.folders.has(path)) this.rows(path, depth + 1, out, t);
    }
    return out;
  }

  // One tree or search row; `hint` is the dimmed folder shown beside a search hit.
  row(path, entry, depth, t, hint, line, hit) {
    const open = this.folders.has(path), mark = this.marks[`${this.root}/${path}`];
    const viewing = this.viewing();
    const filePath = `${this.root}/${path}`;
    const kind = entry.dir ? "dir" : "file";
    const on = this.file === path || this.selected === filePath;
    const tone = on || mark ? t.foreground : t.muted;
    return h_flex().id(`file-${path}${line ? `:${line}` : ""}`).h(30).mb(1).flex_none().pl(6 + depth * 14).pr(8).gap(7).items_center().rounded(8).cursor_pointer()
      .text_color(tone).when(on, el => el.bg(t.selected)).when(!on, el => el.hover(s => s.bg(t.hover)))
      .on_mouse_down("right", (_e, cx) => {
        // A branch view is read-only: only the copy actions, as on another machine.
        const actions = menuItems({ kind, path: filePath, on: this.on || (viewing ? "branch" : null), canvas: Boolean(props()?.canvas), fixedName: filePath === `${appHome()}/config.toml` }, shared("files.clipboard"), window()?.platform)
          .map(item => item ? [item.label, "files.tree_action", { id: item.id, path: filePath, kind, treeId: this.treeId, context: this.context.key }] : ["", null, { label: true }]);
        cx.stop_propagation();
        openMenu({ tab: "primary", target: { items: actions } });
      })
      .on_click((_e, cx) => {
        if (entry.dir) return hit ? this.reveal(path, cx) : this.toggle(path, cx);
        if (viewing) { this.selected = filePath; run("files.branch_open", { root: this.root, branch: viewing, path }); return cx.notify(); }
        if (props()?.canvas && !this.on) { this.selected = filePath; run("preview.open", { path: filePath }); return cx.notify(); }
        this.show(path, cx);
      })
      .child(entry.dir ? svg(`mods/files/chevron-${open ? "down" : "right"}.svg`).size(12).flex_none().text_color(t.dim) : div().w(12).flex_none())
      .child(svg(`mods/files/${icon(entry, open)}.svg`).size(16).flex_none().text_color(tone))
      .child(Name(entry.name, on).min_w(0))
      .child(div().flex_1().min_w(0).truncate().text_color(t.dim).child(hint))
      .when(Boolean(mark), el => el.child(div().flex_none().text_color(t.dim).child(mark)));
  }

  // One row of the Changes segment. A file that is gone cannot be opened.
  changeRow({ path, mark, add, del }, t) {
    const cut = path.lastIndexOf("/"), name = path.slice(cut + 1), filePath = `${this.repo}/${path}`;
    const on = this.selected === filePath;
    return h_flex().id(`change-${path}`).h(30).mb(1).flex_none().px(8).gap(7).items_center().rounded(8)
      .text_color(on ? t.foreground : t.muted).when(on, el => el.bg(t.selected))
      .when(mark !== "D", el => el.cursor_pointer().when(!on, r => r.hover(s => s.bg(t.hover)))
        .on_click((_e, cx) => { this.selected = filePath; run("preview.open", { path: filePath }); cx.notify(); }))
      .child(svg(`mods/files/${icon({ name }, false)}.svg`).size(16).flex_none().text_color(on ? t.foreground : t.muted))
      .child(Name(name, on).min_w(0))
      .child(div().flex_1().min_w(0).truncate().text_color(t.dim).child(cut < 0 ? "" : path.slice(0, cut)))
      .child(add || del ? this.counts(add, del, t) : div().flex_none().text_color(t.dim).child(mark));
  }

  counts(add, del, t) {
    return h_flex().flex_none().gap(3)
      .child(div().text_color(t.added).child(`+${add}`))
      .child(div().text_color(t.removed).child(`-${del}`));
  }

  changeList(t) {
    const none = this.error || (this.loading && !this.changes?.length ? "Loading changes" : !this.repo ? "Not a git repository" : "No uncommitted changes");
    return v_flex().id("canvas-changes").flex_1().min_h(0).overflow_y_scrollbar().px(8).pb(12)
      .children((this.changes ?? []).slice(0, 1000).map(change => this.changeRow(change, t)))
      .when(!this.changes?.length, el => el.child(div().p(8).text_color(t.dim).child(none)))
      .when(this.changes?.length > 1000, el => el.child(div().p(8).text_color(t.dim).child("Showing the first 1,000 changed files")));
  }

  // The column's last row: the branch, which opens the branch picker, and the line totals, which
  // open Changes.
  branchRow(t) {
    const changes = this.changes ?? [];
    const add = changes.reduce((n, c) => n + c.add, 0), del = changes.reduce((n, c) => n + c.del, 0);
    const branch = this.viewing() ?? this.branch ?? "Detached HEAD";
    return h_flex().h(32).flex_none().px(8).gap(4).items_center()
      .child(h_flex().id("files-branch").h(24).min_w(0).px(6).gap(6).items_center().rounded(7).cursor_pointer().text_color(t.muted)
        .hover(s => s.bg(t.hover)).tooltip(this.viewing() ? "Viewing another branch, read-only" : "View another branch")
        .on_mouse_down("left", e => { this.branchAnchor = e.bounds; })
        .on_click(() => {
          const at = this.branchAnchor ? { x: this.branchAnchor.x, y: this.branchAnchor.y, above: true } : "pointer";
          openOverlay({ mod: "files", kind: "popup", at, width: 270, props: { canvas: "branches", root: this.repo, branch: this.branch, viewing: this.viewing(), tree: this.treeId } });
        })
        .child(svg("mods/workspace-chrome/git-branch.svg").size(14).flex_none().text_color(t.muted))
        .child(Name(branch).min_w(0))
        .when(Boolean(this.viewing()), el => el.child(div().flex_none().text_color(t.dim).child("read-only"))))
      .when(Boolean(add || del), el => el.child(h_flex().id("files-totals").h(24).flex_none().px(6).items_center().rounded(7).cursor_pointer()
        .hover(s => s.bg(t.hover)).tooltip("Show changes")
        .on_click((_e, cx) => { setShared("files.segment", "changes"); cx.notify(); })
        .child(this.counts(add, del, t))));
  }

  render(cx) {
    const t = theme();
    if (props()?.canvas === "branches") return this.branchMenu(t);
    if (key() !== this.context?.key) this.refresh(cx);
    if (props()?.canvas === "viewer") {
      const dismissTip = (_e, cx) => { setShared("files.auto_save_tip", "seen"); cx.notify(); };
      return v_flex().relative().size_full().min_h(0).bg(t.page).text_color(t.foreground)
        .on_key_down((e, cx) => {
          const saveKey = window()?.platform === "macos" ? "cmd-s" : "ctrl-s";
          if (props()?.editing && e.keystroke === saveKey) { this.save(true, cx); cx.stop_propagation(); }
        })
        .when(Boolean(props()?.editing), el => el.child(h_flex().h(32).flex_none().px(12).gap(8).items_center().border_b(1).border_color(t.border).text_size(12)
          .child(div().flex_1().text_color(t.dim).child(this.saving ? "Saving" : this.code && this.code.value() !== this.original ? "Unsaved" : "Saved"))
          .when(!autoSave() || Boolean(this.conflict), bar => bar.child(div().id("file-Save").px(8).py(3).rounded(ui.size.radiusSm).border_1().border_color(t.border)
            .cursor_pointer().hover(s => s.bg(t.hover)).on_click((_e, cx) => this.save(true, cx)).child("Save")))
          .when((props()?.plan_source || props()?.plan_edit != null) && Boolean(this.code), bar => bar.child(div().id("file-plan-done").px(8).py(3)
            .rounded(ui.size.radiusSm).bg(t.hover).cursor_pointer().tooltip("Save and return to the plan")
            .on_click((_e, cx) => this.finishPlanEdit(cx)).child("Done")))))
        .when(Boolean(this.saveError), el => el.child(div().px(12).py(6).text_size(12).text_color(t.foreground).child(this.saveError)))
        // A finished selection opens the shared comment card at the selected text.
        .on_mouse_up("left", () => {
          if (props()?.editing) return;
          const selection = this.code?.selection();
          if (!selection?.text.trim()) return;
          addFileComment(`${this.root}/${this.file}`, selection.text, selection.startByte, selection.endByte);
        })
        .child(this.code ? Editor.new(this.code).flex_1().min_h(0) : div().p(16).text_color(t.dim).child(this.fileError || "Loading file"))
        .when(Boolean(props()?.editing) && autoSave() && shared("files.auto_save_tip") !== "seen", el =>
          el.child(h_flex().absolute().top(40).right(8).left(72).justify_end()
            .child(v_flex().max_w(320).min_w(0).p(12).gap(8).rounded(ui.size.radiusSm).border_1().border_color(t.border)
              .bg(t.popover).text_color(t.foreground).text_size(12)
              .child(h_flex().items_center().gap(8)
                .child(div().flex_1().font_semibold().child("Auto save is on"))
                .child(div().id("auto-save-tip-close").px(6).cursor_pointer().hover(s => s.bg(t.hover)).on_click(dismissTip).child("×")))
              .child(div().child("Changes you make to a file now save on their own. To turn this off, open the More menu and uncheck Auto save."))
              .child(h_flex().justify_end().child(div().id("auto-save-tip-ok").px(8).py(4).rounded(ui.size.radiusSm)
                .bg(t.hover).cursor_pointer().on_click(dismissTip).child("Got it"))))));
    }
    if (props()?.canvas === "tree") {
      // The column's segments; under Comments the app draws the list and this is the branch row alone.
      const segment = shared("files.segment") ?? "files";
      const root = v_flex().size_full().min_h(0).text_size(13).text_color(t.muted);
      const foot = () => root.when(Boolean(this.repo), el => el.child(this.branchRow(t)));
      if (segment === "comments") return foot();
      if (segment === "changes") { root.child(this.changeList(t)); return foot(); }
      if (this.filter.kind === "content" && this.searchContext !== this.context) this.search(cx);
      if (this.on && this.file) return v_flex().size_full().min_h(0)
        .child(div().id("files-remote-back").p(8).cursor_pointer().hover(s => s.bg(t.hover))
          .on_click((_e, cx) => { this.show(null); cx.notify(); }).child("Back to files"))
        .child(this.code ? Editor.new(this.code).flex_1().min_h(0) : div().p(8).child(this.fileError || "Loading file"));
      const list = this.rows("", 0, [], t);
      root.when(Boolean(this.searching_tree), el => el.child(div().px(8).pb(8).flex_none()
          .on_key_down((e, cx) => { if (e.key === "escape") { this.closeSearch(cx); cx.stop_propagation(); } })
          .child(Input.new(this.input).w_full().h(30).px(8).gap(7).rounded(8).border_1().border_color(t.border)
            .child(svg("mods/files/search.svg").size(14).flex_none().text_color(t.dim)))))
        .child(v_flex().id("canvas-files-tree").flex_1().min_h(0).overflow_y_scrollbar().px(8).pb(12).children(list)
          .when(this.filter.kind === "name" && Boolean(this.filter.query) && !list.length && Boolean(this.entries.get("")?.length), el => el.child(div().p(8).text_color(t.dim).child("No matching files")))
          .when(this.filter.kind === "name" && (Boolean(this.error) || !this.entries.get("")?.length), el => el.child(div().p(8).text_color(t.dim).child(this.error || (this.loading ? "Loading files" : this.root ? "No files" : "Click a space to see its files"))))
          .when(this.limited, el => el.child(div().p(8).child("File list limited"))));
      return foot();
    }
    return v_flex().id("files").size_full().min_h(0).rounded(10).overflow_hidden().bg(t.background).border_1().border_color(t.border).text_color(t.foreground).text_size(13)
      .child(h_flex().h(42).flex_none().px(14).gap(8).items_center().border_b(1).border_color(t.border)
        .when(Boolean(this.file), el => el.child(div().id("files-back").w(20).cursor_pointer().text_color(t.muted).on_click((_e, cx) => { this.show(null); cx.notify(); }).child("←")))
        .child(div().font_semibold().child("Files"))
        .child(div().flex_1().min_w(0).truncate().text_right().text_size(12).text_color(t.dim).child(this.file ?? this.root?.split(/[\\/]/).pop() ?? "")))
      .when(!this.file, el => el.child(v_flex().id("files-tree").flex_1().min_h(0).overflow_y_scrollbar().p(6).children(this.rows("", 0, [], t))
        .when(Boolean(this.error) || !this.entries.get("")?.length, el => el.child(div().p(8).text_size(12).text_color(t.dim).child(this.error || (this.loading ? "Loading files" : this.root ? "No files" : "No folder"))))
        .when(this.limited, el => el.child(div().p(8).text_size(11).text_color(t.dim).child("File list limited to 500 entries per folder and 5,000 total")))))
      .when(Boolean(this.file), el => el.child(this.code ? Editor.new(this.code).flex_1().min_h(0) : div().p(12).text_color(t.dim).child(this.fileError || "Loading file")));
  }
}
