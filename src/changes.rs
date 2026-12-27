//! A repository's changes, read with git and never written, and never running the repository's
//! own filters or diff programs. [`snapshot`] is the one read behind the file column's Changes
//! list, the branch row (the files mod's `gitChanges`) and the Changes tab, so their numbers
//! agree; [`patch`] is one file's diff for the tab. [`Since`] is everything changed in the
//! repository a helper was started in since it started, by anyone: `canopy changes <terminal>` and
//! the orchestrator's `look` print [`Since::report`], and the Changes tab shows the same base.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The most a report holds, and the most read from any one git call.
const BYTES: usize = 60_000;
/// The most changed or untracked files a report names.
const FILES: usize = 200;
/// Git's empty tree: the base of a repository that had no commit yet.
const EMPTY: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// A repository and where its HEAD was when the helper started.
#[derive(Debug, PartialEq, Eq)]
pub struct Since {
    /// The repository's top folder.
    pub folder: PathBuf,
    pub base: String,
}

/// Git's output up to [`BYTES`], whether it was cut, and whether git exited well, with [`READ`].
/// `off` is [`filters_off`], for calls that read the work tree.
fn git(folder: &Path, off: &[String], args: &[&str]) -> Result<(String, bool, bool), String> {
    let mut child = crate::spawn::command("git").arg("-C").arg(folder)
        .args(READ)
        .args(off)
        .args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|e| format!("cannot run git: {e}"))?;
    let mut out = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout.take(BYTES as u64 + 1).read_to_end(&mut out).map_err(|e| format!("cannot read from git: {e}"))?;
    }
    let cut = out.len() > BYTES;
    out.truncate(BYTES);
    if cut { let _ = child.kill(); }
    let ok = child.wait().map_err(|e| format!("git did not finish: {e}"))?.success();
    Ok((String::from_utf8_lossy(&out).into_owned(), cut, ok))
}

/// The `-c` overrides that empty every configured filter: `git diff` would run the programs a
/// repository's config names. defaults/mods/files/main.js does the same for the editor's marks.
fn filters_off(folder: &Path) -> Result<Vec<String>, String> {
    let (names, cut, _) = git(folder, &[], &FILTERS)?;
    off_args(&names, cut)
}

const FILTERS: [&str; 5] = ["config", "-z", "--name-only", "--get-regexp", r"^filter\..*\.(clean|smudge|process|required)$"];

fn off_args(names: &str, cut: bool) -> Result<Vec<String>, String> {
    let mut off = vec![];
    for name in names.split_terminator('\0') {
        // `-c` splits at the first `=`, so such a name cannot be overridden.
        if cut || name.contains('=') { return Err("This repository's git filters cannot be turned off, so its changes are not read".into()); }
        off.extend(["-c".to_owned(), format!("{name}={}", if name.ends_with(".required") { "false" } else { "" })]);
    }
    Ok(off)
}

/// Reads write nothing under .git (no index refresh or lock, no fsmonitor cookie): the folder
/// watch would see it, and every read would start the next one.
const READ: [&str; 6] = ["--no-optional-locks", "--literal-pathspecs", "-c", "core.fsmonitor=false", "-c", "diff.autoRefreshIndex=false"];
/// A submodule's work tree has filters of its own config: it is not looked into.
const IGNORE: &str = "--ignore-submodules=dirty";
const DIFF: [&str; 4] = ["--no-ext-diff", "--no-textconv", "--no-color", IGNORE];
/// The most read from one git call for the tab (`mods::run_command` stops there).
const OUTPUT: usize = 8 << 20;
/// The most files a snapshot lists; the totals of numstat still count every file.
const LISTED: usize = 5000;
/// The most untracked files whose lines are counted.
const COUNTED: usize = 1000;

/// What to read: a folder, on this machine or another one, against HEAD or a helper's start.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Source {
    pub folder: String,
    #[serde(default)]
    pub on: Option<String>,
    /// The commit a helper started at (`agent.changes`).
    #[serde(default)]
    pub base: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Modified, Added, Deleted, Conflicted }

impl State {
    /// The one letter the file tree marks a file with.
    pub fn mark(self) -> &'static str {
        match self { Self::Modified => "M", Self::Added => "A", Self::Deleted => "D", Self::Conflicted => "U" }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// From the repository's top folder.
    pub path: String,
    pub state: State,
    pub untracked: bool,
    pub add: u32,
    pub del: u32,
}

/// One read of a repository.
#[derive(Debug)]
pub struct Snapshot {
    pub root: String,
    /// The Git directory, which a worktree keeps outside its folder.
    pub gitdir: String,
    /// Sorted by path, at most [`LISTED`].
    pub files: Vec<Change>,
    /// Every changed file, listed or not.
    pub total: usize,
    pub add: u64,
    pub del: u64,
    /// The commit compared with; None before the first commit.
    pub against: Option<String>,
    off: Vec<String>,
}

/// What [`snapshot`] answers.
pub type Answer = Result<Arc<Snapshot>, String>;

/// Git in `cwd`, here or on `on`: its exit code, output and whether the output was cut.
fn run(on: Option<&str>, cwd: &str, args: &[&str]) -> Result<(i32, String, bool), String> {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let (code, out, err) = match on {
        Some(machine) => {
            let (code, out, err) = crate::mods::run_remote(machine, "git", &args, Some(cwd.to_owned()))?;
            (code, String::from_utf8_lossy(&out).into_owned(), String::from_utf8_lossy(&err).into_owned())
        }
        None => crate::mods::run_blocking("git", &args, Some(cwd.to_owned()), Duration::from_secs(30))?,
    };
    // 1 is an answer of its own (no match, or files that differ); above it git failed.
    if !(0..=1).contains(&code) { return Err(err.trim().to_owned()); }
    let cut = out.len() >= OUTPUT;
    Ok((code, out, cut))
}

fn read(source: &Source) -> Result<Snapshot, String> {
    let on = source.on.as_deref();
    let (code, top, _) = run(on, &source.folder, &["rev-parse", "--show-toplevel", "--absolute-git-dir"]).map_err(|e| {
        if e.contains("not a git repository") { "Not a git repository".to_owned() } else { e }
    })?;
    let mut top = top.lines();
    let (Some(root), Some(gitdir), 0) = (top.next(), top.next(), code) else { return Err("Not a git repository".into()) };
    let (root, gitdir) = (root.to_owned(), gitdir.to_owned());
    let (_, names, cut) = run(on, &root, &FILTERS)?;
    let off = off_args(&names, cut)?;
    let git = |args: &[&str]| {
        let mut all: Vec<&str> = READ.to_vec();
        all.extend(off.iter().map(String::as_str));
        all.extend_from_slice(args);
        run(on, &root, &all)
    };
    // A command that must succeed: 1 means failure here.
    let must = |args: &[&str]| match git(args)? {
        (0, out, _) => Ok(out),
        _ => Err("git could not read the changes".to_owned()),
    };
    let against = match &source.base {
        Some(base) => Some(base.clone()),
        None => (run(on, &root, &["rev-parse", "--verify", "--quiet", "HEAD"])?.0 == 0).then(|| "HEAD".to_owned()),
    };
    let mut found: Vec<(String, State, bool)> = match &source.base {
        Some(base) => {
            let tracked = must(&[&["diff", base][..], &DIFF, &["--name-status", "-z", "--no-renames", "--"]].concat())?;
            let fresh = must(&["ls-files", "--others", "--exclude-standard", "-z"])?;
            let mut fields = tracked.split_terminator('\0');
            std::iter::from_fn(|| Some((fields.next()?, fields.next()?)))
                .map(|(status, path)| (path.to_owned(), state_of(status), false))
                .chain(fresh.split_terminator('\0').map(|path| (path.to_owned(), State::Added, true)))
                .collect()
        }
        None => must(&["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=all", IGNORE])?
            .split_terminator('\0')
            .filter_map(|entry| Some((entry.get(3..)?.to_owned(), state_of(entry.get(..2)?), entry.starts_with("??"))))
            .collect(),
    };
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let mut counts: HashMap<String, (u32, u32)> = HashMap::new();
    let against_args: &[&[&str]] = match &against { Some(_) => &[&[]], None => &[&["--cached"], &[]] };
    let (mut add, mut del) = (0u64, 0u64);
    for extra in against_args {
        let mut args = vec!["diff"];
        args.extend(against.as_deref());
        args.extend_from_slice(extra);
        args.extend(DIFF);
        args.extend(["--numstat", "-z", "--no-renames", "--"]);
        for entry in must(&args)?.split_terminator('\0') {
            let mut parts = entry.splitn(3, '\t');
            let (Some(a), Some(d), Some(path)) = (parts.next(), parts.next(), parts.next()) else { continue };
            // A binary file counts none ("-").
            let (a, d) = (a.parse().unwrap_or(0u32), d.parse().unwrap_or(0u32));
            (add, del) = (add + u64::from(a), del + u64::from(d));
            let count = counts.entry(path.to_owned()).or_default();
            (count.0, count.1) = (count.0.saturating_add(a), count.1.saturating_add(d));
        }
    }
    // Untracked files are not in numstat: every line grep counts in them is added. It skips
    // binary files and never follows a link.
    let fresh: Vec<&str> = found.iter().filter(|f| f.2).take(COUNTED).map(|f| f.0.as_str()).collect();
    for chunk in fresh.chunks(200) {
        let mut args = vec!["grep", "--untracked", "--no-textconv", "-I", "-z", "-c", "-e", "", "--"];
        args.extend_from_slice(chunk);
        let (_, out, _) = git(&args)?;
        let mut fields = out.split(['\0', '\n']);
        while let (Some(path), Some(lines)) = (fields.next(), fields.next()) {
            let lines: u32 = lines.parse().unwrap_or(0);
            add += u64::from(lines);
            counts.insert(path.to_owned(), (lines, 0));
        }
    }
    let total = found.len();
    let files = found.into_iter().take(LISTED).map(|(path, state, untracked)| {
        let (add, del) = counts.get(&path).copied().unwrap_or_default();
        Change { path, state, untracked, add, del }
    }).collect();
    Ok(Snapshot { root, gitdir, files, total, add, del, against, off })
}

/// The state a porcelain `XY` pair or a `--name-status` letter stands for.
fn state_of(code: &str) -> State {
    if code.contains('U') || code == "AA" || code == "DD" { State::Conflicted }
    else if code == "??" || code.contains('A') { State::Added }
    else if code.contains('D') { State::Deleted }
    else { State::Modified }
}

#[derive(Default)]
struct Slot {
    /// Held while git runs, so readers that ask at once share one run.
    reading: Mutex<()>,
    last: Mutex<Option<(Instant, Answer)>>,
}

// shortcut: one entry per folder looked at, never evicted; drop the oldest if sessions visit hundreds.
static CACHE: Mutex<Option<HashMap<Source, Arc<Slot>>>> = Mutex::new(None);

fn slot(source: &Source) -> Arc<Slot> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().entry(source.clone()).or_default().clone()
}

/// The last read of `source`, if any. Never blocks on git.
pub fn latest(source: &Source) -> Option<Answer> {
    slot(source).last.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, read)| read.clone())
}

/// The repository's changes. Git runs once for everyone who asks after the same change: a read
/// that started after the watched folder last changed is handed out again. A folder nobody
/// watches, or one on another machine, is read every time. Blocks: call it off the window thread.
pub fn snapshot(source: &Source) -> Answer {
    let slot = slot(source);
    let _reading = slot.reading.lock().unwrap_or_else(|e| e.into_inner());
    let last = slot.last.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((started, Ok(seen))) = &last && source.on.is_none() {
        let changed = crate::files::last_change(&seen.root).map(|at| at.max(crate::files::last_change(&seen.gitdir).unwrap_or(at)));
        if changed.is_some_and(|at| *started > at) { return Ok(seen.clone()); }
    }
    let started = Instant::now();
    let read = read(source).map(Arc::new);
    // The same answer keeps the same `Arc`, so a reader knows there is nothing new to draw.
    let read = match (last, read) {
        (Some((_, Ok(old))), Ok(new)) if same(&old, &new) => Ok(old),
        (_, read) => read,
    };
    *slot.last.lock().unwrap_or_else(|e| e.into_inner()) = Some((started, read.clone()));
    read
}

fn same(a: &Snapshot, b: &Snapshot) -> bool {
    a.root == b.root && a.files == b.files && a.total == b.total && (a.add, a.del) == (b.add, b.del) && a.against == b.against && a.off == b.off
}

/// One file's diff, with the `whole` file as context or three lines, and whether it was too
/// large to read whole.
pub fn patch(source: &Source, snapshot: &Snapshot, file: &Change, whole: bool) -> Result<(String, bool), String> {
    let mut args: Vec<&str> = READ.to_vec();
    args.extend(snapshot.off.iter().map(String::as_str));
    args.push("diff");
    args.extend(DIFF);
    if whole { args.push("-U1000000"); }
    // A new file has nothing to compare with; a link shows as its target, never followed.
    if file.untracked || (snapshot.against.is_none() && file.state == State::Added) {
        args.extend(["--no-index", "--", "/dev/null", &file.path]);
    } else {
        args.extend(snapshot.against.as_deref());
        args.extend(["--", &file.path]);
    }
    let (_, out, cut) = run(source.on.as_deref(), &snapshot.root, &args)?;
    Ok((out, cut))
}

/// Where `folder`'s repository stood at `started_ms`, from its HEAD reflog.
pub fn since(folder: &Path, started_ms: u64) -> Result<Since, String> {
    let (top, _, ok) = git(folder, &[], &["rev-parse", "--show-toplevel"])?;
    if !ok { return Err(format!("{} is not a git repository", folder.display())); }
    let folder = PathBuf::from(top.trim_end_matches(['\r', '\n']));
    let at = format!("HEAD@{{{} +0000}}", started_ms / 1000);
    let (base, _, ok) = git(&folder, &[], &["rev-parse", "--verify", "-q", &at])?;
    // For a time before the reflog's first entry git answers with that entry's commit. That is
    // right for a clone or a new worktree, but not for the repository's first commit.
    let base = if ok && !first_commit_after(&folder, started_ms / 1000)? { base.trim().to_owned() } else { EMPTY.to_owned() };
    Ok(Since { folder, base })
}

/// Whether HEAD's reflog opens with the repository's first commit, made later than `at` (unix
/// seconds).
fn first_commit_after(folder: &Path, at: u64) -> Result<bool, String> {
    let (count, ..) = git(folder, &[], &["rev-list", "-g", "--count", "HEAD"])?;
    let Some(oldest) = count.trim().parse::<u64>().ok().and_then(|n| n.checked_sub(1)) else { return Ok(false) };
    // With `--date=unix` the entry's name is `HEAD@{<seconds>}`, unless it was asked for by number,
    // so the oldest is reached by skipping the rest.
    let (entry, ..) = git(folder, &[], &["log", "-g", "-1", "--no-show-signature", "--date=unix", "--format=%gd %gs", &format!("--skip={oldest}"), "HEAD"])?;
    let Some((date, subject)) = entry.strip_prefix("HEAD@{").and_then(|e| e.split_once("} ")) else { return Ok(false) };
    Ok(subject.starts_with("commit (initial)") && date.parse::<u64>().is_ok_and(|date| date > at))
}

impl Since {
    /// The changed files, then their diffs, cut at [`BYTES`]. Untrusted text: repository
    /// contents.
    pub fn report(&self) -> Result<String, String> {
        let dir = &self.folder;
        let off = filters_off(dir)?;
        // A submodule's work tree has filters of its own config: it is not looked into.
        let ignore = "--ignore-submodules=dirty";
        let (tracked, cut_a, ok) = git(dir, &off, &["diff", &self.base, "--name-status", "-z", "--no-renames", ignore, "--"])?;
        // Git stopped at the size limit did not fail: the list is shortened.
        if !ok && !cut_a { return Err(format!("git cannot compare {} with {}", dir.display(), self.base)); }
        let (untracked, cut_b, _) = git(dir, &off, &["ls-files", "--others", "--exclude-standard", "-z"])?;
        // A path is one line, whatever bytes it holds.
        let line = |status: &str, path: &str| format!("{status} {}\n", path.replace(char::is_control, "?"));
        let mut fields = tracked.split_terminator('\0');
        let mut files: Vec<String> = std::iter::from_fn(|| Some(line(fields.next()?, fields.next()?))).collect();
        let new: Vec<&str> = untracked.split_terminator('\0').collect();
        files.extend(new.iter().map(|path| line("?", path)));
        if files.is_empty() { return Ok(format!("No changes in {} since {}.\n", dir.display(), self.base)); }
        let mut text = format!("Everything changed in the repository {} since {}, by anyone, with what was uncommitted before. ? is untracked.\n", dir.display(), self.base);
        let more = files.len().saturating_sub(FILES);
        text.extend(files.into_iter().take(FILES));
        if more > 0 || cut_a || cut_b { text.push_str("[more files not listed]\n"); }
        let flags = ["--no-ext-diff", "--no-textconv", "--no-color"];
        let (diff, mut cut, _) = git(dir, &off, &[&["diff", &self.base, ignore][..], &flags, &["--"]].concat())?;
        text.push_str(&diff);
        // New files have no diff of their own; a symlink shows as its target, never followed.
        for path in new.iter().take(FILES) {
            if text.len() > BYTES { break; }
            let (diff, c, _) = git(dir, &off, &[&["diff", "--no-index"][..], &flags, &["--", "/dev/null", path]].concat())?;
            cut |= c;
            text.push_str(&diff);
        }
        if cut || text.len() > BYTES {
            let mut at = BYTES.min(text.len());
            while !text.is_char_boundary(at) { at -= 1; }
            text.truncate(at);
            text.push_str("\n[diff cut]\n");
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_holds_what_changed_since_the_start_and_is_bounded() {
        let dir = std::env::temp_dir().join(format!("canopy-changes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        // Commits and reflog entries are dated, so the test does not wait for the clock.
        let run = |date: u64, args: &[&str]| {
            let date = format!("{} +0000", 1_700_000_000 + date);
            assert!(std::process::Command::new("git").arg("-C").arg(&dir)
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args)
                .env("GIT_COMMITTER_DATE", &date).env("GIT_AUTHOR_DATE", &date).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap().status.success(), "{args:?}");
        };
        assert!(since(&dir, 0).unwrap_err().contains("not a git repository"));
        run(1000, &["init", "-q"]);
        std::fs::write(dir.join("kept"), "one\n").unwrap();
        run(1000, &["add", "kept"]);
        run(1000, &["commit", "-qm", "before"]);
        std::fs::write(dir.join("committed"), "by the helper\n").unwrap();
        run(3000, &["add", "committed"]);
        run(3000, &["commit", "-qm", "during"]);
        std::fs::write(dir.join("kept"), "two\n").unwrap();
        std::fs::write(dir.join("new"), "untracked line\n").unwrap();
        let since = since(&dir, 1_700_002_000_000).unwrap();
        let report = since.report().unwrap();
        for part in ["A committed", "M kept", "? new", "+by the helper", "+two", "+untracked line"] {
            assert!(report.contains(part), "{part}: {report}");
        }
        std::fs::write(dir.join("new"), "x\n".repeat(BYTES)).unwrap();
        let report = since.report().unwrap();
        assert!(report.len() < BYTES + 100 && report.ends_with("[diff cut]\n"), "{}", report.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_repository_made_after_the_start_reports_its_first_commit() {
        let dir = std::env::temp_dir().join(format!("canopy-first-commit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let run = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args)
            .env("GIT_COMMITTER_DATE", "1700001000 +0000").env("GIT_AUTHOR_DATE", "1700001000 +0000").output().unwrap().status.success(), "{args:?}");
        run(&["init", "-q"]);
        std::fs::write(dir.join("first"), "by the helper\n").unwrap();
        run(&["add", "first"]);
        run(&["commit", "-qm", "first"]);
        let before = since(&dir, 1_700_000_500_000).unwrap();
        assert_eq!(before.base, EMPTY);
        let report = before.report().unwrap();
        assert!(report.contains("A first") && report.contains("+by the helper"), "{report}");
        // From the commit's own second on, it was there.
        assert!(since(&dir, 1_700_001_000_000).unwrap().report().unwrap().starts_with("No changes"));
        // A worktree or a clone made after the start has a younger reflog, not younger files.
        run(&["worktree", "add", "-q", "--detach", "worktree"]);
        run(&["clone", "-q", ".", "clone"]);
        for copy in ["worktree", "clone"] {
            let report = since(&dir.join(copy), 1_700_000_500_000).unwrap().report().unwrap();
            assert!(report.starts_with("No changes"), "{copy}: {report}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_snapshot_counts_every_kind_of_change_once() {
        let dir = std::env::temp_dir().join(format!("canopy-snapshot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let run = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap().status.success(), "{args:?}");
        let source = Source { folder: dir.to_string_lossy().into_owned(), on: None, base: None };
        assert_eq!(snapshot(&source).unwrap_err(), "Not a git repository");
        run(&["init", "-q"]);
        std::fs::write(dir.join("staged"), "a\nb\n").unwrap();
        run(&["add", "staged"]);
        let read = |source: &Source| {
            let read = snapshot(source).unwrap();
            let files: Vec<_> = read.files.iter().map(|f| (f.path.clone(), f.state.mark(), f.add, f.del)).collect();
            (read.clone(), files)
        };
        let (unborn, files) = read(&source);
        assert_eq!((unborn.against.as_deref(), files), (None, vec![("staged".into(), "A", 2, 0)]));
        assert!(patch(&source, &unborn, &unborn.files[0], true).unwrap().0.contains("+b"));
        std::fs::write(dir.join("gone"), "x\n").unwrap();
        std::fs::write(dir.join("binary"), [0u8, 1, 2]).unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "one"]);
        std::fs::remove_file(dir.join("gone")).unwrap();
        std::fs::write(dir.join("staged"), "a\nc\n").unwrap();
        std::fs::write(dir.join("binary"), [0u8, 3]).unwrap();
        std::fs::write(dir.join("new file"), "one\ntwo").unwrap();
        std::fs::write(dir.join("empty"), "").unwrap();
        let (now, files) = read(&source);
        assert_eq!(files, vec![("binary".into(), "M", 0, 0), ("empty".into(), "A", 0, 0), ("gone".into(), "D", 0, 1), ("new file".into(), "A", 2, 0), ("staged".into(), "M", 1, 1)]);
        assert_eq!((now.add, now.del, now.total), (3, 2, 5));
        for (file, holds) in now.files.iter().zip(["Binary files", "new file", "-x", "+two", "+c"]) {
            let (patch, cut) = patch(&source, &now, file, true).unwrap();
            assert!(patch.contains(holds) && !cut, "{}: {patch}", file.path);
        }
        assert!(Arc::ptr_eq(&now, &snapshot(&source).unwrap()), "the same answer is the same read");

        // A rename is one file gone and one added; a conflict says so.
        run(&["add", "."]);
        run(&["commit", "-qm", "two"]);
        run(&["checkout", "-qb", "other"]);
        std::fs::write(dir.join("staged"), "theirs\n").unwrap();
        run(&["commit", "-qam", "theirs"]);
        run(&["checkout", "-q", "-"]);
        std::fs::write(dir.join("staged"), "ours\n").unwrap();
        run(&["commit", "-qam", "ours"]);
        assert!(!std::process::Command::new("git").arg("-C").arg(&dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "merge", "other"]).output().unwrap().status.success());
        run(&["mv", "new file", "renamed"]);
        let (merging, files) = read(&source);
        let marks: Vec<_> = files.iter().map(|f| (f.0.as_str(), f.1)).collect();
        assert_eq!(marks, vec![("new file", "D"), ("renamed", "A"), ("staged", "U")]);
        let conflicted = merging.files.iter().find(|f| f.path == "staged").unwrap();
        assert!(patch(&source, &merging, conflicted, true).unwrap().0.contains("theirs"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_very_large_change_is_shortened_not_refused() {
        let dir = std::env::temp_dir().join(format!("canopy-large-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let run = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args)
            .output().unwrap().status.success(), "{args:?}");
        run(&["init", "-q"]);
        // The list of names alone is far over the limit, and more than a pipe holds.
        for n in 0..1500 { std::fs::write(dir.join(format!("{n:0>200}")), "x\n").unwrap(); }
        run(&["add", "."]);
        run(&["commit", "-qm", "many"]);
        let report = Since { folder: dir.clone(), base: EMPTY.to_owned() }.report().unwrap();
        assert!(report.contains("[more files not listed]") && report.ends_with("[diff cut]\n"), "{}", report.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `git diff` runs the clean and process programs a repository's config names; ours never do.
    #[cfg(unix)]
    #[test]
    fn a_report_runs_no_filter_of_the_repository() {
        let dir = std::env::temp_dir().join(format!("canopy-filters-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let run = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"]).args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap().status.success(), "{args:?}");
        run(&["init", "-q"]);
        std::fs::write(dir.join("cleaned"), "one\n").unwrap();
        std::fs::write(dir.join("processed"), "one\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "before"]);
        std::fs::write(dir.join(".gitattributes"), "cleaned filter=c\nprocessed filter=p\n").unwrap();
        let marker = |name: &str| dir.join(".git").join(name);
        run(&["config", "filter.c.clean", &format!("touch '{}'; cat", marker("clean").display())]);
        run(&["config", "filter.c.required", "true"]);
        run(&["config", "filter.p.process", &format!("touch '{}'", marker("process").display())]);
        std::fs::write(dir.join("cleaned"), "two\n").unwrap();
        std::fs::write(dir.join("processed"), "two\n").unwrap();
        let report = since(&dir, u64::MAX / 2).unwrap().report().unwrap();
        assert!(report.contains("+two"), "{report}");
        let source = Source { folder: dir.to_string_lossy().into_owned(), on: None, base: None };
        let read = snapshot(&source).unwrap();
        for file in &read.files { patch(&source, &read, file, true).unwrap(); }
        assert!(!marker("clean").exists() && !marker("process").exists(), "a filter ran");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
