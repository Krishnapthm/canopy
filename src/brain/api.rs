//! API brains: Canopy's own agent loop for a model reached over HTTP (`kind = "api"`).
//!
//! The pieces, all pure except [`Curl`] and [`start`]:
//! - [`body`] builds one request for either wire format (Anthropic Messages, OpenAI chat
//!   completions) from the conversation so far and the tool definitions.
//! - [`Stream`] reads that request's server-sent events into [`BrainEvent`]s and the tool calls.
//! - [`run_turn`] is the loop: ask, run the tools the model called, append the results, ask again,
//!   until the model answers without a tool, a successful `act` ends the turn or [`MAX_ROUNDS`].
//! - [`Curl`] makes one request with the system `curl`: the key and headers go to curl's config
//!   on stdin, the body through a 0600 temp file, so the key is never in an argument list.
//! - [`start`] runs turns on a worker thread behind the same [`Brain`] handle the CLI brains use.
//!
//! The model is only contacted while a turn runs; between turns no thread polls.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_channel::Receiver;
use serde_json::{Value, json};

use super::profile::{ApiProfile, ApiWire};
use super::{Brain, BrainCommand, BrainEvent, CallId, Fix, Input, Prompt, TokenUsage, ToolCallId, ToolReply, files, one_line};
use crate::orchestrator::{self, Tool, ToolDef};

/// Tool rounds one turn may take before Canopy ends it.
pub const MAX_ROUNDS: usize = 25;
/// The longest reply asked of the model in one request.
const MAX_TOKENS: u64 = 8192;
/// How much of a tool's output goes back to the model.
const RESULT_LIMIT: usize = 12_000;
/// The line `curl -w` appends after the body: the HTTP status.
const STATUS_MARK: &str = "canopy-status:";

// ---- the conversation ---------------------------------------------------------------

/// One tool call the model made. `args` is the JSON text as streamed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub args: String,
}

/// A conversation in neutral form; [`body`] writes it in the wire format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    User(Prompt),
    Assistant { text: String, calls: Vec<Call> },
    /// The results of the previous assistant message's calls: call id, text, ok.
    Results(Vec<(String, String, bool)>),
}

/// One request's JSON body.
pub fn body(wire: ApiWire, model: &str, system: &str, msgs: &[Msg], tools: &[ToolDef]) -> Value {
    let args = |c: &Call| serde_json::from_str::<Value>(&c.args).unwrap_or_else(|_| json!({}));
    match wire {
        ApiWire::Anthropic => {
            let messages: Vec<Value> = msgs.iter().map(|m| match m {
                Msg::User(t) => json!({"role": "user", "content": files::anthropic_content(t)}),
                Msg::Assistant { text, calls } => {
                    let mut content = vec![];
                    // Anthropic refuses a text block of spaces alone.
                    if !text.trim().is_empty() { content.push(json!({"type": "text", "text": text})); }
                    content.extend(calls.iter().map(|c| json!({"type": "tool_use", "id": c.id, "name": c.name, "input": args(c)})));
                    json!({"role": "assistant", "content": content})
                }
                Msg::Results(rs) => json!({"role": "user", "content": rs.iter()
                    .map(|(id, text, ok)| json!({"type": "tool_result", "tool_use_id": id, "content": text, "is_error": !ok})).collect::<Vec<_>>()}),
            }).collect();
            let mut b = json!({"model": model, "max_tokens": MAX_TOKENS, "stream": true, "system": system, "messages": messages});
            if !tools.is_empty() {
                b["tools"] = json!(tools.iter().map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.schema})).collect::<Vec<_>>());
            }
            b
        }
        ApiWire::Openai => {
            let mut messages = vec![json!({"role": "system", "content": system})];
            for m in msgs {
                match m {
                    Msg::User(t) => messages.push(json!({"role": "user", "content": files::openai_content(t)})),
                    Msg::Assistant { text, calls } => {
                        let mut a = json!({"role": "assistant", "content": text});
                        if !calls.is_empty() {
                            a["tool_calls"] = json!(calls.iter().map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.args}})).collect::<Vec<_>>());
                        }
                        messages.push(a);
                    }
                    Msg::Results(rs) => messages.extend(rs.iter().map(|(id, text, _)| json!({"role": "tool", "tool_call_id": id, "content": text}))),
                }
            }
            let mut b = json!({"model": model, "stream": true, "stream_options": {"include_usage": true}, "messages": messages});
            if !tools.is_empty() {
                b["tools"] = json!(tools.iter().map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.schema}})).collect::<Vec<_>>());
            }
            b
        }
    }
}

// ---- reading one response -----------------------------------------------------------

#[derive(Default)]
struct Partial {
    id: String,
    name: String,
    args: String,
}

/// One streamed response: feed it each `data:` payload.
pub struct Stream {
    wire: ApiWire,
    pub text: String,
    pub reasoning: String,
    calls: Vec<Partial>,
    /// Anthropic content block index to `calls` index.
    blocks: HashMap<u64, usize>,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// The provider's own error message, when the stream carried one.
    pub error: Option<String>,
}

impl Stream {
    pub fn new(wire: ApiWire) -> Self {
        Self { wire, text: String::new(), reasoning: String::new(), calls: vec![], blocks: HashMap::new(), input: 0, output: 0, cache_read: 0, cache_write: 0, error: None }
    }

    /// The tool calls so far, with an id made up for a server that sent none.
    pub fn calls(&self) -> Vec<Call> {
        self.calls.iter().enumerate().map(|(i, c)| Call {
            id: if c.id.is_empty() { format!("call_{i}") } else { c.id.clone() }, name: c.name.clone(), args: c.args.clone(),
        }).collect()
    }

    fn delta(&mut self, text: &str, out: &mut Vec<BrainEvent>) {
        if text.is_empty() { return; }
        self.text.push_str(text);
        out.push(BrainEvent::TextDelta(text.to_owned()));
    }

    fn think(&mut self, text: &str, out: &mut Vec<BrainEvent>) {
        if text.is_empty() { return; }
        self.reasoning.push_str(text);
        out.push(BrainEvent::ReasoningDelta(text.to_owned()));
    }

    /// One `data:` payload. Returns the pane events it carries (text as it streams).
    pub fn data(&mut self, data: &str) -> Vec<BrainEvent> {
        let mut out = vec![];
        let Ok(v) = serde_json::from_str::<Value>(data) else { return out };
        if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
            self.error = Some(e["message"].as_str().or(e.as_str()).unwrap_or("the provider reported an error").to_owned());
            return out;
        }
        match self.wire {
            ApiWire::Anthropic => self.anthropic(&v, &mut out),
            ApiWire::Openai => self.openai(&v, &mut out),
        }
        out
    }

    fn anthropic(&mut self, v: &Value, out: &mut Vec<BrainEvent>) {
        let n = |x: &Value| x.as_u64().unwrap_or(0);
        match v["type"].as_str() {
            Some("message_start") => {
                let u = &v["message"]["usage"];
                (self.input, self.cache_read, self.cache_write) = (n(&u["input_tokens"]), n(&u["cache_read_input_tokens"]), n(&u["cache_creation_input_tokens"]));
            }
            Some("content_block_start") if v["content_block"]["type"] == "tool_use" => {
                self.blocks.insert(n(&v["index"]), self.calls.len());
                self.calls.push(Partial { id: v["content_block"]["id"].as_str().unwrap_or_default().into(), name: v["content_block"]["name"].as_str().unwrap_or_default().into(), args: String::new() });
            }
            Some("content_block_delta") => match v["delta"]["type"].as_str() {
                Some("text_delta") => self.delta(v["delta"]["text"].as_str().unwrap_or_default(), out),
                Some("thinking_delta") => self.think(v["delta"]["thinking"].as_str().unwrap_or_default(), out),
                Some("input_json_delta") => {
                    if let Some(i) = self.blocks.get(&n(&v["index"])) { self.calls[*i].args.push_str(v["delta"]["partial_json"].as_str().unwrap_or_default()); }
                }
                _ => {}
            },
            Some("message_delta") => self.output = n(&v["usage"]["output_tokens"]).max(self.output),
            Some("error") => self.error = Some(v["error"]["message"].as_str().unwrap_or("the provider reported an error").to_owned()),
            _ => {}
        }
    }

    fn openai(&mut self, v: &Value, out: &mut Vec<BrainEvent>) {
        let n = |x: &Value| x.as_u64().unwrap_or(0);
        if v["usage"].is_object() {
            let u = &v["usage"];
            let cached = n(&u["prompt_tokens_details"]["cached_tokens"]);
            (self.input, self.cache_read, self.output) = (n(&u["prompt_tokens"]).saturating_sub(cached), cached, n(&u["completion_tokens"]));
        }
        let delta = &v["choices"][0]["delta"];
        // Not in OpenAI's own API: open-model servers stream reasoning under one of these names.
        self.think(delta["reasoning_content"].as_str().or(delta["reasoning"].as_str()).unwrap_or_default(), out);
        self.delta(delta["content"].as_str().unwrap_or_default(), out);
        for c in delta["tool_calls"].as_array().into_iter().flatten() {
            let i = c["index"].as_u64().unwrap_or(0) as usize;
            while self.calls.len() <= i { self.calls.push(Partial::default()); }
            let call = &mut self.calls[i];
            if let Some(id) = c["id"].as_str().filter(|s| !s.is_empty()) { call.id = id.to_owned(); }
            if call.name.is_empty() { call.name = c["function"]["name"].as_str().unwrap_or_default().to_owned(); }
            call.args.push_str(c["function"]["arguments"].as_str().unwrap_or_default());
        }
    }
}

// ---- failures -----------------------------------------------------------------------

/// Why a request did not give an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A cloud endpoint and no key in the keychain.
    NoKey,
    /// The server answered with an error status; `detail` is its message.
    Http { status: u16, detail: String },
    /// curl could not make the request (its exit code and stderr).
    Curl { exit: i32, stderr: String },
    /// Something on this machine (the keychain, a temp file).
    Local(String),
}

/// Words providers use for a prompt longer than the model's window.
fn overflows(detail: &str) -> bool {
    let d = detail.to_lowercase();
    ["context length", "context_length", "context window", "context size", "context_size", "maximum context", "prompt is too long", "too many tokens", "token limit"].iter().any(|w| d.contains(w))
}

/// The toast a failure becomes: what happened and what to do (`name` is the profile).
pub fn explain(f: &Failure, name: &str, p: &ApiProfile) -> (String, Fix) {
    match f {
        Failure::NoKey => (format!("No API key set for brains.{name}. Choose Set API key in the + menu: it is stored in your system keychain."), Fix::KeyMissing),
        Failure::Http { detail, .. } if overflows(detail) => ("The thread no longer fits the model's context window. Canopy folds the older turns into a summary and tries once more.".into(), Fix::Compact),
        Failure::Http { status: status @ (401 | 403), detail } => (format!("{} refused the API key (HTTP {status}): {detail}", p.url()), Fix::KeyRefused),
        Failure::Http { status: 404, detail } => (format!("The endpoint does not know the model `{}` or the URL is wrong ({detail}). Check model and base_url in [brains.{name}].", p.model), Fix::Config),
        Failure::Http { status: 429, .. } => ("The provider is rate limiting requests (HTTP 429). Wait a moment and send again.".into(), Fix::Retry),
        Failure::Http { status, detail } if *status >= 500 => (format!("The model server failed (HTTP {status}): {detail}"), Fix::Retry),
        Failure::Http { status, detail } => (format!("The model request was refused (HTTP {status}): {detail}"), Fix::Retry),
        Failure::Curl { exit: 6 | 7, .. } => (format!("Could not connect to {}. Start the model server, or fix base_url in [brains.{name}].", p.base_url), Fix::Config),
        Failure::Curl { exit: 28, .. } => (format!("{} did not answer in time. Try again.", p.base_url), Fix::Retry),
        Failure::Curl { exit: 35 | 51 | 58 | 60, stderr } => (format!("The secure connection to {} failed: {}", p.base_url, one_line(stderr, 160)), Fix::Config),
        Failure::Curl { exit: 127 | 2, stderr } if stderr.contains("cannot run curl") => ("curl is not installed or not on the PATH; API brains use it for requests.".into(), Fix::Install),
        Failure::Curl { exit, stderr } => (format!("The request to {} failed (curl {exit}): {}", p.base_url, one_line(stderr, 160)), Fix::Retry),
        Failure::Local(e) => (e.clone(), Fix::Retry),
    }
}

/// The provider's message in an error body: `{"error": {"message"}}`, `{"error": "text"}` or plain text.
pub fn error_detail(text: &str) -> String {
    let trimmed = text.trim();
    let Ok(v) = serde_json::from_str::<Value>(trimmed) else { return one_line(trimmed, 300) };
    let msg = v["error"]["message"].as_str().or(v["error"].as_str()).or(v["message"].as_str()).unwrap_or(trimmed);
    one_line(msg, 300)
}

// ---- the loop -----------------------------------------------------------------------

/// What the loop needs from the outside: a request, a tool, the person's steering, a stop flag.
pub trait Host {
    /// Makes one request and passes each `data:` payload to `data`.
    fn request(&mut self, body: &Value, data: &mut dyn FnMut(&str)) -> Result<(), Failure>;
    /// Runs one of the two tools and waits for its reply.
    fn tool(&mut self, id: ToolCallId, tool: Tool, args: Value) -> ToolReply;
    /// Messages the person sent during the turn, taken at most once.
    fn steer(&mut self) -> Vec<Prompt>;
    fn stopped(&self) -> bool;
}

/// What stays the same for a brain's turns.
pub struct Setup {
    pub name: String,
    pub profile: ApiProfile,
    pub system: String,
    pub tools: Vec<ToolDef>,
}

fn clip(text: &str) -> String {
    if text.len() <= RESULT_LIMIT { return text.to_owned(); }
    let at = (0..=RESULT_LIMIT).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
    format!("{}\n...(cut at {RESULT_LIMIT} bytes: ask for less, or for a narrower part)", &text[..at])
}

/// Keeps the files a request carries within what one message may: an API gets the whole
/// conversation each time, so older files are dropped from it, newest kept first.
fn bound_files(msgs: &mut [Msg]) {
    let mut total = 0;
    for m in msgs.iter_mut().rev() {
        let Msg::User(prompt) = m else { continue };
        let size: usize = prompt.files.iter().map(files::Part::size).sum();
        if size == 0 { continue; }
        if total + size <= files::TOTAL_BYTES { total += size; continue; }
        prompt.files.clear();
        prompt.text.push_str("\n\n(The files of this message are no longer sent: together with the later ones they are too large.)");
    }
}

/// What a failed turn leaves behind: the person's messages the model never took leave the history,
/// files and all, so they are not sent with every later one. Tool results stay with their calls.
fn drop_untaken(msgs: &mut Vec<Msg>, taken: usize) {
    let untaken = msgs.split_off(taken);
    msgs.extend(untaken.into_iter().filter(|m| !matches!(m, Msg::User(_))));
}

/// Takes what the person sent meanwhile into the turn. Whether there was any: a turn does not end
/// over a waiting message, as the chat takes it to be over after `TurnDone`.
fn take_waiting(host: &mut dyn Host, msgs: &mut Vec<Msg>) -> bool {
    let waiting = host.steer();
    let any = !waiting.is_empty();
    msgs.extend(waiting.into_iter().map(Msg::User));
    any
}

/// Runs one turn on `msgs` (which ends with the person's message): emits the events and always
/// ends with `TurnDone`, after an `Error` when it failed.
pub fn run_turn(setup: &Setup, msgs: &mut Vec<Msg>, host: &mut dyn Host, emit: &mut dyn FnMut(BrainEvent)) {
    let wire = setup.profile.wire();
    let mut usage = TokenUsage { window: setup.profile.window(), ..TokenUsage::default() };
    let mut output = 0;
    let mut turn_total = 0;
    let done = |emit: &mut dyn FnMut(BrainEvent), usage: TokenUsage| emit(BrainEvent::TurnDone { usage, cost: None });
    // How many of `msgs` the model has taken: the new messages at the end are not among them.
    let mut taken = msgs.iter().rposition(|m| !matches!(m, Msg::User(_))).map_or(0, |i| i + 1);
    // Rounds since the person's latest message: a new one gets the full count.
    let mut round = 0;
    loop {
        if host.stopped() { return done(emit, usage); }
        if round == MAX_ROUNDS {
            let note = format!("I stopped after {MAX_ROUNDS} tool rounds in one turn. Tell me to continue, or give a narrower task.");
            emit(BrainEvent::Text(note.clone()));
            msgs.push(Msg::Assistant { text: note, calls: vec![] });
            if take_waiting(host, msgs) { round = 0; continue; }
            return done(emit, usage);
        }
        if round > 0 && take_waiting(host, msgs) { round = 0; }
        round += 1;
        bound_files(msgs);
        let mut stream = Stream::new(wire);
        let sent = host.request(&body(wire, &setup.profile.model, &setup.system, msgs, &setup.tools), &mut |d| {
            for event in stream.data(d) { emit(event); }
        });
        if host.stopped() { return done(emit, usage); }
        let failure = sent.err().or_else(|| stream.error.take().map(|detail| Failure::Http { status: 400, detail }));
        let calls = stream.calls();
        let failed = failure.map(|f| explain(&f, &setup.name, &setup.profile)).or_else(|| {
            // An empty reply is never stored: Anthropic refuses every later request that holds one.
            (calls.is_empty() && stream.text.trim().is_empty())
                .then(|| (format!("{} sent an empty reply. Send your message again, or pick another model.", setup.profile.model), Fix::Retry))
        });
        if let Some((message, fix)) = failed {
            drop_untaken(msgs, taken);
            emit(BrainEvent::Error { message, fix });
            // Folding ends this process: the next start reads the waiting messages from the thread.
            if fix == Fix::Compact { host.steer(); } else if take_waiting(host, msgs) { round = 0; continue; }
            return done(emit, usage);
        }
        taken = msgs.len();
        output += stream.output;
        turn_total += stream.input + stream.cache_read + stream.cache_write + stream.output;
        // The prompt of the latest request is what fills the window.
        usage = TokenUsage { input: stream.input, output, cache_read: stream.cache_read, cache_write: stream.cache_write, window: usage.window, turn_total };
        emit(BrainEvent::ModelCall(TokenUsage { output: stream.output, turn_total: 0, ..usage }));
        if !stream.reasoning.trim().is_empty() { emit(BrainEvent::Reasoning(std::mem::take(&mut stream.reasoning))); }
        if !stream.text.is_empty() { emit(BrainEvent::Text(stream.text.clone())); }
        if calls.is_empty() {
            msgs.push(Msg::Assistant { text: stream.text, calls });
            if take_waiting(host, msgs) { round = 0; continue; }
            return done(emit, usage);
        }
        msgs.push(Msg::Assistant { text: stream.text, calls: calls.clone() });
        let mut results = vec![];
        let (mut quiet, mut failed) = (false, false);
        for c in &calls {
            let args = if c.args.trim().is_empty() { Ok(json!({})) } else { serde_json::from_str::<Value>(&c.args).map_err(|e| format!("the arguments are not valid JSON ({e}): send a JSON object")) };
            let tool = Tool::parse(&c.name);
            // The two tools draw no chip: the canvas and the act's one line are the record.
            if tool.is_none() { emit(BrainEvent::ToolCall { id: CallId(c.id.clone()), name: c.name.clone(), summary: one_line(&format!("{} {}", c.name, c.args), 120) }); }
            let reply = match (tool, args) {
                _ if host.stopped() => ToolReply::error("stopped by the user"),
                (None, _) => ToolReply::error(format!("no tool `{}`: the tools are look, act and ask", c.name)),
                (_, Err(e)) => ToolReply::error(e),
                (Some(tool), Ok(args)) => host.tool(ToolCallId(c.id.clone()), tool, args),
            };
            if tool.is_none() { emit(BrainEvent::ToolResult { id: CallId(c.id.clone()), ok: reply.ok, summary: one_line(&reply.text, 120) }); }
            quiet |= reply.ok && reply.end;
            failed |= !reply.ok;
            results.push((c.id.clone(), clip(&reply.text), reply.ok));
        }
        msgs.push(Msg::Results(results));
        if quiet && !failed {
            if take_waiting(host, msgs) { round = 0; continue; }
            return done(emit, usage);
        }
    }
}

// ---- curl ---------------------------------------------------------------------------

/// curl's arguments for one request. Nothing secret: the key and URL are in [`config`].
fn curl_args(body_file: &Path) -> Vec<String> {
    ["-sS", "-N", "--fail-with-body", "--connect-timeout", "10", "--proto", "=http,https", "-K", "-", "--data-binary"]
        .into_iter().map(String::from)
        .chain([format!("@{}", body_file.display()), "-w".into(), format!("\n{STATUS_MARK}%{{http_code}}\n")]).collect()
}

/// The curl config written to its stdin: the URL, the headers and the key.
fn config(profile: &ApiProfile, key: Option<&str>) -> String {
    config_for(profile.wire(), &profile.url(), "text/event-stream", key)
}

fn config_for(wire: ApiWire, url: &str, accept: &str, key: Option<&str>) -> String {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r");
    let mut c = format!("url = \"{}\"\nheader = \"content-type: application/json\"\nheader = \"accept: {accept}\"\n", q(url));
    match (wire, key) {
        (ApiWire::Anthropic, key) => {
            c.push_str("header = \"anthropic-version: 2023-06-01\"\n");
            if let Some(k) = key { c.push_str(&format!("header = \"x-api-key: {}\"\n", q(k))); }
        }
        (ApiWire::Openai, Some(k)) => c.push_str(&format!("header = \"authorization: Bearer {}\"\n", q(k))),
        (ApiWire::Openai, None) => {}
    }
    c
}

/// The body of one `GET <root>/models`, the key in curl's config as for a request. Given 10 seconds.
pub(super) fn get_models(profile: &ApiProfile, key: Option<&str>) -> Result<String, String> {
    let mut child = crate::spawn::command("curl")
        .args(["-sS", "--fail-with-body", "--max-time", "10", "--max-filesize", "4000000", "--proto", "=http,https", "-K", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| format!("cannot run curl: {e}"))?;
    // A failed write shows as curl's own error below.
    if let Some(mut stdin) = child.stdin.take() { let _ = stdin.write_all(config_for(profile.wire(), &profile.models_url(), "application/json", key).as_bytes()); }
    let done = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    let body = String::from_utf8_lossy(&done.stdout).into_owned();
    if done.status.success() { return Ok(body); }
    let detail = if body.trim().is_empty() { one_line(&String::from_utf8_lossy(&done.stderr), 160) } else { error_detail(&body) };
    Err(format!("{}: {detail}", done.status))
}

/// The request body on disk, readable by its owner only; gone when dropped.
struct BodyFile(PathBuf);

impl BodyFile {
    fn write(body: &Value) -> Result<Self, String> { Self::write_in(&crate::mods::app_dir().join("tmp"), body) }

    fn write_in(dir: &Path, body: &Value) -> Result<Self, String> {
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = dir.join(format!("request-{}-{}.json", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path).map_err(|e| format!("cannot write the request: {e}"))?;
        let guard = Self(path);
        file.write_all(body.to_string().as_bytes()).map_err(|e| format!("cannot write the request: {e}"))?;
        Ok(guard)
    }
}

impl Drop for BodyFile {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
}

/// What a stop reaches: the running curl and the messages still waiting. The stop flag changes
/// only under the lock of `pending`, so a stop and a starting turn cannot pass each other.
#[derive(Default)]
struct Handle {
    stopped: AtomicBool,
    child: Mutex<Option<Child>>,
    pending: Mutex<VecDeque<Prompt>>,
}

impl Handle {
    fn pending(&self) -> std::sync::MutexGuard<'_, VecDeque<Prompt>> { self.pending.lock().unwrap_or_else(|e| e.into_inner()) }

    /// Ends the request in flight, drops what waits and makes the loop stop at its next check.
    fn stop(&self) {
        let mut pending = self.pending();
        self.stopped.store(true, Ordering::SeqCst);
        pending.clear();
        self.kill();
    }

    fn kill(&self) {
        if let Some(child) = self.child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { let _ = child.kill(); }
    }

    /// The messages that start the next turn, if any wait. An earlier stop does not reach it.
    fn begin(&self) -> Option<Vec<Prompt>> {
        let mut pending = self.pending();
        if pending.is_empty() { return None; }
        self.stopped.store(false, Ordering::SeqCst);
        Some(pending.drain(..).collect())
    }

    /// The messages that join the running turn: none once it is stopped, as a message sent after
    /// the stop starts a turn of its own.
    fn steer(&self) -> Vec<Prompt> {
        let mut pending = self.pending();
        if self.stopped.load(Ordering::SeqCst) { return vec![]; }
        pending.drain(..).collect()
    }
}

/// The key a request carries. A server on this machine needs none, so a keychain that cannot be
/// read (none on this system, or locked) is no failure there.
fn request_key(local: bool, stored: Result<Option<String>, String>) -> Result<Option<String>, Failure> {
    match stored {
        Ok(None) if !local => Err(Failure::NoKey),
        Ok(key) => Ok(key),
        Err(e) if local => { tracing::warn!("no API key for a local server: {e}"); Ok(None) }
        Err(e) => Err(Failure::Local(e)),
    }
}

/// Requests through the system `curl`, and tools answered by the window.
struct Curl {
    name: String,
    profile: ApiProfile,
    handle: Arc<Handle>,
    events: async_channel::Sender<BrainEvent>,
    replies: std::sync::mpsc::Receiver<(ToolCallId, ToolReply)>,
}

impl Host for Curl {
    fn request(&mut self, body: &Value, data: &mut dyn FnMut(&str)) -> Result<(), Failure> {
        let key = request_key(self.profile.is_local(), self.profile.key(&self.name, crate::secret::get))?;
        let file = BodyFile::write(body).map_err(Failure::Local)?;
        let mut child = crate::spawn::command("curl").args(curl_args(&file.0))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
            .spawn().map_err(|e| Failure::Curl { exit: 127, stderr: format!("cannot run curl: {e}") })?;
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(mut stdin), Some(stdout), Some(mut stderr)) = (stdin, stdout, stderr) else {
            let _ = child.kill();
            return Err(Failure::Local("curl's pipes did not open".into()));
        };
        *self.handle.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
        // A stop that came before the child was stored must still end it.
        if self.handle.stopped.load(Ordering::SeqCst) { self.handle.kill(); }
        let wrote = stdin.write_all(config(&self.profile, key.as_deref()).as_bytes());
        drop(stdin);
        wrote.map_err(|e| Failure::Local(format!("cannot talk to curl: {e}")))?;
        let (mut plain, mut status) = (String::new(), 0u16);
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(payload) = line.strip_prefix("data:") { data(payload.trim_start()); }
            else if let Some(code) = line.strip_prefix(STATUS_MARK) { status = code.trim().parse().unwrap_or(0); }
            else if !line.starts_with("event:") && !line.trim().is_empty() && plain.len() < 4000 { plain.push_str(&line); plain.push('\n'); }
        }
        let exit = {
            let mut child = self.handle.child.lock().unwrap_or_else(|e| e.into_inner());
            child.take().and_then(|mut c| c.wait().ok()).and_then(|s| s.code()).unwrap_or(-1)
        };
        let mut err = String::new();
        let _ = stderr.read_to_string(&mut err);
        if self.handle.stopped.load(Ordering::SeqCst) { return Ok(()); }
        match (status, exit) {
            (s, _) if s >= 400 => Err(Failure::Http { status: s, detail: error_detail(&plain) }),
            (_, 0) => Ok(()),
            (_, exit) => Err(Failure::Curl { exit, stderr: err.trim().to_owned() }),
        }
    }

    fn tool(&mut self, id: ToolCallId, tool: Tool, args: Value) -> ToolReply {
        // A stop from before this call is not an answer to it.
        while self.replies.try_recv().is_ok() {}
        let _ = self.events.send_blocking(BrainEvent::Tool { id: id.clone(), tool, args });
        // The window answers when it has run, which may wait for the user. A stop answers too.
        while let Ok((answered, reply)) = self.replies.recv() {
            if answered == id { return reply; }
            if answered.0.is_empty() { break; }
        }
        ToolReply::error("stopped by the user")
    }

    fn steer(&mut self) -> Vec<Prompt> { self.handle.steer() }

    fn stopped(&self) -> bool { self.handle.stopped.load(Ordering::SeqCst) }
}

// ---- the brain ----------------------------------------------------------------------

/// What an API brain starts with.
#[derive(Clone, Debug)]
pub struct ApiSpec {
    /// The profile's name: the keychain account.
    pub name: String,
    pub profile: ApiProfile,
    /// The orchestrator's prompt, the memory boot packet and the thread's summary.
    pub system: String,
    /// The thread's recent turns, as the model should see them.
    pub history: Vec<Msg>,
    /// False for a memory job (summary, tidy): the model only writes text.
    pub tools: bool,
}

/// Starts the worker behind a [`Brain`]. A turn runs on the worker; `Interrupt` ends curl at once
/// from the dispatcher, which is why they are two threads. Both block on channels.
pub fn start(spec: ApiSpec) -> (Brain, Receiver<BrainEvent>) {
    let (input, inbox) = async_channel::unbounded::<Input>();
    let (events, outbox) = async_channel::unbounded::<BrainEvent>();
    let handle = Arc::new(Handle::default());
    let (wake, work) = std::sync::mpsc::channel::<()>();
    let stopping = Arc::new(AtomicBool::new(false));
    let (answer, replies) = std::sync::mpsc::channel::<(ToolCallId, ToolReply)>();

    let worker = {
        let (handle, events) = (handle.clone(), events);
        std::thread::spawn(move || {
            let setup = Setup { name: spec.name.clone(), profile: spec.profile.clone(), system: spec.system.clone(), tools: if spec.tools { orchestrator::definitions_with_ask() } else { vec![] } };
            let mut msgs = spec.history;
            let mut host = Curl { name: spec.name, profile: spec.profile, handle: handle.clone(), events: events.clone(), replies };
            while work.recv().is_ok() {
                let Some(queued) = handle.begin() else { continue };
                msgs.extend(queued.into_iter().map(Msg::User));
                run_turn(&setup, &mut msgs, &mut host, &mut |e| { let _ = events.send_blocking(e); });
            }
        })
    };
    let kill = {
        let handle = handle.clone();
        Arc::new(move || handle.stop())
    };
    let stop_flag = stopping.clone();
    let dispatch = handle.clone();
    std::thread::spawn(move || {
        while let Ok(item) = inbox.recv_blocking() {
            match item {
                Input::Command(BrainCommand::SendUser(t) | BrainCommand::Steer(t)) => {
                    dispatch.pending().push_back(t);
                    let _ = wake.send(());
                }
                Input::Command(BrainCommand::ToolReply { id, reply }) => { let _ = answer.send((id, reply)); }
                Input::Command(BrainCommand::Interrupt) => {
                    dispatch.stop();
                    // Frees a turn that waits for a tool.
                    let _ = answer.send((ToolCallId(String::new()), ToolReply::default()));
                }
                // An API brain asks nothing of the person: Canopy asks before an act that destroys.
                Input::Command(BrainCommand::Approve { .. } | BrainCommand::Answer { .. }) | Input::Line(_) | Input::Closed { .. } => {}
                Input::Stop => break,
            }
        }
        stop_flag.store(true, Ordering::SeqCst);
        drop(wake);
        drop(answer);
        let _ = worker.join();
    });
    (Brain::new(input, kill, stopping), outbox)
}

/// The history of a thread as the model should see it: the person's messages, its own replies and
/// what its actions did, as plain text in its own turn (a tool call would need its arguments and
/// result, which the thread does not keep). Tool chips and notices are not replayed.
pub fn history(entries: &[crate::thread::Stamped]) -> Vec<Msg> {
    use crate::thread::Entry;
    let mut out: Vec<Msg> = vec![];
    for e in entries.iter().skip_while(|e| !matches!(e.entry, Entry::User { .. })) {
        let said = match &e.entry {
            Entry::User { text } => { out.push(Msg::User(text.as_str().into())); continue; }
            Entry::Assistant { text, .. } if !text.trim().is_empty() => text.clone(),
            Entry::Act { line, failed: false, .. } => format!("(Canopy's record of what you did: {line})"),
            Entry::Act { line, failed: true, .. } => format!("(Canopy's record of what you tried, not all of which worked: {line})"),
            _ => continue,
        };
        // One assistant message per turn of the model: roles alternate.
        if let Some(Msg::Assistant { text, .. }) = out.last_mut() { text.push('\n'); text.push_str(&said); }
        else { out.push(Msg::Assistant { text: said, calls: vec![] }); }
    }
    out
}

#[cfg(test)]
mod tests;
