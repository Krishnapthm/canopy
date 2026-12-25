//! Tidy and review: event-driven, no timers. The chat (#168) asks `tidy_due` at the first
//! session of a day and after a thread ends, sends `tidy_prompt` to the brain, and hands the
//! reply to `apply_proposals`. This module never calls a model.

use super::{Card, MemoryError, NoteKind, NoteTopic, ProjectSlug, Res, Store, Target, day, redact, one_line};
use crate::settings::ReviewMode;
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

/// One change the tidy proposes, as the brain replies with it (`{"op":"ADD",...}`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "UPPERCASE")]
pub enum Proposal {
    /// A new line on a card, or a new note (or a new line in an existing one).
    Add { file: String, text: String },
    /// Replace the line containing `old`.
    Update { file: String, old: String, text: String },
    /// Move the line containing `old` under `## History`; for a note, mark it superseded (`by` another note).
    Supersede { file: String, old: String, #[serde(default)] by: Option<String> },
    Noop,
}

impl Proposal {
    /// An empty `old` would match every line, so it would change the first one.
    fn names_no_line(&self) -> bool {
        matches!(self, Proposal::Update { old, .. } | Proposal::Supersede { old, .. } if old.trim().is_empty())
    }
}

/// The proposals in a brain's reply: the first JSON array in it (models wrap it in prose or fences).
pub fn parse_proposals(reply: &str) -> Result<Vec<Proposal>, String> {
    let (Some(a), Some(b)) = (reply.find('['), reply.rfind(']')) else { return Err("the tidy reply has no JSON list of proposals".into()) };
    if b < a { return Err("the tidy reply has no JSON list of proposals".into()); }
    serde_json::from_str(&reply[a..=b]).map_err(|e| format!("the tidy reply is not a list of ADD/UPDATE/SUPERSEDE/NOOP proposals: {e}"))
}

/// A proposal waiting in `review.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewItem { pub proposal: Proposal, pub source: String, pub date: String }

impl ReviewItem {
    fn render(&self) -> String {
        let (op, file, old, by, text) = match &self.proposal {
            Proposal::Add { file, text } => ("ADD", file.as_str(), None, None, text.as_str()),
            Proposal::Update { file, old, text } => ("UPDATE", file.as_str(), Some(old.as_str()), None, text.as_str()),
            Proposal::Supersede { file, old, by } => ("SUPERSEDE", file.as_str(), Some(old.as_str()), by.as_deref(), ""),
            Proposal::Noop => ("NOOP", "", None, None, ""),
        };
        let mut s = format!("### {op} {file}\nsource: {}\ndate: {}\n", self.source, self.date);
        if let Some(old) = old { s.push_str(&format!("old: {}\n", one_line(old))); }
        if let Some(by) = by { s.push_str(&format!("by: {by}\n")); }
        for l in text.lines() { s.push_str(&format!("> {l}\n")); }
        s
    }

    fn parse(block: &str) -> Option<ReviewItem> {
        let mut lines = block.lines();
        let head = lines.next()?.strip_prefix("### ")?;
        let (op, file) = head.split_once(' ').unwrap_or((head, ""));
        let (mut source, mut date, mut old, mut by, mut text) = (String::new(), String::new(), String::new(), None, vec![]);
        for l in lines {
            if let Some(t) = l.strip_prefix("> ").or_else(|| (l == ">").then_some("")) { text.push(t); }
            else if let Some(v) = l.strip_prefix("source: ") { source = v.into() }
            else if let Some(v) = l.strip_prefix("date: ") { date = v.into() }
            else if let Some(v) = l.strip_prefix("old: ") { old = v.into() }
            else if let Some(v) = l.strip_prefix("by: ") { by = Some(v.to_owned()) }
        }
        let (file, text) = (file.to_owned(), text.join("\n"));
        let proposal = match op {
            "ADD" => Proposal::Add { file, text },
            "UPDATE" => Proposal::Update { file, old, text },
            "SUPERSEDE" => Proposal::Supersede { file, old, by },
            _ => return None,
        };
        (!proposal.names_no_line()).then_some(ReviewItem { proposal, source, date })
    }

    /// One line for lists and logs.
    pub fn summary(&self) -> String {
        match &self.proposal {
            Proposal::Add { file, text } => format!("ADD {file}: {}", one_line(text)),
            Proposal::Update { file, old, text } => format!("UPDATE {file}: {} -> {}", one_line(old), one_line(text)),
            Proposal::Supersede { file, old, .. } => format!("SUPERSEDE {file}: {}", one_line(old)),
            Proposal::Noop => "NOOP".into(),
        }
    }
}

/// What `apply_proposals` did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub applied: Vec<String>,
    pub queued: Vec<String>,
    /// Proposals that were not used, each with the reason (forgotten, bad file, refused).
    pub dropped: Vec<String>,
}

/// Cleans a proposal: redacted text, a file that is a real target. Err says why it cannot be used.
fn check(store: &Store, p: Proposal) -> Res<Proposal> {
    let p = match p {
        Proposal::Add { file, text } => Proposal::Add { file, text: redact(text.trim()) },
        Proposal::Update { file, old, text } => Proposal::Update { file, old, text: redact(text.trim()) },
        s @ (Proposal::Supersede { .. } | Proposal::Noop) => s,
    };
    let (file, text) = match &p {
        Proposal::Add { file, text } | Proposal::Update { file, text, .. } => (Some(file), Some(text)),
        Proposal::Supersede { file, .. } => (Some(file), None),
        Proposal::Noop => (None, None),
    };
    if let Some(f) = file { Target::parse(f)?; }
    if p.names_no_line() { return Err(MemoryError::Invalid("a proposal with an empty `old`".into())); }
    if let Some(t) = text {
        if t.is_empty() { return Err(MemoryError::Invalid("an empty proposal".into())); }
        if store.is_forgotten(t) { return Err(MemoryError::Forgotten); }
    }
    Ok(p)
}

impl Store {
    /// Makes one proposal true on disk. Caps, tombstones and redaction apply as for any write.
    pub fn apply_one(&self, p: &Proposal, source: &str, now: NaiveDateTime) -> Res<()> {
        match p {
            Proposal::Noop => Ok(()),
            Proposal::Add { file, text } => match Target::parse(file)? {
                Target::Card(card) => self.remember(match &card { Card::Profile => None, Card::Project(s) => Some(s) }, text).map(|_| ()),
                Target::Note(topic) => self.add_note(&topic, NoteKind::Fact, source, text, now),
            },
            Proposal::Update { file, old, text } => match Target::parse(file)? {
                Target::Card(card) => self.update_line(&card, old, text).map(|_| ()),
                Target::Note(topic) => self.update_note_line(&topic, old, text, now),
            },
            Proposal::Supersede { file, old, by } => match Target::parse(file)? {
                Target::Card(card) => self.supersede_line(&card, old, now).map(|_| ()),
                Target::Note(topic) => self.supersede_note(&topic, by.as_deref().map(NoteTopic::parse).transpose()?, now),
            },
        }
    }

    pub fn review_items(&self) -> Vec<ReviewItem> {
        self.read(&self.review_path()).split("\n### ").enumerate()
            .filter_map(|(i, b)| ReviewItem::parse(&if i == 0 { b.trim_start().to_owned() } else { format!("### {b}") })).collect()
    }

    fn write_review(&self, items: &[ReviewItem]) -> Res<()> {
        let mut out = String::from("# Review\n\nProposed memory changes. `canopy memory review accept <n>` applies one, `reject <n>` drops it.\n\n");
        for i in items { out.push_str(&i.render()); out.push('\n'); }
        self.write(&self.review_path(), &out)
    }

    /// Adds proposals to the review list (never twice). Returns how many were new.
    pub fn queue(&self, new: Vec<ReviewItem>) -> Res<usize> {
        let mut items = self.review_items();
        let before = items.len();
        for n in new { if !items.contains(&n) { items.push(n); } }
        if items.len() != before { self.write_review(&items)?; }
        Ok(items.len() - before)
    }

    /// Accepts item `n` (1-based): applies it, then removes it. A refused apply leaves it listed.
    pub fn review_accept(&self, n: usize, now: NaiveDateTime) -> Res<String> {
        let mut items = self.review_items();
        let item = n.checked_sub(1).and_then(|i| items.get(i)).cloned().ok_or_else(|| MemoryError::Invalid(format!("no review item {n}")))?;
        self.apply_one(&item.proposal, &item.source, now)?;
        items.remove(n - 1);
        self.write_review(&items)?;
        Ok(item.summary())
    }

    pub fn review_reject(&self, n: usize) -> Res<String> {
        let mut items = self.review_items();
        if n == 0 || n > items.len() { return Err(MemoryError::Invalid(format!("no review item {n}"))); }
        let item = items.remove(n - 1);
        self.write_review(&items)?;
        Ok(item.summary())
    }

    /// The orchestrator promotes a helper's scratch file: it becomes an ADD proposal for a note in
    /// the review list, in every review mode. `rel` is `scratch/<helper>/<file>`.
    pub fn promote(&self, rel: &str, now: NaiveDateTime) -> Res<String> {
        let path = self.safe_path(rel)?;
        let parts: Vec<&str> = rel.split('/').collect();
        let [ "scratch", helper, file ] = parts[..] else { return Err(MemoryError::Invalid("promote takes a file in scratch/<helper>/".into())) };
        let text = redact(self.read(&path).trim());
        if text.is_empty() { return Err(MemoryError::Invalid(format!("{rel} is empty or missing"))); }
        let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
        let topic = NoteTopic::parse(&stem.to_lowercase().replace([' ', '.'], "-"))?;
        if self.is_forgotten(&text) { return Err(MemoryError::Forgotten); }
        let item = ReviewItem { proposal: Proposal::Add { file: format!("notes/{topic}.md"), text }, source: format!("promote:{helper}"), date: day(now) };
        self.queue(vec![item])?;
        Ok(format!("notes/{topic}.md"))
    }

    // ---- when to tidy ----------------------------------------------------------------

    fn state_path(&self) -> std::path::PathBuf { self.root().join(".tidy.json") }
    fn state(&self) -> (Option<String>, bool) {
        let v: serde_json::Value = serde_json::from_str(&self.read(&self.state_path())).unwrap_or_default();
        (v["last_day"].as_str().map(str::to_owned), v["thread_ended"].as_bool().unwrap_or(false))
    }
    fn set_state(&self, last_day: Option<&str>, thread_ended: bool) -> Res<()> {
        self.write(&self.state_path(), &serde_json::json!({"last_day": last_day, "thread_ended": thread_ended}).to_string())
    }

    /// A thread ended: the next `tidy_due` is true.
    pub fn note_thread_end(&self) -> Res<()> { self.set_state(self.state().0.as_deref(), true) }

    /// True at the first session of a new day or after a thread ends, when there is anything to tidy
    /// (a card, a note or a journal besides the profile).
    pub fn tidy_due(&self, now: NaiveDateTime) -> bool {
        let (last, ended) = self.state();
        let has_content = ["projects", "notes", "journal"].iter().any(|d| std::fs::read_dir(self.root().join(d)).is_ok_and(|mut e| e.next().is_some()));
        has_content && (ended || last.as_deref() != Some(day(now).as_str()))
    }

    /// The tidy ran (or was skipped on purpose): not due again until tomorrow or the next thread end.
    pub fn tidy_done(&self, now: NaiveDateTime) -> Res<()> { self.set_state(Some(&day(now)), false) }

    /// The instruction for the brain: the memory as it is, and the JSON reply to give.
    pub fn tidy_prompt(&self, now: NaiveDateTime, project: Option<&ProjectSlug>) -> String {
        const SHOWN: usize = 24_000;
        let mut files = String::new();
        let mut shown: Vec<String> = vec!["profile.md".into()];
        shown.extend(self.list().into_iter().map(|(r, _)| r).filter(|r| r.starts_with("projects/") || r.starts_with("notes/")));
        for rel in shown {
            let text = self.read(&self.root().join(&rel));
            if text.trim().is_empty() { continue; }
            let block = format!("=== {rel} ===\n{}\n\n", text.trim_end());
            if files.len() + block.len() > SHOWN { files.push_str("(more files not shown; the next tidy sees them)\n"); break; }
            files.push_str(&block);
        }
        let focus = project.map_or(String::new(), |p| format!("The active project is {p}; prefer its card.\n"));
        format!("Tidy the person's memory ({}). Memory files follow. {focus}\
Do these, and nothing else:\n\
- link related notes (mention the other note's name in a line);\n\
- merge duplicate lines or notes into one;\n\
- supersede lines that are outdated or contradicted (SUPERSEDE moves them under History, it never deletes).\n\
Never add secrets, ID numbers or account numbers, and never re-add something that was forgotten. Keep profile.md and project cards short.\n\
Reply with only a JSON list of proposals, each one of:\n\
{{\"op\":\"ADD\",\"file\":\"notes/x.md\",\"text\":\"...\"}}\n\
{{\"op\":\"UPDATE\",\"file\":\"projects/p.md\",\"old\":\"part of the old line\",\"text\":\"the new line\"}}\n\
{{\"op\":\"SUPERSEDE\",\"file\":\"notes/x.md\",\"old\":\"part of the line\",\"by\":\"other-note\"}}\n\
{{\"op\":\"NOOP\"}}\n\
Files are profile.md, projects/<name>.md and notes/<name>.md. Reply [{{\"op\":\"NOOP\"}}] when nothing needs doing.\n\n{files}", day(now))
    }
}

/// Handles a tidy reply. `ask` queues proposals in `review.md`, `auto` applies them and logs each in
/// `tidy-log.md`, `off` drops them all. Proposals that match a tombstone, name a file that is not a
/// target, or are refused by a cap are dropped with the reason.
pub fn apply_proposals(store: &Store, json: &str, review: ReviewMode, source: &str, now: NaiveDateTime) -> Result<Applied, String> {
    let proposals = parse_proposals(json)?;
    let mut out = Applied::default();
    let mut queue = vec![];
    for p in proposals {
        if p == Proposal::Noop { continue; }
        if review == ReviewMode::Off { out.dropped.push("memory.review is off".into()); continue; }
        let p = match check(store, p.clone()) {
            Ok(p) => p,
            Err(e) => { out.dropped.push(format!("{}: {e}", ReviewItem { proposal: p, source: String::new(), date: String::new() }.summary())); continue; }
        };
        let item = ReviewItem { proposal: p, source: source.into(), date: day(now) };
        match review {
            ReviewMode::Ask => queue.push(item),
            ReviewMode::Auto => match store.apply_one(&item.proposal, source, now) {
                Ok(()) => {
                    let log = store.read(&store.root().join("tidy-log.md"));
                    let _ = store.write(&store.root().join("tidy-log.md"), &format!("{log}- {} {} ({source})\n", day(now), item.summary()));
                    out.applied.push(item.summary());
                }
                Err(e) => out.dropped.push(format!("{}: {e}", item.summary())),
            },
            ReviewMode::Off => {}
        }
    }
    out.queued = queue.iter().map(ReviewItem::summary).collect();
    store.queue(queue).map_err(|e| e.to_string())?;
    Ok(out)
}
