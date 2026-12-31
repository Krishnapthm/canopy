//! What an agent's `canopy run` did, on its terminal pane (`run.activity`): a pill that lists the
//! steps when clicked, or one toast. A run under way shows nothing.
use super::*;
use crate::menu::Item;
use crate::settings::RunActivity;

/// The last run of one terminal, until its next run or until the user opens it.
pub(in crate::window) struct Activity {
    failed: bool,
    text: String,
    steps: Vec<String>,
}

impl Activity {
    /// Reads a finished run's result (src/control.rs). Every string in it is shown as text.
    fn of(result: &Value) -> Option<Self> {
        let rows = result["steps"].as_array().filter(|rows| !rows.is_empty())?;
        let stopped = rows.iter().position(|row| !row["error"].is_null());
        let steps = rows.iter().enumerate().map(|(i, row)| {
            let target = row["target"].as_str().map_or_else(String::new, |t| format!(" {t}"));
            let outcome = match (row["skipped"] == true, row["asked"] == true, row["error"].as_str()) {
                (true, ..) => "skipped".to_owned(),
                (_, true, _) => "asked you".to_owned(),
                (.., Some(why)) => format!("failed: {why}"),
                (.., None) => "ok".to_owned(),
            };
            format!("{}. {}{target}: {outcome}", i + 1, row["do"].as_str().unwrap_or("?"))
        }).collect();
        let text = match stopped {
            Some(at) => format!("stopped at step {}", at + 1),
            None if rows.len() == 1 => "1 step".to_owned(),
            None => format!("{} steps", rows.len()),
        };
        Some(Self { failed: stopped.is_some(), text, steps })
    }
}

impl AppWindow {
    /// A run of `terminal`'s began or ended: the pane shows the latest finished one only.
    pub(in crate::window) fn run_activity(&mut self, terminal: &str, result: Option<&Value>, window: &mut Window, cx: &mut Context<Self>) {
        let cleared = self.activity.remove(terminal).is_some();
        let activity = result.and_then(Activity::of);
        match (self.person.run_activity, activity) {
            (RunActivity::Pill, Some(activity)) => { self.activity.insert(terminal.to_owned(), activity); }
            (RunActivity::Toast, Some(activity)) if !(window.is_window_active() && self.pane_in_view(terminal)) => {
                let title = format!("{}: {}", self.terminal_name(terminal), activity.text);
                let body = activity.failed.then(|| activity.steps.iter().find(|s| s.contains(": failed: ") || s.ends_with(": asked you")).cloned()).flatten();
                let level = if activity.failed { Level::Warning } else { Level::Info };
                self.toast(Toast { title, body, level, action: Some(("agent.focus".into(), json!({"terminal": terminal}))) }, window, cx);
            }
            (RunActivity::Pill | RunActivity::Toast | RunActivity::Off, _) => {}
        }
        // Only the window draws pane headers; the terminals under them are cached.
        if cleared || self.activity.contains_key(terminal) { cx.notify(); }
    }

    /// The pill's words and whether the run stopped.
    pub(super) fn activity_pill(&self, terminal: &str) -> Option<(&str, bool)> {
        self.activity.get(terminal).map(|a| (a.text.as_str(), a.failed))
    }

    /// Lists the steps in the list menu and takes the pill away: the user has seen it.
    pub(super) fn open_activity(&mut self, terminal: &str, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(activity) = self.activity.remove(terminal) else { return };
        let items = activity.steps.into_iter().map(Item::heading).collect();
        self.open_list_menu(items, Some(at), window, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Activity, json};

    #[test]
    fn the_pill_says_how_a_run_ended() {
        let ok = Activity::of(&json!({"ok":true,"steps":[{"do":"open","target":"p1"},{"do":"shot","target":"p1"},{"do":"list"}]})).unwrap();
        assert_eq!((ok.text.as_str(), ok.failed, ok.steps[2].as_str()), ("3 steps", false, "3. list: ok"));
        let failed = Activity::of(&json!({"ok":false,"steps":[{"do":"open"},{"do":"send","target":"t2","error":"no <b>"},{"do":"shot","skipped":true}]})).unwrap();
        assert_eq!((failed.text.as_str(), failed.failed), ("stopped at step 2", true));
        assert_eq!(failed.steps, ["1. open: ok", "2. send t2: failed: no <b>", "3. shot: skipped"]);
        let asked = Activity::of(&json!({"steps":[{"do":"close","error":"asking","asked":true}]})).unwrap();
        assert_eq!(asked.steps, ["1. close: asked you"]);
        assert!(Activity::of(&json!({"steps":[]})).is_none());
    }
}
