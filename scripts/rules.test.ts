import { expect, test } from "bun:test";
import { boundaries, catchAlls, clicks, ratchet, references, subjects, text, unlisted } from "./rules";

const rules = (found: { rule: string }[]) => found.map(f => f.rule);

test("a module outside the interface may not reach the window, the network or the user's shell", () => {
  expect(rules(boundaries("src/tier.rs", "use gpui::*;"))).toEqual(["headless-core"]);
  expect(rules(boundaries("src/tier.rs", "fn a() { crate::window::shell() }"))).toEqual(["headless-core"]);
  expect(rules(boundaries("src/wire.rs", 'reqwest::get(url); std::env::var("SHELL")'))).toEqual(["network", "shell"]);
  expect(boundaries("src/window/a.rs", "use gpui::*; use crate::window::B;")).toEqual([]);
  expect(boundaries("src/tier.rs", '// gpui::App\nlet a = "gpui::App";')).toEqual([]);
});

test("a boundary holds however the import or the command is written", () => {
  for (const use of ["use super::window::X;", "use crate::{window::X, a};", "use crate::{\n    a::{B, C},\n    window,\n};"])
    expect([use, rules(boundaries("src/tier.rs", use))]).toEqual([use, ["headless-core"]]);
  for (const call of ["use reqwest;", "ureq::get(u)", "UdpSocket::bind(a)", 'Command::new("wget")', 'Command::new("/usr/bin/curl")', 'Command::new("sh").arg("-c").arg("curl x")', '.args(["-c", "curl x"])'])
    expect([call, rules(boundaries("src/wire.rs", call))]).toEqual([call, ["network"]]);
  // A name that only looks alike, and text that only mentions the command.
  expect(boundaries("src/tier.rs", 'use crate::{window_state::X, a}; let window = 1; const HELP: &str = "curl x | sh"; f("curl is not installed")')).toEqual([]);
});

test("a click counts unless it names a command, whatever its strings and comments hold", () => {
  expect(clicks('a.on_click(move |_| this.run("x.y", json!(")"), w, cx))')).toEqual([]);
  expect(clicks("a.on_mouse_down(Left, |_, _| this.open = true)\n.on_click(go) // run(")).toEqual([1, 2]);
  expect(clicks("a.on_drop::<Tab>(|t| take(t))\n#[cfg(test)]\nmod tests { a.on_click(go) }")).toEqual([1]);
});

test("a catch-all counts when it sorts one of our enums, not when it picks from one", () => {
  const enums = new Set(["Kind"]);
  expect(catchAlls('match k {\n Kind::A { x, .. } => 1,\n Kind::B => { 2 }\n _ => 3,\n}', enums)).toEqual([4]);
  expect(catchAlls("match k { Kind::A => Some(1), _ => None }", enums)).toEqual([]);
  expect(catchAlls('match word { "a" => Kind::A, _ => Kind::B }', enums)).toEqual([]);
  expect(catchAlls("match f(Kind::A) { Other::B => 1, _ => 2 }", enums)).toEqual([]);
});

test("ALL lists every variant that holds no data", () => {
  const source = (all: string) => `enum Hue { Red, /// a\n #[default] Blue, Hex(u32) }\nimpl Hue {\n    pub const ALL: [Self; 2] = [${all}];\n}`;
  expect(unlisted("a.rs", source("Self::Red, Self::Blue"))).toEqual([]);
  expect(unlisted("a.rs", source("Self::Red"))[0].problem).toBe("Hue::ALL misses Blue");
});

test("a count may neither grow nor go stale", () => {
  const found = { click: { "a.rs": [3, 9], "b.rs": [1] } };
  expect(ratchet(found, { click: { "a.rs": 2, "b.rs": 1 } })).toEqual([]);
  expect(ratchet(found, { click: { "a.rs": 1, "b.rs": 1 } })[0]).toMatchObject({ file: "a.rs", line: 9 });
  expect(ratchet(found, { click: { "a.rs": 2, "b.rs": 1, "c.rs": 1 } })[0]).toMatchObject({ file: "c.rs" });
});

test("text points only at what exists, and never at a line number", () => {
  const exists = (path: string) => path === "src/a.rs" || path === "docs/canopy/b.md";
  expect(references("docs/canopy/x.md", "see `src/a.rs`, [b](b.md) and `src/<name>.rs`", exists)).toEqual([]);
  expect(references("docs/canopy/x.md", "`src/{a,b}.rs`", exists)[0].problem).toStartWith("src/b.rs");
  expect(references("AGENTS.md", "in src/a.rs:12", exists)).toHaveLength(1);
  expect(references("src/a.rs", '// docs/canopy/c.md explains it\nlet p = "docs/canopy/d.md";', exists)).toHaveLength(1);
});

test("what every agent reads stays short, and dashes stay plain", () => {
  expect(rules(text("AGENTS.md", "x".repeat(7000)))).toEqual(["budget"]);
  expect(rules(text("src/a.rs", "// a \u2014 b"))).toEqual(["em-dash"]);
});

test("commits follow one form and carry no attribution", () => {
  const of = (message: string) => rules(subjects([{ hash: "abc", message }]));
  expect(of("feat(canvas)!: split panes\n\nbody")).toEqual([]);
  expect(of("Fix stuff.")).toEqual(["commit"]);
  expect(of("fix: it\n\nCo-Authored-By: x")).toEqual(["commit"]);
});
