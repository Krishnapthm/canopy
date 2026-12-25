//! Everything changed in the repository a helper was started in since it started, by anyone:
//! the files and diff, read with git and never written. `canopy changes <terminal>` and the orchestrator's `look` print
//! [`Since::report`]; the Changes pane draws the same [`Since`] from its `folder` and `base`
//! props (defaults/mods/changes).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;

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

/// Git's output up to [`BYTES`], whether it was cut, and whether git exited well. It takes no
/// lock and refreshes no index. `off` is [`filters_off`], for calls that read the work tree.
fn git(folder: &Path, off: &[String], args: &[&str]) -> Result<(String, bool, bool), String> {
    let mut child = crate::spawn::command("git").arg("-C").arg(folder)
        .args(["--no-optional-locks", "--literal-pathspecs", "-c", "core.fsmonitor=false", "-c", "diff.autoRefreshIndex=false"])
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
/// repository's config names. defaults/mods/changes/main.js does the same.
fn filters_off(folder: &Path) -> Result<Vec<String>, String> {
    let (names, cut, _) = git(folder, &[], &["config", "-z", "--name-only", "--get-regexp", r"^filter\..*\.(clean|smudge|process|required)$"])?;
    let mut off = vec![];
    for name in names.split_terminator('\0') {
        // `-c` splits at the first `=`, so such a name cannot be overridden.
        if cut || name.contains('=') { return Err("this repository's git filters cannot be turned off, so its changes are not read".into()); }
        off.extend(["-c".to_owned(), format!("{name}={}", if name.ends_with(".required") { "false" } else { "" })]);
    }
    Ok(off)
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
        assert!(!marker("clean").exists() && !marker("process").exists(), "a filter ran");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
