//! Memory: plain files the orchestrator and its helpers share, under `<app home>/memory/`.
//! Files are the truth: every read goes to disk, so an edit in any editor applies on the
//! next read. This file holds the store (layout, caps, redaction, tombstones, cards, notes,
//! journal); `boot` builds the L0 packet, `search` the L1 lookup, `tidy` the event-driven
//! cleanup, `cli` the `canopy memory` verbs. docs/site/content/memory.md explains it for people.
//!
//! Token estimate: characters / 4, rounded up. No tokenizer, one rule everywhere.

mod boot;
mod cli;
mod search;
mod tidy;

pub use boot::scaled_budget;
pub use boot::tokens;
pub use cli::{boot_note, chat_boot, cli, run_as_orchestrator, run_as_person};
#[allow(unused_imports)]
pub use search::Hit;
#[allow(unused_imports)]
pub use tidy::{Applied, Proposal, ReviewItem, apply_proposals, parse_proposals};

use chrono::{Local, NaiveDate, NaiveDateTime};
use std::path::{Path, PathBuf};

/// Why a memory write did not happen. Shown to the person as a toast or a CLI error.
#[derive(Debug, PartialEq, Eq)]
pub enum MemoryError {
    /// The file would pass its cap: condense first.
    OverCap { file: String, len: usize, cap: usize },
    /// The text matches a forgotten fact.
    Forgotten,
    /// A name, path or argument that is not allowed, with the reason.
    Invalid(String),
    Io(String),
}

impl std::fmt::Display for MemoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MemoryError::OverCap { file, len, cap } => write!(f, "{file} would be {len} characters, over its {cap} cap: condense first (merge or supersede lines), then save again"),
            MemoryError::Forgotten => write!(f, "that matches a fact you asked Canopy to forget, so it was not saved"),
            MemoryError::Invalid(why) => write!(f, "{why}"),
            MemoryError::Io(why) => write!(f, "memory: {why}"),
        }
    }
}

impl From<std::io::Error> for MemoryError {
    fn from(e: std::io::Error) -> Self { MemoryError::Io(e.to_string()) }
}

type Res<T> = Result<T, MemoryError>;

macro_rules! name_type {
    ($(#[$doc:meta])* $name:ident, $what:literal) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);
        impl $name {
            /// Lowercased and checked: letters, digits, `-` and `_`, 1 to 64 long.
            pub fn parse(s: &str) -> Res<Self> {
                let s = s.trim().to_lowercase();
                if crate::thread::valid_slug(&s) { Ok(Self(s)) } else { Err(MemoryError::Invalid(format!("{:?} is not a valid {}: use lowercase letters, digits, - and _ (1 to 64)", s, $what))) }
            }
            pub fn as_str(&self) -> &str { &self.0 }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.0) }
        }
    };
}
use crate::thread::ProjectSlug;
name_type!(
    /// A note's name (`notes/<topic>.md`).
    NoteTopic, "note topic");

/// A helper terminal's id: the name of its scratch folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelperId(String);
impl HelperId {
    pub fn parse(s: &str) -> Res<Self> {
        if crate::caller::valid_id(s) { Ok(Self(s.to_owned())) } else { Err(MemoryError::Invalid(format!("{s:?} is not a terminal id"))) }
    }
    pub fn as_str(&self) -> &str { &self.0 }
}

/// The two always-shaped files: the profile and one project card. Both are a list of lines
/// above an optional `## History` section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Card {
    Profile,
    Project(ProjectSlug),
}

/// Where a proposal or an edit lands, parsed once from a path like `notes/x.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Card(Card),
    Note(NoteTopic),
}

impl Target {
    /// Only `profile.md`, `projects/<slug>.md` and `notes/<topic>.md` are targets.
    pub fn parse(rel: &str) -> Res<Self> {
        let bad = || MemoryError::Invalid(format!("{rel:?} is not a memory file you can change: use profile.md, projects/<name>.md or notes/<name>.md"));
        if rel == "profile.md" { return Ok(Target::Card(Card::Profile)); }
        let (dir, file) = rel.split_once('/').ok_or_else(bad)?;
        let stem = file.strip_suffix(".md").ok_or_else(bad)?;
        match dir {
            "projects" => Ok(Target::Card(Card::Project(ProjectSlug::parse(stem).map_err(MemoryError::Invalid)?))),
            "notes" => Ok(Target::Note(NoteTopic::parse(stem)?)),
            _ => Err(bad()),
        }
    }
}

/// What a note is about (`type` in its frontmatter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind { Fact, Decision, Reference }

impl NoteKind {
    fn name(self) -> &'static str { match self { NoteKind::Fact => "fact", NoteKind::Decision => "decision", NoteKind::Reference => "reference" } }
    fn parse(s: &str) -> Self { match s { "decision" => NoteKind::Decision, "reference" => NoteKind::Reference, _ => NoteKind::Fact } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteStatus { Active, Superseded }

/// A note: frontmatter and body. `source` says who wrote it (`user`, `tidy`, `promote:<helper>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub kind: NoteKind,
    pub created: String,
    pub updated: String,
    pub source: String,
    pub status: NoteStatus,
    pub superseded_by: Option<NoteTopic>,
    pub body: String,
}

impl Note {
    pub fn render(&self) -> String {
        format!("---\ntype: {}\ncreated: {}\nupdated: {}\nsource: {}\nstatus: {}\nsuperseded_by: {}\n---\n{}\n",
            self.kind.name(), self.created, self.updated, self.source,
            match self.status { NoteStatus::Active => "active", NoteStatus::Superseded => "superseded" },
            self.superseded_by.as_ref().map_or("", NoteTopic::as_str), self.body.trim_end())
    }
    /// Frontmatter is read leniently: a note someone wrote by hand without it is an active fact.
    pub fn parse(text: &str, today: &str) -> Note {
        let mut note = Note { kind: NoteKind::Fact, created: today.into(), updated: today.into(), source: "user".into(), status: NoteStatus::Active, superseded_by: None, body: text.trim_end().to_owned() };
        let Some(rest) = text.strip_prefix("---\n") else { return note };
        let Some((front, body)) = rest.split_once("\n---\n").or_else(|| rest.strip_suffix("\n---").map(|f| (f, ""))) else { return note };
        note.body = body.trim_end().to_owned();
        for line in front.lines() {
            let Some((k, v)) = line.split_once(':') else { continue };
            let v = v.trim();
            match k.trim() {
                "type" => note.kind = NoteKind::parse(v),
                "created" => note.created = v.into(),
                "updated" => note.updated = v.into(),
                "source" => note.source = v.into(),
                "status" => note.status = if v == "superseded" { NoteStatus::Superseded } else { NoteStatus::Active },
                "superseded_by" => note.superseded_by = NoteTopic::parse(v).ok(),
                _ => {}
            }
        }
        note
    }
}

/// The lines one file loses when a fact is forgotten.
#[derive(Debug, PartialEq, Eq)]
pub struct Removal {
    pub file: String,
    pub lines: Vec<String>,
    kept: String,
}

/// Character limits that make writes refuse. Built from `[memory]` in config.toml.
#[derive(Clone, Copy, Debug)]
pub struct Limits { pub profile_cap: usize, pub project_cap: usize }

impl Limits {
    pub fn from_person(p: &crate::settings::Person) -> Self {
        Limits { profile_cap: p.memory_profile_cap as usize, project_cap: p.memory_project_cap as usize }
    }
}

pub fn now() -> NaiveDateTime { Local::now().naive_local() }
pub fn day(now: NaiveDateTime) -> String { now.format("%Y-%m-%d").to_string() }

/// The memory folder and its limits. Cheap to build; every method reads the disk.
#[derive(Clone, Debug)]
pub struct Store { root: PathBuf, limits: Limits }

impl Store {
    pub fn new(root: impl Into<PathBuf>, limits: Limits) -> Self { Store { root: root.into(), limits } }

    /// `<app home>/memory`. Tests and experiments move it with `CANOPY_HOME`.
    pub fn default_root() -> PathBuf { crate::mods::app_dir().join("memory") }

    /// The store for this home with the person's limits; None when `[memory] enabled = false`.
    pub fn open() -> Option<Store> {
        let person = crate::settings::read_person();
        person.memory_enabled.then(|| Store::new(Self::default_root(), Limits::from_person(&person)))
    }

    pub fn root(&self) -> &Path { &self.root }
    pub fn profile_path(&self) -> PathBuf { self.root.join("profile.md") }
    pub fn project_path(&self, slug: &ProjectSlug) -> PathBuf { self.root.join("projects").join(format!("{slug}.md")) }
    pub fn note_path(&self, topic: &NoteTopic) -> PathBuf { self.root.join("notes").join(format!("{topic}.md")) }
    pub fn scratch_dir(&self, helper: &HelperId) -> PathBuf { self.root.join("scratch").join(helper.as_str()) }
    pub fn journal_path(&self, date: &str) -> PathBuf { self.root.join("journal").join(format!("{date}.md")) }
    /// Where the chat threads live: the folder `thread::default_root` writes (this module only searches it).
    #[cfg(test)]
    pub fn threads_dir(&self, project: &ProjectSlug) -> PathBuf { self.root.join("threads").join(project.as_str()) }
    pub fn forgotten_path(&self) -> PathBuf { self.root.join("forgotten.md") }
    pub fn review_path(&self) -> PathBuf { self.root.join("review.md") }

    fn card_path(&self, card: &Card) -> PathBuf {
        match card { Card::Profile => self.profile_path(), Card::Project(slug) => self.project_path(slug) }
    }
    fn card_cap(&self, card: &Card) -> usize {
        match card { Card::Profile => self.limits.profile_cap, Card::Project(_) => self.limits.project_cap }
    }
    fn card_rel(card: &Card) -> String {
        match card { Card::Profile => "profile.md".into(), Card::Project(s) => format!("projects/{s}.md") }
    }

    pub(crate) fn read(&self, path: &Path) -> String { std::fs::read_to_string(path).unwrap_or_default() }

    pub(crate) fn write(&self, path: &Path, body: &str) -> Res<()> {
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        crate::persist::write_atomic(path, body)?;
        Ok(())
    }

    // ---- tombstones ----------------------------------------------------------------

    /// Normalized forgotten texts (lowercase words), from `forgotten.md`.
    fn tombstones(&self) -> Vec<String> {
        self.read(&self.forgotten_path()).lines().filter_map(|l| l.strip_prefix("- ")).map(|l| l.split_once(": ").map_or(l, |(_, t)| t))
            .filter(|t| !self.is_card_heading(t)).map(norm).filter(|t| t.len() >= 4).collect()
    }

    /// Whether a saved tombstone is only a project card's `# <name>` heading. Forgetting a card
    /// used to save it, which refused every later line that names the project.
    fn is_card_heading(&self, tombstone: &str) -> bool {
        crate::thread::valid_slug(tombstone)
            && (self.root.join("threads").join(tombstone).is_dir() || self.root.join("projects").join(format!("{tombstone}.md")).is_file())
    }

    /// Whether `text` contains a forgotten fact.
    pub fn is_forgotten(&self, text: &str) -> bool {
        let n = norm(text);
        self.tombstones().iter().any(|t| has_words(&n, t))
    }

    /// What forgetting `text` would remove: the lines of the profile, the project cards and the
    /// notes that hold it as whole words. A note's frontmatter is not a fact and stays.
    /// Reads only; `forget_text` removes exactly this.
    pub fn would_forget(&self, text: &str) -> Res<Vec<Removal>> {
        let n = norm(&redact(text.trim()));
        if n.len() < 4 { return Err(MemoryError::Invalid("say a little more to forget (4 characters at least)".into())); }
        let mut removals = vec![];
        let mut files: Vec<PathBuf> = vec![self.profile_path()];
        for dir in ["projects", "notes"] { files.extend(list_md(&self.root.join(dir))); }
        for path in files {
            let old = self.read(&path);
            let front = frontmatter_lines(&old);
            let (mut kept, mut lines) = (vec![], vec![]);
            for (i, line) in old.lines().enumerate() {
                if i >= front && has_words(&norm(line), &n) { lines.push(line.to_owned()); } else { kept.push(line); }
            }
            if !lines.is_empty() { removals.push(Removal { file: self.rel(&path), lines, kept: kept.join("\n") + "\n" }); }
        }
        Ok(removals)
    }

    /// Forgets a fact: writes a tombstone, then removes what `would_forget` lists.
    /// Journals and threads are history and stay. Returns the files changed.
    pub fn forget_text(&self, text: &str, now: NaiveDateTime) -> Res<Vec<String>> {
        let removals = self.would_forget(text)?;
        self.add_tombstone(&redact(text.trim()), now)?;
        let mut changed = vec![];
        for r in removals {
            self.write(&self.root.join(&r.file), &r.kept)?;
            changed.push(r.file);
        }
        Ok(changed)
    }

    /// Forgets a whole file: tombstones its lines (up to 20 of 8 characters or more, headings apart),
    /// then deletes it.
    pub fn forget_file(&self, rel: &str, now: NaiveDateTime) -> Res<()> {
        // Deleting the tombstones would bring every forgotten fact back.
        if rel == "forgotten.md" { return Err(MemoryError::Invalid("forgotten.md is the list of what was forgotten: edit it by hand to remove a tombstone".into())); }
        let path = self.safe_path(rel)?;
        let text = std::fs::read_to_string(&path).map_err(|_| MemoryError::Invalid(format!("{rel} is not a memory file")))?;
        let body = Note::parse(&text, "").body;
        // A heading names the file or a part of it: it is not a fact to keep out.
        let facts = body.lines().map(str::trim).filter(|l| !(l.starts_with('#') && l.trim_start_matches('#').starts_with(' ')));
        for line in facts.map(|l| l.trim_start_matches(['-', '*', ' '])).filter(|l| l.chars().count() >= 8).take(20) {
            self.add_tombstone(&redact(line), now)?;
        }
        std::fs::remove_file(&path)?;
        Ok(())
    }

    fn add_tombstone(&self, text: &str, now: NaiveDateTime) -> Res<()> {
        let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut file = self.read(&self.forgotten_path());
        if file.is_empty() { file.push_str("# Forgotten\n\nTombstones: Canopy never saves or proposes text that contains one of these again.\n\n"); }
        file.push_str(&format!("- {}: {one_line}\n", day(now)));
        self.write(&self.forgotten_path(), &file)
    }

    // ---- paths ---------------------------------------------------------------------

    pub fn rel(&self, path: &Path) -> String {
        path.strip_prefix(&self.root).unwrap_or(path).to_string_lossy().replace('\\', "/")
    }

    /// A file inside the memory folder from a path relative to it, refusing `..` and absolute paths.
    pub fn safe_path(&self, rel: &str) -> Res<PathBuf> {
        let p = Path::new(rel);
        let ok = !rel.is_empty() && p.components().all(|c| matches!(c, std::path::Component::Normal(_)));
        if ok { Ok(self.root.join(p)) } else { Err(MemoryError::Invalid(format!("{rel:?} is not inside the memory folder"))) }
    }

    /// Every file under the memory folder, relative and sorted, with its size in bytes.
    pub fn list(&self) -> Vec<(String, u64)> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, out) } else if !e.file_name().to_string_lossy().starts_with('.') { out.push(p) }
            }
        }
        let mut files = vec![];
        walk(&self.root, &mut files);
        let mut out: Vec<(String, u64)> = files.iter().map(|p| (self.rel(p), std::fs::metadata(p).map_or(0, |m| m.len()))).collect();
        out.sort();
        out
    }

    /// What the Memory pane lists, as JSON: the files in groups (threads and scratch are working
    /// files, not memory; journals show the last 14 days) and the review items numbered as `review accept <n>` takes them.
    pub fn index(&self) -> serde_json::Value {
        let files = self.list();
        let group = |title: &str, keep: &dyn Fn(&str) -> bool, newest_first: bool| {
            let mut rows: Vec<serde_json::Value> = files.iter().filter(|(rel, _)| keep(rel)).map(|(rel, bytes)| serde_json::json!({"rel": rel, "bytes": bytes})).collect();
            if newest_first { rows.reverse(); rows.truncate(14); }
            serde_json::json!({"title": title, "files": rows})
        };
        let other = |rel: &str| !rel.contains('/') && rel != "profile.md" && rel != "review.md";
        let groups: Vec<serde_json::Value> = vec![
            group("Profile", &|r| r == "profile.md", false),
            group("Projects", &|r| r.starts_with("projects/"), false),
            group("Notes", &|r| r.starts_with("notes/"), false),
            group("Journal", &|r| r.starts_with("journal/"), true),
            group("Other", &other, false),
        ].into_iter().filter(|g| !g["files"].as_array().is_some_and(Vec::is_empty)).collect();
        let review: Vec<serde_json::Value> = self.review_items().iter().enumerate()
            .map(|(i, it)| serde_json::json!({"n": i + 1, "summary": it.summary(), "source": it.source, "date": it.date})).collect();
        serde_json::json!({"enabled": true, "root": self.root, "groups": groups, "review": review})
    }

    // ---- cards (profile and projects) --------------------------------------------------

    /// The card's lines above `## History`, trimmed. What L0 loads.
    pub fn card_text(&self, card: &Card) -> String {
        split_card(&self.read(&self.card_path(card))).0.join("\n").trim().to_owned()
    }

    fn edit_card(&self, card: &Card, f: impl FnOnce(&mut Vec<String>, &mut Vec<String>) -> Res<bool>) -> Res<bool> {
        let path = self.card_path(card);
        let existing = self.read(&path);
        let (mut above, mut history) = split_card(&existing);
        if existing.is_empty() {
            if let Card::Project(slug) = card { above = vec![format!("# {slug}"), String::new()]; }
        }
        if !f(&mut above, &mut history)? { return Ok(false); }
        let len = above.join("\n").trim().chars().count();
        let cap = self.card_cap(card);
        if len > cap { return Err(MemoryError::OverCap { file: Self::card_rel(card), len, cap }); }
        self.write(&path, &join_card(&above, &history))?;
        Ok(true)
    }

    /// Saves one line to the profile (no project) or a project card. Redacted first; refused over the cap
    /// or when it matches a tombstone. Ok(false) when the same line is already there.
    pub fn remember(&self, project: Option<&ProjectSlug>, text: &str) -> Res<bool> {
        let line = one_line(&redact(text));
        if line.is_empty() { return Err(MemoryError::Invalid("nothing to remember".into())); }
        if self.is_forgotten(&line) { return Err(MemoryError::Forgotten); }
        let card = project.map_or(Card::Profile, |p| Card::Project(p.clone()));
        self.edit_card(&card, |above, _| {
            let item = format!("- {line}");
            if above.iter().any(|l| l.trim() == item) { return Ok(false); }
            while above.last().is_some_and(|l| l.trim().is_empty()) && above.len() > 1 { above.pop(); }
            if above.last().is_some_and(|l| l.starts_with("# ")) { above.push(String::new()); }
            above.push(item);
            Ok(true)
        })
    }

    /// Replaces the first line containing `old` with `new` (a line of its own text).
    pub fn update_line(&self, card: &Card, old: &str, new: &str) -> Res<bool> {
        let line = one_line(&redact(new));
        if self.is_forgotten(&line) { return Err(MemoryError::Forgotten); }
        self.edit_card(card, |above, _| {
            let Some(at) = above.iter().position(|l| l.contains(old)) else { return Err(MemoryError::Invalid(format!("no line with {old:?} in {}", Self::card_rel(card)))) };
            above[at] = if above[at].trim_start().starts_with("- ") { format!("- {}", line.trim_start_matches("- ")) } else { line };
            Ok(true)
        })
    }

    /// Moves the first line containing `old` under `## History` with today's date, instead of deleting it.
    pub fn supersede_line(&self, card: &Card, old: &str, now: NaiveDateTime) -> Res<bool> {
        self.edit_card(card, |above, history| {
            let Some(at) = above.iter().position(|l| l.contains(old)) else { return Err(MemoryError::Invalid(format!("no line with {old:?} in {}", Self::card_rel(card)))) };
            let line = above.remove(at);
            history.push(format!("- superseded {}: {}", day(now), line.trim().trim_start_matches("- ")));
            Ok(true)
        })
    }

    /// Every file a remembered fact is written to, tombstones included, with its text.
    pub fn files(&self) -> Vec<(PathBuf, String)> {
        let mut paths = vec![self.profile_path(), self.forgotten_path()];
        for dir in ["projects", "notes"] { paths.extend(list_md(&self.root.join(dir))); }
        paths.into_iter().filter_map(|p| std::fs::read_to_string(&p).ok().map(|text| (p, text))).collect()
    }

    /// Changes the one remembered fact that holds `old`, on every card and note that has it; an
    /// empty `new` forgets it. Refused when `old` is in two different facts.
    pub fn revise(&self, old: &str, new: &str, now: NaiveDateTime) -> Res<()> {
        let fact = |line: &str| line.trim().trim_start_matches("- ").to_owned();
        let mut found: Vec<(Target, String)> = vec![];
        for (path, text) in self.files() {
            let Ok(target) = Target::parse(&self.rel(&path)) else { continue };
            let lines = match &target { Target::Card(_) => split_card(&text).0, Target::Note(_) => Note::parse(&text, "").body.lines().map(str::to_owned).collect() };
            // Forgetting finds whole words only: "port" must not take a fact about a "report".
            let holds = |l: &str| if new.trim().is_empty() { has_words(&norm(l), &norm(old)) } else { l.contains(old) };
            for line in lines.iter().filter(|l| holds(l) && !l.starts_with('#')) { found.push((target.clone(), fact(line))); }
        }
        let Some(first) = found.first().map(|f| f.1.clone()) else { return Err(MemoryError::Invalid(format!("no remembered fact holds {old:?}"))) };
        if let Some((_, other)) = found.iter().find(|(_, f)| *f != first) { return Err(MemoryError::Invalid(format!("{old:?} is in two facts, {first:?} and {other:?}: give more of one"))); }
        if new.trim().is_empty() {
            self.forget_text(&first, now)?;
            return Ok(());
        }
        // Once per file: each call changes its first such line.
        found.dedup_by(|a, b| a.0 == b.0);
        for (target, _) in &found {
            match target {
                // The whole fact, so a heading holding the same words is left alone.
                Target::Card(card) => { self.update_line(card, &first, new)?; }
                Target::Note(topic) => self.update_note_line(topic, &first, new, now)?,
            }
        }
        Ok(())
    }

    // ---- notes ---------------------------------------------------------------------

    pub fn read_note(&self, topic: &NoteTopic, now: NaiveDateTime) -> Option<Note> {
        std::fs::read_to_string(self.note_path(topic)).ok().map(|t| Note::parse(&t, &day(now)))
    }

    /// Creates a note, or appends `body` as a new line when it exists. Redacted; dropped when forgotten.
    pub fn add_note(&self, topic: &NoteTopic, kind: NoteKind, source: &str, body: &str, now: NaiveDateTime) -> Res<()> {
        let body = redact(body.trim());
        if body.is_empty() { return Err(MemoryError::Invalid("nothing to save".into())); }
        if self.is_forgotten(&body) { return Err(MemoryError::Forgotten); }
        let note = match self.read_note(topic, now) {
            Some(mut n) => { n.body = format!("{}\n{}", n.body, body); n.updated = day(now); n }
            None => Note { kind, created: day(now), updated: day(now), source: source.into(), status: NoteStatus::Active, superseded_by: None, body },
        };
        self.write(&self.note_path(topic), &note.render())
    }

    /// Replaces the first line containing `old` in a note.
    pub fn update_note_line(&self, topic: &NoteTopic, old: &str, new: &str, now: NaiveDateTime) -> Res<()> {
        let new = one_line(&redact(new));
        if self.is_forgotten(&new) { return Err(MemoryError::Forgotten); }
        let mut n = self.read_note(topic, now).ok_or_else(|| MemoryError::Invalid(format!("no note {topic}")))?;
        let mut lines: Vec<String> = n.body.lines().map(str::to_owned).collect();
        let at = lines.iter().position(|l| l.contains(old)).ok_or_else(|| MemoryError::Invalid(format!("no line with {old:?} in notes/{topic}.md")))?;
        lines[at] = new;
        n.body = lines.join("\n");
        n.updated = day(now);
        self.write(&self.note_path(topic), &n.render())
    }

    /// Marks a note superseded (optionally by another); it stays on disk and out of search.
    pub fn supersede_note(&self, topic: &NoteTopic, by: Option<NoteTopic>, now: NaiveDateTime) -> Res<()> {
        let mut n = self.read_note(topic, now).ok_or_else(|| MemoryError::Invalid(format!("no note {topic}")))?;
        n.status = NoteStatus::Superseded;
        n.superseded_by = by;
        n.updated = day(now);
        self.write(&self.note_path(topic), &n.render())
    }

    // ---- journal -------------------------------------------------------------------

    /// One line for one turn, no model call: time, brain, project, ask, outcome. The 5-line digest
    /// at the top is the last five turns, rebuilt on each append. The turns above never change.
    pub fn journal_append(&self, now: NaiveDateTime, project: &ProjectSlug, brain: &str, ask: &str, outcome: &str) -> Res<()> {
        let field = |s: &str, max: usize| { let s = one_line(&redact(s)).replace('|', "/"); s.chars().take(max).collect::<String>() };
        let line = format!("- {} | {} | {} | ask: {} | outcome: {}", now.format("%H:%M"), field(brain, 24), project, field(ask, 120), field(outcome, 160));
        let date = day(now);
        let path = self.journal_path(&date);
        let mut turns: Vec<String> = journal_turns(&self.read(&path));
        turns.push(line);
        let digest: Vec<String> = turns.iter().rev().take(5).rev().map(|t| t.chars().take(110).collect()).collect();
        let out = format!("# {date}\n\n## Digest\n{}\n\n## Turns\n{}\n", digest.join("\n"), turns.join("\n"));
        self.write(&path, &out)
    }

    /// The digest lines of one day's journal.
    pub fn journal_digest(&self, date: &str) -> Vec<String> {
        let text = self.read(&self.journal_path(date));
        let mut in_digest = false;
        let mut out = vec![];
        for l in text.lines() {
            if l.starts_with("## ") { in_digest = l == "## Digest"; continue; }
            if in_digest && !l.trim().is_empty() { out.push(l.trim_start_matches("- ").to_owned()); }
        }
        out
    }

    /// Journal dates up to `today`, newest first.
    pub fn journal_dates(&self, today: NaiveDate) -> Vec<String> {
        let mut dates: Vec<String> = list_md(&self.root.join("journal")).iter().filter_map(|p| p.file_stem()?.to_str().map(str::to_owned))
            .filter(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok_and(|d| d <= today)).collect();
        dates.sort_by(|a, b| b.cmp(a));
        dates
    }
}

/// `journal_append` for #168's chat: opens the store (nothing when memory is off) and stamps now.
pub fn journal_append(project: &ProjectSlug, brain: &str, ask: &str, outcome: &str) -> Result<(), String> {
    match Store::open() {
        Some(store) => store.journal_append(now(), project, brain, ask, outcome).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

fn journal_turns(text: &str) -> Vec<String> {
    let mut in_turns = false;
    let mut out = vec![];
    for l in text.lines() {
        if l.starts_with("## ") { in_turns = l == "## Turns"; continue; }
        if in_turns && l.starts_with("- ") { out.push(l.to_owned()); }
    }
    out
}

fn list_md(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "md")).collect();
    v.sort();
    v
}

fn one_line(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

/// Lowercase words, punctuation dropped: how forgotten words and tombstones match a text.
/// A character of a script written without spaces is a word of its own.
fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars() {
        match c {
            // Thai, Lao, Myanmar, Khmer, kana and Chinese characters.
            '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{3040}'..='\u{30ff}'
            | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}' => out.extend([' ', c, ' ']),
            // Accents, viramas and joiners that are not "alphabetic" but do not end a word.
            '\u{300}'..='\u{36f}' | '\u{93c}' | '\u{94d}' | '\u{9bc}' | '\u{9cd}' | '\u{a4d}' | '\u{acd}' | '\u{b4d}'
            | '\u{bcd}' | '\u{c4d}' | '\u{ccd}' | '\u{d4d}' | '\u{200c}' | '\u{200d}' => out.push(c),
            c if c.is_alphanumeric() => out.push(c),
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether the words of `needle` stand in `hay`, whole and in a row. Both are `norm`ed.
fn has_words(hay: &str, needle: &str) -> bool {
    !needle.is_empty() && format!(" {hay} ").contains(&format!(" {needle} "))
}

/// How many lines a note's frontmatter takes, fences included.
fn frontmatter_lines(text: &str) -> usize {
    let mut lines = text.lines();
    if lines.next() != Some("---") { return 0; }
    lines.position(|l| l == "---").map_or(0, |at| at + 2)
}

fn split_card(text: &str) -> (Vec<String>, Vec<String>) {
    let mut above = vec![];
    let mut history = vec![];
    let mut in_history = false;
    for l in text.lines() {
        if l.trim() == "## History" { in_history = true; continue; }
        if in_history { if !l.trim().is_empty() { history.push(l.to_owned()); } } else { above.push(l.to_owned()); }
    }
    while above.last().is_some_and(|l| l.trim().is_empty()) { above.pop(); }
    (above, history)
}

fn join_card(above: &[String], history: &[String]) -> String {
    let mut out = above.join("\n");
    while out.ends_with('\n') { out.pop(); }
    if !history.is_empty() { out.push_str("\n\n## History\n"); out.push_str(&history.join("\n")); }
    out.push('\n');
    out
}

// ---- redaction ---------------------------------------------------------------------

const REDACTED: &str = "[redacted]";

/// Replaces what must never be saved: key-shaped strings (`sk-`, `ghp_`, `AKIA`, Slack and
/// Google keys, hex of 32+ characters other than a 40-character git commit, base64-like runs of
/// 40+ characters) and digit runs that look like card or account numbers (9 or more digits,
/// or groups of 3 to 6 digits joined by one space or hyphen that add up to 9 or more).
pub fn redact(text: &str) -> String { redact_digits(&redact_keys(text)) }

fn is_token(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '+' }

fn secret_shaped(t: &str) -> bool {
    const PREFIXES: [&str; 11] = ["sk-", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "xoxb-", "xoxp-", "xoxa-", "AIza"];
    if PREFIXES.iter().any(|p| t.starts_with(p) && t.len() >= p.len() + 16) { return true; }
    if (t.starts_with("AKIA") || t.starts_with("ASIA")) && t.len() == 20 && t.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) { return true; }
    if t.len() >= 32 && t.len() != 40 && t.bytes().all(|b| b.is_ascii_hexdigit()) { return true; }
    t.len() >= 40 && t.bytes().any(|b| b.is_ascii_digit()) && t.bytes().any(|b| b.is_ascii_uppercase()) && t.bytes().any(|b| b.is_ascii_lowercase())
}

fn redact_keys(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        // In JSON or a `{:?}` text an escape ("\n", "\u001b") glues its letters to the token.
        let escape = match token.as_bytes().first() { Some(b'n' | b't' | b'r' | b'b' | b'f') if out.ends_with('\\') => 1, Some(b'u') if out.ends_with('\\') => 5, _ => 0 };
        if secret_shaped(token) { out.push_str(REDACTED) }
        else if escape > 0 && token.get(escape..).is_some_and(secret_shaped) { out.push_str(&token[..escape]); out.push_str(REDACTED) }
        else { out.push_str(token) }
        token.clear();
    };
    for c in text.chars() {
        if is_token(c) { token.push(c) } else { flush(&mut token, &mut out); out.push(c) }
    }
    flush(&mut token, &mut out);
    out
}

fn redact_digits(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() { out.push(chars[i]); i += 1; continue; }
        // A chain of digit groups: the first group, then (separator, group) pairs of 3 to 6 digits.
        let group = |from: usize| { let mut j = from; while j < chars.len() && chars[j].is_ascii_digit() { j += 1; } j };
        let mut end = group(i);
        let mut digits = end - i;
        let mut last_len = digits;
        while end + 1 < chars.len() && (chars[end] == ' ' || chars[end] == '-') && chars[end + 1].is_ascii_digit() {
            let next = group(end + 1);
            let len = next - (end + 1);
            if !(3..=6).contains(&len) || !(3..=6).contains(&last_len) { break; }
            digits += len; last_len = len; end = next;
        }
        // Digits glued to letters are part of a word or a hash (a commit id), not an account number.
        let escaped = i > 1 && chars[i - 2] == '\\' && matches!(chars[i - 1], 'n' | 't' | 'r' | 'b' | 'f');
        let glued = (i > 0 && chars[i - 1].is_alphabetic() && !escaped) || chars.get(end).is_some_and(|c| c.is_alphabetic());
        if digits >= 9 && !glued { out.push_str(REDACTED) } else { out.extend(&chars[i..end]) }
        i = end;
    }
    out
}

#[cfg(test)]
mod tests;
