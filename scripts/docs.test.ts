// Modified for Canopy.
import { describe, expect, test } from "bun:test";
import { checkExample, checkMarkdown, unknownNames, commandPage, type Reference } from "./docs";

const ref: Reference = {
  help: "Usage:\n  canopy status\n  canopy ls\n  canopy do <command> [args]\n  canopy commands\n  canopy --skill\n  canopy --version\n",
  commands: [{ name: "pane.split", about: "Split a pane.", args: [{ name: "direction", required: true }] }],
};

describe("CLI examples", () => {
  test("validates commands and named arguments without executing examples", () => {
    for (const source of ["canopy", "canopy ls", "canopy --help", "canopy --skill", "canopy do pane.split --direction right", `canopy do pane.split '{"direction":"right"}'`]) {
      expect(checkExample(source, ref)).toEqual([]);
    }
    expect(checkExample("canopy wat", ref)).toEqual(["unknown command or flag: wat"]);
    expect(checkExample("canopy ls && canopy wat", ref)).toEqual(["unknown command or flag: wat"]);
    expect(checkExample("canopy --wat", ref)).toHaveLength(1);
    expect(checkExample("canopy ls --wat", ref)).toHaveLength(1);
    expect(checkExample("canopy do pane.wat", ref)).toHaveLength(1);
    expect(checkExample("canopy do pane.split --wat right", ref)).toHaveLength(1);
    expect(checkExample("canopy do pane.split --direction=right", ref)).toContain("unknown flag for do: --direction=right");
    expect(checkExample("canopy do pane.split --direction='right'", ref)).toContain("unknown flag for do: --direction=right");
    expect(checkExample('canopy ls "--wat"', ref)).toEqual(["unknown flag for ls: --wat"]);
    expect(checkExample('canopy do pane.split "--wat" right', ref)).toEqual(["unknown flag for do: --wat"]);
    expect(checkExample('canopy do pane.split "--direction" "right"', ref)).toEqual([]);
    expect(checkExample("canopy do pane.split --direction", ref)).toEqual(["missing value for --direction"]);
    // A shipped mod's action passes; an unknown mod's does not.
    const withMods = { ...ref, mods: ["quick-commands"] };
    expect(checkExample(`canopy do quick-commands.run '{"name":"api"}'`, withMods)).toEqual([]);
    expect(checkExample("canopy do nope.run", withMods)).toEqual(["unknown app command: nope.run"]);
  });

  test("ignores flags inside quotes and comments, and other programs", () => {
    expect(checkExample(`canopy do pane.split --direction '--not-a-flag' # --comment`, ref)).toEqual([]);
    expect(checkExample("curl --not-our-flag https://example.org", ref)).toEqual([]);
    expect(checkExample("canopy ls | other --not-our-flag", ref)).toEqual([]);
    expect(checkExample("canopy do pane.split --direction canopy", ref)).toEqual([]);
  });

  test("reports inline and fenced examples with file and line", () => {
    expect(checkMarkdown("README.md", "Text `canopy wat`.\n\n```sh\ncanopy ls --wat\n```", ref)).toEqual([
      "README.md:1: unknown command or flag: wat",
      "README.md:4: unknown flag for ls: --wat",
    ]);
    expect(checkMarkdown("docs/example.md", "~~~sh\ncanopy do pane.split \\\n  --wat right\n~~~", ref)).toEqual(["docs/example.md:2: unknown flag for do: --wat"]);
    expect(checkMarkdown("README.md", "Plain prose canopy wat is not code.", ref)).toEqual([]);
    expect(checkMarkdown("README.md", "```text\n└─ canopy   the window\n```\n\n```sh\ncanopy wat\n```", ref)).toEqual(["README.md:6: unknown command or flag: wat"]);
  });
});

test("command reference comes from the catalog", () => {
  const page = commandPage(ref.commands);
  expect(page.startsWith("---\ntitle: app commands\ndescription: Every action you can run with canopy do.\n---\n<!-- Generated")).toBe(true);
  expect(page).toContain("## `pane.split`");
  expect(page).toContain("| `direction` | yes |");
  expect(page).toContain("Split a pane.");
  expect(checkMarkdown("docs/site/content/commands.md", page, ref)).toEqual([]);
  expect(commandPage([{ name: "a.b", about: "Save <temp> as `<pane>`.", args: [] }])).toContain("Save &lt;temp> as `<pane>`.");
});

test("a documented name is a command, a setting or a section of them", () => {
  const ref = { help: "", commands: [{ name: "canvas.fit", about: "", args: [] }], settings: ["canvas.gap", "pane.header.height"] };
  expect(unknownNames("`canvas.fit {pane}` `canvas.gap` `pane.header` `canvas.json` `theme.colour` `ui.button(id)`", ref)).toEqual([]);
  expect(unknownNames("use `canvas.fitt` or `pane.header.hight`", ref)).toEqual(["no command or setting is called canvas.fitt", "no command or setting is called pane.header.hight"]);
});
