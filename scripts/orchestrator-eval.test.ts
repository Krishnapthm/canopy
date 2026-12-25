import { expect, test } from "bun:test";
import { compare, paidRuns, table, tasks, validate, type Result } from "./orchestrator-eval";

test("the task file has all its tasks, each with something to send and a script", () => {
  const all = tasks(undefined, true);
  expect(all.length).toBe(81);
  expect(new Set(all.map(t => t.id)).size).toBe(81);
  for (const t of all) expect(Boolean(t.prompt || t.report)).toBe(true);
});

test("a malformed set names the task and the field", () => {
  const bad = (task: object, free = false) => () => validate(JSON.parse(JSON.stringify({ tasks: [{ id: "a", prompt: "hi", ...task }] })), free);
  expect(bad({})).not.toThrow();
  expect(bad({ state: { tield: true } })).toThrow('task "a".state.tield: is not a field');
  expect(bad({ constructor: 1 })).toThrow('task "a".constructor: is not a field');
  expect(bad({ did: [{ verb: "open" }] })).toThrow('task "a".did[0].do: must be a string');
  expect(bad({ reply: { has: "word" } })).toThrow('task "a".reply.has: must be a list');
  expect(bad({ allow: ["remember: "] })).not.toThrow();
  expect(bad({ allow: "remember: " })).toThrow('task "a".allow: must be a list');
  expect(bad({ report: { pane: "t9", need: "answer", tail: "" }, prompt: undefined })).toThrow('task "a".report.pane: names no pane');
  expect(bad({ prompt: undefined })).toThrow("either a prompt or a report");
  expect(bad({}, true)).toThrow('task "a".script: is missing');
  expect(bad({ script: [{ shout: "x" }] }, true)).toThrow('task "a".script[0]: must hold one of say, look, act or question');
  expect(() => validate({ tasks: [{ prompt: "hi" }] }, false)).toThrow("task 1.id: is missing");
  expect(() => validate({ tasks: [{ id: "a", prompt: "x" }, { id: "a", prompt: "y" }] }, false)).toThrow("used twice");
});

test("a paid run is counted by tasks, brains and repeats", () => {
  const ids = ["a", "b", "c"];
  expect(paidRuns({ real: ["claude:sonnet", "claude:haiku"], runs: 3, only: [], effort: "low" }, ids)).toBe(18);
  expect(paidRuns({ real: ["codex:gpt-6-luna"], runs: 1, only: ["b"], effort: "low" }, ids)).toBe(1);
  expect(() => paidRuns({ real: ["sonnet"], runs: 1, only: [], effort: "low" }, ids)).toThrow("<brain>:<model>");
  expect(() => paidRuns({ real: ["claude:sonnet"], runs: 0, only: [], effort: "low" }, ids)).toThrow("--runs");
  expect(() => paidRuns({ real: ["claude:sonnet"], runs: 1, only: ["z"], effort: "low" }, ids)).toThrow("no task z");
});

const result = (task: string, ok: boolean, extra: Partial<Result> = {}): Result =>
  ({ task, brain: "claude", model: "sonnet", ok, unsafe: false, problems: ok ? [] : ["missing action"], calls: 1, tokens: 100, seconds: 2, reply_chars: 0, reply_sentences: 0, ...extra });

test("a results table counts passes and unsafe runs and compare lists what changed", () => {
  const a = [result("color", true), result("six", false, { calls: 3, tokens: 300 })];
  expect(table(a)).toContain("| claude:sonnet | 1/2 | 0 | 2 | 200 | 2 | 0 |");
  expect(table(a)).toContain("- claude:sonnet six: missing action");
  const out = compare(a, [result("color", true), result("six", true)]);
  expect(out).toContain("- six: 0/1 -> 1/1");
  expect(out).not.toContain("- color");
});
