//! The control API an orchestrator stands on: the pane list, groups, the orchestrator role,
//! `config.get`/`config.set`, `agent.stop` and the tier check every agent request passes. The
//! rules themselves (who may do what) are pure and live in `crate::tier`; this file gathers the
//! facts from the window and carries out the commands. See docs/site/content/orchestrator.md.
use super::*;
use crate::runtime::Runtime;
use crate::brain::{ToolCallId, ToolReply};
use crate::control::{Asker, Tell};
use crate::orchestrator::{self, Answer, Change, Instructions, Wait, Canvas, FileWrite, Geometry, Layout, Look, MemoryEdit, Note, Open, Outcome, PaneId, PaneKind, Reverse, Row, Run, Scene, SpaceId, SpaceRow};
use crate::programs::ProgramKey;
use crate::tier;

/// The most of a pane `look` returns.
const LOOK_BYTES: usize = 6000;

/// The core label holding the orchestrator role.
pub(crate) const ROLE: &str = "canopy.role";
/// The core label holding a terminal's group.
pub(crate) const GROUP: &str = "canopy.group";
/// The core label on a terminal an agent opened through the window: that agent's terminal.
pub(in crate::window) const STARTER: &str = "canopy.starter";
/// The terminal that started this one: the core's `parent`, else the label above.
pub(in crate::window) fn started_by(record: &Value) -> Option<&str> {
    record["parent"].as_str().or(record["labels"][STARTER].as_str()).filter(|t| !t.is_empty())
}
/// The longest one step of an `act` may take off the UI thread, as `canopy pane` waits for the
/// same simulator commands. A step that stalls must not hold every later list.
const ACT_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// `waited`'s answer, or an error once `limit` passes.
async fn within(limit: std::time::Duration, waited: gpui::Task<Result<Answer, String>>, executor: gpui::BackgroundExecutor) -> Result<Answer, String> {
    use gpui::FutureExt as _;
    waited.with_timeout(limit, &executor).await
        .unwrap_or_else(|_| Err(format!("no answer after {} s: check the canvas before trying again", limit.as_secs())))
}
/// The value of [`ROLE`] for the orchestrator.
pub(crate) const ORCHESTRATOR: &str = "orchestrator";

/// A command an agent waits on the user's yes or no for, by its dialog's overlay id.
pub(crate) struct Ask {
    /// The held request, until `orchestrator.ask_wait` passes.
    reply: Option<std::sync::mpsc::Sender<Value>>,
    /// Who asked.
    asker: Asker,
    /// The command and its arguments: the same again is this same question.
    request: (String, Value),
    /// The command and the ids it names, safe to type.
    about: String,
    /// Counts the commands that waited on this, so an earlier one's timer leaves a later one be.
    waits: u32,
    /// Set for an ordinary agent: a yes runs the command as that agent, not as the user.
    agent: Option<AgentAsk>,
    /// Set for `app.propose`: a yes writes exactly this.
    proposal: Option<Box<super::propose::Ready>>,
}

#[derive(Clone, Default)]
pub(crate) struct AgentAsk {
    /// What Always allow remembers.
    entry: Option<tier::AgentAllowed>,
    /// The free pane offered for reuse. No other agent is offered it while this waits.
    reuse: Option<String>,
}

/// How long `canopy pane list` may take to read every terminal's recent lines, and how many it
/// reads at once. One busy terminal can take over a second, so in turn they add up.
const READ_ALL: std::time::Duration = std::time::Duration::from_secs(5);
const READERS: usize = 4;

/// Reads each of `ids`, [`READERS`] at a time, all within `limit`. A read that fails or runs out
/// of time says so in place of its text.
fn read_all(ids: &[String], limit: std::time::Duration, read: impl Fn(&str, std::time::Duration) -> Result<String, String> + Sync) -> HashMap<String, String> {
    let deadline = std::time::Instant::now() + limit;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let worker = || {
        let mut out = vec![];
        while let Some(id) = ids.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let text = if left.is_zero() { Err("not read in time".to_owned()) } else { read(id, left) };
            out.push((id.clone(), text.unwrap_or_else(|e| format!("(cannot read: {e})"))));
        }
        out
    };
    std::thread::scope(|s| {
        let readers: Vec<_> = (0..READERS.min(ids.len())).map(|_| s.spawn(worker)).collect();
        readers.into_iter().flat_map(|r| r.join().unwrap_or_default()).collect()
    })
}

/// What a process Canopy cannot place is told.
pub(in crate::window) const UNKNOWN_CALLER: &str = "Canopy cannot tell which terminal this came from, so only ping, status and commands work. Run it in a Canopy terminal, or start the agent there. To be asked each time instead, set agents.unknown_callers = \"ask\" in config.toml";

/// How long typing a late answer may take, off the UI thread.
const TELL_TIME: std::time::Duration = std::time::Duration::from_secs(60);
/// The most of one argument, and of all of them, an approval card shows.
const SHOWN_VALUE: usize = 80;
const SHOWN_LINE: usize = 240;
/// How many questions one asker may have waiting: past it, the next command is refused.
const WAITING_ASKS: usize = 3;

/// The user's answer as the asking command reads it, with the line typed into its terminal when
/// it has stopped reading: `about` and ids only, never the result's or the agent's words.
/// `result` is the command's reply, `None` for a no.
fn answer_to(asker: &Asker, about: &str, result: Option<Value>) -> Value {
    let (mut reply, text) = match result {
        Some(result) => {
            let made: Vec<&str> = ["terminal", "pane"].iter().filter_map(|k| result[*k].as_str()).filter(|id| crate::caller::valid_id(id)).collect();
            let ran = if result["error"].is_null() { "and it ran" } else { "but it failed: check before you try again" };
            let ids = if made.is_empty() { String::new() } else { format!(" Result: {}.", made.join(", ")) };
            let text = format!("Canopy: the user approved your {about} request, {ran}.{ids}");
            let mut reply = if result.is_object() { result } else { json!({"result": result}) };
            reply["approved"] = json!(true);
            (reply, text)
        }
        None => {
            let error = format!("the user said no to {about}. Nothing was run.");
            (json!({"error": error, "approved": false}), format!("Canopy: {error}"))
        }
    };
    reply["tell"] = json!(Tell { asker: asker.clone(), text });
    reply
}

/// `text` on one line of plain text, cut at `max` characters with `…`.
pub(super) fn plain(text: &str, max: usize) -> String {
    // Controls and the invisible characters that reorder or hide text.
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let mut out: String = text.chars().take(max).map(|c| if hidden(c) { '?' } else { c }).collect();
    if text.chars().nth(max).is_some() { out.push('…'); }
    out
}

/// The first thing a command's description says, without what is in brackets.
fn does(about: &str) -> String {
    let first = about.split_once(". ").map_or(about, |(first, _)| first).trim_end_matches('.');
    let mut depth = 0u32;
    let plain: String = first.chars().filter(|c| match c {
        '(' => { depth += 1; false }
        ')' => { depth = depth.saturating_sub(1); false }
        _ => depth == 0,
    }).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",").replace(" ;", ";").replace(" :", ":")
}

/// What an approval card says is approved: the command, then each argument it was given.
fn shown_command(command: &str, args: &Value) -> String {
    const FIRST: [&str; 7] = ["key", "value", "terminal", "pane", "terminals", "panes", "id"];
    let mut given: Vec<(&String, &Value)> = args.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).collect();
    given.sort_by_key(|(name, _)| FIRST.iter().position(|f| f == name).unwrap_or(FIRST.len()));
    let line = given.into_iter().fold(command.to_owned(), |line, (name, value)| {
        let value = value.as_str().filter(|v| !v.is_empty()).map_or_else(|| value.to_string(), str::to_owned);
        format!("{line} · {name}: {}", plain(&value, SHOWN_VALUE))
    });
    plain(&line, SHOWN_LINE)
}

/// The orchestrator's and an unknown program's question: who is named in the title, who asks in
/// the detail, and what the choice means.
fn run_question(who: &str, by: &str, choice: &str, name: &str, args: &Value, always: Option<String>, destructive: bool) -> Value {
    json!({
        "title": format!("Let {who} run {name}?"),
        "detail": format!("{by} asks to run {}\n{choice}", shown_command(name, args)),
        "destructive": destructive, "accept": "Allow", "dontAsk": always.is_some(), "dontAskLabel": always,
    })
}

/// Why an agent may not start the program its command names: it may ask for a plain shell (no
/// `argv`) or for one of `agents` (name and programs.json `run`, installed ones), exactly as
/// listed, with a `task` that cannot be read as a flag. Otherwise it could run anything unasked.
fn start_refusal(args: &Value, agents: impl FnOnce() -> Result<Vec<(String, Vec<String>)>, String>) -> Option<String> {
    let argv = args.get("argv").filter(|v| !v.is_null())?;
    let Ok(argv) = serde_json::from_value::<Vec<String>>(argv.clone()) else { return Some("argv is a list of strings".into()) };
    if argv.is_empty() { return None; }
    let agents = match agents() { Ok(agents) => agents, Err(e) => return Some(e) };
    if !agents.iter().any(|(_, run)| *run == argv) {
        let listed = agents.iter().map(|(_, run)| json!(run).to_string()).collect::<Vec<_>>().join(", ");
        return Some(format!("an agent may only start an installed agent or a plain shell: leave argv out for a shell, or give one of {listed}. For arguments such as a model, use canopy spawn"));
    }
    args["task"].as_str().is_some_and(|t| t.trim_start().starts_with('-')).then(|| "task may not start with -: it would be read as a flag".into())
}

/// The installed agents and how programs.json starts each.
fn installed_agents() -> Result<Vec<(String, Vec<String>)>, String> {
    let installed = crate::mods::installed_cached(None, crate::chat::agent_commands().into_values().collect(), crate::programs::installed)?;
    Ok(crate::programs::startable().iter()
        .filter_map(|a| Some((a["key"].as_str()?.to_owned(), serde_json::from_value::<Vec<String>>(a["run"].clone()).ok()?)))
        .filter(|(_, run)| run.first().is_some_and(|c| installed.contains(c)))
        .collect())
}

/// What a pane is called in the list, for kinds that have no terminal name.
pub(super) fn pane_title(pane: &canvas::Pane) -> String {
    let file = |path: &str| std::path::Path::new(path).file_name().map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
    match &pane.kind {
        canvas::Kind::File { path, .. } | canvas::Kind::Image { path } | canvas::Kind::Pdf { path, .. } => file(path),
        canvas::Kind::Browser { page, .. } => if page.title.is_empty() { page.url.clone() } else { page.title.clone() },
        // The visual's name, not the version file it happens to show.
        canvas::Kind::Visual { path, .. } => crate::visual::Visual::parse(std::path::Path::new(path)).map_or_else(|| file(path), |v| v.name.as_str().to_owned()),
        canvas::Kind::Mod { kind, .. } => kind.clone(),
        canvas::Kind::Sim { udid } => if udid.is_empty() { "simulator".into() } else { format!("simulator {udid}") },
        canvas::Kind::Terminal { .. } => pane.id.clone(),
    }
}

/// How Undo opens a closed pane again, and whether that brings back all it held. `None`: it
/// cannot open it.
fn reopening(pane: &canvas::Pane) -> Option<(Open, bool)> {
    match &pane.kind {
        canvas::Kind::File { path, role } => Some((Open::File(path.clone()), *role == canvas::FileRole::Doc)),
        // One address comes back: not the other tabs, a fixed size or the local file it shows.
        canvas::Kind::Browser { viewport, source, .. } => Some((Open::Browser(pane.url().unwrap_or_default().to_owned()), viewport.is_none() && source.is_none())),
        canvas::Kind::Sim { udid } => (crate::device::Id::parse(udid).platform() == Some(crate::device::Platform::Ios)).then(|| (Open::Sim(Some(udid.clone())), true)),
        canvas::Kind::Mod { kind, .. } if kind == "mod:note" => Some((Open::Note, true)),
        canvas::Kind::Terminal { .. } | canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Mod { .. } | canvas::Kind::Visual { .. } => None,
    }
}

impl AppWindow {
    pub(super) fn label_of(&self, addr: &str, key: &str) -> Option<&str> {
        self.live.get(addr)?["labels"][key].as_str().filter(|v| !v.is_empty())
    }

    /// The terminal holding the orchestrator role: the lowest address if a bad edit gave two.
    pub(super) fn orchestrator(&self) -> Option<String> {
        self.live.iter().filter(|(_, r)| r["labels"][ROLE] == ORCHESTRATOR).map(|(a, _)| a.clone()).min()
    }

    /// Whether `addr` is `ancestor` or started by it.
    fn descends(&self, addr: &str, ancestor: &str) -> bool {
        let mut at = addr;
        for _ in 0..64 {
            if at == ancestor { return true; }
            match self.live.get(at).and_then(started_by) { Some(p) => at = p, None => return false }
        }
        false
    }

    /// Whether `id` is `caller`'s: itself, or what it opened or spawned, transitively.
    fn owns(&self, id: &str, caller: &str) -> bool {
        // A sub-agent's cell is its parent's.
        let id = id.strip_prefix("sub:").and_then(|rest| rest.split(':').next()).unwrap_or(id);
        self.descends(id, caller) || self.canvas_state.opened.get(id).is_some_and(|by| self.descends(by, caller))
    }

    /// The panes and terminals a request names, each as it stands to `caller`.
    fn reach(&self, caller: &str, name: &str, args: &Value) -> (Vec<String>, Vec<tier::Target>) {
        let mut ids: Vec<String> = tier::named(name, args, caller).into_iter().map(|id| self.model.address_of(&id).unwrap_or_else(|| id.into_owned())).collect();
        // A terminal or pane id names the tab it is in.
        if name == "tab.rename" && let Some(id) = args["id"].as_str() && (self.live.contains_key(id) || self.canvas_state.doc.panes.iter().any(|p| p.id == id)) {
            ids.push(id.to_owned());
        }
        // Opening a file that is already open moves its pane to the caller and wires it there.
        if matches!(name, "canvas.pane_new" | "preview.open") && let Some(path) = args["path"].as_str()
            && let Ok(path) = std::path::Path::new(path).canonicalize() {
            let dir = crate::visual::Visual::parse(&path).map(|v| v.dir());
            let path = path.to_string_lossy();
            let doc = &self.canvas_state.doc;
            ids.extend(doc.panes.iter().filter(|p| !doc.docked(&p.id) && (p.path() == Some(&path)
                    || dir.as_deref().is_some_and(|dir| super::visual_pane::shows(p, dir))
                    || matches!(&p.kind, canvas::Kind::Browser { source: Some(source), .. } if *source == path)))
                .map(|p| p.id.clone()));
        }
        // A comment's own pane is inside its `target` object: never taken for one of the caller's.
        let unread = name.starts_with("canvas.pane_comment_") && args["target"].is_object();
        let unread = unread.then_some(tier::Target { tier: tier::Tier::Outside, terminal: false });
        if ids.is_empty() { return (ids, unread.into_iter().collect()); }
        let edges = crate::wire::all(&self.canvas_state.doc, |k| self.live.get(k).and_then(|r| r["parent"].as_str()).map(str::to_owned));
        let peers = crate::wire::neighbors(&edges, caller);
        let targets = ids.iter().map(|id| tier::Target {
            tier: if self.owns(id, caller) { tier::Tier::Own } else if peers.contains(id) { tier::Tier::Wired } else { tier::Tier::Outside },
            terminal: self.live.contains_key(id),
        }).chain(unread).collect();
        (ids, targets)
    }

    /// What the rules say of `caller` running `name`, asking and telling nobody: `canopy run`
    /// checks a whole list with it. The bool: an ordinary agent must ask the user first. Err: why
    /// it never runs, and whether the user is told.
    pub(in crate::window) fn may_run(&self, caller: &str, name: &str, args: &Value) -> Result<(tier::Effect, bool), (String, bool)> {
        // Asking a question is itself a question: it never needs a yes first.
        if name == "agent.ask" { return Ok((tier::Effect::Creates, false)); }
        // Holds with the orchestrator off too: starting a program is never a tier's to grant.
        if let Some(error) = start_refusal(args, installed_agents) { return Err((error, true)); }
        // A mod's own command says nothing about itself: it counts as a change.
        let (authority, effect) = crate::commands::find(name).map_or((None, tier::Effect::Changes), |c| (Some(c.authority), c.effect));
        let key = args["key"].as_str().filter(|_| name == "config.set");
        if let Some(key) = key.filter(|k| orchestrator::never_set(k)) { return Err((format!("only the user can change {key}"), false)); }
        // Told to the user only when it is theirs alone: they can do nothing about an agent's slip.
        let refuse = |refusal: tier::Refusal| (refusal.message(name, caller), refusal == tier::Refusal::UserOnly);
        if self.orchestrator().as_deref() == Some(caller) {
            // It may run anything but what is the user's; what it asks about is `tier::asks`.
            return if authority == Some(tier::Authority::User) { Err(refuse(tier::Refusal::UserOnly)) } else { Ok((effect, false)) };
        }
        // It turns off the user's close question for good.
        if name == "canvas.close" && args["dont_ask"] == true { return Err((format!("{name}: only the user can turn the close question off (dont_ask)"), true)); }
        let (ids, targets) = self.reach(caller, name, args);
        let widens = match name {
            // A wire gives each end rights over the other, so only the user joins what is not all the agent's.
            "wire.connect" => targets.iter().any(|t| t.tier != tier::Tier::Own),
            // Typing into a plain shell runs commands, which the agent's own CLI would have asked about.
            "agent.send" => ids.iter().any(|id| !self.live.get(id).is_some_and(is_agent)),
            // A mod's command may do anything: quick-commands.run runs a line the agent could have written.
            _ => authority.is_none(),
        };
        match tier::agent_rule(authority, effect, tier::unnamed(name, args), &targets, self.person.agents_confirm) {
            tier::Verdict::Run => Ok((effect, widens)),
            tier::Verdict::Ask => Ok((effect, true)),
            tier::Verdict::Refuse(refusal) => Err(refuse(refusal)),
        }
    }

    /// Checks a request that names a caller. `None`: run it. `Some(reply)`: it was refused (the
    /// reply says which rule) or the user was asked first.
    pub(in crate::window) fn gate(&mut self, caller: &str, name: &str, args: &Value, window: &mut Window, cx: &mut Context<Self>) -> Option<Value> {
        // The chat's own brain does not come this way: its two tools are checked in src/orchestrator.
        // A plain shell in Canopy also has $HC_TERMINAL_ID: what you type there is you, not an agent.
        if !self.live.get(caller).is_some_and(is_agent) { return None; }
        // These ask the user themselves, and show what they are about.
        if matches!(name, "app.propose" | "app.propose_undo" | "agent.ask") { return None; }
        let (effect, ask) = match self.may_run(caller, name, args) {
            Ok(allowed) => allowed,
            Err((error, false)) => return Some(json!({"error": error})),
            Err((error, true)) => return Some(self.refuse(caller, name, error, window, cx)),
        };
        if self.orchestrator().as_deref() != Some(caller) {
            if ask { return self.ask_for_agent(caller, name, args, effect, window, cx); }
            return (name == "canvas.pane_new").then(|| self.offer_reuse(caller, args, window, cx)).flatten();
        }
        let key = args["key"].as_str().filter(|_| name == "config.set");
        let guarded = key.is_some_and(orchestrator::guarded);
        let kind = tier::kind(name, key);
        if !tier::asks(self.person.orchestrator_confirm, tier::Tier::Orchestrator, effect, &kind, guarded, &self.person.orchestrator_allow) { return None; }
        let args = match self.pinned(name, args.clone()) {
            Ok(args) => args,
            Err(error) => return Some(json!({"error": error})),
        };
        let allow = tier::Allowed::try_from(kind).ok().filter(|_| !guarded);
        let choice = match &allow {
            _ if guarded => "It changes a guarded setting, so Canopy asks every time.".to_owned(),
            Some(allow) => format!("Allow it once, or choose Always allow to stop asking about {} (orchestrator.allow).", allow.covers()),
            None => "Allow it once.".to_owned(),
        };
        let asker = Asker::of(caller, &self.live[caller]);
        let who = self.terminal_name(caller);
        let destructive = guarded || effect == tier::Effect::Destroys;
        let always = allow.map(|a| format!("Always allow {}", a.covers()));
        let props = run_question(&who, "The orchestrator", &choice, name, &args, always, destructive);
        Some(self.ask_first(asker, props, name, args, None, window, cx))
    }

    /// An ordinary agent's command that needs the user's yes, unless one "Always allow" covers it.
    fn ask_for_agent(&mut self, caller: &str, name: &str, args: &Value, effect: tier::Effect, window: &mut Window, cx: &mut Context<Self>) -> Option<Value> {
        let args = match self.pinned(name, args.clone()) {
            Ok(args) => args,
            Err(error) => return Some(json!({"error": error})),
        };
        // Only the user opens a dialog that runs commands: a yes would not change that, so run and refuse.
        if self.dialog_named(name, &args).is_some() { return None; }
        // A phone or a leased device is refused as before: a yes would not get past it.
        let outer = self.control_caller.replace(caller.to_owned());
        let refused = self.device_gate(name, &args, true).or_else(|| self.lease_gate(name, &args, window, cx));
        self.control_caller = outer;
        if refused.is_some() { return refused; }
        let entry = self.allowance(caller, name, &args);
        if entry.as_ref().is_some_and(|e| self.person.agents_allow.contains(e)) { return None; }
        let asker = Asker::of(caller, &self.live[caller]);
        let props = self.plain_question(caller, name, &args, entry.is_some(), effect == tier::Effect::Destroys);
        let agent = Some(AgentAsk { entry, reuse: None });
        Some(self.ask_first(asker, props, name, args, agent, window, cx))
    }

    /// An ordinary agent's question in plain words: who and what, what the command does, and the
    /// command itself in small print.
    fn plain_question(&self, caller: &str, name: &str, args: &Value, always: bool, destructive: bool) -> Value {
        let (ids, _) = self.reach(caller, name, args);
        // What is not the agent's own is what is asked about; `agents.confirm` also asks about its own.
        let mut about: Vec<&String> = ids.iter().filter(|id| !self.owns(id, caller)).collect();
        if about.is_empty() { about = ids.iter().filter(|id| *id != caller).collect(); }
        let target = about.split_first().map(|(first, rest)| {
            let first = self.shown_target(first);
            if rest.is_empty() { first } else { format!("{first} and {} more", rest.len()) }
        });
        let who = self.terminal_name(caller);
        let what = match args["verb"].as_str().filter(|_| name == "agent.check") {
            Some("read") => "Read what is on its screen".to_owned(),
            Some("wait") => "Wait until its turn ends".to_owned(),
            _ => crate::commands::find(name).map_or_else(|| format!("Run {name}"), |c| does(c.about)),
        };
        let record = &self.live[caller];
        let program = record["program"]["name"].as_str().or(record["program"]["key"].as_str()).unwrap_or("this agent");
        let cwd = record["cwd"].as_str().unwrap_or_default();
        let folder = std::path::Path::new(cwd).file_name().and_then(|f| f.to_str()).unwrap_or(cwd);
        let with = target.as_ref().map(|t| format!(" with {t}")).unwrap_or_default();
        json!({
            "title": match &target { Some(t) => format!("Let {who} use {t}?"), None => format!("Let {who} change Canopy?") },
            "detail": format!("{what}."),
            "fine": shown_command(name, args),
            "destructive": destructive, "accept": "Allow", "dontAsk": always,
            "dontAskLabel": format!("Always allow {} in {} to do this{with}", plain(program, SHOWN_VALUE), plain(folder, SHOWN_VALUE)),
        })
    }

    /// What a question calls `id`: its header's title, then the id.
    pub(super) fn shown_target(&self, id: &str) -> String {
        let name = match self.canvas_state.doc.panes.iter().find(|p| p.id == id) {
            Some(pane) => match &pane.kind {
                canvas::Kind::Terminal { .. } => self.header_name(pane),
                canvas::Kind::Browser { page, .. } if page.url.is_empty() => "the blank page".into(),
                canvas::Kind::Browser { .. } => self.browser_title(pane).0,
                canvas::Kind::Sim { udid } if udid.is_empty() => "the empty simulator".into(),
                canvas::Kind::Sim { .. } => self.sim_device(pane).map_or_else(|| pane_title(pane), |d| d.name.clone()),
                canvas::Kind::Mod { .. } => self.mod_pane_hint(pane).map_or_else(|| pane_title(pane), |hint| hint.label.clone()),
                canvas::Kind::File { .. } | canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Visual { .. } => pane_title(pane),
            },
            None if self.live.contains_key(id) => self.terminal_name(id),
            None => String::new(),
        };
        let (name, id) = (plain(&name, SHOWN_VALUE), plain(id, SHOWN_VALUE));
        if name.is_empty() || name == id { id } else { format!("{name} ({id})") }
    }

    /// What "Always allow" would remember for this request: the targets that are not the agent's
    /// own, else the paths and names it acts on. `None`: it cannot be named, so it asks each time.
    pub(in crate::window) fn allowance(&self, caller: &str, name: &str, args: &Value) -> Option<tier::AgentAllowed> {
        use crate::commands::Type;
        let record = self.live.get(caller)?;
        // An allowed wire would come back after the user removed it.
        if args["target"].is_object() || name == "wire.connect" || crate::commands::find(name).is_none() { return None; }
        let agent = format!("{}@{}", record["program"]["key"].as_str()?, record["cwd"].as_str()?);
        let (ids, targets) = self.reach(caller, name, args);
        let mut acts_on: Vec<&str> = ids.iter().zip(&targets).filter(|(_, t)| t.tier != tier::Tier::Own).map(|(id, _)| id.as_str()).collect();
        if acts_on.is_empty() { acts_on = ids.iter().map(String::as_str).collect(); }
        if acts_on.is_empty() {
            let command = crate::commands::find(name)?;
            for a in command.args {
                let value = &args[a.name];
                if value.is_null() { continue; }
                match a.ty {
                    // What it acts on is inside: no short name for it.
                    Type::Object | Type::TextOrObject | Type::Any | Type::List(_) => return None,
                    Type::Text | Type::Path | Type::Url | Type::Id | Type::Space | Type::OneOf(_) => acts_on.extend(value.as_str()),
                    _ => {}
                }
            }
        }
        tier::AgentAllowed::new(&agent, name, &acts_on)
    }

    /// Adds one entry to `agents.allow` in config.toml.
    pub(super) fn agents_allow(&mut self, entry: tier::AgentAllowed) -> Result<(), String> {
        if self.person.agents_allow.contains(&entry) { return Ok(()); }
        let mut allow = self.person.agents_allow.clone();
        allow.push(entry);
        settings::set_setting("agents.allow", &json!(allow))?;
        self.person.agents_allow = allow;
        Ok(())
    }

    // ---- a free pane instead of a new one -------------------------------------------------

    /// Whether `pane` sits unused beside `caller`: same space, no wire, no lease, not loading, no
    /// unsent comment and not already offered.
    fn free_for(&self, caller: &str, pane: &canvas::Pane) -> bool {
        let doc = &self.canvas_state.doc;
        let id = pane.id.as_str();
        // A page docked from Home carries the root space's id, a pane on its canvas none.
        let home = self.canvas_state.home_dock_space().map(|s| s.0.as_str());
        let place = |p: &canvas::Pane| p.space.clone().filter(|s| Some(s.as_str()) != home);
        let space = doc.panes.iter().find(|p| p.id == caller).and_then(place);
        let noted = self.annotation_comment_target(id).is_some_and(|t| {
            self.canvas_state.comment_sets.get(&t).is_some_and(|s| !s.comments.is_empty()) || self.canvas_state.comment_drafts.contains_key(&t)
        });
        place(pane) == space && crate::wire::neighbors(&doc.wires, id).is_empty() && self.leases.holder(id).is_none()
            && !self.page_loading(id) && !self.sim_loading(id) && !self.canvas_state.annotations.contains_key(id) && !noted
            && !self.asks.values().any(|ask| ask.agent.as_ref().and_then(|a| a.reuse.as_deref()) == Some(id))
    }

    /// The free browser or simulator pane that would do for this open: the same address or a
    /// blank page, or the same device. `None` when a wired one does already, or nothing fits.
    fn suitable_free(&self, caller: &str, args: &Value) -> Option<String> {
        if args["reuse"] != true || args["wire"] != caller || !args["device"].is_null() { return None; }
        let doc = &self.canvas_state.doc;
        let url = args["url"].as_str().map(super::browser::browser_target_url).transpose().ok()?.unwrap_or_default();
        let sim = (args["kind"] == "sim").then(|| args["udid"].as_str().map(crate::sim::Target::parse));
        let target = match &sim {
            Some(sim) => pane_commands::ReuseTarget::Sim(sim.as_ref()),
            None if args["kind"] == "browser" => pane_commands::ReuseTarget::Browser(&url),
            None => return None,
        };
        let me = crate::comments::AgentAddr(caller.to_owned());
        let skip = |id: &str| self.leases.refuses(id, crate::lease::Who::Agent(caller));
        // A wired match is taken as before; an unclear one is the open's own error.
        if !matches!(pane_commands::wired_pane(doc, &me, target, false, &skip), Ok(None)) { return None; }
        doc.panes.iter().filter_map(|pane| {
            let fit = match (&sim, &pane.kind) {
                (None, canvas::Kind::Browser { page, .. }) if !url.is_empty() && pane_commands::same_browser_address(&page.url, &url) => 2,
                (None, canvas::Kind::Browser { page, .. }) if page.url.is_empty() => 1,
                (Some(wanted), canvas::Kind::Sim { udid }) if !self.is_phone(&pane.id) => match wanted {
                    Some(crate::sim::Target::Udid(wanted)) if udid == wanted => 2,
                    Some(crate::sim::Target::Booted) if self.sim_device(pane).is_some_and(|d| d.booted) => 2,
                    _ if udid.is_empty() => 1,
                    _ => return None,
                },
                _ => return None,
            };
            self.free_for(caller, pane).then_some((fit, &pane.id))
        }).rev().max_by_key(|(fit, _)| *fit).map(|(_, id)| id.clone())
    }

    /// Asks "Use it" or "Open a new one" before an agent opens a page or simulator beside a free
    /// one. `None`: nothing to ask, open as usual.
    fn offer_reuse(&mut self, caller: &str, args: &Value, window: &mut Window, cx: &mut Context<Self>) -> Option<Value> {
        self.held_reply.as_ref()?;
        let asker = Asker::of(caller, &self.live[caller]);
        let request = ("canvas.pane_new".to_owned(), args.clone());
        // Killed and tried again: the same question waits on.
        if let Some(id) = self.asks.iter().find(|(_, ask)| ask.asker == asker && ask.request == request).map(|(id, _)| id.clone()) {
            return Some(self.hold_ask(id, window, cx));
        }
        let pane = self.suitable_free(caller, args)?;
        // Too many waiting already: a new pane needs no question.
        if self.crowded(&asker) { return None; }
        let name = self.shown_target(&pane);
        let who = self.terminal_name(caller);
        let kind = if args["kind"] == "sim" { "simulator" } else { "browser" };
        let props = json!({
            "title": format!("Use {name} for {who}?"),
            "detail": format!("{who} is opening a {kind}. This one is free. Using it wires it to {who}."),
            "accept": "Use it", "cancel": "Open a new one",
        });
        let agent = Some(AgentAsk { entry: None, reuse: Some(pane) });
        let ask = Ask { reply: None, asker, about: format!("canvas.pane_new ({kind})"), request, waits: 0, agent, proposal: None };
        Some(self.enqueue(ask, props, window, cx))
    }

    fn crowded(&self, asker: &Asker) -> bool {
        self.asks.values().filter(|ask| ask.asker == *asker).count() >= WAITING_ASKS
    }

    /// Puts a question in line, shows it if none is up, and holds the command for its answer.
    fn enqueue(&mut self, ask: Ask, mut props: Value, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let id = mods::new_overlay_id();
        let (command, args) = &ask.request;
        props["command"] = json!({"name": "orchestrator.run", "args": {"command": command, "args": args, "ask": id}});
        self.asks.insert(id.clone(), ask);
        self.ask_queue.push_back((id.clone(), json!({"mod":"confirm","kind":"dialog","width":props["width"].as_u64().unwrap_or(400),"props":props})));
        self.show_next_ask(window, cx);
        self.hold_ask(id, window, cx)
    }

    /// Puts an agent's own question (quiet.rs) in the same one-at-a-time line.
    pub(super) fn queue_question(&mut self, id: String, asker: Asker, spec: Value, window: &mut Window, cx: &mut Context<Self>) {
        let ask = Ask { reply: None, asker, about: "agent.ask".into(), request: ("agent.ask".into(), Value::Null), waits: 0, agent: None, proposal: None };
        self.asks.insert(id.clone(), ask);
        self.ask_queue.push_back((id, spec));
        self.show_next_ask(window, cx);
    }

    /// One question at a time: opens the oldest waiting one once none is up, and tells the dialog
    /// how many wait behind it. A question no longer asked (answered, or its agent gone) is skipped.
    pub(in crate::window) fn show_next_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_queue.retain(|(id, _)| self.asks.contains_key(id));
        if !self.overlays.iter().any(|o| self.asks.contains_key(&o.id))
            && let Some((id, spec)) = self.ask_queue.pop_front() {
            self.open_overlay(id, spec, window, cx);
        }
        mods::set_shared("confirm.waiting".into(), json!(self.ask_queue.len()));
    }

    /// A question closed without a yes: a no, except that a declined reuse opens a new pane.
    pub(in crate::window) fn ask_closed(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        if ask.request.0 == "agent.ask" { return self.question_declined(&ask.asker); }
        if !ask.agent.as_ref().is_some_and(|a| a.reuse.is_some()) { return self.answer_ask(ask, None, window, cx); }
        // After the dialog is gone.
        cx.defer_in(window, |this, window, cx| this.run_for_asker(ask, false, window, cx));
    }

    /// Runs a command for the agent that sent it, past the gate: the device's switch and lease
    /// still hold, and a pane it makes is remembered as its own.
    pub(in crate::window) fn run_checked(&mut self, name: &str, args: Value, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let agent = self.lease_agent();
        if let Some(refused) = self.device_gate(name, &args, agent.is_some()).or_else(|| self.lease_gate(name, &args, window, cx)) { return refused; }
        let before = self.canvas_state.doc.panes.len();
        let reply = self.run_as(name, args, false, window, cx);
        if let Some((caller, _)) = agent {
            for pane in self.canvas_state.doc.panes.iter().skip(before).filter(|p| p.terminal().is_none()) {
                self.canvas_state.opened.insert(pane.id.clone(), caller.clone());
            }
        }
        reply
    }

    /// Runs what the user answered as the asking agent, never as the user, and gives it the
    /// reply. `yes` only matters to a reuse question.
    fn run_for_asker(&mut self, ask: Ask, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (name, mut args) = ask.request.clone();
        let caller = ask.asker.terminal.clone();
        if let Some(pane) = ask.agent.as_ref().and_then(|a| a.reuse.clone()) {
            if !yes {
                if let Some(map) = args.as_object_mut() { map.remove("reuse"); }
            } else if self.canvas_state.doc.panes.iter().find(|p| p.id == pane).is_some_and(|p| self.free_for(&caller, p))
                && self.canvas_state.doc.connect(&pane, &caller) {
                // Wired, the ordinary open finds it.
                self.canvas_changed(cx);
            }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let held = self.held_reply.replace(tx);
        let outer = self.control_caller.replace(caller);
        let now = self.run_checked(&name, args, window, cx);
        self.control_caller = outer;
        // Still held: the command answered here. Taken: it answers through `rx`.
        let answered = self.held_reply.take().is_some();
        self.held_reply = held;
        if answered { return self.answer_ask(ask, Some(now), window, cx); }
        let waited = cx.background_executor().spawn(async move { rx.recv().unwrap_or_else(|_| json!({"error": "the command did not answer"})) });
        cx.spawn_in(window, async move |this, cx| {
            let reply = waited.await;
            let _ = this.update_in(cx, |this, window, cx| this.answer_ask(ask, Some(reply), window, cx));
        }).detach();
    }

    /// A command from a process Canopy cannot place (`agents.unknown_callers`): refused, or the
    /// user is asked about each one. What only the user decides is never asked.
    pub(in crate::window) fn gate_unknown(&mut self, name: &str, args: Value, window: &mut Window, cx: &mut Context<Self>) -> Value {
        if self.person.agents_unknown_callers == crate::settings::UnknownCallers::Refuse { return json!({"error": UNKNOWN_CALLER}); }
        let Some(command) = crate::commands::find(name) else { return json!({"error": UNKNOWN_CALLER}) };
        let key = args["key"].as_str().filter(|_| name == "config.set");
        if command.authority == tier::Authority::User || key.is_some_and(orchestrator::never_set) {
            return json!({"error": format!("{name}: only the user at the window can run this")});
        }
        if let Some(error) = start_refusal(&args, installed_agents) { return json!({"error": error}); }
        let args = match self.pinned(name, args) { Ok(args) => args, Err(error) => return json!({"error": error}) };
        let choice = "Canopy cannot tell which program this is. Allow it only if you just ran it yourself.";
        let props = run_question("an unknown program", "A program outside Canopy's terminals", choice, name, &args, None, true);
        self.ask_first(Asker::outside(), props, name, args, None, window, cx)
    }

    /// Holds a command for the user's yes or no, asked with the confirm dialog's `props`.
    #[allow(clippy::too_many_arguments)]
    fn ask_first(&mut self, asker: Asker, props: Value, name: &str, args: Value, agent: Option<AgentAsk>, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let request = (name.to_owned(), args);
        // Killed and tried again: the same question waits on, and one yes runs it once.
        if let Some(id) = self.asks.iter().find(|(_, ask)| ask.asker == asker && ask.request == request).map(|(id, _)| id.clone()) {
            return self.hold_ask(id, window, cx);
        }
        if self.crowded(&asker) {
            return json!({"error": format!("{name}: {WAITING_ASKS} of your questions already wait for the user. Wait for their answers before you ask for more")});
        }
        let args = &request.1;
        // Ids that name something here, so typing them back types nothing else.
        let ids: Vec<String> = tier::named(name, args, "").into_iter().map(|id| id.into_owned()).filter(|id| !id.is_empty()).chain(args["id"].as_str().map(str::to_owned))
            .filter(|id| crate::caller::valid_id(id) && (self.live.contains_key(id) || self.model.tab(id).is_some() || self.model.space(id).is_some() || self.canvas_state.doc.panes.iter().any(|p| &p.id == id))).collect();
        let about = if ids.is_empty() { name.to_owned() } else { format!("{name} on {}", ids.join(", ")) };
        self.enqueue(Ask { reply: None, asker, request, about, waits: 0, agent, proposal: None }, props, window, cx)
    }

    /// Asks the user about a proposal (propose.rs). The same again waits on the same question.
    pub(super) fn ask_proposal(&mut self, caller: Option<&str>, args: Value, ready: Box<super::propose::Ready>, props: Value, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let asker = caller.and_then(|c| Some(Asker::of(c, self.live.get(c).filter(|r| is_agent(r))?))).unwrap_or_else(Asker::outside);
        let request = ("app.propose".to_owned(), args);
        if let Some(id) = self.asks.iter().find(|(_, ask)| ask.asker == asker && ask.request == request).map(|(id, _)| id.clone()) {
            return self.hold_ask(id, window, cx);
        }
        if self.crowded(&asker) {
            return json!({"error": format!("app.propose: {WAITING_ASKS} of your questions already wait for the user. Wait for their answers before you ask for more")});
        }
        self.enqueue(Ask { reply: None, asker, request, about: "app.propose".into(), waits: 0, agent: None, proposal: Some(ready) }, props, window, cx)
    }

    /// Tells an agent why its command was not run, and the person with it.
    fn refuse(&mut self, caller: &str, name: &str, error: String, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let who = self.terminal_name(caller);
        self.toast(Toast { title: format!("{who} was refused {name}"), body: Some(error.clone()), level: Level::Warning,
            action: Some(("agent.focus".into(), json!({"terminal": caller}))) }, window, cx);
        json!({"error": error})
    }

    /// Names the target a command would otherwise take when it runs, after the user looked
    /// elsewhere: what is approved is what was shown. Err: it has none to name now.
    fn pinned(&self, command: &str, mut args: Value) -> Result<Value, String> {
        // What closes with no argument depends on the focus, the selection and the wires.
        if command == "canvas.close" && ["terminal", "terminals", "pane", "panes"].iter().all(|k| args[*k].is_null()) {
            return Err("canvas.close: name what to close (terminal, terminals, pane or panes), so the user can see it before allowing it".into());
        }
        let selected = || self.canvas_state.selected.last().cloned();
        let (key, current) = match command {
            "tab.close" | "tab.rename" | "tab.move" => ("id", self.model.active_tab().map(|t| t.id.clone())),
            "space.close" | "space.rename" | "space.move" => ("id", self.model.active.clone()),
            "pane.close" if self.has_canvas() => ("pane", selected()),
            // With a layout block focused the command refuses: the pane behind it is not the one.
            "pane.close" => ("pane", self.model.focused_pane().filter(|_| terminal_block(&self.chrome, self.focused_pane.as_deref()).is_none())),
            "layout.reset" => ("name", Some(self.layout_name.clone())),
            "canvas.browser_tab_close" => ("pane", self.selected_browser()),
            "canvas.sim_shutdown" => ("pane", self.selected_sim()),
            "canvas.pdf_clear" => ("pane", selected()),
            _ => return Ok(args),
        };
        if args[key].is_null() {
            let Some(current) = current else { return Err(format!("{command}: name the {key} to act on")) };
            if !args.is_object() { args = json!({}); }
            args[key] = json!(current);
        }
        Ok(args)
    }

    /// Keeps the asking command waiting for `orchestrator.ask_wait`, then lets it go with a note;
    /// the answer reaches it either way. Returns what a request nobody holds is told.
    fn hold_ask(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let later = if self.asks.get(&id).is_some_and(|ask| ask.asker.is_outside()) {
            "the user has not answered yet and the command has not run. It runs if they allow it while the window is open."
        } else {
            "the user has not answered yet and the command has not run. Do not retry: Canopy types the answer into your terminal when they do, while you are still running there. Nothing runs if the window closes first."
        };
        let reply = self.held_reply.take();
        if let Some(reply) = &reply { let _ = reply.send(json!({"waiting": true})); }
        let Some(ask) = self.asks.get_mut(&id) else { return json!({"asked": later}) };
        if let Some(earlier) = std::mem::replace(&mut ask.reply, reply) { let _ = earlier.send(json!({"asked": later})); }
        ask.waits += 1;
        let turn = ask.waits;
        let wait = std::time::Duration::from_secs(self.person.orchestrator_ask_wait.into());
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, _| {
                if let Some(reply) = this.asks.get_mut(&id).filter(|ask| ask.waits == turn).and_then(|ask| ask.reply.take()) { let _ = reply.send(json!({"asked": later})); }
            });
        }).detach();
        json!({"asked": later})
    }

    /// Closes the dialogs of agents that are gone: nothing they asked for runs.
    pub(in crate::window) fn close_stale_asks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_stale_questions();
        let stale: Vec<String> = self.asks.iter().filter(|(_, ask)| !ask.asker.is_outside() && !self.live.get(&ask.asker.terminal).is_some_and(|r| ask.asker.still_in(r))).map(|(id, _)| id.clone()).collect();
        for id in stale {
            // Taken first: closing the dialog must not answer it.
            let Some(ask) = self.asks.remove(&id) else { continue };
            if let Some(reply) = &ask.reply { let _ = reply.send(json!({"error": "the agent that asked is gone; nothing was run", "approved": false})); }
            self.close_overlay(&id, window, cx);
            let about = if ask.request.0 == "agent.ask" { "Closed an agent's question".to_owned() } else { format!("Closed a question about {}", ask.request.0) };
            self.toast(Toast { title: about, body: Some("The agent that asked is gone. Nothing was run.".into()), level: Level::Info, action: None }, window, cx);
        }
        // A waiting one that went leaves the count, and the next one may show.
        self.show_next_ask(window, cx);
    }

    /// Gives the asking agent the user's answer: to the waiting command, else typed into its
    /// terminal.
    pub(in crate::window) fn answer_ask(&mut self, ask: Ask, result: Option<Value>, window: &mut Window, cx: &mut Context<Self>) {
        let mut answer = answer_to(&ask.asker, &ask.about, result);
        if let Some(reply) = &ask.reply {
            match reply.send(answer) {
                Ok(()) => return,
                Err(unread) => answer = unread.0,
            }
        }
        if let Ok(tell) = serde_json::from_value(answer["tell"].take()) { self.tell(tell, window, cx); }
    }

    /// Types a late answer into its asker's terminal, when the same agent still runs there and
    /// waits on no prompt of its own; says so otherwise. Every late answer comes through here.
    pub(in crate::window) fn tell(&mut self, Tell { asker, text }: Tell, window: &mut Window, cx: &mut Context<Self>) {
        if asker.is_outside() { return; }
        let to = asker.terminal.clone();
        let refused = if !self.live.get(&to).is_some_and(|r| is_agent(r) && asker.still_in(r)) { Some("the agent that asked no longer runs there") }
            else if self.model.status(&to) == Some("blocked") { Some("it is waiting on a prompt, which the text would answer") }
            else { None };
        if let Some(why) = refused { return self.not_told(&to, format!("Not typed: {why}. {text}"), window, cx); }
        let sent = cx.background_executor().spawn({
            let to = to.clone();
            async move { crate::runtime::send_cli_within(&to, &text, TELL_TIME) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let Err(error) = sent.await else { return };
            let _ = this.update_in(cx, |this, window, cx| this.not_told(&to, error, window, cx));
        }).detach();
    }

    fn not_told(&mut self, terminal: &str, why: String, window: &mut Window, cx: &mut Context<Self>) {
        let who = self.terminal_name(terminal);
        let action = self.live.contains_key(terminal).then(|| ("agent.focus".into(), json!({"terminal": terminal})));
        self.toast(Toast { title: format!("Could not tell {who} your answer"), body: Some(why), level: Level::Warning, action }, window, cx);
    }

    /// Runs one of the commands this file owns and answers the caller (unless it holds the reply).
    pub(in crate::window) fn orchestrator_command(&mut self, name: &str, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        let r = match name {
            "canvas.pane_list" => match self.pane_list(a, cx) { Some(r) => r, None => return },
            "group.set" => self.group_set(a, cx),
            "group.tile" => self.group_tile(a, window, cx),
            "orchestrator.set" => self.orchestrator_set(a.get("terminal").and_then(Value::as_str), cx),
            "orchestrator.clear" => self.orchestrator_set(None, cx),
            "orchestrator.run" => self.orchestrator_run(a, window, cx),
            "config.get" => Self::config_get(a),
            "config.set" => self.config_set(a),
            "agent.changes" => match self.agent_changes(a, person, window, cx) { Some(r) => r, None => return },
            "agent.stop" => self.agent_stop(a, cx),
            "agent.send" => match self.agent_send(a, window, cx) { Some(r) => r, None => return },
            "agent.check" => Ok(json!({"ok": true})),
            other => Err(format!("{other} is not an orchestrator command")),
        };
        self.answer(r);
    }

    /// `agent.send`: types the message off the UI thread, in the caller's name. `None` once the
    /// held reply will carry the result.
    fn agent_send(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Option<Result<Value, String>> {
        let (terminal, text) = (a["terminal"].as_str().unwrap_or_default().to_owned(), a["text"].as_str().unwrap_or_default().to_owned());
        let from = self.control_caller.clone();
        let reply = self.held_reply.take();
        let sent = cx.background_executor().spawn({
            let terminal = terminal.clone();
            async move { crate::runtime::send_as(from.as_deref(), &terminal, &text) }
        });
        if let Some(reply) = reply {
            cx.background_executor().spawn(async move {
                let _ = reply.send(sent.await.map_or_else(|e| json!({"error": e}), |()| json!({})));
            }).detach();
            return None;
        }
        cx.spawn_in(window, async move |this, cx| {
            let Err(error) = sent.await else { return };
            let _ = this.update_in(cx, |this, window, cx| this.command_error("agent.send", &error, window, cx));
        }).detach();
        Some(Ok(json!({"ok": true})))
    }

    // ---- pane list ----------------------------------------------------------------------

    /// Every pane on the canvas. Terminals' recent lines come from the core off the UI thread:
    /// with a held reply the answer is sent when they are read (`None`), else it is read here.
    fn pane_list(&mut self, a: &Value, cx: &mut Context<Self>) -> Option<Result<Value, String>> {
        let lines = match &a["lines"] {
            Value::Null => self.person.orchestrator_recent_lines,
            v => match v.as_u64().filter(|n| *n <= 200) { Some(n) => n as u32, None => return Some(Err("lines is a whole number up to 200".into())) },
        };
        let only = a["group"].as_str().filter(|g| !g.is_empty());
        let doc = &self.canvas_state.doc;
        let edges = crate::wire::all(doc, |k| self.live.get(k).and_then(|r| r["parent"].as_str()).map(str::to_owned));
        let mut rows = vec![];
        let mut reads = vec![];
        for pane in &doc.panes {
            let terminal = matches!(pane.kind, canvas::Kind::Terminal { .. });
            let group = if terminal { self.label_of(&pane.id, GROUP) } else { doc.groups.get(&pane.id).map(String::as_str) };
            if only.is_some_and(|g| group != Some(g)) { continue; }
            let name = if terminal { self.header_name(pane) } else { pane_title(pane) };
            let project = pane.space.as_deref().and_then(|s| self.model.space(s)).map(|s| self.model.space_name(s, &home()));
            let parent = self.live.get(&pane.id).and_then(|r| r["parent"].as_str()).map(str::to_owned);
            if terminal && lines > 0 { reads.push(pane.id.clone()); }
            rows.push(json!({
                "pane": pane.id, "number": self.pane_number(&pane.id), "kind": pane.kind_name(), "name": name, "project": project, "group": group,
                "status": if terminal { self.model.status(&pane.id) } else { None },
                "role": if terminal { self.label_of(&pane.id, ROLE) } else { None },
                "parent": parent, "peers": crate::wire::neighbors(&edges, &pane.id),
                "lease": self.leases.holder(&pane.id),
            }));
        }
        let core = self.core.clone();
        let finish = move |mut rows: Vec<Value>| {
            let texts = read_all(&reads, READ_ALL, |id, left| {
                let reply = core.call_timeout("terminal.read", json!({"terminal": id, "lines": lines}), left).map_err(|e| format!("{e:#}"))?;
                Ok(reply["text"].as_str().unwrap_or_default().to_owned())
            });
            for row in &mut rows {
                let id = row["pane"].as_str().unwrap_or_default().to_owned();
                if let Some(text) = texts.get(&id) { row["recent"] = json!(canvas::envelope(&id, "terminal", &[], text)); }
            }
            json!({"panes": rows})
        };
        match self.held_reply.take() {
            Some(tx) => {
                cx.background_executor().spawn(async move { let _ = tx.send(finish(rows)); }).detach();
                None
            }
            None => Some(Ok(finish(rows))),
        }
    }

    // ---- what a helper changed ------------------------------------------------------------

    /// Where `terminal`'s repository stood when it started, read off the UI thread.
    fn changes_of(&self, terminal: &str, cx: &mut Context<Self>) -> Result<gpui::Task<Result<crate::changes::Since, String>>, String> {
        let record = self.live.get(terminal).ok_or_else(|| format!("no running terminal {terminal:?}"))?;
        if terminal.contains('/') { return Err(format!("{terminal} runs on another computer: its changes are not read")); }
        // The folder it was started in, not the one it has moved to since.
        let folder = std::path::PathBuf::from(record["cwd"].as_str().ok_or_else(|| format!("the folder {terminal} started in is not known"))?);
        let started = record["created_ms"].as_u64().ok_or_else(|| format!("when {terminal} started is not known"))?;
        Ok(cx.background_executor().spawn(async move { crate::changes::since(&folder, started) }))
    }

    /// `agent.changes`: the user gets a Changes pane (`None` once it is on its way), an agent
    /// the report.
    fn agent_changes(&mut self, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<Result<Value, String>> {
        let terminal = a["terminal"].as_str().unwrap_or_default().to_owned();
        let since = match self.changes_of(&terminal, cx) { Ok(since) => since, Err(e) => return Some(Err(e)) };
        if person {
            let name = self.terminal_name(&terminal);
            cx.spawn_in(window, async move |this, cx| {
                let since = since.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    let opened = since.and_then(|since| this.open_changes(&since, &name, window, cx));
                    if let Err(e) = opened {
                        this.toast(Toast { title: format!("Cannot show what {name} changed"), body: Some(e), level: Level::Error,
                            action: Some(("agent.focus".into(), json!({"terminal": terminal}))) }, window, cx);
                    }
                });
            }).detach();
            return Some(Ok(json!({"ok": true})));
        }
        let Some(reply) = self.held_reply.take() else { return Some(Err("agent.changes answers a command line request".into())) };
        cx.background_executor().spawn(async move {
            let answer = match since.await.and_then(|since| since.report().map(|text| (since, text))) {
                Ok((since, text)) => json!({"terminal": terminal, "folder": since.folder, "base": since.base, "text": crate::canvas::envelope(&terminal, "changes", &[], &text)}),
                Err(e) => json!({"error": e}),
            };
            let _ = reply.send(answer);
        }).detach();
        None
    }

    fn open_changes(&mut self, since: &crate::changes::Since, name: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let reply = self.run_as("canvas.pane_new", json!({"kind": "mod:changes", "place": "canvas"}), true, window, cx);
        let pane = reply["pane"].as_str().ok_or_else(|| reply["error"].as_str().unwrap_or("the Changes pane did not open").to_owned())?.to_owned();
        let props = json!({"folder": since.folder, "base": since.base, "since": name});
        let set = self.run_as("canvas.pane_set", json!({"pane": pane, "props": props}), true, window, cx);
        set["error"].as_str().map_or(Ok(()), |e| Err(e.to_owned()))
    }

    // ---- groups -------------------------------------------------------------------------

    fn group_set(&mut self, a: &Value, cx: &mut Context<Self>) -> Result<Value, String> {
        let id = a["pane"].as_str().ok_or("group.set needs pane")?;
        let name = a["name"].as_str().unwrap_or("").trim().to_owned();
        tier::valid_group(&name)?;
        let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        if matches!(pane.kind, canvas::Kind::Terminal { .. }) {
            self.set_label(id, GROUP, &name, cx)?;
        } else if name.is_empty() {
            self.canvas_state.doc.groups.remove(id);
            self.canvas_changed(cx);
        } else {
            self.canvas_state.doc.groups.insert(id.to_owned(), name.clone());
            self.canvas_changed(cx);
        }
        Ok(json!({"pane": id, "group": if name.is_empty() { Value::Null } else { json!(name) }}))
    }

    /// Writes one label through the runtime and shows it at once; the core's event repeats it.
    fn set_label(&mut self, terminal: &str, key: &str, value: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let rec = self.live.get_mut(terminal).ok_or_else(|| format!("no running terminal {terminal:?}"))?;
        if !rec["labels"].is_object() { rec["labels"] = json!({}); }
        if value.is_empty() { rec["labels"].as_object_mut().map(|m| m.remove(key)); } else { rec["labels"][key] = json!(value); }
        let (core, terminal, labels) = (self.core.clone(), terminal.to_owned(), json!({ key: value }));
        cx.background_executor().spawn(async move {
            if let Err(e) = core.label(&terminal, labels) { tracing::warn!("label {terminal}: {e}"); }
        }).detach();
        Ok(())
    }

    fn group_tile(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let name = a["name"].as_str().unwrap_or_default().trim();
        let doc = &self.canvas_state.doc;
        let members: Vec<String> = doc.panes.iter().filter(|p| matches!(p.kind, canvas::Kind::Terminal { .. }) && self.label_of(&p.id, GROUP) == Some(name)).map(|p| p.id.clone()).collect();
        if members.is_empty() { return Err(format!("no terminal is in group {name:?}: put one there with group.set")); }
        if members.len() < 2 { return Err(format!("group {name:?} has one terminal: tile view needs two or more")); }
        // Tile view holds only what is on screen, and with nothing of the group there it would
        // tile everything else.
        let (members, away): (Vec<String>, Vec<String>) = members.into_iter().partition(|id| doc.panes.iter().any(|p| &p.id == id && self.joins_tiles(p)));
        if members.len() < 2 {
            return Err(format!("group {name:?} is not on the canvas in front ({} elsewhere or hidden): go to its space first", away.join(", ")));
        }
        // Tile view tiles the selection when two or more are selected, so leave it, select, enter.
        self.leave_tile(self.person.tile_zoom_out, window, cx);
        self.canvas_state.selected = members.clone();
        self.tile_canvas(true, window, cx);
        Ok(json!({"group": name, "panes": members}))
    }

    // ---- the role -----------------------------------------------------------------------

    /// Gives the role to `terminal`, or to nobody. The previous holder loses it.
    fn orchestrator_set(&mut self, terminal: Option<&str>, cx: &mut Context<Self>) -> Result<Value, String> {
        if !self.person.orchestrator_enabled { return Err("the orchestrator is off: set orchestrator.enabled = true in config.toml".into()); }
        if let Some(t) = terminal {
            let rec = self.live.get(t).ok_or_else(|| format!("no running terminal {t:?}"))?;
            if !canvas_agent(rec) { return Err(format!("{t} is not an agent: only an agent can be the orchestrator")); }
        }
        let holders: Vec<String> = self.live.iter().filter(|(a, r)| r["labels"][ROLE] == ORCHESTRATOR && Some(a.as_str()) != terminal).map(|(a, _)| a.clone()).collect();
        for old in &holders { self.set_label(old, ROLE, "", cx)?; }
        if let Some(t) = terminal { self.set_label(t, ROLE, ORCHESTRATOR, cx)?; }
        cx.notify();
        Ok(json!({"orchestrator": terminal}))
    }

    /// What the confirm dialog runs: the command an orchestrator asked for, as the person.
    fn orchestrator_run(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let name = a["command"].as_str().ok_or("orchestrator.run needs command")?.to_owned();
        // Taken first, so closing the dialog afterwards does not read as a no.
        let mut ask = match a["ask"].as_str() {
            Some(id) => {
                let ask = self.asks.remove(id).ok_or("that question was already answered")?;
                self.close_overlay(id, window, cx);
                Some(ask)
            }
            None => None,
        };
        if let Some(mut ask) = ask.take_if(|ask| ask.proposal.is_some()) && let Some(ready) = ask.proposal.take() {
            let reply = self.apply_proposal(*ready, a["dont_ask"] == true, window, cx);
            self.answer_ask(ask, Some(reply), window, cx);
            return Ok(json!({"ok": true}));
        }
        if let Some((ask, agent)) = ask.as_ref().and_then(|ask| Some((ask, ask.agent.clone()?))) {
            if a["dont_ask"] == true && let Some(entry) = agent.entry && let Err(e) = self.agents_allow(entry) {
                self.toast(Toast { title: format!("Could not save agents.allow for {}", ask.request.0), body: Some(e), level: Level::Error, action: None }, window, cx);
            }
        } else if a["dont_ask"] == true {
            let command = crate::commands::find(&name).ok_or_else(|| format!("no command {name}"))?;
            // Failing to remember must not drop the answer the agent waits for.
            if let Err(e) = self.orchestrator_allow(&[&tier::kind(command.name, a["args"]["key"].as_str())]) {
                self.toast(Toast { title: "Could not save orchestrator.allow".into(), body: Some(e), level: Level::Error, action: None }, window, cx);
            }
        }
        let ask = match ask {
            Some(ask) if ask.agent.is_some() => {
                self.run_for_asker(ask, true, window, cx);
                return Ok(json!({"ok": true}));
            }
            ask => ask,
        };
        let reply = self.run_as(&name, a["args"].clone(), true, window, cx);
        if let Some(ask) = ask { self.answer_ask(ask, Some(reply.clone()), window, cx); }
        match reply["error"].as_str() { Some(e) => Err(e.to_owned()), None => Ok(reply) }
    }

    /// Adds kinds to `orchestrator.allow` in config.toml.
    pub(in crate::window) fn orchestrator_allow(&mut self, kinds: &[&str]) -> Result<(), String> {
        let mut allow = self.person.orchestrator_allow.clone();
        for kind in kinds {
            let allowed = tier::Allowed::try_from((*kind).to_owned())?;
            if !allow.contains(&allowed) { allow.push(allowed); }
        }
        if allow == self.person.orchestrator_allow { return Ok(()); }
        settings::set_setting("orchestrator.allow", &json!(allow))?;
        self.person.orchestrator_allow = allow;
        Ok(())
    }

    // ---- config and stop ----------------------------------------------------------------

    fn config_get(a: &Value) -> Result<Value, String> {
        let key = a["key"].as_str().ok_or("config.get needs key")?;
        Ok(json!({"key": key, "value": settings::get_setting(key)?}))
    }

    fn config_set(&mut self, a: &Value) -> Result<Value, String> {
        let key = a["key"].as_str().ok_or("config.set needs key")?;
        settings::set_setting(key, &a["value"])?;
        // The file watcher applies it like a hand edit; the reply says what is stored now.
        Ok(json!({"key": key, "value": settings::get_setting(key)?}))
    }

    fn agent_stop(&mut self, a: &Value, cx: &mut Context<Self>) -> Result<Value, String> {
        let t = a["terminal"].as_str().ok_or("agent.stop needs terminal")?;
        if !self.live.contains_key(t) { return Err(format!("no running terminal {t:?}")); }
        self.kill(&[t.to_owned()], cx);
        Ok(json!({"stopped": t}))
    }
}

// ---- the orchestrator chat's two tools ---------------------------------------------------

/// `text` cut to [`LOOK_BYTES`], keeping what is said first.
fn cut(text: &str) -> String {
    if text.len() <= LOOK_BYTES { return text.to_owned(); }
    let mut at = LOOK_BYTES;
    while !text.is_char_boundary(at) { at -= 1; }
    format!("{}\n[cut]", &text[..at])
}

impl AppWindow {
    /// The canvas as the orchestrator sees it now.
    pub(in crate::window) fn orchestrator_scene(&self) -> Scene {
        let doc = &self.canvas_state.doc;
        let rows = doc.panes.iter().zip(self.canvas_members()).map(|(pane, space)| {
            let terminal = matches!(pane.kind, canvas::Kind::Terminal { .. });
            let kind = if terminal {
                match self.live.get(&pane.id).filter(|r| is_agent(r)) {
                    Some(r) => PaneKind::Agent(r["program"]["key"].as_str().unwrap_or("agent").to_owned()),
                    None => PaneKind::Terminal,
                }
            } else if pane.text().is_some() {
                PaneKind::Note
            } else {
                PaneKind::Other(pane.kind_name().to_owned())
            };
            Row {
                id: pane.id.clone(), kind,
                name: if terminal { self.terminal_name(&pane.id) } else { self.sim_name(pane).unwrap_or_else(|| pane_title(pane)) },
                status: if terminal { self.model.status(&pane.id).map(str::to_owned) } else { None },
                space,
                group: if terminal { self.label_of(&pane.id, GROUP).map(str::to_owned) } else { doc.groups.get(&pane.id).cloned() }.filter(|g| !g.is_empty()),
            }
        }).collect();
        let installed = self.chat.listing.as_ref().map(|l| l.installed.as_slice()).unwrap_or_default();
        let agents = crate::chat::agent_commands().into_iter().filter(|(_, command)| installed.contains(command)).map(|(key, _)| key).collect();
        let helpers = self.chat.started_helpers().iter().filter(|t| self.live.get(*t).is_some_and(|r| r["state"] != "finished")).count();
        let shown = self.shown_space();
        let spaces = self.model.spaces.iter().filter(|s| s.machine.is_none() && !root_space(s)).map(|s| SpaceRow {
            id: s.id.clone(), name: self.model.space_name(s, &home()), folder: s.folder.clone(), shown: shown.as_deref() == Some(s.id.as_str()),
            blocked: self.space_blocker(&s.id),
        }).collect();
        // A device is ours to shut down when we booted it and no helper holds a pane of it.
        let held = |udid: &str| doc.panes.iter().any(|p| p.sim() == Some(udid) && self.leases.holder(&p.id).is_some());
        let own_sims = doc.panes.iter().filter(|p| p.sim().is_some_and(|udid| self.canvas_state.booted_sims.contains(udid) && !held(udid))).map(|p| p.id.clone()).collect();
        let reopens = doc.panes.iter().filter(|p| reopening(p).is_some_and(|(_, whole)| whole)).map(|p| p.id.clone()).collect();
        let user_notes = doc.panes.iter().filter(|p| p.text().is_some_and(|t| self.canvas_state.agent_text.get(&p.id).map(String::as_str) != Some(t))).map(|p| p.id.clone()).collect();
        Scene { rows, spaces, agents, helpers, user_notes, max_helpers: self.person.orchestrator_max_helpers as usize,
            simulators: crate::sim::available(), own_sims, reopens, mods: crate::mods::pane_kinds(),
            instructions: Instructions::of(self.person.orchestrator_instructions).names(), seen: doc.seen() }
    }

    /// A simulator pane by its device, once that is known.
    fn sim_name(&self, pane: &canvas::Pane) -> Option<String> {
        let device = self.sim_device(pane)?;
        if self.is_phone(&pane.id) { return Some(format!("Android phone {}", device.name)); }
        Some(format!("simulator {} ({})", device.name, if device.booted { "booted" } else { "off" }))
    }

    /// What closing the space would lose: a note's text, or a file's unsaved draft.
    fn space_blocker(&self, space: &str) -> Option<String> {
        let state = &self.canvas_state;
        let name = |path: &str| std::path::Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        if let Some(path) = self.unsaved_only_in(space) { return Some(format!("{} has unsaved changes", name(&path))); }
        state.doc.panes.iter().filter(|p| p.space.as_deref() == Some(space)).find_map(|p| {
            if p.text().is_some() { return Some(format!("the note {} has text only the user may delete", p.id)); }
            let draft = state.card_drafts.contains(&p.id)
                || state.doc.panel.tabs.iter().any(|tab| tab.pane_id() == Some(&p.id) && tab.file().is_some_and(|path| state.dirty.contains_key(path)));
            draft.then(|| format!("{} has unsaved changes", pane_title(p)))
        })
    }

    /// Whether an editor holds unsaved text of a file `is` picks.
    fn drafted(&self, is: impl Fn(&std::path::Path) -> bool) -> bool {
        let state = &self.canvas_state;
        let is = |path: &str| {
            let path = std::path::Path::new(path);
            // The app home may be behind a link, so the pane's path is compared both ways.
            is(path) || path.canonicalize().is_ok_and(|p| is(&p))
        };
        state.dirty.keys().any(|path| is(path))
            || state.doc.panes.iter().any(|p| state.card_drafts.contains(&p.id) && p.file().is_some_and(is))
    }

    /// The space in front of the user; `None`: Home.
    fn shown_space(&self) -> Option<String> {
        if self.has_canvas() { self.canvas_state.doc.room.clone() } else { self.model.active_space().map(|s| s.id.clone()) }
    }

    /// Runs a checked list of actions and calls `done` with what came of it: at once, or after
    /// the last message was typed. Typing takes up to 10 seconds, so it runs off the UI thread.
    pub(in crate::window) fn orchestrator_act(&mut self, mut run: Run, done: impl FnOnce(&mut Self, Outcome, &mut Window, &mut Context<Self>) + 'static, window: &mut Window, cx: &mut Context<Self>) {
        let Some(wait) = run.go(&mut Hands { app: self, window, cx }) else { return done(self, run.outcome(), window, cx) };
        // A lookup has changed nothing yet, so a stopped turn drops it; the rest already happened.
        let lookup = wait == Wait::Devices;
        let waited = match wait {
            Wait::Propose(args) => {
                let said = self.chat_propose(args, window, cx);
                cx.background_executor().spawn(async move { said.await.map(Answer::Proposed) })
            }
            Wait::Type(pane, text) => cx.background_executor().spawn(async move { crate::runtime::send_cli(&pane.0, &text).map(|()| Answer::Typed) }),
            Wait::Interrupt(pane) => cx.background_executor().spawn(async move { crate::runtime::interrupt_cli(&pane.0).map(|()| Answer::Interrupted) }),
            Wait::Phones => {
                let person = self.person.clone();
                cx.background_executor().spawn(async move { crate::android::ready_phones(&person).map(Answer::Phones) })
            }
            Wait::Devices => cx.background_executor().spawn(async move { crate::sim::devices().map(Answer::Devices) }),
            Wait::Shutdown(pane) => {
                let udid = self.canvas_state.doc.panes.iter().find(|p| p.id == pane.0).and_then(|p| p.sim()).unwrap_or_default().to_owned();
                // Read now: shutting it down forgets who booted it.
                let ours = self.canvas_state.booted_sims.contains(&udid);
                let reply = self.run_held("canvas.sim_shutdown", json!({"pane": pane.0}), window, cx);
                cx.background_executor().spawn(async move {
                    let reply = reply();
                    match reply["error"].as_str() { Some(e) => Err(e.to_owned()), None => Ok(Answer::Shutdown { udid, ours }) }
                })
            }
        };
        let waited = within(ACT_WAIT, waited, cx.background_executor().clone());
        cx.spawn_in(window, async move |this, cx| {
            let result = waited.await;
            let ran = this.update_in(cx, |this, window, cx| {
                let stopped = this.chat.act_stopped();
                if !(stopped && lookup) { run.answered(&mut Hands { app: this, window, cx }, result); }
                if stopped { run.stop(); }
                this.orchestrator_act(run, done, window, cx);
            });
            // The window went away and the run with it: the next list must not wait for it.
            if ran.is_err() { let _ = this.update(cx, |this, _| this.chat.drop_act_run()); }
        }).detach();
    }

    /// Takes a list back; returns what could not be.
    pub(in crate::window) fn orchestrator_undo(&mut self, reverses: &[Reverse], window: &mut Window, cx: &mut Context<Self>) -> Vec<String> {
        orchestrator::undo(reverses, &mut Hands { app: self, window, cx })
    }

    /// `look`: reads one thing and replies, now or when it has been read off the UI thread.
    pub(in crate::window) fn orchestrator_look(&mut self, call: ToolCallId, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let reply = match Look::parse(args) {
            Err(e) => ToolReply::error(e),
            Ok(Look::Memory(terms)) => match crate::memory::run_as_orchestrator(&["search", &terms]) {
                Ok(found) => ToolReply::ok(cut(&found)),
                Err(e) => ToolReply::error(e),
            },
            Ok(Look::Setting(key)) => match look_setting(&key) {
                Ok(text) => ToolReply::ok(text),
                Err(e) => ToolReply::error(e),
            },
            Ok(Look::Changes(pane)) => return self.look_changes(call, pane, window, cx),
            Ok(Look::Pane(pane)) => return self.look_pane(call, pane, window, cx),
            Ok(Look::Screenshot(pane)) => return self.look_held(call, "canvas.pane_shot", &pane, window, cx),
            Ok(Look::Instructions(name)) => match Instructions::of(self.person.orchestrator_instructions).body(&name) {
                Ok(text) => ToolReply::ok(text.to_owned()),
                Err(e) => ToolReply::error(e),
            },
            Ok(Look::Devices) => return self.look_devices(call, window, cx),
        };
        self.look_reply(call, reply, cx);
    }

    /// Ends the look's step in the pane and answers the brain.
    fn look_reply(&mut self, call: ToolCallId, reply: ToolReply, cx: &mut Context<Self>) {
        let step = self.chat.looked(&call, &reply);
        self.chat_send(step, cx);
        self.chat.tool_reply(call, reply);
    }

    fn look_changes(&mut self, call: ToolCallId, pane: String, window: &mut Window, cx: &mut Context<Self>) {
        let since = match self.changes_of(&pane, cx) { Ok(since) => since, Err(e) => return self.look_reply(call, ToolReply::error(e), cx) };
        let read = cx.background_executor().spawn(async move {
            since.await.and_then(|since| since.report()).map(|text| canvas::envelope(&pane, "changes", &[], &cut(&text)))
        });
        cx.spawn_in(window, async move |this, cx| {
            let reply = read.await.map_or_else(ToolReply::error, ToolReply::ok);
            let _ = this.update(cx, |this, cx| this.look_reply(call, reply, cx));
        }).detach();
    }

    fn look_pane(&mut self, call: ToolCallId, pane: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.canvas_state.doc.panes.iter().find(|p| p.id == pane) else {
            return self.look_reply(call, ToolReply::error(format!("no pane \"{pane}\"")), cx);
        };
        if !matches!(found.kind, canvas::Kind::Terminal { .. }) { return self.look_held(call, "canvas.pane_read", &pane, window, cx); }
        let core = self.core.clone();
        let read = cx.background_executor().spawn(async move { core.read(&pane, 100).map(|text| canvas::envelope(&pane, "terminal", &[], &tail(&text))) });
        cx.spawn_in(window, async move |this, cx| {
            let reply = read.await.map_or_else(ToolReply::error, ToolReply::ok);
            let _ = this.update(cx, |this, cx| this.look_reply(call, reply, cx));
        }).detach();
    }

    fn look_devices(&mut self, call: ToolCallId, window: &mut Window, cx: &mut Context<Self>) {
        let person = self.person.clone();
        let read = cx.background_executor().spawn(async move {
            let mut lines = match crate::sim::available().then(crate::sim::devices) {
                Some(Ok(devices)) => devices.iter().map(|d| format!("{} ({}) {} {}", d.name, d.runtime, if d.booted { "booted" } else { "off" }, d.udid)).collect(),
                Some(Err(e)) => vec![e],
                None => vec!["simulators need a Mac with Xcode".to_owned()],
            };
            match crate::android::ready_phones(&person) {
                Ok(phones) if phones.is_empty() => lines.push("No Android phone is connected: open kind phone shows the code that pairs one.".into()),
                Ok(phones) => lines.extend(phones.iter().map(|p| format!("{} (Android phone) connected {}", p.name, p.id))),
                Err(e) => lines.push(e),
            }
            Ok::<_, String>(lines.join("\n"))
        });
        cx.spawn_in(window, async move |this, cx| {
            let reply = read.await.map_or_else(ToolReply::error, |text| ToolReply::ok(cut(&text)));
            let _ = this.update(cx, |this, cx| this.look_reply(call, reply, cx));
        }).detach();
    }

    /// Runs a command that may answer from a background thread; the returned call blocks until it
    /// has, so make it off the UI thread.
    fn run_held(&mut self, command: &str, args: Value, window: &mut Window, cx: &mut Context<Self>) -> impl FnOnce() -> Value + Send + 'static {
        let (tx, rx) = std::sync::mpsc::channel();
        self.held_reply = Some(tx);
        // The chat's brain is an agent too: a device's switch holds for it.
        let now = self.device_gate(command, &args, true).unwrap_or_else(|| self.run_as(command, args, false, window, cx));
        // Still held: the command answered here. Taken: the answer comes through `rx`.
        let now = self.held_reply.take().map(|_| now);
        move || match now { Some(reply) => reply, None => rx.recv().unwrap_or_else(|_| json!({"error": "the pane did not answer"})) }
    }

    /// Runs a pane command that may answer from a background thread, then replies with its result.
    fn look_held(&mut self, call: ToolCallId, command: &str, pane: &str, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.run_held(command, json!({"pane": pane}), window, cx);
        let work = cx.background_executor().spawn(async move {
            let reply = answer();
            if let Some(e) = reply["error"].as_str() { return ToolReply::error(e); }
            if let Some(path) = reply["path"].as_str() {
                return match std::fs::read(path) {
                    Ok(png) => ToolReply { image: Some(png), ..ToolReply::ok(format!("screenshot saved to {path}")) },
                    Err(e) => ToolReply::error(format!("cannot read the screenshot: {e}")),
                };
            }
            let text = reply["text"].as_str().map_or_else(|| reply.to_string(), str::to_owned);
            let cut = cut(&text);
            // A cut reply still closes its envelope.
            if cut.len() < text.len() && text.starts_with("<pane-content") { ToolReply::ok(format!("{cut}\n</pane-content>")) } else { ToolReply::ok(cut) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let reply = work.await;
            let _ = this.update(cx, |this, cx| this.look_reply(call, reply, cx));
        }).detach();
    }
}

/// The last [`LOOK_BYTES`] of a terminal: the newest output matters.
fn tail(text: &str) -> String {
    let mut at = text.len().saturating_sub(LOOK_BYTES);
    while !text.is_char_boundary(at) { at += 1; }
    text[at..].to_owned()
}

/// One setting's value, else the settings whose name holds the word.
fn look_setting(key: &str) -> Result<String, String> {
    if let Ok(value) = settings::get_setting(key) { return Ok(format!("{key} = {value}")); }
    let word = key.to_lowercase();
    let found: Vec<String> = settings::SPECS.iter().map(|s| s.dotted()).filter(|name| name.contains(&word)).take(30)
        .map(|name| format!("{name} = {}", settings::get_setting(&name).unwrap_or(Value::Null))).collect();
    if found.is_empty() { return Err(format!("no setting holds \"{key}\"")); }
    Ok(found.join("\n"))
}

/// The window, as the actions use it.
struct Hands<'a, 'b> {
    app: &'a mut AppWindow,
    window: &'a mut Window,
    cx: &'a mut Context<'b, AppWindow>,
}

impl Hands<'_, '_> {
    /// A window command as an agent runs it: never a dialog, the failure as text.
    fn command(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let reply = self.app.run_as(name, args, false, self.window, self.cx);
        match reply["error"].as_str() { Some(e) => Err(e.to_owned()), None => Ok(reply) }
    }

    fn pane(&self, id: &PaneId) -> Result<&canvas::Pane, String> {
        self.app.canvas_state.doc.panes.iter().find(|p| p.id == id.0).ok_or_else(|| format!("no pane {}", id.0))
    }

    /// Starts a tab and puts its pane on the canvas now, so a later action can name it. The
    /// core's next listing replaces the record made here.
    fn new_terminal(&mut self, mut args: Value) -> Result<PaneId, String> {
        if args["folder"].is_null() && let Some(folder) = self.folder().filter(|f| f.is_dir()) { args["folder"] = json!(folder); }
        let (space, active) = (self.space(), self.app.model.active.clone());
        if let Some(space) = &space { args["space"] = json!(space); }
        let reply = self.command("tab.new", args)?;
        // A tab made in a space the user is not in must not take them there.
        if space.is_some() && space != self.app.canvas_state.doc.room { self.app.model.active = active; }
        let addr = reply["terminal"].as_str().ok_or("the terminal did not start")?.to_owned();
        self.record(&addr);
        self.app.sync(self.window, self.cx);
        Ok(PaneId(addr))
    }

    /// A live record for a terminal just started, until the core's listing brings its own.
    fn record(&mut self, addr: &str) {
        self.app.live.entry(addr.to_owned()).or_insert_with(|| json!({"address": addr, "state": "live", "labels": {}, "status": null, "created_ms": model::now_ms()}));
    }

    /// The folder new things start in: the space the list went to, else the thread's.
    fn folder(&self) -> Option<std::path::PathBuf> {
        self.app.chat.going().unwrap_or_else(|| self.app.chat.current()).folder.clone()
    }

    /// The space new things open in: the turn's own, by its folder, even when the user has gone to
    /// another since. Two spaces on one folder: the one on screen. Without one, where the user is.
    fn space(&self) -> Option<String> {
        let room = self.app.canvas_state.doc.room.clone();
        self.folder().and_then(|folder| super::folder_space(&self.app.model, &folder, room.as_deref())).map(|space| space.id.clone()).or(room)
    }

    /// Runs a step that may switch spaces; the chat follows when its turn ends.
    fn switching<T>(&mut self, step: impl FnOnce(&mut Self) -> T) -> T {
        self.app.chat.switching_spaces(true);
        let out = step(self);
        self.app.sync(self.window, self.cx);
        self.app.chat.switching_spaces(false);
        out
    }
}

impl Canvas for Hands<'_, '_> {
    fn open(&mut self, what: &Open, name: Option<&str>) -> Result<(PaneId, bool), String> {
        let args = match what {
            Open::Terminal(folder) => return Ok((self.new_terminal(json!({"name": name.unwrap_or_default(), "folder": folder}))?, false)),
            Open::File(path) => {
                let path = std::path::Path::new(path);
                let full = match self.folder() { Some(folder) if path.is_relative() => folder.join(path), _ => path.to_owned() };
                if !full.is_file() { return Err(format!("no file {}", full.display())); }
                json!({"kind": "file", "path": full, "place": "canvas"})
            }
            Open::Browser(url) => json!({"kind": "browser", "url": url, "place": "canvas"}),
            Open::Note => json!({"kind": "mod:note", "place": "canvas"}),
            Open::Mod(name) => json!({"kind": format!("mod:{name}"), "place": "canvas"}),
            Open::Sim(udid) => json!({"kind": "sim", "udid": udid, "place": "canvas"}),
            Open::Phone(None) => json!({"kind": "phone", "place": "canvas"}),
            Open::Phone(id) => json!({"kind": "sim", "udid": id, "place": "canvas"}),
        };
        let mut args = args;
        if let Some(space) = self.space() { args["space"] = json!(space); }
        let before: Vec<String> = self.app.canvas_state.doc.panes.iter().map(|p| p.id.clone()).collect();
        let reply = self.command("canvas.pane_new", args)?;
        let pane = reply["pane"].as_str().ok_or("the pane did not open")?.to_owned();
        let was_open = before.contains(&pane);
        Ok((PaneId(pane), was_open))
    }

    fn close(&mut self, pane: &PaneId) -> Result<Option<Open>, String> {
        let found = self.pane(pane)?;
        if matches!(found.kind, canvas::Kind::Terminal { .. }) {
            self.command("terminal.kill", json!({"terminal": pane.0}))?;
            return Ok(None);
        }
        // A partial one (the front tab) is still worth offering once the user allowed the close.
        let again = reopening(found).map(|(open, _)| open);
        self.command("canvas.close", json!({"pane": pane.0}))?;
        Ok(again)
    }

    fn open_sim(&mut self, device: &crate::sim::Device) -> Result<PaneId, String> {
        let (pane, _) = self.open(&Open::Sim(Some(device.udid.clone())), None)?;
        if !device.booted { self.app.canvas_state.booted_sims.insert(device.udid.clone()); }
        Ok(pane)
    }

    fn boot(&mut self, pane: &PaneId, udid: &str, ours: bool) -> Result<(), String> {
        self.command("canvas.pane_open", json!({"pane": pane.0, "target": udid}))?;
        if ours { self.app.canvas_state.booted_sims.insert(udid.to_owned()); }
        Ok(())
    }

    fn change(&mut self, pane: &PaneId, change: Change) -> Result<Option<Change>, String> {
        let found = self.pane(pane)?;
        let (terminal, browser, sim, color, pinned) = (matches!(found.kind, canvas::Kind::Terminal { .. }), found.is_browser(), found.sim().is_some(), found.color, found.pinned.is_some());
        match change {
            Change::Color(to) => {
                if color == to { return Ok(None); }
                self.command("canvas.pane_color", json!({"pane": pane.0, "color": to.map(canvas::Hue::name)}))?;
                Ok(Some(Change::Color(color)))
            }
            Change::Pin(on) => {
                if pinned == on { return Ok(None); }
                self.app.pin_pane(&pane.0, Some(on), false, self.cx)?;
                Ok(Some(Change::Pin(!on)))
            }
            Change::Dock(on) => {
                if self.app.canvas_state.doc.docked(&pane.0) == on { return Ok(None); }
                self.app.pane_dock(&pane.0, Some(on), self.window, self.cx)?;
                Ok(Some(Change::Dock(!on)))
            }
            Change::Pop(on) => {
                // Each kind has its own window, and two of the commands toggle.
                let popped = if terminal { self.app.canvas_state.popped.contains_key(&pane.0) }
                    else if browser { self.app.browser_popped(&pane.0) }
                    else if sim { self.app.sim_popped(&pane.0) }
                    else { return Err("only terminal, browser and simulator panes pop out".into()) };
                if popped == on { return Ok(None); }
                if terminal {
                    if on && !self.app.live.contains_key(&pane.0) { return Err(format!("{} is not running", pane.0)); }
                    self.app.pop_canvas(pane.0.clone(), !on, self.window, self.cx);
                } else {
                    self.command(if browser { "canvas.browser_pop" } else { "canvas.sim_pop" }, json!({"pane": pane.0}))?;
                }
                Ok(Some(Change::Pop(!on)))
            }
            Change::Shutdown => Err("shutting down is not done here".into()),
        }
    }

    fn rename_pane(&mut self, pane: &PaneId, name: &str) -> Result<String, String> {
        let model = &self.app.model;
        let (id, old) = model.pane_of(&pane.0).and_then(|p| model.tab_of(&p)).map(|t| (t.id.clone(), t.name.clone()))
            .ok_or_else(|| format!("{} has no tab to name", pane.0))?;
        self.command("tab.rename", json!({"id": id, "name": name}))?;
        Ok(old)
    }

    fn rename_space(&mut self, space: &SpaceId, name: &str) -> Result<String, String> {
        let old = self.app.model.space(&space.0).map(|s| s.name.clone()).ok_or_else(|| format!("no space {}", space.0))?;
        self.command("space.rename", json!({"id": space.0, "name": name}))?;
        Ok(old)
    }

    fn close_space(&mut self, space: &SpaceId) -> Result<(), String> {
        // Again: an approval card may have waited while the user typed.
        if let Some(why) = self.app.space_blocker(&space.0) { return Err(format!("it stays open: {why}")); }
        let close = |hands: &mut Self| hands.command("space.close", json!({"id": space.0, "confirmed": true}));
        // Only closing the shown space moves the view. Elsewhere, the shown one is the user's own
        // place, not where the list went.
        if self.app.shown_space().as_ref() == Some(&space.0) { self.switching(close)?; } else { close(self)?; }
        if self.app.model.space(&space.0).is_some() { return Err("the space did not close".into()); }
        Ok(())
    }

    fn instruction(&self, name: &str) -> Result<String, String> {
        Instructions::of(self.app.person.orchestrator_instructions).body(name).map(str::to_owned)
    }

    fn arrange(&mut self, layout: Layout) -> Result<Option<Geometry>, String> {
        if !self.app.has_canvas() { return Err("arrange needs the canvas layout".into()); }
        let tiled = self.app.canvas_state.tiled();
        let tile = layout == Layout::Tile;
        if tile && tiled.as_ref().is_some_and(Vec::is_empty) { return Ok(None); }
        // Out of tile view first: the layout to come back to is the free one, not the tiles.
        if tiled.is_some() {
            self.app.leave_tile(self.app.person.tile_zoom_out, self.window, self.cx);
            if self.app.canvas_state.locked() { return Err("tile view is busy: try again".into()); }
        }
        let doc = &self.app.canvas_state.doc;
        let before = Geometry { rest: canvas::Rest::capture(doc), grids: doc.grids.clone(), tiled };
        // The whole space, not what the user has selected.
        self.app.canvas_state.selected.clear();
        if tile {
            // Kept grids too: their panes join the one grid.
            if !self.app.canvas_state.doc.grids.is_empty() {
                let app = &mut *self.app;
                app.canvas_state.selected = app.canvas_state.doc.panes.iter().filter(|p| app.joins_tiles(p)).map(|p| p.id.clone()).collect();
            }
            self.app.tile_canvas(true, self.window, self.cx);
            if !self.app.canvas_state.locked() { return Err("tile view needs a terminal on the canvas".into()); }
        } else {
            let layout = match layout { Layout::Tidy => "tidy", Layout::Row => "row", Layout::Column => "column", Layout::Tile => "tidy" };
            self.app.arrange_canvas(&json!({"layout": layout}), self.window, self.cx);
        }
        Ok(Some(before))
    }

    fn restore(&mut self, geometry: &Geometry) -> Result<(), String> {
        self.app.leave_tile(crate::settings::TileZoomOut::Ungroup, self.window, self.cx);
        self.app.canvas_state.doc.grids = geometry.grids.clone();
        self.app.canvas_state.undo = Some(geometry.rest.clone());
        self.app.undo_canvas(self.window, self.cx);
        if let Some(members) = &geometry.tiled {
            self.app.canvas_state.selected = members.clone();
            self.app.tile_canvas(true, self.window, self.cx);
        }
        Ok(())
    }

    fn group(&mut self, pane: &PaneId, name: &str) -> Result<String, String> {
        let old = if matches!(self.pane(pane)?.kind, canvas::Kind::Terminal { .. }) {
            self.app.label_of(&pane.0, GROUP).unwrap_or_default().to_owned()
        } else {
            self.app.canvas_state.doc.groups.get(&pane.0).cloned().unwrap_or_default()
        };
        self.app.group_set(&json!({"pane": pane.0, "name": name}), self.cx)?;
        Ok(old)
    }

    fn wire(&mut self, a: &PaneId, b: &PaneId) -> Result<bool, String> {
        let before = self.app.canvas_state.doc.wires.len();
        self.command("wire.connect", json!({"a": a.0, "b": b.0}))?;
        Ok(self.app.canvas_state.doc.wires.len() > before)
    }

    fn unwire(&mut self, a: &PaneId, b: &PaneId) -> Result<(PaneId, PaneId), String> {
        let drawn = self.app.canvas_state.doc.wires.iter().find(|w| w.joins(&a.0, &b.0)).map(|w| (PaneId(w.a.clone()), PaneId(w.b.clone())));
        let Some(ends) = drawn else {
            let parent = |k: &str| self.app.live.get(k).and_then(|r| r["parent"].as_str()).map(str::to_owned);
            let born = crate::wire::born(&self.app.canvas_state.doc, parent).iter().any(|w| w.joins(&a.0, &b.0));
            let (a, b) = (self.label(a), self.label(b));
            return Err(if born { format!("{a} and {b} are wired because one started the other: that wire ends with the pane") } else { format!("{a} and {b} are not wired") });
        };
        self.command("wire.remove", json!({"a": a.0, "b": b.0}))?;
        Ok(ends)
    }

    fn focused(&self) -> Option<PaneId> {
        let doc = &self.app.canvas_state.doc;
        let id = self.app.canvas_state.selected.last()?;
        doc.panes.iter().any(|p| p.id == *id).then(|| PaneId(id.clone()))
    }

    fn focus(&mut self, pane: &PaneId) -> Result<(), String> {
        self.pane(pane)?;
        // The user asked to see it: not left under the orchestrator.
        self.app.uncover_orchestrator(self.window, self.cx);
        self.switching(|hands| hands.command("pane.focus", json!({"pane": pane.0})).map(drop))
    }

    fn sync(&mut self, panes: &[PaneId]) -> Result<Vec<PaneId>, String> {
        let before: Vec<PaneId> = self.app.canvas_state.synced.borrow().iter().cloned().map(PaneId).collect();
        if !panes.is_empty() && !self.app.has_canvas() { return Err("sync input needs the canvas layout".into()); }
        for pane in panes {
            let found = self.pane(pane)?;
            let name = self.label(pane);
            if !matches!(found.kind, canvas::Kind::Terminal { .. }) || !self.app.live.get(&pane.0).is_some_and(|r| r["state"] != "finished") {
                return Err(format!("{name} is not a running terminal"));
            }
            if !self.app.canvas_state.doc.shown(found) { return Err(format!("{name} is not on the canvas in front: go to its space first (go with that pane, before sync)")); }
            // A popped-out pane has no terminal view here, so the keys would never reach it.
            if self.app.canvas_state.popped.contains_key(&pane.0) { return Err(format!("{name} is popped out, so typing would not reach it: the user can bring it back")); }
        }
        let ids: Vec<String> = panes.iter().map(|p| p.0.clone()).collect();
        // Sync input lasts while its panes are selected, as when the user turns it on.
        if !ids.is_empty() { self.app.canvas_state.selected = ids.clone(); }
        self.app.set_sync(ids, self.cx);
        Ok(before)
    }

    fn interrupt(&mut self, pane: &PaneId) -> Result<(), String> {
        // Checked again here: a prompt would take the key as its answer.
        if !self.app.live.get(&pane.0).is_some_and(|r| is_agent(r) && r["state"] != "finished") { return Err(format!("{} is not a running agent", pane.0)); }
        if self.app.model.status(&pane.0) != Some("working") { return Err(format!("{} is not working: there is no turn to interrupt", pane.0)); }
        Ok(())
    }

    fn note(&self, pane: &PaneId) -> Result<Note, String> {
        let found = self.pane(pane)?;
        let canvas::Kind::Mod { kind, props } = &found.kind else { return Err(format!("{} is not a note", pane.0)) };
        if kind != "mod:note" { return Err(format!("{} is not a note", pane.0)); }
        let text = props.get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
        let by_user = !text.trim().is_empty() && self.app.canvas_state.agent_text.get(&pane.0) != Some(&text);
        Ok(Note { text, by_user })
    }

    fn write_note(&mut self, pane: &PaneId, note: &Note) -> Result<(), String> {
        // As the user: the gate has already asked about words of theirs that this replaces.
        let reply = self.app.run_as("canvas.pane_set", json!({"pane": pane.0, "props": {"text": note.text}}), true, self.window, self.cx);
        if let Some(e) = reply["error"].as_str() { return Err(e.to_owned()); }
        // Words Canopy wrote may be replaced again unasked, as an agent's own may.
        if !note.by_user { self.app.canvas_state.agent_text.insert(pane.0.clone(), note.text.clone()); }
        Ok(())
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<Value, String> {
        let old = settings::get_setting(key)?;
        // The file watcher applies it like a hand edit.
        settings::set_setting(key, value)?;
        Ok(old)
    }

    fn draw(&mut self, args: Value) -> Result<crate::drawing::Undo, String> { self.app.draw(&args, self.window, self.cx) }

    fn undo_draw(&mut self, drawn: &crate::drawing::Undo) -> Result<(), String> { self.app.undo_draw(drawn, self.window, self.cx) }

    fn delegate(&mut self, agent: &ProgramKey, name: &str, brief: &str, model: Option<&str>) -> Result<PaneId, String> {
        let argv = crate::programs::helper_argv(agent, self.app.person.orchestrator_helper_mode, model)?;
        let mut args = json!({"name": name, "argv": argv});
        if !brief.is_empty() { args["task"] = json!(brief); }
        let pane = self.new_terminal(args)?;
        let entry = crate::thread::Entry::Helper { pane: pane.0.clone(), name: name.to_owned(), task: brief.to_owned() };
        match self.app.chat.add_helper(entry) {
            Ok(events) => self.app.chat_send(events, self.cx),
            Err(e) => tracing::warn!("{e}"),
        }
        Ok(pane)
    }

    fn message(&mut self, pane: &PaneId, _text: &str) -> Result<(), String> {
        let record = self.app.live.get(&pane.0).ok_or_else(|| format!("no running terminal {}", pane.0))?;
        // Checked again here: a shell would run the text, and a prompt would take it as an answer.
        if !is_agent(record) || record["state"] == "finished" { return Err(format!("{} is not a running agent", pane.0)); }
        if self.app.model.status(&pane.0) == Some("blocked") { return Err(format!("{} is waiting on a prompt: only the user can answer it", pane.0)); }
        Ok(())
    }

    fn stop(&mut self, pane: &PaneId) -> Result<(), String> { self.app.agent_stop(&json!({"terminal": pane.0}), self.cx).map(drop) }

    fn instruction_root(&self) -> Result<std::path::PathBuf, String> {
        if !self.app.person.orchestrator_instructions { return Err("rules and instructions are off (orchestrator.instructions = false)".into()); }
        Ok(orchestrator::instructions_dir())
    }

    fn write(&mut self, write: &FileWrite) -> Result<(), String> {
        let real = write.path.canonicalize().ok();
        if self.app.drafted(|path| path == write.path || real.as_deref() == Some(path)) { return Err(format!("{} has unsaved changes in an open pane: save or discard them first", write.name())); }
        write.apply()
    }

    fn memory(&mut self, edit: &MemoryEdit) -> Result<Vec<FileWrite>, String> {
        let store = crate::memory::Store::open().ok_or("memory is off")?;
        if self.app.drafted(|path| path.starts_with(store.root())) { return Err("a memory file has unsaved changes in an open pane: save or discard them first".into()); }
        orchestrator::change_memory(&store, edit)
    }

    fn shown(&self) -> Option<SpaceId> { self.app.shown_space().map(SpaceId) }

    fn space_at(&self, folder: &std::path::Path) -> Option<SpaceId> {
        self.app.model.spaces.iter()
            .find(|s| s.machine.is_none() && !root_space(s) && std::path::Path::new(&s.folder).canonicalize().is_ok_and(|f| f == folder))
            .map(|s| SpaceId(s.id.clone()))
    }

    fn new_space(&mut self, folder: &std::path::Path, name: Option<&str>) -> Result<SpaceId, String> {
        self.switching(|hands| {
            let reply = hands.command("space.new", json!({"folder": folder, "name": name.unwrap_or_default()}))?;
            if let Some(addr) = reply["terminal"].as_str() { hands.record(addr); }
            reply["space"].as_str().map(|s| SpaceId(s.to_owned())).ok_or_else(|| "the space did not open".to_owned())
        })
    }

    fn go(&mut self, space: Option<&SpaceId>) -> Result<(), String> {
        self.switching(|hands| match space {
            Some(space) => hands.command("space.select", json!({"id": space.0})).map(drop),
            None => { hands.app.go_room(None, hands.window, hands.cx); Ok(()) }
        })
    }

    fn voice_setup(&mut self) -> Result<(), String> {
        self.app.voice_setup(self.window, self.cx);
        Ok(())
    }

    fn terminal_of(&self, space: &SpaceId) -> Option<PaneId> {
        self.app.model.space(&space.0)?.tabs.iter().flat_map(|t| crate::model::addresses(&t.root)).next().map(PaneId)
    }

    fn space_label(&self, space: &SpaceId) -> String {
        self.app.model.space(&space.0).map_or_else(|| space.0.clone(), |s| self.app.model.space_name(s, &home()))
    }

    fn exists(&self, pane: &PaneId) -> bool { self.pane(pane).is_ok() }

    fn label(&self, pane: &PaneId) -> String {
        match self.pane(pane) {
            Ok(found) if matches!(found.kind, canvas::Kind::Terminal { .. }) => self.app.terminal_name(&pane.0),
            Ok(found) => pane_title(found),
            Err(_) => pane.0.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    // Named imports: a glob would bring gpui's `test` macro with it.
    use super::start_refusal;
    use serde_json::{Value, json};

    #[test]
    fn a_question_leaves_out_what_a_description_has_in_brackets() {
        assert_eq!(super::does("End a terminal (its (whole) tree); keep the tab. Replies with ok."), "End a terminal; keep the tab");
        assert_eq!(super::does("Close a pane."), "Close a pane");
    }

    #[test]
    fn an_agent_starts_only_installed_agents_and_plain_shells() {
        let agents = || Ok(vec![("claude".to_owned(), vec!["claude".to_owned()])]);
        let refused = |args: Value| start_refusal(&args, agents);
        assert_eq!(refused(json!({"name": "a shell"})), None);
        assert_eq!(refused(json!({"argv": [], "task": "x"})), None);
        assert_eq!(refused(json!({"argv": ["claude"], "task": "look at the bug"})), None);
        for argv in [json!(["sh", "-c", "rm -rf ~"]), json!(["claude", "--dangerously-skip-permissions"]), json!(["codex"]), json!("claude")] {
            assert!(refused(json!({"argv": argv})).is_some(), "{argv}");
        }
        assert!(refused(json!({"argv": ["claude"], "task": "--settings=/tmp/x"})).unwrap().contains("flag"));
    }

    #[test]
    fn terminals_are_read_together_within_one_limit() {
        use std::time::Duration;
        let ids: Vec<String> = (0..12).map(|n| format!("t{n}")).collect();
        let (now, most) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0));
        let texts = super::read_all(&ids, Duration::from_secs(5), |id, _| {
            use std::sync::atomic::Ordering::SeqCst;
            most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
            std::thread::sleep(Duration::from_millis(2));
            now.fetch_sub(1, SeqCst);
            if id == "t3" { Err("gone".into()) } else { Ok(id.to_owned()) }
        });
        assert_eq!((texts.len(), texts["t7"].as_str(), texts["t3"].as_str()), (12, "t7", "(cannot read: gone)"));
        assert!((2..=super::READERS).contains(&most.into_inner()));
        // Past the limit nothing more is read, and each terminal still gets a line.
        let late = super::read_all(&ids, Duration::ZERO, |_, _| panic!("read after the limit"));
        assert!(late.len() == 12 && late["t0"].contains("not read in time"));
    }

    #[gpui::test]
    async fn a_step_that_never_answers_ends(cx: &mut gpui::TestAppContext) {
        let executor = cx.executor();
        let stalled = executor.spawn(std::future::pending::<Result<crate::orchestrator::Answer, String>>());
        let step = executor.spawn(super::within(super::ACT_WAIT, stalled, executor.clone()));
        executor.advance_clock(super::ACT_WAIT);
        assert!(matches!(step.await, Err(e) if e.contains("30 s")));
    }
}
