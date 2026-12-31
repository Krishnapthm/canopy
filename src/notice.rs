//! Typed notices from agent hooks, the CLI and panes. Canopy supplies the heading from the
//! kind and source. Only questions and short notes carry text from the caller.

use crate::settings::Notify;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
use std::time::Duration;

pub const LABEL: &str = "canopy.notice";
const PAYLOAD_LIMIT: u64 = 512 * 1024;
const TEXT_LIMIT: usize = 200;

/// A notification click can focus a terminal, a canvas pane, or the orchestrator.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Jump {
    Terminal(String),
    Pane(String),
    Chat,
}

impl Jump {
    pub fn command(&self) -> (&'static str, Value) {
        match self {
            Self::Terminal(address) => ("agent.focus", json!({"terminal": address})),
            Self::Pane(id) => ("pane.focus", json!({"pane": id})),
            Self::Chat => ("canvas.pane_new", json!({"kind": "chat"})),
        }
    }

    pub fn action(&self) -> Value {
        let (name, args) = self.command();
        json!({"name": name, "args": args})
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Question,
    /// The agent sat idle and asks to be looked at; not necessarily a question.
    Waiting,
    Permission,
    Finished,
    Usage,
    Failed,
    /// A short note written by the caller.
    Note,
}

impl Kind {
    pub const NAMES: &'static [&'static str] = &["question", "waiting", "permission", "finished", "usage", "failed", "note"];

    pub fn needs_you(self) -> bool {
        !matches!(self, Self::Finished | Self::Note)
    }
}

/// One event from a hook or a command. Terminal producers may send it in a core label.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "text", alias = "body")]
    pub body: Option<String>,
    /// Milliseconds since the epoch; makes two identical events distinct labels.
    pub at: u64,
}

/// Plain text: control characters out, trimmed, bounded.
fn clean(text: &str) -> String {
    text.chars().filter_map(|c| {
        if c.is_whitespace() { Some(' ') } else { (!c.is_control()).then_some(c) }
    }).take(TEXT_LIMIT).collect::<String>().trim().to_owned()
}

impl Notice {
    /// A malformed label is no notice. Older producers use the same wire field, `text`.
    pub fn parse(label: &str) -> Option<Notice> {
        let notice: Notice = serde_json::from_str(label).ok()?;
        Self::new(notice.kind, notice.body.as_deref(), None).ok()
            .map(|cleaned| Self { body: cleaned.body, ..notice })
    }

    /// Validates a notice at the command boundary. Hooks and old labels drop extra text.
    pub fn requested(args: &Value, max_words: usize) -> Result<Self, String> {
        let kind = serde_json::from_value(args["kind"].clone()).map_err(|e| e.to_string())?;
        let body = args["body"].as_str();
        if body.is_some() && !matches!(kind, Kind::Question | Kind::Note) {
            return Err("only question and note notices accept a body".into());
        }
        Self::new(kind, body, Some(max_words))
    }

    fn new(kind: Kind, body: Option<&str>, max_words: Option<usize>) -> Result<Self, String> {
        let body = match kind {
            Kind::Note => Some(check_note(body.unwrap_or_default(), max_words.unwrap_or(50))?),
            Kind::Question => body.map(question_summary).filter(|s| !s.is_empty()),
            Kind::Waiting | Kind::Permission | Kind::Finished | Kind::Usage | Kind::Failed => None,
        };
        Ok(Self { kind, turn: None, body, at: now_ms() })
    }
}

/// Take the opening words of the question without asking a model to summarize it.
fn question_summary(text: &str) -> String {
    clean(text).split_whitespace().take(20).collect::<Vec<_>>().join(" ")
}

/// What a hook's stdin says, as a kind. `event` is the argument of `canopy hook notify`.
/// None: nothing to tell the person (an informational notification, an unknown event).
fn hook_kind(event: &str, payload: &Value) -> Option<Kind> {
    match event {
        // Claude Code `Notification`: `notification_type` says why.
        "claude-notification" => match payload["notification_type"].as_str()? {
            "permission_prompt" => Some(Kind::Permission),
            "idle_prompt" => Some(Kind::Waiting),
            "elicitation_dialog" => Some(Kind::Question),
            _ => None,
        },
        "claude-question" if payload["tool_name"] == "AskUserQuestion" => Some(Kind::Question),
        // Claude Code `StopFailure`: a rate limit is usage, anything else a failure.
        "claude-failure" => {
            let limited = ["error", "error_type", "error_code"].iter()
                .filter_map(|k| payload[*k].as_str()).any(|e| e.contains("rate_limit") || e.contains("usage_limit"));
            Some(if limited { Kind::Usage } else { Kind::Failed })
        }
        // Codex `PermissionRequest`.
        "permission" => Some(Kind::Permission),
        "finished" => (payload["stop_hook_active"] != true).then_some(Kind::Finished),
        _ => None,
    }
}

fn from_hook(event: &str, payload: &Value) -> Option<Notice> {
    let kind = hook_kind(event, payload)?;
    let body = payload.pointer("/tool_input/questions/0/question").and_then(Value::as_str)
        .filter(|_| event == "claude-question");
    Notice::new(kind, body, None).ok()
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The terminal this process may report for, proven by its core (`crate::caller`), else None: a
/// hook never starts a core or reaches another window's.
fn terminal() -> Option<String> {
    crate::caller::trusted().map(|caller| caller.id.clone())
}

fn write(terminal: &str, notice: &Notice) -> Result<(), String> {
    let value = serde_json::to_string(notice).map_err(|e| e.to_string())?;
    let args = vec!["label".to_owned(), terminal.to_owned(), format!("{LABEL}={value}")];
    match crate::wire::hc(&args, Duration::from_millis(800)) {
        Ok((0, ..)) => Ok(()),
        Ok((_, _, err)) => Err(err.trim().to_owned()),
        Err(e) => Err(e),
    }
}

/// `canopy hook notify <event>`: reads the hook payload (bounded, short wait) and writes the
/// label. Best effort and silent: a hook must never disturb the agent.
pub fn hook(event: Option<&str>) {
    let Some(event) = event else { return };
    let Some(terminal) = terminal() else { return };
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        if std::io::stdin().take(PAYLOAD_LIMIT + 1).read_to_end(&mut bytes).is_ok() {
            let _ = tx.send(bytes);
        }
    });
    let Ok(bytes) = rx.recv_timeout(Duration::from_millis(700)) else { return };
    if bytes.len() as u64 > PAYLOAD_LIMIT { return; }
    let payload: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if let Some(notice) = from_hook(event, &payload) {
        let _ = write(&terminal, &notice);
    }
}

/// Why a note is refused, in words the agent can act on.
fn check_note(text: &str, max_words: usize) -> Result<String, String> {
    let text = clean(text);
    if text.is_empty() { return Err("the note is empty".into()); }
    let words = text.split_whitespace().count();
    if words > max_words {
        return Err(format!("{words} words; the limit is {max_words}. Shorten it. Notes are for a finished task or being blocked on the person, never progress."));
    }
    Ok(text)
}

/// `canopy notify "<text>"`; the process exit code.
pub fn cli(args: &[String]) -> i32 {
    let max = crate::settings::load_person().map_or(Notify::default().max_words, |p| p.notify_max_words as usize);
    let note = match Notice::new(Kind::Note, Some(&args.join(" ")), Some(max)) {
        Ok(note) => note,
        Err(message) => { eprintln!("canopy notify: {message}"); return 2; }
    };
    let Some(terminal) = terminal() else {
        eprintln!("canopy notify: run it inside a Canopy terminal");
        return 1;
    };
    match write(&terminal, &note) {
        Ok(()) => { println!("{}", json!({"sent": true})); 0 }
        Err(e) => { eprintln!("canopy notify: {e}"); 1 }
    }
}

/// What a pane's last notification went out as, so a [`Decision::Replace`] can take its place.
#[derive(Clone, Debug, Default)]
pub struct Delivered {
    /// The in-app toast's overlay id.
    pub toast: Option<String>,
    /// The id `notify-send` printed, once it has.
    #[cfg(not(target_os = "macos"))]
    pub banner: Banner,
}

/// Where `notify-send`'s thread leaves the id of the notification it sent.
#[cfg(not(target_os = "macos"))]
pub type Banner = std::sync::Arc<std::sync::OnceLock<u32>>;

/// A Linux desktop notification through `notify-send`, in place of `replaces` when given. False
/// when it is not installed (or fails to start): the caller falls back to a toast. Text goes as
/// arguments, never a shell line.
#[cfg(not(target_os = "macos"))]
pub fn notify_send(title: &str, body: &str, replaces: Option<u32>, sent: Banner) -> bool {
    use std::process::{Command, Stdio};
    let command = |flags: &[String]| {
        let mut command = Command::new("notify-send");
        command.arg("--app-name=Canopy").args(flags).args(["--", title, body])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    };
    let mut flags = vec!["--print-id".to_owned()];
    flags.extend(replaces.map(|id| format!("--replace-id={id}")));
    let Ok(child) = command(&flags).stdout(Stdio::piped()).spawn() else { return false };
    let mut plain = command(&[]);
    std::thread::spawn(move || match child.wait_with_output() {
        Ok(out) if out.status.success() => {
            if let Some(id) = String::from_utf8_lossy(&out.stdout).trim().parse().ok() { let _ = sent.set(id); }
        }
        // An older notify-send does not know these flags and sent nothing: send it without them.
        Ok(_) | Err(_) => { let _ = plain.status(); }
    });
    true
}

/// What the window remembers about one terminal's notifications.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pane {
    /// The core turn the last shown notification belongs to.
    pub turn: u64,
    /// What was shown for that turn, in order.
    pub shown: Vec<Shown>,
    /// When the last one was shown (ms), for the rate limit.
    pub last_ms: Option<u64>,
}

/// One notification already shown: Canopy's generic alert, or a typed notice (with a note's text).
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Generic,
    Notice(Kind, Option<String>),
}

/// An event the window may turn into a notification.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The 7501 status alert (`needs_you`: blocked, else done): the fallback.
    Generic { needs_you: bool },
    Notice(Notice),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Show a new notification.
    Show,
    /// Show this one in place of a shown one (the same event, better words).
    Replace,
    /// Nothing: a repeat, a switch that is off, or too soon.
    Drop,
}

fn enabled(kind: Kind, cfg: &Notify) -> bool {
    match kind {
        Kind::Note => cfg.written,
        Kind::Question => cfg.templated && cfg.question,
        Kind::Waiting => cfg.templated && cfg.question && cfg.waiting,
        Kind::Permission => cfg.templated && cfg.permission,
        Kind::Finished => cfg.templated && cfg.finished,
        Kind::Usage => cfg.templated && cfg.usage,
        Kind::Failed => cfg.templated && cfg.failed,
    }
}

/// One notification per terminal per turn and event: a typed notice replaces the generic alert,
/// a note replaces the templated "finished" (either order), a repeat is dropped, and a pane is
/// not notified again within `min_interval` unless the new one replaces the old. `turn`: the
/// terminal's current core turn; `now`: ms. Pure: the caller records a Show or Replace with
/// `record`.
pub fn decide(prior: &Pane, event: &Event, turn: u64, now: u64, cfg: &Notify) -> Decision {
    decide_notice(prior, event, turn, now, cfg, false)
}

/// Explicit commands share the interval even for kinds that automatic hooks deliver urgently.
pub fn decide_notice(prior: &Pane, event: &Event, turn: u64, now: u64, cfg: &Notify, requested: bool) -> Decision {
    let shown: &[Shown] = if prior.turn == turn { &prior.shown } else { &[] };
    let generic_only = |s: &Shown| matches!(s, Shown::Generic);
    let decision = match event {
        Event::Generic { .. } => {
            // Any notification for this turn already says it; the generic one is only a fallback.
            if shown.is_empty() { Decision::Show } else { Decision::Drop }
        }
        Event::Notice(n) => {
            if !enabled(n.kind, cfg) { return Decision::Drop; }
            if shown.iter().any(|s| matches!(s, Shown::Notice(k, t) if *k == n.kind && *t == n.body)) {
                Decision::Drop
            } else if n.kind == Kind::Question && n.body.is_some() && shown.contains(&Shown::Notice(Kind::Question, None)) {
                Decision::Replace
            } else if n.kind == Kind::Question && n.body.is_none() && shown.iter().any(|s| matches!(s, Shown::Notice(Kind::Question, Some(_)))) {
                Decision::Drop
            } else if n.kind == Kind::Finished && shown.iter().any(|s| matches!(s, Shown::Notice(Kind::Note, _))) {
                // The agent's own words already told the person.
                Decision::Drop
            } else if shown.iter().any(|s| matches!(s, Shown::Notice(Kind::Usage | Kind::Failed | Kind::Question | Kind::Waiting | Kind::Permission, _))) && n.kind == Kind::Finished {
                // A turn that stopped for a reason does not also "finish".
                Decision::Drop
            } else if shown.is_empty() {
                Decision::Show
            } else if shown.iter().all(generic_only) || (n.kind == Kind::Note && shown.iter().any(|s| matches!(s, Shown::Notice(Kind::Finished, _)))) {
                Decision::Replace
            } else {
                Decision::Show
            }
        }
    };
    // The interval spares chatter (finished turns, notes); something that needs the person is
    // never swallowed by an earlier, quieter one.
    let needs_you = match event {
        Event::Generic { needs_you } => *needs_you,
        Event::Notice(n) => match n.kind {
            Kind::Question | Kind::Waiting | Kind::Permission | Kind::Usage | Kind::Failed => true,
            Kind::Finished | Kind::Note => false,
        },
    };
    let soon = (requested || !needs_you) && prior.within_interval(now, cfg);
    match decision {
        Decision::Show if soon => Decision::Drop,
        Decision::Show | Decision::Replace | Decision::Drop => decision,
    }
}

impl Pane {
    fn within_interval(&self, now: u64, cfg: &Notify) -> bool {
        self.last_ms.is_some_and(|t| now.saturating_sub(t) < cfg.min_interval_ms)
    }

    /// Remembers what `decide` allowed.
    pub fn record(&mut self, event: &Event, decision: Decision, turn: u64, now: u64) {
        if decision == Decision::Drop { return; }
        if self.turn != turn { self.turn = turn; self.shown.clear(); }
        let item = match event {
            Event::Generic { .. } => Shown::Generic,
            Event::Notice(n) => Shown::Notice(n.kind, n.body.clone()),
        };
        if decision == Decision::Replace {
            let note_over_finished = matches!(item, Shown::Notice(Kind::Note, _));
            self.shown.retain(|s| match s {
                Shown::Generic => false,
                Shown::Notice(Kind::Finished, _) => !note_over_finished,
                Shown::Notice(Kind::Question, None) => !matches!(item, Shown::Notice(Kind::Question, Some(_))),
                Shown::Notice(..) => true,
            });
        }
        self.shown.push(item);
        self.last_ms = Some(now);
    }
}

/// The copy and click target shared by the banner and the in-app toast.
pub struct Notification {
    pub kind: Kind,
    pub heading: String,
    pub body: Option<String>,
    pub jump: Jump,
}

impl Notification {
    pub fn new(notice: Notice, name: &str, place: Option<&str>, jump: Jump) -> Self {
        let name: String = clean(name).chars().take(80).collect();
        let heading = match notice.kind {
            Kind::Question => format!("{name} has a question"),
            Kind::Waiting => format!("{name} is waiting for you"),
            Kind::Permission => format!("{name} wants your approval"),
            Kind::Finished => format!("{name} finished"),
            Kind::Usage => format!("{name} hit its usage limit"),
            Kind::Failed => format!("{name} stopped with an error"),
            Kind::Note => format!("Note from {name}"),
        };
        let body = notice.body.or_else(|| place.map(|p| clean(&format!("in {p}"))));
        Self { kind: notice.kind, heading, body, jump }
    }

    pub fn toast(&self) -> Value {
        json!({
            "title": self.heading,
            "body": self.body,
            "level": if self.kind.needs_you() { "error" } else { "info" },
            "action": self.jump.action(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Notify { Notify { min_interval_ms: 30_000, ..Notify::default() } }
    fn n(kind: Kind) -> Event { Event::Notice(Notice { kind, turn: None, body: (kind == Kind::Note).then(|| "done".into()), at: 1 }) }
    /// Feeds events in order, each `gap` ms apart, returning every decision.
    fn run(events: &[Event], gap: u64, cfg: &Notify) -> Vec<Decision> {
        let mut pane = Pane::default();
        events.iter().enumerate().map(|(i, e)| {
            let now = 100_000 + i as u64 * gap;
            let d = decide(&pane, e, 1, now, cfg);
            pane.record(e, d, 1, now);
            d
        }).collect()
    }

    #[test]
    fn each_hook_maps_to_one_kind() {
        let note = |t: &str| json!({"notification_type": t});
        assert_eq!(hook_kind("claude-notification", &note("permission_prompt")), Some(Kind::Permission));
        assert_eq!(hook_kind("claude-notification", &note("idle_prompt")), Some(Kind::Waiting));
        assert_eq!(hook_kind("claude-notification", &note("elicitation_dialog")), Some(Kind::Question));
        assert_eq!(hook_kind("claude-notification", &note("auth_success")), None);
        assert_eq!(hook_kind("claude-notification", &json!({})), None);
        assert_eq!(hook_kind("claude-failure", &json!({"error": "rate_limit"})), Some(Kind::Usage));
        assert_eq!(hook_kind("claude-failure", &json!({"error": "server_error"})), Some(Kind::Failed));
        assert_eq!(hook_kind("claude-failure", &json!({})), Some(Kind::Failed));
        assert_eq!(hook_kind("permission", &json!({})), Some(Kind::Permission));
        assert_eq!(hook_kind("finished", &json!({})), Some(Kind::Finished));
        assert_eq!(hook_kind("finished", &json!({"stop_hook_active": true})), None);
        assert_eq!(hook_kind("nonsense", &json!({})), None);
    }

    #[test]
    fn labels_parse_to_typed_notices() {
        let note = Notice::parse(r#"{"kind":"note","text":"  fixed\u0007 it ","at":5}"#).unwrap();
        assert_eq!((note.kind, note.body.as_deref()), (Kind::Note, Some("fixed it")));
        assert!(Notice::parse(r#"{"kind":"note","at":5}"#).is_none(), "a note needs words");
        assert!(Notice::parse(r#"{"kind":"nope","at":5}"#).is_none());
        let question = Notice::parse(r#"{"kind":"question","text":"<b>hi</b>","at":5}"#).unwrap();
        assert_eq!(question.body.as_deref(), Some("<b>hi</b>"));
        let finished = Notice::parse(r#"{"kind":"finished","text":"ignored","at":5}"#).unwrap();
        assert_eq!(finished.body, None);
        assert!(Notice::parse("not json").is_none());
    }

    #[test]
    fn notes_obey_the_word_limit() {
        assert_eq!(check_note("Login fix done, tests pass", 15).unwrap(), "Login fix done, tests pass");
        assert!(check_note("  \u{7} ", 15).unwrap_err().contains("empty"));
        let long = vec!["word"; 20].join(" ");
        let err = check_note(&long, 15).unwrap_err();
        assert!(err.contains("20 words") && err.contains("limit is 15"), "{err}");
        assert!(check_note(&vec!["w"; 15].join(" "), 15).is_ok());
    }

    #[test]
    fn every_typed_kind_shows_once_and_never_twice() {
        for kind in [Kind::Question, Kind::Permission, Kind::Finished, Kind::Usage, Kind::Failed, Kind::Note] {
            assert_eq!(run(&[n(kind)], 0, &cfg()), [Decision::Show], "{kind:?}");
            assert_eq!(run(&[n(kind), n(kind)], 0, &cfg()), [Decision::Show, Decision::Drop], "{kind:?} twice");
            assert_eq!(run(&[n(kind), Event::Generic { needs_you: false }], 0, &cfg()), [Decision::Show, Decision::Drop], "{kind:?} then the generic alert");
        }
    }

    #[test]
    fn a_typed_notice_replaces_the_generic_alert_of_its_turn() {
        for kind in [Kind::Question, Kind::Permission, Kind::Finished, Kind::Usage, Kind::Failed, Kind::Note] {
            assert_eq!(run(&[Event::Generic { needs_you: false }, n(kind)], 0, &cfg()), [Decision::Show, Decision::Replace], "{kind:?}");
        }
        assert_eq!(run(&[Event::Generic { needs_you: false }, Event::Generic { needs_you: false }], 0, &cfg()), [Decision::Show, Decision::Drop]);
    }

    #[test]
    fn a_note_replaces_finished_in_either_order() {
        assert_eq!(run(&[n(Kind::Finished), n(Kind::Note)], 0, &cfg()), [Decision::Show, Decision::Replace]);
        assert_eq!(run(&[n(Kind::Note), n(Kind::Finished)], 0, &cfg()), [Decision::Show, Decision::Drop]);
        assert_eq!(run(&[Event::Generic { needs_you: false }, n(Kind::Note), n(Kind::Finished)], 0, &cfg()), [Decision::Show, Decision::Replace, Decision::Drop]);
    }

    #[test]
    fn a_turn_that_stopped_for_a_reason_does_not_also_finish() {
        for kind in [Kind::Question, Kind::Permission, Kind::Usage, Kind::Failed] {
            assert_eq!(run(&[n(kind), n(Kind::Finished)], 0, &cfg()), [Decision::Show, Decision::Drop], "{kind:?}");
        }
    }

    #[test]
    fn different_reasons_in_one_turn_are_separate_events() {
        assert_eq!(run(&[n(Kind::Question), n(Kind::Permission)], 1000, &cfg()), [Decision::Show, Decision::Show]);
        assert_eq!(run(&[n(Kind::Finished), n(Kind::Permission)], 1000, &cfg()), [Decision::Show, Decision::Show], "needing you is never rate limited");
    }

    #[test]
    fn finished_and_notes_are_rate_limited_per_pane() {
        let mut pane = Pane::default();
        let e = n(Kind::Finished);
        pane.record(&e, Decision::Show, 1, 100_000);
        assert_eq!(decide(&pane, &e, 2, 110_000, &cfg()), Decision::Drop);
        assert_eq!(decide(&pane, &n(Kind::Note), 2, 110_000, &cfg()), Decision::Drop);
        assert_eq!(decide(&pane, &e, 2, 130_000, &cfg()), Decision::Show);
        assert_eq!(decide(&pane, &Event::Generic { needs_you: false }, 2, 110_000, &cfg()), Decision::Drop);
        assert_eq!(decide(&pane, &Event::Generic { needs_you: true }, 2, 110_000, &cfg()), Decision::Show);
    }

    #[test]
    fn a_new_turn_forgets_the_old_one() {
        let mut pane = Pane::default();
        let e = n(Kind::Finished);
        assert_eq!(decide(&pane, &e, 1, 100_000, &cfg()), Decision::Show);
        pane.record(&e, Decision::Show, 1, 100_000);
        assert_eq!(decide(&pane, &e, 1, 200_000, &cfg()), Decision::Drop);
        assert_eq!(decide(&pane, &e, 2, 200_000, &cfg()), Decision::Show);
        assert_eq!(decide(&pane, &e, 2, 100_001, &cfg()), Decision::Drop, "within min_interval");
    }

    #[test]
    fn switches_turn_events_off_without_using_the_turn() {
        for (kind, switch) in [(Kind::Question, "question"), (Kind::Waiting, "waiting"), (Kind::Permission, "permission"), (Kind::Finished, "finished"), (Kind::Usage, "usage"), (Kind::Failed, "failed")] {
            let mut off = cfg();
            match switch { "question" => off.question = false, "waiting" => off.waiting = false, "permission" => off.permission = false, "finished" => off.finished = false, "usage" => off.usage = false, _ => off.failed = false }
            assert_eq!(run(&[n(kind)], 0, &off), [Decision::Drop], "{switch}");
            // The generic alert still has its turn: it was never replaced.
            assert_eq!(run(&[n(kind), Event::Generic { needs_you: false }], 0, &off), [Decision::Drop, Decision::Show], "{switch}");
        }
        let mut none = cfg();
        none.templated = false;
        assert_eq!(run(&[n(Kind::Question), n(Kind::Note)], 31_000, &none), [Decision::Drop, Decision::Show]);
        none.written = false;
        assert_eq!(run(&[n(Kind::Note)], 0, &none), [Decision::Drop]);
    }

    #[test]
    fn typed_command_copy_and_targets() {
        let text = (1..=22).map(|n| format!("word{n}")).collect::<Vec<_>>().join("\n");
        let question = Notice::requested(&json!({"kind":"question","body":text}), 15).unwrap();
        let terminal = Jump::Terminal("t1".into());
        let banner = Notification::new(question, "Claude Code", Some("api / main"), terminal.clone());
        assert_eq!(banner.heading, "Claude Code has a question");
        let body = banner.body.as_deref().unwrap();
        assert_eq!(body.split_whitespace().count(), 20);
        assert!(body.ends_with("word20"));
        assert_eq!(banner.toast()["action"], json!({"name":"agent.focus","args":{"terminal":"t1"}}));
        let pane = Jump::Pane("p1".into());
        let failure = Notice::requested(&json!({"kind":"failed"}), 15).unwrap();
        let banner = Notification::new(failure, "Build", None, pane.clone());
        assert_eq!(banner.heading, "Build stopped with an error");
        assert_eq!(banner.toast()["action"], json!({"name":"pane.focus","args":{"pane":"p1"}}));
        for jump in [terminal, pane, Jump::Chat] {
            assert_eq!(serde_json::from_value::<Jump>(serde_json::to_value(&jump).unwrap()).unwrap(), jump);
        }
        assert!(Notice::requested(&json!({"kind":"finished","body":"made up"}), 15).is_err());
        assert!(Notice::requested(&json!({"kind":"note","body":"too long"}), 1).is_err());
        assert!(Notice::requested(&json!({"kind":"nope"}), 15).is_err());
        let hook = json!({"tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":text}]}});
        assert_eq!(from_hook("claude-question", &hook).unwrap().body.as_deref(), Some(body));
    }

    #[test]
    fn requested_notices_share_the_interval_and_can_fill_in_a_question() {
        let mut pane = Pane::default();
        let question = n(Kind::Question);
        pane.record(&question, Decision::Show, 1, 100_000);
        assert_eq!(decide_notice(&pane, &n(Kind::Failed), 1, 100_001, &cfg(), true), Decision::Drop);
        assert_eq!(decide_notice(&pane, &n(Kind::Failed), 1, 130_000, &cfg(), true), Decision::Show);
        let detail = Event::Notice(Notice::requested(&json!({"kind":"question","body":"Which branch?"}), 15).unwrap());
        let decision = decide_notice(&pane, &detail, 1, 100_001, &cfg(), true);
        assert_eq!(decision, Decision::Replace);
        pane.record(&detail, decision, 1, 100_001);
        assert_eq!(decide(&pane, &question, 1, 130_002, &cfg()), Decision::Drop);
    }
}
