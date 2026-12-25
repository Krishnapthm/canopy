import { test, expect } from "bun:test";
import { readFile } from "node:fs/promises";

const source = (await readFile(new URL("../defaults/mods/note/main.js", import.meta.url), "utf8"))
  .replace(/^import .*;\n/gm, "").replace("export default class Note", "class Note");

// One open note over a pretend pane; `type` is a keystroke, `write` somebody else's change.
function note(text: string) {
  const pane = { id: "p1", props: { text } };
  let shown = structuredClone(pane);
  let value = "", change = () => {};
  const element: any = new Proxy({}, { get: () => () => element });
  const EditorState = { new: (o: { value: string }) => {
    value = o.value;
    return { value: () => value, set_value: (v: string) => { value = v; }, on: (_: string, f: () => void) => { change = f; } };
  } };
  const Note = new Function("View", "div", "Editor", "EditorState", "canvasPanes", "props", "run", "settings", "theme", `${source}; return Note;`)(
    class {}, () => element, { new: () => element }, EditorState, () => [shown], () => ({ pane: "p1" }),
    (_: string, args: { props: { text: string } }) => { pane.props.text = args.props.text; }, () => ({}), () => ({}));
  const view = new Note();
  view.init(null, null);
  return {
    pane,
    text: () => value,
    type: (more: string) => { value += more; change(); },
    write: (next: string) => { pane.props.text = next; },
    // The app publishes the panes a little after they change.
    publish: () => structuredClone(pane),
    show: (published = structuredClone(pane)) => { shown = published; view.render(); },
  };
}

test("an open note shows what someone else wrote", () => {
  const n = note("ideas");
  n.write("ideas\nship on Friday");
  n.show();
  expect(n.text()).toBe("ideas\nship on Friday");
});

test("a late copy of the note never takes back newer typing", () => {
  const n = note("a");
  n.type("b");
  const late = n.publish();
  n.type("c");
  n.show(late);
  expect(n.text()).toBe("abc");
  n.show();
  expect(n.text()).toBe("abc");
  n.write("a");
  n.show();
  expect(n.text()).toBe("a");
});
