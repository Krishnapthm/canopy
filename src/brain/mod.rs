//! Brains: the agent CLIs that run the orchestrator's chat pane without a terminal.
//!
//! A brain is the real `claude` or `codex` binary in its headless JSON mode, so the person's
//! own login and Canopy's hooks apply. What each CLI speaks is data (the `headless` entry of
//! programs.json); one parser per wire format turns its lines into the brain-agnostic
//! [`BrainEvent`]s below, and [`BrainCommand`]s into the lines it expects.
//!
//! ```ignore
//! let (brain, events) = brain::start(&spec)?;   // spawns the process; nothing runs before
//! brain.send(BrainCommand::SendUser("list my panes".into()));
//! while let Ok(event) = events.recv().await {   // ends when the process has exited
//!     match event { BrainEvent::ApprovalRequest { id, .. } => brain.send(BrainCommand::Approve { id, allow: true, always: false }), _ => {} }
//! }
//! ```
//!
//! A process exists only while a thread has a turn in flight or a live session. Nothing polls:
//! every thread blocks on a pipe or channel. `Brain::shutdown` (or drop) ends the process, and
//! the next [`start`] resumes the thread by its vendor session id.

pub mod api;
pub mod catalog;
pub mod claude;
pub mod codex;
pub mod files;
pub mod profile;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_channel::{Receiver, Sender};
use serde_json::Value;

use crate::orchestrator::Tool;
use crate::programs::{self, EventFormat, Launch, Mode, ModelSource, ProgramKey, SessionId};
use crate::settings::Inherit;

/// The id of one approval the brain is waiting on; answer it with [`BrainCommand::Approve`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ApprovalId(pub String);

/// The id that ties a tool's result to its call: tools can run side by side.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CallId(pub String);

/// The id of one call of `look` or `act` the brain waits on; answer it with [`BrainCommand::ToolReply`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ToolCallId(pub String);

/// What a `look` or `act` call came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolReply {
    pub text: String,
    pub ok: bool,
    /// The canvas is the answer: end the turn without another model call.
    pub end: bool,
    /// A PNG to show the model, for a screenshot.
    pub image: Option<Vec<u8>>,
}

impl ToolReply {
    pub fn ok(text: impl Into<String>) -> Self { Self { text: text.into(), ok: true, ..Self::default() } }
    pub fn error(text: impl Into<String>) -> Self { Self { text: text.into(), ..Self::default() } }
}

/// One question the brain asks the person in the middle of a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// What [`BrainCommand::Answer`] keys its answer by.
    pub id: String,
    pub text: String,
    /// The answers offered; the person may always write their own.
    pub options: Vec<Choice>,
    pub multi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice { pub label: String, pub description: String }

/// One step of the plan the brain keeps for the turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanStep { pub text: String, pub state: PlanState }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanState { Pending, Running, Done }

/// What fills the context window after a turn: the prompt of its last model call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// The model's context window in tokens, when the CLI says (0: it did not).
    pub window: u64,
    /// Every token of every model call in the turn together: what it cost, not what is in context.
    pub turn_total: u64,
}

/// Assumed when the CLI does not report the window: the common size, so compaction still works.
pub const DEFAULT_WINDOW: u64 = 200_000;

impl TokenUsage {
    /// The share of the context window the prompt filled (0.0 to 1.0 and above).
    pub fn context_share(&self) -> f32 {
        let window = if self.window == 0 { DEFAULT_WINDOW } else { self.window };
        (self.input + self.cache_read + self.cache_write) as f32 / window as f32
    }
}

/// What the person can do about an error, for the toast's action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// Nothing useful: the message says it all.
    None,
    /// Sign in to the CLI (in a terminal).
    Login,
    /// The CLI is not installed or not on the PATH.
    Install,
    /// Try the message again.
    Retry,
    /// Switch to another brain.
    SwitchBrain,
    /// An API brain has no key, and its endpoint wants one: set it in the keychain.
    KeyMissing,
    /// The endpoint refused the API key: set a new one.
    KeyRefused,
    /// The thread outgrew the model's window: fold the older turns into the summary and send again.
    Compact,
    /// It is still too long after folding: the thread can be started over.
    StartOver,
    /// Something in config.toml is wrong (a URL, a model name): open it.
    Config,
}

/// What a brain tells the chat pane. The same events whatever CLI is behind it.
#[derive(Clone, Debug, PartialEq)]
pub enum BrainEvent {
    /// The effort the process runs at, as it answered Canopy. Only shown.
    Applied { effort: String },
    /// The vendor session id; save it on the thread so the next start can resume.
    SessionStarted { session: SessionId },
    /// The saved session cannot be resumed: forget it, so the next start begins a fresh one.
    SessionLost,
    /// A piece of the reply as it streams. Untrusted text: draw it as text.
    TextDelta(String),
    /// The finished message. Replaces the deltas shown for it.
    Text(String),
    /// A piece of the brain's reasoning, or of its summary, as it streams.
    ReasoningDelta(String),
    /// The finished piece of reasoning. Replaces the deltas shown for it.
    Reasoning(String),
    /// The whole plan, each time a step changes.
    Plan(Vec<PlanStep>),
    /// A tool the brain is using, as a one-line chip.
    ToolCall { id: CallId, name: String, summary: String },
    /// What a running tool did next: a line of its output, or a step of the sub-agent it runs.
    Progress { id: CallId, text: String },
    /// How a tool call ended.
    ToolResult { id: CallId, ok: bool, summary: String },
    /// The brain calls `look` or `act` and waits: [`BrainCommand::ToolReply`] with this id. The
    /// arguments are the model's: parse them before anything acts.
    Tool { id: ToolCallId, tool: Tool, args: Value },
    /// The brain waits for the person's answers: [`BrainCommand::Answer`] with this id.
    Question { id: ApprovalId, questions: Vec<Question> },
    /// The brain waits for an answer: [`BrainCommand::Approve`] with this id.
    ApprovalRequest { id: ApprovalId, tool: String, detail: String },
    /// The brain no longer needs the answer (the CLI withdrew the request).
    ApprovalCancelled { id: ApprovalId },
    /// One model call of the turn ended, with its own usage, for the trace.
    ModelCall(TokenUsage),
    /// The turn ended, whether it succeeded or not; an `Error` or `LimitHit` before it says why.
    TurnDone { usage: TokenUsage, cost: Option<f64> },
    /// The plan's limit is used up. `reset` is when it resets, in unix seconds, when known.
    LimitHit { reset: Option<u64> },
    /// Something the person should see as a toast.
    Error { message: String, fix: Fix },
}

/// A user message as a brain gets it: the text, and the attached files as read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt { pub text: String, pub files: Vec<files::Part> }

impl From<String> for Prompt { fn from(text: String) -> Self { Self { text, files: vec![] } } }
impl From<&str> for Prompt { fn from(text: &str) -> Self { text.to_owned().into() } }
impl std::fmt::Display for Prompt { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.text) } }
impl std::ops::Deref for Prompt { type Target = str; fn deref(&self) -> &str { &self.text } }

/// What the chat pane tells a brain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainCommand {
    /// Start a turn with the person's message.
    SendUser(Prompt),
    /// Answer an [`BrainEvent::ApprovalRequest`]. `always` keeps the answer for the session.
    Approve { id: ApprovalId, allow: bool, always: bool },
    /// Answer a [`BrainEvent::Question`]: the chosen labels or the person's own text, by question id.
    Answer { id: ApprovalId, answers: BTreeMap<String, Vec<String>> },
    /// The result of a [`BrainEvent::Tool`].
    ToolReply { id: ToolCallId, reply: ToolReply },
    /// Stop the running turn.
    Interrupt,
    /// Add a message to the running turn (starts one when none runs).
    Steer(Prompt),
}

/// What a protocol wants done after one input: events for the pane, lines for the process.
#[derive(Debug, Default)]
pub struct Step {
    pub events: Vec<BrainEvent>,
    pub writes: Vec<String>,
}

/// One wire format. Pure state machines: no I/O, so each is tested against recorded lines.
pub trait Protocol: Send {
    /// Lines to write as soon as the process starts.
    fn init(&mut self) -> Step;
    /// One line the process wrote on stdout.
    fn line(&mut self, line: &str) -> Step;
    /// One command from the chat pane.
    fn command(&mut self, command: BrainCommand) -> Step;
    /// The process ended on its own: `stderr` is its last output, `success` its exit status.
    fn exited(&mut self, stderr: &str, success: bool) -> Vec<BrainEvent>;
}

/// What to start.
#[derive(Clone, Debug)]
pub struct BrainSpec {
    /// A programs.json key with a `headless` entry.
    pub program: ProgramKey,
    /// Empty: the CLI's default.
    pub model: String,
    /// Empty: the CLI's default.
    pub effort: String,
    /// The thread's saved session for this program, to resume.
    pub session: Option<SessionId>,
    pub cwd: PathBuf,
    /// The system prompt (the orchestrator's role and memory).
    pub instructions: String,
    /// Whether this is the orchestrator chat, with its two tools, or a job with none.
    pub mode: Mode,
    /// Environment for the process, such as `programs::terminal_env()` for Canopy's hooks.
    pub env: Vec<(String, String)>,
}

pub(crate) enum Input {
    Line(String),
    Command(BrainCommand),
    Closed { stderr: String, success: bool },
    Stop,
}

/// A running brain process. Dropping it ends the process.
pub struct Brain {
    input: Sender<Input>,
    /// Ends whatever the brain runs (the process, or the request in flight).
    kill: Arc<dyn Fn() + Send + Sync>,
    stopping: Arc<AtomicBool>,
}

impl Brain {
    pub(crate) fn new(input: Sender<Input>, kill: Arc<dyn Fn() + Send + Sync>, stopping: Arc<AtomicBool>) -> Self {
        Self { input, kill, stopping }
    }

    /// Hands a command to the brain. Ignored once the process has ended.
    pub fn send(&self, command: BrainCommand) {
        let _ = self.input.try_send(Input::Command(command));
    }

    /// Ends the process now. The event receiver then closes without an error event.
    pub fn shutdown(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        let _ = self.input.try_send(Input::Stop);
        (self.kill)();
    }
}

impl Drop for Brain {
    fn drop(&mut self) { self.shutdown(); }
}

fn error(message: impl Into<String>, fix: Fix) -> BrainEvent {
    BrainEvent::Error { message: message.into(), fix }
}

/// Starts the brain's process. Err: the event to show as a toast (nothing was started).
pub fn start(spec: &BrainSpec) -> Result<(Brain, Receiver<BrainEvent>), BrainEvent> {
    let headless = programs::headless(&spec.program)
        .ok_or_else(|| error(format!("{} cannot run as a brain", spec.program.0), Fix::SwitchBrain))?;
    let argv = headless.command(&Launch {
        model: &spec.model,
        effort: &spec.effort,
        session: spec.session.as_ref(),
        instructions: &spec.instructions,
        mode: spec.mode,
    }).map_err(|e| error(e, Fix::None))?;
    let protocol: Box<dyn Protocol> = match headless.format {
        EventFormat::ClaudeStreamJson => Box::new(claude::Claude::new(matches!(spec.mode, Mode::Chat(_)))),
        EventFormat::CodexAppServer => Box::new(codex::Codex::new(codex::Launch {
            cwd: spec.cwd.clone(),
            model: spec.model.clone(),
            effort: spec.effort.clone(),
            session: spec.session.clone(),
            instructions: spec.instructions.clone(),
            sandbox: headless.restrict.sandbox,
            tools: matches!(spec.mode, Mode::Chat(_)),
            isolate: spec.mode != Mode::Chat(Inherit::All),
        })),
    };
    spawn(&argv, &spec.cwd, &spec.env, protocol)
}

/// Runs `argv` with `protocol` on its pipes: a reader per output pipe and one pump that owns
/// the protocol and stdin. All three block; none polls.
pub fn spawn(argv: &[String], cwd: &std::path::Path, env: &[(String, String)], mut protocol: Box<dyn Protocol>)
    -> Result<(Brain, Receiver<BrainEvent>), BrainEvent>
{
    let (program, args) = argv.split_first().ok_or_else(|| error("empty brain command", Fix::None))?;
    let mut child = Command::new(program).args(args).current_dir(cwd).envs(env.iter().cloned())
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => error("The brain's CLI is not installed or not on the PATH.", Fix::Install),
            _ => error(format!("The brain could not start: {e}"), Fix::Retry),
        })?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        return Err(error("The brain could not open its pipes.", Fix::Retry));
    };
    let child = Arc::new(Mutex::new(child));
    let stopping = Arc::new(AtomicBool::new(false));
    let (input, inbox) = async_channel::unbounded::<Input>();
    let (events, outbox) = async_channel::unbounded::<BrainEvent>();

    let tail = Arc::new(Mutex::new(String::new()));
    let stderr_reader = {
        let tail = tail.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut tail = tail.lock().unwrap_or_else(|e| e.into_inner());
                tail.push_str(&line);
                tail.push('\n');
                let keep = tail.len().saturating_sub(2000);
                if keep > 0 { let at = (keep..tail.len()).find(|i| tail.is_char_boundary(*i)).unwrap_or(0); tail.drain(..at); }
            }
        })
    };
    {
        let (input, child) = (input.clone(), child.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if input.send_blocking(Input::Line(line)).is_err() { return; }
            }
            let _ = stderr_reader.join();
            // The output closed, so the process is ending: make sure, then read its status.
            let success = child.lock().map(|mut c| {
                if c.try_wait().ok().flatten().is_none() { let _ = c.kill(); }
                c.wait().map(|s| s.success()).unwrap_or(false)
            }).unwrap_or(false);
            let stderr = tail.lock().map(|t| t.clone()).unwrap_or_default();
            let _ = input.send_blocking(Input::Closed { stderr, success });
        });
    }
    let pump_stopping = stopping.clone();
    std::thread::spawn(move || {
        let apply = |step: Step, stdin: &mut std::process::ChildStdin| {
            for line in step.writes {
                if writeln!(stdin, "{line}").and_then(|_| stdin.flush()).is_err() { break; }
            }
            for event in step.events { let _ = events.send_blocking(event); }
        };
        apply(protocol.init(), &mut stdin);
        while let Ok(item) = inbox.recv_blocking() {
            match item {
                Input::Line(line) => apply(protocol.line(&line), &mut stdin),
                Input::Command(command) => apply(protocol.command(command), &mut stdin),
                Input::Closed { stderr, success } => {
                    if !pump_stopping.load(Ordering::SeqCst) {
                        for event in protocol.exited(&stderr, success) { let _ = events.send_blocking(event); }
                    }
                    break;
                }
                Input::Stop => break,
            }
        }
    });
    let kill = {
        let child = child.clone();
        Arc::new(move || { if let Ok(mut child) = child.lock() { let _ = child.kill(); } })
    };
    Ok((Brain { input, kill, stopping }, outbox))
}

/// What to start: an agent CLI, or Canopy's own loop on a model endpoint.
#[derive(Clone, Debug)]
pub enum Start {
    Cli(BrainSpec),
    Api(api::ApiSpec),
}

/// Starts whichever brain `spec` describes. Err: the event to show as a toast (nothing started).
pub fn start_any(spec: &Start) -> Result<(Brain, Receiver<BrainEvent>), BrainEvent> {
    match spec {
        Start::Cli(spec) => start(spec),
        Start::Api(spec) => Ok(api::start(spec.clone())),
    }
}

/// [`oneshot`] for either kind of brain. An API brain's memory job gets no tools and no history.
pub fn oneshot_any(spec: &Start, prompt: &str) -> Result<String, String> {
    match spec {
        Start::Cli(spec) => oneshot(spec, prompt),
        Start::Api(spec) => {
            let (brain, events) = api::start(api::ApiSpec { history: vec![], tools: false, ..spec.clone() });
            one_turn(brain, &events, prompt, JOB_LIMIT)
        }
    }
}

/// Runs one turn of `prompt` in a fresh, read-only session and returns the reply. For memory jobs
/// (tidy, thread summaries): nothing is shown, and any approval the brain asks for is denied.
/// Blocks until the turn ends, so call it off the UI thread.
pub fn oneshot(spec: &BrainSpec, prompt: &str) -> Result<String, String> {
    let (brain, events) = start(&BrainSpec { session: None, mode: Mode::Job, ..spec.clone() }).map_err(|e| match e { BrainEvent::Error { message, .. } => message, other => format!("{other:?}") })?;
    one_turn(brain, &events, prompt, JOB_LIMIT)
}

/// A memory job that has not answered by now is stopped, so a hung CLI cannot hold a tidy or a
/// summary (and the messages waiting on it) forever.
const JOB_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);

fn one_turn(brain: Brain, events: &Receiver<BrainEvent>, prompt: &str, limit: std::time::Duration) -> Result<String, String> {
    let brain = Arc::new(brain);
    // The watchdog sleeps on a channel that closes when the turn is over; it lives only as long as the job.
    let (finished, waiting) = std::sync::mpsc::channel::<()>();
    let watchdog = brain.clone();
    std::thread::spawn(move || if waiting.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) { watchdog.shutdown(); });
    let reply = one_turn_inner(&brain, events, prompt);
    drop(finished);
    reply
}

fn one_turn_inner(brain: &Brain, events: &Receiver<BrainEvent>, prompt: &str) -> Result<String, String> {
    brain.send(BrainCommand::SendUser(prompt.into()));
    let mut reply = vec![];
    while let Ok(event) = events.recv_blocking() {
        match event {
            BrainEvent::Text(text) => reply.push(text),
            BrainEvent::Tool { id, .. } => brain.send(BrainCommand::ToolReply { id, reply: ToolReply::error(crate::orchestrator::NO_TOOLS) }),
            BrainEvent::ApprovalRequest { id, .. } | BrainEvent::Question { id, .. } => brain.send(BrainCommand::Approve { id, allow: false, always: false }),
            BrainEvent::Error { message, .. } => return Err(message),
            BrainEvent::LimitHit { .. } => return Err("the plan's usage limit is used up".into()),
            BrainEvent::TurnDone { .. } => return Ok(reply.join("\n")),
            BrainEvent::SessionStarted { .. } | BrainEvent::SessionLost | BrainEvent::TextDelta(_) | BrainEvent::ReasoningDelta(_) | BrainEvent::Reasoning(_)
                | BrainEvent::Plan(_) | BrainEvent::Progress { .. } | BrainEvent::Applied { .. } | BrainEvent::ToolCall { .. } | BrainEvent::ToolResult { .. } | BrainEvent::ApprovalCancelled { .. } | BrainEvent::ModelCall(_) => {}
        }
    }
    Err("the brain ended before it answered".into())
}

/// One model for the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    /// The effort names this model accepts, for the effort picker.
    pub efforts: Vec<String>,
    /// The CLI's own default for this model, when it says.
    pub default_effort: Option<String>,
    pub is_default: bool,
    /// The CLI says this model takes no pictures.
    pub text_only: bool,
}

/// The models and effort names to offer for an agent, from the CLI where it can list them and
/// from programs.json otherwise. May start a short-lived process, so call it off the UI thread.
pub fn models(headless: &programs::Headless, cwd: &std::path::Path) -> Result<Vec<ModelInfo>, String> {
    match &headless.models {
        ModelSource::Static { list } => Ok(list.iter().map(|m| ModelInfo {
            id: m.id.clone(), name: m.name.clone(), efforts: headless.efforts.clone(), default_effort: None, is_default: false, text_only: false,
        }).collect()),
        ModelSource::Rpc { args } => {
            let argv = [headless.argv.as_slice(), args].concat();
            match headless.format {
                EventFormat::CodexAppServer => codex::list_models(&argv, cwd),
                EventFormat::ClaudeStreamJson => claude::list_models(&argv, cwd),
            }
        }
    }
}

/// Starts an agent, writes `lines` and returns its first line that `is_reply` accepts, then ends
/// it. No turn runs, so it costs no tokens.
fn ask(argv: &[String], cwd: &std::path::Path, lines: &[Value], is_reply: fn(&Value) -> bool) -> Result<Value, String> {
    let (program, args) = argv.split_first().ok_or("empty command")?;
    let mut child = Command::new(program).args(args).current_dir(cwd)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|e| format!("could not start: {e}"))?;
    let (mut stdin, stdout) = (child.stdin.take().ok_or("no stdin")?, child.stdout.take().ok_or("no stdout")?);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
            if is_reply(&value) { let _ = tx.send(value); return; }
        }
    });
    let written = lines.iter().try_for_each(|l| writeln!(stdin, "{l}")).and_then(|_| stdin.flush());
    let reply = written.map_err(|e| e.to_string())
        .and_then(|_| rx.recv_timeout(std::time::Duration::from_secs(20)).map_err(|_| "the model list did not arrive".to_owned()));
    let _ = child.kill();
    let _ = child.wait();
    reply
}

/// One line for a chip or card: the first line of `text`, at most `max` characters.
pub fn one_line(text: &str, max: usize) -> String {
    let first = text.trim().lines().next().unwrap_or("").trim();
    if first.chars().count() <= max { return first.to_owned(); }
    let cut: String = first.chars().take(max.saturating_sub(3)).collect();
    format!("{cut}...")
}

/// What a failure message asks of the person, from the CLI's own words.
pub fn classify_failure(text: &str) -> Fix {
    let text = text.to_lowercase();
    // A plan or credit limit, not a passing rate limit: another brain can carry on.
    if ["usage limit", "limit reached", "quota", "out of credits", "credit balance"].iter().any(|w| text.contains(w)) {
        Fix::SwitchBrain
    } else if ["log in", "login", "not logged", "authenticat", "unauthorized", "401", "invalid api key", "sign in"].iter().any(|w| text.contains(w)) {
        Fix::Login
    } else if ["not found", "no such file"].iter().any(|w| text.contains(w)) {
        Fix::Install
    } else {
        Fix::Retry
    }
}

#[cfg(test)]
pub(crate) fn fixture(name: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/headless").join(name))
        .unwrap_or_else(|e| panic!("fixture {name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_keeps_the_first_line_and_cuts_long_ones() {
        assert_eq!(one_line("  hello\nworld", 20), "hello");
        assert_eq!(one_line("abcdefghij", 8), "abcde...");
        assert_eq!(one_line("", 8), "");
    }

    #[test]
    fn failures_map_to_a_fix() {
        assert_eq!(classify_failure("Please run /login"), Fix::Login);
        assert_eq!(classify_failure("Invalid API key"), Fix::Login);
        assert_eq!(classify_failure("overloaded"), Fix::Retry);
        assert_eq!(classify_failure("You exceeded your current quota"), Fix::SwitchBrain);
        assert_eq!(classify_failure("Claude usage limit reached"), Fix::SwitchBrain);
    }

    /// A process that replays the claude fixture shows the plumbing end to end.
    #[cfg(unix)]
    #[test]
    fn a_process_delivers_events_and_closes() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/headless/claude-turn.jsonl");
        let argv = vec!["sh".to_owned(), "-c".to_owned(), format!("cat '{}'", path.display())];
        let (brain, events) = spawn(&argv, std::path::Path::new("."), &[], Box::new(claude::Claude::default())).unwrap();
        let mut seen = vec![];
        while let Ok(event) = events.recv_blocking() { seen.push(event); }
        assert!(matches!(seen.first(), Some(BrainEvent::SessionStarted { .. })), "{seen:?}");
        assert!(matches!(seen.last(), Some(BrainEvent::TurnDone { .. })), "a clean exit adds no error: {seen:?}");
        drop(brain);
    }

    #[cfg(unix)]
    #[test]
    fn a_oneshot_turn_returns_the_reply_text_and_a_crash_is_an_error() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/headless/claude-turn.jsonl");
        let argv = vec!["sh".to_owned(), "-c".to_owned(), format!("cat '{}'", path.display())];
        let (brain, events) = spawn(&argv, std::path::Path::new("."), &[], Box::new(claude::Claude::default())).unwrap();
        let secs = std::time::Duration::from_secs(30);
        assert_eq!(one_turn(brain, &events, "tidy", secs).unwrap(), "Let me look.\nTwo panes are open.");
        let argv = vec!["sh".to_owned(), "-c".to_owned(), "echo 'Please run /login' >&2; exit 1".to_owned()];
        let (brain, events) = spawn(&argv, std::path::Path::new("."), &[], Box::new(claude::Claude::default())).unwrap();
        assert!(one_turn(brain, &events, "tidy", secs).unwrap_err().contains("/login"));
        // A CLI that never answers is stopped at the limit.
        let (brain, events) = spawn(&["sh".into(), "-c".into(), "sleep 30".into()], std::path::Path::new("."), &[], Box::new(claude::Claude::default())).unwrap();
        let err = one_turn(brain, &events, "tidy", std::time::Duration::from_millis(200)).unwrap_err();
        assert!(err.contains("ended before it answered"), "{err}");
    }

    #[test]
    fn context_share_uses_the_reported_window_else_a_default() {
        let u = TokenUsage { input: 50_000, cache_read: 50_000, cache_write: 0, output: 9, window: 0, turn_total: 0 };
        assert!((u.context_share() - 0.5).abs() < 1e-6);
        assert!((TokenUsage { window: 400_000, ..u }.context_share() - 0.25).abs() < 1e-6);
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_cli_is_an_install_error_and_a_crash_names_stderr() {
        let missing = vec!["canopy-no-such-brain-cli".to_owned()];
        let err = spawn(&missing, std::path::Path::new("."), &[], Box::new(claude::Claude::default())).err().unwrap();
        assert!(matches!(err, BrainEvent::Error { fix: Fix::Install, .. }));
        let argv = vec!["sh".to_owned(), "-c".to_owned(), "echo 'Please run /login' >&2; exit 1".to_owned()];
        let (_brain, events) = spawn(&argv, std::path::Path::new("."), &[], Box::new(claude::Claude::default())).unwrap();
        let mut seen = vec![];
        while let Ok(event) = events.recv_blocking() { seen.push(event); }
        assert!(matches!(seen.as_slice(), [BrainEvent::Error { fix: Fix::Login, message }] if message.contains("/login")), "{seen:?}");
    }
}
