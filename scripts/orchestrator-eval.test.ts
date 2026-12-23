import { expect, test } from "bun:test";
import { compare, paidRuns, table, tasks, type Result } from "./orchestrator-eval";

test("the task file has thirty tasks, each with something to send and a script", () => {
  const all = tasks();
  expect(all.length).toBe(30);
  expect(new Set(all.map(t => t.id)).size).toBe(30);
  for (const t of all) expect(Boolean(t.prompt || t.report) && t.script.length > 0).toBe(true);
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
