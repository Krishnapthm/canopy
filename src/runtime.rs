//! The runtime the control API stands on: start, stop, list, read, message and label terminals,
//! and follow events. Today there is one implementation, herdr-core through `hc::Core`. Canopy
//! core can implement the same trait later, and agents and the skill never notice which runs.
//!
//! New control code (pane list, groups, roles, agent.stop) goes through this trait. Older call
//! sites still call `Core` directly; they move over when they are next touched.

use crate::hc::Core;
use serde_json::{Value, json};
use std::time::Duration;

/// Not every method has a caller yet: the trait is the whole surface Canopy core must provide.
#[allow(dead_code)]
pub trait Runtime {
    /// Starts a program in a new terminal and returns its address.
    fn run(&self, argv: Vec<String>, cwd: Option<String>, labels: Value) -> Result<String, String>;
    /// Ends a terminal (and the helpers it started, unless they outlive it).
    fn kill(&self, terminal: &str) -> Result<(), String>;
    /// Every terminal's record: address, state, parent, labels.
    fn list(&self) -> Result<Vec<Value>, String>;
    /// The last `lines` lines of a terminal's screen and scrollback.
    fn read(&self, terminal: &str, lines: u32) -> Result<String, String>;
    /// Types `text` into a terminal and presses Enter.
    fn send(&self, terminal: &str, text: &str) -> Result<(), String>;
    /// Sets labels; an empty value removes one.
    fn label(&self, terminal: &str, labels: Value) -> Result<(), String>;
    /// A subscription to terminal events: the snapshot to apply them to.
    fn events(&self) -> Result<Value, String>;
}

impl Runtime for Core {
    fn run(&self, argv: Vec<String>, cwd: Option<String>, labels: Value) -> Result<String, String> {
        Core::run(self, argv, cwd, labels, None, None, Value::Null).map_err(|e| format!("{e:#}"))
    }
    fn kill(&self, terminal: &str) -> Result<(), String> {
        self.call("terminal.kill", json!({"terminal": terminal})).map(|_| ()).map_err(|e| format!("{e:#}"))
    }
    fn list(&self) -> Result<Vec<Value>, String> {
        let reply = self.call("terminal.list", json!({})).map_err(|e| format!("{e:#}"))?;
        let list = reply.get("terminals").unwrap_or(&reply);
        Ok(list.as_array().cloned().unwrap_or_default())
    }
    fn read(&self, terminal: &str, lines: u32) -> Result<String, String> {
        let reply = self.call("terminal.read", json!({"terminal": terminal, "lines": lines})).map_err(|e| format!("{e:#}"))?;
        Ok(reply["text"].as_str().unwrap_or_default().to_owned())
    }
    fn send(&self, terminal: &str, text: &str) -> Result<(), String> {
        // The core's message path is its CLI (`hc send`); there is no RPC Canopy relies on.
        send_cli(terminal, text)
    }
    fn label(&self, terminal: &str, labels: Value) -> Result<(), String> {
        self.call("terminal.label", json!({"terminal": terminal, "labels": labels})).map(|_| ()).map_err(|e| format!("{e:#}"))
    }
    fn events(&self) -> Result<Value, String> {
        self.call("events.subscribe", json!({})).map_err(|e| format!("{e:#}"))
    }
}

/// `hc send <terminal> <text>`, from any process.
pub(crate) fn send_cli(terminal: &str, text: &str) -> Result<(), String> {
    send_cli_within(terminal, text, Duration::from_secs(10))
}

/// [`send_cli`] waiting up to `limit`.
pub(crate) fn send_cli_within(terminal: &str, text: &str, limit: Duration) -> Result<(), String> {
    let (code, _out, err) = crate::wire::hc(&["send", terminal, "--", text], limit)?;
    if code == 0 { Ok(()) } else { Err(crate::wire::hc_message(&err)) }
}

/// [`send_cli`] in the name of `from` (none: the user): the core tags the message with its sender.
pub(crate) fn send_as(from: Option<&str>, terminal: &str, text: &str) -> Result<(), String> {
    let (code, _out, err) = crate::wire::hc_as(from, &["send", terminal, "--", text], Duration::from_secs(10))?;
    if code == 0 { Ok(()) } else { Err(crate::wire::hc_message(&err)) }
}

/// `hc interrupt <terminal>`: cancels the program's turn. Ok only when the core saw it stop.
pub(crate) fn interrupt_cli(terminal: &str) -> Result<(), String> {
    let (code, out, err) = crate::wire::hc(&["interrupt", "--json", terminal], Duration::from_secs(15))?;
    if code == 0 { interrupted(&out) } else { Err(crate::wire::hc_message(&err)) }
}

/// What `hc interrupt --json` saw.
fn interrupted(out: &str) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Outcome { Stopped, Exited, StillWorking, Unknown }
    #[derive(serde::Deserialize)]
    struct Reply { outcome: Outcome }
    match serde_json::from_str::<Reply>(out).map_err(|e| format!("the core's answer to the interrupt was not understood: {e}"))?.outcome {
        Outcome::Stopped => Ok(()),
        Outcome::Exited => Err("the agent ended instead of only stopping its turn".into()),
        Outcome::StillWorking => Err("the stop key was pressed, but the agent is still working".into()),
        Outcome::Unknown => Err("the stop key was pressed, but the agent does not report whether it stopped".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_turn_the_core_saw_stop_counts_as_interrupted() {
        let reply = |outcome: &str| interrupted(&format!(r#"{{"outcome":"{outcome}","key":"esc"}}"#));
        assert!(reply("stopped").is_ok());
        for outcome in ["exited", "still_working", "unknown", "new_word"] { assert!(reply(outcome).is_err(), "{outcome}"); }
    }

    /// A runtime in memory: proves the trait is enough to write control code against.
    struct Fake(std::cell::RefCell<Vec<(String, Value)>>);
    impl Runtime for Fake {
        fn run(&self, _: Vec<String>, _: Option<String>, _: Value) -> Result<String, String> { Ok("t9".into()) }
        fn kill(&self, _: &str) -> Result<(), String> { Ok(()) }
        fn list(&self) -> Result<Vec<Value>, String> { Ok(vec![]) }
        fn read(&self, _: &str, lines: u32) -> Result<String, String> { Ok(format!("{lines} lines")) }
        fn send(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
        fn label(&self, t: &str, labels: Value) -> Result<(), String> { self.0.borrow_mut().push((t.into(), labels)); Ok(()) }
        fn events(&self) -> Result<Value, String> { Ok(Value::Null) }
    }

    #[test]
    fn control_code_can_run_on_any_runtime() {
        let rt = Fake(Default::default());
        rt.label("t1", json!({"canopy.group": "api"})).unwrap();
        assert_eq!(rt.0.borrow()[0].0, "t1");
        assert_eq!(rt.read("t1", 20).unwrap(), "20 lines");
    }
}
