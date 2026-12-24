//! Quick command terminals: started headless by defaults/mods/quick-commands,
//! marked with the `canopy.command` label (see docs/site/content/quick-commands.md).
//! Global commands come from quick-commands.json in the app home and are the only
//! ones the menu bar lists; a space's own come from `<folder>/.canopy/commands.json`.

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

/// A saved global command, read from quick-commands.json.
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
    /// The job ended with exit `code` (not an interrupt) and its shell is still open.
    Failed { terminal: String, code: i64 },
}

/// What the quick commands are doing overall: the menu bar icon and the strip button's dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Idle,
    Running,
    /// A run failed; it wins over Running because it needs the user.
    Failed,
}

/// Exit codes of a job the user interrupted (Ctrl+C, SIGTERM): stopped, not failed. Mirrors the mod.
const STOPPED: [i64; 2] = [130, 143];

/// The exit code the command's wrapper recorded for its last run (`canopy.command.exit`).
fn exit_code(t: &serde_json::Value) -> Option<i64> {
    t["labels"]["canopy.command.exit"].as_str().and_then(|s| s.parse().ok())
}

/// A finished run that ended with an error. Mirrors `failed` in the mod.
fn failed(t: &serde_json::Value) -> Option<i64> {
    exit_code(t).filter(|c| *c != 0 && !STOPPED.contains(c) && !busy(t))
}

/// A global command's terminal. Terminals from before scopes carry none and came from the global file.
fn global(t: &serde_json::Value) -> bool {
    t["labels"]["canopy.command.scope"] != "space"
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

/// The state of global command `id`: a running terminal wins, else the oldest one.
pub fn state_of(terminals: &[serde_json::Value], id: &str) -> State {
    let mine = || terminals.iter().filter(|t| t["state"] == "live" && t["labels"]["canopy.command"] == id && global(t));
    if let Some(t) = mine().find(|t| busy(t)) {
        let since_ms = t["labels"]["canopy.command.started"].as_str().and_then(|s| s.parse().ok()).filter(|ms| *ms > 0);
        return State::Running { terminal: t["address"].as_str().unwrap_or_default().into(), since_ms };
    }
    match mine().min_by_key(|t| t["created_ms"].as_u64().unwrap_or(u64::MAX)) {
        Some(t) => {
            let terminal = t["address"].as_str().unwrap_or_default().into();
            match failed(t) {
                Some(code) => State::Failed { terminal, code },
                None => State::Done { terminal },
            }
        }
        None => State::Off,
    }
}

/// Live quick command terminals, global and space ones alike.
fn commands(terminals: &[serde_json::Value]) -> impl Iterator<Item = &serde_json::Value> {
    terminals.iter().filter(|t| t["state"] == "live" && quick_command(&t["labels"]).is_some())
}

/// The overall activity across every quick command, in any space.
pub fn activity(terminals: &[serde_json::Value]) -> Activity {
    if commands(terminals).any(|t| failed(t).is_some()) { Activity::Failed }
    else if commands(terminals).any(busy) { Activity::Running }
    else { Activity::Idle }
}

/// How many space commands (not global ones) ended with an error: the menu bar's "failed in spaces" row.
pub fn failed_in_spaces(terminals: &[serde_json::Value]) -> usize {
    commands(terminals).filter(|t| !global(t) && failed(t).is_some()).count()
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

    /// A nonzero exit fails the command, an interrupt doesn't, and a space command never shows as the global one.
    #[test]
    fn state_reads_the_recorded_exit() {
        use super::State;
        let term = |exit: &str, scope: &str| json!({"address":"t1","state":"live","created_ms":1,"pid":10,"foreground":{"pid":10},
            "labels":{"canopy.command":"api","canopy.command.exit":exit,"canopy.command.scope":scope}});
        assert_eq!(super::state_of(&[term("127", "global")], "api"), State::Failed { terminal: "t1".into(), code: 127 });
        assert_eq!(super::state_of(&[term("130", "global")], "api"), State::Done { terminal: "t1".into() });
        assert_eq!(super::state_of(&[term("0", "global")], "api"), State::Done { terminal: "t1".into() });
        assert_eq!(super::state_of(&[term("1", "space")], "api"), State::Off);
        assert_eq!(super::failed_in_spaces(&[term("1", "space"), term("1", "global")]), 1);
    }

    /// A failure anywhere wins over a running job; plain terminals don't count.
    #[test]
    fn activity_puts_failures_first() {
        use super::Activity;
        let t = |fg: i64, labels: serde_json::Value| json!({"state":"live","pid":10,"foreground":{"pid":fg},"labels":labels});
        let busy = t(11, json!({"canopy.command":"api"}));
        let broken = t(10, json!({"canopy.command":"web","canopy.command.exit":"2","canopy.command.scope":"space"}));
        let plain = t(11, json!({}));
        assert_eq!(super::activity(&[plain.clone()]), Activity::Idle);
        assert_eq!(super::activity(&[plain, busy.clone()]), Activity::Running);
        assert_eq!(super::activity(&[busy, broken]), Activity::Failed);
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
