//! `claude -p --input-format stream-json --output-format stream-json`: one long-lived process
//! that takes user messages as lines on stdin and writes events as lines on stdout. Approvals
//! come as `can_use_tool` control requests on the same pipes (`--permission-prompt-tool stdio`).
//! Facts and what is unverified: docs/canopy/harness-notes/headless.md.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::{ApprovalId, BrainCommand, BrainEvent, ModelInfo, Protocol, Step, TokenUsage, classify_failure, one_line};
use crate::programs::SessionId;

struct Pending {
    tool: String,
    input: Value,
}

#[derive(Default)]
pub struct Claude {
    session: Option<String>,
    turn_active: bool,
    pending: HashMap<ApprovalId, Pending>,
    /// Tools the person answered "always" for in this session.
    always: HashSet<String>,
    next_request: u64,
    /// A rejected rate-limit event came in this turn (its reset time, in unix seconds).
    limit: Option<Option<u64>>,
}

impl Claude {
    fn user_line(text: &str) -> String {
        json!({"type": "user", "message": {"role": "user", "content": text}}).to_string()
    }

    fn answer(request_id: &str, body: Value) -> String {
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": request_id, "response": body}}).to_string()
    }

    fn allow(request_id: &str, input: &Value) -> String {
        Self::answer(request_id, json!({"behavior": "allow", "updatedInput": input}))
    }

    fn deny(request_id: &str) -> String {
        Self::answer(request_id, json!({"behavior": "deny", "message": "The person declined this in Canopy."}))
    }

    fn blocks(message: &Value) -> impl Iterator<Item = &Value> {
        message["content"].as_array().into_iter().flatten()
    }

    fn assistant(&mut self, value: &Value, step: &mut Step) {
        for block in Self::blocks(&value["message"]) {
            match block["type"].as_str() {
                Some("text") => {
                    let text = block["text"].as_str().unwrap_or("");
                    if !text.trim().is_empty() { step.events.push(BrainEvent::Text(text.to_owned())); }
                }
                Some("tool_use") => {
                    let name = block["name"].as_str().unwrap_or("tool").to_owned();
                    step.events.push(BrainEvent::ToolCall { summary: summarize(&name, &block["input"]), name });
                }
                _ => {}
            }
        }
    }

    fn tool_results(value: &Value, step: &mut Step) {
        for block in Self::blocks(&value["message"]) {
            if block["type"] != "tool_result" { continue; }
            let text = match &block["content"] {
                Value::String(s) => s.clone(),
                Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
                _ => String::new(),
            };
            step.events.push(BrainEvent::ToolResult { ok: block["is_error"] != true, summary: one_line(&text, 120) });
        }
    }

    fn result(&mut self, value: &Value, step: &mut Step) {
        self.turn_active = false;
        if let Some(id) = value["session_id"].as_str() { self.note_session(id, step); }
        let limit = self.limit.take();
        if value["is_error"] == true {
            let text = value["result"].as_str().unwrap_or("").to_owned();
            let lower = text.to_lowercase();
            if limit.is_some() {
                // Already reported when the limit event arrived.
            } else if lower.contains("limit") && ["reached", "hit", "exceeded"].iter().any(|w| lower.contains(w)) {
                step.events.push(BrainEvent::LimitHit { reset: None });
            } else {
                let message = if text.is_empty() { format!("The turn failed ({}).", value["subtype"].as_str().unwrap_or("error")) } else { text };
                step.events.push(BrainEvent::Error { fix: classify_failure(&message), message });
            }
        }
        let usage = &value["usage"];
        let count = |key: &str| usage[key].as_u64().unwrap_or(0);
        step.events.push(BrainEvent::TurnDone {
            usage: TokenUsage {
                input: count("input_tokens"), output: count("output_tokens"),
                cache_read: count("cache_read_input_tokens"), cache_write: count("cache_creation_input_tokens"),
                window: value["modelUsage"].as_object().into_iter().flat_map(|m| m.values()).filter_map(|m| m["contextWindow"].as_u64()).max().unwrap_or(0),
            },
            cost: value["total_cost_usd"].as_f64(),
        });
    }

    fn note_session(&mut self, id: &str, step: &mut Step) {
        if self.session.as_deref() != Some(id) {
            self.session = Some(id.to_owned());
            step.events.push(BrainEvent::SessionStarted { session: SessionId(id.to_owned()) });
        }
    }

    fn control_request(&mut self, value: &Value, step: &mut Step) {
        let Some(request_id) = value["request_id"].as_str() else { return };
        let request = &value["request"];
        if request["subtype"] != "can_use_tool" {
            step.writes.push(json!({"type": "control_response", "response": {
                "subtype": "error", "request_id": request_id, "error": "Canopy does not handle this request."}}).to_string());
            return;
        }
        let tool = request["tool_name"].as_str().unwrap_or("tool").to_owned();
        let input = request["input"].clone();
        if self.always.contains(&tool) {
            step.writes.push(Self::allow(request_id, &input));
            return;
        }
        let id = ApprovalId(request_id.to_owned());
        step.events.push(BrainEvent::ApprovalRequest { id: id.clone(), detail: summarize(&tool, &input), tool: tool.clone() });
        self.pending.insert(id, Pending { tool, input });
    }
}

impl Protocol for Claude {
    fn init(&mut self) -> Step { Step::default() }

    fn line(&mut self, line: &str) -> Step {
        let mut step = Step::default();
        let Ok(value) = serde_json::from_str::<Value>(line) else { return step };
        match value["type"].as_str() {
            Some("system") if value["subtype"] == "init" => {
                if let Some(id) = value["session_id"].as_str() { self.note_session(id, &mut step); }
            }
            Some("stream_event") => {
                self.turn_active = true;
                let event = &value["event"];
                if value["parent_tool_use_id"].is_null() && event["type"] == "content_block_delta" && event["delta"]["type"] == "text_delta" {
                    if let Some(text) = event["delta"]["text"].as_str() { step.events.push(BrainEvent::TextDelta(text.to_owned())); }
                }
            }
            Some("assistant") => { self.turn_active = true; self.assistant(&value, &mut step); }
            Some("user") => Self::tool_results(&value, &mut step),
            Some("result") => self.result(&value, &mut step),
            Some("rate_limit_event") => {
                let info = &value["rate_limit_info"];
                if info["status"] == "rejected" {
                    let reset = info["resetsAt"].as_u64().map(|t| if t > 1_000_000_000_000 { t / 1000 } else { t });
                    self.limit = Some(reset);
                    step.events.push(BrainEvent::LimitHit { reset });
                }
            }
            Some("control_request") => self.control_request(&value, &mut step),
            Some("control_cancel_request") => {
                if let Some(id) = value["request_id"].as_str() {
                    let id = ApprovalId(id.to_owned());
                    if self.pending.remove(&id).is_some() { step.events.push(BrainEvent::ApprovalCancelled { id }); }
                }
            }
            _ => {}
        }
        step
    }

    fn command(&mut self, command: BrainCommand) -> Step {
        let mut step = Step::default();
        match command {
            // A line sent mid-turn is queued by the CLI: that is how Steer works here.
            BrainCommand::SendUser(text) | BrainCommand::Steer(text) => {
                self.turn_active = true;
                step.writes.push(Self::user_line(&text));
            }
            BrainCommand::Interrupt => {
                self.next_request += 1;
                step.writes.push(json!({"type": "control_request", "request_id": format!("canopy-{}", self.next_request),
                    "request": {"subtype": "interrupt"}}).to_string());
            }
            BrainCommand::Approve { id, allow, always } => {
                if let Some(Pending { tool, input }) = self.pending.remove(&id) {
                    if allow && always { self.always.insert(tool); }
                    step.writes.push(if allow { Self::allow(&id.0, &input) } else { Self::deny(&id.0) });
                }
            }
        }
        step
    }

    fn exited(&mut self, stderr: &str, success: bool) -> Vec<BrainEvent> {
        let mut events = vec![];
        if !success {
            let message = if stderr.trim().is_empty() { "The brain stopped unexpectedly.".to_owned() } else { one_line(stderr.trim(), 300) };
            events.push(BrainEvent::Error { fix: classify_failure(stderr), message });
        }
        if self.turn_active {
            events.push(BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None });
        }
        events
    }
}

/// A tool call as one line: the command, path or pattern it works on.
pub fn summarize(tool: &str, input: &Value) -> String {
    let key = match tool {
        "Bash" => "command",
        "Read" | "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => "file_path",
        "Grep" | "Glob" => "pattern",
        "WebFetch" => "url",
        "WebSearch" => "query",
        _ => "",
    };
    let text = input[key].as_str().map(str::to_owned).or_else(|| {
        input.as_object().and_then(|o| o.values().find_map(|v| v.as_str().map(str::to_owned)))
    });
    one_line(&text.unwrap_or_default(), 100)
}

/// The models Claude Code offers this account, from its answer to `initialize`.
pub fn list_models(argv: &[String], cwd: &std::path::Path) -> Result<Vec<ModelInfo>, String> {
    let init = json!({"type": "control_request", "request_id": "models", "request": {"subtype": "initialize"}});
    let reply = super::ask(argv, cwd, &[init], |v| v["type"] == "control_response")?;
    let models = parse_models(&reply["response"]["response"]);
    if models.is_empty() { Err("this version of the CLI lists no models".into()) } else { Ok(models) }
}

/// `displayName` is only the family ("Opus"); the description opens with the full name
/// ("Opus 5.6 \u{b7} For complex work"). The `default` entry repeats another model, so it only marks that one.
fn parse_models(result: &Value) -> Vec<ModelInfo> {
    let all = || result["models"].as_array().into_iter().flatten();
    let default = all().find(|m| m["value"] == "default").and_then(|m| m["resolvedModel"].as_str());
    all().filter(|m| m["value"] != "default").filter_map(|m| {
        let id = m["value"].as_str()?.to_owned();
        let family = m["displayName"].as_str().unwrap_or(&id);
        let full = m["description"].as_str().and_then(|d| d.split(" \u{b7} ").next()).filter(|name| name.starts_with(family));
        Some(ModelInfo {
            name: one_line(full.unwrap_or(family), 80),
            efforts: m["supportedEffortLevels"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(str::to_owned)).collect(),
            default_effort: None,
            is_default: default.is_some() && m["resolvedModel"].as_str() == default,
            id,
        })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::fixture;

    fn run(name: &str, protocol: &mut Claude) -> Vec<BrainEvent> {
        fixture(name).lines().flat_map(|l| protocol.line(l).events).collect()
    }

    /// Recorded from Claude Code 2.1.356, trimmed to the fields read.
    #[test]
    fn models_get_their_full_names_and_the_default_is_marked() {
        let reply: Value = serde_json::from_str(&fixture("claude-models.json")).unwrap();
        let models = parse_models(&reply);
        let names: Vec<_> = models.iter().map(|m| (m.id.as_str(), m.name.as_str(), m.is_default)).collect();
        assert_eq!(names, [("opus", "Opus 5.6", true), ("fable", "Fable 5.2", false), ("sonnet", "Sonnet 5.6", false), ("haiku", "Haiku 5.5", false)]);
        assert_eq!(models[0].efforts, ["low", "medium", "high", "xhigh", "max"]);
        let odd = json!({"models": [{"value": "custom", "displayName": "Mine", "description": "No name here"}]});
        assert_eq!(parse_models(&odd)[0].name, "Mine");
    }

    #[test]
    fn a_turn_becomes_events() {
        let events = run("claude-turn.jsonl", &mut Claude::default());
        assert_eq!(events[0], BrainEvent::SessionStarted { session: SessionId("c0ffee00-0000-4000-8000-000000000001".into()) });
        assert_eq!(events[1], BrainEvent::TextDelta("Let me ".into()));
        assert_eq!(events[2], BrainEvent::TextDelta("look.".into()));
        assert_eq!(events[3], BrainEvent::Text("Let me look.".into()));
        assert_eq!(events[4], BrainEvent::ToolCall { name: "Bash".into(), summary: "canopy pane list".into() });
        assert_eq!(events[5], BrainEvent::ToolResult { ok: true, summary: "t1 claude working".into() });
        assert_eq!(events[6], BrainEvent::ToolResult { ok: false, summary: "No such pane".into() });
        assert_eq!(events[7], BrainEvent::Text("Two panes are open.".into()));
        assert_eq!(events[8], BrainEvent::TurnDone {
            usage: TokenUsage { input: 1200, output: 85, cache_read: 4000, cache_write: 300, window: 0 }, cost: Some(0.0123) });
        assert_eq!(events.len(), 9, "{events:?}");
    }

    #[test]
    fn approvals_round_trip_and_always_remembers_the_tool() {
        let mut claude = Claude::default();
        let request = fixture("claude-approval.jsonl").lines().next().unwrap().to_owned();
        let step = claude.line(&request);
        let id = ApprovalId("req_1".into());
        assert_eq!(step.events, [BrainEvent::ApprovalRequest { id: id.clone(), tool: "Bash".into(), detail: "git push origin main".into() }]);
        let answer = claude.command(BrainCommand::Approve { id: id.clone(), allow: true, always: true });
        let sent: Value = serde_json::from_str(&answer.writes[0]).unwrap();
        assert_eq!(sent["type"], "control_response");
        assert_eq!(sent["response"]["request_id"], "req_1");
        assert_eq!(sent["response"]["response"]["behavior"], "allow");
        assert_eq!(sent["response"]["response"]["updatedInput"]["command"], "git push origin main");
        // The same tool again is answered without asking.
        let again = claude.line(&request.replace("req_1", "req_2"));
        assert!(again.events.is_empty() && again.writes[0].contains("\"allow\"") && again.writes[0].contains("req_2"));
        // A deny says why; an answer to an unknown id writes nothing.
        let mut other = Claude::default();
        other.line(&request);
        let denied = other.command(BrainCommand::Approve { id: id.clone(), allow: false, always: false });
        assert!(denied.writes[0].contains("\"deny\"") && denied.writes[0].contains("declined"));
        assert!(other.command(BrainCommand::Approve { id, allow: true, always: false }).writes.is_empty());
    }

    #[test]
    fn a_withdrawn_request_cancels_the_card() {
        let mut claude = Claude::default();
        let lines: Vec<String> = fixture("claude-approval.jsonl").lines().map(str::to_owned).collect();
        claude.line(&lines[0]);
        assert_eq!(claude.line(&lines[1]).events, [BrainEvent::ApprovalCancelled { id: ApprovalId("req_1".into()) }]);
        assert!(claude.line(&lines[1]).events.is_empty(), "only once");
    }

    #[test]
    fn a_rejected_limit_is_a_limit_hit_not_an_error() {
        let mut events = run("claude-limit.jsonl", &mut Claude::default());
        events.retain(|e| !matches!(e, BrainEvent::SessionStarted { .. }));
        assert_eq!(events[0], BrainEvent::LimitHit { reset: Some(1766240400) });
        assert!(matches!(events[1], BrainEvent::TurnDone { .. }), "one limit event, then the turn ends: {events:?}");
        assert_eq!(events.len(), 2);
        assert!(!events.iter().any(|e| matches!(e, BrainEvent::Error { .. })));
    }

    #[test]
    fn commands_become_lines() {
        let mut claude = Claude::default();
        let user: Value = serde_json::from_str(&claude.command(BrainCommand::SendUser("hi \"there\"".into())).writes[0]).unwrap();
        assert_eq!((user["type"].as_str(), user["message"]["role"].as_str(), user["message"]["content"].as_str()),
            (Some("user"), Some("user"), Some("hi \"there\"")));
        let stop: Value = serde_json::from_str(&claude.command(BrainCommand::Interrupt).writes[0]).unwrap();
        assert_eq!((stop["type"].as_str(), stop["request"]["subtype"].as_str()), (Some("control_request"), Some("interrupt")));
        assert_eq!(claude.command(BrainCommand::Steer("also".into())).writes.len(), 1);
    }

    #[test]
    fn junk_lines_are_ignored_and_a_crash_mid_turn_ends_it() {
        let mut claude = Claude::default();
        assert!(claude.line("not json").events.is_empty());
        claude.command(BrainCommand::SendUser("go".into()));
        let events = claude.exited("boom", false);
        assert!(matches!(&events[0], BrainEvent::Error { message, .. } if message == "boom"));
        assert!(matches!(events[1], BrainEvent::TurnDone { .. }));
        assert!(Claude::default().exited("", true).is_empty());
    }

    #[test]
    fn tool_summaries_are_one_short_line() {
        assert_eq!(summarize("Read", &json!({"file_path": "/a/b.rs"})), "/a/b.rs");
        assert_eq!(summarize("Other", &json!({"x": 1, "y": "first\nsecond"})), "first");
        assert_eq!(summarize("Bash", &json!({"command": "x".repeat(300)})).chars().count(), 100);
    }
}
