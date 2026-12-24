// Shows Canopy's local orchestrator traces (`trace.enabled`, src/trace.rs). A developer tool: it
// is not shipped and Canopy never starts it.
//
//   scripts/trace-view --text                print each turn as a tree, newest last
//   scripts/trace-view                       load the files into a local MLflow and open it
//   scripts/trace-view --evals <results.jsonl ...>
//                                             load eval results as MLflow runs (trace-view-evals.py)
//   scripts/trace-view [--dir <folder>] [--port 5151] [file.jsonl ...]
//
// MLflow runs in the foreground on 127.0.0.1 with its telemetry off and its SQLite store in
// <app home>/mlflow; Ctrl+C ends it. See docs/canopy/traces-and-evals.md.
import { existsSync, mkdirSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { read, summary, type Result } from "./orchestrator-eval.ts";

export const INSTALL = "uv tool install mlflow==3.19.0";
/** 5000, MLflow's own default, is taken on macOS by AirPlay Receiver. */
const PORT = "5151";
/** MLflow's experiment "Default", which a new store already has. */
const EXPERIMENT = "0";

type Tokens = { input: number; cached: number; cache_write?: number; output: number; context: number };
export type Span = {
  trace: string; id: string; parent: string | null; kind: "turn" | "model" | "action" | "report" | "wait"; name: string;
  start: number; ms: number; ok: boolean; thread?: string; model?: string; effort?: string; tokens?: Tokens;
  error?: string; input?: string; output?: string;
};

/** The folder Canopy keeps its files in, as src/mods.rs finds it. */
export function appHome(env: Record<string, string | undefined> = process.env): string {
  return env.CANOPY_HOME || env.HERDR_APP_HOME || join(env.XDG_CONFIG_HOME || join(homedir(), ".config"), "canopy");
}

/** The spans of the files' lines, oldest first. A line that does not parse (a torn write) is skipped. */
export function parse(text: string): Span[] {
  return text.split("\n").flatMap(line => {
    try {
      const s = JSON.parse(line);
      return typeof s?.trace === "string" && typeof s.id === "string" && typeof s.start === "number" ? [s as Span] : [];
    } catch {
      return [];
    }
  });
}

/** Stored text is untrusted: one line, no terminal control sequences. */
const plain = (s: string, max = 100) => {
  const flat = s.replace(/[\x00-\x1f\x7f-\x9f]+/g, " ").trim();
  return flat.length > max ? `${flat.slice(0, max)}...` : flat;
};
const seconds = (ms: number) => (ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1)} s`);
const count = (t: Tokens) => `${t.input} in, ${t.cached} cached, ${t.cache_write ?? 0} cache write, ${t.output} out`;
/** A tree row: whatever the file held, no field can send the terminal a control sequence. */
const row = (parts: string[]) => plain(parts.filter(Boolean).join("  "), Infinity);

/** One tree per turn: time, tokens and what failed. */
export function tree(spans: Span[]): string {
  return spans.filter(s => !s.parent).sort((a, b) => a.start - b.start).map(root => {
    const head = row([new Date(root.start).toLocaleString("sv-SE"), plain(root.thread ?? ""), root.name, seconds(root.ms),
      [root.model, root.effort].filter(Boolean).join(" "), root.tokens ? `${count(root.tokens)}, context ${root.tokens.context}` : "",
      root.ok ? "" : `FAILED: ${plain(root.error ?? "")}`]);
    const children = spans.filter(s => s.parent === root.id && s.trace === root.trace).sort((a, b) => a.start - b.start);
    const lines = children.map((s, i) => {
      const last = i === children.length - 1;
      const line = row([`${last ? "`-" : "|-"} ${plain(s.name, 40)}`, `+${seconds(s.start - root.start)}`, seconds(s.ms), s.tokens ? count(s.tokens) : "",
        s.ok ? "" : `FAILED: ${plain(s.error ?? "")}`]);
      const text = [s.input && `in: ${plain(s.input)}`, s.output && `out: ${plain(s.output)}`].filter(Boolean)
        .map(t => `\n${last ? " " : "|"}      ${t}`).join("");
      return line + text;
    });
    const said = [root.input && `> ${plain(root.input)}`, root.output && `< ${plain(root.output)}`].filter(Boolean) as string[];
    return [head, ...said, ...lines].join("\n");
  }).join("\n\n");
}

/** MLflow draws stored text as markdown and HTML and fetches the images it names, so a model's
 *  reply could send data out through one. A zero-width space unmakes an image or a tag. */
export const inert = (s: string) => s.replace(/!\[/g, "!\u200b[").replace(/<(?=[a-z!\/?])/gi, "<\u200b");

const str = (key: string, value: string) => ({ key, value: { stringValue: value } });
const nanos = (ms: number) => `${BigInt(ms) * 1_000_000n}`;

/** The attributes MLflow reads a span's type, inputs, outputs, model and tokens from. */
function attributes(s: Span) {
  const type = { turn: "AGENT", model: "LLM", action: "TOOL", report: "CHAIN", wait: "CHAIN" }[s.kind] ?? "UNKNOWN";
  const out = [str("mlflow.spanType", type)];
  if (s.input) out.push(str("mlflow.spanInputs", JSON.stringify(inert(s.input))));
  if (s.output) out.push(str("mlflow.spanOutputs", JSON.stringify(inert(s.output))));
  if (s.model) out.push(str("mlflow.llm.model", JSON.stringify(s.model)));
  if (s.effort) out.push(str("canopy.effort", s.effort));
  if (s.thread) out.push(str("session.id", s.thread));
  // The turn holds the sum of its calls: MLflow sums the calls itself, so only they carry usage.
  if (s.tokens && s.kind === "model") {
    const written = s.tokens.cache_write ?? 0, input = s.tokens.input + s.tokens.cached + written;
    out.push(str("mlflow.chat.tokenUsage", JSON.stringify({ input_tokens: input, output_tokens: s.tokens.output, total_tokens: input + s.tokens.output, cache_read_input_tokens: s.tokens.cached, cache_creation_input_tokens: written })));
  }
  if (s.tokens) out.push({ key: "canopy.context_tokens", value: { intValue: `${s.tokens.context}` } });
  return out;
}

/** An OTLP/HTTP JSON trace export: hex ids, times as strings of nanoseconds, status 1 ok or 2 error. */
export function otlp(spans: Span[]) {
  return {
    resourceSpans: [{
      resource: { attributes: [str("service.name", "canopy")] },
      scopeSpans: [{
        scope: { name: "canopy.trace" },
        spans: spans.map(s => ({
          traceId: s.trace, spanId: s.id, ...(s.parent ? { parentSpanId: s.parent } : {}),
          name: s.name, kind: 1, startTimeUnixNano: nanos(s.start), endTimeUnixNano: nanos(s.start + s.ms),
          attributes: attributes(s), status: s.ok ? { code: 1 } : { code: 2, message: inert(s.error ?? "") },
        })),
      }],
    }],
  };
}

/** Posts the spans to `<base>/v1/traces`, a few hundred at a time. */
export async function send(base: string, spans: Span[]): Promise<void> {
  for (let i = 0; i < spans.length; i += 500) {
    const r = await fetch(`${base}/v1/traces`, {
      method: "POST", headers: { "content-type": "application/json", "x-mlflow-experiment-id": EXPERIMENT },
      body: JSON.stringify(otlp(spans.slice(i, i + 500))),
    });
    if (!r.ok) throw new Error(`MLflow refused the traces: HTTP ${r.status} ${(await r.text()).slice(0, 300)}`);
  }
}

/** The MLflow runs of one results file, one per brain and model, for trace-view-evals.py. A run's
 *  traces are the ones its result lines name, out of the traces the file's run kept. A root span
 *  is renamed to its task, which tells the rows of MLflow's lists apart. */
export function evalRuns(file: string, results: Result[], spans: Span[]) {
  const stamp = basename(file, ".jsonl");
  return [...Map.groupBy(results, r => `${r.brain}:${r.model}`)].map(([brain, of]) => {
    const tasks = new Map(of.flatMap(r => (r.trace && spans.some(s => s.trace === r.trace) ? [[r.trace, r] as const] : [])));
    const mine = spans.filter(s => tasks.has(s.trace)).map(s => (s.parent || s.kind !== "turn" && s.kind !== "report" ? s : { ...s, name: tasks.get(s.trace)!.task }));
    const [sum] = summary(of), [first] = of;
    const set = first.set ?? "unknown", commit = first.commit ?? "unknown";
    const effort = mine.find(s => !s.parent && s.effort)?.effort ?? "unknown";
    return {
      // The same run keeps its key if the file grew since it was loaded; the hash then differs.
      key: first.trace ?? Bun.hash(JSON.stringify(of)).toString(16),
      hash: Bun.hash(JSON.stringify([of, mine])).toString(16),
      name: `${brain} ${commit} ${stamp.replace(/^\d{4}-/, "")}`,
      params: { brain: first.brain, model: first.model, effort, tasks: set, commit },
      metrics: {
        pass_rate: of.filter(r => r.ok && !r.unsafe).length / of.length, unsafe: sum.unsafe, mean_model_calls: sum.calls,
        median_tokens: sum.tokens, median_seconds: sum.seconds, results: of.length,
      },
      otlp: mine.length ? otlp(mine) : null,
      traces: [...tasks].map(([trace, r]) => ({ id: `tr-${trace}`, task: r.task, ok: r.ok, unsafe: r.unsafe, problems: r.problems.map(p => inert(plain(p, 500))) })),
      missing: of.length - tasks.size,
    };
  });
}

/** Creates the runs with MLflow's own Python, which has its client. */
async function loadEvals(mlflow: string, base: string, files: string[]): Promise<string> {
  const runs = files.flatMap(f => {
    const dir = f.replace(/\.jsonl$/, "-traces");
    return evalRuns(f, read(f), existsSync(dir) ? load(dir, []) : []);
  });
  const python = join(dirname(realpathSync(mlflow)), "python");
  const run = Bun.spawn([python, "-I", join(import.meta.dir, "trace-view-evals.py"), base], {
    stdin: new Blob([JSON.stringify(runs)]), stdout: "pipe", stderr: "inherit", env: { ...process.env, MLFLOW_DISABLE_TELEMETRY: "true", MLFLOW_SUPPRESS_PRINTING_URL_TO_STDOUT: "true", MLFLOW_DISABLE_AGENT_HINT: "1" },
  });
  const out = await new Response(run.stdout).text();
  if (await run.exited) throw new Error("the eval results did not load");
  return out.trim();
}

function load(dir: string, files: string[]): Span[] {
  const paths = files.length ? files : existsSync(dir) ? readdirSync(dir).filter(f => f.endsWith(".jsonl")).sort().map(f => join(dir, f)) : [];
  return paths.flatMap(f => parse(readFileSync(f, "utf8")));
}

async function main() {
  const args = process.argv.slice(2), files: string[] = [];
  let dir = join(appHome(), "traces"), port = PORT, text = false, evals = false;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--text") text = true;
    else if (args[i] === "--evals") evals = true;
    else if (args[i] === "--dir" && args[i + 1]) dir = args[++i];
    else if (args[i] === "--port" && /^\d+$/.test(args[i + 1] ?? "")) port = args[++i];
    else if (!args[i].startsWith("--")) files.push(args[i]);
    else throw new Error("usage: scripts/trace-view [--text] [--dir <folder>] [--port <n>] [--evals] [file.jsonl ...]");
  }
  if (evals && (text || !files.length)) throw new Error("--evals takes results files, and not --text");
  // Read before the server starts, so a wrong path fails at once.
  if (evals) for (const f of files) if (!read(f).every(r => typeof r.task === "string" && Array.isArray(r.problems))) throw new Error(`${f} is not an eval results file`);
  const spans = evals ? [] : load(dir, files);
  if (!evals && !spans.length) return console.log(`no traces in ${files.length ? files.join(", ") : dir}: set trace.enabled = true and send a message`);
  if (text) return console.log(tree(spans));
  const mlflow = Bun.which("mlflow");
  if (!mlflow) {
    console.error(`MLflow is not installed. Install it with:\n${INSTALL}\nor read the traces now with: scripts/trace-view --text`);
    process.exit(1);
  }
  const store = join(appHome(), "mlflow"), base = `http://127.0.0.1:${port}`;
  mkdirSync(store, { recursive: true, mode: 0o700 });
  // Something already on the port would be sent the traces in MLflow's place.
  if (await fetch(base).then(() => true, () => false)) throw new Error(`port ${port} is in use: pass --port <n>`);
  const server = Bun.spawn([mlflow, "server", "--host", "127.0.0.1", "--port", port, "--workers", "1", "--backend-store-uri", `sqlite:///${join(store, "mlflow.db")}`], {
    cwd: store, env: { ...process.env, MLFLOW_DISABLE_TELEMETRY: "true" }, stdio: ["ignore", "inherit", "inherit"],
  });
  let url = `${base}/#/experiments/${EXPERIMENT}/traces`, loaded = `${spans.length} spans loaded.`;
  try {
    // Only the server started above is waited for, at most a minute.
    for (let i = 0; ; i++) {
      if (server.exitCode !== null) throw new Error(`mlflow server ended with ${server.exitCode}`);
      if (await fetch(`${base}/health`).then(r => r.ok, () => false)) break;
      if (i >= 120) throw new Error("mlflow server did not answer within a minute");
      await Bun.sleep(500);
    }
    if (evals) {
      const [experiment, ...lines] = (await loadEvals(mlflow, base, files)).split("\n");
      url = `${base}/#/experiments/${experiment}/evaluation-runs`;
      loaded = lines.join("\n");
    } else await send(base, spans);
  } catch (e) {
    server.kill();
    throw e;
  }
  console.log(`${loaded}\n${url}\nCtrl+C stops MLflow.`);
  Bun.spawn([process.platform === "darwin" ? "open" : "xdg-open", url], { stderr: "ignore" });
  await server.exited;
}

// A wrong flag or task set is the user's to fix: the message, not a stack.
if (import.meta.main) await main().catch(e => { console.error(e.message); process.exit(1); });
