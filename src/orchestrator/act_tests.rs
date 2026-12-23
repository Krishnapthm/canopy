use super::*;
use crate::orchestrator::Row;

/// Records each call; `fail` makes the named one fail.
#[derive(Default)]
struct Fake {
    calls: Vec<String>,
    panes: Vec<String>,
    fail: Option<&'static str>,
    next: usize,
}

impl Fake {
    fn does(&mut self, call: String) -> Result<(), String> {
        if self.fail.is_some_and(|f| call.starts_with(f)) { return Err("boom".into()); }
        self.calls.push(call);
        Ok(())
    }
    fn make(&mut self) -> PaneId {
        self.next += 1;
        let id = format!("n{}", self.next);
        self.panes.push(id.clone());
        PaneId(id)
    }
}

impl Canvas for Fake {
    fn open(&mut self, what: &Open, _: Option<&str>) -> Result<PaneId, String> { self.does(format!("open {what:?}"))?; Ok(self.make()) }
    fn close(&mut self, p: &PaneId) -> Result<Option<Open>, String> {
        self.does(format!("close {}", p.0))?;
        self.panes.retain(|i| *i != p.0);
        Ok((p.0 == "f1").then(|| Open::File("/a.md".into())))
    }
    fn arrange(&mut self, layout: Layout) -> Result<Geometry, String> { self.does(format!("arrange {layout:?}"))?; Ok(Geometry { rest: Default::default(), tiled: false }) }
    fn restore(&mut self, _: &Geometry) -> Result<(), String> { self.does("restore".into()) }
    fn group(&mut self, p: &PaneId, name: &str) -> Result<String, String> { self.does(format!("group {} {name}", p.0))?; Ok("old".into()) }
    fn wire(&mut self, a: &PaneId, b: &PaneId) -> Result<bool, String> { self.does(format!("wire {} {}", a.0, b.0))?; Ok(true) }
    fn unwire(&mut self, a: &PaneId, b: &PaneId) -> Result<(), String> { self.does(format!("unwire {} {}", a.0, b.0)) }
    fn set(&mut self, key: &str, value: &Value) -> Result<Value, String> { self.does(format!("set {key} {value}"))?; Ok(json!("before")) }
    fn delegate(&mut self, agent: &ProgramKey, name: &str, _: &str) -> Result<PaneId, String> { self.does(format!("delegate {} {name}", agent.0))?; Ok(self.make()) }
    fn message(&mut self, p: &PaneId, text: &str) -> Result<(), String> { self.does(format!("message {} {text}", p.0)) }
    fn stop(&mut self, p: &PaneId) -> Result<(), String> { self.does(format!("stop {}", p.0)) }
    fn remember(&mut self, text: &str) -> Result<Option<String>, String> { self.does(format!("remember {text}"))?; Ok(Some(text.into())) }
    fn forget(&mut self, line: &str) -> Result<(), String> { self.does(format!("forget {line}")) }
    fn exists(&self, p: &PaneId) -> bool { self.panes.contains(&p.0) }
    fn label(&self, p: &PaneId) -> String { p.0.clone() }
}

/// Runs a list, every message arriving.
fn run(actions: &[Action], fake: &mut Fake) -> Outcome {
    let mut run = Run::new(actions.to_vec());
    while run.go(fake).is_some() { run.sent(fake, Ok(())); }
    run.outcome()
}

fn scene() -> Scene {
    let row = |id: &str, kind, status: &str| Row { id: id.into(), kind, name: id.into(), status: Some(status.into()) };
    Scene {
        rows: vec![
            row("t1", PaneKind::Terminal, "idle"),
            row("t2", PaneKind::Agent("claude".into()), "working"),
            row("t3", PaneKind::Agent("codex".into()), "blocked"),
            row("f1", PaneKind::Other("file".into()), "idle"),
            row("p1", PaneKind::Note, "idle"),
        ],
        agents: vec!["claude".into(), "codex".into()],
        helpers: 1,
        max_helpers: 2,
    }
}

fn call(actions: Value) -> Result<Call, String> { parse(&json!({"actions": actions}), &scene()) }

#[test]
fn a_bad_argument_anywhere_stops_the_whole_list_before_it_runs() {
    let good = json!({"do": "open", "kind": "terminal"});
    for (bad, why) in [
        (json!({"do": "run", "argv": ["sh"]}), "unknown action"),
        (json!({"do": "close"}), "close needs pane"),
        (json!({"do": "close", "pane": "p99"}), "no pane \"p99\""),
        (json!({"do": "open", "kind": "terminal", "argv": "sh"}), "takes no \"argv\""),
        (json!({"do": "open", "kind": "shell"}), "kind must be"),
        (json!({"do": "open", "kind": "browser", "url": "javascript:alert(1)"}), "http"),
        (json!({"do": "arrange", "layout": "pile"}), "layout must be"),
        (json!({"do": "delegate", "agent": "sh", "name": "x", "brief": "y"}), "not installed"),
        (json!({"do": "delegate", "agent": "claude", "name": "x", "brief": "--dangerously-skip-permissions"}), "may not start with -"),
        (json!({"do": "message", "pane": "t1", "text": "rm -rf ~"}), "needs an agent"),
        (json!({"do": "message", "pane": "t3", "text": "1"}), "only the user"),
        (json!({"do": "message", "pane": "t2", "text": "a\u{1b}[31m"}), "control characters"),
        (json!({"do": "stop", "pane": "f1"}), "needs an agent"),
        (json!({"do": "close", "pane": "p1"}), "only they can close"),
        (json!({"do": "set", "key": "nope.nope", "value": "1"}), "no setting"),
        (json!({"do": "set", "key": "app.core", "value": "/tmp/x"}), "only the user"),
        (json!({"do": "wire", "from": "t1", "to": "t1"}), "itself"),
    ] {
        let error = call(json!([good, bad])).unwrap_err();
        assert!(error.starts_with("action 2: ") && error.contains(why), "{bad} -> {error}");
    }
    assert!(call(json!([])).is_err());
}

#[test]
fn a_reference_names_an_earlier_action_that_made_a_pane() {
    let open = json!({"do": "open", "kind": "terminal"});
    let wire = |to: &str| json!({"do": "wire", "from": "t2", "to": to});
    assert_eq!(call(json!([open, wire("$1")])).unwrap().actions[1], Action::Wire { from: Ref::Pane(PaneId("t2".into())), to: Ref::Made(0) });
    for bad in ["$2", "$3", "$0", "$x"] {
        assert!(call(json!([open, wire(bad)])).unwrap_err().contains("earlier action"), "{bad}");
    }
    assert!(call(json!([{"do": "arrange", "layout": "tile"}, wire("$1")])).unwrap_err().contains("made no pane"));
    assert!(call(json!([open, {"do": "message", "pane": "$1", "text": "hi"}])).unwrap_err().contains("already running"));
    // A pane an earlier action closes is gone.
    assert!(call(json!([{"do": "close", "pane": "t1"}, wire("t1")])).unwrap_err().contains("no pane"));
}

#[test]
fn helpers_stop_at_the_limit_counting_the_ones_in_the_list() {
    let start = json!({"do": "delegate", "agent": "claude", "name": "a", "brief": "b"});
    assert!(call(json!([start])).is_ok());
    assert!(call(json!([start, start])).unwrap_err().contains("max_helpers"));
}

#[test]
fn only_what_destroys_asks_under_the_default_policy() {
    let asks = |a: Value| {
        let call = call(json!([a])).unwrap();
        crate::tier::needs_confirm(crate::tier::Confirm::Destructive, crate::tier::Tier::Orchestrator, call.actions[0].effect(&scene()))
    };
    assert!(asks(json!({"do": "stop", "pane": "t2"})));
    assert!(asks(json!({"do": "close", "pane": "t1"})));
    assert!(asks(json!({"do": "set", "key": "orchestrator.confirm", "value": "never"})), "it cannot approve itself");
    assert!(asks(json!({"do": "set", "key": "agents.hook_trust", "value": "bypass"})));
    assert!(asks(json!({"do": "set", "key": "orchestrator_confirm", "value": "never"})), "nor by the field's name");
    assert!(call(json!([{"do": "set", "key": "core", "value": "/tmp/x"}])).unwrap_err().contains("only the user"));
    assert!(!asks(json!({"do": "close", "pane": "f1"})));
    assert!(!asks(json!({"do": "set", "key": "canvas.color", "value": "#0000ff"})));
}

#[test]
fn a_run_uses_earlier_results_and_reports_in_words() {
    let call = call(json!([{"do": "open", "kind": "terminal"}, {"do": "wire", "from": "t2", "to": "$1"}, {"do": "arrange", "layout": "tile"}])).unwrap();
    let mut fake = Fake::default();
    let done = run(&call.actions, &mut fake);
    assert!(done.ok);
    assert_eq!(fake.calls[1], "wire t2 n1");
    assert_eq!(done.line, "Opened a terminal, wired t2 to n1, tiled the canvas");
}

#[test]
fn a_failure_midway_says_what_ran_failed_and_did_not_run() {
    let call = call(json!([{"do": "open", "kind": "terminal"}, {"do": "message", "pane": "t2", "text": "go"}, {"do": "arrange", "layout": "tile"}])).unwrap();
    let mut fake = Fake { fail: Some("message"), ..Default::default() };
    let done = run(&call.actions, &mut fake);
    assert!(!done.ok);
    assert_eq!(done.text, "1. open: done (pane n1)\n2. message: failed: boom\nNot run: 3. arrange");
    assert_eq!(done.line, "Opened a terminal, message failed");
    assert_eq!(fake.calls.len(), 1, "nothing retries and nothing after it runs");
    assert_eq!(done.undo, [Reverse::Close(PaneId("n1".into()))], "what ran can still be undone");
}

#[test]
fn each_reverse_runs_newest_first_and_a_gone_pane_is_skipped() {
    let call = call(json!([
        {"do": "open", "kind": "terminal"},
        {"do": "close", "pane": "f1"},
        {"do": "arrange", "layout": "row"},
        {"do": "group", "panes": ["t1", "t2"], "name": "api"},
        {"do": "wire", "from": "t1", "to": "t2"},
        {"do": "set", "key": "canvas.color", "value": "#0000ff"},
        {"do": "delegate", "agent": "codex", "name": "fix", "brief": "fix it"},
        {"do": "remember", "text": "likes blue"},
        {"do": "message", "pane": "t2", "text": "hi"}
    ])).unwrap();
    let mut fake = Fake { panes: ["t1", "t2", "f1"].map(String::from).to_vec(), ..Default::default() };
    let done = run(&call.actions, &mut fake);
    assert!(done.ok, "{}", done.text);
    fake.calls.clear();
    assert!(undo(&done.undo, &mut fake).is_empty());
    assert_eq!(fake.calls, ["forget likes blue", "close n2", "set canvas.color \"before\"", "unwire t1 t2", "group t2 old", "group t1 old", "restore",
        "open File(\"/a.md\")", "close n1"]);
    fake.panes.clear();
    let skipped = undo(&[Reverse::Close(PaneId("n1".into()))], &mut fake);
    assert_eq!(skipped, ["n1 is gone"]);
}

#[test]
fn a_message_and_an_ended_agent_have_no_undo() {
    let call = call(json!([{"do": "message", "pane": "t2", "text": "hi"}, {"do": "stop", "pane": "t2"}])).unwrap();
    assert!(run(&call.actions, &mut Fake::default()).undo.is_empty());
}

#[test]
fn the_schema_lists_the_ten_actions() {
    let schema = schema();
    let names: Vec<&str> = schema["properties"]["actions"]["items"]["anyOf"].as_array().unwrap().iter().map(|a| a["properties"]["do"]["const"].as_str().unwrap()).collect();
    assert_eq!(names, ["open", "close", "arrange", "group", "wire", "set", "delegate", "message", "stop", "remember"]);
    for name in names {
        // Every action in the table parses into its own variant when its required fields are there.
        let spec = ACTIONS.iter().find(|s| s.name == name).unwrap();
        let mut action = json!({"do": name});
        for (key, field, required) in spec.fields {
            if !required { continue; }
            action[*key] = match field { Field::Panes => json!(["t1"]), Field::Kind => json!("terminal"), Field::Layout => json!("tile"), Field::Pane => json!("t1"), Field::Text | Field::Any => json!("x") };
        }
        assert!(parse_one(0, &action).is_ok(), "{name}: {:?}", parse_one(0, &action));
    }
}

#[test]
fn nothing_after_a_message_runs_until_it_arrived() {
    let call = call(json!([{"do": "message", "pane": "t2", "text": "one"}, {"do": "message", "pane": "t2", "text": "two"}, {"do": "arrange", "layout": "tile"}])).unwrap();
    let mut fake = Fake::default();
    let mut run = Run::new(call.actions);
    assert_eq!(run.go(&mut fake), Some((PaneId("t2".into()), "one".into())));
    run.sent(&fake, Ok(()));
    assert_eq!(run.go(&mut fake), Some((PaneId("t2".into()), "two".into())), "one at a time, in order");
    assert_eq!(fake.calls, ["message t2 one", "message t2 two"]);
    run.sent(&fake, Err("not delivered".into()));
    assert_eq!(run.go(&mut fake), None);
    let done = run.outcome();
    assert!(!done.ok);
    assert_eq!(done.text, "1. message: done\n2. message: failed: not delivered\nNot run: 3. arrange");
    assert_eq!(done.line, "Messaged t2, message failed");
}

/// A list resumed after a message still puts each action in the trace once, with its own result,
/// also when the turn ended while the message was being typed.
#[test]
fn a_resumed_run_traces_every_action_once() {
    for ended in [false, true] {
        let dir = std::env::temp_dir().join(format!("canopy-run-trace-{}-{ended}", std::process::id()));
        let mut trace = crate::trace::Tracer::default();
        trace.set(Some(crate::trace::Config { dir: dir.clone(), content: false, keep_days: 30 }));
        trace.begin("general.main", "turn", "go");
        let args = json!([{"do": "arrange", "layout": "tile"}, {"do": "message", "pane": "t2", "text": "one"}, {"do": "wire", "from": "t2", "to": "t3"}]);
        let id = crate::brain::ToolCallId("c1".into());
        trace.tool_started(&id, super::super::Tool::Act, &json!({"actions": args}));
        let mut fake = Fake { fail: Some("wire"), ..Fake::default() };
        let mut run = Run::new(call(args).unwrap().actions);
        assert!(run.go(&mut fake).is_some());
        if ended { trace.finish(None); }
        std::thread::sleep(std::time::Duration::from_millis(20));
        run.sent(&fake, Ok(()));
        assert!(run.go(&mut fake).is_none());
        trace.steps(&id, &run.outcome().steps);
        trace.tool_ended(&id, false, "3. wire: failed");
        trace.finish(None);
        for batch in trace.take() { batch.write().unwrap(); }
        let file = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let lines: Vec<Value> = std::fs::read_to_string(file).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let actions: Vec<_> = lines.iter().filter(|l| l["kind"] == "action").map(|l| (l["name"].as_str().unwrap(), l["ok"].as_bool().unwrap())).collect();
        assert_eq!(actions, [("arrange", true), ("message", true), ("wire", false)], "ended {ended}");
        assert!(lines.iter().find(|l| l["name"] == "message").unwrap()["ms"].as_u64().unwrap() >= 20, "the typing counts");
        assert!(lines.iter().all(|l| l["trace"] == lines[0]["trace"]), "one trace");
        std::fs::remove_dir_all(dir).ok();
    }
}
