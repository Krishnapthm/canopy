//! L1: in-process term search over cards, notes, journals and threads. Scratch is private and
//! never searched. Superseded notes are skipped.

use super::{NoteStatus, Store, Note};
use std::path::Path;

/// One search result: the file (relative) and a short line that matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit { pub file: String, pub snippet: String }

const TOP: usize = 5;
const SNIPPET: usize = 160;
/// Past this much of one file, search stops reading it.
const FILE_LIMIT: usize = 256 * 1024;

impl Store {
    // shortcut: linear scan, upgrade to SQLite FTS5 past ~50 MB or 50 ms
    /// The best 5 files for these terms (case-insensitive, any term), best first. A file's score is the
    /// number of distinct terms it has, then how often they occur; ties go by path.
    pub fn search(&self, terms: &str) -> Vec<Hit> {
        let terms: Vec<String> = terms.split_whitespace().map(str::to_lowercase).collect();
        if terms.is_empty() { return vec![]; }
        let mut scored: Vec<(usize, usize, String, String)> = vec![];
        for (rel, _) in self.list() {
            let top = rel.split('/').next().unwrap_or("");
            let searchable = matches!(top, "profile.md" | "projects" | "notes" | "journal" | "threads");
            if !searchable || !(rel.ends_with(".md") || rel.ends_with(".jsonl")) { continue; }
            let text = read_capped(&self.root().join(&rel));
            if top == "notes" && Note::parse(&text, "").status == NoteStatus::Superseded { continue; }
            let lower = text.to_lowercase();
            let distinct = terms.iter().filter(|t| lower.contains(t.as_str())).count();
            if distinct == 0 { continue; }
            let hits: usize = terms.iter().map(|t| lower.matches(t.as_str()).count()).sum();
            let line = text.lines().find(|l| { let l = l.to_lowercase(); terms.iter().any(|t| l.contains(t.as_str())) }).unwrap_or("");
            scored.push((distinct, hits, rel, snippet(line)));
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        scored.into_iter().take(TOP).map(|(_, _, file, snippet)| Hit { file, snippet }).collect()
    }
}

fn read_capped(path: &Path) -> String {
    use std::io::Read;
    let mut buf = vec![];
    if let Ok(f) = std::fs::File::open(path) { let _ = f.take(FILE_LIMIT as u64).read_to_end(&mut buf); }
    String::from_utf8_lossy(&buf).into_owned()
}

fn snippet(line: &str) -> String {
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= SNIPPET { line } else { line.chars().take(SNIPPET).collect::<String>() + "..." }
}
