//! Permission tiers: who may run a command on which target.
//!
//! The window asks the system which process sent a request and finds its terminal
//! (`crate::caller::Source`); a process it cannot place is never the user. The checks here are pure:
//! the window gathers the facts (who is the orchestrator, who opened what, who is wired to whom),
//! [`agent_rule`] answers for an ordinary agent and [`asks`] for the orchestrator.
//! Tiers guard agents from their own mistakes. They are not a security boundary: any process can
//! talk to the socket and raw `hc` bypasses them.

use crate::commands::Type;
use serde::{Deserialize, Serialize};

/// What a caller is to one target: the orchestrator is it to everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// The one agent labelled `canopy.role=orchestrator`.
    Orchestrator,
    /// The agent itself, or what it opened or spawned, transitively.
    Own,
    /// A pane wired to the agent.
    Wired,
    /// Anything else.
    Outside,
}

/// Whose a command is, before anyone is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authority {
    /// Any caller, under [`agent_rule`].
    Anyone,
    /// Any caller, under [`agent_rule`]: it acts on a pane or terminal it names.
    Peer,
    /// Any caller, under [`agent_rule`]: it ends the terminal it names.
    Spawner,
    /// The orchestrator only.
    Orchestrator,
    /// The user at the window only.
    User,
}

impl Authority {
    /// Who may run it, for `canopy commands`.
    pub fn who(self) -> &'static str {
        match self {
            Self::Anyone | Self::Peer | Self::Spawner => "anyone",
            Self::Orchestrator => "orchestrator",
            Self::User => "user",
        }
    }
}

/// How often an ordinary agent's commands ask the user first (`agents.confirm`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentConfirm {
    /// What reaches past the agent's own and wired panes.
    #[default]
    Outside,
    /// That, and anything destructive.
    Destructive,
    /// Every change.
    Always,
}

/// One pane or terminal a request names, as it stands to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub tier: Tier,
    pub terminal: bool,
}

/// Why an agent's request never runs, asked or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    UserOnly,
    OrchestratorOnly,
    /// It would act on whatever pane the user has focused or selected.
    Unnamed,
}

impl Refusal {
    /// What the agent is told.
    pub fn message(self, command: &str, caller: &str) -> String {
        match self {
            Self::UserOnly => format!("{command}: only the user at the window can run this; agents cannot"),
            Self::OrchestratorOnly => format!("{command}: only the orchestrator may run this; {caller} is not it. Ask the user to make it the orchestrator (canopy do orchestrator.set)"),
            Self::Unnamed => format!("{command}: name the pane or terminal: without one it acts on whatever the user has focused"),
        }
    }
}

/// What happens to an ordinary agent's request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Run,
    Ask,
    Refuse(Refusal),
}

/// The whole rule for an ordinary agent. `authority` is `None` for a mod's command, `targets` is
/// every pane or terminal the request names, and `unnamed` says it names none where it must
/// ([`unnamed`]).
pub fn agent_rule(authority: Option<Authority>, effect: Effect, unnamed: bool, targets: &[Target], policy: AgentConfirm) -> Verdict {
    match authority {
        Some(Authority::User) => return Verdict::Refuse(Refusal::UserOnly),
        Some(Authority::Orchestrator) => return Verdict::Refuse(Refusal::OrchestratorOnly),
        Some(Authority::Anyone | Authority::Peer | Authority::Spawner) | None => {}
    }
    if unnamed { return Verdict::Refuse(Refusal::Unnamed); }
    let outside = if targets.is_empty() {
        matches!(effect, Effect::Changes | Effect::Destroys)
    } else {
        // Ending a wired terminal the agent did not spawn is not what a wire gives.
        targets.iter().any(|t| t.tier == Tier::Outside || (t.tier == Tier::Wired && t.terminal && effect == Effect::Destroys))
    };
    let always = match policy {
        AgentConfirm::Outside => false,
        AgentConfirm::Destructive => effect == Effect::Destroys,
        AgentConfirm::Always => effect != Effect::Harmless,
    };
    if outside || always { Verdict::Ask } else { Verdict::Run }
}

/// One "Always allow" of an ordinary agent (`agents.allow`): the agent as program@folder, the
/// command and what it acts on, such as `claude@/work/app: canvas.pane_read p4`. A terminal's id
/// or name does not outlive a restart, so neither names the agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AgentAllowed(String);

impl AgentAllowed {
    pub fn new(agent: &str, command: &str, targets: &[&str]) -> Option<Self> {
        Self::try_from(targets.iter().fold(format!("{agent}: {command}"), |line, t| line + " " + t)).ok()
    }
}

impl TryFrom<String> for AgentAllowed {
    type Error = String;
    fn try_from(line: String) -> Result<Self, String> {
        // A folder may hold ": " itself, so any part after one may start the command.
        let known = line.split(": ").skip(1).any(|rest| crate::commands::find(rest.split(' ').next().unwrap_or_default()).is_some());
        if known { Ok(Self(line)) } else { Err(format!("\"{line}\" is not \"program@folder: command target\"")) }
    }
}

impl From<AgentAllowed> for String {
    fn from(allowed: AgentAllowed) -> String { allowed.0 }
}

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
    /// Canopy passes an agent's question on (`agent.ask`): every tool is refused.
    Relay,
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

/// What a command does to the world, for the rules and the confirm policies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    /// Reads, lists, or only changes what the user is shown and can switch back at once.
    Harmless,
    /// Only makes, or gives up, something of the caller's own.
    Creates,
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
        (Confirm::Always, Effect::Creates | Effect::Changes | Effect::Destroys) => true,
        (Confirm::Destructive, Effect::Destroys) => true,
        (Confirm::Destructive, Effect::Creates | Effect::Changes) => false,
    }
}

/// The arguments that name a pane or terminal of a command without a type table: a mod's own.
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

fn is_pane(ty: Type) -> bool {
    matches!(ty, Type::Pane | Type::Terminal | Type::List(Type::Pane | Type::Terminal))
}

/// Every pane and terminal a request names, from the command's argument types. A command that
/// acts for the caller without naming anything names the `caller`.
pub fn named<'a>(command: &str, args: &'a serde_json::Value, caller: &'a str) -> Vec<std::borrow::Cow<'a, str>> {
    let Some(c) = crate::commands::find(command) else { return targets(args).into_iter().map(Into::into).collect() };
    let mut out: Vec<std::borrow::Cow<str>> = vec![];
    for a in c.args.iter().filter(|a| is_pane(a.ty)) {
        let v = &args[a.name];
        out.extend(v.as_str().into_iter().chain(v.as_array().into_iter().flatten().filter_map(|v| v.as_str())).filter(|s| !s.is_empty()).map(Into::into));
    }
    // The menu's own way to pick who an annotation goes to.
    if command == "canvas.annotate_action" && let Some(to) = args["action"].as_str().and_then(|a| a.strip_prefix("agent:")) { out.push(to.into()); }
    let own = match command {
        // Without a pane these act on the one device wired to the caller.
        "canvas.sim_op" | "canvas.sim_devices" | "notice.send" => args["pane"].is_null(),
        // Frees what the caller itself held for a helper.
        "canvas.pane_release" => args["starting"].is_string(),
        "verify.report" => true,
        _ => false,
    };
    if own { out.push(caller.into()); }
    out
}

/// Whether the request leaves out a pane the handler would then take from what the user has
/// focused or selected: an optional `pane` or `terminal` argument with none given, or a command
/// that has no way to name it.
pub fn unnamed(command: &str, args: &serde_json::Value) -> bool {
    // These send or move content of the focused pane, and take no argument.
    if matches!(command, "canvas.pane_quote" | "canvas.pdf_highlight" | "canvas.pdf_copy_selection" | "terminal.copy" | "terminal.paste" | "terminal.paste_image") { return true; }
    // These take the caller, a path or a new agent, never the focused pane.
    if matches!(command, "canvas.sim_op" | "canvas.sim_devices" | "file.mode" | "quote.send" | "notice.send") { return false; }
    if command == "canvas.pane_release" && args["starting"].is_string() { return false; }
    let Some(c) = crate::commands::find(command) else { return false };
    let mut fallbacks = c.args.iter().filter(|a| !a.required && is_pane(a.ty) && matches!(a.name, "pane" | "panes" | "terminal" | "terminals")).peekable();
    fallbacks.peek().is_some() && fallbacks.all(|a| args[a.name].is_null())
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

    /// The decision table: authority, effect, unnamed, the targets' tiers (o own, w wired,
    /// x outside; capital: a terminal) and the verdict under outside, destructive and always
    /// (r run, a ask, R refuse).
    #[test]
    fn agent_rule_table() {
        use Authority::{Anyone, Peer, Spawner};
        use Effect::*;
        let rows: &[(Option<Authority>, Effect, bool, &str, &str)] = &[
            (Some(Authority::User), Harmless, false, "o", "RRR"),
            (Some(Authority::Orchestrator), Harmless, false, "", "RRR"),
            (Some(Anyone), Harmless, true, "", "RRR"),
            // Nothing named.
            (Some(Anyone), Harmless, false, "", "rrr"),
            (Some(Anyone), Creates, false, "", "rra"),
            (Some(Anyone), Changes, false, "", "aaa"),
            (Some(Peer), Destroys, false, "", "aaa"),
            (None, Changes, false, "", "aaa"),
            // Own and wired.
            (Some(Anyone), Harmless, false, "ow", "rrr"),
            (Some(Peer), Changes, false, "Ow", "rra"),
            (Some(Spawner), Destroys, false, "O", "raa"),
            (Some(Peer), Destroys, false, "w", "raa"),
            (Some(Spawner), Destroys, false, "W", "aaa"),
            (Some(Peer), Changes, false, "W", "rra"),
            // One target outside is enough, reads included.
            (Some(Anyone), Harmless, false, "X", "aaa"),
            (Some(Peer), Changes, false, "Ox", "aaa"),
            (Some(Anyone), Creates, false, "X", "aaa"),
            (None, Changes, false, "x", "aaa"),
        ];
        for (authority, effect, unnamed, targets, want) in rows {
            let targets: Vec<Target> = targets.chars().map(|c| Target {
                tier: match c.to_ascii_lowercase() { 'o' => Tier::Own, 'w' => Tier::Wired, _ => Tier::Outside },
                terminal: c.is_ascii_uppercase(),
            }).collect();
            let got: String = [AgentConfirm::Outside, AgentConfirm::Destructive, AgentConfirm::Always].map(|policy|
                match agent_rule(*authority, *effect, *unnamed, &targets, policy) { Verdict::Run => 'r', Verdict::Ask => 'a', Verdict::Refuse(_) => 'R' }).iter().collect();
            assert_eq!(got, *want, "{authority:?} {effect:?} unnamed={unnamed} {targets:?}");
        }
    }

    #[test]
    fn targets_come_from_the_argument_types() {
        use serde_json::json;
        let named = |name: &str, args: serde_json::Value| super::named(name, &args, "t1").join(" ");
        assert_eq!(named("wire.connect", json!({"a":"t1","b":"p4"})), "t1 p4");
        assert_eq!(named("canvas.pane_new", json!({"kind":"browser","wire":"t2","opener":"t3","space":"sp1"})), "t2 t3");
        assert_eq!(named("canvas.close", json!({"terminals":["t1","t2"],"panes":["p1"]})), "t1 t2 p1");
        assert_eq!(named("canvas.annotate_action", json!({"pane":"p1","action":"agent:t9"})), "p1 t9");
        assert_eq!(named("canvas.sim_op", json!({"operation":{}})), "t1");
        assert_eq!(named("notice.send", json!({"kind":"finished"})), "t1");
        assert_eq!(named("notice.send", json!({"kind":"finished","pane":"p1"})), "p1");
        assert_eq!(named("canvas.pane_release", json!({"starting":"api"})), "t1");
        for (name, args) in [("canvas.browser_reload", json!(null)), ("pane.swap", json!({"target":"p2"})), ("canvas.close", json!({})), ("terminal.paste", json!(null))] {
            assert!(unnamed(name, &args), "{name}");
        }
        for (name, args) in [("pane.focus", json!({"terminal":"t2"})), ("canvas.sim_op", json!({"operation":{}})), ("canvas.pane_new", json!({"kind":"browser"})), ("canvas.pane_release", json!({"starting":"a"})), ("canvas.arrange", json!(null)), ("notice.send", json!({"kind":"finished"}))] {
            assert!(!unnamed(name, &args), "{name}");
        }
    }

    #[test]
    fn an_agents_allowance_is_one_agent_command_and_target() {
        let one = AgentAllowed::new("claude@/work/a: b", "canvas.pane_read", &["p4"]).unwrap();
        assert_eq!(String::from(one.clone()), "claude@/work/a: b: canvas.pane_read p4");
        assert_eq!(AgentAllowed::try_from(String::from(one.clone())), Ok(one.clone()));
        for (agent, command, target) in [("codex@/work/a: b", "canvas.pane_read", "p4"), ("claude@/work/a: b", "canvas.pane_shot", "p4"), ("claude@/work/a: b", "canvas.pane_read", "p5")] {
            assert_ne!(AgentAllowed::new(agent, command, &[target]), Some(one.clone()));
        }
        assert!(AgentAllowed::try_from("everything".to_owned()).is_err() && AgentAllowed::new("a@/", "mod.thing", &[]).is_none());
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
        for t in [Tier::Own, Tier::Wired, Tier::Outside] { assert!(!asks(Confirm::Always, t, Destroys)); }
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
    fn group_names_are_short_plain_lines() {
        assert!(valid_group("api work").is_ok() && valid_group("").is_ok());
        assert!(valid_group("a\nb").is_err());
        assert!(valid_group(&"x".repeat(65)).is_err());
    }

    /// Every command with its authority and effect, in COMMANDS order. A new command needs a
    /// deliberate line here, and a changed one a look at actions-and-approvals.md.
    #[test]
    fn every_command_golden() {
        let expected = [
        "ui.look User Harmless",
        "ui.press User Changes",
        "canvas.zoom_in Anyone Harmless",
        "canvas.zoom_out Anyone Harmless",
        "canvas.zoom_reset Anyone Harmless",
        "canvas.arrange Anyone Changes",
        "canvas.undo Anyone Changes",
        "canvas.tile Anyone Changes",
        "canvas.ungroup Anyone Changes",
        "canvas.fit Anyone Harmless",
        "canvas.mode Anyone Harmless",
        "canvas.leave Anyone Harmless",
        "canvas.enter Anyone Harmless",
        "canvas.switch User Harmless",
        "canvas.go Anyone Harmless",
        "canvas.space Anyone Harmless",
        "canvas.tab Anyone Harmless",
        "canvas.home Anyone Harmless",
        "canvas.select_all Anyone Harmless",
        "canvas.fit_all Anyone Harmless",
        "canvas.connect Anyone Changes",
        "canvas.nudge Anyone Changes",
        "canvas.new Anyone Creates",
        "canvas.agents Anyone Harmless",
        "canvas.resume User Changes",
        "canvas.close_focused User Destroys",
        "canvas.close Peer Destroys",
        "canvas.note_new Anyone Creates",
        "canvas.pane_new Anyone Creates",
        "canvas.pane_comment_add Anyone Changes",
        "canvas.pane_comment_target Anyone Changes",
        "canvas.comments_target Anyone Changes",
        "canvas.pane_comment_send Anyone Changes",
        "canvas.pane_dock Anyone Changes",
        "canvas.pane_pin Anyone Changes",
        "canvas.pane_set Anyone Changes",
        "canvas.hand Anyone Harmless",
        "canvas.pane_read Anyone Harmless",
        "canvas.pane_lease Peer Changes",
        "canvas.pane_release Anyone Creates",
        "verify.report Anyone Creates",
        "canvas.pane_list Anyone Harmless",
        "plan.show User Harmless",
        "plan.changes User Harmless",
        "plan.decide User Changes",
        "chat.toggle User Harmless",
        "chat.hello User Harmless",
        "chat.send User Changes",
        "chat.stop User Harmless",
        "chat.approve User Changes",
        "chat.brain User Changes",
        "chat.model User Changes",
        "chat.effort User Changes",
        "chat.project User Changes",
        "chat.start_over User Changes",
        "chat.terminal User Changes",
        "chat.apply_now User Changes",
        "chat.api_key User Changes",
        "chat.api_key_remove User Destroys",
        "chat.answer User Changes",
        "chat.undo User Changes",
        "voice.toggle User Changes",
        "voice.setup User Harmless",
        "voice.status User Harmless",
        "voice.key User Changes",
        "voice.key_remove User Destroys",
        "voice.download User Changes",
        "chat.instructions User Changes",
        "chat.memory User Harmless",
        "memory.refresh User Harmless",
        "memory.forget User Destroys",
        "memory.review User Changes",
        "group.set Peer Changes",
        "group.tile Anyone Changes",
        "orchestrator.set User Changes",
        "orchestrator.clear User Changes",
        "orchestrator.run User Changes",
        "config.get Orchestrator Harmless",
        "config.set Orchestrator Changes",
        "agent.changes Peer Harmless",
        "agent.stop Spawner Destroys",
        "agent.check Peer Harmless",
        "agent.send Peer Changes",
        "canvas.expect Anyone Harmless",
        "canvas.pane_shot Anyone Harmless",
        "canvas.pane_open Anyone Changes",
        "canvas.browser_tab_new Anyone Creates",
        "canvas.browser_tab_close Peer Destroys",
        "canvas.browser_tab_select Anyone Harmless",
        "canvas.browser_back Anyone Changes",
        "canvas.browser_forward Anyone Changes",
        "canvas.browser_reload Anyone Changes",
        "canvas.browser_home Anyone Changes",
        "canvas.browser_pick Anyone Changes",
        "canvas.browser_annotate Anyone Changes",
        "canvas.browser_shot Anyone Harmless",
        "canvas.browser_external Anyone Changes",
        "canvas.browser_copy Anyone Changes",
        "canvas.browser_viewport Anyone Changes",
        "canvas.browser_expand Anyone Harmless",
        "canvas.browser_pop Anyone Changes",
        "canvas.browser_cookies Orchestrator Destroys",
        "canvas.browser_links Anyone Changes",
        "canvas.browser_allow_folder Anyone Changes",
        "canvas.visual_versions Anyone Harmless",
        "canvas.visual_show Anyone Harmless",
        "canvas.visual_restore Anyone Changes",
        "canvas.visual_open_outside Anyone Changes",
        "canvas.visual_seen Anyone Creates",
        "canvas.browser_open_file Anyone Changes",
        "canvas.browser_clear Orchestrator Destroys",
        "canvas.browser_inspect Anyone Changes",
        "canvas.sim_refresh Anyone Harmless",
        "canvas.sim_device Anyone Harmless",
        "canvas.sim_hub Anyone Changes",
        "canvas.sim_home Anyone Changes",
        "canvas.sim_press Anyone Changes",
        "canvas.sim_screenshot Anyone Changes",
        "canvas.sim_record Anyone Changes",
        "canvas.sim_annotate Anyone Changes",
        "canvas.annotate_send Anyone Changes",
        "canvas.annotate_action Anyone Changes",
        "canvas.sim_zoom Anyone Changes",
        "canvas.sim_shutdown Peer Destroys",
        "canvas.sim_devices Anyone Harmless",
        "canvas.sim_op Anyone Changes",
        "canvas.sim_control User Harmless",
        "canvas.sim_reconnect User Harmless",
        "canvas.sim_pop Anyone Changes",
        "canvas.sim_reveal Anyone Harmless",
        "canvas.sim_input Anyone Changes",
        "canvas.sync Anyone Changes",
        "canvas.equalize Anyone Changes",
        "canvas.front Anyone Changes",
        "canvas.back Anyone Changes",
        "wire.connect Peer Changes",
        "wire.remove Peer Changes",
        "quote.send Anyone Changes",
        "canvas.expand Anyone Harmless",
        "panel.open Anyone Harmless",
        "panel.close Anyone Harmless",
        "panel.to_canvas Anyone Changes",
        "panel.tree Anyone Harmless",
        "view.agents Anyone Harmless",
        "view.all Anyone Harmless",
        "view.terminals Anyone Harmless",
        "canvas.space_style Anyone Changes",
        "canvas.pane_color Anyone Changes",
        "canvas.pane_color_next Anyone Changes",
        "panel.select_tab Anyone Harmless",
        "panel.show Anyone Changes",
        "panel.close_tab User Destroys",
        "panel.editor Anyone Changes",
        "file.mode Anyone Harmless",
        "files.branch_switch Anyone Changes",
        "files.branch_open Anyone Harmless",
        "files.auto_save Anyone Changes",
        "file.copy_path Anyone Changes",
        "preview.open Anyone Creates",
        "canvas.create Anyone Creates",
        "panel.pop_out Anyone Changes",
        "panel.bring_back Anyone Changes",
        "space.new Anyone Creates",
        "space.close Orchestrator Destroys",
        "space.rename Anyone Changes",
        "space.move Anyone Changes",
        "tab.new Anyone Creates",
        "tab.close Orchestrator Destroys",
        "tab.rename Anyone Changes",
        "tab.move Anyone Changes",
        "pane.split Anyone Creates",
        "pane.close Peer Destroys",
        "terminal.open Anyone Creates",
        "terminal.keep Anyone Changes",
        "terminal.park Anyone Changes",
        "terminal.pin Anyone Changes",
        "terminal.kill Spawner Destroys",
        "space.select Anyone Harmless",
        "space.next Anyone Harmless",
        "space.prev Anyone Harmless",
        "tab.select Anyone Harmless",
        "tab.settle Anyone Harmless",
        "tab.unsettle Anyone Harmless",
        "tab.next Anyone Harmless",
        "tab.prev Anyone Harmless",
        "pane.zoom Anyone Harmless",
        "pane.focus Anyone Harmless",
        "pane.go Anyone Harmless",
        "pane.swap Anyone Changes",
        "pane.resize Anyone Changes",
        "pane.equalize Anyone Changes",
        "terminal.peek Anyone Harmless",
        "terminal.show Anyone Harmless",
        "terminal.select_all Anyone Harmless",
        "terminal.copy Anyone Changes",
        "terminal.scroll Anyone Changes",
        "terminal.paste Anyone Changes",
        "terminal.paste_image Anyone Changes",
        "terminal.search Anyone Harmless",
        "file.find User Harmless",
        "agent.ask Anyone Creates",
        "agent.answer User Changes",
        "notice.send Anyone Harmless",
        "agent.focus Anyone Changes",
        "agent.next Anyone Changes",
        "agent.prev Anyone Changes",
        "layout.switch Anyone Changes",
        "layout.clone Anyone Changes",
        "mod.clone Anyone Changes",
        "layout.set Anyone Changes",
        "layout.toggle Anyone Changes",
        "layout.show Anyone Changes",
        "layout.hide Anyone Changes",
        "layout.resize Anyone Changes",
        "layout.select Anyone Changes",
        "layout.reset Orchestrator Destroys",
        "mod.open Anyone Changes",
        "overlay.close Anyone Changes",
        "app.help Anyone Harmless",
        "app.welcome Anyone Harmless",
        "app.palette Anyone Harmless",
        "usage.open Anyone Harmless",
        "usage.refresh Anyone Harmless",
        "quick_commands.open Anyone Harmless",
        "app.settings Anyone Harmless",
        "app.open_config Anyone Harmless",
        "app.reset Orchestrator Destroys",
        "app.theme Anyone Changes",
        "app.propose Anyone Changes",
        "app.propose_undo Anyone Changes",
        "app.zoom_in Anyone Harmless",
        "app.zoom_out Anyone Harmless",
        "app.zoom_reset Anyone Harmless",
        "app.menu Anyone Harmless",
        "app.update_check Anyone Changes",
        "app.update User Changes",
        "app.quit Orchestrator Destroys",
        "app.hide Anyone Changes",
        "app.hide_others Anyone Changes",
        "app.show_all Anyone Harmless",
        "canvas.select Peer Harmless",
        "canvas.pane_move Peer Changes",
        "canvas.space_move Orchestrator Changes",
        "canvas.pane_resize Peer Changes",
        "canvas.pane_go Anyone Harmless",
        "canvas.visual_live Peer Harmless",
        "canvas.browser_wake Peer Harmless",
        "canvas.sim_point Peer Changes",
        "canvas.annotate_delete User Changes",
        "canvas.comments_send_all User Changes",
        "canvas.pane_comment_edit User Changes",
        "canvas.pane_comment_delete User Destroys",
        "changes.reveal Anyone Harmless",
        "chat.draft User Harmless",
        "pane.move Anyone Changes",
        "panel.move_tab User Harmless",
        "panel.resize Anyone Changes",
        "panel.spaces Anyone Changes",
        "panel.segment Anyone Changes",
        "window.fullscreen User Harmless",
        "window.close Orchestrator Destroys",
        "window.shot Anyone Changes",
        "window.minimize Anyone Changes",
        "window.maximize Anyone Changes",
        "canvas.pane_quote Anyone Changes",
        "canvas.pdf_find Anyone Harmless",
        "canvas.pdf_highlight Anyone Changes",
        "canvas.pdf_copy_selection Anyone Changes",
        "canvas.pdf_prev Anyone Harmless",
        "canvas.pdf_next Anyone Harmless",
        "file.rename Anyone Changes",
        "file.copy Anyone Changes",
        "file.move Anyone Changes",
        "file.mkdir Anyone Changes",
        "file.new Anyone Changes",
        "file.trash Orchestrator Destroys",
        "file.open Anyone Changes",
        "file.reveal Anyone Harmless",
        "preview.external Anyone Changes",
        "canvas.pdf_zoom_out Anyone Harmless",
        "canvas.pdf_zoom_reset Anyone Harmless",
        "canvas.pdf_zoom_in Anyone Harmless",
        "canvas.pdf_clear Orchestrator Destroys",
        ];
        let got: Vec<String> = crate::commands::COMMANDS.iter().map(|c| format!("{} {:?} {:?}", c.name, c.authority, c.effect)).collect();
        assert_eq!(got, expected);
        // Anything that closes or ends something is never just any command of anyone's.
        for c in crate::commands::COMMANDS.iter().filter(|c| c.effect == Effect::Destroys) { assert_ne!(c.authority, Authority::Anyone, "{}", c.name); }
    }

    /// A command that sounds destructive, or asks before it runs, must say what it is.
    #[test]
    fn destructive_commands_are_marked() {
        const WORDS: [&str; 10] = ["close", "kill", "quit", "reset", "trash", "clear", "forget", "remove", "shutdown", "stop"];
        // Sound destructive and lose nothing: what they close or clear can be shown, run or drawn again.
        const HARMLESS: [&str; 9] = ["app.zoom_reset", "canvas.annotate_delete", "canvas.zoom_reset", "canvas.pdf_zoom_reset", "chat.stop", "orchestrator.clear", "overlay.close", "panel.close", "wire.remove"];
        for c in crate::commands::COMMANDS {
            let verb = c.name.rsplit('.').next().unwrap();
            let sounds = verb.split('_').any(|word| WORDS.contains(&word) || word == "delete") || c.args.iter().any(|a| a.name == "confirmed");
            if sounds && !HARMLESS.contains(&c.name) {
                assert_eq!(c.effect, Effect::Destroys, "{}: give it Effect::Destroys in commands.rs, or list it as harmless here", c.name);
            }
        }
    }
}
