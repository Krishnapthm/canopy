//! Quick command terminals: started headless by defaults/mods/quick-commands,
//! marked with the `canopy.command` label (see docs/wiki/Quick-Commands.md).

/// The display name when `labels` mark a quick command terminal, else None.
/// Falls back to "command" when `canopy.command.name` is missing or empty.
pub fn quick_command(labels: &serde_json::Value) -> Option<&str> {
    labels["canopy.command"].as_str().filter(|s| !s.is_empty())?;
    Some(
        labels["canopy.command.name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("command"),
    )
}

/// A saved command, read from quick-commands.json.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Saved {
    pub id: String,
    pub name: String,
}

/// The saved commands in `path`, or none when the file is missing or invalid
/// (the in-app dropdown is where a bad file is reported).
pub fn saved(path: &std::path::Path) -> Vec<Saved> {
    #[derive(serde::Deserialize)]
    struct File { commands: Vec<Saved> }
    std::fs::read_to_string(path).ok()
        .and_then(|text| serde_json::from_str::<File>(&text).ok())
        .map_or_else(Vec::new, |file| file.commands)
}

/// What a saved command is doing, from its live terminals.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// No terminal yet.
    Off,
    /// A job runs in `terminal`; `since_ms` is when Canopy started it, if it stamped it.
    Running { terminal: String, since_ms: Option<u64> },
    /// The job ended and its shell is still open.
    Done { terminal: String },
}

/// Whether a job (not just the shell) is in the foreground. Mirrors `running` in the mod.
fn busy(t: &serde_json::Value) -> bool {
    let fg = &t["foreground"];
    if fg.is_null() || fg == &serde_json::json!(false) { return false; }
    match (fg["pid"].as_i64(), t["pid"].as_i64()) {
        (Some(job), Some(shell)) => job != shell,
        _ => t["program"]["shell"] == false,
    }
}

/// The state of command `id`: a running terminal in any space wins, else the oldest one.
pub fn state_of(terminals: &[serde_json::Value], id: &str) -> State {
    let mine = || terminals.iter().filter(|t| t["state"] == "live" && t["labels"]["canopy.command"] == id);
    if let Some(t) = mine().find(|t| busy(t)) {
        let since_ms = t["labels"]["canopy.command.started"].as_str().and_then(|s| s.parse().ok()).filter(|ms| *ms > 0);
        return State::Running { terminal: t["address"].as_str().unwrap_or_default().into(), since_ms };
    }
    match mine().min_by_key(|t| t["created_ms"].as_u64().unwrap_or(u64::MAX)) {
        Some(t) => State::Done { terminal: t["address"].as_str().unwrap_or_default().into() },
        None => State::Off,
    }
}

/// How many quick command terminals have a job running, across all spaces (the strip button's badge).
pub fn running_count(terminals: &[serde_json::Value]) -> usize {
    terminals.iter().filter(|t| t["state"] == "live" && quick_command(&t["labels"]).is_some() && busy(t)).count()
}

/// "Running for 12 min", for a job started at `since_ms`.
pub fn running_for(since_ms: u64, now_ms: u64) -> String {
    let s = now_ms.saturating_sub(since_ms) / 1000;
    match s {
        0..60 => format!("Running for {s} sec"),
        60..3600 => format!("Running for {} min", s / 60),
        _ => format!("Running for {} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// How the menu bar lists the commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Section,
    Submenu,
    Hidden,
}

/// Resolves `quick_commands.menu_bar` for `count` saved commands. Nothing saved shows nothing.
pub fn placement(mode: crate::settings::QuickMenu, count: usize, submenu_after: u8) -> Placement {
    use crate::settings::QuickMenu;
    match mode {
        _ if count == 0 => Placement::Hidden,
        QuickMenu::Off => Placement::Hidden,
        QuickMenu::Section => Placement::Section,
        QuickMenu::Submenu => Placement::Submenu,
        QuickMenu::Auto if count > usize::from(submenu_after.min(20)) => Placement::Submenu,
        QuickMenu::Auto => Placement::Section,
    }
}

#[cfg(test)]
mod tests {
    use super::quick_command;
    use serde_json::{Value, json};

    /// Reads the display name from a marked terminal.
    #[test]
    fn returns_the_command_name() {
        let labels = json!({"canopy.command":"api","canopy.command.name":"compose up"});
        assert_eq!(quick_command(&labels), Some("compose up"));
    }

    /// Requires a non-empty command ID even if a display name is present.
    #[test]
    fn requires_a_command_id() {
        assert_eq!(quick_command(&json!({"canopy.command.name":"compose up"})), None);
        assert_eq!(quick_command(&json!({"canopy.command":""})), None);
        assert_eq!(quick_command(&Value::Null), None);
    }

    /// Uses a default name when the display label is missing or empty.
    #[test]
    fn falls_back_to_command() {
        assert_eq!(quick_command(&json!({"canopy.command":"api"})), Some("command"));
        assert_eq!(quick_command(&json!({"canopy.command":"api","canopy.command.name":""})), Some("command"));
    }
    /// A job in the foreground is running, an idle shell is done, and no terminal is off.
    #[test]
    fn state_follows_the_foreground_job() {
        let term = |addr: &str, created: u64, fg: i64| json!({"address":addr,"state":"live","created_ms":created,"pid":10,
            "foreground":{"pid":fg},"labels":{"canopy.command":"api","canopy.command.started":"5000"}});
        assert_eq!(super::state_of(&[], "api"), super::State::Off);
        let idle = term("t1", 1, 10);
        assert_eq!(super::state_of(&[idle.clone()], "api"), super::State::Done { terminal: "t1".into() });
        let busy = term("t2", 2, 11);
        assert_eq!(super::state_of(&[idle, busy], "api"), super::State::Running { terminal: "t2".into(), since_ms: Some(5000) });
        assert_eq!(super::state_of(&[term("t3", 1, 11)], "web"), super::State::Off);
    }

    /// The badge counts only live command terminals with a job running.
    #[test]
    fn running_count_counts_busy_command_terminals() {
        let t = |fg: i64, command: bool| json!({"state":"live","pid":10,"foreground":{"pid":fg},
            "labels": if command { json!({"canopy.command":"api"}) } else { json!({}) }});
        assert_eq!(super::running_count(&[t(11, true), t(10, true), t(11, false), t(12, true)]), 2);
    }

    /// The run time is worded in seconds, minutes, then hours.
    #[test]
    fn running_for_words_the_time() {
        assert_eq!(super::running_for(1000, 13_000), "Running for 12 sec");
        assert_eq!(super::running_for(0, 12 * 60_000), "Running for 12 min");
        assert_eq!(super::running_for(0, 3 * 3_600_000 + 5 * 60_000), "Running for 3 h 5 min");
        assert_eq!(super::running_for(9, 3), "Running for 0 sec");
    }

    /// Auto lists up to submenu_after commands directly, then moves them into a submenu.
    #[test]
    fn placement_switches_to_a_submenu_after_the_limit() {
        use crate::settings::QuickMenu as M;
        use super::Placement as P;
        assert_eq!(super::placement(M::Auto, 2, 2), P::Section);
        assert_eq!(super::placement(M::Auto, 3, 2), P::Submenu);
        assert_eq!(super::placement(M::Section, 9, 2), P::Section);
        assert_eq!(super::placement(M::Submenu, 1, 2), P::Submenu);
        assert_eq!(super::placement(M::Off, 3, 2), P::Hidden);
        assert_eq!(super::placement(M::Auto, 0, 2), P::Hidden);
    }
}
