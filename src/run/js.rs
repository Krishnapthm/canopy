//! `canopy run --js`: a script that makes the same steps with loops and conditions. It runs in the
//! CLI process, on a QuickJS context that has no files, network, environment, modules or timers:
//! only one function per short name, `step` and `print`. Each call is an ordinary one-step run
//! over the socket, so the window checks and gates it like any other, and all of a script's steps
//! are kept under one run id.

use super::{Script, Short};
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Exception, Function, Runtime, context::EvalOptions};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The most memory the script may use.
const MEMORY: usize = 64 << 20;
/// The deepest its stack may get.
const STACK: usize = 1 << 20;
/// The most steps one script may run.
const MAX_CALLS: usize = 1000;
/// The most it may print and return, together.
const MAX_OUTPUT: usize = 1 << 20;
/// The name the script's errors are reported under.
const FILE: &str = "script.js";

/// The globals, built over the two native functions, which stay out of the script's reach.
const GLOBALS: &str = "(call, print, names) => {
    const run = (name, args) => JSON.parse(call(String(name), JSON.stringify(args ?? {}) ?? 'null'));
    for (const name of names) globalThis[name] = args => run(name, args);
    globalThis.step = run;
    globalThis.print = (...values) => print(values.map(v => typeof v === 'string' ? v : JSON.stringify(v) ?? String(v)).join(' '));
}";

/// Sends one request to the window; Err when there is no window to answer.
type Send = Box<dyn FnMut(Value) -> Result<Value, String>>;

struct Host {
    send: Send,
    /// `run.timeout`, and how much of it is used: the script's own time plus the window's work.
    /// Waiting for the user's approval is in neither.
    limit: Duration,
    spent: Duration,
    since: Instant,
    timed_out: bool,
    calls: usize,
    run: Option<String>,
    rows: Vec<Value>,
    printed: Vec<String>,
    output: usize,
    /// The first step that failed: every later call throws.
    failed: Option<String>,
    unreachable: bool,
}

impl Host {
    fn late(&self) -> String { format!("the script took longer than run.timeout ({} s)", self.limit.as_secs()) }

    /// One step: its reply without `do`, as JSON.
    fn call(&mut self, verb: &str, args: &str) -> Result<String, String> {
        if let Some(failed) = &self.failed { return Err(format!("an earlier step failed: {failed}")); }
        self.spent += self.since.elapsed();
        let reply = self.step(verb, args);
        self.since = Instant::now();
        if let Err(error) = &reply { self.failed = Some(error.clone()); }
        reply
    }

    fn step(&mut self, verb: &str, args: &str) -> Result<String, String> {
        self.calls += 1;
        let at = format!("step {} ({verb})", self.calls);
        if self.calls > MAX_CALLS { return Err(format!("a script runs at most {MAX_CALLS} steps")); }
        if self.spent >= self.limit { return Err(self.late()); }
        let Ok(mut step) = serde_json::from_str::<Map<String, Value>>(args) else { return Err(format!("{at}: {verb} takes one object")) };
        step.insert("do".into(), json!(verb));
        let mut list = json!([step]);
        super::absolute_paths(&mut list);
        let left_ms = u64::try_from((self.limit - self.spent).as_millis()).ok();
        let script = Script { run: self.run.clone(), left_ms };
        let reply = (self.send)(json!({"run": list, "script": script})).inspect_err(|_| self.unreachable = true)?;
        if let Some(problems) = reply["problems"].as_array() {
            // The window numbers a one-step list; the script's own count says more.
            let why = problems.iter().filter_map(Value::as_str).map(|p| p.strip_prefix(&format!("step 1 ({verb}): ")).unwrap_or(p)).collect::<Vec<_>>().join("; ");
            if self.run.is_some() { self.rows.push(json!({"do": verb, "error": why})); }
            return Err(format!("{at}: {why}"));
        }
        if let Some(error) = reply["error"].as_str() { return Err(format!("{at}: {error}")); }
        if let Some(seconds) = reply["timeout"].as_u64() { self.limit = Duration::from_secs(seconds); }
        self.spent += Duration::from_millis(reply["worked_ms"].as_u64().unwrap_or(0));
        self.run = reply["run"].as_str().map(str::to_owned);
        let Some(mut row) = reply["steps"][0].as_object().cloned() else { return Err(format!("{at}: the window did not run it")) };
        self.rows.push(Value::Object(row.clone()));
        row.remove("do");
        match row.get("error").filter(|e| !e.is_null()) {
            Some(error) => Err(format!("{at}: {}", error.as_str().map_or_else(|| error.to_string(), str::to_owned))),
            None => Ok(Value::Object(row).to_string()),
        }
    }

    fn print(&mut self, line: String) -> Result<(), String> {
        self.output += line.len() + 1;
        if self.output > MAX_OUTPUT { return Err("the script printed more than 1 MB".into()); }
        self.printed.push(line);
        Ok(())
    }
}

/// What a script did: the JSON a run prints, why it stopped, and the exit code.
pub struct Report {
    pub out: Option<Value>,
    pub error: Option<String>,
    pub code: i32,
}

/// Runs `source` as a function body; `send` carries each step to the window.
pub fn run(source: &str, limit: Duration, send: impl FnMut(Value) -> Result<Value, String> + 'static) -> Report {
    let host = Rc::new(RefCell::new(Host { send: Box::new(send), limit, spent: Duration::ZERO, since: Instant::now(),
        timed_out: false, calls: 0, run: None, rows: vec![], printed: vec![], output: 0, failed: None, unreachable: false }));
    let ended = eval(source, &host);
    let mut host = host.borrow_mut();
    // An empty list ends the run, so the window can show the script as one.
    if host.run.is_some() && !host.unreachable {
        let end = json!({"run": [], "script": Script { run: host.run.clone(), left_ms: Some(0) }});
        let _ = (host.send)(end);
    }
    let (mut result, mut error) = match ended {
        Ok(Some(text)) if host.output + text.len() > MAX_OUTPUT => (Value::Null, Some("the script's output is more than 1 MB".to_owned())),
        Ok(text) => (text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null), None),
        Err((message, line)) => {
            let message = if host.timed_out { host.late() } else { host.failed.clone().unwrap_or(message) };
            (Value::Null, Some(match line { Some(line) => format!("line {line}: {message}"), None => message }))
        }
    };
    // A script that caught a failed step still failed.
    if error.is_none() && let Some(failed) = &host.failed { (result, error) = (Value::Null, Some(failed.clone())); }
    let ok = error.is_none();
    let out = (ok || host.run.is_some() || !host.printed.is_empty()).then(|| {
        let mut out = json!({"ok": ok, "steps": std::mem::take(&mut host.rows)});
        if let Some(run) = &host.run { out["run"] = json!(run); }
        if !ok && host.run.is_some() { out["note"] = json!("finished steps stay done"); }
        if !result.is_null() { out["result"] = result; }
        if !host.printed.is_empty() { out["printed"] = json!(host.printed); }
        out
    });
    Report { out, error, code: if host.unreachable { 2 } else { i32::from(!ok) } }
}

/// The returned value as JSON, or the uncaught error and its line in the script.
fn eval(source: &str, host: &Rc<RefCell<Host>>) -> Result<Option<String>, (String, Option<usize>)> {
    let plain = |e: rquickjs::Error| (format!("cannot run the script: {e}"), None);
    let runtime = Runtime::new().map_err(plain)?;
    runtime.set_memory_limit(MEMORY);
    runtime.set_max_stack_size(STACK);
    let watched = host.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let Ok(mut host) = watched.try_borrow_mut() else { return false };
        host.timed_out |= host.spent + host.since.elapsed() >= host.limit;
        host.timed_out
    })));
    let context = Context::full(&runtime).map_err(plain)?;
    context.with(|ctx| {
        install(&ctx, host).map_err(plain)?;
        let mut options = EvalOptions::default();
        options.strict = false;
        options.filename = Some(FILE.into());
        // One line before the source: the line numbers below are off by it.
        ctx.eval_with_options::<Option<String>, _>(format!("JSON.stringify((function () {{\n{source}\n}})())"), options)
            .catch(&ctx).map_err(|caught| {
                let (message, stack) = match caught {
                    CaughtError::Exception(e) => (e.message().unwrap_or_else(|| "error".into()), e.stack()),
                    CaughtError::Value(v) => (v.as_string().and_then(|s| s.to_string().ok()).unwrap_or_else(|| "the script threw a value that is not an error".into()), None),
                    CaughtError::Error(e) => (e.to_string(), None),
                };
                let line = stack.and_then(|s| s.split_once(&format!("{FILE}:"))?.1.split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok());
                // An interrupt may name the wrapper's own line: that says nothing.
                (message, line.and_then(|line| line.checked_sub(1)).filter(|line| *line > 0))
            })
    })
}

fn install(ctx: &Ctx<'_>, host: &Rc<RefCell<Host>>) -> rquickjs::Result<()> {
    let calls = host.clone();
    let call = Function::new(ctx.clone(), move |ctx: Ctx<'_>, verb: String, args: String| {
        calls.borrow_mut().call(&verb, &args).map_err(|e| Exception::throw_message(&ctx, &e))
    })?;
    let prints = host.clone();
    let print = Function::new(ctx.clone(), move |ctx: Ctx<'_>, line: String| {
        prints.borrow_mut().print(line).map_err(|e| Exception::throw_message(&ctx, &e))
    })?;
    let names: Vec<&str> = Short::ALL.iter().map(|s| s.word()).collect();
    ctx.eval::<Function, _>(GLOBALS)?.call::<_, ()>((call, print, names))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window that keeps what it is asked and answers each step with its number; `read` of p9
    /// fails.
    fn scripted(source: &str, limit: Duration) -> (Report, Vec<Value>) {
        let seen = Rc::new(RefCell::new(vec![]));
        let log = seen.clone();
        let report = run(source, limit, move |request| {
            log.borrow_mut().push(request.clone());
            let step = &request["run"][0];
            let mut row = json!({"do": step["do"], "pane": format!("p{}", log.borrow().len())});
            if step["pane"] == "p9" { row["error"] = json!("no pane p9"); }
            if step.is_null() { return Ok(json!({"run": "r1", "ok": true, "steps": []})); }
            Ok(json!({"run": "r1", "ok": true, "steps": [row], "worked_ms": 0}))
        });
        let seen = seen.borrow().clone();
        (report, seen)
    }

    const LIMIT: Duration = Duration::from_secs(60);

    #[test]
    fn a_loop_runs_one_request_a_step_under_one_run() {
        let (report, seen) = scripted("const made = []\nfor (let i = 0; i < 3; i++) made.push(open({kind: 'browser'}).pane)\nprint('made', made)\nstep('canvas.pane_list')\nreturn made", LIMIT);
        assert_eq!((report.code, report.error), (0, None));
        let out = report.out.unwrap();
        assert_eq!((&out["run"], &out["result"], &out["printed"]), (&json!("r1"), &json!(["p1", "p2", "p3"]), &json!(["made [\"p1\",\"p2\",\"p3\"]"])));
        assert_eq!(out["steps"].as_array().unwrap().len(), 4);
        assert_eq!(seen[0]["run"], json!([{"do": "open", "kind": "browser"}]));
        assert!(seen[0]["script"]["run"].is_null());
        assert!(seen[1..].iter().all(|r| r["script"]["run"] == "r1"), "{seen:?}");
    }

    #[test]
    fn a_failed_step_cannot_be_caught_past() {
        let (report, seen) = scripted("try { read({pane: 'p9'}) } catch (e) {}\ntry { list() } catch (e) { print(e.message) }\nreturn 1", LIMIT);
        assert_eq!(seen.len(), 2, "after the failure only the end is sent: {seen:?}");
        assert_eq!(seen[1]["run"], json!([]));
        assert_eq!((report.code, report.error.as_deref()), (1, Some("step 1 (read): no pane p9")));
        let out = report.out.unwrap();
        assert_eq!((&out["ok"], &out["result"]), (&json!(false), &Value::Null));
        assert!(out["printed"][0].as_str().unwrap().starts_with("an earlier step failed"));
        let (report, _) = scripted("list()\nread({pane: 'p9'})", LIMIT);
        assert_eq!(report.error.as_deref(), Some("line 2: step 2 (read): no pane p9"));
        assert!(scripted("let a = 1\nlet = )", LIMIT).0.error.unwrap().starts_with("line 2: "));
    }

    #[test]
    fn an_endless_loop_stops_at_the_limit() {
        let (report, _) = scripted("while (true) {}", Duration::from_millis(50));
        assert_eq!(report.code, 1);
        assert!(report.error.unwrap().contains("run.timeout"));
    }

    #[test]
    fn a_script_reaches_nothing_but_its_functions() {
        let (report, _) = scripted("return ['require', 'fetch', 'std', 'os', 'process', 'console', 'setTimeout', 'call'].filter(n => typeof globalThis[n] !== 'undefined')", LIMIT);
        assert_eq!(report.out.unwrap()["result"], json!([]));
    }
}
