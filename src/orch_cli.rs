//! `canopy group|orchestrator|agent|changes|config get|config set|send|wait|read`: the orchestrator verbs.
//! The first group are sugar over app commands on the control socket; `send`, `wait` and `read`
//! first ask the window whether the caller may (`agent.check`), then run the core's `hc` command.
//! The check guards agents from mistakes. It is not a security boundary: raw `hc` skips it.
//! docs/site/content/orchestrator.md explains them.

use serde_json::{Value, json};
use std::time::Duration;

const USAGE: &str = "usage: canopy group set <pane> <name> | group tile <name> | orchestrator set <terminal> | orchestrator clear | agent stop <terminal> | changes <terminal> | config get <key> | config set <key> <value> | send <terminal> <text> | wait <terminal> [hc wait flags] | read <terminal> [hc read flags]";

/// The app command and its arguments for a control verb.
pub(crate) fn request(args: &[String]) -> Result<(&'static str, Value), String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["group", "set", pane, name @ ..] if name.len() <= 1 => Ok(("group.set", json!({"pane": pane, "name": name.first().unwrap_or(&"")}))),
        ["group", "tile", name] => Ok(("group.tile", json!({"name": name}))),
        ["orchestrator", "set", terminal] => Ok(("orchestrator.set", json!({"terminal": terminal}))),
        ["orchestrator", "clear"] => Ok(("orchestrator.clear", json!({}))),
        ["changes", terminal] => Ok(("agent.changes", json!({"terminal": terminal}))),
        ["agent", "stop", terminal] => Ok(("agent.stop", json!({"terminal": terminal}))),
        ["config", "get", key] => Ok(("config.get", json!({"key": key}))),
        // A value that parses as JSON is JSON (true, 20, ["a"]), else text.
        ["config", "set", key, value] => Ok(("config.set", json!({"key": key, "value": serde_json::from_str::<Value>(value).unwrap_or_else(|_| json!(value))}))),
        _ => Err(USAGE.into()),
    }
}

/// What a successful verb prints.
pub(crate) fn answer(name: &str, reply: &Value) -> String {
    match name {
        "group.set" => match reply["group"].as_str() {
            Some(g) => format!("{} is in group {g}", reply["pane"].as_str().unwrap_or_default()),
            None => format!("{} is in no group", reply["pane"].as_str().unwrap_or_default()),
        },
        "group.tile" => format!("tiling group {}: {}", reply["group"].as_str().unwrap_or_default(), reply["panes"].as_array().map(|p| p.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default()),
        "orchestrator.set" | "orchestrator.clear" => match reply["orchestrator"].as_str() {
            Some(t) => format!("{t} is the orchestrator"),
            None => "no orchestrator".into(),
        },
        "agent.changes" => reply["text"].as_str().unwrap_or_default().to_owned(),
        "agent.stop" => format!("stopped {}", reply["stopped"].as_str().unwrap_or_default()),
        "config.get" | "config.set" => format!("{} = {}", reply["key"].as_str().unwrap_or_default(), reply["value"]),
        _ => "ok".into(),
    }
}

/// The lines `canopy pane list` prints: one per pane, then each terminal's recent output.
pub(crate) fn pane_list(reply: &Value) -> String {
    let mut out = String::new();
    let text = |v: &Value| v.as_str().map(str::to_owned);
    for p in reply["panes"].as_array().into_iter().flatten() {
        let peers = p["peers"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")).unwrap_or_default();
        let fields = [("project", text(&p["project"])), ("group", text(&p["group"])), ("status", text(&p["status"])),
            ("role", text(&p["role"])), ("parent", text(&p["parent"])), ("lease", text(&p["lease"]))];
        let fields: String = fields.into_iter().filter_map(|(k, v)| v.map(|v| format!(" {k}={v}"))).collect();
        let peers = if peers.is_empty() { String::new() } else { format!(" wired={peers}") };
        out.push_str(&format!("{}\t{}\t{:?}{fields}{peers}\n", p["pane"].as_str().unwrap_or_default(), p["kind"].as_str().unwrap_or_default(), p["name"].as_str().unwrap_or_default()));
        if let Some(recent) = p["recent"].as_str() { out.push_str(recent); out.push('\n'); }
    }
    if out.is_empty() { "no panes".into() } else { out.trim_end().to_owned() }
}

/// The `canopy pane list [--group g] [--lines n]` request.
pub(crate) fn pane_list_request(rest: &[&str]) -> Result<Value, String> {
    let mut a = json!({});
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match *flag {
            "--group" => a["group"] = json!(value),
            "--lines" => a["lines"] = json!(value.parse::<u64>().map_err(|_| format!("{value} is not a whole number of lines"))?),
            other => return Err(format!("unknown flag {other}: canopy pane list [--group <name>] [--lines <n>]")),
        }
    }
    Ok(a)
}

/// `canopy <verb> ...`; the exit code: 2 for usage or no window, 1 when refused.
pub fn cli(args: &[String]) -> i32 {
    let fail = |message: &str, code| { eprintln!("canopy {}: {message}", args.first().map_or("", String::as_str)); code };
    if let [verb, terminal, rest @ ..] = args && matches!(verb.as_str(), "send" | "wait" | "read") {
        return checked_hc(verb, terminal, rest, &fail);
    }
    let (name, a) = match request(args) { Ok(r) => r, Err(e) => return fail(&e, 2) };
    let reply = match crate::control::call(&json!({"do": name, "args": a})) { Ok(r) => r, Err(e) => return fail(&e, 2) };
    if let Some(e) = reply["error"].as_str() { return fail(e, 1); }
    // Not run yet: the user's answer comes later.
    if let Some(asked) = reply["asked"].as_str() {
        println!("{asked}");
        return 0;
    }
    if reply["approved"] == true { println!("the user approved"); }
    println!("{}", answer(name, &reply));
    0
}

/// `canopy send|wait|read <terminal> ...`: the window checks the caller, then `hc` runs.
/// shortcut: an older window answers `send` with an unknown command; restart it.
fn checked_hc(verb: &str, terminal: &str, rest: &[String], fail: &dyn Fn(&str, i32) -> i32) -> i32 {
    if verb == "send" && rest.is_empty() { return fail("usage: canopy send <terminal> <text>", 2); }
    // With no window to ask, a helper may still report to its parent, and only to it.
    if verb == "send" && crate::control::no_window() && let Ok(caller) = crate::caller::current() {
        return send_to_parent(&caller.id, terminal, &rest.join(" "), fail);
    }
    // The window checks and delivers a message in one request; `wait` and `read` run here after its check.
    let request = if verb == "send" { json!({"do": "agent.send", "args": {"terminal": terminal, "text": rest.join(" ")}}) }
        else { json!({"do": "agent.check", "args": {"terminal": terminal, "verb": verb}}) };
    let reply = match crate::control::call(&request) { Ok(r) => r, Err(e) => return fail(&e, 2) };
    if let Some(e) = reply["error"].as_str() { return fail(e, 1); }
    if verb == "send" {
        // Not sent yet: the user's answer comes later.
        if let Some(asked) = reply["asked"].as_str() { println!("{asked}"); }
        return 0;
    }
    // Not allowed yet: nothing is read until the user says yes.
    if let Some(asked) = reply["asked"].as_str() { return fail(asked, 1); }
    let mut hc: Vec<String> = vec![verb.into(), terminal.into()];
    hc.extend(rest.iter().cloned());
    // `wait` blocks until the peer answers, so it gets a day.
    let limit = Duration::from_secs(if verb == "wait" { 86_400 } else { 30 });
    match crate::wire::hc(&hc, limit) {
        Ok((0, out, _)) => { print!("{out}"); 0 }
        Ok((code, out, err)) => { print!("{out}"); fail(&crate::wire::hc_message(&err), code.max(1)) }
        Err(e) => fail(&e, 2),
    }
}

/// `canopy send` with no window: the core says who the caller's parent is.
fn send_to_parent(caller: &str, terminal: &str, text: &str, fail: &dyn Fn(&str, i32) -> i32) -> i32 {
    let list = match crate::wire::hc(&["ls", "--json"], Duration::from_secs(10)) {
        Ok((0, out, _)) => match serde_json::from_str::<Value>(&out) { Ok(list) => list, Err(e) => return fail(&format!("cannot read the core's terminal list: {e}"), 2) },
        Ok((_, _, err)) => return fail(&crate::wire::hc_message(&err), 2),
        Err(e) => return fail(&e, 2),
    };
    let _ = crate::programs::load();
    if let Err(e) = parent_only(&list, caller, terminal) { return fail(&e, 1); }
    match crate::runtime::send_cli(terminal, text) { Ok(()) => 0, Err(e) => fail(&e, 1) }
}

/// Whether `caller` may message `target` with no window: `target` is the parent the core recorded
/// for it, and an agent there can take a message (a shell would run it, a prompt would take it as
/// its answer).
fn parent_only(list: &Value, caller: &str, target: &str) -> Result<(), String> {
    let terminals = list.as_array().or(list["terminals"].as_array());
    let find = |address: &str| terminals.into_iter().flatten().find(|t| t["address"] == address);
    let Some(parent) = find(caller).and_then(|t| t["parent"].as_str()).filter(|p| !p.is_empty()) else {
        return Err("no Canopy window is running, and the core records no parent for this terminal: only a helper can send without a window, to its parent".into());
    };
    if target != parent { return Err(format!("no Canopy window is running, so only your parent {parent} can be messaged, not {target}")); }
    match find(parent).and_then(|t| crate::wire::Rec::parse(parent, t)).filter(|r| r.agent).and_then(|r| r.state) {
        Some(state) if state == "blocked" => Err(format!("{parent} is waiting on a prompt: only the person can answer it")),
        Some(_) => Ok(()),
        None => Err(format!("{parent} is not a running agent")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(args: &[&str]) -> Result<(&'static str, Value), String> { request(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()) }

    #[test]
    fn verbs_map_to_commands() {
        assert_eq!(req(&["group", "set", "t1", "api"]).unwrap(), ("group.set", json!({"pane":"t1","name":"api"})));
        assert_eq!(req(&["group", "set", "t1"]).unwrap(), ("group.set", json!({"pane":"t1","name":""})));
        assert_eq!(req(&["group", "tile", "api"]).unwrap(), ("group.tile", json!({"name":"api"})));
        assert_eq!(req(&["orchestrator", "clear"]).unwrap().0, "orchestrator.clear");
        assert_eq!(req(&["agent", "stop", "t3"]).unwrap(), ("agent.stop", json!({"terminal":"t3"})));
        assert_eq!(req(&["config", "set", "orchestrator.confirm", "always"]).unwrap().1["value"], "always");
        assert_eq!(req(&["config", "set", "orchestrator.recent_lines", "30"]).unwrap().1["value"], 30);
        assert!(req(&["group"]).is_err());
    }

    #[test]
    fn without_a_window_only_the_recorded_parent_can_be_messaged() {
        let agent = |address: &str, state: &str, parent: Value| json!({"address":address,"state":"live","status":{"state":state,"app":"claude-code"},"parent":parent});
        let list = json!({"terminals":[agent("t1", "idle", Value::Null), agent("t2", "working", json!("t1")), agent("t3", "blocked", Value::Null), agent("t4", "working", json!("t3")),
            json!({"address":"t5","state":"live","argv":["zsh"]}), agent("t6", "working", json!("t5"))]});
        assert_eq!(parent_only(&list, "t2", "t1"), Ok(()));
        assert!(parent_only(&list, "t2", "t3").unwrap_err().contains("only your parent t1"));
        assert!(parent_only(&list, "t1", "t2").unwrap_err().contains("records no parent"));
        assert!(parent_only(&list, "t4", "t3").unwrap_err().contains("waiting on a prompt"));
        assert!(parent_only(&list, "t6", "t5").unwrap_err().contains("not a running agent"), "a shell would run the message");
    }

    #[test]
    fn pane_list_flags_and_output() {
        assert_eq!(pane_list_request(&["--group", "api", "--lines", "5"]).unwrap(), json!({"group":"api","lines":5}));
        assert!(pane_list_request(&["--lines", "x"]).is_err() && pane_list_request(&["--bogus", "1"]).is_err());
        let reply = json!({"panes":[{"pane":"t1","kind":"terminal","name":"api","status":"idle","group":"g","peers":["t2"],"recent":"<pane-content>"}]});
        assert_eq!(pane_list(&reply), "t1\tterminal\t\"api\" group=g status=idle wired=t2\n<pane-content>");
        assert_eq!(pane_list(&json!({"panes":[]})), "no panes");
    }
}
