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
const { parseCommands, serialize, newId, running, commandTerminals, terminalFor, stateOf, exits, pickSpace, findCommand, shellArgv, rerunLine, commandTerminal, runningFor, commandLabels, scopeOf } =
  new Function("View", ...stubs, source + "\nreturn { parseCommands, serialize, newId, running, commandTerminals, terminalFor, stateOf, exits, pickSpace, findCommand, shellArgv, rerunLine, commandTerminal, runningFor, commandLabels, scopeOf };")(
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
    expect(result.error?.startsWith("quick-commands.json: commands[0]." + field + ":")).toBe(true);
  }
  expect(parseCommands(serialize([command, { ...command, name: "Other" }])).error)
    .toBe('quick-commands.json: commands[1].id: duplicate "api"');
  expect(parseCommands(serialize([command, { ...command, id: "other", name: "compose up" }])).error)
    .toBe('quick-commands.json: commands[1].name: duplicate "compose up"');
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

test("parseCommands keeps restart for global commands only and names the file", () => {
  const text = serialize([{ ...command, restart: true }]);
  expect(parseCommands(text).commands).toEqual([{ ...command, restart: true }]);
  expect(parseCommands(serialize([{ ...command, restart: false }])).commands).toEqual([command]);
  expect(parseCommands(text, { file: ".canopy/commands.json", global: false }).error)
    .toBe(".canopy/commands.json: commands[0].restart: only global commands restart on their own");
  expect(parseCommands(serialize([{ ...command, restart: "yes" }])).error).toMatch(/restart: must be true or false$/);
});

// A live local terminal with an idle shell by default; `space` makes it a space command.
function terminal(address: string, created_ms: number, id = "api", space?: string, extra: Record<string, string> = {}) {
  const labels: Record<string, string> = { "canopy.command": id, ...extra };
  if (space) Object.assign(labels, { "canopy.command.scope": "space", "canopy.command.space": space });
  return { address, state: "live", created_ms, pid: 10, foreground: { pid: 10 }, labels };
}

const globalRef = { id: "api", scope: "global" };
const spaceRef = (space: string) => ({ id: "api", scope: "space", space });

test("terminalFor keeps global and space commands apart, and older unscoped terminals count as global", () => {
  const oldest = terminal("t1", 10);
  const later = terminal("t2", 20);
  const inSpace = terminal("t3", 5, "api", "sp1");
  const otherCommand = terminal("t4", 5, "web");
  const list = [later, inSpace, otherCommand, { ...terminal("t5", 0), state: "finished" }, terminal("t6", 0, ""), oldest];
  expect(commandTerminals(list)).toEqual([later, inSpace, otherCommand, oldest]);
  expect(scopeOf(oldest)).toBe("global");
  expect(terminalFor(list, globalRef)).toBe(oldest);
  expect(terminalFor(list, spaceRef("sp1"))).toBe(inSpace);
  expect(terminalFor(list, spaceRef("sp2"))).toBeNull();
});

test("stateOf reads the recorded exit: an error fails, an interrupt or success is done, a new run is running", () => {
  const done = (exit: string) => terminal("t1", 1, "api", undefined, { "canopy.command.exit": exit });
  expect(stateOf(null)).toBe("off");
  expect(stateOf(terminal("t1", 1))).toBe("done");
  expect(stateOf(done("0"))).toBe("done");
  expect(stateOf(done("127"))).toBe("failed");
  expect(stateOf(done("130"))).toBe("done");
  expect(stateOf({ ...done("127"), foreground: { pid: 11 } })).toBe("running");
});

test("exits reports each run that ended once, after the baseline", () => {
  const run = (started: string, exit?: string) =>
    terminal("t1", 1, "api", undefined, { "canopy.command.started": started, ...(exit ? { "canopy.command.exit": exit } : {}) });
  const first = exits(null, [run("1", "1")]);
  expect(first.ended).toEqual([]);
  expect(exits(first.next, [run("1", "1")]).ended).toEqual([]);
  // A rerun that fails the same way, even if no listing saw it running in between.
  expect(exits(first.next, [run("2", "1")]).ended).toEqual([run("2", "1")]);
  const busy = exits(null, [run("3")]);
  expect(exits(busy.next, [run("3", "0")]).ended).toEqual([run("3", "0")]);
  // A command that fails before any listing saw it.
  expect(exits(busy.next, [terminal("t9", 2, "web", undefined, { "canopy.command.started": "4", "canopy.command.exit": "127" })]).ended.length).toBe(1);
});

test("pickSpace prefers the explicit, then the caller's, then the active space", () => {
  const spaces = [{ id: "sp1", active: true }, { id: "sp2" }, { id: "sp3" }, { id: "sp4" }];
  const list = [{ address: "t1", labels: { "herdr.space": "sp3" } }];
  const panes = [{ id: "t1", space: "sp2" }, { id: "p1", space: "sp2" }];
  expect(pickSpace({ terminal: "t1", space: "sp4" }, spaces, list, panes)).toBe("sp4");
  expect(pickSpace({ terminal: "t1", space: "closed" }, spaces, list, panes)).toBe("sp3");
  expect(pickSpace({ terminal: "p1" }, spaces, list, panes)).toBe("sp2");
  expect(pickSpace({}, spaces, list, panes)).toBe("sp1");
  expect(pickSpace({}, [], list, panes)).toBeUndefined();
});

test("findCommand looks up by id or name, the space's own list first", () => {
  const mine = { ...command, run: "make dev" };
  const lists = [{ scope: "space", commands: [mine] }, { scope: "global", commands: [command] }];
  expect(findCommand({ id: "api" }, lists)).toEqual({ command: mine, scope: "space" });
  expect(findCommand({ name: "COMPOSE UP" }, lists.slice(1))).toEqual({ command, scope: "global" });
  expect(findCommand({ name: "Unknown" }, lists)).toEqual({ error: "No quick command named Unknown" });
});

test("shellArgv and rerunLine record the exit status on the terminal", () => {
  const sh = 'hc label "$HC_TERMINAL_ID" canopy.command.exit=$? >/dev/null 2>&1';
  const fish = "hc label $HC_TERMINAL_ID canopy.command.exit=$status >/dev/null 2>&1";
  expect(shellArgv("/bin/zsh", command.run))
    .toEqual(["/bin/zsh", "-lic", '( eval "$1" ); ' + sh + '; exec "$0" -li', "/bin/zsh", command.run]);
  expect(shellArgv("/opt/homebrew/bin/fish", command.run))
    .toEqual(["/opt/homebrew/bin/fish", "-lic", "fish -c $argv[1]; " + fish + "; exec (status fish-path) -li", command.run]);
  // Quoted, so a comment or quote in the command can't swallow the recording.
  expect(rerunLine("/bin/zsh", "echo 'hi' # note")).toBe("( eval 'echo '\\''hi'\\'' # note' ); " + sh);
  expect(rerunLine("/usr/bin/fish", "echo 'hi'")).toBe("fish -c 'echo \\'hi\\''; " + fish);
});

test("commandLabels scope the terminal; only a space command names its space", () => {
  expect(commandLabels(globalRef, "Compose Up", 5)).toEqual(["--label", "canopy.command=api", "--label", "canopy.command.name=Compose Up",
    "--label", "canopy.command.scope=global", "--label", "canopy.command.started=5"]);
  expect(commandLabels(spaceRef("sp1"), "Compose Up", 5)).toContain("canopy.command.space=sp1");
});

test("commandTerminal prefers a running terminal over an idle one", () => {
  const idle = terminal("t1", 10);
  const busy = { ...terminal("t2", 20), foreground: { pid: 11 } };
  expect(commandTerminal([idle, busy], globalRef)).toBe(busy);
  expect(commandTerminal([idle], globalRef)).toBe(idle);
  expect(commandTerminal([idle], spaceRef("sp2"))).toBeNull();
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
