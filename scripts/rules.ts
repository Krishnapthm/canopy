// The repository's rules, as checks: `just lint`, which `just test` and CI run first. It reads
// the sources without building, in about a second, and each finding says what to do instead.
// Put a rule here (or in a type) rather than in AGENTS.md: prose is only for what no check can see.
//
//   bun scripts/rules.ts             check
//   bun scripts/rules.ts --tighten   after removing counted patterns, lower the counts in rules.json
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, normalize } from "node:path";

export type Finding = { file: string; line: number; rule: string; problem: string };
export type Counts = Record<string, Record<string, number>>;
type Sources = Map<string, string>;

/** `source` with comments, strings and chars blanked out; every other character keeps its place. */
export function code(source: string): string {
  return source.replace(/\/\/[^\n]*|\/\*[\s\S]*?\*\/|\br(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\[^'\n]+|[^\\'\n])'/g, m => m.replace(/[^\n]/g, " "));
}

/** Where the bracket at `open` closes in blanked code. */
function close(text: string, open: number): number {
  for (let i = open, depth = 0; i < text.length; i++) {
    if ("([{".includes(text[i])) depth++;
    else if (")]}".includes(text[i]) && --depth === 0) return i;
  }
  return text.length;
}

const lineAt = (text: string, at: number) => text.slice(0, at).split("\n").length;
const isTest = (file: string) => /tests?\.rs$|\/tests\//.test(file);
/** The part of a Rust file that ships: a test module closes the file. */
const shipped = (source: string) => source.split("\n#[cfg(test)]\nmod ")[0];

// ---- Boundaries: which files may use what. -------------------------------------------------

type Boundary = { rule: string; uses: RegExp; only: RegExp; instead: string };
const BOUNDARIES: Boundary[] = [
  {
    rule: "headless-core",
    uses: /\bgpui(?:_\w+)?::|\buse gpui\b/,
    // Everything else must run without a window: from the CLI, a test or a future server.
    only: /^src\/(window(\/.*)?|canophy\/tests|mods(\/.*)?|(terminal|vt|find|sprites|chat|menu|macos|notify_mac|setup|propose|place|settings|keys|files|mod_files|control|bench|main|android\/stream|brain\/files|voice\/dictation))\.rs$/,
    instead: "this module runs without a window. Return data and let src/window/ draw it",
  },
  {
    rule: "headless-core",
    // The path itself, or `window` in a group: `use crate::{a, window::B}`.
    uses: /\b(?:crate|super)::(?:window\b|\{(?:[^;]*?,)?\s*window\b)/,
    only: /^src\/(window(\/.*)?|mods(\/.*)?|(core_bin|hc|macos|menu|programs|propose|setup))\.rs$/,
    instead: "only the interface may depend on the window. Move the shared part out of src/window/",
  },
  {
    rule: "network",
    // A client library, a socket, or a download command: the program's name alone, or first in `sh -c`.
    uses: /\b(?:reqwest|tungstenite|ureq|hyper|isahc|curl)::|\buse (?:reqwest|tungstenite|ureq|hyper|isahc|curl)\b|\b(?:TcpStream|UdpSocket)\b|[(\[,]\s*(?:"-c"[^"]*"(?:[^"\s]*\/)?(?:curl|wget)\s|"(?:[^"\s]*\/)?(?:curl|wget)(?:\.exe)?")/,
    only: /^src\/(voice(\/.*)?|update|brain\/api|android\/(adb|stream))\.rs$/,
    instead: "Canopy makes no network requests besides the update check, the user's model endpoint and dictation (docs/site/content/security-and-privacy.md). A new one is the maintainer's decision",
  },
  {
    rule: "shell",
    uses: /\bvar(?:_os)?\("SHELL"\)/,
    only: /^src\/window\.rs$/,
    instead: "use window::shell(), which gives tests a plain sh",
  },
];

export function boundaries(file: string, source: string): Finding[] {
  if (!/^src\/.*\.rs$/.test(file)) return [];
  const blank = code(source);
  return BOUNDARIES.filter(b => !b.only.test(file)).flatMap(b =>
    [...source.matchAll(new RegExp(b.uses, "g"))]
      // Skips comments and strings, but `var("SHELL")` starts in code.
      .filter(m => blank[m.index] !== " ")
      .slice(0, 1).map(m => ({ file, line: lineAt(source, m.index), rule: b.rule, problem: `${m[0]}: ${b.instead}` })));
}

// ---- Counted patterns: old ones are recorded in rules.json, and the count only goes down. ---

const HANDLER = /\.on_(?:click|mouse_down|drop|resize|pick)(?:::<[^(]*>)?\(/g;
const RUNS = /\b(?:run|run_as|run_key|dispatch)\(|Request::Run/;

/** Lines of click handlers that name no command, so no agent, key or script can do the same. */
export function clicks(source: string): number[] {
  const text = code(shipped(source));
  return [...text.matchAll(HANDLER)].filter(m => {
    const open = m.index + m[0].length - 1;
    return !RUNS.test(text.slice(open, close(text, open)));
  }).map(m => lineAt(text, m.index));
}

/** Every enum the crate defines. */
export const enumsOf = (source: string) => [...code(source).matchAll(/\benum\s+(\w+)/g)].map(m => m[1]);

/** Lines of `_ =>` in a match that sorts one of `enums`: a new variant would fall into it unseen.
 *  An accessor that picks its variants and answers "not this one" (`_ => None`) is fine. */
export function catchAlls(source: string, enums: Set<string>): number[] {
  const text = code(shipped(source)), found: number[] = [];
  for (const m of text.matchAll(/\bmatch\b/g)) {
    // The body is the first `{` outside brackets after the matched value.
    let open = m.index;
    while (open < text.length && text[open] !== "{") open = "([".includes(text[open]) ? close(text, open) + 1 : open + 1;
    const end = close(text, open), patterns: { text: string; at: number }[] = [];
    for (let i = open + 1, start = i; i < end; i++) {
      if ("([{".includes(text[i])) i = close(text, i);
      else if (text.startsWith("=>", i)) {
        patterns.push({ text: text.slice(start, i).trim(), at: i });
        i += 2;
        while (/\s/.test(text[i])) i++;
        if (text[i] === "{") i = close(text, i);
        else while (i < end && text[i] !== ",") i = "([{".includes(text[i]) ? close(text, i) + 1 : i + 1;
        if (/^\s*,/.test(text.slice(i + 1, i + 200))) i = text.indexOf(",", i + 1);
        start = i + 1;
      }
    }
    const catchAll = patterns.find(p => p.text === "_");
    if (!catchAll || /^=>\s*(None|false|continue|(return\s+)?Err\()/.test(text.slice(catchAll.at, catchAll.at + 200))) continue;
    const named = patterns.flatMap(p => [...p.text.matchAll(/\b(\w+)::[A-Z]/g)].map(n => n[1]));
    if (named.some(n => n === "Self" || enums.has(n))) found.push(lineAt(text, catchAll.at));
  }
  return found;
}

/** `ALL` lists that miss a variant of their enum. Variants that hold data cannot be listed. */
export function unlisted(file: string, source: string): Finding[] {
  const text = code(source);
  return [...text.matchAll(/\bimpl (\w+) \{\s*(?:pub(?:\([^)]*\))? )?const ALL: \[\w+; \d+\] = \[([^\]]*)\]/g)].flatMap(m => {
    const at = text.search(new RegExp(`\\benum ${m[1]}\\s*\\{`));
    if (at < 0) return [];
    const open = text.indexOf("{", at), variants = text.slice(open + 1, close(text, open)).split(/,(?![^({]*[)}])/).map(v => v.replace(/#\[[^\]]*\]/g, "").trim());
    const missing = variants.filter(v => /^\w+$/.test(v) && !new RegExp(`::${v}\\b`).test(m[2]));
    return missing.length ? [{ file, line: lineAt(text, m.index), rule: "all-variants", problem: `${m[1]}::ALL misses ${missing.join(", ")}` }] : [];
  });
}

const COUNTED: Record<string, string> = {
  click: "this click names no command, so an agent cannot do it. Call self.run(\"<command>\", ..) with a command from src/commands.rs",
  "catch-all": "`_ =>` over one of our enums hides the next variant. Name every variant",
};

/** Compares today's counts with the recorded ones. Both directions fail, so a fix stays fixed. */
export function ratchet(found: Record<string, Record<string, number[]>>, recorded: Counts): Finding[] {
  return Object.entries(COUNTED).flatMap(([rule, fix]) => {
    const now = found[rule] ?? {}, was = recorded[rule] ?? {};
    return [...new Set([...Object.keys(now), ...Object.keys(was)])].sort().flatMap(file => {
      const lines = now[file] ?? [], old = was[file] ?? 0;
      if (lines.length > old) return [{ file, line: lines.at(-1)!, rule, problem: `${lines.length}, was ${old} (lines ${lines.join(", ")}): ${fix}` }];
      if (lines.length < old) return [{ file, line: 1, rule, problem: `${lines.length}, was ${old}: well done, now run bun scripts/rules.ts --tighten` }];
      return [];
    });
  });
}

// ---- Text: em dashes, references that point at nothing, and how much agents must read. ------

/** Bytes a file may have. Agents load these before any work, so every line competes for attention. */
const BUDGETS: Record<string, number> = { "AGENTS.md": 5500, "src/skill/SKILL.md": 3500 };
const ROOTS = "src|docs|scripts|tests|defaults|crates|licenses|distribution|\\.github";

/** `{a,b}` spelled out, for paths written the short way. */
const spell = (path: string): string[] => {
  const m = path.match(/^(.*?)\{([^}]*)\}(.*)$/);
  return m ? m[2].split(",").flatMap(part => spell(m[1] + part + m[3])) : [path];
};

/** Paths and `file.rs:12` references in the text agents and contributors are sent to. */
export function references(file: string, source: string, exists: (path: string) => boolean): Finding[] {
  const markdown = file.endsWith(".md");
  return source.split("\n").flatMap((text, i) => {
    const bad = (problem: string) => ({ file, line: i + 1, rule: "reference", problem });
    if (!markdown) {
      const comment = text.match(/(?:^|\s)\/\/[\/!]?\s.*/)?.[0] ?? "";
      return [...comment.matchAll(/\bdocs\/(?:canopy|site)\/[\w./-]+\.md\b/g)].filter(m => !exists(m[0])).map(m => bad(`${m[0]} does not exist`));
    }
    const lines = [...text.matchAll(/[\w/-]+\.(?:rs|ts|js):\d+/g)].map(m => bad(`${m[0]}: lines move. Name the function or type`));
    const paths = [...text.matchAll(new RegExp(`\`((?:${ROOTS})/[^\`\\s<>…]*)\``, "g"))].map(m => m[1].replace(/:\d+$|\/$/, ""))
      .concat([...text.matchAll(/\]\(([\w./-]+\.md)(?:#[\w-]*)?\)/g)].map(m => normalize(join(dirname(file), m[1]))));
    return lines.concat(paths.flatMap(spell).filter(p => !exists(p)).map(p => bad(`${p} does not exist`)));
  });
}

export function text(file: string, source: string): Finding[] {
  const found = source.split("\n").flatMap((l, i) => l.includes("\u2014") ? [{ file, line: i + 1, rule: "em-dash", problem: "use a plain dash or two sentences" }] : []);
  const size = Buffer.byteLength(source), budget = BUDGETS[file];
  if (size > budget) found.push({ file, line: 1, rule: "budget", problem: `${size} bytes, at most ${budget}: every agent reads this first. Turn a rule into a check in scripts/rules.ts, or cut one` });
  return found;
}

// ---- The branch: its commits and its changelog. --------------------------------------------

export function subjects(commits: { hash: string; message: string }[]): Finding[] {
  return commits.flatMap(({ hash, message }) => {
    const bad = (problem: string) => ({ file: `commit ${hash}`, line: 1, rule: "commit", problem });
    const subject = message.split("\n")[0];
    return [
      ...(/^(feat|fix|build|chore|ci|docs|style|refactor|perf|test)(\([\w/-]+\))?!?: [^A-Z\s].*[^.]$/.test(subject) ? [] : [bad(`"${subject}": write type(scope): description, lowercase, no period`)]),
      ...(/^co-authored-by:|generated (?:by|with) \[?\w/im.test(message) ? [bad("remove the agent attribution")] : []),
      ...(message.includes("\u2014") ? [bad("em dash in the message")] : []),
    ];
  });
}

function git(...args: string[]): string {
  const out = Bun.spawnSync(["git", ...args]);
  return out.exitCode === 0 ? out.stdout.toString() : "";
}

function branch(): Finding[] {
  // CI checks out a PR as one merge commit, whose first parent is main.
  const base = git("merge-base", "origin/main", "HEAD").trim() || git("rev-parse", "HEAD^1").trim();
  if (!base) return [];
  const commits = git("log", "--no-merges", "--format=%h%x00%B%x01", `${base}..HEAD`).split("\x01").map(c => c.trim()).filter(Boolean)
    .map(c => ({ hash: c.split("\0")[0], message: c.split("\0")[1] ?? "" }));
  const release = /^\+version = /m.test(git("diff", base, "--", "Cargo.toml"));
  const changelog = !release && git("diff", "--name-only", base, "--", "CHANGELOG.md").trim() !== "";
  return [...subjects(commits), ...(changelog ? [{ file: "CHANGELOG.md", line: 1, rule: "changelog", problem: "written when a release is prepared, with the version in Cargo.toml. Leave it out" }] : [])];
}

// ---- Running them. -------------------------------------------------------------------------

/** Our own text files, new ones included. Vendored code, assets and generated files are not ours to fix. */
function sources(): Sources {
  const ours = git("ls-files", "-co", "--exclude-standard").split("\n").filter(f =>
    /\.(rs|ts|tsx|js|md|json|toml|yml|sh|swift|m)$|^(justfile|scripts\/[\w-]+)$/.test(f) && !/^(vendor|site|assets|licenses|prototypes|docs\/site\/public)\/|lock/.test(f));
  return new Map(ours.filter(existsSync).map(f => [f, readFileSync(f, "utf8")]));
}

const RECORD = "scripts/rules.json";

function main() {
  const all = sources();
  const rust = [...all].filter(([f]) => /^(src|crates\/ai-elements\/src)\/.*\.rs$/.test(f) && !isTest(f));
  const enums = new Set(rust.flatMap(([, s]) => enumsOf(s)));
  const lines = (scan: (s: string) => number[], under: RegExp) => Object.fromEntries(rust.filter(([f]) => under.test(f)).map(([f, s]) => [f, scan(s)] as const).filter(([, l]) => l.length));
  const found = { click: lines(clicks, /^src\//), "catch-all": lines(s => catchAlls(s, enums), /./) };
  const recorded: Counts = existsSync(RECORD) ? JSON.parse(readFileSync(RECORD, "utf8")) : {};

  if (process.argv.includes("--tighten")) {
    const lower = (rule: keyof typeof found) => Object.fromEntries(Object.entries(found[rule]).map(([f, l]) => [f, Math.min(l.length, recorded[rule]?.[f] ?? 0)]).filter(([, n]) => n));
    writeFileSync(RECORD, JSON.stringify({ click: lower("click"), "catch-all": lower("catch-all") }, null, 2) + "\n");
    return;
  }

  // A glob or a folder counts when anything matches it.
  const exists = (path: string) => existsSync(path) || (/[*]/.test(path) && [...new Bun.Glob(path).scanSync(".")].length > 0);
  const referring = (f: string) => /^(src|scripts|tests)\/.*\.(rs|ts)$/.test(f) || /^(AGENTS|CONTRIBUTING|README)\.md$|^docs\/canopy\/|^src\/skill\//.test(f);
  const findings = [
    ...[...all].flatMap(([f, s]) => [...boundaries(f, s), ...text(f, s), ...(referring(f) ? references(f, s, exists) : [])]),
    ...rust.flatMap(([f, s]) => unlisted(f, s)),
    ...ratchet(found, recorded),
    ...branch(),
  ];
  for (const f of findings) console.error(`${f.file}:${f.line}: [${f.rule}] ${f.problem}`);
  if (findings.length) process.exit(1);
  console.log(`Rules hold in ${all.size} files.`);
}

if (import.meta.main) main();
