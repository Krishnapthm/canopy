//! The orchestrator's threads: one conversation per project (a space's folder), plus one
//! general thread for work with no folder. Threads never mix: each has its own transcript, its
//! running summary and its vendor session id per brain.
//!
//! On disk, under the memory folder:
//!
//! ```text
//! threads/<project-slug>/<thread-id>.jsonl       append-only transcript, one entry per line
//! threads/<project-slug>/<thread-id>.summary.md  the running summary (rewritten)
//! threads/<project-slug>/<thread-id>.meta.json   session id per brain, brain last used
//! ```
//!
//! Nothing here runs a timer or keeps a file open: each call reads or appends and returns.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::programs::{ProgramKey, SessionId};

/// The longest text one entry keeps, so a runaway reply cannot fill the disk.
const MAX_TEXT: usize = 100_000;

/// A project's folder name on disk: stable for a folder, safe as a path part.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProjectSlug(String);

impl ProjectSlug {
    /// The thread for work not tied to a folder.
    pub fn general() -> Self { Self("general".into()) }

    /// `<folder name>-<hash of the whole path>`: readable, and two folders named `app` differ.
    pub fn from_folder(folder: &Path) -> Self {
        let name: String = folder.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
            .chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let name = name.trim_matches('-');
        let name: String = name.chars().take(40).collect();
        // FNV-1a: std's hashers may change between Rust versions, and the slug must not.
        let hash = folder.to_string_lossy().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3));
        Self(format!("{}-{:08x}", if name.is_empty() { "folder" } else { &name }, hash & 0xffff_ffff))
    }

    /// A name typed or read from a memory path: trimmed, lowercased and checked (letters, digits,
    /// `-` and `_`, 1 to 64, no leading `-`), so it is safe as a file name.
    pub fn parse(s: &str) -> Result<Self, String> {
        let s = s.trim().to_lowercase();
        if valid_slug(&s) { Ok(Self(s)) } else { Err(format!("{s:?} is not a valid project name: use lowercase letters, digits, - and _ (1 to 64)")) }
    }

    pub fn as_str(&self) -> &str { &self.0 }
}

impl std::fmt::Display for ProjectSlug {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.0) }
}

/// The one rule for a name used as a file name: memory cards, notes and project slugs share it.
pub fn valid_slug(s: &str) -> bool {
    (1..=64).contains(&s.len()) && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// A thread's name on disk. A project's own conversation is [`ThreadId::main`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ThreadId(String);

impl ThreadId {
    pub fn main() -> Self { Self("main".into()) }

    pub fn as_str(&self) -> &str { &self.0 }

    /// An id named in a command: safe as a file name.
    pub fn parse(s: &str) -> Result<Self, String> {
        if valid_slug(s) { Ok(Self(s.to_owned())) } else { Err(format!("{s:?} is not a thread")) }
    }

    /// A new id for an extra thread of a project: where one that was started over keeps its history.
    pub fn fresh() -> Self { Self(format!("t{}", crate::model::now_ms())) }
}

/// Which project a thread belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub slug: ProjectSlug,
    /// The folder, for a project thread; `None` for the general one.
    pub folder: Option<PathBuf>,
}

impl Project {
    pub fn general() -> Self { Self { slug: ProjectSlug::general(), folder: None } }

    pub fn folder(folder: &Path) -> Self { Self { slug: ProjectSlug::from_folder(folder), folder: Some(folder.to_owned()) } }
}

/// How the person decided an approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allowed,
    Always,
    Denied,
}

/// One line of a transcript.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    User { text: String },
    /// A finished reply, with the brain (profile name) that wrote it.
    Assistant { text: String, brain: String },
    /// A tool chip. `ok` is `None` while the call has no result.
    Tool { name: String, summary: String, ok: Option<bool> },
    Approval { tool: String, detail: String, decision: Decision },
    /// A helper the orchestrator started: its pane, name and task.
    Helper { pane: String, name: String, task: String },
    /// A verification report from a helper: the check, the verdict, evidence (file paths of
    /// screenshots) and the steps to reproduce.
    Verification { summary: String, ok: bool, evidence: Vec<String>, #[serde(default, skip_serializing_if = "Option::is_none")] steps: Option<String> },
    /// A helper started with a device finished without reporting a check.
    Unverified { helper: String },
    /// The brain changed; a handoff packet started the new one.
    Switched { from: String, to: String },
    /// What one `act` did to the canvas, in one line. `id` is what Undo names. `failed`: one of
    /// its actions did. `detail`: the exact text it added to and removed from files.
    Act { id: String, line: String, #[serde(default, skip_serializing_if = "std::ops::Not::not")] failed: bool, #[serde(default, skip_serializing_if = "String::is_empty")] detail: String },
    /// A helper's report, shown as one line.
    Report { line: String },
    /// A turn that answered an agent's `agent.ask`, apart from what the user said. No `answer`:
    /// it went to the user, and `note` says why.
    Asked { agent: String, question: String, #[serde(default, skip_serializing_if = "Option::is_none")] answer: Option<String>, #[serde(default, skip_serializing_if = "String::is_empty")] note: String },
    /// A finished piece of the brain's reasoning and how long it took. Shown in the turn's
    /// trace; never sent back to a model.
    Reasoning { text: String, seconds: u64 },
}

impl Entry {
    fn capped(mut self) -> Self {
        let cap = |text: &mut String| if text.len() > MAX_TEXT {
            let at = (0..=MAX_TEXT).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
            text.truncate(at);
            text.push_str("\n[cut]");
        };
        match &mut self {
            Entry::User { text } | Entry::Assistant { text, .. } => cap(text),
            Entry::Tool { summary, .. } => cap(summary),
            Entry::Reasoning { text, .. } => cap(text),
            Entry::Verification { summary, steps, .. } => { cap(summary); if let Some(s) = steps { cap(s); } }
            Entry::Approval { detail, .. } => cap(detail),
            Entry::Helper { task, .. } => cap(task),
            Entry::Act { line, detail, .. } => { cap(line); cap(detail); }
            Entry::Report { line } => cap(line),
            Entry::Asked { question, answer, note, .. } => { cap(question); cap(note); if let Some(a) = answer { cap(a); } }
            Entry::Switched { .. } | Entry::Unverified { .. } => {}
        }
        self
    }
}

/// An entry with the time it was written (unix milliseconds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stamped {
    pub ts: u64,
    #[serde(flatten)]
    pub entry: Entry,
}

/// What a thread remembers about its brains.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    /// The folder of a project thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// The vendor session id per agent (programs.json key). A session only resumes in its agent.
    #[serde(default)]
    pub sessions: BTreeMap<String, String>,
    /// The brain (profile name) that took the latest turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_brain: Option<String>,
    /// How many transcript entries the running summary already covers.
    #[serde(default)]
    pub folded: usize,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
}

/// A thread's live state, for the project switcher's dot. Held in memory: after a restart no
/// thread is running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    /// A turn is in flight.
    Working,
    /// A turn waits for the person's approval.
    Waiting,
    /// The last turn failed.
    Failed,
}

/// The thread folder: where threads live and what state they have.
pub struct Store {
    root: PathBuf,
    status: std::sync::Mutex<BTreeMap<(ProjectSlug, ThreadId), Status>>,
}

/// `threads/` in the memory folder of the app home.
pub fn default_root() -> PathBuf { crate::mods::app_dir().join("memory").join("threads") }

impl Store {
    pub fn new(root: PathBuf) -> Self { Self { root, status: Default::default() } }

    /// The project's own thread, created empty when it is new.
    #[cfg(test)]
    pub fn main(&self, project: &Project) -> std::io::Result<Thread> { self.open(project, &ThreadId::main()) }

    /// A thread of a project, created empty when it is new.
    pub fn open(&self, project: &Project, id: &ThreadId) -> std::io::Result<Thread> {
        let dir = self.root.join(project.slug.as_str());
        std::fs::create_dir_all(&dir)?;
        let thread = Thread { project: project.slug.clone(), id: id.clone(), dir };
        if !thread.path("meta.json").exists() {
            let now = crate::model::now_ms();
            thread.write_meta(&Meta { folder: project.folder.clone(), created: now, updated: now, ..Meta::default() })?;
        }
        Ok(thread)
    }

    /// Every thread with a transcript, in every project.
    pub fn threads(&self) -> Vec<Thread> {
        let names = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
        names(&self.root).iter().filter_map(|name| ProjectSlug::parse(name).ok()).flat_map(|project| {
            let dir = self.root.join(project.as_str());
            names(&dir).iter().filter_map(|file| file.strip_suffix(".jsonl").filter(|id| valid_slug(id))
                .map(|id| Thread { project: project.clone(), id: ThreadId(id.to_owned()), dir: dir.clone() })).collect::<Vec<_>>()
        }).collect()
    }

    pub fn set_status(&self, thread: &Thread, status: Status) {
        let mut map = self.status.lock().unwrap_or_else(|e| e.into_inner());
        if status == Status::Idle { map.remove(&(thread.project.clone(), thread.id.clone())); }
        else { map.insert((thread.project.clone(), thread.id.clone()), status); }
    }

    pub fn status(&self, thread: &Thread) -> Status {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).get(&(thread.project.clone(), thread.id.clone())).copied().unwrap_or_default()
    }
}

/// Where the last `n` turns begin in `entries`: the index of the `n`th-latest user message, or 0
/// when there are fewer turns. `n == 0` keeps nothing (the end).
pub fn turns_start(entries: &[Stamped], n: usize) -> usize {
    if n == 0 { return entries.len(); }
    let starts: Vec<usize> = entries.iter().enumerate().filter(|(_, e)| matches!(e.entry, Entry::User { .. })).map(|(i, _)| i).collect();
    starts.len().checked_sub(n).map_or(0, |i| starts[i])
}

/// Entries as plain text for a model to read, newest last, cut from the front to `max` characters.
pub fn transcript_text(entries: &[Stamped], max: usize) -> String {
    let lines: Vec<String> = entries.iter().filter_map(|e| Some(match &e.entry {
        Entry::User { text } => format!("User: {text}"),
        Entry::Assistant { text, brain } => format!("Orchestrator ({brain}): {text}"),
        Entry::Tool { name, summary, .. } => format!("[{name}: {summary}]"),
        Entry::Approval { tool, detail, decision } => format!("[approval {decision:?} for {tool}: {detail}]"),
        Entry::Helper { name, task, .. } => format!("[started helper {name}: {task}]"),
        Entry::Verification { summary, ok, .. } => format!("[verification {}: {summary}]", if *ok { "passed" } else { "failed" }),
        Entry::Unverified { helper } => format!("[unverified: {helper} finished without evidence]"),
        Entry::Act { line, .. } => format!("[did: {line}]"),
        Entry::Report { line } => format!("[helper: {line}]"),
        Entry::Switched { .. } | Entry::Reasoning { .. } | Entry::Asked { .. } => return None,
    })).collect();
    let text = lines.join("\n");
    let skip = text.len().saturating_sub(max);
    let at = (skip..=text.len()).find(|i| text.is_char_boundary(*i)).unwrap_or(text.len());
    text[at..].to_owned()
}

/// One thread's files. Cheap to hold and to clone; every call goes to disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub project: ProjectSlug,
    pub id: ThreadId,
    dir: PathBuf,
}

impl Thread {
    fn path(&self, extension: &str) -> PathBuf { self.dir.join(format!("{}.{extension}", self.id.0)) }

    /// Adds one entry at the end of the transcript.
    pub fn append(&self, entry: Entry) -> std::io::Result<()> {
        let stamped = Stamped { ts: crate::model::now_ms(), entry: entry.capped() };
        let mut line = serde_json::to_string(&stamped).map_err(std::io::Error::other)?;
        line.push('\n');
        // One write of the whole line: a crash leaves at most one torn line, which reads skip.
        std::fs::OpenOptions::new().create(true).append(true).open(self.path("jsonl"))?.write_all(line.as_bytes())?;
        self.touch(|_| {})
    }

    /// Moves the thread's files to `id`, which leaves this one new.
    pub fn set_aside(&self, id: &ThreadId) -> std::io::Result<()> {
        for extension in ["jsonl", "summary.md", "meta.json"] {
            match std::fs::rename(self.path(extension), self.dir.join(format!("{}.{extension}", id.0))) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                Ok(()) | Err(_) => {}
            }
        }
        Ok(())
    }

    /// What the thread was first asked, to tell a project's threads apart. Reads no further.
    pub fn title(&self) -> Option<String> {
        use std::io::BufRead as _;
        let lines = std::io::BufReader::new(std::fs::File::open(self.path("jsonl")).ok()?).lines();
        lines.map_while(Result::ok).find_map(|l| match serde_json::from_str::<Stamped>(&l).ok()?.entry {
            Entry::User { text } => Some(crate::brain::one_line(&text, 40)),
            _ => None,
        })
    }

    /// Every entry, oldest first. A line that does not parse (a torn write) is skipped.
    pub fn entries(&self) -> Vec<Stamped> {
        std::fs::read_to_string(self.path("jsonl")).unwrap_or_default()
            .lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }

    /// The next part of what a compaction folds into the summary, and the new fold point. `keep`
    /// turns stay word for word, fewer when that is more than the `tail` bytes a fresh session is
    /// shown (the latest `floor` turns always stay, and at least one). One part is at most `part` bytes of transcript, or
    /// one entry: call again after folding it. `None` when nothing is left to fold.
    pub fn to_fold(&self, keep: usize, floor: usize, tail: usize, part: usize) -> Option<(Vec<Stamped>, usize)> {
        let entries = self.entries();
        let size = |e: &Stamped| transcript_text(std::slice::from_ref(e), usize::MAX).len() + 1;
        let shown = |at: usize| entries[at..].iter().map(size).sum::<usize>() <= tail;
        let (floor, keep) = (floor.max(1), keep.max(floor));
        let mut end = turns_start(&entries, keep);
        if !shown(end) {
            let turns = entries.iter().filter(|e| matches!(e.entry, Entry::User { .. })).count();
            end = (floor..=keep.min(turns)).rev().map(|n| turns_start(&entries, n)).find(|at| shown(*at)).unwrap_or_else(|| turns_start(&entries, floor));
        }
        let from = self.meta().folded;
        if end <= from { return None; }
        let mut taken = 0;
        let fits = entries[from..end].iter().take_while(|e| { taken += size(e); taken <= part }).count().max(1);
        Some((entries[from..from + fits].to_vec(), from + fits))
    }

    /// The entries after the summary's fold point: what a fresh session needs next to it.
    pub fn since_fold(&self) -> Vec<Stamped> {
        let entries = self.entries();
        let from = self.meta().folded.min(entries.len());
        entries[from..].to_vec()
    }

    pub fn meta(&self) -> Meta {
        std::fs::read_to_string(self.path("meta.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn write_meta(&self, meta: &Meta) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(meta).map_err(std::io::Error::other)?;
        crate::persist::write_atomic(&self.path("meta.json"), text)
    }

    fn touch(&self, change: impl FnOnce(&mut Meta)) -> std::io::Result<()> {
        let mut meta = self.meta();
        change(&mut meta);
        meta.updated = crate::model::now_ms();
        self.write_meta(&meta)
    }

    /// The saved vendor session of `program`, to resume.
    pub fn session(&self, program: &ProgramKey) -> Option<SessionId> {
        self.meta().sessions.get(&program.0).cloned().map(SessionId)
    }

    pub fn set_session(&self, program: &ProgramKey, session: &SessionId) -> std::io::Result<()> {
        self.touch(|m| { m.sessions.insert(program.0.clone(), session.0.clone()); })
    }

    /// Forgets `program`'s saved session: its next start begins fresh.
    pub fn forget_session(&self, program: &ProgramKey) -> std::io::Result<()> {
        self.touch(|m| { m.sessions.remove(&program.0); })
    }

    /// Forgets every saved session: the next start of any agent begins fresh (after a compaction).
    pub fn clear_sessions(&self) -> std::io::Result<()> { self.touch(|m| m.sessions.clear()) }

    pub fn set_last_brain(&self, brain: &str) -> std::io::Result<()> {
        self.touch(|m| m.last_brain = Some(brain.to_owned()))
    }

    /// The running summary, empty before the first one.
    pub fn summary(&self) -> String { std::fs::read_to_string(self.path("summary.md")).unwrap_or_default() }

    /// Saves the running summary, which now covers the first `folded` entries.
    pub fn set_summary(&self, text: &str, folded: usize) -> std::io::Result<()> {
        crate::persist::write_atomic(&self.path("summary.md"), text)?;
        self.touch(|m| m.folded = folded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> (Store, PathBuf) {
        let dir = std::env::temp_dir().join(format!("canopy-thread-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (Store::new(dir.clone()), dir)
    }

    #[test]
    fn slugs_are_stable_safe_and_tell_same_named_folders_apart() {
        let a = ProjectSlug::from_folder(Path::new("/work/My App"));
        assert_eq!(a, ProjectSlug::from_folder(Path::new("/work/My App")));
        assert!(a.as_str().starts_with("my-app-") && valid_slug(a.as_str()), "{a:?}");
        assert_ne!(a, ProjectSlug::from_folder(Path::new("/other/My App")));
        assert_eq!(ProjectSlug::from_folder(Path::new("/work/app")).as_str(), format!("app-{:08x}", fnv("/work/app")));
        assert!(ProjectSlug::from_folder(Path::new("/")).as_str().starts_with("folder-"));
        assert!(ProjectSlug::from_folder(Path::new("/w/../../etc")).as_str().find('/').is_none());
        assert_ne!(ProjectSlug::general(), a);
    }

    #[test]
    fn parse_is_the_one_slug_rule_for_threads_and_memory() {
        assert_eq!(ProjectSlug::parse(" Canopy_2 ").unwrap().as_str(), "canopy_2");
        for bad in ["", "-x", "a/b", "../x", "a b", &"a".repeat(65)] { assert!(ProjectSlug::parse(bad).is_err(), "{bad}"); }
        // Every slug the app makes itself passes the same rule.
        for slug in [ProjectSlug::general(), ProjectSlug::from_folder(Path::new("/w/My App")), ProjectSlug::from_folder(Path::new("/"))] {
            assert_eq!(ProjectSlug::parse(slug.as_str()).unwrap(), slug);
        }
    }

    fn fnv(s: &str) -> u32 {
        (s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3)) & 0xffff_ffff) as u32
    }

    #[test]
    fn transcripts_append_and_read_back_in_order() {
        let (store, dir) = store("append");
        let thread = store.main(&Project::folder(Path::new("/work/app"))).unwrap();
        thread.append(Entry::User { text: "hi".into() }).unwrap();
        thread.append(Entry::Tool { name: "Bash".into(), summary: "canopy pane list".into(), ok: Some(true) }).unwrap();
        thread.append(Entry::Assistant { text: "two panes".into(), brain: "claude".into() }).unwrap();
        thread.append(Entry::Approval { tool: "Bash".into(), detail: "git push".into(), decision: Decision::Denied }).unwrap();
        thread.append(Entry::Helper { pane: "t3".into(), name: "fixer".into(), task: "fix it".into() }).unwrap();
        thread.append(Entry::Verification { summary: "ok".into(), ok: true, evidence: vec!["/tmp/a.png".into()], steps: None }).unwrap();
        let entries = thread.entries();
        assert_eq!(entries.len(), 6);
        assert!(matches!(&entries[0].entry, Entry::User { text } if text == "hi"));
        assert!(matches!(&entries[5].entry, Entry::Verification { ok: true, .. }));
        let raw = std::fs::read_to_string(dir.join(thread.project.as_str()).join("main.jsonl")).unwrap();
        assert_eq!(raw.lines().count(), 6);
        assert!(raw.lines().next().unwrap().contains("\"kind\":\"user\""), "{raw}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_torn_last_line_is_skipped_and_appending_carries_on() {
        let (store, dir) = store("torn");
        let thread = store.main(&Project::general()).unwrap();
        thread.append(Entry::User { text: "q1".into() }).unwrap();
        // A crash mid-write leaves half a line; reading skips it.
        let file = dir.join("general").join("main.jsonl");
        std::fs::OpenOptions::new().append(true).open(&file).unwrap().write_all(b"{\"ts\":1,\"kind\":\"us").unwrap();
        assert_eq!(thread.entries().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sessions_are_kept_per_agent_and_projects_do_not_mix() {
        let (store, dir) = store("sessions");
        let (a, b) = (Project::folder(Path::new("/work/a")), Project::folder(Path::new("/work/b")));
        let (ta, tb) = (store.main(&a).unwrap(), store.main(&b).unwrap());
        let (claude, codex) = (ProgramKey("claude".into()), ProgramKey("codex".into()));
        ta.set_session(&claude, &SessionId("s-a".into())).unwrap();
        ta.set_session(&codex, &SessionId("c-a".into())).unwrap();
        ta.set_last_brain("claude").unwrap();
        tb.set_session(&claude, &SessionId("s-b".into())).unwrap();
        ta.append(Entry::User { text: "for a".into() }).unwrap();
        // A fresh handle sees the same files: this is what restarting Canopy does.
        let again = Store::new(dir.clone()).main(&a).unwrap();
        assert_eq!(again.session(&claude), Some(SessionId("s-a".into())));
        assert_eq!(again.session(&codex), Some(SessionId("c-a".into())));
        assert_eq!(again.meta().last_brain.as_deref(), Some("claude"));
        assert_eq!(again.meta().folder.as_deref(), Some(Path::new("/work/a")));
        assert_eq!(tb.session(&claude), Some(SessionId("s-b".into())));
        assert!(tb.entries().is_empty() && tb.session(&codex).is_none());
        again.clear_sessions().unwrap();
        assert!(again.session(&codex).is_none() && again.session(&claude).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_summary_is_rewritten() {
        let (store, dir) = store("summary");
        let a = store.main(&Project::folder(Path::new("/work/a"))).unwrap();
        assert_eq!(a.summary(), "");
        a.set_summary("Working on the login page.", 0).unwrap();
        a.set_summary("Login page done.", 4).unwrap();
        assert_eq!((a.summary().as_str(), a.meta().folded), ("Login page done.", 4));
        store.set_status(&a, Status::Working);
        assert_eq!(store.status(&a), Status::Working);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Five turns, keep two: the first three fold; the next fold starts where the last ended.
    #[test]
    fn folding_keeps_the_last_turns_and_never_folds_twice() {
        let (store, dir) = store("fold");
        let t = store.main(&Project::general()).unwrap();
        let turn = |n: usize| {
            t.append(Entry::User { text: format!("q{n}") }).unwrap();
            t.append(Entry::Tool { name: "Bash".into(), summary: "ls".into(), ok: Some(true) }).unwrap();
            t.append(Entry::Assistant { text: format!("a{n}"), brain: "claude".into() }).unwrap();
        };
        (1..=2).for_each(turn);
        assert!(t.to_fold(2, 1, usize::MAX, usize::MAX).is_none(), "only two turns, both kept");
        (3..=5).for_each(turn);
        let (fold, upto) = t.to_fold(2, 1, usize::MAX, usize::MAX).unwrap();
        assert_eq!((fold.len(), upto), (9, 9));
        assert!(transcript_text(&fold, 1000).ends_with("Orchestrator (claude): a3"));
        t.set_summary("did 1 to 3", upto).unwrap();
        assert!(t.to_fold(2, 1, usize::MAX, usize::MAX).is_none());
        assert_eq!(t.since_fold().len(), 6);
        turn(6);
        let (fold, upto) = t.to_fold(2, 1, usize::MAX, usize::MAX).unwrap();
        assert_eq!((fold.len(), upto), (3, 12), "only the turn that left the kept window");
        // The transcript itself is never cut.
        assert_eq!(t.entries().len(), 18);
        assert_eq!(transcript_text(&fold, 10).len(), 10);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_huge_reply_is_cut() {
        let (store, dir) = store("cap");
        let thread = store.main(&Project::general()).unwrap();
        thread.append(Entry::Assistant { text: "é".repeat(MAX_TEXT), brain: "claude".into() }).unwrap();
        let Entry::Assistant { text, .. } = &thread.entries()[0].entry else { panic!() };
        assert!(text.len() < MAX_TEXT + 10 && text.ends_with("[cut]"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
