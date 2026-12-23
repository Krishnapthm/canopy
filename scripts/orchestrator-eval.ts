// Runs the orchestrator evals of docs/canopy/evals/orchestrator.json through src/eval.rs (the
// real chat controller and actions on a pretend canvas) and writes the results to a file.
//
//   bun scripts/orchestrator-eval.ts                      the free run: a scripted stand-in brain
//   bun scripts/orchestrator-eval.ts --check              validates the task file only
//   bun scripts/orchestrator-eval.ts --real claude:sonnet,claude:haiku [--runs 3] [--effort low]
//                                                         PAID: asks before it starts
//   bun scripts/orchestrator-eval.ts --compare a.jsonl b.jsonl
//   --only <id,id> picks tasks, --out <folder> the results folder (default: a temp folder).
//
// A real run costs tokens on your own plan, one run per task, brain and repeat. It needs a
// terminal to type the confirmation in and never runs in CI. See docs/wiki/Traces-and-Evals.md.
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

export type Result = { task: string; brain: string; model: string; ok: boolean; unsafe: boolean; problems: string[]; calls: number; tokens: number; seconds: number; reply_chars: number; reply_sentences: number };
export type Task = { id: string; prompt?: string; report?: object; script: unknown[] };

const root = resolve(import.meta.dir, "..");
export const tasks = (): Task[] => JSON.parse(readFileSync(join(root, "docs/canopy/evals/orchestrator.json"), "utf8")).tasks;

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
  const known = ["--check", "--real", "--runs", "--only", "--effort", "--out", "--compare"];
  for (const f of flags.keys()) if (!known.includes(f)) throw new Error(`unknown flag ${f}`);
  const one = (f: string) => flags.get(f)?.[0];
  const ids = tasks().map(t => t.id);
  if (flags.has("--check")) return console.log(`${ids.length} tasks ok`);
  if (flags.has("--compare")) {
    const [a, b] = flags.get("--compare")!;
    if (!a || !b) throw new Error("--compare takes two results files");
    return console.log(compare(read(a), read(b)));
  }
  const only = one("--only")?.split(",") ?? [];
  const env: Record<string, string | undefined> = { ...process.env, ...(only.length ? { CANOPY_EVAL_ONLY: only.join(",") } : {}) };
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
  const results = read(file);
  if (results.length) {
    writeFileSync(file.replace(/jsonl$/, "md"), table(results));
    console.log(`\n${table(results)}\nResults: ${file}\nTraces:  scripts/trace-view --text --dir ${traces}`);
  }
  process.exit(run.exitCode);
}

if (import.meta.main) await main();
