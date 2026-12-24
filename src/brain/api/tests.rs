use super::*;

fn profile(url: &str) -> ApiProfile { ApiProfile { base_url: url.into(), model: "m1".into(), context_window: None } }

fn tool() -> ToolDef { ToolDef { name: "pane_read".into(), description: "Read a pane.".into(), schema: json!({"type": "object", "properties": {"pane": {"type": "string"}}, "required": ["pane"]}) } }

fn conversation() -> Vec<Msg> {
    vec![
        Msg::User("read t1".into()),
        Msg::Assistant { text: "Reading.".into(), calls: vec![Call { id: "c1".into(), name: "pane_read".into(), args: "{\"pane\":\"t1\"}".into() }] },
        Msg::Results(vec![("c1".into(), "hello".into(), true)]),
    ]
}

#[test]
fn an_anthropic_request_carries_the_system_prompt_tools_and_tool_results() {
    let b = body(ApiWire::Anthropic, "m1", "You orchestrate.", &conversation(), &[tool()]);
    assert_eq!((b["model"].as_str(), b["stream"].as_bool(), b["system"].as_str()), (Some("m1"), Some(true), Some("You orchestrate.")));
    assert_eq!(b["tools"][0], json!({"name": "pane_read", "description": "Read a pane.", "input_schema": tool().schema}));
    assert_eq!(b["messages"][1], json!({"role": "assistant", "content": [
        {"type": "text", "text": "Reading."}, {"type": "tool_use", "id": "c1", "name": "pane_read", "input": {"pane": "t1"}}]}));
    assert_eq!(b["messages"][2], json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": "c1", "content": "hello", "is_error": false}]}));
}

#[test]
fn an_openai_request_puts_the_system_prompt_first_and_tool_results_in_tool_messages() {
    let b = body(ApiWire::Openai, "m1", "You orchestrate.", &conversation(), &[tool()]);
    assert_eq!(b["messages"][0], json!({"role": "system", "content": "You orchestrate."}));
    assert_eq!(b["messages"][2]["tool_calls"][0], json!({"id": "c1", "type": "function", "function": {"name": "pane_read", "arguments": "{\"pane\":\"t1\"}"}}));
    assert_eq!(b["messages"][3], json!({"role": "tool", "tool_call_id": "c1", "content": "hello"}));
    assert_eq!(b["tools"][0]["function"]["parameters"], tool().schema);
    assert_eq!(b["stream_options"], json!({"include_usage": true}));
    // A memory job sends no tools at all.
    assert!(body(ApiWire::Openai, "m1", "s", &[Msg::User("x".into())], &[]).get("tools").is_none());
    assert!(body(ApiWire::Anthropic, "m1", "s", &[Msg::User("x".into())], &[]).get("tools").is_none());
}

fn feed(wire: ApiWire, lines: &[&str]) -> (Stream, Vec<BrainEvent>) {
    let mut s = Stream::new(wire);
    let events = lines.iter().flat_map(|l| s.data(l)).collect();
    (s, events)
}

#[test]
fn anthropic_events_become_text_a_tool_call_with_streamed_arguments_and_usage() {
    let (s, events) = feed(ApiWire::Anthropic, &[
        r#"{"type":"message_start","message":{"usage":{"input_tokens":120,"cache_read_input_tokens":30,"output_tokens":1}}}"#,
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Look"}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ing."}}"#,
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"pane_read","input":{}}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"pa"}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"ne\":\"t1\"}"}}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":42}}"#,
        r#"{"type":"message_stop"}"#,
    ]);
    assert_eq!(events, [BrainEvent::TextDelta("Look".into()), BrainEvent::TextDelta("ing.".into())]);
    assert_eq!(s.text, "Looking.");
    assert_eq!(s.calls(), [Call { id: "toolu_1".into(), name: "pane_read".into(), args: "{\"pane\":\"t1\"}".into() }]);
    assert_eq!((s.input, s.cache_read, s.output), (120, 30, 42));
}

#[test]
fn openai_chunks_become_text_a_tool_call_with_streamed_arguments_and_usage() {
    let (s, events) = feed(ApiWire::Openai, &[
        r#"{"choices":[{"index":0,"delta":{"role":"assistant","content":"Hi"}}]}"#,
        r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_9","type":"function","function":{"name":"pane_read","arguments":""}}]}}]}"#,
        r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"pane\":"}}]}}]}"#,
        r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"t1\"}"}}]}}]}"#,
        r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
        r#"{"choices":[],"usage":{"prompt_tokens":200,"completion_tokens":17,"prompt_tokens_details":{"cached_tokens":50}}}"#,
        "[DONE]",
    ]);
    assert_eq!(events, [BrainEvent::TextDelta("Hi".into())]);
    assert_eq!(s.calls(), [Call { id: "call_9".into(), name: "pane_read".into(), args: "{\"pane\":\"t1\"}".into() }]);
    assert_eq!((s.input, s.cache_read, s.output), (150, 50, 17));
}

#[test]
fn a_server_that_sends_no_call_id_gets_one() {
    let (s, _) = feed(ApiWire::Openai, &[r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"name":"help","arguments":"{}"}},{"index":1,"function":{"name":"wait","arguments":"{}"}}]}}]}"#]);
    assert_eq!(s.calls().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["call_0", "call_1"]);
}

#[test]
fn provider_errors_in_the_stream_are_kept_for_the_toast() {
    let (a, _) = feed(ApiWire::Anthropic, &[r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#]);
    assert_eq!(a.error.as_deref(), Some("Overloaded"));
    let (o, _) = feed(ApiWire::Openai, &[r#"{"error":{"message":"model 'x' not found","type":"api_error"}}"#]);
    assert_eq!(o.error.as_deref(), Some("model 'x' not found"));
    let (o, _) = feed(ApiWire::Openai, &[r#"{"error":"plain string"}"#]);
    assert_eq!(o.error.as_deref(), Some("plain string"));
    assert_eq!(error_detail(r#"{"error":{"message":"bad key"}}"#), "bad key");
    assert_eq!(error_detail("upstream down\nmore"), "upstream down");
}

// ---- the loop -----------------------------------------------------------------------

/// A host that replays recorded responses, one list of `data:` payloads per request.
struct Replay {
    responses: VecDeque<Result<Vec<String>, Failure>>,
    requests: Vec<Value>,
    tools: Vec<(Tool, Value)>,
    /// What every tool call comes to.
    reply: ToolReply,
    stop_after_requests: Option<usize>,
    steer: Vec<crate::brain::Prompt>,
    /// What the person sends while a tool runs or waits for them.
    sent_during_tool: Option<crate::brain::Prompt>,
}

impl Replay {
    fn new(responses: Vec<Result<Vec<String>, Failure>>) -> Self {
        Self { responses: responses.into(), requests: vec![], tools: vec![], reply: ToolReply::ok("screen text"), stop_after_requests: None, steer: vec![], sent_during_tool: None }
    }
}

impl Host for Replay {
    fn request(&mut self, body: &Value, data: &mut dyn FnMut(&str)) -> Result<(), Failure> {
        self.requests.push(body.clone());
        for line in self.responses.pop_front().expect("a response for every request")? { data(&line); }
        Ok(())
    }
    fn tool(&mut self, _: ToolCallId, tool: Tool, args: Value) -> ToolReply {
        self.tools.push((tool, args));
        self.steer.extend(self.sent_during_tool.take());
        self.reply.clone()
    }
    fn steer(&mut self) -> Vec<crate::brain::Prompt> { std::mem::take(&mut self.steer) }
    fn stopped(&self) -> bool { self.stop_after_requests.is_some_and(|n| self.requests.len() >= n) }
}

fn setup(url: &str) -> Setup { Setup { name: "brain".into(), profile: profile(url), system: "sys".into(), tools: vec![tool()] } }

fn calling(name: &str) -> Result<Vec<String>, Failure> {
    Ok(vec![
        json!({"choices": [{"delta": {"content": "Checking."}}]}).to_string(),
        json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "c1", "function": {"name": name, "arguments": "{\"pane\":\"t1\"}"}}]}}]}).to_string(),
        json!({"choices": [], "usage": {"prompt_tokens": 100, "completion_tokens": 5}}).to_string(),
    ])
}

fn answering(text: &str) -> Result<Vec<String>, Failure> {
    Ok(vec![json!({"choices": [{"delta": {"content": text}}]}).to_string(), json!({"choices": [], "usage": {"prompt_tokens": 140, "completion_tokens": 7}}).to_string()])
}

fn run(host: &mut Replay, url: &str) -> (Vec<BrainEvent>, Vec<Msg>) {
    let mut msgs = vec![Msg::User("look at t1".into())];
    let mut events = vec![];
    run_turn(&setup(url), &mut msgs, host, &mut |e| events.push(e));
    (events, msgs)
}

#[test]
fn a_tool_round_runs_the_tool_feeds_the_result_back_and_ends_with_the_answer() {
    let mut host = Replay::new(vec![calling("look"), answering("It is idle.")]);
    let (events, msgs) = run(&mut host, "http://localhost:11434/v1");
    assert_eq!(events, [
        BrainEvent::TextDelta("Checking.".into()),
        BrainEvent::ModelCall(TokenUsage { input: 100, output: 5, cache_read: 0, cache_write: 0, window: 128_000, turn_total: 0 }),
        BrainEvent::Text("Checking.".into()),
        BrainEvent::TextDelta("It is idle.".into()),
        BrainEvent::ModelCall(TokenUsage { input: 140, output: 7, cache_read: 0, cache_write: 0, window: 128_000, turn_total: 0 }),
        BrainEvent::Text("It is idle.".into()),
        BrainEvent::TurnDone { usage: TokenUsage { input: 140, output: 12, cache_read: 0, cache_write: 0, window: 128_000, turn_total: 252 }, cost: None },
    ]);
    assert_eq!(host.tools, [(Tool::Look, json!({"pane": "t1"}))]);
    // The second request carries the first round's call and its result.
    assert_eq!(host.requests[1]["messages"].as_array().unwrap().len(), 4);
    assert_eq!(msgs.len(), 4);
}

#[test]
fn a_successful_act_ends_the_turn_and_a_failed_one_lets_the_model_explain() {
    let mut host = Replay::new(vec![calling("act")]);
    host.reply = ToolReply { end: true, ..ToolReply::ok("1. open: done") };
    let (events, msgs) = run(&mut host, "http://localhost:1234");
    assert_eq!(host.requests.len(), 1, "no second model call");
    assert!(matches!(events.last(), Some(BrainEvent::TurnDone { .. })) && matches!(msgs.last(), Some(Msg::Results(_))));
    let mut host = Replay::new(vec![calling("act"), answering("That failed.")]);
    host.reply = ToolReply::error("1. open: failed: no space");
    run(&mut host, "http://localhost:1234");
    assert!(host.requests[1]["messages"].to_string().contains("no space"));
}

#[test]
fn a_tool_that_does_not_exist_is_refused_without_running() {
    let mut host = Replay::new(vec![calling("nope"), answering("ok")]);
    let (events, _) = run(&mut host, "http://localhost:1234");
    assert!(host.tools.is_empty());
    assert!(events.iter().any(|e| matches!(e, BrainEvent::ToolResult { ok: false, summary, .. } if summary.contains("look, act and ask"))), "{events:?}");
}

#[test]
fn a_turn_stops_with_a_clear_message_after_the_round_cap() {
    let mut host = Replay::new((0..MAX_ROUNDS + 5).map(|_| calling("look")).collect());
    let (events, msgs) = run(&mut host, "http://localhost:1234");
    assert_eq!(host.requests.len(), MAX_ROUNDS);
    assert_eq!(host.tools.len(), MAX_ROUNDS);
    let note = events.iter().rev().find_map(|e| if let BrainEvent::Text(t) = e { Some(t.clone()) } else { None }).unwrap();
    assert!(note.contains("25 tool rounds") && note.contains("continue"), "{note}");
    assert!(matches!(events.last(), Some(BrainEvent::TurnDone { .. })));
    assert!(matches!(msgs.last(), Some(Msg::Assistant { calls, .. }) if calls.is_empty()));
}

#[test]
fn stopping_ends_the_turn_without_running_the_tools_the_model_asked_for() {
    let mut host = Replay::new(vec![calling("look")]);
    host.stop_after_requests = Some(1);
    let (events, _) = run(&mut host, "http://localhost:1234");
    assert!(host.tools.is_empty());
    assert!(matches!(events.last(), Some(BrainEvent::TurnDone { .. })) && !events.iter().any(|e| matches!(e, BrainEvent::Error { .. } | BrainEvent::ToolCall { .. })));
}

#[test]
fn a_message_sent_during_a_turn_joins_the_next_request() {
    let mut host = Replay::new(vec![calling("look"), answering("ok")]);
    host.steer = vec!["also t2".into()];
    let (_, msgs) = run(&mut host, "http://localhost:1234");
    assert!(msgs.contains(&Msg::User("also t2".into())));
}

#[test]
fn stop_drops_the_waiting_messages_and_only_a_later_one_starts_a_turn() {
    let handle = Handle::default();
    handle.pending().push_back("sent mid-turn".into());
    handle.stop();
    assert!(handle.begin().is_none(), "no queued turn runs after a stop");
    handle.pending().push_back("sent after the stop".into());
    assert!(handle.steer().is_empty(), "the stopped turn does not take it");
    assert_eq!(handle.begin(), Some(vec!["sent after the stop".into()]));
    assert!(!handle.stopped.load(Ordering::SeqCst));
}

#[test]
fn a_message_sent_while_an_act_waits_is_answered_before_the_turn_ends() {
    let mut host = Replay::new(vec![calling("act"), answering("Also done.")]);
    host.reply = ToolReply { end: true, ..ToolReply::ok("1. open: done") };
    host.sent_during_tool = Some("and t2".into());
    let (events, msgs) = run(&mut host, "http://localhost:1234");
    assert_eq!(host.requests.len(), 2);
    assert_eq!(msgs[msgs.len() - 2], Msg::User("and t2".into()));
    let ends = events.iter().filter(|e| matches!(e, BrainEvent::TurnDone { .. })).count();
    assert!(ends == 1 && matches!(events.last(), Some(BrainEvent::TurnDone { .. })), "{events:?}");
}

#[test]
fn a_failed_request_is_one_error_then_the_end_of_the_turn() {
    let mut host = Replay::new(vec![Err(Failure::Http { status: 401, detail: "invalid x-api-key".into() })]);
    let (events, _) = run(&mut host, "https://api.anthropic.com");
    let [BrainEvent::Error { message, fix }, BrainEvent::TurnDone { .. }] = events.as_slice() else { panic!("{events:?}") };
    assert_eq!(*fix, Fix::KeyRefused);
    assert!(message.contains("refused the API key") && message.contains("invalid x-api-key"), "{message}");
}

fn attached(text: &str, bytes: usize) -> crate::brain::Prompt {
    crate::brain::Prompt { text: text.into(), files: vec![files::Part::Pdf { name: "a.pdf".into(), data: vec![0; bytes] }] }
}

#[test]
fn a_refused_message_leaves_the_history_with_its_files() {
    let refused = || Err(Failure::Http { status: 400, detail: "bad PDF".into() });
    let mut host = Replay::new(vec![refused(), calling("look"), refused()]);
    let before = vec![Msg::User("hi".into()), Msg::Assistant { text: "Hello.".into(), calls: vec![] }];
    let mut msgs = before.clone();
    msgs.push(Msg::User(attached("read this", 10)));
    run_turn(&setup("http://localhost:1234"), &mut msgs, &mut host, &mut |_| {});
    assert_eq!(msgs, before);
    // Once a tool ran, the message and the result stay, and only what came after them goes.
    msgs.push(Msg::User("look".into()));
    host.steer = vec![attached("and this", 10)];
    run_turn(&setup("http://localhost:1234"), &mut msgs, &mut host, &mut |_| {});
    assert!(matches!(msgs.last(), Some(Msg::Results(_))) && msgs.len() == before.len() + 3, "{msgs:?}");
}

#[test]
fn older_files_are_not_sent_past_the_limit() {
    let mb = 1_000_000;
    let mut msgs = vec![Msg::User(attached("first", 10 * mb)), Msg::User(attached("second", 10 * mb)), Msg::User(attached("third", 10 * mb))];
    bound_files(&mut msgs);
    let sent: Vec<(bool, bool)> = msgs.iter().map(|m| match m { Msg::User(p) => (!p.files.is_empty(), p.text.contains("no longer sent")), _ => unreachable!() }).collect();
    assert_eq!(sent, [(false, true), (true, false), (true, false)]);
}

#[test]
fn an_empty_reply_is_an_error_and_is_never_stored() {
    let mut host = Replay::new(vec![answering(""), answering(" \n")]);
    for _ in 0..2 {
        let (events, msgs) = run(&mut host, "http://localhost:1234");
        assert!(events.iter().any(|e| matches!(e, BrainEvent::Error { message, .. } if message.contains("empty reply"))), "{events:?}");
        assert!(msgs.is_empty(), "{msgs:?}");
    }
}

#[test]
fn an_error_inside_a_200_stream_fails_the_turn_too() {
    let mut host = Replay::new(vec![Ok(vec![r#"{"error":{"message":"maximum context length is 8192 tokens"}}"#.into()])]);
    let (events, _) = run(&mut host, "http://localhost:1234");
    assert!(matches!(&events[0], BrainEvent::Error { fix: Fix::Compact, .. }), "{events:?}");
}

#[test]
fn failures_become_toasts_that_say_the_fix() {
    let local = profile("http://localhost:11434/v1");
    let cloud = profile("https://api.openai.com");
    for (failure, p, fix, needle) in [
        (Failure::NoKey, &cloud, Fix::KeyMissing, "No API key set for brains.b"),
        (Failure::Http { status: 403, detail: String::new() }, &cloud, Fix::KeyRefused, "refused the API key"),
        (Failure::Http { status: 404, detail: "model not found".into() }, &local, Fix::Config, "model `m1`"),
        (Failure::Http { status: 400, detail: "This model's maximum context length is 8192 tokens".into() }, &local, Fix::Compact, "context window"),
        (Failure::Http { status: 400, detail: "prompt is too long: 250000 tokens".into() }, &cloud, Fix::Compact, "context window"),
        (Failure::Http { status: 400, detail: "the request exceeds the available context size, try increasing it".into() }, &local, Fix::Compact, "context window"),
        (Failure::Http { status: 429, detail: String::new() }, &cloud, Fix::Retry, "rate limiting"),
        (Failure::Http { status: 503, detail: "busy".into() }, &local, Fix::Retry, "HTTP 503"),
        (Failure::Curl { exit: 7, stderr: String::new() }, &local, Fix::Config, "Could not connect to http://localhost:11434/v1"),
        (Failure::Curl { exit: 28, stderr: String::new() }, &local, Fix::Retry, "did not answer"),
        (Failure::Curl { exit: 127, stderr: "cannot run curl: no such file".into() }, &local, Fix::Install, "curl is not installed"),
    ] {
        let (message, got) = explain(&failure, "b", p);
        assert_eq!(got, fix, "{failure:?}");
        assert!(message.contains(needle), "{failure:?} -> {message}");
    }
}

// ---- curl ---------------------------------------------------------------------------

#[test]
fn the_key_is_in_curls_config_and_never_in_its_arguments() {
    let key = "sk-ant-SECRET-123";
    let anthropic = config(&profile("https://api.anthropic.com"), Some(key));
    assert!(anthropic.contains("url = \"https://api.anthropic.com/v1/messages\"") && anthropic.contains(&format!("x-api-key: {key}")) && anthropic.contains("anthropic-version"));
    let openai = config(&profile("https://api.openai.com/v1"), Some(key));
    assert!(openai.contains(&format!("authorization: Bearer {key}")));
    // A local server gets no auth header at all.
    assert!(!config(&profile("http://localhost:11434/v1"), None).contains("authorization"));
    let argv = curl_args(Path::new("/tmp/canopy/tmp/request-1-0.json"));
    assert!(argv.iter().all(|a| !a.contains(key) && !a.contains("://")), "{argv:?}");
    assert!(argv.windows(2).any(|w| w == ["-K", "-"]) && argv.contains(&"--fail-with-body".to_owned()) && argv.contains(&"-N".to_owned()));
    assert!(argv.contains(&"@/tmp/canopy/tmp/request-1-0.json".to_owned()));
}

#[test]
fn a_local_server_needs_no_keychain() {
    let broken = || Err("no Secret Service".to_owned());
    assert_eq!(request_key(true, broken()), Ok(None));
    assert_eq!(request_key(true, Ok(Some("k".into()))), Ok(Some("k".into())), "a saved key is still sent");
    assert_eq!(request_key(true, Ok(None)), Ok(None));
    assert_eq!(request_key(false, broken()), Err(Failure::Local("no Secret Service".into())));
    assert_eq!(request_key(false, Ok(None)), Err(Failure::NoKey));
}

#[test]
fn a_key_cannot_break_out_of_its_config_line() {
    let c = config(&profile("https://api.openai.com"), Some("a\"b\nurl = \"http://evil\""));
    assert_eq!(c.lines().filter(|l| l.starts_with("url")).count(), 1);
    assert!(c.contains("a\\\"b\\nurl"));
}

#[cfg(unix)]
#[test]
fn the_request_body_file_is_private_and_removed_after_the_request() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("canopy-api-body-{}", std::process::id()));
    let file = BodyFile::write_in(&dir, &json!({"model": "m"})).unwrap();
    let path = file.0.clone();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"model\":\"m\"}");
    drop(file);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn history_replays_only_what_was_said_starting_with_the_person() {
    use crate::thread::{Entry, Stamped};
    let at = |entry| Stamped { ts: 0, entry };
    let entries = vec![
        at(Entry::Assistant { text: "orphan".into(), brain: "b".into() }),
        at(Entry::User { text: "hi".into() }),
        at(Entry::Tool { name: "t".into(), summary: "s".into(), ok: Some(true) }),
        at(Entry::Assistant { text: "hello".into(), brain: "b".into() }),
    ];
    assert_eq!(history(&entries), [Msg::User("hi".into()), Msg::Assistant { text: "hello".into(), calls: vec![] }]);
}

#[test]
fn history_tells_the_model_what_its_actions_did() {
    use crate::thread::{Entry, Stamped};
    let at = |entry| Stamped { ts: 0, entry };
    let act = |line: &str, failed| at(Entry::Act { id: "act-1".into(), line: line.into(), failed, detail: String::new() });
    let entries = vec![
        at(Entry::User { text: "start a helper".into() }),
        act("start claude as scout", false),
        at(Entry::User { text: "and close t9".into() }),
        at(Entry::Assistant { text: "Closing it.".into(), brain: "b".into() }),
        act("close t9: failed", true),
    ];
    assert_eq!(history(&entries), [
        Msg::User("start a helper".into()),
        Msg::Assistant { text: "(Canopy's record of what you did: start claude as scout)".into(), calls: vec![] },
        Msg::User("and close t9".into()),
        Msg::Assistant { text: "Closing it.\n(Canopy's record of what you tried, not all of which worked: close t9: failed)".into(), calls: vec![] },
    ]);
}
