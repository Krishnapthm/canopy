//! What a helper changed: the files and diff of its folder's repository since it started, read
//! with git and never written. `canopy changes <terminal>` and the orchestrator's `look` print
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
/// lock, refreshes no index and runs no diff program of the repository's.
fn git(folder: &Path, args: &[&str]) -> Result<(String, bool, bool), String> {
    let mut child = crate::spawn::command("git").arg("-C").arg(folder)
        .args(["--no-optional-locks", "--literal-pathspecs", "-c", "core.fsmonitor=false", "-c", "diff.autoRefreshIndex=false"])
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

/// Where `folder`'s repository stood at `started_ms`, from its HEAD reflog.
pub fn since(folder: &Path, started_ms: u64) -> Result<Since, String> {
    let (top, _, ok) = git(folder, &["rev-parse", "--show-toplevel"])?;
    if !ok { return Err(format!("{} is not a git repository", folder.display())); }
    let folder = PathBuf::from(top.trim_end_matches(['\r', '\n']));
    let at = format!("HEAD@{{{} +0000}}", started_ms / 1000);
    let (base, _, ok) = git(&folder, &["rev-parse", "--verify", "-q", &at])?;
    let base = if ok { base.trim().to_owned() } else { EMPTY.to_owned() };
    Ok(Since { folder, base })
}

impl Since {
    /// The changed files, then their diffs, cut at [`BYTES`]. Untrusted text: repository
    /// contents.
    pub fn report(&self) -> Result<String, String> {
        let dir = &self.folder;
        let (tracked, cut_a, ok) = git(dir, &["diff", &self.base, "--name-status", "-z", "--no-renames", "--"])?;
        if !ok { return Err(format!("git cannot compare {} with {}", dir.display(), self.base)); }
        let (untracked, cut_b, _) = git(dir, &["ls-files", "--others", "--exclude-standard", "-z"])?;
        // A path is one line, whatever bytes it holds.
        let line = |status: &str, path: &str| format!("{status} {}\n", path.replace(char::is_control, "?"));
        let mut fields = tracked.split_terminator('\0');
        let mut files: Vec<String> = std::iter::from_fn(|| Some(line(fields.next()?, fields.next()?))).collect();
        let new: Vec<&str> = untracked.split_terminator('\0').collect();
        files.extend(new.iter().map(|path| line("?", path)));
        if files.is_empty() { return Ok(format!("No changes in {} since {}.\n", dir.display(), self.base)); }
        let mut text = format!("Changes in {} since {} (includes what was uncommitted before). ? is untracked.\n", dir.display(), self.base);
        let more = files.len().saturating_sub(FILES);
        text.extend(files.into_iter().take(FILES));
        if more > 0 || cut_a || cut_b { text.push_str("[more files not listed]\n"); }
        let flags = ["--no-ext-diff", "--no-textconv", "--no-color"];
        let (diff, mut cut, _) = git(dir, &[&["diff", &self.base][..], &flags, &["--"]].concat())?;
        text.push_str(&diff);
        // New files have no diff of their own; a symlink shows as its target, never followed.
        for path in new.iter().take(FILES) {
            if text.len() > BYTES { break; }
            let (diff, c, _) = git(dir, &[&["diff", "--no-index"][..], &flags, &["--", "/dev/null", path]].concat())?;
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
}
