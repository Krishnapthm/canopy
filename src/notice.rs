//! Typed notices from hooks, commands and panes. Canopy supplies the heading and keeps
//! question and note bodies short and plain.

use crate::settings::Notify;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
use std::time::Duration;

/// The only destinations an OS notification can open.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Jump {
    Terminal(String),
    Pane(String),
    Chat,
}

impl Jump {
    pub fn action(&self) -> (&'static str, Value) {
        match self {
            Self::Terminal(address) => ("agent.focus", json!({"terminal": address})),
            Self::Pane(id) => ("pane.focus", json!({"pane": id})),
            Self::Chat => ("canvas.pane_new", json!({"kind": "chat"})),
        }
    }
}

pub const LABEL: &str = "canopy.notice";
const PAYLOAD_LIMIT: u64 = 512 * 1024;
const TEXT_LIMIT: usize = 200;
const QUESTION_WORDS: usize = 20;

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
    /// Written by the agent with `canopy notify`.
    Note,
}

impl Kind {
    pub fn needs_you(self) -> bool {
        match self {
            Self::Question | Self::Waiting | Self::Permission | Self::Usage | Self::Failed => true,
            Self::Finished | Self::Note => false,
        }
    }

    pub const NAMES: &'static [&'static str] = &["question", "waiting", "permission", "finished", "usage", "failed", "note"];
}

/// One typed event. Terminal hooks and the short-note CLI carry it in a core label.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Milliseconds since the epoch; makes two identical events distinct labels.
    pub at: u64,
}

/// Plain text: preserve word breaks, remove other controls and bound the result.
pub fn clean(text: &str) -> String {
    plain_chars(text).skip_while(|c| *c == ' ').take(TEXT_LIMIT).collect::<String>().trim().to_owned()
}

fn plain_chars(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter_map(|c| {
        if c.is_whitespace() { Some(' ') } else { (!c.is_control()).then_some(c) }
    })
}

fn question(text: &str) -> Option<String> {
    let body = clean(text).split_whitespace().take(QUESTION_WORDS).collect::<Vec<_>>().join(" ");
    (!body.is_empty()).then_some(body)
}

impl Report {
    /// Validates the body before an event can reach a banner.
    pub fn new(kind: Kind, body: Option<&str>, max_words: usize) -> Result<Self, String> {
        let text = match kind {
            Kind::Question => body.and_then(question),
            Kind::Note => Some(check_note(body.unwrap_or_default(), max_words)?),
            Kind::Waiting | Kind::Permission | Kind::Finished | Kind::Usage | Kind::Failed => {
                if body.is_some() { return Err("only question and note notices can have a body".into()); }
                None
            }
        };
        Ok(Self { kind, turn: None, text, at: now_ms() })
    }

    /// Old labels still use `text`. Ignore extra copy on templated kinds.
    pub fn parse(label: &str, max_words: usize) -> Option<Self> {
        let mut notice: Self = serde_json::from_str(label).ok()?;
        notice.text = match notice.kind {
            Kind::Question => notice.text.as_deref().and_then(question),
            Kind::Note => Some(check_note(notice.text.as_deref()?, max_words).ok()?),
            Kind::Waiting | Kind::Permission | Kind::Finished | Kind::Usage | Kind::Failed => None,
        };
        Some(notice)
    }
}

/// What a hook's stdin says, as a kind. `event` is the argument of `canopy hook notify`.
/// None: nothing to tell the person (an informational notification, an unknown event).
fn from_hook(event: &str, payload: &Value) -> Option<Report> {
    let kind = match event {
        // Claude Code `Notification`: `notification_type` says why.
        "claude-notification" => match payload["notification_type"].as_str()? {
            "permission_prompt" => Some(Kind::Permission),
            "idle_prompt" => Some(Kind::Waiting),
            "elicitation_dialog" => Some(Kind::Question),
            _ => None,
        },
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
    }?;
    let body = if kind == Kind::Question { payload["message"].as_str() } else { None };
    Report::new(kind, body, Notify::default().max_words).ok()
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The terminal this process may report for, proven by its core (`crate::caller`), else None: a
/// hook never starts a core or reaches another window's.
fn terminal() -> Option<String> {
    crate::caller::trusted().map(|caller| caller.id.clone())
}

fn write(terminal: &str, notice: &Report) -> Result<(), String> {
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
pub fn check_note(text: &str, max_words: usize) -> Result<String, String> {
    let words = text.split_whitespace().filter(|word| word.chars().any(|c| !c.is_control())).count();
    if words == 0 { return Err("the note is empty".into()); }
    if words > max_words {
        return Err(format!("{words} words; the limit is {max_words}. Shorten it. Notes are for a finished task or being blocked on the person, never progress."));
    }
    Ok(clean(text))
}

/// `canopy notify "<text>"`; the process exit code.
pub fn cli(args: &[String]) -> i32 {
    let max = crate::settings::load_person().map_or(Notify::default().max_words, |p| p.notify_max_words as usize);
    let notice = match Report::new(Kind::Note, Some(&args.join(" ")), max) {
        Ok(notice) => notice,
        Err(message) => { eprintln!("canopy notify: {message}"); return 2; }
    };
    let Some(terminal) = terminal() else {
        eprintln!("canopy notify: run it inside a Canopy terminal");
        return 1;
    };
    match write(&terminal, &notice) {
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
    // Desktop servers can interpret markup in the body.
    let body = body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let command = |flags: &[String]| {
        let mut command = Command::new("notify-send");
        command.arg("--app-name=Canopy").args(flags).args(["--", title, &body])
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
    Notice(Report),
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
        Kind::Waiting => cfg.templated && cfg.waiting,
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
    let shown: &[Shown] = if prior.turn == turn { &prior.shown } else { &[] };
    let generic_only = |s: &Shown| matches!(s, Shown::Generic);
    let decision = match event {
        Event::Generic { .. } => {
            // Any notification for this turn already says it; the generic one is only a fallback.
            if shown.is_empty() { Decision::Show } else { Decision::Drop }
        }
        Event::Notice(n) => {
            if !enabled(n.kind, cfg) { return Decision::Drop; }
            if shown.iter().any(|s| matches!(s, Shown::Notice(k, t)
                if *k == n.kind && (*t == n.text || (n.kind == Kind::Question && n.text.is_none())))) {
                Decision::Drop
            } else if n.kind == Kind::Finished && shown.iter().any(|s| matches!(s, Shown::Notice(Kind::Note, _))) {
                // The agent's own words already told the person.
                Decision::Drop
            } else if shown.iter().any(|s| matches!(s, Shown::Notice(Kind::Usage | Kind::Failed | Kind::Question | Kind::Waiting | Kind::Permission, _))) && n.kind == Kind::Finished {
                // A turn that stopped for a reason does not also "finish".
                Decision::Drop
            } else if shown.is_empty() {
                Decision::Show
            } else if shown.iter().all(generic_only) || shown.iter().any(|s| match s {
                Shown::Notice(Kind::Finished, _) => n.kind == Kind::Note,
                Shown::Notice(Kind::Question, None) => n.kind == Kind::Question,
                Shown::Generic | Shown::Notice(..) => false,
            }) {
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
        Event::Notice(n) => n.kind.needs_you(),
    };
    let soon = !needs_you && prior.last_ms.is_some_and(|t| now.saturating_sub(t) < cfg.min_interval_ms);
    match decision {
        Decision::Show if soon => Decision::Drop,
        Decision::Show | Decision::Replace | Decision::Drop => decision,
    }
}

/// Hooks report within an agent turn. Commands can also send from panes without turns.
#[derive(Clone, Copy)]
pub enum Scope {
    Turn(u64),
    Manual(Option<u64>),
}

impl Pane {
    /// Applies the interval to every manually sent notice. Replacing a notice keeps one
    /// delivery for the same event, so it does not need to wait.
    pub fn send(&mut self, event: &Event, scope: Scope, now: u64, cfg: &Notify) -> Decision {
        let turn = match scope {
            Scope::Turn(turn) => Some(turn),
            Scope::Manual(turn) => turn,
        };
        let decision = match (turn, event) {
            (Some(turn), _) => decide(self, event, turn, now, cfg),
            (None, Event::Notice(n)) if enabled(n.kind, cfg) => Decision::Show,
            (None, _) => Decision::Drop,
        };
        if matches!(scope, Scope::Manual(_))
            && decision == Decision::Show
            && self.last_ms.is_some_and(|t| now.saturating_sub(t) < cfg.min_interval_ms)
        {
            return Decision::Drop;
        }
        if let Some(turn) = turn {
            self.record(event, decision, turn, now);
        } else if decision == Decision::Show {
            self.last_ms = Some(now);
        }
        decision
    }

    /// Remembers what `decide` allowed.
    pub fn record(&mut self, event: &Event, decision: Decision, turn: u64, now: u64) {
        if decision == Decision::Drop { return; }
        if self.turn != turn { self.turn = turn; self.shown.clear(); }
        let item = match event {
            Event::Generic { .. } => Shown::Generic,
            Event::Notice(n) => Shown::Notice(n.kind, n.text.clone()),
        };
        if decision == Decision::Replace {
            self.shown.retain(|s| match (s, &item) {
                (Shown::Generic, _)
                | (Shown::Notice(Kind::Finished, _), Shown::Notice(Kind::Note, _))
                | (Shown::Notice(Kind::Question, None), Shown::Notice(Kind::Question, Some(_))) => false,
                _ => true,
            });
        }
        self.shown.push(item);
        self.last_ms = Some(now);
    }
}

/// The resolved notice shared by every typed source. Headings and destinations are
/// assigned by Canopy before handing the notice to the desktop or toast.
pub struct Notice {
    pub kind: Kind,
    pub heading: String,
    pub body: Option<String>,
    pub jump: Jump,
}

impl Notice {
    pub fn compose(report: Report, name: &str, place: Option<&str>, jump: Jump) -> Self {
        let name: String = plain_chars(name.trim()).take(60).collect();
        let heading = match report.kind {
            Kind::Question => format!("{name} has a question"),
            Kind::Waiting => format!("{name} is waiting for you"),
            Kind::Permission => format!("{name} wants your approval"),
            Kind::Finished => format!("{name} finished"),
            Kind::Usage => format!("{name} hit its usage limit"),
            Kind::Failed => format!("{name} stopped with an error"),
            Kind::Note => format!("Note from {name}"),
        };
        let body = report.text.or_else(|| place.map(|p| clean(&format!("in {p}"))));
        Self { kind: report.kind, heading, body, jump }
    }

    pub fn notification(&self) -> Value {
        let (command, args) = self.jump.action();
        let level = if self.kind.needs_you() { "error" } else { "info" };
        json!({
            "title": self.heading, "body": self.body, "level": level,
            "action": { "name": command, "args": args },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Notify { Notify { min_interval_ms: 30_000, ..Notify::default() } }
    fn n(kind: Kind) -> Event { Event::Notice(Report { kind, turn: None, text: (kind == Kind::Note).then(|| "done".into()), at: 1 }) }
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
        let kind = |event, payload: &Value| from_hook(event, payload).map(|r| r.kind);
        let note = |t: &str| json!({"notification_type": t});
        assert_eq!(kind("claude-notification", &note("permission_prompt")), Some(Kind::Permission));
        assert_eq!(kind("claude-notification", &note("idle_prompt")), Some(Kind::Waiting));
        assert_eq!(kind("claude-notification", &note("elicitation_dialog")), Some(Kind::Question));
        assert_eq!(kind("claude-notification", &note("auth_success")), None);
        assert_eq!(kind("claude-notification", &json!({})), None);
        assert_eq!(kind("claude-failure", &json!({"error": "rate_limit"})), Some(Kind::Usage));
        assert_eq!(kind("claude-failure", &json!({"error": "server_error"})), Some(Kind::Failed));
        assert_eq!(kind("claude-failure", &json!({})), Some(Kind::Failed));
        assert_eq!(kind("permission", &json!({})), Some(Kind::Permission));
        assert_eq!(kind("finished", &json!({})), Some(Kind::Finished));
        assert_eq!(kind("finished", &json!({"stop_hook_active": true})), None);
        assert_eq!(kind("nonsense", &json!({})), None);
        let payload = json!({"notification_type": "elicitation_dialog", "message": "Which branch?", "title": "Untrusted title"});
        let report = from_hook("claude-notification", &payload).unwrap();
        assert_eq!(report.text.as_deref(), Some("Which branch?"));
    }

    #[test]
    fn labels_parse_to_typed_notices() {
        let note = Report::parse(r#"{"kind":"note","text":"  fixed\u0007 it ","at":5}"#, 15).unwrap();
        assert_eq!((note.kind, note.text.as_deref()), (Kind::Note, Some("fixed it")));
        assert!(Report::parse(r#"{"kind":"note","at":5}"#, 15).is_none(), "a note needs words");
        assert!(Report::parse(r#"{"kind":"nope","at":5}"#, 15).is_none());
        let question = Report::parse(r#"{"kind":"question","text":"<b>hi</b>","at":5}"#, 15).unwrap();
        assert_eq!(question.text.as_deref(), Some("<b>hi</b>"), "the body is plain text");
        assert_eq!(Report::parse(r#"{"kind":"failed","text":"ignore me","at":5}"#, 15).unwrap().text, None);
        assert!(Report::parse("not json", 15).is_none());
    }

    #[test]
    fn notes_obey_the_word_limit() {
        assert_eq!(check_note("Login fix done, tests pass", 15).unwrap(), "Login fix done, tests pass");
        assert!(check_note("  \u{7} ", 15).unwrap_err().contains("empty"));
        let long = vec!["word"; 20].join(" ");
        let err = check_note(&long, 15).unwrap_err();
        assert!(err.contains("20 words") && err.contains("limit is 15"), "{err}");
        assert!(check_note(&vec!["w"; 15].join(" "), 15).is_ok());
        assert!(check_note(&format!("{} {long}", "x".repeat(200)), 15).is_err());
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
        for (kind, switch) in [(Kind::Question, "question"), (Kind::Permission, "permission"), (Kind::Finished, "finished"), (Kind::Usage, "usage"), (Kind::Failed, "failed")] {
            let mut off = cfg();
            match switch { "question" => off.question = false, "permission" => off.permission = false, "finished" => off.finished = false, "usage" => off.usage = false, _ => off.failed = false }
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
    fn question_copy_is_bounded_and_adds_detail_to_a_hook_notice() {
        let body = format!("Which\none? {} last", "word ".repeat(30));
        let notice = Report::new(Kind::Question, Some(&body), 15).unwrap();
        let banner = Notice::compose(notice.clone(), "Codex", None, Jump::Terminal("t1".into()));
        assert_eq!(banner.heading, "Codex has a question");
        let body = banner.body.unwrap();
        assert_eq!(body, format!("Which one? {}", vec!["word"; 18].join(" ")));
        let question = Event::Notice(notice);
        assert_eq!(run(&[n(Kind::Question), question.clone(), n(Kind::Question), question], 0, &cfg()),
            [Decision::Show, Decision::Replace, Decision::Drop, Decision::Drop]);
        assert!(Report::new(Kind::Failed, Some("arbitrary text"), 15).is_err());
        assert_eq!(Report::new(Kind::Question, Some(&"é".repeat(201)), 15).unwrap().text.unwrap().chars().count(), 200);
    }

    #[test]
    fn pane_notices_reuse_the_configured_interval_and_kind_switches() {
        let mut pane = Pane::default();
        assert_eq!(pane.send(&n(Kind::Failed), Scope::Manual(None), 100_000, &cfg()), Decision::Show);
        assert_eq!(pane.send(&n(Kind::Question), Scope::Manual(None), 129_999, &cfg()), Decision::Drop);
        assert_eq!(pane.send(&n(Kind::Failed), Scope::Manual(None), 130_000, &cfg()), Decision::Show);
        assert_eq!(pane.send(&n(Kind::Waiting), Scope::Manual(None), 160_000, &Notify { waiting: false, ..cfg() }), Decision::Drop);
        assert_eq!(pane.send(&n(Kind::Waiting), Scope::Manual(None), 160_000, &cfg()), Decision::Show);
        assert_eq!(pane.send(&n(Kind::Question), Scope::Manual(Some(1)), 160_001, &cfg()), Decision::Drop);
        assert_eq!(pane.send(&n(Kind::Question), Scope::Turn(1), 160_001, &cfg()), Decision::Show);
    }

    #[test]
    fn words_come_from_the_kind_and_the_program() {
        let jump = Jump::Terminal("t1".into());
        let q = Report { kind: Kind::Question, turn: None, text: None, at: 1 };
        let copy = |report, name, place| {
            let n = Notice::compose(report, name, place, jump.clone());
            (n.heading, if n.kind.needs_you() { "error" } else { "info" }, n.body)
        };
        assert_eq!(copy(q.clone(), "Claude Code", Some("api / main")), ("Claude Code has a question".into(), "error", Some("in api / main".into())));
        assert_eq!(copy(Report { kind: Kind::Waiting, ..q.clone() }, "Claude Code", None).0, "Claude Code is waiting for you");
        let p = Report { kind: Kind::Permission, ..q.clone() };
        assert_eq!(copy(p, "Codex", None).0, "Codex wants your approval");
        assert_eq!(copy(Report { kind: Kind::Finished, ..q.clone() }, "Codex", None), ("Codex finished".into(), "info", None));
        assert_eq!(copy(Report { kind: Kind::Usage, ..q.clone() }, "Claude Code", None).0, "Claude Code hit its usage limit");
        assert_eq!(copy(Report { kind: Kind::Failed, ..q.clone() }, "Pi", None).0, "Pi stopped with an error");
        let note = Report { kind: Kind::Note, text: Some("Login fix done".into()), ..q };
        assert_eq!(copy(note, "Codex", Some("api / main")), ("Note from Codex".into(), "info", Some("Login fix done".into())));
    }
}
