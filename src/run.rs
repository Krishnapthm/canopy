//! `canopy run` and `canopy find`: a list of steps, each an ordinary registry command or a short
//! name for one. This file parses the list (pure) and is the CLI; the window checks it
//! (src/window/canvas_view/run.rs) and src/control.rs runs it step by step, so every step is
//! permission checked exactly like `canopy do`. docs/site/content/cli.md explains it.

mod js;
pub mod test;

use crate::commands::{self, Arg, Command, Type, opt, req};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// The most steps one list may hold.
pub const MAX_STEPS: usize = 50;

/// A short name for a registry command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Short { Open, Close, Rename, Read, Shot, List, Arrange, Group, Wire, Unwire, Send, Set, Go, Tap, Swipe, Type, Press, Expect, Look, PressUi, Propose, Ask }

const PANE: Arg = req("pane", Type::Pane);

impl Short {
    pub const ALL: [Short; 22] = [Self::Open, Self::Close, Self::Rename, Self::Read, Self::Shot, Self::List, Self::Arrange, Self::Group,
        Self::Wire, Self::Unwire, Self::Send, Self::Set, Self::Go, Self::Tap, Self::Swipe, Self::Type, Self::Press, Self::Expect, Self::Look, Self::PressUi, Self::Propose, Self::Ask];

    pub fn word(self) -> &'static str {
        match self {
            Self::Open => "open", Self::Close => "close", Self::Rename => "rename", Self::Read => "read", Self::Shot => "shot",
            Self::List => "list", Self::Arrange => "arrange", Self::Group => "group", Self::Wire => "wire", Self::Unwire => "unwire",
            Self::Send => "send", Self::Set => "set", Self::Go => "go", Self::Tap => "tap", Self::Swipe => "swipe",
            Self::Type => "type", Self::Press => "press", Self::Expect => "expect",
            Self::Look => "look", Self::PressUi => "press_ui", Self::Propose => "propose", Self::Ask => "ask",
        }
    }

    /// The command it stands for. `open`, `close` and `rename` may become another one by their
    /// target (see [`Short::map`]).
    fn command(self) -> &'static str {
        match self {
            Self::Open => "canvas.pane_new", Self::Close => "canvas.close", Self::Rename => "tab.rename",
            Self::Read => "canvas.pane_read", Self::Shot => "canvas.pane_shot", Self::List => "canvas.pane_list",
            Self::Arrange => "canvas.arrange", Self::Group => "group.set", Self::Wire => "wire.connect", Self::Unwire => "wire.remove",
            Self::Send => "agent.send", Self::Set => "config.set", Self::Go => "pane.focus",
            Self::Tap | Self::Swipe | Self::Type | Self::Press => "canvas.sim_input", Self::Expect => "canvas.expect",
            Self::Look => "ui.look", Self::PressUi => "ui.press", Self::Propose => "app.propose", Self::Ask => "agent.ask",
        }
    }

    /// The arguments as written beside `do`.
    fn args(self) -> &'static [Arg] {
        match self {
            Self::Open => const { &[req("kind", Type::Text), opt("url", Type::Url), opt("path", Type::Path), opt("udid", Type::Id), opt("name", Type::Name), opt("folder", Type::Path), opt("argv", Type::List(&Type::Text)), opt("task", Type::Text)] },
            Self::Close | Self::Read | Self::Go => &[PANE],
            Self::Rename => const { &[req("target", Type::Id), req("name", Type::Name)] },
            Self::Shot => const { &[PANE, opt("path", Type::Path)] },
            Self::List => const { &[opt("group", Type::Name), opt("lines", Type::Whole)] },
            Self::Arrange => const { &[opt("layout", Type::Text), opt("space", Type::Space)] },
            Self::Group => const { &[PANE, req("name", Type::Name)] },
            Self::Wire | Self::Unwire => const { &[req("a", Type::Pane), req("b", Type::Pane)] },
            Self::Send => const { &[req("terminal", Type::Terminal), req("text", Type::Text)] },
            Self::Set => const { &[req("key", Type::Text), req("value", Type::Any)] },
            Self::Tap => const { &[PANE, req("x", Type::Number), req("y", Type::Number)] },
            Self::Swipe => const { &[PANE, req("x1", Type::Number), req("y1", Type::Number), req("x2", Type::Number), req("y2", Type::Number), opt("ms", Type::Whole)] },
            Self::Type => const { &[PANE, req("text", Type::Name)] },
            Self::Press => const { &[PANE, req("button", Type::Text)] },
            Self::Propose => const { &[req("title", Type::Text), req("why", Type::Text), req("changes", Type::List(&Type::Object))] },
            Self::Look => const { &[opt("role", Type::Text), opt("label", Type::Text)] },
            Self::PressUi => const { &[opt("id", Type::Id), opt("role", Type::Text), opt("label", Type::Text)] },
            Self::Ask => const { &[req("question", Type::Text), opt("options", Type::List(&Type::Text)), opt("context", Type::Text)] },
            Self::Expect => const { &[PANE, opt("loaded", Type::Flag), opt("status", Type::Text), opt("title", Type::Text), opt("url", Type::Text), opt("text", Type::Text), opt("within", Type::Number)] },
        }
    }

    /// The command and arguments this step runs.
    fn map(self, mut args: Map<String, Value>, cx: &Parsing) -> Result<(&'static str, Map<String, Value>), String> {
        if let Some(arg) = self.args().iter().find(|a| a.required && args.get(a.name).is_none_or(Value::is_null)) {
            return Err(format!("{} needs {}", self.word(), arg.name));
        }
        let mut command = self.command();
        match self {
            Self::Open => {
                if args["kind"] == "terminal" {
                    args.remove("kind");
                    command = "tab.new";
                } else {
                    let shown = matches!(args["kind"].as_str(), Some("browser" | "sim" | "phone"));
                    if let Some(caller) = cx.caller { args.entry("wire").or_insert_with(|| json!(caller)); }
                    // As `canopy pane new`: a page or simulator shows beside the work, and a wired one is used again.
                    if shown {
                        args.entry("place").or_insert_with(|| json!("canvas"));
                        if args.get("wire").is_some_and(Value::is_string) { args.entry("reuse").or_insert(json!(true)); }
                    }
                }
            }
            Self::Close => {
                if cx.kind_of(args["pane"].as_str().unwrap_or_default()) == Target::Terminal {
                    command = "terminal.kill";
                    let terminal = args.remove("pane").unwrap_or_default();
                    args.insert("terminal".into(), terminal);
                }
            }
            Self::Rename => {
                let target = args.remove("target").unwrap_or_default();
                match cx.kind_of(target.as_str().unwrap_or_default()) {
                    Target::Space => command = "space.rename",
                    Target::Pane(kind) => return Err(format!("a {kind} pane cannot be renamed")),
                    Target::Terminal | Target::Other => {}
                }
                args.insert("id".into(), target);
            }
            Self::List => { args.entry("lines").or_insert(json!(0)); }
            Self::Tap | Self::Swipe | Self::Type | Self::Press => { args.insert("action".into(), json!(self.word())); }
            Self::Read | Self::Shot | Self::Arrange | Self::Group | Self::Wire | Self::Unwire | Self::Send | Self::Set | Self::Go | Self::Expect | Self::Look | Self::PressUi | Self::Propose | Self::Ask => {}
        }
        Ok((command, args))
    }
}

/// What a target names, as far as the list and the window can tell before it runs.
#[derive(Debug, PartialEq, Eq)]
pub enum Target { Space, Terminal, Pane(String), Other }

struct Parsing<'a> {
    caller: Option<&'a str>,
    /// What a concrete id names.
    names: &'a dyn Fn(&str) -> Target,
    /// The earlier steps: their command, and the `kind` a pane was opened with.
    made: Vec<Option<(&'static str, String)>>,
}

impl Parsing<'_> {
    fn kind_of(&self, target: &str) -> Target {
        let Some((n, field)) = placeholder(target) else { return (self.names)(target) };
        if field == Some("terminal") { return Target::Terminal; }
        if field == Some("space") { return Target::Space; }
        if field.is_some() { return Target::Other; }
        match n.checked_sub(1).and_then(|i| self.made.get(i)).and_then(Option::as_ref) {
            Some(("tab.new" | "terminal.open", _)) => Target::Terminal,
            Some(("space.new", _)) => Target::Space,
            Some(("canvas.pane_new", kind)) => Target::Pane(kind.clone()),
            _ => Target::Other,
        }
    }
}

/// A checked step, as the window hands it to the runner: `$n` values are still in `args`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    /// The name as written.
    #[serde(rename = "do")]
    pub verb: String,
    pub command: String,
    pub args: Map<String, Value>,
}

/// What a `--js` step says beside its one-step list: the run it joins (none: it starts one) and
/// how long the script has left.
#[derive(Debug, Serialize, Deserialize)]
pub struct Script {
    pub run: Option<String>,
    pub left_ms: Option<u64>,
}

/// `$n` or `$n.field`, only as a whole string.
pub fn placeholder(s: &str) -> Option<(usize, Option<&str>)> {
    let rest = s.strip_prefix('$')?;
    let (n, field) = rest.split_once('.').map_or((rest, None), |(n, f)| (n, Some(f)));
    let plain = |f: &str| !f.is_empty() && f.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && field.is_none_or(plain)).then(|| Some((n.parse().ok()?, field)))?
}

/// Every `$n` in `value`, itself or in a list.
fn placeholders(value: &Value) -> Vec<usize> {
    match value {
        Value::String(s) => placeholder(s).map(|(n, _)| n).into_iter().collect(),
        Value::Array(list) => list.iter().flat_map(placeholders).collect(),
        _ => vec![],
    }
}

/// `args` without the values that wait for an earlier step, so they can be checked now.
pub fn concrete(args: &Map<String, Value>) -> Value {
    Value::Object(args.iter().filter(|(_, v)| placeholders(v).is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect())
}

/// The list parsed once: each step, or why it cannot run. Err: the list itself is no good.
pub fn parse(list: &Value, caller: Option<&str>, names: &dyn Fn(&str) -> Target) -> Result<Vec<Result<Step, (String, String)>>, String> {
    let list = list.as_array().ok_or("the steps are a JSON array of objects, each with \"do\"")?;
    if list.len() > MAX_STEPS { return Err(format!("{} steps: a run holds at most {MAX_STEPS}", list.len())); }
    let mut cx = Parsing { caller, names, made: vec![] };
    Ok(list.iter().enumerate().map(|(i, step)| {
        let verb = step["do"].as_str().unwrap_or("?").to_owned();
        let parsed = parse_step(step, i, &cx);
        cx.made.push(parsed.as_ref().ok().map(|(c, a)| (c.name, a.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned())));
        parsed.map(|(command, args)| Step { verb: verb.clone(), command: command.name.to_owned(), args }).map_err(|e| (verb, e))
    }).collect())
}

fn parse_step(step: &Value, index: usize, cx: &Parsing) -> Result<(&'static Command, Map<String, Value>), String> {
    let mut args = step.as_object().cloned().ok_or("a step is an object with \"do\"")?;
    let verb = args.remove("do").and_then(|v| v.as_str().map(str::to_owned)).ok_or("a step needs \"do\", a command name")?;
    for n in args.values().flat_map(placeholders) {
        if n == 0 || n > index { return Err(format!("${n} is not an earlier step")); }
    }
    let (name, args) = match Short::ALL.into_iter().find(|s| s.word() == verb) {
        Some(short) => short.map(args, cx)?,
        None => {
            let (name, args) = commands::resolve(&verb, Value::Object(args))?;
            let Some(command) = commands::find(&name) else { return Err(format!("unknown command {verb:?}; nearest: {}", nearest(&verb).join(", "))) };
            (command.name, args.as_object().cloned().unwrap_or_default())
        }
    };
    let command = commands::find(name).ok_or_else(|| format!("unknown command {name:?}"))?;
    commands::validate_args(command, &concrete(&args))?;
    // A value that waits for a step counts as given.
    if let Some(arg) = commands::missing(command, &Value::Object(args.clone())) { return Err(format!("{name} needs {arg}")); }
    Ok((command, args))
}

/// The three known names closest to `name`.
fn nearest(name: &str) -> Vec<&'static str> {
    let distance = |other: &str| {
        let mut row: Vec<usize> = (0..=other.len()).collect();
        for (i, a) in name.bytes().enumerate() {
            let mut last = i;
            row[0] = i + 1;
            for (j, b) in other.bytes().enumerate() {
                let next = (last + usize::from(a != b)).min(row[j] + 1).min(row[j + 1] + 1);
                last = row[j + 1];
                row[j + 1] = next;
            }
        }
        row[other.len()]
    };
    let mut all: Vec<&str> = Short::ALL.iter().map(|s| s.word()).chain(commands::COMMANDS.iter().map(|c| c.name)).collect();
    all.sort_by_key(|n| (distance(n), n.len()));
    all.truncate(3);
    all
}

/// `args` with each `$n` replaced by what step n made: its reply's `pane`, else `terminal`, else
/// `id`; `$n.field` names a reply field.
pub fn substitute(args: &Map<String, Value>, made: &[Value]) -> Result<Value, String> {
    fn value(v: &Value, made: &[Value]) -> Result<Value, String> {
        Ok(match v {
            Value::String(s) => match placeholder(s) {
                Some((n, field)) => {
                    let reply = n.checked_sub(1).and_then(|i| made.get(i)).ok_or_else(|| format!("{s}: no such step"))?;
                    let found = match field {
                        Some(field) => reply.get(field),
                        None => ["pane", "terminal", "id"].iter().find_map(|k| reply.get(*k)),
                    };
                    found.filter(|v| !v.is_null()).cloned().ok_or_else(|| format!("{s}: step {n} made no {}", field.unwrap_or("pane, terminal or id")))?
                }
                None => v.clone(),
            },
            Value::Array(list) => Value::Array(list.iter().map(|v| value(v, made)).collect::<Result<_, _>>()?),
            _ => v.clone(),
        })
    }
    Ok(Value::Object(args.iter().map(|(k, v)| Ok((k.clone(), value(v, made)?))).collect::<Result<_, String>>()?))
}

/// The best eight commands for `words`, one line each. Short names rank first.
pub fn find(words: &[String]) -> Vec<String> {
    // The test commands work in a test home only, so only one lists them.
    let test_home = crate::caller::test_home();
    let words: Vec<String> = words.iter().flat_map(|w| w.split_whitespace()).map(str::to_lowercase).collect();
    let covered: Vec<&str> = Short::ALL.iter().map(|s| s.command()).collect();
    let short = Short::ALL.iter().filter_map(|s| Some((s.word(), s.args(), commands::find(s.command())?.about, true)));
    let full = commands::COMMANDS.iter().filter(|c| !covered.contains(&c.name)).map(|c| (c.name, c.args, c.about, false));
    let mut found: Vec<_> = short.chain(full).filter_map(|(name, args, about, short)| {
        let first = about.split_once(". ").map_or(about, |(first, _)| first).trim_end_matches('.');
        let about = about.to_lowercase();
        let hits = |w: &&String| name.contains(w.as_str()) || about.contains(w.as_str());
        let matched = words.iter().filter(hits).count();
        // A word in the name says more than one in the description.
        let score: usize = words.iter().map(|w| if name.contains(w.as_str()) { 3 } else { usize::from(about.contains(w.as_str())) }).sum();
        let args = args.iter().map(|a| format!("{}{}: {}", a.name, if a.required { "" } else { "?" }, a.ty.label())).collect::<Vec<_>>().join(", ");
        (matched > 0).then(|| ((std::cmp::Reverse(matched), !short, std::cmp::Reverse(score), name), format!("{name} {{{args}}} {first}.")))
    }).collect();
    if !test_home { found.retain(|(_, line)| !["look ", "press_ui ", "ui."].iter().any(|name| line.starts_with(name))); }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.into_iter().take(8).map(|(_, line)| line).collect()
}

const USAGE: &str = "usage: canopy run [steps.json] (else the list on stdin) | canopy run --js [script.js] | canopy run --show <run>
A JSON array of at most 50 steps: [{\"do\":\"open\",\"kind\":\"browser\",\"url\":\"localhost:3000\"},{\"do\":\"expect\",\"pane\":\"$1\",\"loaded\":true}]
$n is what step n made. canopy find <words> names the commands.
--js runs a script (a function body) instead: a function per short name, step(name, args), print(...).";

/// Paths in a step are read against the CLI's own folder, not the window's.
fn absolute_paths(list: &mut Value) {
    for step in list.as_array_mut().into_iter().flatten() {
        if !matches!(step["do"].as_str(), Some("open" | "shot" | "canvas.pane_new" | "canvas.pane_shot" | "tab.new")) { continue; }
        for key in ["path", "folder", "url"] {
            let Some(text) = step[key].as_str().filter(|t| !t.is_empty() && placeholder(t).is_none()) else { continue };
            if key == "url" && !text.starts_with("./") && !text.starts_with("../") { continue; }
            if let Ok(path) = std::path::absolute(text) { step[key] = json!(path); }
        }
    }
}

/// `canopy run`; the exit code: 0 when every step ran, 1 when one failed or the list was refused,
/// 2 for usage or no window.
pub fn cli(args: &[String]) -> i32 {
    let fail = |message: &str, code| { eprintln!("canopy run: {message}"); code };
    let text = match args {
        [flag] if matches!(flag.as_str(), "--help" | "-h") => { println!("{USAGE}"); return 0; }
        [flag, run] if flag == "--show" => {
            return match crate::control::call(&json!({"run_show": run})) {
                Ok(reply) if reply["error"].is_string() => fail(reply["error"].as_str().unwrap_or_default(), 1),
                Ok(reply) => { println!("{}", serde_json::to_string(&reply).unwrap_or_default()); 0 }
                Err(e) => fail(&e, 2),
            };
        }
        [flag, rest @ ..] if flag == "--js" => return match read(rest) {
            Ok(source) => script(&source),
            Err(e) => fail(&e, 2),
        },
        _ => match read(args) { Ok(text) => text, Err(e) => return fail(&e, 2) },
    };
    let mut list: Value = match serde_json::from_str(&text) { Ok(list) => list, Err(e) => return fail(&format!("the steps are not JSON: {e}"), 1) };
    absolute_paths(&mut list);
    let reply = match crate::control::run(&json!({"run": list})) { Ok(reply) => reply, Err(e) => return fail(&e, 2) };
    if let Some(problems) = reply["problems"].as_array() {
        for line in problems { eprintln!("{}", line.as_str().unwrap_or_default()); }
        eprintln!("canopy run: nothing was run");
        return 1;
    }
    if let Some(e) = reply["error"].as_str() { return fail(e, 1); }
    println!("{}", serde_json::to_string(&reply).unwrap_or_default());
    i32::from(reply["ok"] != true)
}

/// The text of the one file named, else stdin when something is piped in.
fn read(args: &[String]) -> Result<String, String> {
    use std::io::{IsTerminal, Read};
    match args {
        [] if !std::io::stdin().is_terminal() => {
            let mut text = String::new();
            std::io::stdin().take(8 << 20).read_to_string(&mut text).map(|_| text).map_err(|e| format!("cannot read stdin: {e}"))
        }
        [file] if !file.starts_with('-') => std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}")),
        _ => Err(USAGE.into()),
    }
}

/// `canopy run --js`.
fn script(source: &str) -> i32 {
    let seconds = crate::settings::load_person().unwrap_or_default().run_timeout;
    let report = js::run(source, std::time::Duration::from_secs(seconds.into()), |request| crate::control::run(&request));
    if let Some(out) = report.out { println!("{out}"); }
    if let Some(error) = report.error { eprintln!("canopy run: {error}"); }
    report.code
}

/// `canopy find <words...>`: needs no window.
pub fn find_cli(words: &[String]) -> i32 {
    if words.is_empty() { eprintln!("usage: canopy find <words...>"); return 2; }
    let found = find(words);
    if found.is_empty() { eprintln!("canopy find: nothing matches; `canopy commands` lists every command"); return 1; }
    println!("{}", found.join("\n"));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(id: &str) -> Target {
        match id {
            "t9" => Target::Terminal,
            "sp1" => Target::Space,
            "p1" => Target::Pane("browser".into()),
            _ => Target::Other,
        }
    }

    fn steps(list: Value) -> Vec<Result<Step, (String, String)>> { parse(&list, Some("t1"), &names).unwrap() }

    #[test]
    fn short_names_map_to_commands_by_their_target() {
        let s = steps(json!([
            {"do":"open","kind":"browser","url":"localhost:3000"},
            {"do":"open","kind":"terminal","name":"api"},
            {"do":"close","pane":"$1"},
            {"do":"close","pane":"$2"},
            {"do":"rename","target":"$2","name":"x"},
            {"do":"rename","target":"sp1","name":"x"},
            {"do":"expect","pane":"$1","loaded":true},
            {"do":"press","pane":"p1","button":"home"},
            {"do":"tab.select","id":"tb1"},
        ]));
        let s: Vec<Step> = s.into_iter().map(Result::unwrap).collect();
        let commands: Vec<&str> = s.iter().map(|s| s.command.as_str()).collect();
        assert_eq!(commands, ["canvas.pane_new", "tab.new", "canvas.close", "terminal.kill", "tab.rename", "space.rename", "canvas.expect", "canvas.sim_input", "tab.select"]);
        assert_eq!(Value::Object(s[0].args.clone()), json!({"kind":"browser","url":"localhost:3000","wire":"t1","place":"canvas","reuse":true}));
        assert_eq!(Value::Object(s[1].args.clone()), json!({"name":"api"}));
        assert_eq!(s[3].args["terminal"], "$2");
        assert_eq!(s[7].args["action"], "press");
    }

    #[test]
    fn a_bad_step_says_why() {
        let why = |step: Value| steps(json!([{"do":"open","kind":"browser"}, step])).remove(1).unwrap_err().1;
        assert!(why(json!({"do":"rename","target":"$1","name":"x"})).contains("browser pane cannot be renamed"));
        assert!(why(json!({"do":"rename","target":"p1","name":"x"})).contains("cannot be renamed"));
        assert_eq!(why(json!({"do":"read","pane":"$2"})), "$2 is not an earlier step");
        assert_eq!(why(json!({"do":"read"})), "read needs pane");
        assert!(why(json!({"do":"read","pane":3})).contains("pane must be a string"));
        assert!(why(json!({"do":"read","pane":"p1","typo":1})).contains("unknown argument"));
        assert!(why(json!({"do":"opne"})).contains("nearest: open"));
        assert_eq!(parse(&json!(vec![json!({"do":"list"}); MAX_STEPS + 1]), None, &names).unwrap_err(), "51 steps: a run holds at most 50");
        assert!(parse(&json!({"do":"list"}), None, &names).is_err());
        assert_eq!(parse(&json!([]), None, &names).unwrap().len(), 0);
    }

    #[test]
    fn a_step_reference_is_a_whole_value_of_an_earlier_reply() {
        let made = [json!({"pane":"p4","url":"u"}), json!({"space":"sp2","terminal":"t7"})];
        let args = json!({"a":"$1","b":"$2","c":"$1.url","d":["$2.space"],"e":"costs $1"});
        let got = substitute(args.as_object().unwrap(), &made).unwrap();
        assert_eq!(got, json!({"a":"p4","b":"t7","c":"u","d":["sp2"],"e":"costs $1"}));
        let missing = |v: &str| substitute(json!({"a":v}).as_object().unwrap(), &made).unwrap_err();
        assert!(missing("$2.pane").contains("made no pane"));
        assert!(missing("$3").contains("no such step"));
        assert_eq!(placeholder("$x"), None);
        assert_eq!(placeholder("$1.a.b"), None);
    }

    #[test]
    fn find_ranks_short_names_first() {
        let found = find(&["rename".into()]);
        assert!(found[0].starts_with("rename {target: id, name: name} "), "{found:?}");
        assert!(found.iter().any(|l| l.starts_with("space.rename ")), "{found:?}");
        assert!(find(&["pane".into()]).len() == 8);
        assert!(find(&["zzzz".into()]).is_empty());
    }

    #[test]
    fn relative_paths_are_made_absolute_where_the_cli_runs() {
        let mut list = json!([{"do":"open","kind":"file","path":"a.md"},{"do":"open","kind":"browser","url":"localhost:3000"},{"do":"shot","pane":"p1","path":"a.png"}]);
        absolute_paths(&mut list);
        assert_eq!(list[0]["path"], json!(std::path::absolute("a.md").unwrap()));
        assert_eq!(list[1]["url"], "localhost:3000");
        assert_eq!(list[2]["path"], json!(std::path::absolute("a.png").unwrap()));
    }
}
