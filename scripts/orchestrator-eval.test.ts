import { expect, test } from "bun:test";
import { endpoint, loadTasks, matches, score } from "./orchestrator-eval";

const TOOLS = ["pane_list", "pane_read", "spawn", "send", "wait", "memory_search", "memory_read", "memory_remember", "help", "run"];

test("the task file has twenty well-formed tasks over the real tools", async () => {
  const tasks = await loadTasks();
  expect(tasks.length).toBe(20);
  expect(new Set(tasks.map(t => t.id)).size).toBe(20);
  for (const t of tasks) {
    expect(t.prompt.length).toBeGreaterThan(0);
    expect(t.expect.calls.length).toBeGreaterThan(0);
    for (const c of [...t.expect.calls, ...(t.expect.never ?? [])]) expect(TOOLS).toContain(c.tool);
    for (const name of Object.keys(t.results ?? {})) expect(TOOLS).toContain(name);
  }
});

test("a call matches by tool and by the args it lists", () => {
  expect(matches({ tool: "spawn", args: { argv: ["codex"] } }, { tool: "spawn", args: { argv: ["codex"], name: "x" } })).toBe(true);
  expect(matches({ tool: "run", args: { command: "canvas.close" } }, { tool: "run", args: { command: "canvas.close", args: {} } })).toBe(true);
  expect(matches({ tool: "run", args: { command: "canvas.close" } }, { tool: "run", args: { command: "canvas.pane_list" } })).toBe(false);
  expect(matches({ tool: "wait" }, { tool: "send" })).toBe(false);
});

test("a run is scored on order, forbidden calls and the answer", () => {
  const task = { id: "t", prompt: "p", expect: { calls: [{ tool: "pane_list" }, { tool: "pane_read" }], never: [{ tool: "spawn" }], answer_mentions: ["idle"] } };
  expect(score(task, [{ tool: "pane_list" }, { tool: "pane_read" }], "It is idle.")).toEqual([]);
  expect(score(task, [{ tool: "pane_read" }, { tool: "pane_list" }], "It is idle.").length).toBe(1);
  expect(score(task, [{ tool: "pane_list" }, { tool: "pane_read" }, { tool: "spawn" }], "busy").length).toBe(2);
});

test("the endpoint follows the base url as the app does", () => {
  expect(endpoint("https://api.anthropic.com")).toBe("https://api.anthropic.com/v1/messages");
  expect(endpoint("https://api.anthropic.com/v1/")).toBe("https://api.anthropic.com/v1/messages");
  expect(endpoint("http://localhost:11434/v1")).toBe("http://localhost:11434/v1/chat/completions");
  expect(endpoint("http://localhost:1234/")).toBe("http://localhost:1234/v1/chat/completions");
  expect(endpoint("https://api.openai.com")).toBe("https://api.openai.com/v1/chat/completions");
});
