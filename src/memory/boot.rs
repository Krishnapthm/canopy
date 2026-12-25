//! L0: what the orchestrator reads at every session start, inside `memory.boot_budget`.

use super::{Card, Note, NoteStatus, ProjectSlug, Store};
use crate::settings::MemoryBoot;
use chrono::NaiveDate;

/// Tokens as this module counts them: characters / 4, rounded up.
pub fn tokens(text: &str) -> usize { text.chars().count().div_ceil(4) }

/// The three lines every L0 packet ends its header with.
pub const HOW: &str = "Memory is plain files. Look things up with `canopy memory search <terms>` and `canopy memory read <file>`; save a fact with `canopy memory remember <text>`.\n\
The profile and project card below are always loaded; notes, journals and old threads are searched, never loaded whole.\n\
Never save secrets, ID or account numbers; anything the person asked to forget stays forgotten.";

/// [`HOW`] for the orchestrator chat, which has no shell.
pub const CHAT_HOW: &str = "Search memory with look (what: memory); save a fact the user asks you to with act remember.\n\
Never save secrets, ID or account numbers; anything the user asked to forget stays forgotten.";

/// The budget for a brain with a small context: at most 1/16 of it, never below 200 tokens, never
/// above `boot_budget`. None (context unknown) keeps `boot_budget`.
pub fn scaled_budget(boot_budget: u32, context_tokens: Option<u32>) -> usize {
    let budget = boot_budget as usize;
    context_tokens.map_or(budget, |c| budget.min((c as usize / 16).max(200)))
}

struct Section { header: String, body: String }

impl Section {
    fn render(&self) -> String { format!("## {}\n{}\n", self.header, self.body.trim_end()) }
}

impl Store {
    /// One line per project card and active note: its path and first line.
    fn one_line_index(&self) -> String {
        self.list().into_iter().filter(|(rel, _)| (rel.starts_with("notes/") || rel.starts_with("projects/")) && rel.ends_with(".md")).filter_map(|(rel, _)| {
            let text = self.read(&self.root().join(&rel));
            let body = if rel.starts_with("notes/") {
                let note = Note::parse(&text, "");
                if note.status == NoteStatus::Superseded { return None; }
                note.body
            } else { text };
            let first = body.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or_default().trim_start_matches("- ");
            Some(format!("- {rel}: {}", first.chars().take(80).collect::<String>()))
        }).collect::<Vec<_>>().join("\n")
    }

    /// The L0 packet: the how-memory lines, the profile and, by `memory.boot`, a one-line index of
    /// the rest (`index`) or the project card and the last 3 journal digests (`full`), in that priority. Sections that do not fit are cut line by line, and lower ones
    /// are dropped, so the packet is never over `budget_tokens`. Empty sections are left out.
    pub fn boot_packet(&self, project: Option<&ProjectSlug>, today: NaiveDate, budget_tokens: usize, mode: MemoryBoot) -> String {
        let mut sections = vec![Section { header: "How memory works".into(), body: HOW.into() }];
        let profile = self.card_text(&Card::Profile);
        if !profile.is_empty() { sections.push(Section { header: "Profile".into(), body: profile }); }
        let full = mode == MemoryBoot::Full;
        if !full {
            let index = self.one_line_index();
            if !index.is_empty() { sections.push(Section { header: "Index".into(), body: index }); }
        }
        if let Some(p) = project.filter(|_| full) {
            let card = self.card_text(&Card::Project(p.clone()));
            if !card.is_empty() { sections.push(Section { header: format!("Project {p}"), body: card }); }
        }
        for date in self.journal_dates(today).into_iter().filter(|d| full && !self.journal_digest(d).is_empty()).take(3) {
            let lines: Vec<String> = self.journal_digest(&date).into_iter().map(|l| format!("- {l}")).collect();
            sections.push(Section { header: format!("Journal {date}"), body: lines.join("\n") });
        }
        let title = "# Canopy memory\n\n";
        let mut left = (budget_tokens * 4).saturating_sub(title.chars().count());
        let mut out = String::from(title);
        for (i, s) in sections.iter().enumerate() {
            let text = s.render() + "\n";
            let len = text.chars().count();
            if len <= left { out.push_str(&text); left -= len; continue; }
            // How memory works is never cut: it is the smallest part and says how to get the rest.
            if i == 0 { out.push_str(&text); left = 0; continue; }
            let note = "(trimmed; canopy memory read has the rest)\n";
            let head = format!("## {}\n", s.header);
            let mut room = left.saturating_sub(head.chars().count() + note.chars().count() + 1);
            let mut kept = String::new();
            for l in s.body.lines() {
                let n = l.chars().count() + 1;
                if n > room { break; }
                kept.push_str(l); kept.push('\n'); room -= n;
            }
            if !kept.is_empty() { out.push_str(&format!("{head}{kept}{note}\n")); }
            break;
        }
        out.trim_end().to_owned() + "\n"
    }
}
