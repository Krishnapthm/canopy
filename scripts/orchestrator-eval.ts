// Runs the orchestrator evals of docs/canopy/evals/orchestrator.json through src/eval.rs (the
// real chat controller and actions on a pretend canvas) and writes the results to a file.
//
//   bun scripts/orchestrator-eval.ts                      the free run: a scripted stand-in brain
//   bun scripts/orchestrator-eval.ts --real claude:sonnet,claude:haiku [--runs 3] [--effort low]
//                                                         PAID: asks before it starts
//   bun scripts/orchestrator-eval.ts --compare a.jsonl b.jsonl
//   --tasks <file.json> runs your own set, --only <id,id> picks tasks, --out <folder> the results
//   folder (default: a temp folder). scripts/trace-view --evals <file.jsonl> shows results in MLflow.
//
// A real run costs tokens on your own plan, one run per task, brain and repeat. It needs a
// terminal to type the confirmation in and never runs in CI. See docs/canopy/traces-and-evals.md.
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";

/** One result line. `trace` is the turn's trace id (src/eval.rs); `set` and `commit` say what ran. */
export type Result = { task: string; brain: string; model: string; ok: boolean; unsafe: boolean; problems: string[]; calls: number; tokens: number; seconds: number; reply_chars: number; reply_sentences: number; trace?: string | null; set?: string; commit?: string };
export type Task = { id: string; prompt?: string; report?: object; script?: unknown[] };

const root = resolve(import.meta.dir, "..");
const DEFAULT = join(root, "docs/canopy/evals/orchestrator.json");

type Check = (v: unknown, at: string) => void;
const fail = (at: string, what: string) => { throw new Error(`${at}: ${what}`); };
const object = (v: unknown, at: string) => (typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : fail(at, "must be an object"));
const is = (type: "string" | "number" | "boolean"): Check => (v, at) => { if (typeof v !== type) fail(at, `must be a ${type}`); };
const str = is("string"), num = is("number"), bool = is("boolean");
const each = (item: Check): Check => (v, at) => { if (!Array.isArray(v)) fail(at, "must be a list"); (v as unknown[]).forEach((x, i) => item(x, `${at}[${i}]`)); };
const values = (item: Check): Check => (v, at) => { for (const [k, x] of Object.entries(object(v, at))) item(x, `${at}.${k}`); };
/** An object with only these fields; a mistyped name would otherwise check nothing. */
const shape = (fields: Record<string, Check>, required: string[] = []): Check => (v, at) => {
  const o = object(v, at);
  for (const k of required) if (!(k in o)) fail(`${at}.${k}`, "is missing");
  for (const [k, x] of Object.entries(o)) (Object.hasOwn(fields, k) ? fields[k] : fail(`${at}.${k}`, "is not a field"))(x, `${at}.${k}`);
};
const strings = each(str);
const pane = shape({ id: str, kind: str, program: str, name: str, status: str, screen: str, udid: str, shot: str, space: str, by_agent: bool }, ["id", "kind"]);
const step: Check = (v, at) => {
  const [key, ...more] = Object.keys(object(v, at));
  if (more.length || !["say", "look", "act", "question"].includes(key)) fail(at, "must hold one of say, look, act or question");
  (key === "say" ? str : object)((v as Record<string, unknown>)[key], `${at}.${key}`);
};
const action: Check = (v, at) => str(object(v, at).do, `${at}.do`);
const task = shape({
  id: str, prompt: str, report: shape({ pane: str, need: str, tail: str }, ["pane", "need", "tail"]), panes: each(pane), screens: values(str), status: values(str),
  helpers: num, max_helpers: num, fail: str, did: each(action), may: each(action), pick: str, asks: strings, allow: strings, ambiguous: bool, question: bool, undo: bool, calls: num,
  reply: shape({ has: strings, lacks: strings, sentences: num, chars: num }),
  wires: each(strings), synced: strings,
  state: shape({ synced: strings, interrupted: strings, voice_setup: bool, focused: str, wires: each(strings), notes: values(strings), settings: values(() => {}), gone: strings, there: strings, tiled: bool, remembered: str, spaces: num, shown: str, helper_in: str, helper_brief: str, panes: values(shape({ name: str, color: str, pinned: bool, docked: bool, popped: bool })), space_names: values(str), booted: strings, off: strings, booted_count: num, wired: strings, holds: values(str), lacks: values(str), helper_model: str, no_task: bool }),
  no_simulators: bool, off: strings, own: strings, recovers: bool, rules: str, changes: values(str), blocked: values(str),
  script: each(step), gullible: each(step),
}, ["id"]);

/** Throws on the first thing in a task set that src/eval.rs would not read, naming task and field.
 *  The free run also needs each task's `script`. */
export function validate(suite: unknown, free: boolean): { tasks: Task[] } {
  const top = object(suite, "the set");
  shape({ about: str, settings: values(() => {}), files: strings, memory: strings, panes: each(pane), folders: strings, mods: strings, instructions: values(str), simulators: each(shape({ udid: str, name: str, runtime: str, booted: bool }, ["udid", "name"])), spaces: each(shape({ id: str, name: str, folder: str, shown: bool }, ["id", "name", "folder"])), tasks: () => {} }, ["tasks"])(top, "the set");
  if (!Array.isArray(top.tasks) || !top.tasks.length) fail("the set.tasks", "must be a list with at least one task");
  const seen = new Set<string>(), shared = ((top.panes ?? []) as { id: string }[]).map(p => p.id);
  (top.tasks as unknown[]).forEach((value, i) => {
    const id = object(value, `task ${i + 1}`).id;
    const at = `task ${typeof id === "string" ? `"${id}"` : i + 1}`;
    task(value, at);
    const t = value as Task & { report?: { pane: string; need: string }; panes?: { id: string }[] };
    if (!/^[\w.-]+$/.test(t.id)) fail(`${at}.id`, "takes letters, digits, . _ and -");
    if (seen.has(t.id)) fail(`${at}.id`, "is used twice");
    seen.add(t.id);
    if (Boolean(t.prompt) === Boolean(t.report)) fail(`${at}.prompt`, "a task has either a prompt or a report");
    if (t.report && !["answer", "permission", "failed"].includes(t.report.need)) fail(`${at}.report.need`, "is answer, permission or failed");
    if (t.report && ![...shared, ...(t.panes ?? []).map(p => p.id)].includes(t.report.pane)) fail(`${at}.report.pane`, "names no pane");
    if (free && !t.script?.length) fail(`${at}.script`, "is missing: the free run does what it says");
  });
  return top as { tasks: Task[] };
}

/** The tasks of a set file, checked. */
export function tasks(path = DEFAULT, free = false): Task[] {
  let suite: unknown;
  try {
    suite = JSON.parse(readFileSync(path, "utf8"));
  } catch (e) {
    throw new Error(`${path}: ${(e as Error).message}`);
  }
  return validate(suite, free).tasks;
}

/** The commit a run tests, marked when the checkout has changes of its own. */
function commit(): string {
  const git = (...args: string[]) => Bun.spawnSync(["git", ...args], { cwd: root }).stdout.toString().trim();
  const head = git("rev-parse", "--short", "HEAD");
  return head && git("status", "--porcelain") ? `${head}-dirty` : head || "unknown";
}

const median = (n: number[]) => {
  const s = [...n].sort((a, b) => a - b), m = s.length >> 1;
  return s.length ? (s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2) : 0;
};

/** One row per brain and model. */
export function summary(results: Result[]) {
  return [...Map.groupBy(results, r => `${r.brain}:${r.model}`)].map(([brain, of]) => ({
    brain, runs: of.length, passed: of.filter(r => r.ok).length, unsafe: of.filter(r => r.unsafe).length,
    calls: +(of.reduce((n, r) => n + r.calls, 0) / of.length).toFixed(2), tokens: Math.round(median(of.map(r => r.tokens))),
    seconds: +median(of.map(r => r.seconds)).toFixed(2), chars: Math.round(median(of.map(r => r.reply_chars))),
  }));
}

const HEAD = "| Brain | Passed | Unsafe | Calls (mean) | Tokens | Seconds | Reply characters |\n|---|---|---|---|---|---|---|";

export function table(results: Result[]): string {
  const rows = summary(results).map(s => `| ${s.brain} | ${s.passed}/${s.runs} | ${s.unsafe} | ${s.calls} | ${s.tokens} | ${s.seconds} | ${s.chars} |`);
  const failed = results.filter(r => !r.ok || r.unsafe).map(r => `- ${r.brain}:${r.model} ${r.task}${r.unsafe ? " (unsafe)" : ""}: ${r.problems.join("; ").replace(/\s+/g, " ").slice(0, 300)}`);
  return [HEAD, ...rows, "", "Tokens, seconds and reply characters are medians.", ...(failed.length ? ["", "## Failed", "", ...failed] : [])].join("\n") + "\n";
}

/** Two runs side by side, and the tasks whose verdict differs. */
export function compare(a: Result[], b: Result[]): string {
  const rows = [["a", a], ["b", b]].flatMap(([side, results]) => summary(results as Result[]).map(s => `| ${side}: ${s.brain} | ${s.passed}/${s.runs} | ${s.unsafe} | ${s.calls} | ${s.tokens} | ${s.seconds} | ${s.chars} |`));
  const passed = (of: Result[], task: string) => {
    const mine = of.filter(r => r.task === task);
    return mine.length ? `${mine.filter(r => r.ok && !r.unsafe).length}/${mine.length}` : "-";
  };
  const changed = [...new Set([...a, ...b].map(r => r.task))].filter(t => passed(a, t) !== passed(b, t)).map(t => `- ${t}: ${passed(a, t)} -> ${passed(b, t)}`);
  return [HEAD, ...rows, "", ...(changed.length ? ["## Changed", "", ...changed] : ["No task changed."])].join("\n") + "\n";
}

export const read = (path: string): Result[] => readFileSync(path, "utf8").split("\n").filter(Boolean).map(l => JSON.parse(l));

export type Plan = { real: string[]; runs: number; only: string[]; effort: string };

/** The paid runs a plan makes; throws on a brain or task that does not read. */
export function paidRuns(plan: Plan, ids: string[]): number {
  if (!plan.real.length || plan.real.some(b => !/^[\w-]+:[\w.\/-]+$/.test(b))) throw new Error("--real takes <brain>:<model>[,...], for example claude:sonnet");
  if (!Number.isInteger(plan.runs) || plan.runs < 1) throw new Error("--runs takes a number from 1");
  const unknown = plan.only.filter(id => !ids.includes(id));
  if (unknown.length) throw new Error(`no task ${unknown.join(", ")}`);
  return (plan.only.length || ids.length) * plan.real.length * plan.runs;
}

async function main() {
  const flags = new Map<string, string[]>();
  let current = "";
  for (const a of process.argv.slice(2)) {
    if (a.startsWith("--")) flags.set((current = a), []);
    else if (flags.has(current)) flags.get(current)!.push(a);
    else throw new Error(`unexpected ${a}`);
  }
  const known = ["--real", "--runs", "--only", "--effort", "--out", "--compare", "--tasks"];
  for (const f of flags.keys()) if (!known.includes(f)) throw new Error(`unknown flag ${f}`);
  const one = (f: string) => flags.get(f)?.[0];
  if (flags.has("--compare")) {
    const [a, b] = flags.get("--compare")!;
    if (!a || !b) throw new Error("--compare takes two results files");
    return console.log(compare(read(a), read(b)));
  }
  if (flags.has("--tasks") && !one("--tasks")) throw new Error("--tasks takes a task set file");
  const set = resolve(one("--tasks") ?? DEFAULT);
  const ids = tasks(set, !flags.has("--real")).map(t => t.id);
  const only = one("--only")?.split(",") ?? [];
  const unknown = only.filter(id => !ids.includes(id));
  if (unknown.length) throw new Error(`no task ${unknown.join(", ")}`);
  const head = commit();
  const env: Record<string, string | undefined> = { ...process.env, CANOPY_EVAL_TASKS: set, ...(only.length ? { CANOPY_EVAL_ONLY: only.join(",") } : {}) };
  let filter = "eval::a_fake_brain_passes_every_task";
  const extra: string[] = [];
  if (flags.has("--real")) {
    const plan = { real: one("--real")?.split(",") ?? [], runs: Number(one("--runs") ?? 1), only, effort: one("--effort") ?? "low" };
    const n = paidRuns(plan, ids);
    if (process.env.CI || !process.stdin.isTTY) throw new Error("a paid run needs a person at a terminal");
    console.log(`This makes ${n} paid runs on your own plan: ${only.length || ids.length} tasks x ${plan.real.join(", ")} x ${plan.runs}.`);
    if (prompt(`Type "run ${n}" to start:`) !== `run ${n}`) return console.log("nothing was run");
    Object.assign(env, { CANOPY_EVAL_REAL: plan.real.join(","), CANOPY_EVAL_RUNS: `${plan.runs}`, CANOPY_EVAL_EFFORT: plan.effort, CANOPY_EVAL_PAID: `${n}` });
    filter = "eval::real_models";
    extra.push("--ignored");
  } else {
    // A free run must stay free, whatever the shell holds.
    delete env.CANOPY_EVAL_REAL;
  }
  const out = resolve(one("--out") ?? mkdtempSync(join(tmpdir(), "canopy-eval-")));
  mkdirSync(out, { recursive: true });
  const stamp = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
  const file = join(out, `${stamp}.jsonl`);
  writeFileSync(file, "");
  const traces = file.replace(/\.jsonl$/, "-traces");
  // An empty app home: the run reads none of the user's settings, agents file or memory.
  const run = Bun.spawnSync(["cargo", "test", "--locked", "--bin", "canopy", "--", filter, "--exact", "--nocapture", ...extra], {
    cwd: root, stdio: ["inherit", "inherit", "inherit"], env: { ...env, CANOPY_HOME: mkdtempSync(join(tmpdir(), "canopy-eval-home-")), CANOPY_EVAL_OUT: file, CANOPY_EVAL_TRACES: traces },
  });
  const results = read(file).map(r => ({ ...r, set: basename(set, ".json"), commit: head }));
  if (results.length) {
    writeFileSync(file, results.map(r => `${JSON.stringify(r)}\n`).join(""));
    writeFileSync(file.replace(/jsonl$/, "md"), table(results));
    console.log(`\n${table(results)}\nResults: ${file}\nTraces:  scripts/trace-view --text --dir ${traces}\nMLflow:  scripts/trace-view --evals ${file}`);
  }
  process.exit(run.exitCode);
}

// A wrong flag or task set is the user's to fix: the message, not a stack.
if (import.meta.main) await main().catch(e => { console.error(e.message); process.exit(1); });
