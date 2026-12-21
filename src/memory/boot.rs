//! L0: what the orchestrator reads at every session start, inside `memory.boot_budget`.

use super::{Card, ProjectSlug, Store};
use chrono::NaiveDate;

/// Tokens as this module counts them: characters / 4, rounded up.
#[cfg(test)]
pub fn tokens(text: &str) -> usize { text.chars().count().div_ceil(4) }

/// The three lines every L0 packet ends its header with.
pub const HOW: &str = "Memory is plain files. Look things up with `canopy memory search <terms>` and `canopy memory read <file>`; save a fact with `canopy memory remember <text>`.\n\
The profile and project card below are always loaded; notes, journals and old threads are searched, never loaded whole.\n\
Never save secrets, ID or account numbers; anything the person asked to forget stays forgotten.";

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
    /// The L0 packet: the how-memory lines, the profile, the project card and the last 3 journal
    /// digests, in that priority. Sections that do not fit are cut line by line, and lower ones
    /// are dropped, so the packet is never over `budget_tokens`. Empty sections are left out.
    pub fn boot_packet(&self, project: Option<&ProjectSlug>, today: NaiveDate, budget_tokens: usize) -> String {
        let mut sections = vec![Section { header: "How memory works".into(), body: HOW.into() }];
        let profile = self.card_text(&Card::Profile);
        if !profile.is_empty() { sections.push(Section { header: "Profile".into(), body: profile }); }
        if let Some(p) = project {
            let card = self.card_text(&Card::Project(p.clone()));
            if !card.is_empty() { sections.push(Section { header: format!("Project {p}"), body: card }); }
        }
        for date in self.journal_dates(today).into_iter().filter(|d| !self.journal_digest(d).is_empty()).take(3) {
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
