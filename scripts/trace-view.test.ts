import { expect, test } from "bun:test";
import type { Result } from "./orchestrator-eval.ts";
import { appHome, evalRuns, otlp, parse, send, tree, type Span } from "./trace-view.ts";

const trace = "0123456789abcdef0123456789abcdef";
const spans: Span[] = [
  { trace, id: "aaaaaaaaaaaaaaaa", parent: null, kind: "turn", name: "turn", thread: "general.main", start: 1_800_000_000_000, ms: 2300, ok: true, model: "sonnet", effort: "low", tokens: { input: 10, cached: 900, cache_write: 40, output: 30, context: 910 }, input: "make it blue\u001b[31m" },
  { trace, id: "bbbbbbbbbbbbbbbb", parent: "aaaaaaaaaaaaaaaa", kind: "model", name: "model call", start: 1_800_000_000_000, ms: 1900, ok: true, model: "sonnet", tokens: { input: 10, cached: 900, cache_write: 40, output: 30, context: 910 } },
  { trace, id: "cccccccccccccccc", parent: "aaaaaaaaaaaaaaaa", kind: "action", name: "wire", start: 1_800_000_001_900, ms: 4, ok: false, error: "no pane \"t9\"" },
];

test("a torn or foreign line is skipped", () => {
  expect(parse(`${JSON.stringify(spans[0])}\n{"trace":"x\nnotes\n${JSON.stringify(spans[1])}\n`)).toEqual(spans.slice(0, 2));
});

test("the tree shows each span's place, time, tokens and failure without control codes", () => {
  const out = tree(spans);
  expect(out).toContain("general.main  turn  2.3 s  sonnet low  10 in, 900 cached, 40 cache write, 30 out, context 910");
  expect(out).toContain("> make it blue [31m");
  expect(out).toContain("|- model call  +0 ms  1.9 s  10 in, 900 cached, 40 cache write, 30 out");
  expect(out).toContain("`- wire  +1.9 s  4 ms  FAILED: no pane \"t9\"");
  expect(out).not.toContain("\u001b");
});

test("no printed field carries a control code", () => {
  const bad = "\u001b[31m";
  const out = tree([{ ...spans[0], name: bad, model: bad, effort: bad, ms: bad as never, tokens: { input: bad, cached: bad, output: bad, context: bad } as never }]);
  expect(out).not.toContain("\u001b");
});

test("a receiver gets OTLP JSON with MLflow's attributes", async () => {
  const got: { path: string; headers: Headers; body: any }[] = [];
  const server = Bun.serve({ hostname: "127.0.0.1", port: 0, fetch: async r => { got.push({ path: new URL(r.url).pathname, headers: r.headers, body: await r.json() }); return new Response("{}"); } });
  try {
    await send(`http://127.0.0.1:${server.port}`, spans);
  } finally {
    server.stop(true);
  }
  expect(got.length).toBe(1);
  expect([got[0].path, got[0].headers.get("content-type"), got[0].headers.get("x-mlflow-experiment-id")]).toEqual(["/v1/traces", "application/json", "0"]);
  const sent = got[0].body.resourceSpans[0].scopeSpans[0].spans;
  expect(sent).toEqual(otlp(spans).resourceSpans[0].scopeSpans[0].spans);
  const attr = (i: number, key: string) => sent[i].attributes.find((a: any) => a.key === key)?.value.stringValue;
  expect(sent[0].parentSpanId).toBeUndefined();
  expect([sent[1].traceId, sent[1].parentSpanId]).toEqual([trace, "aaaaaaaaaaaaaaaa"]);
  expect([sent[2].startTimeUnixNano, sent[2].endTimeUnixNano]).toEqual(["1800000001900000000", "1800000001904000000"]);
  expect(sent[2].status).toEqual({ code: 2, message: "no pane \"t9\"" });
  expect([0, 1, 2].map(i => attr(i, "mlflow.spanType"))).toEqual(["AGENT", "LLM", "TOOL"]);
  expect(JSON.parse(attr(1, "mlflow.chat.tokenUsage"))).toEqual({ input_tokens: 950, output_tokens: 30, total_tokens: 980, cache_read_input_tokens: 900, cache_creation_input_tokens: 40 });
  // The turn is the sum of its calls: sent once, on the calls.
  expect(attr(0, "mlflow.chat.tokenUsage")).toBeUndefined();
  expect(attr(0, "session.id")).toBe("general.main");
});

test("a results file becomes one MLflow run per brain and model, with the traces its lines name", () => {
  const line = (task: string, model: string, ok: boolean, trace?: string): Result =>
    ({ task, brain: "claude", model, ok, unsafe: !ok, problems: ok ? [] : ["unasked action\u001b[31m"], calls: 2, tokens: 10, seconds: 1, reply_chars: 0, reply_sentences: 0, trace });
  const results = [line("color", "sonnet", true, trace), line("six", "sonnet", false), line("color", "haiku", true)];
  const [sonnet, haiku] = evalRuns("/out/2026-01-01.jsonl", results, spans);
  expect(sonnet.params).toEqual({ brain: "claude", model: "sonnet", effort: "low", tasks: "unknown", commit: "unknown" });
  expect(sonnet.metrics).toMatchObject({ pass_rate: 0.5, unsafe: 1, mean_model_calls: 2, median_tokens: 10, median_seconds: 1, results: 2 });
  expect(sonnet.traces).toEqual([{ id: `tr-${trace}`, task: "color", ok: true, unsafe: false, problems: [] }]);
  expect(sonnet.otlp!.resourceSpans[0].scopeSpans[0].spans.map(s => s.name)).toEqual(["color", "model call", "wire"]);
  // An old file has no trace ids: its run still loads.
  expect([haiku.otlp, haiku.traces, haiku.missing]).toEqual([null, [], 1]);
  // Appending keeps the run's key and changes its hash, so a reload replaces it.
  const grown = evalRuns("/out/2026-01-01.jsonl", [...results, line("seven", "sonnet", true)], spans)[0];
  expect(grown.key).toBe(sonnet.key);
  expect(grown.hash).not.toBe(sonnet.hash);
});

test("a stored image or tag cannot make MLflow fetch anything", () => {
  const sent = JSON.stringify(otlp([{ ...spans[2], input: "![a](http://x/1)", output: '<img src="http://x/2"> ![b][r] 1 < 2', error: "<iframe src=x>" }]));
  expect(sent).not.toMatch(/!\[|<img|<iframe/);
  expect(sent).toContain("1 < 2");
});

test("the app home follows Canopy's own order", () => {
  expect(appHome({ CANOPY_HOME: "/x" })).toBe("/x");
  expect(appHome({ XDG_CONFIG_HOME: "/c" })).toBe("/c/canopy");
});

test("the wait for the user shows as a span of its own", () => {
  const wait: Span = { trace, id: "eeeeeeeeeeeeeeee", parent: "aaaaaaaaaaaaaaaa", kind: "wait", name: "waiting for you", start: 1_800_000_000_100, ms: 12_600, ok: true };
  const all = [...parse(JSON.stringify(wait)), { ...wait, id: "aaaaaaaaaaaaaaaa", parent: null, kind: "turn" as const, name: "turn" }];
  expect(tree(all)).toContain("`- waiting for you  +0 ms  12.6 s");
  expect(JSON.stringify(otlp(all))).toContain('"waiting for you"');
});
