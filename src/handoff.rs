//! The handoff packet: what a thread's new brain reads first when the brain changes, so it can
//! carry on without a gap. Pure text assembly: the window gathers the facts (memory boot packet,
//! open work), src/chat.rs decides when a handoff happens. See docs/site/content/models.md.

use crate::memory::tokens;
use crate::thread::{Entry, Stamped, transcript_text, turns_start};

/// The share of the new brain's context window the packet may fill.
const WINDOW_PERCENT: usize = 25;

/// A helper the orchestrator started and that is still running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Helper {
    pub name: String,
    pub terminal: String,
    pub state: String,
}

/// What is still going on in the thread. Each list is left out of the packet when empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenWork {
    pub helpers: Vec<Helper>,
    /// Device leases the helpers hold, as (pane, holder terminal).
    pub leases: Vec<(String, String)>,
    /// Approvals the previous brain was waiting on when it was stopped, as (tool, detail).
    pub approvals: Vec<(String, String)>,
}

impl OpenWork {
    fn section(&self) -> Option<String> {
        let mut lines: Vec<String> = self.helpers.iter().map(|h| format!("- helper {} ({}): {}", h.name, h.terminal, h.state)).collect();
        lines.extend(self.leases.iter().map(|(pane, holder)| format!("- {pane} is leased to {holder}")));
        lines.extend(self.approvals.iter().map(|(tool, detail)| format!("- the previous brain was waiting for the person to answer: {tool}: {detail}")));
        (!lines.is_empty()).then(|| format!("## Open work\n{}", lines.join("\n")))
    }
}

/// Everything a packet is made of.
pub struct Handoff<'a> {
    /// The memory boot packet of the thread's project; empty when memory is off.
    pub boot: &'a str,
    pub summary: &'a str,
    /// The thread's entries after the summary's fold point, oldest first.
    pub entries: &'a [Stamped],
    pub work: &'a OpenWork,
    /// The previous brain, as the person sees it.
    pub from: &'a str,
}

impl Handoff<'_> {
    /// The packet for a brain with `window` tokens of context. The last turns go in word for word,
    /// as many as fit in a quarter of the window: older ones are dropped first. The boot packet, the
    /// summary, the open work and the closing line always stay. `turns` false leaves the turns out
    /// (a brain that is sent the history anyway).
    /// It is never more than `bytes` long, for a brain that takes it in an argument.
    // shortcut: when the boot packet, summary and open work alone pass the budget (a window under
    // a few thousand tokens), the packet is over it by that much; upgrade to trimming the summary.
    pub fn packet(&self, window: usize, turns: bool, bytes: usize) -> String {
        let budget = window * WINDOW_PERCENT / 100;
        let count = if turns { self.entries.iter().filter(|e| matches!(e.entry, Entry::User { .. })).count() } else { 0 };
        let build = |keep: usize| {
            let mut parts = vec![];
            if !self.boot.trim().is_empty() { parts.push(self.boot.trim().to_owned()); }
            if !self.summary.trim().is_empty() { parts.push(format!("## Summary so far\n{}", self.summary.trim())); }
            let text = transcript_text(&self.entries[turns_start(self.entries, keep)..], usize::MAX);
            if keep > 0 && !text.is_empty() { parts.push(format!("## Latest turns\n{text}")); }
            parts.extend(self.work.section());
            parts.push(format!("You are taking over this thread from {}. Continue; do not restart finished work.", self.from));
            parts.join("\n\n")
        };
        let packet = (1..=count).rev().map(build).find(|p| tokens(p) <= budget && p.len() <= bytes).unwrap_or_else(|| build(0));
        fit(packet, bytes)
    }
}

/// `text` cut to at most `bytes` on a character, keeping its last paragraph: the line that says
/// what to do with the rest.
pub fn fit(mut text: String, bytes: usize) -> String {
    if text.len() <= bytes { return text; }
    let last = text.rfind("\n\n").map(|at| text[at..].to_owned()).filter(|last| last.len() < bytes).unwrap_or_default();
    text.truncate(text.floor_char_boundary(bytes - last.len()));
    text + &last
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(entry: Entry) -> Stamped { Stamped { ts: 0, entry } }
    fn turn(n: usize, filler: &str) -> Vec<Stamped> {
        vec![
            entry(Entry::User { text: format!("question {n}{filler}") }),
            entry(Entry::Tool { name: "Bash".into(), summary: "canopy pane list".into(), ok: Some(true) }),
            entry(Entry::Assistant { text: format!("answer {n}"), brain: "claude".into() }),
        ]
    }
    fn work() -> OpenWork {
        OpenWork {
            helpers: vec![Helper { name: "fixer".into(), terminal: "t3".into(), state: "working".into() }],
            leases: vec![("p7".into(), "t3".into())],
            approvals: vec![("Bash".into(), "git push".into())],
        }
    }
    const CLOSING: &str = "You are taking over this thread from Claude. Continue; do not restart finished work.";

    #[test]
    fn the_packet_is_the_boot_packet_summary_turns_open_work_and_the_closing_line() {
        let entries: Vec<Stamped> = (1..=2).flat_map(|n| turn(n, "")).collect();
        let work = work();
        let h = Handoff { boot: "# Canopy memory\n\n## Profile\nLikes small diffs.\n", summary: "Login page done.\n", entries: &entries, work: &work, from: "Claude" };
        assert_eq!(h.packet(200_000, true, usize::MAX), "\
# Canopy memory

## Profile
Likes small diffs.

## Summary so far
Login page done.

## Latest turns
User: question 1
[Bash: canopy pane list]
Orchestrator (claude): answer 1
User: question 2
[Bash: canopy pane list]
Orchestrator (claude): answer 2

## Open work
- helper fixer (t3): working
- p7 is leased to t3
- the previous brain was waiting for the person to answer: Bash: git push

You are taking over this thread from Claude. Continue; do not restart finished work.");
    }

    #[test]
    fn empty_sections_are_left_out() {
        let work = OpenWork::default();
        let h = Handoff { boot: "", summary: "  ", entries: &[], work: &work, from: "Claude" };
        assert_eq!(h.packet(200_000, true, usize::MAX), CLOSING);
        let entries = turn(1, "");
        let h = Handoff { boot: "", summary: "", entries: &entries, work: &work, from: "Claude" };
        let p = h.packet(200_000, false, usize::MAX);
        assert!(!p.contains("Latest turns") && !p.contains("Open work") && p.ends_with(CLOSING), "{p}");
    }

    /// However large the window, the packet keeps to the bytes it is given, on a character.
    #[test]
    fn the_packet_keeps_to_its_bytes() {
        let entries: Vec<Stamped> = (1..=20).flat_map(|n| turn(n, &"é".repeat(2000))).collect();
        let work = work();
        let boot = "é".repeat(200);
        let h = Handoff { boot: &boot, summary: "Short.", entries: &entries, work: &work, from: "Claude" };
        let p = h.packet(1_000_000, true, 30_000);
        assert!(p.len() <= 30_000 && p.contains("question 20") && p.ends_with(CLOSING), "{}", p.len());
        // Not even the parts that always stay fit.
        let p = h.packet(1_000_000, true, 301);
        assert!(p.len() <= 301 && p.ends_with(CLOSING), "{p}");
    }

    /// A small window drops the oldest turns first; the open work and closing line always stay.
    #[test]
    fn the_packet_fits_each_brains_budget_by_dropping_older_turns() {
        let entries: Vec<Stamped> = (1..=20).flat_map(|n| turn(n, &"x".repeat(2000))).collect();
        let work = work();
        let h = Handoff { boot: "# Canopy memory\n", summary: "Short.", entries: &entries, work: &work, from: "Claude" };
        let mut kept = vec![];
        for window in [8_000, 16_000, 32_000, 128_000] {
            let p = h.packet(window, true, usize::MAX);
            assert!(tokens(&p) <= window / 4, "window {window}: {} tokens", tokens(&p));
            assert!(p.contains("## Open work") && p.ends_with(CLOSING));
            kept.push(p.matches("User: question").count());
            // What stays is the newest turns.
            if kept.last() != Some(&20) { assert!(p.contains("question 20") && !p.contains("question 1x")); }
        }
        assert!(kept.windows(2).all(|w| w[0] < w[1]) && kept[3] == 20, "{kept:?}");
        // A window too small for any turn keeps none, and still ends with the closing line.
        let p = h.packet(1_000, true, usize::MAX);
        assert!(!p.contains("question") && !p.contains("Latest turns") && p.contains("## Open work") && p.ends_with(CLOSING));
    }
}
