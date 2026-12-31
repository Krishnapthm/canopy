// Modified for Canopy.
//! `canopy do <command> [--arg value ... | json]`, `canopy ls`, `canopy commands`
//! and `canopy status`: drive a running window from a shell (agents, tests)
//! over `<app home>/canopy.sock`, one JSON line each way.

use crate::mods::{self, Request};
use serde_json::{Value, json};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

/// This build: the version and the commit it was built from (empty without git). The CLI and the
/// window each send theirs, so a mismatch is told.
pub fn build() -> &'static str {
    // Optional: a target folder shared between worktrees can hand over the output of a build
    // script that predates the variable.
    static BUILD: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| format!("{} {}", env!("CARGO_PKG_VERSION"), option_env!("CANOPY_COMMIT").unwrap_or_default()));
    &BUILD
}

/// A build as people read it: `0.1.0 (abc123)`, or the version alone without a commit.
pub fn shown_build(build: &str) -> String {
    match build.trim().split_once(' ') {
        Some((version, commit)) => format!("{version} ({commit})"),
        None => build.trim().to_owned(),
    }
}

/// What to say when the other side's build is not this one. `None` for theirs: it predates this.
pub fn other_build(theirs: Option<&str>) -> Option<String> {
    (theirs != Some(build())).then(|| theirs.map_or_else(|| "an older build".into(), shown_build))
}

/// Takes the window's build off a reply and returns the warning the CLI prints for it.
fn take_build(reply: &mut Value) -> Option<String> {
    let map = reply.as_object_mut()?;
    let theirs = map.remove("app_build");
    let other = other_build(theirs.as_ref().and_then(Value::as_str))?;
    Some(format!("the running Canopy window is {other} and this command is {}: restart or reinstall so both match", shown_build(build())))
}

/// One reply line, naming this window's build.
fn reply_line(mut reply: Value) -> String {
    if let Some(map) = reply.as_object_mut() { map.insert("app_build".into(), json!(build())); }
    format!("{reply}\n")
}

fn socket() -> PathBuf {
    mods::app_dir().join("canopy.sock")
}

/// The socket to reach a running window at: the first of `canopy.sock` and the `herdr-app.sock` a
/// window from before the rename serves that answers, so the CLI finds either one across an
/// update or a rollback, even when one left a stale file behind. `canopy.sock` when neither does.
fn running_socket() -> PathBuf {
    let new = socket();
    let old = mods::app_dir().join("herdr-app.sock");
    if UnixStream::connect(&new).is_err() && UnixStream::connect(&old).is_ok() { old } else { new }
}

/// Whether no window is listening at all: there is no socket, or nothing answers it. A window that
/// is there and refuses or hangs up is not this.
pub fn no_window() -> bool { nobody_listens(&running_socket()) }

fn nobody_listens(path: &std::path::Path) -> bool {
    use std::io::ErrorKind::{ConnectionRefused, NotFound};
    UnixStream::connect(path).is_err_and(|e| matches!(e.kind(), NotFound | ConnectionRefused))
}

/// Serves the socket for this window. A live socket means another window owns this home.
pub fn listen(tx: async_channel::Sender<Request>) {
    let path = socket();
    if UnixStream::connect(&path).is_ok() {
        tracing::warn!("another Canopy is serving {}; `canopy do` goes there", path.display());
        return;
    }
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => return tracing::warn!("cannot serve {}: {e}", path.display()),
    };
    let _ = std::thread::Builder::new().name("canopy-control".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || serve(stream, tx));
        }
    });
}

/// The largest request line served (plan text and pane payloads included).
const MAX_REQUEST: u64 = 8 << 20;
/// How long a client has in total to finish sending its request line.
const REQUEST_TIME: Duration = Duration::from_secs(5);

/// The longest `orchestrator.ask_wait` may hold a request open for the user's answer.
pub const MAX_ASK_WAIT: u64 = 600;

/// Waits for the window's reply. `{"waiting": true}` first means the user is being asked: the
/// window then sends the answer, or says when it stops holding the request.
fn await_reply(reply: &std::sync::mpsc::Receiver<Value>, timeout: Duration, slow: bool) -> Value {
    await_timed(reply, timeout, slow).0
}

/// [`await_reply`], with how long the window worked: the time the user takes to answer is not counted.
fn await_timed(reply: &std::sync::mpsc::Receiver<Value>, timeout: Duration, slow: bool) -> (Value, Duration) {
    use std::sync::mpsc::RecvTimeoutError::{Disconnected, Timeout};
    let started = std::time::Instant::now();
    let first = reply.recv_timeout(timeout);
    let worked = started.elapsed();
    let answer = match first {
        Ok(first) if first["waiting"] == true => reply.recv_timeout(Duration::from_secs(MAX_ASK_WAIT + 5))
            .unwrap_or_else(|_| json!({ "error": first["late"].as_str().unwrap_or("the Canopy window closed before the user answered; nothing was run") })),
        Ok(answer) => answer,
        Err(Timeout) if slow => json!({ "error": format!("no answer within {} s: a page or simulator may still be loading; canopy pane read shows where it is", timeout.as_secs()) }),
        Err(Timeout | Disconnected) => json!({ "error": "the window did not answer" }),
    };
    (answer, worked)
}

/// How long the window may take over one command, and whether it is one that can be slow.
fn reply_timeout(cmd: &Value) -> (Duration, bool) {
    // A shot, a page loading, or a simulator booting or listing can take a while.
    let slow = cmd.get("shot").is_some() || matches!(cmd["do"].as_str(), Some("window.shot" | "canvas.pane_read" | "canvas.pane_list" | "canvas.pane_shot" | "canvas.pane_new" | "canvas.pane_open" | "agent.changes" | "agent.send" | "canvas.sim_shutdown" | "canvas.sim_devices" | "app.propose"));
    // An operation on a device waits its turn, and installing a large app takes minutes.
    let device = matches!(cmd["do"].as_str(), Some("canvas.sim_op" | "canvas.sim_input" | "canvas.sim_home" | "canvas.sim_press"));
    // An expect answers by its own deadline.
    if cmd["do"] == "canvas.expect" {
        let within = cmd["args"]["within"].as_f64().filter(|w| w.is_finite()).unwrap_or(10.).clamp(0., 120.);
        return (Duration::from_secs_f64(within + 40.), true);
    }
    (Duration::from_secs(if device { 200 } else if slow { 30 } else { 5 }), slow || device)
}

/// Whether the client went away: it closed its end and will read nothing.
#[cfg(unix)]
fn gone(stream: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;
    let mut byte = 0u8;
    // A peek that neither blocks nor consumes: 0 is the other end closed.
    let n = unsafe { libc::recv(stream.as_raw_fd(), (&raw mut byte).cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT) };
    n == 0
}
/// shortcut: a killed client is not noticed on Windows, so its run finishes; peek once Canopy ships there.
#[cfg(windows)]
fn gone(_: &UnixStream) -> bool { false }

/// Runs a `canopy run` list: the window checks all of it, then each step is an ordinary request from
/// the same process, so it is permission checked like `canopy do`. The first error stops it. With
/// `script` (`--js`, one step at a time) the reply also says how long the window worked.
fn serve_run(stream: UnixStream, tx: async_channel::Sender<Request>, from: Option<Vec<u32>>, cmd: Value) {
    let ask = |mut request: Value, timeout: Duration, slow: bool| {
        for key in ["caller", "build"] {
            if let Some(value) = cmd.get(key) { request[key] = value.clone(); }
        }
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        let _ = tx.send_blocking(Request::Control { cmd: request, from: from.clone(), reply: reply_tx });
        await_timed(&reply_rx, timeout, slow)
    };
    let send = |reply: Value| write_reply(&stream, reply, |unsent| {
        if tx.send_blocking(unsent).is_err() { tracing::warn!("the window closed before the answer was read"); }
    });
    let script = cmd.get("script");
    let mut check = json!({"run_check": cmd["run"]});
    if let Some(script) = script { check["script"] = script.clone(); }
    if let Some(test) = cmd.get("test") { check["test"] = test.clone(); }
    let (mut plan, _) = ask(check, Duration::from_secs(10), false);
    let (Some(run), Ok(steps)) = (plan["run"].as_str().map(str::to_owned), serde_json::from_value::<Vec<crate::run::Step>>(plan["steps"].take())) else { return send(plan) };
    let limit = plan["timeout"].as_u64().unwrap_or(60);
    let allowed = script.and_then(|s| s["left_ms"].as_u64()).map_or(Duration::MAX, Duration::from_millis).min(Duration::from_secs(limit));
    let mut left = allowed;
    let (mut made, mut out, mut failed, mut tell, mut unread) = (vec![], vec![], false, None, None);
    for step in &steps {
        let mut row = json!({"do": step.verb});
        if failed {
            row["skipped"] = json!(true);
            out.push(row);
            continue;
        }
        let reply = if gone(&stream) {
            json!({"error": "the command was stopped before this step"})
        } else if left.is_zero() {
            json!({"error": format!("the run took longer than run.timeout ({limit} s)")})
        } else {
            match crate::run::substitute(&step.args, &made) {
                Err(e) => json!({"error": e}),
                Ok(args) => {
                    // What the step named, for the run's activity list.
                    if let Some(target) = ["pane", "terminal", "space", "id", "a"].iter().find_map(|key| args[*key].as_str()) { row["target"] = json!(target); }
                    let request = json!({"do": step.command, "args": args});
                    let (timeout, slow) = reply_timeout(&request);
                    let (mut reply, worked) = ask(request, timeout.min(left), slow);
                    if worked >= left && reply["error"].is_string() {
                        reply = json!({"error": format!("the run took longer than run.timeout ({limit} s); this step may still finish")});
                    }
                    left = left.saturating_sub(worked);
                    reply
                }
            }
        };
        let mut reply = if reply.is_object() { reply } else { json!({"result": reply}) };
        if let Some(map) = reply.as_object_mut() {
            tell = map.remove("tell").or(tell);
            unread = map.remove("unread").or(unread);
            // Still waiting for the user: the step has not run.
            if let Some(asked) = map.remove("asked") && !map.contains_key("error") { map.insert("error".into(), asked); map.insert("asked".into(), json!(true)); }
            failed = map.get("error").is_some_and(|e| !e.is_null());
            row.as_object_mut().into_iter().for_each(|row| row.extend(map.clone()));
        }
        made.push(reply);
        out.push(row);
    }
    let mut result = json!({"run": run, "ok": !failed, "steps": out});
    if failed { result["note"] = json!("finished steps stay done"); }
    let mut record = json!({"run_record": result});
    if let Some(script) = script { record["script"] = script.clone(); }
    ask(record, Duration::from_secs(5), false);
    if script.is_some() {
        result["timeout"] = json!(limit);
        result["worked_ms"] = json!((allowed - left).as_millis() as u64);
    }
    if let Some(tell) = tell { result["tell"] = tell; }
    if let Some(unread) = unread { result["unread"] = unread; }
    send(result);
}

/// `canopy run`: sends a `run` request and waits for the whole result, however long the user takes
/// to answer.
pub fn run(request: &Value) -> Result<Value, String> {
    let (reply, mismatch) = exchange(&with_caller(request, proven_caller()?), Duration::from_secs(86_400))?;
    if let Some(warning) = mismatch { eprintln!("canopy: {warning}"); }
    Ok(reply)
}

/// This process's terminal to name in a request: none outside Canopy, an error when the inherited
/// id cannot be proven.
fn proven_caller() -> Result<Option<&'static str>, String> {
    let claimed = std::env::var_os("HC_TERMINAL_ID").is_some_and(|id| !id.is_empty());
    Ok(if claimed { Some(crate::caller::current()?.id.as_str()) } else { None })
}

/// The agent that asked, as its terminal held it then. An answer typed later reaches this one
/// or nobody: a shell left behind would run the text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asker {
    pub terminal: String,
    created_ms: Option<u64>,
    pid: Option<u64>,
    /// The process in the foreground, and what it is.
    foreground: Option<u64>,
    program: Option<String>,
}

impl Asker {
    pub fn of(terminal: &str, record: &Value) -> Self {
        Self { terminal: terminal.to_owned(), created_ms: record["created_ms"].as_u64(), pid: record["pid"].as_u64(),
            foreground: record["foreground"]["pid"].as_u64(), program: record["program"]["key"].as_str().map(str::to_owned) }
    }

    /// A process outside Canopy's terminals: nothing can be typed back to it.
    pub fn outside() -> Self { Self::of("", &Value::Null) }
    pub fn is_outside(&self) -> bool { self.terminal.is_empty() }

    /// Whether `record`, the terminal now, still runs that process and it has not finished.
    pub fn still_in(&self, record: &Value) -> bool {
        record["state"] != "finished" && Self::of(&self.terminal, record) == *self
    }
}

/// The line that gives an asker the user's answer. Canopy's own words and checked ids only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tell {
    pub asker: Asker,
    pub text: String,
}

/// Writes the reply. `tell` in it is the user's answer to a question: when the command that
/// asked is no longer there to read it, `send` hands it to the window, which types it.
/// `unread` names the terminal of an `agent.ask` answer, which the window then keeps.
fn write_reply(mut stream: &UnixStream, mut reply: Value, send: impl FnOnce(Request)) {
    let mut take = |key: &str| reply.as_object_mut().and_then(|map| map.remove(key));
    let (tell, unread) = (take("tell"), take("unread"));
    if stream.write_all(reply_line(reply).as_bytes()).is_ok() { return; }
    if let Some(tell) = tell.and_then(|tell| serde_json::from_value(tell).ok()) { send(Request::Tell(tell)); }
    else if let Some(terminal) = unread.as_ref().and_then(Value::as_str) { send(Request::Unread(terminal.to_owned())); }
}

/// Reads one request line: at most `max` bytes, and `time` in total from the first read, however
/// slowly the client sends (a byte at a time does not extend it). A client that stalls, drips or
/// floods gets an error, not a held thread.
fn read_request(stream: &UnixStream, max: u64, time: Duration) -> Result<String, String> {
    let deadline = std::time::Instant::now() + time;
    let (mut bytes, mut chunk) = (Vec::new(), [0u8; 4096]);
    let outcome = loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() { break Err(format!("request not finished within {} s", time.as_secs_f32())); }
        // The remaining time, set before each read: the deadline covers the whole line.
        let _ = stream.set_read_timeout(Some(left));
        match (&*stream).read(&mut chunk) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                let end = chunk[..n].iter().position(|b| *b == b'\n');
                bytes.extend_from_slice(&chunk[..end.map_or(n, |i| i + 1)]);
                if bytes.len() as u64 > max { break Err(format!("request is larger than {max} bytes")); }
                if end.is_some() { break Ok(()); }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => break Err(format!("request not finished within {} s", time.as_secs_f32())),
            Err(e) => break Err(format!("could not read the request: {e}")),
        }
    };
    // The deadline was for the request only: a plan review holds the socket open on purpose.
    let _ = stream.set_read_timeout(None);
    outcome.map(|()| String::from_utf8_lossy(&bytes).into_owned())
}

pub(crate) fn serve(stream: UnixStream, tx: async_channel::Sender<Request>) {
    // First, while the caller is surely alive: a pid may be reused once it is gone.
    let from = crate::caller::peer(&stream);
    let line = match read_request(&stream, MAX_REQUEST, REQUEST_TIME) {
        Ok(line) => line,
        Err(e) => {
            let _ = (&stream).write_all(reply_line(json!({ "error": e })).as_bytes());
            return;
        }
    };
    let reply = match serde_json::from_str::<Value>(&line) {
        Ok(cmd) if matches!(cmd["do"].as_str(), Some("plan.review" | "plan.edit")) => {
            return serve_plan(stream, tx, cmd["args"].clone(), cmd["do"] == "plan.edit");
        }
        Ok(cmd) if cmd.get("run").is_some() => return serve_run(stream, tx, from, cmd),
        Ok(cmd) if cmd["do"] == "plan.answered" => match serde_json::from_value(cmd["args"].clone()) {
            Ok(session) => { let _ = tx.send_blocking(Request::PlanAnswered(session)); json!({}) }
            Err(error) => json!({ "error": format!("bad plan session: {error}") }),
        },
        Ok(cmd) => {
            let (timeout, slow) = reply_timeout(&cmd);
            let (reply_tx, reply_rx) = std::sync::mpsc::channel();
            let _ = tx.send_blocking(Request::Control { cmd, from, reply: reply_tx });
            await_reply(&reply_rx, timeout, slow)
        }
        Err(e) => json!({ "error": format!("bad request: {e}") }),
    };
    write_reply(&stream, reply, |unsent| {
        if tx.send_blocking(unsent).is_err() { tracing::warn!("the window closed before the answer was read"); }
    });
}

/// A held request ends when the person answers, the hook disconnects, or the deadline expires.
fn serve_plan(mut stream: UnixStream, tx: async_channel::Sender<Request>, args: Value, editing: bool) {
    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = crate::plan_review::ReviewId(NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let (reply, response) = std::sync::mpsc::channel();
    let wait = if editing { crate::plan_review::WAIT } else {
        serde_json::from_value::<crate::plan_review::Harness>(args["harness"].clone()).unwrap_or_default().wait()
    };
    let request = if editing {
        serde_json::from_value(args).map(|request| Request::PlanEdit { id, request, reply })
    } else {
        serde_json::from_value(args).map(|request| Request::PlanReview { id, request, reply })
    };
    let request = match request {
        Ok(request) => request,
        Err(error) => {
            let _ = writeln!(stream, "{}", json!({"error": format!("bad plan review request: {error}")}));
            return;
        }
    };
    let Ok(mut observer) = stream.try_clone() else { return; };
    if tx.send_blocking(request).is_err() { return; }
    let close = tx.clone();
    std::thread::spawn(move || {
        let _ = observer.read(&mut [0]);
        let _ = close.send_blocking(Request::PlanReviewClosed(id));
    });
    let reply = response.recv_timeout(wait).unwrap_or_else(|_|
        if editing { json!({"edit":"cancel"}) } else { json!({"decision":"cancel"}) });
    let _ = writeln!(stream, "{reply}");
    let _ = stream.shutdown(Shutdown::Both);
}

/// One Canopy per home: a second launch brings the running window to the
/// front and quits. True when one is running (even one too busy to answer:
/// a second window would ring every alert twice).
pub fn raise_running() -> bool {
    raise_running_at(&running_socket())
}

fn raise_running_at(path: &std::path::Path) -> bool {
    let Ok(mut stream) = UnixStream::connect(path) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    if stream.write_all(format!("{}\n", json!({ "raise": true })).as_bytes()).is_ok() {
        let _ = BufReader::new(&stream).read_line(&mut String::new());
    }
    true
}

/// Sends one command to the window and reads its reply. A `do` whose inherited terminal id cannot
/// be proven is refused here, with the reason.
pub fn call(cmd: &Value) -> Result<Value, String> {
    let caller = if cmd.get("do").is_some() { proven_caller()? } else { None };
    let (reply, mismatch) = exchange(&with_caller(cmd, caller), Duration::from_secs(MAX_ASK_WAIT + 35))?;
    if let Some(warning) = mismatch { eprintln!("canopy: {warning}"); }
    Ok(reply)
}

/// A `do` request from a Canopy terminal says which one. The window asks the system instead
/// (`crate::caller::Source`); windows from before that, and Windows, read this.
pub(crate) fn with_caller(cmd: &Value, caller: Option<&str>) -> Value {
    let mut cmd = cmd.clone();
    if let (Some(caller), Some(map)) = (caller.filter(|c| !c.is_empty()), cmd.as_object_mut())
        && (map.contains_key("do") || map.contains_key("run"))
    {
        map.insert("caller".into(), json!(caller));
    }
    cmd
}

/// As [`call`], without the build warning: hooks must print nothing of their own.
pub(crate) fn call_timeout(cmd: &Value, timeout: Duration) -> Result<Value, String> {
    exchange(cmd, timeout).map(|(reply, _)| reply)
}

/// The reply, and the warning when the window is another build.
fn exchange(cmd: &Value, timeout: Duration) -> Result<(Value, Option<String>), String> {
    let mut cmd = cmd.clone();
    if let Some(map) = cmd.as_object_mut() { map.insert("build".into(), json!(build())); }
    let path = running_socket();
    let mut stream = UnixStream::connect(&path).map_err(|e| format!("no Canopy window at {}: {e}", path.display()))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let mut line = String::new();
    if stream.write_all(format!("{cmd}\n").as_bytes()).is_err() || !BufReader::new(&stream).read_line(&mut line).is_ok_and(|n| n > 0) {
        return Err("the window hung up before it answered".into());
    }
    let mut reply: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    let mismatch = take_build(&mut reply);
    Ok((reply, mismatch))
}

/// `canopy ping`: Ok when the window shows the caller's terminal, else why not. `caller` is
/// the proven terminal id, or why there is none.
fn ping(caller: Result<&str, &str>, ask: impl FnOnce(&str) -> Result<Value, String>) -> Result<(), String> {
    let id = caller.map_err(str::to_owned)?;
    let reply = ask(id)?;
    if reply["live"] == true { return Ok(()); }
    Err(reply["error"].as_str().map_or_else(|| format!("the Canopy window does not show terminal {id}"), str::to_owned))
}

/// The client side; returns the process exit code.
pub fn client(args: &[String]) -> i32 {
    if args == ["ping"] {
        let caller = crate::caller::current().map(|c| c.id.as_str());
        return match ping(caller, |id| call(&json!({ "ping": id }))) {
            Ok(()) => 0,
            Err(why) => {
                eprintln!("canopy: {why}");
                3
            }
        };
    }
    // The orchestrator's tools, for scripts/orchestrator-eval.ts.
    if args == ["commands", "--tools"] {
        let tools: Vec<Value> = crate::orchestrator::definitions_with_ask().into_iter().map(|t| json!({"name": t.name, "description": t.description, "schema": t.schema})).collect();
        println!("{}", serde_json::to_string_pretty(&tools).unwrap());
        return 0;
    }
    if args == ["commands"] {
        println!("{}", serde_json::to_string_pretty(&crate::commands::listing()).unwrap());
        return 0;
    }
    let cmd = match args {
        [verb, rest @ ..] if verb == "shot" && rest.len() <= 1 => {
            let path = PathBuf::from(rest.first().map(String::as_str).unwrap_or("canopy-shot.png"));
            let path = match std::path::absolute(path) {
                Ok(path) => path,
                Err(e) => return fail(&format!("cannot resolve screenshot path: {e}")),
            };
            if path.extension().is_none_or(|ext| !ext.eq_ignore_ascii_case("png")) {
                return fail("screenshot path must end in .png");
            }
            json!({ "shot": path })
        },
        [verb] if verb == "status" => json!({ "status": true }),
        [verb] if verb == "ls" => json!({ "ls": true }),
        [verb, command, rest @ ..] if verb == "do" => match parse_args(command, rest) {
            Ok(a) => json!({ "do": command, "args": a }),
            Err(e) => return fail(&e),
        },
        _ => return fail("usage: canopy ping | canopy ls | canopy commands | canopy status | canopy shot [file.png] | canopy do <command> [--arg value ... | json]"),
    };
    let reply = match call(&cmd) { Ok(r) => r, Err(e) => return fail(&e) };
    if args.first().is_some_and(|v| v == "shot") {
        // Still waiting for the user's yes: nothing was saved.
        if let Some(error) = reply.get("error").or(reply.get("asked")) {
            return fail(error.as_str().unwrap_or("screenshot failed"));
        }
        let Some(path) = reply.get("path").and_then(Value::as_str) else {
            return fail("the window returned no screenshot path");
        };
        println!("{path}");
    } else {
        println!("{}", serde_json::to_string_pretty(&reply).unwrap_or_default());
    }
    if reply.get("error").is_some() { 1 } else { 0 }
}

/// `--name api --argv '["pi"]'`, or one JSON object. A flag the command declares as a string stays
/// as typed (`--name 2024`); others that parse as JSON are JSON. `null` omits any argument.
fn parse_args(command: &str, rest: &[String]) -> Result<Value, String> {
    let name = crate::keys::current(command);
    let spec = crate::commands::find(name.split(':').next().unwrap_or_default());
    match rest {
        [] => Ok(Value::Null),
        [raw] if raw.trim_start().starts_with('{') => serde_json::from_str(raw).map_err(|e| format!("args are not JSON: {e}")),
        _ => {
            let mut out = serde_json::Map::new();
            let mut it = rest.iter();
            while let Some(flag) = it.next() {
                let key = flag.strip_prefix("--").ok_or_else(|| format!("expected --<arg>, got {flag:?}"))?;
                let value = it.next().ok_or_else(|| format!("--{key} needs a value"))?;
                let raw = value != "null" && spec.is_some_and(|c| c.args.iter().any(|a| a.name == key && a.ty.is_string()));
                let v = serde_json::from_str::<Value>(value).ok().filter(|v| !raw && !v.is_string()).unwrap_or_else(|| Value::String(value.clone()));
                out.insert(key.to_owned(), v);
            }
            Ok(Value::Object(out))
        }
    }
}

/// Encode before opening the destination: GPU errors must not truncate a good shot.
pub fn save_shot(window: &gpui::Window, path: &std::path::Path) -> anyhow::Result<()> {
    save_png(&window.render_to_image()?, path)
}

/// Encodes a PNG and atomically replaces its destination.
pub fn save_png(image: &image::RgbaImage, path: &std::path::Path) -> anyhow::Result<()> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, image.width(), image.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        encoder.write_header()?.write_image_data(image.as_raw())?;
    }
    // A sibling temporary file keeps publication on the same filesystem.
    // Unique per save: two saves into one folder at once must not share a temporary file.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temporary = path.with_file_name(format!(".canopy-shot-{}-{n}.png", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
    let result = (|| -> anyhow::Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

fn fail(message: &str) -> i32 {
    eprintln!("canopy: {message}");
    2
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_flag_declared_as_a_string_stays_one() {
        let flag = |command: &str, key: &str, value: &str| parse_args(command, &[format!("--{key}"), value.into()]).unwrap()[key].clone();
        assert_eq!(flag("tab.rename", "name", "2024"), json!("2024"));
        assert_eq!(flag("tab.rename", "name", "null"), Value::Null);
        assert_eq!(flag("tab.move", "index", "2"), json!(2));
        assert_eq!(flag("mymod.go", "name", "2"), json!(2));
    }

    #[test]
    fn requests_from_a_terminal_name_their_caller() {
        let cmd = json!({"do":"agent.stop","args":{"terminal":"t3"}});
        assert_eq!(with_caller(&cmd, Some("t1"))["caller"], "t1");
        assert!(with_caller(&cmd, None).get("caller").is_none() && with_caller(&cmd, Some("")).get("caller").is_none());
        assert!(with_caller(&json!({"ls":true}), Some("t1")).get("caller").is_none());
    }

    #[test]
    fn another_build_is_told_and_never_reaches_the_reply() {
        let line = reply_line(json!({"ok": true}));
        let mut same: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(take_build(&mut same), None);
        assert_eq!(same, json!({"ok": true}));
        let mut other = json!({"ok": true, "app_build": "0.0.1 abc"});
        assert!(take_build(&mut other).unwrap().contains("0.0.1 (abc)"));
        assert_eq!(other, json!({"ok": true}));
        // A window that predates this names no build.
        assert!(take_build(&mut json!({"ok": true})).unwrap().contains("older"));
        assert_eq!(shown_build("1.2.3 "), "1.2.3");
    }

    #[test]
    fn ping_says_which_step_failed() {
        let live = |_: &str| Ok(json!({"live": true}));
        assert_eq!(ping(Ok("t1"), live), Ok(()));
        assert_eq!(ping(Err("run this inside a Canopy terminal"), live).unwrap_err(), "run this inside a Canopy terminal");
        assert_eq!(ping(Ok("t1"), |_| Err("no Canopy window at x".into())).unwrap_err(), "no Canopy window at x");
        assert_eq!(ping(Ok("t1"), |_| Ok(json!({"live": false}))).unwrap_err(), "the Canopy window does not show terminal t1");
    }

    /// Only the same live process is typed into: not a shell it left behind, a new one, or a finished terminal.
    #[test]
    fn an_answer_reaches_only_the_process_that_asked() {
        let then = json!({"created_ms":1,"pid":10,"foreground":{"pid":11},"program":{"key":"claude"},"state":"live","status":"working"});
        let asker = Asker::of("t1", &then);
        let mut now = then.clone();
        now["status"] = json!("idle");
        assert!(asker.still_in(&now));
        for (key, value) in [("state", json!("finished")), ("pid", json!(12)), ("created_ms", json!(2)), ("foreground", json!({"pid":10})), ("program", json!({"key":"shell"}))] {
            let mut now = then.clone();
            now[key] = value;
            assert!(!asker.still_in(&now), "{key}");
        }
    }

    #[test]
    fn a_question_holds_the_request_and_a_gone_command_gets_the_answer_typed() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(json!({"waiting": true})).unwrap();
        tx.send(json!({"ok": true, "approved": true})).unwrap();
        assert_eq!(await_reply(&rx, Duration::from_millis(1), false)["approved"], true);
        tx.send(json!({"waiting": true})).unwrap();
        drop(tx);
        assert!(await_reply(&rx, Duration::from_millis(1), false)["error"].as_str().unwrap().contains("closed before the user answered"));
        let tell = Tell { asker: Asker::of("t1", &json!({"pid": 1})), text: "Canopy: yes".into() };
        let reply = json!({"approved": true, "tell": tell.clone()});
        let (here, there) = UnixStream::pair().unwrap();
        write_reply(&here, reply.clone(), |_| panic!("the command read it"));
        let mut line = String::new();
        BufReader::new(&there).read_line(&mut line).unwrap();
        assert!(!line.contains("tell"), "{line}");
        // Also shut our own side: a dropped peer can stay open in another test's child until it execs.
        drop(there);
        let _ = here.shutdown(std::net::Shutdown::Write); // errors when the peer is already gone
        let mut told = None;
        write_reply(&here, reply, |unsent| if let Request::Tell(t) = unsent { told = Some(t) });
        assert_eq!(told, Some(tell));
        let mut unread = None;
        write_reply(&here, json!({"answer": "a", "unread": "t1"}), |unsent| if let Request::Unread(t) = unsent { unread = Some(t) });
        assert_eq!(unread.as_deref(), Some("t1"));
    }

    #[test]
    fn a_second_launch_raises_the_running_window() {
        let dir = std::env::temp_dir().join(format!("canopy-raise-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("canopy.sock");
        // Nothing running: this launch opens its own window.
        assert!(!raise_running_at(&path));
        // One running: it gets asked to come to the front.
        let listener = UnixListener::bind(&path).unwrap();
        let asked = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            (&stream).write_all(b"{\"ok\":true}\n").unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        });
        assert!(raise_running_at(&path));
        assert_eq!(asked.join().unwrap(), json!({ "raise": true }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn reply_to(stream: &UnixStream) -> String {
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply).unwrap();
        reply
    }

    #[test]
    fn a_stalled_or_oversized_request_gets_an_error_not_a_held_thread() {
        // Half a line and silence: the read gives up at the deadline.
        let (client, server) = UnixStream::pair().unwrap();
        (&client).write_all(b"{\"do\":").unwrap();
        let error = read_request(&server, 1024, Duration::from_millis(50)).unwrap_err();
        assert!(error.contains("not finished"), "{error}");
        // A client dripping one byte at a time does not get a fresh deadline per byte.
        let (client, server) = UnixStream::pair().unwrap();
        let drip = std::thread::spawn(move || for _ in 0..40 {
            if (&client).write_all(b"x").is_err() { break; }
            std::thread::sleep(Duration::from_millis(25));
        });
        let started = std::time::Instant::now();
        let error = read_request(&server, 1024, Duration::from_millis(200)).unwrap_err();
        assert!(error.contains("not finished") && started.elapsed() < Duration::from_millis(600), "{error} after {:?}", started.elapsed());
        drop(server);
        drip.join().unwrap();
        // A line past the cap stops at the cap, without waiting for its end.
        let (client, server) = UnixStream::pair().unwrap();
        (&client).write_all(&[b'x'; 64]).unwrap();
        let error = read_request(&server, 16, Duration::from_secs(5)).unwrap_err();
        assert!(error.contains("larger than 16"), "{error}");
        // A normal line passes, and the socket is left without a deadline.
        let (client, server) = UnixStream::pair().unwrap();
        (&client).write_all(b"{\"ls\":true}\n").unwrap();
        assert_eq!(read_request(&server, 1024, Duration::from_secs(5)).unwrap(), "{\"ls\":true}\n");
        assert_eq!(server.read_timeout().unwrap(), None);
    }

    /// The runner against a window that answers from a script: each step is its own request from the
    /// same caller, `$n` is filled in, and the first error skips the rest.
    #[test]
    fn a_run_stops_at_the_first_failure() {
        let (client, server) = UnixStream::pair().unwrap();
        let (tx, rx) = async_channel::unbounded();
        let window = std::thread::spawn(move || {
            let mut seen = vec![];
            while let Ok(Request::Control { cmd, reply, .. }) = rx.recv_blocking() {
                let answer = if cmd.get("run_check").is_some() {
                    let step = |verb: &str, command: &str, args: Value| json!({"do": verb, "command": command, "args": args});
                    json!({"run": "r1", "timeout": 60, "steps": [
                        step("open", "canvas.pane_new", json!({"kind": "browser"})),
                        step("close", "canvas.close", json!({"pane": "$1"})),
                        step("read", "canvas.pane_read", json!({"pane": "p9"})),
                        step("list", "canvas.pane_list", json!({})),
                    ]})
                } else {
                    seen.push(cmd.clone());
                    match cmd["do"].as_str() {
                        Some("canvas.pane_new") => json!({"pane": "p4"}),
                        Some("canvas.close") => json!({"ok": true}),
                        _ => json!({"error": "no pane p9"}),
                    }
                };
                let _ = reply.send(answer);
                if cmd.get("run_record").is_some() { break; }
            }
            seen
        });
        (&client).write_all(b"{\"run\":[],\"caller\":\"t1\",\"build\":\"b\"}\n").unwrap();
        serve(server, tx);
        let result: Value = serde_json::from_str(&reply_to(&client)).unwrap();
        assert_eq!(result["ok"], false);
        assert_eq!(result["steps"], json!([{"do":"open","pane":"p4"}, {"do":"close","target":"p4","ok":true}, {"do":"read","target":"p9","error":"no pane p9"}, {"do":"list","skipped":true}]));
        let seen = window.join().unwrap();
        assert_eq!(seen[1]["args"], json!({"pane": "p4"}));
        assert!(seen.iter().all(|c| c["caller"] == "t1" && c["build"] == "b"), "{seen:?}");
        assert_eq!(seen.len(), 4, "three steps and the record: {seen:?}");
    }

    /// A script's step: the window sees its `script` field, and a spent budget runs nothing.
    #[test]
    fn a_script_step_keeps_to_the_time_left() {
        let (client, server) = UnixStream::pair().unwrap();
        let (tx, rx) = async_channel::unbounded();
        let window = std::thread::spawn(move || {
            let mut seen = vec![];
            while let Ok(Request::Control { cmd, reply, .. }) = rx.recv_blocking() {
                let _ = reply.send(json!({"run": "r1", "timeout": 60, "steps": [{"do": "list", "command": "canvas.pane_list", "args": {}}]}));
                seen.push(cmd.clone());
                if cmd.get("run_record").is_some() { break; }
            }
            seen
        });
        (&client).write_all(b"{\"run\":[],\"script\":{\"run\":\"r1\",\"left_ms\":0}}\n").unwrap();
        serve(server, tx);
        let result: Value = serde_json::from_str(&reply_to(&client)).unwrap();
        assert!(result["steps"][0]["error"].as_str().unwrap().contains("run.timeout"), "{result}");
        assert_eq!((&result["timeout"], &result["worked_ms"]), (&json!(60), &json!(0)));
        let seen = window.join().unwrap();
        assert_eq!(seen[0]["script"]["run"], "r1");
        assert_eq!(seen.len(), 2, "the check and the record: {seen:?}");
    }

    #[test]
    fn a_client_that_hung_up_is_gone() {
        let (client, server) = UnixStream::pair().unwrap();
        assert!(!gone(&server));
        // Not a drop: a program another test is just starting holds a copy of the socket for a moment.
        client.shutdown(std::net::Shutdown::Both).unwrap();
        assert!(gone(&server));
    }

    #[test]
    fn serve_answers_a_bad_request_with_an_error() {
        let (client, server) = UnixStream::pair().unwrap();
        let (tx, _rx) = async_channel::unbounded();
        (&client).write_all(b"not json\n").unwrap();
        serve(server, tx);
        assert!(reply_to(&client).contains("bad request"));
    }
}
