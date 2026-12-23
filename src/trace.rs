//! The orchestrator's local trace (`trace.enabled`): what each turn, model call, action and helper
//! report took, and how long it waited for the user. The chat controller feeds a [`Tracer`]; a finished turn becomes a [`Batch`] the
//! window writes off the UI thread, as JSON lines in `<app home>/traces`, one file per thread per
//! day, readable by the owner only. Nothing is sent anywhere. `scripts/trace-view` reads the
//! files. See docs/canopy/traces-and-evals.md.

use std::io::{Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::NaiveDate;
use serde_json::{Map, Value, json};

use crate::brain::{Question, TokenUsage, ToolCallId};
use crate::orchestrator::{Look, Step, Tool};

/// The most bytes of one stored text.
const TEXT_BYTES: usize = 4000;
/// The most bytes of a stored error.
const ERROR_BYTES: usize = 300;
/// The most spans of one turn.
const MAX_SPANS: usize = 200;
/// The most bytes of one day's file of a thread.
const FILE_BYTES: u64 = 10 * 1024 * 1024;

/// Where and what to record.
#[derive(Clone, Debug)]
pub struct Config {
    pub dir: PathBuf,
    /// Also store message text, arguments and results (redacted).
    pub content: bool,
    pub keep_days: u32,
}

/// The folder the app writes to.
pub fn default_dir() -> PathBuf { crate::mods::app_dir().join("traces") }

/// A call of `look` or `act` that has not been answered.
struct Call {
    id: ToolCallId,
    tool: Tool,
    args: Value,
    start: Instant,
    /// Its actions were recorded one by one, so the call itself is not.
    stepped: bool,
}

/// The turn being recorded.
struct Turn {
    thread: String,
    trace: String,
    root: String,
    name: &'static str,
    start: Instant,
    start_ms: u64,
    /// When the model last got something to answer: the start of its next call.
    waiting_since: Instant,
    /// When it asked for a tool, so the call's time does not count the tool's.
    answered: Option<Instant>,
    /// When that tool was answered, if the call's usage is still to come.
    freed: Option<Instant>,
    /// The brain reports a call's usage before its tools run (an API brain): the usage itself
    /// ends the call, and `answered` stays empty.
    usage_first: bool,
    input: String,
    output: String,
    error: Option<String>,
    spans: Vec<Value>,
    calls: Vec<Call>,
    /// Since when the turn waits for the user's answer or approval.
    asking: Option<Instant>,
    /// The question of that wait and its answer, for its span; empty without `content`.
    asked: Map<String, Value>,
    usage: TokenUsage,
    /// The prompt size of the latest model call.
    context: u64,
}

/// Records one chat's turns. Off until [`Tracer::configure`] gives it somewhere to write.
#[derive(Default)]
pub struct Tracer {
    config: Option<Config>,
    model: String,
    effort: String,
    turn: Option<Turn>,
    ready: Vec<Batch>,
    /// The last turn that ended while an `act` was unanswered: its list may still be running.
    late: Option<(Turn, Config)>,
    /// A write failed and the user has been told.
    pub told: bool,
}

/// The lines of one finished turn, ready to append.
pub struct Batch {
    /// The turn's trace id, which the evals write beside each verdict.
    #[cfg(test)]
    pub trace: String,
    path: PathBuf,
    day: NaiveDate,
    keep_days: u32,
    text: String,
}

/// A random id of `words` 16-digit hex words, without a dependency.
fn id(words: usize) -> String {
    use std::hash::{BuildHasher as _, Hasher as _};
    (0..words).map(|_| format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())).collect()
}

/// Redacted like memory, then cut: cutting first could leave half a key unrecognized.
fn clean(text: &str, max: usize) -> String {
    let mut text = crate::memory::redact(text);
    if text.len() > max {
        let mut at = max;
        while !text.is_char_boundary(at) { at -= 1; }
        text.truncate(at);
        text.push_str(" [cut]");
    }
    text
}

/// [`clean`] for arguments: every string and key is redacted before it is serialized, where an
/// escape would glue to the secret behind it.
fn clean_json(value: &Value) -> String {
    fn walk(value: &Value) -> Value {
        match value {
            Value::String(s) => crate::memory::redact(s).into(),
            Value::Array(a) => a.iter().map(walk).collect(),
            Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (crate::memory::redact(k), walk(v))).collect()),
            other => other.clone(),
        }
    }
    clean(&walk(value).to_string(), TEXT_BYTES)
}

fn tokens(u: &TokenUsage, context: u64) -> Value {
    json!({"input": u.input, "cached": u.cache_read, "cache_write": u.cache_write, "output": u.output, "context": context})
}

fn prompt(u: &TokenUsage) -> u64 { u.input + u.cache_read + u.cache_write }

fn millis(from: Instant, to: Instant) -> u64 { to.saturating_duration_since(from).as_millis() as u64 }

impl Turn {
    /// One span under the turn, from `from` for `ms`.
    fn span(&mut self, kind: &str, name: &str, from: Instant, ms: u64, extra: Map<String, Value>) {
        if self.spans.len() >= MAX_SPANS { return; }
        let mut span = json!({"trace": self.trace, "id": id(1), "parent": self.root, "kind": kind, "name": name,
            "start": self.start_ms + millis(self.start, from), "ms": ms, "ok": true});
        span.as_object_mut().expect("an object").extend(extra);
        self.spans.push(span);
    }
}

fn outcome(ok: bool, error: Option<&str>) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("ok".into(), ok.into());
    if let Some(e) = error { m.insert("error".into(), clean(e, ERROR_BYTES).into()); }
    m
}

/// `lines` of `turn`, for today's file of its thread.
fn batch<'a>(config: &Config, turn: &Turn, lines: impl Iterator<Item = &'a Value>) -> Batch {
    let text = lines.map(|s| format!("{s}\n")).collect();
    let day = crate::memory::now().date();
    Batch { #[cfg(test)] trace: turn.trace.clone(), path: config.dir.join(format!("{}.{day}.jsonl", turn.thread)), day, keep_days: config.keep_days, text }
}

impl Tracer {
    /// Takes the user's `trace.*` settings, for the turns that start from now on.
    pub fn configure(&mut self, person: &crate::settings::Person) {
        self.set(person.trace_enabled.then(|| Config { dir: default_dir(), content: person.trace_content, keep_days: person.trace_keep_days }));
    }

    pub fn set(&mut self, config: Option<Config>) { self.config = config; }

    /// The model and effort the next turns run with.
    pub fn brain(&mut self, model: &str, effort: &str) {
        self.model = model.to_owned();
        self.effort = effort.to_owned();
    }

    /// Whether the turn now waits for the user (a question or an approval). The wait is a span of
    /// its own, "waiting for you", and no model call's or action's time.
    pub fn waiting(&mut self, on: bool) {
        let Some(turn) = &mut self.turn else { return };
        let now = Instant::now();
        if on {
            if turn.asking.is_none() {
                turn.asking = Some(now);
                if !turn.usage_first { turn.answered.get_or_insert(now); }
            }
            return;
        }
        let Some(since) = turn.asking.take() else { return };
        let asked = std::mem::take(&mut turn.asked);
        turn.span("wait", "waiting for you", since, millis(since, now), asked);
        if turn.answered.is_some() { turn.freed = Some(now); } else { turn.waiting_since = now; }
        // A held `act` runs from the answer on.
        for call in &mut turn.calls { call.start = now; }
    }

    /// The questions the current wait is about.
    pub fn asked(&mut self, questions: &[Question]) {
        if !self.content() { return; }
        let Some(turn) = &mut self.turn else { return };
        let text = questions.iter().map(|q| format!("{} [{}]", q.text, q.options.iter().map(|o| o.label.as_str()).collect::<Vec<_>>().join(" | ")))
            .collect::<Vec<_>>().join("\n");
        turn.asked.insert("input".into(), clean(&text, TEXT_BYTES).into());
    }

    /// The user's answer to them. Call before [`Tracer::waiting`] ends the wait.
    pub fn answered(&mut self, answer: &str) {
        if !self.content() { return; }
        if let Some(turn) = &mut self.turn { turn.asked.insert("output".into(), clean(answer, TEXT_BYTES).into()); }
    }

    fn content(&self) -> bool { self.config.as_ref().is_some_and(|c| c.content) }

    /// A turn starts on `thread`. `name` is "turn", or "report" for one a helper's report starts.
    pub fn begin(&mut self, thread: &str, name: &'static str, input: &str) {
        self.stop();
        if self.config.is_none() { return; }
        let now = Instant::now();
        self.turn = Some(Turn {
            thread: thread.to_owned(), trace: id(2), root: id(1), name, start: now, start_ms: crate::model::now_ms(), waiting_since: now, answered: None, freed: None, usage_first: false,
            input: if self.content() { clean(input, TEXT_BYTES) } else { String::new() },
            output: String::new(), error: None, spans: vec![], calls: vec![], asking: None, asked: Map::new(), usage: TokenUsage::default(), context: 0,
        });
    }

    /// One model call ended, with its own usage.
    pub fn model_call(&mut self, usage: &TokenUsage) {
        let (model, effort) = (self.model.clone(), self.effort.clone());
        let Some(turn) = &mut self.turn else { return };
        // shortcut: the order is read off the latest usage, so a call with no look or act in a
        // usage-after brain times the next one short; have the brain say its order if it gets one.
        turn.usage_first = turn.answered.is_none();
        let end = turn.answered.take().unwrap_or_else(Instant::now);
        let mut extra = Map::new();
        extra.insert("model".into(), model.into());
        extra.insert("effort".into(), effort.into());
        extra.insert("tokens".into(), tokens(usage, prompt(usage)));
        turn.span("model", "model call", turn.waiting_since, millis(turn.waiting_since, end), extra);
        turn.waiting_since = turn.freed.take().unwrap_or(end);
        turn.usage.input += usage.input;
        turn.usage.cache_read += usage.cache_read;
        turn.usage.cache_write += usage.cache_write;
        turn.usage.output += usage.output;
        turn.context = prompt(usage);
    }

    /// The model called `look` or `act` and waits.
    pub fn tool_started(&mut self, call: &ToolCallId, tool: Tool, args: &Value) {
        let Some(turn) = &mut self.turn else { return };
        let now = Instant::now();
        if !turn.usage_first { turn.answered.get_or_insert(now); }
        turn.calls.push(Call { id: call.clone(), tool, args: args.clone(), start: now, stepped: false });
    }

    /// The actions of the `act` call `call`, as they ran. A list that outlives its turn (the
    /// user stopped it, or left the thread, while a message was typed) is still added to it.
    pub fn steps(&mut self, call: &ToolCallId, steps: &[Step]) {
        let content = self.content();
        let has = |t: &Turn| t.calls.iter().any(|c| c.id == *call);
        let running = self.turn.as_ref().is_some_and(has);
        let turn = if running { self.turn.as_mut() } else { self.late.as_mut().map(|l| &mut l.0).filter(|t| has(t)) };
        let Some(turn) = turn else { return };
        let Some(at) = turn.calls.iter().position(|c| c.id == *call) else { return };
        turn.calls[at].stepped = true;
        let args = turn.calls[at].args.clone();
        for (i, step) in steps.iter().enumerate() {
            let mut extra = outcome(step.error.is_none(), step.error.as_deref());
            if content { extra.insert("input".into(), clean_json(&args["actions"][i]).into()); }
            turn.span("action", step.verb, step.start, step.ms, extra);
        }
        if !running && let Some((turn, config)) = self.late.take() {
            self.ready.push(batch(&config, &turn, turn.spans.iter()));
        }
    }

    /// The tool call was answered.
    pub fn tool_ended(&mut self, call: &ToolCallId, ok: bool, result: &str) {
        let content = self.content();
        let Some(turn) = &mut self.turn else { return };
        let Some(at) = turn.calls.iter().position(|c| c.id == *call) else { return };
        let call = turn.calls.remove(at);
        let now = Instant::now();
        if turn.answered.is_some() { turn.freed = Some(now); } else { turn.waiting_since = now; }
        if call.stepped { return; }
        // Only `look`'s kind is kept without content: its target and the result are the user's.
        let name = match call.tool {
            Tool::Look => format!("look {}", call.args["what"].as_str().filter(|w| Look::KINDS.contains(w)).unwrap_or("?")),
            Tool::Act => "act".to_owned(),
            // Recorded as the wait it is, see `waiting`.
            Tool::Ask => "ask".to_owned(),
        };
        let mut extra = outcome(ok, (!ok).then_some(result));
        if content {
            extra.insert("input".into(), clean_json(&call.args).into());
            extra.insert("output".into(), clean(result, TEXT_BYTES).into());
        }
        turn.span("action", &name, call.start, millis(call.start, now), extra);
    }

    /// A helper finished, asked or failed. With no turn running it is a trace of its own.
    pub fn report(&mut self, thread: &str, need: &str, line: &str) {
        let alone = self.turn.is_none();
        if alone { self.begin(thread, "report", ""); }
        let content = self.content();
        let Some(turn) = &mut self.turn else { return };
        let mut extra = Map::new();
        if content { extra.insert("output".into(), clean(line, TEXT_BYTES).into()); }
        turn.span("report", &format!("helper report: {need}"), Instant::now(), 0, extra);
        if alone { self.finish(None); }
    }

    /// A piece of the reply.
    pub fn said(&mut self, text: &str) {
        if !self.content() { return; }
        let Some(turn) = &mut self.turn else { return };
        if !turn.output.is_empty() { turn.output.push('\n'); }
        turn.output.push_str(&clean(text, TEXT_BYTES));
    }

    /// Why the running turn failed.
    pub fn problem(&mut self, message: &str) {
        if let Some(turn) = &mut self.turn { turn.error.get_or_insert_with(|| clean(message, ERROR_BYTES)); }
    }

    /// The turn ended. `usage` stands in when the brain reported no single calls.
    pub fn finish(&mut self, usage: Option<&TokenUsage>) {
        self.waiting(false);
        let Some(config) = &self.config else { self.turn = None; return };
        let Some(mut turn) = self.turn.take() else { return };
        let mut used = turn.usage;
        let mut context = turn.context;
        if let Some(u) = usage.filter(|_| context == 0) {
            used = *u;
            context = prompt(u);
        }
        let mut root = json!({"trace": turn.trace, "id": turn.root, "parent": null, "kind": "turn", "name": turn.name, "thread": turn.thread,
            "start": turn.start_ms, "ms": millis(turn.start, Instant::now()), "model": self.model, "effort": self.effort,
            "tokens": tokens(&used, context), "ok": turn.error.is_none()});
        if let Some(e) = &turn.error { root["error"] = e.as_str().into(); }
        if !turn.input.is_empty() { root["input"] = turn.input.as_str().into(); }
        if !turn.output.is_empty() { root["output"] = turn.output.as_str().into(); }
        self.ready.push(batch(config, &turn, std::iter::once(&root).chain(&turn.spans)));
        if turn.calls.iter().any(|c| c.tool == Tool::Act) {
            turn.spans.clear();
            self.late = Some((turn, config.clone()));
        }
    }

    /// The turn was cut off: the process ended, or the thread was left.
    pub fn stop(&mut self) {
        if self.turn.is_none() { return; }
        self.problem("stopped before the turn ended");
        self.finish(None);
    }

    /// The finished turns, to write.
    pub fn take(&mut self) -> Vec<Batch> { std::mem::take(&mut self.ready) }
}

impl Batch {
    /// Appends the turn. A new file first removes the ones older than `keep_days`. Blocks on disk.
    pub fn write(&self) -> Result<(), String> {
        self.append().map_err(|e| format!("cannot write {}: {e}", self.path.display()))
    }

    fn append(&self) -> std::io::Result<()> {
        let dir = self.path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
        let mut folder = std::fs::DirBuilder::new();
        folder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.create(dir)?;
        let size = std::fs::metadata(&self.path).map(|m| m.len()).ok();
        if size.unwrap_or(0) + self.text.len() as u64 > FILE_BYTES {
            return Err(std::io::Error::other("today's trace file of this thread is full (10 MB)"));
        }
        if size.is_none() { prune(dir, self.day, self.keep_days); }
        let mut options = std::fs::OpenOptions::new();
        options.read(true).append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&self.path)?;
        // A write cut short left half a line: this turn starts below it, so only that line is lost.
        if size.unwrap_or(0) > 0 {
            let mut last = [0];
            file.seek(std::io::SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
            if last != *b"\n" { file.write_all(b"\n")?; }
        }
        file.write_all(self.text.as_bytes())
    }
}

/// Removes the trace files whose day is `keep_days` or more before `today`. Other files stay.
fn prune(dir: &Path, today: NaiveDate, keep_days: u32) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let day = name.to_str().and_then(|n| n.strip_suffix(".jsonl")).and_then(|n| n.rsplit_once('.'))
            .and_then(|(_, day)| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok());
        if day.is_some_and(|d| (today - d).num_days() >= i64::from(keep_days)) {
            // A file that stays is only disk space; the next new day tries again.
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    fn tracer(name: &str, content: bool) -> (Tracer, Dir) {
        let dir = std::env::temp_dir().join(format!("canopy-trace-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = Tracer::default();
        t.set(Some(Config { dir: dir.clone(), content, keep_days: 14 }));
        t.brain("sonnet", "low");
        (t, Dir(dir))
    }

    fn written(t: &mut Tracer) -> Vec<Value> {
        let batches = t.take();
        for b in &batches { b.write().unwrap(); }
        std::fs::read_to_string(&batches.last().expect("a batch").path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn usage(input: u64, output: u64) -> TokenUsage { TokenUsage { input, output, cache_read: 100, cache_write: 7, ..Default::default() } }

    #[test]
    fn a_turn_nests_its_calls_and_actions_and_times_them() {
        let (mut t, dir) = tracer("nest", false);
        t.begin("general.main", "turn", "make it blue");
        std::thread::sleep(std::time::Duration::from_millis(5));
        let call = ToolCallId("c1".into());
        t.tool_started(&call, Tool::Act, &json!({"actions": [{"do": "set"}, {"do": "wire"}]}));
        t.steps(&call, &[Step { verb: "set", start: Instant::now(), ms: 0, error: None }, Step { verb: "wire", start: Instant::now(), ms: 0, error: Some("no pane".into()) }]);
        t.tool_ended(&call, false, "2. wire: failed");
        t.model_call(&usage(10, 2));
        t.model_call(&usage(30, 4));
        t.finish(None);
        let lines = written(&mut t);
        let root = &lines[0];
        assert_eq!((root["kind"].as_str(), root["parent"].is_null()), (Some("turn"), true));
        assert_eq!(lines.iter().map(|l| l["name"].as_str().unwrap()).collect::<Vec<_>>(), ["turn", "set", "wire", "model call", "model call"]);
        for span in &lines[1..] {
            assert_eq!((&span["parent"], &span["trace"]), (&root["id"], &root["trace"]));
            assert!(span["start"].as_u64() >= root["start"].as_u64());
            assert!(span["start"].as_u64().unwrap() + span["ms"].as_u64().unwrap() <= root["start"].as_u64().unwrap() + root["ms"].as_u64().unwrap() + 1);
        }
        // The first call ended when the tool was asked for, so it holds the wait before it.
        assert!(lines[3]["ms"].as_u64().unwrap() >= 5, "{}", lines[3]);
        assert_eq!((&lines[2]["ok"], &lines[2]["error"]), (&json!(false), &json!("no pane")));
        // Tokens add up over the calls; the context is the last call's.
        assert_eq!(root["tokens"], json!({"input": 40, "cached": 200, "cache_write": 14, "output": 6, "context": 137}));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let file = std::fs::read_dir(&dir.0).unwrap().next().unwrap().unwrap().path();
            assert_eq!(std::fs::metadata(file).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(std::fs::metadata(&dir.0).unwrap().permissions().mode() & 0o777, 0o700);
        }
    }

    #[test]
    fn text_is_stored_only_with_content_and_always_redacted() {
        let key = "sk-abcdefghijklmnopqrstuvwx";
        for content in [false, true] {
            let (mut t, _dir) = tracer(if content { "with" } else { "without" }, content);
            t.begin("general.main", "turn", &format!("my key is {key}"));
            let call = ToolCallId("c1".into());
            t.tool_started(&call, Tool::Look, &json!({"what": "pane", "target": "secret-pane"}));
            t.tool_ended(&call, true, &format!("screen says {key}"));
            t.said("done");
            t.problem(&format!("bad {key}"));
            t.finish(None);
            let all = written(&mut t).iter().map(Value::to_string).collect::<String>();
            assert!(!all.contains(key) && all.contains("[redacted]"), "{all}");
            assert_eq!(all.contains("my key is"), content);
            assert_eq!(all.contains("secret-pane"), content);
            assert_eq!(all.contains("screen says"), content);
            assert!(all.contains("look pane"));
        }
    }

    #[test]
    fn model_calls_are_timed_whether_usage_comes_before_or_after_the_tool() {
        let pause = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        for usage_first in [true, false] {
            let (mut t, _dir) = tracer(if usage_first { "first" } else { "after" }, false);
            t.begin("general.main", "turn", "x");
            for round in 0..3 {
                pause(10);
                if usage_first { t.model_call(&usage(1, 1)); }
                // An API brain's reply can hold several calls, run one after the other.
                for n in 0..2 {
                    let call = ToolCallId(format!("{round}-{n}"));
                    t.tool_started(&call, Tool::Look, &json!({"what": "pane"}));
                    pause(100);
                    t.tool_ended(&call, true, "ok");
                }
                if !usage_first { t.model_call(&usage(1, 1)); }
            }
            pause(10);
            t.model_call(&usage(1, 1));
            t.finish(None);
            let ms: Vec<u64> = written(&mut t).iter().filter(|l| l["kind"] == "model").map(|l| l["ms"].as_u64().unwrap()).collect();
            assert_eq!(ms.len(), 4);
            assert!(ms.iter().all(|ms| (9..100).contains(ms)), "usage first {usage_first}: {ms:?}");
        }
    }

    #[test]
    fn the_wait_for_the_user_is_its_own_span_and_nobodys_time() {
        let pause = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        for usage_first in [true, false] {
            let (mut t, _dir) = tracer(if usage_first { "wait-first" } else { "wait-after" }, false);
            t.begin("general.main", "turn", "x");
            // One finished call tells the tracer which order this brain reports in.
            if usage_first { t.model_call(&usage(1, 1)); }
            pause(5);
            if usage_first { t.model_call(&usage(1, 1)); }
            t.waiting(true);
            t.waiting(true);
            pause(200);
            t.waiting(false);
            if !usage_first { t.model_call(&usage(1, 1)); }
            pause(5);
            t.model_call(&usage(1, 1));
            t.finish(None);
            let lines = written(&mut t);
            let waits: Vec<&Value> = lines.iter().filter(|l| l["kind"] == "wait").collect();
            assert_eq!(waits.len(), 1);
            assert_eq!(waits[0]["name"], "waiting for you");
            assert!(waits[0]["ms"].as_u64().unwrap() >= 200);
            assert!(lines.iter().filter(|l| l["kind"] == "model").all(|l| l["ms"].as_u64().unwrap() < 200), "usage first {usage_first}: {lines:?}");
        }
        // A turn that ends while it waits still records the wait.
        let (mut t, _dir) = tracer("wait-end", false);
        t.begin("general.main", "turn", "x");
        t.waiting(true);
        t.finish(None);
        assert!(written(&mut t).iter().any(|l| l["kind"] == "wait"));
    }

    #[test]
    fn a_wait_records_its_question_and_answer_only_with_content() {
        let key = "sk-abcdefghijklmnopqrstuvwx";
        let choice = |label: &str| crate::brain::Choice { label: label.into(), description: String::new() };
        let questions = [Question { id: "0".into(), text: format!("Use {key}?"), options: vec![choice("health"), choice("canopy")], multi: false }];
        for content in [false, true] {
            let (mut t, _dir) = tracer(if content { "asked" } else { "asked-not" }, content);
            t.begin("general.main", "turn", "x");
            t.asked(&questions);
            t.waiting(true);
            t.answered("canopy");
            t.waiting(false);
            // An approval's wait after it carries nothing of the question.
            t.waiting(true);
            t.waiting(false);
            t.finish(None);
            let waits: Vec<Value> = written(&mut t).into_iter().filter(|l| l["kind"] == "wait").collect();
            let want = content.then_some(("Use [redacted]? [health | canopy]", "canopy"));
            assert_eq!(waits[0]["input"].as_str(), want.map(|w| w.0));
            assert_eq!(waits[0]["output"].as_str(), want.map(|w| w.1));
            assert!(waits[1]["input"].is_null() && waits[1]["output"].is_null());
        }
    }

    #[test]
    fn a_secret_behind_an_escape_is_not_stored() {
        let key = "sk-abcdefghijklmnopqrstuvwx";
        let (mut t, _dir) = tracer("escape", true);
        t.begin("general.main", "turn", "x");
        let call = ToolCallId("c1".into());
        let mut args = json!({"actions": [{"do": "message", "text": format!("key:\n{key}")}], "note\t123456789012": 1});
        args["actions"][0][format!("k\n{key}")] = json!(1);
        t.tool_started(&call, Tool::Act, &args);
        t.steps(&call, &[Step { verb: "message", start: Instant::now(), ms: 0, error: Some(format!("no pane {:?}", format!("a\n{key}"))) }]);
        t.tool_ended(&call, false, "");
        let look = ToolCallId("c2".into());
        t.tool_started(&look, Tool::Look, &args);
        t.tool_ended(&look, false, &json!({"output": format!("key:\n{key}\n123456789012\u{1b}{key}")}).to_string());
        t.problem(&format!(r#"HTTP 400: {{"error":"bad\r{key}"}}"#));
        t.finish(None);
        let all = written(&mut t).iter().map(Value::to_string).collect::<String>();
        assert!(!all.contains("abcdefghijklmnop") && !all.contains("123456789012"), "{all}");
    }

    #[test]
    fn stored_text_and_spans_are_bounded() {
        let (mut t, _dir) = tracer("bound", true);
        t.begin("general.main", "turn", &"word ".repeat(100_000));
        for _ in 0..MAX_SPANS + 50 { t.model_call(&usage(1, 1)); }
        t.finish(None);
        let lines = written(&mut t);
        assert_eq!(lines.len(), MAX_SPANS + 1);
        assert!(lines[0]["input"].as_str().unwrap().len() <= TEXT_BYTES + 6);
        // A full file takes no more.
        t.begin("general.main", "turn", "x");
        t.finish(None);
        let batch = t.take().remove(0);
        std::fs::File::options().write(true).open(&batch.path).unwrap().set_len(FILE_BYTES).unwrap();
        assert!(batch.write().unwrap_err().contains("full"));
    }

    #[test]
    fn a_torn_line_does_not_take_the_next_turn_with_it() {
        let (mut t, _dir) = tracer("torn", false);
        t.begin("general.main", "turn", "x");
        t.finish(None);
        let first = t.take().remove(0);
        first.write().unwrap();
        std::fs::OpenOptions::new().append(true).open(&first.path).unwrap().write_all(b"{\"trace\":\"ha").unwrap();
        first.write().unwrap();
        let text = std::fs::read_to_string(&first.path).unwrap();
        let read: Vec<bool> = text.lines().map(|l| serde_json::from_str::<Value>(l).is_ok()).collect();
        assert_eq!(read, [true, false, true], "{text}");
    }

    #[test]
    fn a_new_file_removes_only_old_trace_files() {
        let (mut t, dir) = tracer("keep", false);
        std::fs::create_dir_all(&dir.0).unwrap();
        let today = crate::memory::now().date();
        let name = |back: i64| format!("general.main.{}.jsonl", today - chrono::Duration::days(back));
        for f in [name(13), name(14), name(400), "notes.txt".into()] { std::fs::write(dir.0.join(f), "").unwrap(); }
        t.begin("general.main", "turn", "x");
        t.finish(None);
        t.take().remove(0).write().unwrap();
        let mut left: Vec<String> = std::fs::read_dir(&dir.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut want = vec![name(13), name(0), "notes.txt".into()];
        want.sort();
        assert_eq!(left, want);
    }

    #[test]
    fn an_unwritable_folder_is_an_error_not_a_panic_and_off_records_nothing() {
        let (mut t, dir) = tracer("unwritable", false);
        std::fs::write(&dir.0, "a file where the folder should be").unwrap();
        t.begin("general.main", "turn", "x");
        t.finish(None);
        assert!(t.take().remove(0).write().unwrap_err().starts_with("cannot write"));
        std::fs::remove_file(&dir.0).unwrap();
        t.set(None);
        t.begin("general.main", "turn", "x");
        t.report("general.main", "finished", "line");
        t.finish(None);
        assert!(t.take().is_empty());
    }
}
