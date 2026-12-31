//! Typed notifications from agents and panes: what the hooks the agent CLIs run report (a
//! question, a permission request, a finished turn, a usage limit, a failure) and what a program
//! sends with `canopy notify`. Both write one `canopy.notice` label on their terminal; a mod pane
//! runs `pane.notify` instead. The window decides once whether it is news and writes the heading
//! from the kind and the sender's name. Sent text is only ever a short plain-text body.

/// The address of a notification that opens the orchestrator instead of a terminal.
pub const CHAT: &str = "chat";

/// Marks the address of a pane that has no terminal: `pane:p3`.
pub const PANE: &str = "pane:";

/// The command a click on the notification for `address` runs.
pub fn jump(address: &str) -> (&'static str, serde_json::Value) {
    if address == CHAT { ("canvas.pane_new", serde_json::json!({"kind": CHAT})) }
    else if let Some(pane) = address.strip_prefix(PANE) { ("pane.focus", serde_json::json!({"pane": pane})) }
    else { ("agent.focus", serde_json::json!({"terminal": address})) }
}

use crate::settings::Notify;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
use std::time::Duration;

pub const LABEL: &str = "canopy.notice";
const PAYLOAD_LIMIT: u64 = 512 * 1024;
const TEXT_LIMIT: usize = 200;
/// What `--kind` and `pane.notify` take. `waiting` is only for hooks.
pub const SENDABLE: &[&str] = &["question", "permission", "finished", "usage", "failed", "note"];
const USAGE: &str = "usage: canopy notify [--kind question|permission|finished|usage|failed|note] [\"<text>\"]";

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
    /// Sent on purpose with words of its own; `canopy notify`'s default.
    Note,
}

impl Kind {
    pub fn parse(word: &str) -> Option<Kind> {
        serde_json::from_value(Value::from(word)).ok().filter(|_| SENDABLE.contains(&word))
    }

    /// Most words this kind's body may have.
    pub fn max_words(self, cfg: &Notify) -> usize {
        match self {
            Kind::Question => cfg.question_max_words,
            Kind::Waiting | Kind::Permission | Kind::Finished | Kind::Usage | Kind::Failed | Kind::Note => cfg.max_words,
        }
    }
}

/// One event as a hook or `canopy notify` wrote it into the label.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Milliseconds since the epoch; makes two identical events distinct labels.
    pub at: u64,
    /// Sent on purpose, not by a hook: heard from helpers too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sent: bool,
}

/// Plain text on one line: control characters out, single spaces, bounded.
pub fn clean(text: &str) -> String {
    let words: Vec<String> = text.split_whitespace().map(|w| w.chars().filter(|c| !c.is_control()).collect()).filter(|w: &String| !w.is_empty()).collect();
    words.join(" ").chars().take(TEXT_LIMIT).collect::<String>().trim_end().to_owned()
}

/// `text` cut to `max` words, for words nobody can be asked to shorten (a hook's, a label's).
pub fn shorten(text: &str, max: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= max { text.to_owned() } else { format!("{}…", words[..max].join(" ")) }
}

impl Notice {
    /// Parses a label value; a malformed one is no notice. Text is cleaned; a note needs it.
    pub fn parse(label: &str) -> Option<Notice> {
        let mut notice: Notice = serde_json::from_str(label).ok()?;
        notice.text = notice.text.as_deref().map(clean).filter(|t| !t.is_empty());
        if notice.kind == Kind::Note { notice.text.as_ref()?; }
        Some(notice)
    }
}

/// What a hook's stdin says, as a kind. `event` is the argument of `canopy hook notify`.
/// None: nothing to tell the person (an informational notification, an unknown event).
pub fn from_hook(event: &str, payload: &Value) -> Option<Kind> {
    match event {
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
    }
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
    let Some(kind) = from_hook(event, &payload) else { return };
    // Only a question has words worth showing: Claude Code's `elicitation_dialog` says what it asks.
    let text = payload["message"].as_str().filter(|_| kind == Kind::Question).map(clean);
    let _ = write(&terminal, &Notice { kind, turn: None, text, at: now_ms(), sent: false });
}

/// The body to send, or why it is refused, in words the sender can act on. Only a note needs one.
pub fn check(kind: Kind, text: &str, cfg: &Notify) -> Result<Option<String>, String> {
    let text = clean(text);
    if text.is_empty() {
        return if kind == Kind::Note { Err("canopy notify: the note is empty".into()) } else { Ok(None) };
    }
    let (words, max) = (text.split_whitespace().count(), kind.max_words(cfg));
    if words > max {
        return Err(format!("canopy notify: {words} words; the limit is {max}. Shorten it. Notify for a finished task or being blocked on the person, never progress."));
    }
    Ok(Some(text))
}

/// The kind and the words of `canopy notify`'s arguments.
fn parse_args(args: &[String]) -> Result<(Kind, String), String> {
    let mut words = args.to_vec();
    let mut kind = Kind::Note;
    if let Some(i) = words.iter().position(|w| w == "--kind") {
        kind = words.get(i + 1).and_then(|w| Kind::parse(w)).ok_or(USAGE)?;
        words.drain(i..=i + 1);
    }
    Ok((kind, words.join(" ")))
}

/// `canopy notify [--kind <kind>] "<text>"`; the process exit code.
pub fn cli(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") { println!("{USAGE}"); return 0; }
    let cfg = crate::settings::load_person().map_or_else(|_| Notify::default(), |p| Notify::of(&p));
    let notice = match parse_args(args).and_then(|(kind, text)| Ok(Notice { kind, turn: None, text: check(kind, &text, &cfg)?, at: now_ms(), sent: true })) {
        Ok(notice) => notice,
        Err(message) => { eprintln!("{message}"); return 2; }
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
    // Servers may read the body as markup, and it can hold an agent's words.
    let body = &body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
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
        Kind::Question | Kind::Waiting => cfg.templated && cfg.question,
        Kind::Permission => cfg.templated && cfg.permission,
        Kind::Finished => cfg.templated && cfg.finished,
        Kind::Usage => cfg.templated && cfg.usage,
        Kind::Failed => cfg.templated && cfg.failed,
    }
}

/// Where no agent turn ever ends an event (turn 0: a shell, a mod pane), what was sent stands
/// only until the interval passes.
fn turnless(event: &Event, turn: u64) -> bool {
    turn == 0 && matches!(event, Event::Notice(n) if n.sent)
}

/// One notification per terminal per turn and event: a typed notice replaces the generic alert,
/// a note replaces the templated "finished" (either order), a repeat is dropped, and a pane is
/// not notified again within `min_interval` unless the new one replaces the old. `turn`: the
/// terminal's current core turn; `now`: ms. Pure: the caller records a Show or Replace with
/// `record`.
pub fn decide(prior: &Pane, event: &Event, turn: u64, now: u64, cfg: &Notify) -> Decision {
    let over = turnless(event, turn) && prior.last_ms.is_none_or(|t| now.saturating_sub(t) >= cfg.min_interval_ms);
    let shown: &[Shown] = if prior.turn == turn && !over { &prior.shown } else { &[] };
    let generic_only = |s: &Shown| matches!(s, Shown::Generic);
    let decision = match event {
        Event::Generic { .. } => {
            // Any notification for this turn already says it; the generic one is only a fallback.
            if shown.is_empty() { Decision::Show } else { Decision::Drop }
        }
        Event::Notice(n) => {
            if !enabled(n.kind, cfg) { return Decision::Drop; }
            // The same words again, or none where this kind was already said.
            if shown.iter().any(|s| matches!(s, Shown::Notice(k, t) if *k == n.kind && (n.text.is_none() || *t == n.text))) {
                Decision::Drop
            } else if n.kind == Kind::Finished && shown.iter().any(|s| matches!(s, Shown::Notice(Kind::Note, _))) {
                // The agent's own words already told the person.
                Decision::Drop
            } else if shown.iter().any(|s| matches!(s, Shown::Notice(Kind::Usage | Kind::Failed | Kind::Question | Kind::Waiting | Kind::Permission, _))) && n.kind == Kind::Finished {
                // A turn that stopped for a reason does not also "finish".
                Decision::Drop
            } else if shown.iter().any(|s| matches!(s, Shown::Notice(k, None) if *k == n.kind)) {
                // The same event, now with words.
                Decision::Replace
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
    let soon = !needs_you && prior.last_ms.is_some_and(|t| now.saturating_sub(t) < cfg.min_interval_ms);
    match decision {
        Decision::Show if soon => Decision::Drop,
        Decision::Show | Decision::Replace | Decision::Drop => decision,
    }
}

impl Pane {
    /// Remembers what `decide` allowed.
    pub fn record(&mut self, event: &Event, decision: Decision, turn: u64, now: u64) {
        if decision == Decision::Drop { return; }
        if self.turn != turn || turnless(event, turn) { self.turn = turn; self.shown.clear(); }
        let item = match event {
            Event::Generic { .. } => Shown::Generic,
            Event::Notice(n) => Shown::Notice(n.kind, n.text.clone()),
        };
        if decision == Decision::Replace {
            let note_over_finished = matches!(item, Shown::Notice(Kind::Note, _));
            self.shown.retain(|s| match s {
                Shown::Generic => false,
                Shown::Notice(Kind::Finished, _) => !note_over_finished,
                Shown::Notice(..) => true,
            });
        }
        self.shown.push(item);
        self.last_ms = Some(now);
    }
}

/// How the person sees it: the heading, the level (`error` needs them, `info` does not), and the
/// body: what was sent, else where. `name`: the sender's display name; `place`: where it is.
pub fn copy(notice: &Notice, name: &str, place: Option<&str>) -> (String, &'static str, Option<String>) {
    let (title, level) = match notice.kind {
        Kind::Question => (format!("{name} has a question"), "error"),
        Kind::Waiting => (format!("{name} is waiting for you"), "error"),
        Kind::Permission => (format!("{name} wants your approval"), "error"),
        Kind::Finished => (format!("{name} finished"), "info"),
        Kind::Usage => (format!("{name} hit its usage limit"), "error"),
        Kind::Failed => (format!("{name} stopped with an error"), "error"),
        Kind::Note => (format!("{name} has a note"), "info"),
    };
    let body = notice.text.clone().or_else(|| place.map(|p| format!("in {p}")));
    (title, level, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Notify { Notify { min_interval_ms: 30_000, ..Notify::default() } }
    fn n(kind: Kind) -> Event { Event::Notice(Notice { kind, turn: None, text: (kind == Kind::Note).then(|| "done".into()), at: 1, sent: false }) }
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
        assert_eq!(from_hook("claude-notification", &note("permission_prompt")), Some(Kind::Permission));
        assert_eq!(from_hook("claude-notification", &note("idle_prompt")), Some(Kind::Waiting));
        assert_eq!(from_hook("claude-notification", &note("elicitation_dialog")), Some(Kind::Question));
        assert_eq!(from_hook("claude-notification", &note("auth_success")), None);
        assert_eq!(from_hook("claude-notification", &json!({})), None);
        assert_eq!(from_hook("claude-failure", &json!({"error": "rate_limit"})), Some(Kind::Usage));
        assert_eq!(from_hook("claude-failure", &json!({"error": "server_error"})), Some(Kind::Failed));
        assert_eq!(from_hook("claude-failure", &json!({})), Some(Kind::Failed));
        assert_eq!(from_hook("permission", &json!({})), Some(Kind::Permission));
        assert_eq!(from_hook("finished", &json!({})), Some(Kind::Finished));
        assert_eq!(from_hook("finished", &json!({"stop_hook_active": true})), None);
        assert_eq!(from_hook("nonsense", &json!({})), None);
    }

    #[test]
    fn labels_parse_to_typed_notices() {
        let note = Notice::parse(r#"{"kind":"note","text":"  fixed\u0007 it ","at":5}"#).unwrap();
        assert_eq!((note.kind, note.text.as_deref()), (Kind::Note, Some("fixed it")));
        assert!(Notice::parse(r#"{"kind":"note","at":5}"#).is_none(), "a note needs words");
        assert!(Notice::parse(r#"{"kind":"nope","at":5}"#).is_none());
        let question = Notice::parse(r#"{"kind":"question","text":"<b>hi</b>","at":5}"#).unwrap();
        assert_eq!(question.text.as_deref(), Some("<b>hi</b>"), "kept as plain text");
        assert_eq!(clean("two\nlines\u{7}  here"), "two lines here");
        assert_eq!(shorten("a b c", 2), "a b…");
        assert!(Notice::parse("not json").is_none());
    }

    #[test]
    fn sent_text_obeys_its_kinds_word_limit() {
        let words = |n: usize| vec!["w"; n].join(" ");
        assert_eq!(check(Kind::Note, "Login fix done, tests pass", &cfg()).unwrap().as_deref(), Some("Login fix done, tests pass"));
        assert!(check(Kind::Note, "  \u{7} ", &cfg()).unwrap_err().contains("empty"));
        assert_eq!(check(Kind::Failed, "", &cfg()), Ok(None), "only a note needs words");
        let err = check(Kind::Note, &words(20), &cfg()).unwrap_err();
        assert!(err.contains("20 words") && err.contains("limit is 15"), "{err}");
        assert!(check(Kind::Question, &words(20), &cfg()).is_ok());
        assert!(check(Kind::Question, &words(21), &cfg()).unwrap_err().contains("limit is 20"));
    }

    #[test]
    fn arguments_pick_the_kind() {
        let parse = |args: &[&str]| parse_args(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&["Tests", "pass"]), Ok((Kind::Note, "Tests pass".into())));
        assert_eq!(parse(&["--kind", "failed"]), Ok((Kind::Failed, "".into())));
        assert_eq!(parse(&["Which db?", "--kind", "question"]), Ok((Kind::Question, "Which db?".into())));
        for bad in [&["--kind"][..], &["--kind", "waiting"], &["--kind", "nope"]] { assert!(parse(bad).is_err(), "{bad:?}"); }
    }

    #[test]
    fn words_replace_a_bare_notice_and_never_repeat_it() {
        let worded = Event::Notice(Notice { kind: Kind::Finished, turn: None, text: Some("Tests pass".into()), at: 2, sent: true });
        assert_eq!(run(&[n(Kind::Finished), worded.clone()], 0, &cfg()), [Decision::Show, Decision::Replace]);
        assert_eq!(run(&[worded, n(Kind::Finished)], 0, &cfg()), [Decision::Show, Decision::Drop]);
    }

    #[test]
    fn a_turnless_sender_is_heard_again_after_the_interval() {
        let e = Event::Notice(Notice { kind: Kind::Failed, turn: None, text: None, at: 1, sent: true });
        let mut pane = Pane::default();
        assert_eq!(decide(&pane, &e, 0, 100_000, &cfg()), Decision::Show);
        pane.record(&e, Decision::Show, 0, 100_000);
        assert_eq!(decide(&pane, &e, 0, 101_000, &cfg()), Decision::Drop);
        assert_eq!(decide(&pane, &e, 0, 130_000, &cfg()), Decision::Show);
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
    fn words_come_from_the_kind_and_the_program() {
        let q = Notice { kind: Kind::Question, turn: None, text: None, at: 1, sent: false };
        assert_eq!(copy(&q, "Claude Code", Some("api / main")), ("Claude Code has a question".into(), "error", Some("in api / main".into())));
        assert_eq!(copy(&Notice { kind: Kind::Waiting, ..q.clone() }, "Claude Code", None).0, "Claude Code is waiting for you");
        let p = Notice { kind: Kind::Permission, ..q.clone() };
        assert_eq!(copy(&p, "Codex", None).0, "Codex wants your approval");
        assert_eq!(copy(&Notice { kind: Kind::Finished, ..q.clone() }, "Codex", None), ("Codex finished".into(), "info", None));
        assert_eq!(copy(&Notice { kind: Kind::Usage, ..q.clone() }, "Claude Code", None).0, "Claude Code hit its usage limit");
        assert_eq!(copy(&Notice { kind: Kind::Failed, ..q.clone() }, "Pi", None).0, "Pi stopped with an error");
        let note = Notice { kind: Kind::Note, text: Some("Login fix done".into()), ..q };
        assert_eq!(copy(&note, "Codex", Some("api / main")), ("Codex has a note".into(), "info", Some("Login fix done".into())));
        let asked = Notice { kind: Kind::Question, ..note };
        assert_eq!(copy(&asked, "Codex", Some("api / main")).2.as_deref(), Some("Login fix done"), "sent text is the body");
    }
}
