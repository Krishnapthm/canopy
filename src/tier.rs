//! Permission tiers: who may run a command on which target.
//!
//! The window asks the system which process sent a request and finds its terminal
//! (`crate::caller::Source`); a process it cannot place is never the user. The check here is pure:
//! the window gathers the facts (who is the orchestrator, who spawned whom, who is wired to whom) and `decide` answers.
//! Tiers guard agents from their own mistakes. They are not a security boundary: any process can
//! talk to the socket and raw `hc` bypasses them.

use serde::{Deserialize, Serialize};

/// What a caller is allowed to be to a target, from most to least authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// The person at the window (a request with no caller).
    User,
    /// The one agent labelled `canopy.role=orchestrator`.
    Orchestrator,
    /// An agent acting on itself or on an agent it spawned, transitively.
    Spawner,
    /// An agent acting on a pane wired to it.
    Peer,
    /// Any other agent: may list panes.
    Observer,
}

/// The least a caller must be, for one command, to run it on its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authority {
    /// Any caller. The command acts on what the caller names or owns, or only reads.
    Anyone,
    /// The target is wired to the caller, spawned by it, or the caller is the orchestrator.
    Peer,
    /// The target is the caller or spawned by it, or the caller is the orchestrator.
    Spawner,
    /// The orchestrator only.
    Orchestrator,
    /// The person at the window only.
    User,
}

impl Authority {
    /// The weakest tier that satisfies this authority.
    const fn floor(self) -> Tier {
        match self {
            Authority::Anyone => Tier::Observer,
            Authority::Peer => Tier::Peer,
            Authority::Spawner => Tier::Spawner,
            Authority::Orchestrator => Tier::Orchestrator,
            Authority::User => Tier::User,
        }
    }
}

/// What the window knows about one caller and one target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub caller_is_orchestrator: bool,
    /// The target is the caller, or a transitive child of it by the core's `parent`.
    pub target_is_own: bool,
    pub target_is_wired: bool,
}

/// The caller's tier for one target. `None` is the person.
pub fn tier(caller: Option<Facts>) -> Tier {
    match caller {
        None => Tier::User,
        Some(f) if f.caller_is_orchestrator => Tier::Orchestrator,
        Some(f) if f.target_is_own => Tier::Spawner,
        Some(f) if f.target_is_wired => Tier::Peer,
        Some(_) => Tier::Observer,
    }
}

/// Allows the command, or says which rule refused it and what to do.
pub fn decide(command: &str, authority: Authority, tier: Tier, caller: Option<&str>, target: Option<&str>) -> Result<(), String> {
    if tier <= authority.floor() { return Ok(()); }
    let me = caller.unwrap_or("this agent");
    let verb = command.rsplit('.').next().unwrap_or(command).replace('_', " ");
    Err(match (authority, target) {
        (Authority::Anyone, _) => unreachable_refusal(command),
        (Authority::Peer, Some(t)) => format!("{command}: {me} may not {verb} {t}: only the orchestrator, the agent that spawned {t}, or a pane wired to {me} may. Ask the user to wire them on the canvas, or ask the orchestrator"),
        (Authority::Peer, None) => format!("{command}: name the pane or terminal to {verb}; an agent may only act on one it spawned, one wired to it, or any as the orchestrator"),
        (Authority::Spawner, Some(t)) => format!("{command}: only the orchestrator or the agent that spawned {t} may {verb} it; {me} did not spawn it. Ask the orchestrator or the person"),
        (Authority::Spawner, None) => format!("{command}: name the terminal to {verb}; an agent may only act on one it spawned, or any as the orchestrator"),
        (Authority::Orchestrator, _) => format!("{command}: only the orchestrator may {verb}; {me} is not it. Ask the person to make it the orchestrator (canopy do orchestrator.set)"),
        (Authority::User, _) => format!("{command}: only the person at the window can run this; agents cannot"),
    })
}

fn unreachable_refusal(command: &str) -> String { format!("{command}: refused") }

/// Who started the orchestrator's turn. What it may do without asking follows from it
/// ([`crate::orchestrator::Action::asks`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    /// The user typed the message.
    #[default]
    Typed,
    /// The user dictated it, so a word may be misheard.
    Spoken,
    /// Canopy passes a helper's report on: the turn may only answer.
    Report,
}

/// What decides whether a list of actions waits for the user.
#[derive(Clone, Copy, Debug)]
pub struct Gate<'a> {
    pub origin: Origin,
    pub policy: Confirm,
    pub allow: &'a [Allowed],
}

/// How often an orchestrator's actions ask the person first (`orchestrator.confirm`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confirm {
    /// Close, stop and exit ask; everything else runs.
    #[default]
    Destructive,
    /// Every orchestrator action that changes something asks.
    Always,
    Never,
}

/// One kind of thing the user chose "Always allow" for (`orchestrator.allow`): a command name such
/// as `agent.stop`, an action of the orchestrator chat such as `stop`, or one setting's changes,
/// such as `config.set:canvas.gap` (the chat's: `set:canvas.gap`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Allowed(String);

impl TryFrom<String> for Allowed {
    type Error = String;
    fn try_from(kind: String) -> Result<Self, String> {
        let known = match kind.split_once(':') {
            Some((verb, key)) => matches!(verb, "config.set" | "set") && crate::settings::dotted(key).as_deref() == Some(key),
            None => crate::commands::find(&kind).is_some() || crate::orchestrator::is_action(&kind),
        };
        if known { Ok(Self(kind)) }
        else { Err(format!("\"{kind}\" is neither a command, an orchestrator action nor config.set:<setting>")) }
    }
}

impl Allowed {
    /// What it stops asking about, in words.
    pub fn covers(&self) -> String {
        match self.0.split_once(':') {
            Some((verb, key)) => format!("{verb} of {key} (other settings still ask)"),
            None => format!("every {}", self.0),
        }
    }
}

/// What an allowance names for one `verb`: a setting change is named with its setting, so
/// allowing one never covers another.
pub fn kind(verb: &str, key: Option<&str>) -> String {
    match key.filter(|_| matches!(verb, "config.set" | "set")) {
        Some(key) => format!("{verb}:{}", crate::settings::dotted(key).unwrap_or_else(|| key.to_owned())),
        None => verb.to_owned(),
    }
}

impl From<Allowed> for String {
    fn from(allowed: Allowed) -> String { allowed.0 }
}

/// Whether the orchestrator waits for the user before one `kind` of thing. A `guarded` setting
/// change always does: neither `confirm = never` nor an allowance covers it.
pub fn asks(policy: Confirm, tier: Tier, effect: Effect, kind: &str, guarded: bool, allow: &[Allowed]) -> bool {
    if tier != Tier::Orchestrator { return false; }
    // A bare `config.set` written by hand still covers every setting.
    let verb = kind.split_once(':').map_or(kind, |(verb, _)| verb);
    guarded || (needs_confirm(policy, tier, effect) && !allow.iter().any(|a| a.0 == kind || a.0 == verb))
}

/// What a command does to the world, for the confirm policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Reads, lists, or only changes what is shown.
    Harmless,
    /// Changes something and can be undone.
    Changes,
    /// Closes, stops or exits: not undone.
    Destroys,
}

/// Whether the person is asked before this tier runs a command of this effect.
pub fn needs_confirm(policy: Confirm, tier: Tier, effect: Effect) -> bool {
    if tier != Tier::Orchestrator { return false; }
    match (policy, effect) {
        (Confirm::Never, _) | (_, Effect::Harmless) => false,
        (Confirm::Always, Effect::Changes | Effect::Destroys) => true,
        (Confirm::Destructive, Effect::Destroys) => true,
        (Confirm::Destructive, Effect::Changes) => false,
    }
}

/// The argument names that name a target pane or terminal, in the order they are read.
pub fn targets(args: &serde_json::Value) -> Vec<String> {
    let mut out = vec![];
    for key in ["terminal", "pane"] {
        if let Some(s) = args.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) { out.push(s.to_owned()); }
    }
    for key in ["terminals", "panes"] {
        if let Some(list) = args.get(key).and_then(|v| v.as_array()) {
            out.extend(list.iter().filter_map(|v| v.as_str()).map(str::to_owned));
        }
    }
    out
}

/// What one request needs: a command's `authority` over the targets it names. A wire gives each end
/// rights over the other, so an agent may only wire what it already has rights to: every wire on
/// the canvas is then the user's, or joins an agent's own things. A mod's command (no `authority`
/// of its own) needs rights to whatever pane it names.
pub fn needs(name: &str, authority: Option<Authority>, args: &serde_json::Value) -> (Authority, Vec<String>) {
    let named = |keys: &[&str]| keys.iter().filter_map(|k| args[*k].as_str()).map(str::to_owned).collect();
    match (name, authority) {
        ("wire.connect" | "wire.remove", _) => (Authority::Peer, named(&["a", "b"])),
        ("canvas.pane_new", _) if args["wire"].is_string() => (Authority::Peer, named(&["wire"])),
        (_, Some(authority)) => (authority, targets(args)),
        (_, None) => {
            let targets = targets(args);
            (if targets.is_empty() { Authority::Anyone } else { Authority::Peer }, targets)
        }
    }
}

/// A group is a short single-line name.
pub fn valid_group(name: &str) -> Result<(), String> {
    if name.chars().count() > 64 { return Err("a group name is at most 64 characters".into()); }
    if name.chars().any(char::is_control) { return Err("a group name is one line of plain text".into()); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIERS: [Tier; 5] = [Tier::User, Tier::Orchestrator, Tier::Spawner, Tier::Peer, Tier::Observer];

    fn row(authority: Authority) -> String {
        TIERS.iter().map(|t| if decide("x.y", authority, *t, Some("t1"), Some("t3")).is_ok() { 'Y' } else { '-' }).collect()
    }

    #[test]
    fn authority_by_tier_golden() {
        //                              user orch spawner peer observer
        assert_eq!(row(Authority::Anyone),       "YYYYY");
        assert_eq!(row(Authority::Peer),         "YYYY-");
        assert_eq!(row(Authority::Spawner),      "YYY--");
        assert_eq!(row(Authority::Orchestrator), "YY---");
        assert_eq!(row(Authority::User),         "Y----");
    }

    #[test]
    fn tier_from_facts() {
        let f = |o, own, w| Some(Facts { caller_is_orchestrator: o, target_is_own: own, target_is_wired: w });
        assert_eq!(tier(None), Tier::User);
        assert_eq!(tier(f(true, false, false)), Tier::Orchestrator);
        assert_eq!(tier(f(false, true, true)), Tier::Spawner);
        assert_eq!(tier(f(false, false, true)), Tier::Peer);
        assert_eq!(tier(f(false, false, false)), Tier::Observer);
    }

    #[test]
    fn refusals_name_the_rule_and_the_fix() {
        let e = decide("agent.stop", Authority::Spawner, Tier::Observer, Some("t1"), Some("t3")).unwrap_err();
        assert!(e.contains("only the orchestrator or the agent that spawned t3 may stop it"), "{e}");
        let e = decide("config.set", Authority::Orchestrator, Tier::Peer, Some("t1"), None).unwrap_err();
        assert!(e.contains("orchestrator.set"), "{e}");
        let e = decide("terminal.send", Authority::Peer, Tier::Observer, Some("t1"), Some("t3")).unwrap_err();
        assert!(e.contains("Ask the user to wire"), "{e}");
        assert!(decide("orchestrator.set", Authority::User, Tier::Orchestrator, Some("t1"), None).is_err());
    }

    #[test]
    fn confirm_policy_golden() {
        use Effect::*;
        let asks = |p, t, e| needs_confirm(p, t, e);
        assert!(asks(Confirm::Destructive, Tier::Orchestrator, Destroys));
        assert!(!asks(Confirm::Destructive, Tier::Orchestrator, Changes));
        assert!(!asks(Confirm::Destructive, Tier::Orchestrator, Harmless));
        assert!(asks(Confirm::Always, Tier::Orchestrator, Changes));
        assert!(!asks(Confirm::Always, Tier::Orchestrator, Harmless));
        assert!(!asks(Confirm::Never, Tier::Orchestrator, Destroys));
        for t in [Tier::User, Tier::Spawner, Tier::Peer, Tier::Observer] { assert!(!asks(Confirm::Always, t, Destroys)); }
    }

    #[test]
    fn an_allowance_covers_one_kind_and_never_a_guarded_setting() {
        use Effect::*;
        let allow = [Allowed::try_from("agent.stop".to_owned()).unwrap()];
        let asks = |p, kind, guarded| asks(p, Tier::Orchestrator, Destroys, kind, guarded, &allow);
        assert!(!asks(Confirm::Destructive, "agent.stop", false));
        assert!(asks(Confirm::Destructive, "terminal.kill", false), "one kind only");
        assert!(!asks(Confirm::Never, "terminal.kill", false));
        assert!(asks(Confirm::Never, "agent.stop", true), "a guarded setting always asks");
        // Allowing one setting's changes allows no other's.
        let one = [Allowed::try_from(kind("config.set", Some("canvas.gap"))).unwrap()];
        let asked = |key| super::asks(Confirm::Always, Tier::Orchestrator, Changes, &kind("config.set", Some(key)), false, &one);
        assert!(!asked("canvas.gap") && asked("canvas.color"));
        assert!(Allowed::try_from("config.set:no.such".to_owned()).is_err() && Allowed::try_from("stop:canvas.gap".to_owned()).is_err());
        assert!(Allowed::try_from("stop".to_owned()).is_ok() && Allowed::try_from("everything".to_owned()).is_err());
    }

    #[test]
    fn targets_collects_every_named_pane() {
        let t = targets(&serde_json::json!({"pane":"p1","terminals":["t1","t2"]}));
        assert_eq!(t, ["p1", "t1", "t2"]);
        assert!(targets(&serde_json::Value::Null).is_empty());
    }

    #[test]
    fn group_names_are_short_plain_lines() {
        assert!(valid_group("api work").is_ok() && valid_group("").is_ok());
        assert!(valid_group("a\nb").is_err());
        assert!(valid_group(&"x".repeat(65)).is_err());
    }

    /// Every command by tier, from the data in COMMANDS: Y may run it, - is refused.
    #[test]
    fn commands_by_tier_golden() {
        let table: Vec<String> = crate::commands::COMMANDS.iter().filter(|c| c.authority != Authority::Anyone)
            .map(|c| format!("{:<22} {}  {:?}", c.name, row(c.authority), c.effect)).collect();
        let expected = [
            "canvas.resume          Y----  Changes",
            "canvas.close_focused   Y----  Destroys",
            "canvas.close           YYYY-  Destroys",
            "canvas.pane_list",
        ];
        // Order follows COMMANDS; check the rows that matter by name, then that nothing unlisted is gated.
        for line in expected.iter().take(3) { assert!(table.iter().any(|t| t == line), "missing {line:?} in {table:#?}"); }
        let gated: Vec<&str> = crate::commands::COMMANDS.iter().filter(|c| c.authority != Authority::Anyone).map(|c| c.name).collect();
        let mut want = vec!["canvas.close", "tab.close", "pane.close", "terminal.kill", "app.quit", "window.close", "app.reset", "canvas.resume", "canvas.close_focused", "ui.look", "ui.press",
            "canvas.pane_lease", "wire.connect", "wire.remove", "group.set", "orchestrator.set", "orchestrator.clear", "orchestrator.run", "config.get", "config.set", "agent.changes", "agent.stop", "agent.check", "agent.send",
            "chat.hello", "chat.send", "chat.stop", "chat.approve", "chat.brain", "chat.model", "chat.effort", "chat.project", "chat.start_over", "chat.terminal", "chat.apply_now", "chat.answer", "chat.undo", "chat.toggle", "chat.instructions", "chat.memory", "chat.api_key", "chat.api_key_remove", "memory.refresh", "memory.forget", "memory.review", "plan.show", "plan.decide", "voice.toggle", "voice.setup", "voice.status", "voice.key", "voice.key_remove", "voice.download",
            "space.close", "layout.reset", "file.trash", "panel.close_tab", "canvas.pane_comment_delete", "canvas.pane_comment_edit", "canvas.annotate_delete", "canvas.comments_send_all", "canvas.select", "canvas.pane_move", "canvas.pane_resize", "canvas.space_move", "canvas.visual_live", "canvas.browser_wake", "canvas.sim_point", "chat.draft", "panel.move_tab", "window.fullscreen", "canvas.browser_tab_close", "canvas.browser_clear", "canvas.browser_cookies", "canvas.sim_shutdown", "canvas.sim_control", "canvas.sim_reconnect", "canvas.pdf_clear"];
        want.sort_unstable();
        let mut got = gated.clone();
        got.sort_unstable();
        assert_eq!(got, want, "a command's authority changed: update docs/site/content/actions-and-approvals.md and this table");
        // Anything that closes or ends something is never open to every agent.
        for c in crate::commands::COMMANDS.iter().filter(|c| c.effect == Effect::Destroys) { assert_ne!(c.authority, Authority::Anyone, "{}", c.name); }
    }

    /// A command left on the defaults is open to every agent, so one that sounds destructive, or
    /// asks before it runs, must say what it is.
    #[test]
    fn destructive_commands_are_marked() {
        const WORDS: [&str; 10] = ["close", "kill", "quit", "reset", "trash", "clear", "forget", "remove", "shutdown", "stop"];
        // Sound destructive and lose nothing: what they close or clear can be shown, run or drawn again.
        const HARMLESS: [&str; 9] = ["app.zoom_reset", "canvas.annotate_delete", "canvas.zoom_reset", "canvas.pdf_zoom_reset", "chat.stop", "orchestrator.clear", "overlay.close", "panel.close", "wire.remove"];
        for c in crate::commands::COMMANDS {
            let verb = c.name.rsplit('.').next().unwrap();
            let sounds = verb.split('_').any(|word| WORDS.contains(&word) || word == "delete") || c.args.iter().any(|a| a.name == "confirmed");
            if sounds && !HARMLESS.contains(&c.name) {
                assert_eq!(c.effect, Effect::Destroys, "{}: give it an Authority and Effect::Destroys in commands.rs, or list it as harmless here", c.name);
            }
        }
    }
}
