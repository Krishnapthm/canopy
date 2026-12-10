import { expect, test } from "bun:test";
import { readFile } from "node:fs/promises";

const source = (await readFile(new URL("../defaults/mods/quick-commands/main.js", import.meta.url), "utf8"))
  .replace(/^import .*;\n/gm, "")
  .replace("export default class QuickCommands", "class QuickCommands")
  .replace(/^export /gm, "");

const stubs = [
  "div", "h_flex", "v_flex", "InputState", "appHome", "readTextFile", "writeTextFile", "exec", "hc", "home",
  "terminals", "spaces", "canvasPanes", "placement", "props", "shared", "setShared", "nextCommand",
  "notify", "run", "openOverlay", "closeOverlay", "theme", "ui", "settings",
];
const { parseCommands, serialize, newId, running, commandTerminals, terminalFor, stateOf, finishes, resolve, shellArgv, commandTerminal, runningFor } =
  new Function("View", ...stubs, source + "\nreturn { parseCommands, serialize, newId, running, commandTerminals, terminalFor, stateOf, finishes, resolve, shellArgv, commandTerminal, runningFor };")(
    class {}, ...stubs.map(() => () => {}),
  );

const command = { id: "api", name: "Compose Up", run: "docker compose up" };

test("parseCommands accepts a missing file and reports invalid JSON or a missing array", () => {
  expect(parseCommands(null)).toEqual({ commands: [], error: null });
  expect(parseCommands("{").error).toMatch(/^quick-commands\.json:/);
  expect(parseCommands("{}")).toEqual({ commands: [], error: 'quick-commands.json: expected {"commands": [...]}' });
});

test("parseCommands rejects invalid fields and case-insensitive duplicate names", () => {
  for (const [field, value] of [
    ["id", "API"], ["run", "one\ntwo"], ["name", "  "], ["name", "a".repeat(41)],
  ] as const) {
    const result = parseCommands(serialize([{ ...command, [field]: value }]));
    expect(result.commands).toEqual([]);
    expect(result.error?.startsWith("commands[0]." + field + ":")).toBe(true);
  }
  expect(parseCommands(serialize([command, { ...command, name: "Other" }])).error)
    .toBe('commands[1].id: duplicate "api"');
  expect(parseCommands(serialize([command, { ...command, id: "other", name: "compose up" }])).error)
    .toBe('commands[1].name: duplicate "compose up"');
});

test("parseCommands trims text, ignores unknown keys, and round-trips serialized commands", () => {
  expect(parseCommands('{"commands":[{"id":"api","name":" Compose Up ","run":" docker compose up "}]}'))
    .toEqual({ commands: [command], error: null });
  expect(parseCommands('{"commands":[{"id":"api","name":"Compose Up","run":"docker compose up","pinned":true}]}').commands)
    .toEqual([command]);
  const commands = [command];
  const text = serialize(commands);
  expect(text).toBe(JSON.stringify({ commands }, null, 2) + "\n");
  expect(parseCommands(text)).toEqual({ commands, error: null });
});

test("newId allocates the first unused slug", () => {
  expect(newId("Compose Up!", [])).toBe("compose-up");
  expect(newId("Compose Up!", ["compose-up"])).toBe("compose-up-2");
  expect(newId("Compose Up!", ["compose-up", "compose-up-2"])).toBe("compose-up-3");
  expect(newId("!!!", [])).toBe("cmd");
  expect(newId("a".repeat(32), [])).toBe("a".repeat(24));
});

test("running checks the foreground pid and falls back to program type", () => {
  expect(running({ foreground: { pid: 11 }, pid: 10 })).toBe(true);
  expect(running({ foreground: { pid: 10 }, pid: 10 })).toBe(false);
  expect(running({ program: { shell: false } })).toBe(false);
  expect(running({ foreground: {}, program: { shell: false } })).toBe(true);
  expect(running({ foreground: {}, program: { shell: true } })).toBe(false);
});

// A live local terminal with an idle shell by default.
function terminal(address: string, created_ms: number, id = "api", space = "sp1") {
  return { address, state: "live", created_ms, pid: 10, foreground: { pid: 10 },
    labels: { "canopy.command": id, "canopy.command.space": space } };
}

test("terminalFor picks the oldest live terminal for the command and space", () => {
  const oldest = terminal("t1", 10);
  const later = terminal("t2", 20);
  const otherSpace = terminal("t3", 5, "api", "sp2");
  const otherCommand = terminal("t4", 5, "web");
  const list = [later, otherSpace, otherCommand, { ...terminal("t5", 0), state: "finished" },
    terminal("t6", 0, ""), oldest];
  expect(commandTerminals(list)).toEqual([later, otherSpace, otherCommand, oldest]);
  expect(terminalFor(list, "api", "sp1")).toBe(oldest);
  expect(terminalFor(list, "api", "sp9")).toBeNull();
  expect(stateOf(oldest)).toBe("done");
  expect(stateOf({ ...oldest, foreground: { pid: 11 } })).toBe("running");
  expect(stateOf(null)).toBe("off");
});

test("finishes only announces jobs that became idle with no pane", () => {
  const idle = terminal("t1", 10);
  const busy = { ...idle, foreground: { pid: 11 } };
  const shown = new Set<string>();
  expect(finishes(null, [idle], shown).done).toEqual([]);
  const { next, done } = finishes(null, [busy], shown);
  expect(next).toEqual(new Map([["t1", true]]));
  expect(done).toEqual([]);
  expect(finishes(next, [idle], shown)).toEqual({ next: new Map([["t1", false]]), done: [idle] });
  expect(finishes(next, [idle], new Set(["t1"])).done).toEqual([]);
  expect(finishes(next, [], shown)).toEqual({ next: new Map(), done: [] });
});

test("resolve looks up by id or case-insensitive name and uses the first existing space", () => {
  const spaces = [{ id: "sp1", active: true }, { id: "sp2" }, { id: "sp3" }, { id: "sp4" }];
  const list = [{ address: "t1", labels: { "herdr.space": "sp3" } }];
  const panes = [{ id: "t1", space: "sp2" }, { id: "p1", space: "sp2" }];
  expect(resolve({ id: "api", terminal: "t1", space: "sp4" }, [command], spaces, list, panes))
    .toEqual({ command, space: "sp4" });
  expect(resolve({ name: "COMPOSE UP", terminal: "t1", space: "closed" }, [command], spaces, list, panes))
    .toEqual({ command, space: "sp3" });
  expect(resolve({ id: "api", terminal: "p1" }, [command], spaces, list, panes)).toEqual({ command, space: "sp2" });
  expect(resolve({ id: "api" }, [command], spaces, list, panes)).toEqual({ command, space: "sp1" });
  expect(resolve({ name: "Unknown" }, [command], spaces, list, panes)).toEqual({ error: "No quick command named Unknown" });
  expect(resolve({ id: "api", terminal: "t1" }, [command], [], list, panes)).toEqual({ error: "No space to run it in" });
});

test("shellArgv passes the command as an argument to an interactive login shell", () => {
  expect(shellArgv("/bin/zsh", command.run))
    .toEqual(["/bin/zsh", "-lic", 'eval "$1"; exec "$0" -li', "/bin/zsh", command.run]);
  expect(shellArgv("/opt/homebrew/bin/fish", command.run))
    .toEqual(["/opt/homebrew/bin/fish", "-lic", "eval $argv[1]; exec (status fish-path) -li", command.run]);
});

test("commandTerminal prefers a running terminal in any space over the active space's idle one", () => {
  const idle = terminal("t1", 10);
  const busyElsewhere = { ...terminal("t2", 20, "api", "sp2"), foreground: { pid: 11 } };
  expect(commandTerminal([idle, busyElsewhere], "api", "sp1")).toBe(busyElsewhere);
  expect(commandTerminal([idle], "api", "sp1")).toBe(idle);
  expect(commandTerminal([idle], "api", "sp2")).toBeNull();
});

test("runningFor words the time since the start stamp, and only while running", () => {
  const busy = (started: string | undefined) => ({ ...terminal("t1", 0), foreground: { pid: 11 },
    labels: { "canopy.command": "api", ...(started ? { "canopy.command.started": started } : {}) } });
  expect(runningFor(busy("1000"), 1000 + 12 * 1000)).toBe("Running for 12 sec");
  expect(runningFor(busy("1000"), 1000 + 12 * 60000)).toBe("Running for 12 min");
  expect(runningFor(busy("1000"), 1000 + 3 * 3600000 + 5 * 60000)).toBe("Running for 3 h 5 min");
  expect(runningFor(busy(undefined), 5000)).toBeNull();
  expect(runningFor(busy("junk"), 5000)).toBeNull();
  expect(runningFor({ ...busy("1000"), foreground: { pid: 10 } }, 5000)).toBeNull();
  // A command that never ran has no terminal; its row must still render.
  expect(runningFor(null, 5000)).toBeNull();
});
