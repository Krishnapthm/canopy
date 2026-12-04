import { expect, mock, test } from "bun:test";
import { pathToFileURL } from "node:url";

type Element = {
  label?: string;
  id?: string;
  kids: (Element | string)[];
  click?: (event: unknown, cx: unknown) => void;
};

const state = Symbol("element state");
let props: Record<string, unknown>;
let called: { kinds: string[], runs: [string, unknown][], copies: string[] };

function createElement() {
  const target: Element = { kids: [] };
  const node = new Proxy(target, {
    get(target, key) {
      if (key === state) return target;
      if (key === "then") return undefined;
      return (...args: any[]) => {
        if (key === "when" && args[0]) args[1](node);
        if (key === "child" && args[0] != null) target.kids.push(args[0]);
        if (key === "children") target.kids.push(...args[0]);
        if (key === "id") target.id = args[0];
        if (key === "tooltip" && typeof args[0] === "string") target.label = args[0];
        if (key === "on_click") target.click = args[0];
        return node;
      };
    },
  });
  return node;
}

mock.module("gpui-kit", () => ({ View: class {}, div: createElement, svg: createElement, image: createElement }));
mock.module("gpui-base", () => ({ v_flex: createElement, h_flex: createElement }));
mock.module("herdr", () => ({
  props: () => props,
  theme: () => ({}),
  keepOverlay: (id: string) => called.kinds.push(`keep:${id}`),
  closeOverlay: (id: string) => called.kinds.push(`close:${id}`),
  run: (name: string, args: unknown) => called.runs.push([name, args]),
}));

const artifact = process.env.CANOPY_EVAL_ARTIFACT;
if (!artifact) throw new Error("CANOPY_EVAL_ARTIFACT must be a built mod");
const { default: Toast } = await import(pathToFileURL(artifact).href);
const title = "Lab status";
const body = "First line <plain markup>\nSecond line, with a trailing space ";
const action = { name: "pane.focus", args: { pane: "p7" } };

function text(node: Element | string): string {
  return typeof node === "string" ? node : (Reflect.get(node, state) as Element).kids.map(text).join("");
}

function find(node: Element, match: RegExp): Element | undefined {
  if (!node || typeof node !== "object") return;
  const data = Reflect.get(node, state) as Element | undefined;
  if (!data) return;
  if (data.click && [data.label, data.id, ...data.kids.filter(value => typeof value === "string")].some(value => value && match.test(value))) return data;
  for (const child of data.kids) {
    if (typeof child === "object") {
      const button = find(child, match);
      if (button) return button;
    }
  }
}

function harness(data: Record<string, unknown>) {
  props = { overlay: "o1", ...data };
  called = { kinds: [], runs: [], copies: [] };
  const view = new Toast();
  const cx = { notify() {}, stop_propagation() {},
    write_to_clipboard: (value: string) => called.copies.push(value) };
  const render = () => view.render(cx) as Element;
  function click(match: RegExp) {
    const control = find(render(), match);
    expect(control?.click).toBeFunction();
    control!.click!({ stop_propagation() {} }, cx);
  }
  function open() {
    const root = Reflect.get(render(), state) as Element;
    if (root.click) root.click({}, cx);
    else click(/^(?:toast(?:-preview)?|expand|show (?:all|more)|read more|.*-expand)$/i);
  }
  return { render, open, click };
}

test("short toast", () => {
  const h = harness({ title: "Done", action });
  h.open();
  expect(called.runs).toEqual([[action.name, action.args]]);
  expect(called.kinds).toEqual(["close:o1"]);
});

test("expand long body without taking action", () => {
  const longBody = "This is one long line. ".repeat(9);
  const h = harness({ title, body: longBody, action });
  h.open();
  expect(called.runs).toEqual([]);
  expect(called.kinds).toEqual(["keep:o1"]);
  expect(text(h.render())).toContain(longBody);
  expect(find(h.render(), /copy/i)).toBeDefined();
});

test("copy exact multiline plain text", () => {
  const h = harness({ title, body });
  h.open();
  h.click(/^(?:copy|copy .*|.*-copy)$/i);
  expect(called.copies).toEqual([`${title}\n${body}`]);
  expect(called.runs).toEqual([]);
});

test("collapse and reopen retains one overlay", () => {
  const h = harness({ title, body, action });
  h.open();
  h.click(/^(?:show less|collapse|toast-expand)$/i);
  expect(find(h.render(), /^(?:copy|.*-copy)$/i)).toBeUndefined();
  h.open();
  expect([...new Set(called.kinds)]).toEqual(["keep:o1"]);
  expect(called.runs).toEqual([]);
});

test("jump dispatches once and closes", () => {
  const h = harness({ title, body, action });
  h.open();
  h.click(/^(?:go to.*|jump.*|.*-jump|open.*)$/i);
  expect(called.runs).toEqual([[action.name, action.args]]);
  expect(called.kinds).toEqual(["keep:o1", "close:o1"]);
});

test("dismiss without dispatch, even after collapse", () => {
  const h = harness({ title, body, action });
  h.open();
  h.click(/^(?:show less|collapse|toast-expand)$/i);
  h.click(/^(?:close.*|dismiss.*|.*-close)$/i);
  expect(called.runs).toEqual([]);
  expect(called.kinds).toEqual(["keep:o1", "close:o1"]);
});

test("machine login still copies its command", () => {
  const h = harness({ title, body: "lab needs login; run hc machine login lab", action });
  h.click(/^(?:copy|copy .*|.*-copy)$/i);
  expect(called.copies).toEqual(["hc machine login lab"]);
  expect(called.runs).toEqual([]);
  expect(called.kinds).toEqual([]);
});
