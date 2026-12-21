//! The orchestrator chat's controller. The chat pane is a mod (defaults/mods/chat) that only
//! draws and sends `chat.*` commands; this file owns what it shows: the thread, the brain
//! process and the events pushed back to the pane (`state`, `history`, `entry`, `delta`, `turn`).
//!
//! No GPUI here: the window glue (src/window/chat.rs) starts the process, runs the event loop
//! and sends what this returns. The turn record is the brain's own events: each one is mapped
//! to a pane event and, where it belongs in a transcript, appended to the thread (no Stop hook).
//!
//! Idle costs nothing: a brain starts on the first message of a thread and ends when the
//! thread is left, the brain or model changes, or the app quits. Nothing polls.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::brain::profile::{CliProfile, Profile, Profiles};
use crate::brain::{self, ApprovalId, Brain, BrainCommand, BrainEvent, BrainSpec, Fix, ModelInfo, TokenUsage};
use crate::programs::{self, ProgramKey, SessionId};
use crate::settings::{BrainSwitch, Person};
use crate::thread::{Decision, Entry, Project, ProjectSlug, Status, Store, Thread, ThreadId};

/// The orchestrator's role, added to the brain's system prompt. How to drive Canopy is the
/// skill's job (`canopy --skill`), so this only points at it.
const ROLE: &str = "You are the orchestrator of this Canopy canvas. You never edit files yourself: \
    start helper agents with the canopy CLI, watch them and check their work. Run `canopy --skill` to learn the commands.";

/// Which thread the chat shows: the active space's project when following, else the pane's pick.
pub fn select<'a>(follow: bool, active: &'a Project, pick: &'a Project) -> &'a Project {
    if follow { active } else { pick }
}

/// What a background check found: the agent commands on the PATH and the current brain's models.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub installed: Vec<String>,
    pub models: Vec<ModelInfo>,
    /// The agent `models` were listed for; they are listed again when the brain changes.
    pub models_for: Option<ProgramKey>,
}

/// The slow part of a listing (a login shell, maybe a model-list process): run it off the UI thread.
/// The first part is why the install check failed, if it did; the models are listed anyway.
pub fn load_listing(commands: &BTreeMap<String, String>, program: Option<ProgramKey>, cwd: &std::path::Path) -> (Result<(), String>, Listing) {
    let installed = crate::mods::installed_cached(None, commands.values().cloned().collect(), programs::installed);
    let models = program.as_ref().map(|p| brain::models(p, cwd).unwrap_or_else(|e| { tracing::warn!("no model list for {}: {e}", p.0); vec![] })).unwrap_or_default();
    (installed.as_ref().map(|_| ()).map_err(Clone::clone), Listing { installed: installed.unwrap_or_default(), models, models_for: program })
}

/// programs.json agent key -> the command that starts it, for install checks.
pub fn agent_commands() -> BTreeMap<String, String> {
    programs::startable().iter()
        .filter_map(|a| Some((a["key"].as_str()?.to_owned(), a["run"][0].as_str()?.to_owned())))
        .collect()
}

/// The brain names to offer: CLI profiles whose agent has a `headless` entry in programs.json
/// and is installed. The active and fallback names come first, then `[brains.*]`, then every
/// other headless agent.
// shortcut: `kind = "api"` profiles are not offered (no loop runs them yet); list them with their loop.
pub fn brain_list(profiles: &Profiles, person: &Person, commands: &BTreeMap<String, String>, installed: &[String]) -> Vec<String> {
    let mut names: Vec<String> = std::iter::once(person.brain_active.clone()).chain(person.brain_fallback.iter().cloned())
        .chain(profiles.defined().map(str::to_owned))
        .chain(programs::headless_programs().into_iter().map(|k| k.0)).collect();
    let mut seen = std::collections::HashSet::new();
    names.retain(|n| seen.insert(n.clone()));
    names.retain(|n| match profiles.get(n) {
        Profile::Cli(cli) => programs::headless(&cli.program).is_some() && commands.get(&cli.program.0).is_some_and(|c| installed.contains(c)),
        Profile::Api(_) => false,
    });
    names
}

/// The brain to try after `current` failed: the first fallback that is offered. `None` when the
/// person chose to only be told (`[brain] switch = "off"`).
pub fn fallback(person: &Person, offered: &[String], current: &str) -> Option<String> {
    if person.brain_switch == BrainSwitch::Off { return None; }
    person.brain_fallback.iter().find(|n| n.as_str() != current && offered.contains(n)).cloned()
}

fn push(name: &str, args: Value) -> Value { json!({ "name": name, "args": args }) }
fn entry_push(entry: Value) -> Value { push("entry", json!({ "entry": entry })) }

/// How long until a plan limit resets, as a sentence part.
fn limit_message(reset: Option<u64>, now: u64) -> String {
    let base = "The plan's usage limit is used up.";
    match reset.filter(|r| *r > now) {
        Some(r) => format!("{base} It resets in about {}.", { let m = (r - now).div_ceil(60); if m >= 90 { format!("{} hours", m.div_ceil(60)) } else { format!("{m} minutes") } }),
        None => base.to_owned(),
    }
}

fn usage_text(u: TokenUsage) -> String { format!("{} in, {} out", u.input + u.cache_read + u.cache_write, u.output) }

/// A stored transcript line as the pane draws it. `n` numbers approvals, which the pane updates by id.
pub fn entry_json(entry: &Entry, n: usize) -> Value {
    match entry {
        Entry::User { text } => json!({ "kind": "user", "text": text }),
        Entry::Assistant { text, .. } => json!({ "kind": "assistant", "text": text }),
        Entry::Tool { name, summary, ok } => json!({ "kind": "tool", "name": name, "summary": summary, "ok": ok }),
        Entry::Approval { tool, detail, decision } => json!({
            "kind": "approval", "id": format!("h{n}"), "tool": tool, "detail": detail,
            "state": if *decision == Decision::Denied { "denied" } else { "allowed" } }),
        Entry::Helper { pane, name, .. } => json!({ "kind": "helper", "terminal": pane, "name": name }),
        Entry::Verification { summary, ok, evidence } => json!({
            "kind": "report", "checks": [{ "ok": ok, "name": summary }], "shots": evidence, "evidence": !evidence.is_empty() }),
        Entry::Switched { from, to } => json!({ "kind": "notice", "text": format!("Brain changed from {from} to {to}") }),
    }
}

/// What one brain event means for the pane and the transcript.
#[derive(Default)]
pub struct Mapped {
    /// Events for the pane, as `{name, args}`.
    pub push: Vec<Value>,
    /// Lines to append to the thread.
    pub record: Vec<Entry>,
    /// The vendor session to save on the thread.
    pub session: Option<SessionId>,
    /// The turn ended with this usage.
    pub done: Option<TokenUsage>,
    /// Something to toast, and what the person can do about it.
    pub problem: Option<(String, Fix)>,
}

/// The mapping state of one turn: the tool call waiting for its result and open approvals.
#[derive(Default)]
pub struct Turn {
    seq: u64,
    tool: Option<(String, String, String)>,
    approvals: BTreeMap<String, (String, String)>,
}

impl Turn {
    /// A tool call that never got a result is still part of the record.
    fn flush(&mut self, m: &mut Mapped) {
        if let Some((_, name, summary)) = self.tool.take() { m.record.push(Entry::Tool { name, summary, ok: None }); }
    }

    fn approval(id: &str, tool: &str, detail: &str, state: &str) -> Value {
        entry_push(json!({ "kind": "approval", "id": id, "tool": tool, "detail": detail, "state": state }))
    }

    /// `brain` is the profile name that wrote the reply; `now` is unix seconds.
    pub fn map(&mut self, event: BrainEvent, brain: &str, now: u64) -> Mapped {
        let mut m = Mapped::default();
        match event {
            BrainEvent::SessionStarted { session } => m.session = Some(session),
            BrainEvent::TextDelta(text) => m.push.push(push("delta", json!({ "text": text }))),
            BrainEvent::Text(text) => {
                m.push.push(entry_push(json!({ "kind": "assistant", "text": text })));
                m.record.push(Entry::Assistant { text, brain: brain.to_owned() });
            }
            BrainEvent::ToolCall { name, summary } => {
                self.flush(&mut m);
                self.seq += 1;
                let id = format!("tool-{}", self.seq);
                m.push.push(entry_push(json!({ "kind": "tool", "id": id, "name": name, "summary": summary, "ok": null })));
                self.tool = Some((id, name, summary));
            }
            BrainEvent::ToolResult { ok, summary } => {
                let (id, name, call) = self.tool.take().unwrap_or_else(|| { self.seq += 1; (format!("tool-{}", self.seq), "tool".into(), String::new()) });
                let summary = if summary.is_empty() { call } else { summary };
                m.push.push(entry_push(json!({ "kind": "tool", "id": id, "name": name, "summary": summary, "ok": ok })));
                m.record.push(Entry::Tool { name, summary, ok: Some(ok) });
            }
            BrainEvent::ApprovalRequest { id, tool, detail } => {
                m.push.push(Self::approval(&id.0, &tool, &detail, "pending"));
                self.approvals.insert(id.0, (tool, detail));
            }
            BrainEvent::ApprovalCancelled { id } => {
                if let Some((tool, detail)) = self.approvals.remove(&id.0) { m.push.push(Self::approval(&id.0, &tool, &detail, "denied")); }
            }
            BrainEvent::TurnDone { usage, .. } => {
                self.flush(&mut m);
                self.approvals.clear();
                m.push.push(push("turn", json!({ "running": false })));
                m.done = Some(usage);
            }
            BrainEvent::LimitHit { reset } => m.problem = Some((limit_message(reset, now), Fix::SwitchBrain)),
            BrainEvent::Error { message, fix } => m.problem = Some((message, fix)),
        }
        m
    }

    /// The person answered an open approval: the pane's updated entry and the transcript line.
    pub fn answer(&mut self, id: &str, decision: Decision) -> Option<(Value, Entry)> {
        let (tool, detail) = self.approvals.remove(id)?;
        let state = if decision == Decision::Denied { "denied" } else { "allowed" };
        Some((Self::approval(id, &tool, &detail, state), Entry::Approval { tool, detail, decision }))
    }
}

/// A brain process of the current thread.
struct Live {
    brain: Brain,
    /// The profile name and agent it runs.
    name: String,
    program: ProgramKey,
    /// Ends the event loop with the process.
    task: Option<gpui::Task<()>>,
}

/// The brain a thread runs now: its profile, with the pane's model and effort picks on top.
pub struct Resolved {
    pub name: String,
    pub program: ProgramKey,
    pub model: String,
    pub effort: String,
}

pub struct Chat {
    store: Store,
    follow: bool,
    pick: Project,
    active: Project,
    /// The local spaces, for the project picker: each project and its name.
    spaces: Vec<(Project, String)>,
    thread_id: ThreadId,
    /// The pane's picks; `None`: the config's (brain) or the profile's (model, effort).
    brain: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    pub listing: Option<Listing>,
    turn: Turn,
    running: bool,
    /// A problem this turn: the thread shows failed instead of idle.
    failed: bool,
    usage: String,
    /// Counts brain starts, so the events of an ended process are ignored.
    generation: u64,
    live: Option<Live>,
}

impl Chat {
    pub fn new(store: Store, follow: bool) -> Self {
        Self { store, follow, pick: Project::general(), active: Project::general(), spaces: vec![], thread_id: ThreadId::main(),
            brain: None, model: None, effort: None, listing: None, turn: Turn::default(), running: false, failed: false,
            usage: String::new(), generation: 0, live: None }
    }

    pub fn current(&self) -> &Project { select(self.follow, &self.active, &self.pick) }

    fn thread(&self) -> std::io::Result<Thread> { self.store.open(self.current(), &self.thread_id) }

    pub fn is_live(&self) -> bool { self.live.is_some() }

    /// Ends the brain process and forgets the turn. The thread's files stay.
    fn reset(&mut self) {
        if let Ok(t) = self.thread() { self.store.set_status(&t, Status::Idle); }
        self.live = None;
        self.turn = Turn::default();
        self.running = false;
        self.failed = false;
        self.usage.clear();
        self.generation += 1;
    }

    /// Runs `change`; when it moved the chat to another project, the thread is that project's own.
    /// Returns whether the shown thread changed.
    fn moving(&mut self, change: impl FnOnce(&mut Self)) -> bool {
        let before = (self.current().clone(), self.thread_id.clone());
        let was = self.thread().ok();
        change(self);
        if self.current() == &before.0 && self.thread_id == before.1 { return false; }
        if let Some(t) = was { self.store.set_status(&t, Status::Idle); }
        if self.current() != &before.0 { self.thread_id = ThreadId::main(); }
        self.reset();
        true
    }

    /// The window's spaces changed or the active one did. Returns whether the thread changed.
    pub fn set_spaces(&mut self, spaces: Vec<(Project, String)>, active: Project) -> bool {
        self.moving(|c| { c.spaces = spaces; c.active = active; })
    }

    pub fn set_follow(&mut self, follow: bool) -> bool { self.moving(|c| c.follow = follow) }

    /// The pane picked a project (`Some(slug)` pins it) or "follow the active space" (`None`).
    pub fn pick_project(&mut self, slug: Option<&str>) -> Result<bool, String> {
        let Some(slug) = slug else { return Ok(self.set_follow(true)) };
        let found = if slug == ProjectSlug::general().as_str() { Some(Project::general()) }
            else { self.spaces.iter().find(|(p, _)| p.slug.as_str() == slug).map(|(p, _)| p.clone()) };
        let project = found.ok_or_else(|| format!("no project {slug:?}: it is not a space folder"))?;
        Ok(self.moving(|c| { c.follow = false; c.pick = project; }))
    }

    /// A new, empty thread of the current project.
    pub fn new_thread(&mut self) { self.moving(|c| c.thread_id = ThreadId::fresh()); }

    // ---- brains -------------------------------------------------------------------------

    pub fn offered(&self, profiles: &Profiles, person: &Person) -> Vec<String> {
        let installed = self.listing.as_ref().map(|l| l.installed.as_slice()).unwrap_or_default();
        brain_list(profiles, person, &agent_commands(), installed)
    }

    /// The brain in use: the pane's pick, else `[brain] active`, else the first one offered.
    pub fn resolve(&self, profiles: &Profiles, person: &Person) -> Result<Resolved, String> {
        let offered = self.offered(profiles, person);
        let wanted = self.brain.clone().unwrap_or_else(|| person.brain_active.clone());
        let name = if offered.contains(&wanted) { wanted } else { offered.first().cloned().ok_or("no brain is installed: install claude or codex")? };
        let cli = match profiles.get(&name) {
            Profile::Cli(cli) => cli,
            Profile::Api(_) => return Err(format!("brains.{name} is an api profile, which Canopy cannot run yet")),
        };
        if programs::headless(&cli.program).is_none() {
            return Err(format!("brains.{name}: `{}` has no headless support in programs.json", cli.program.0));
        }
        let CliProfile { program, model, effort } = cli;
        Ok(Resolved { name, program, model: self.model.clone().unwrap_or(model), effort: self.effort.clone().unwrap_or(effort) })
    }

    /// The brain was changed in the pane. Applies to the next turn, so a turn in flight is refused.
    pub fn set_brain(&mut self, name: &str, force: bool) -> Result<Vec<Value>, String> {
        if self.running && !force { return Err("Stop the turn before switching the brain".into()); }
        let from = self.brain.clone();
        self.brain = Some(name.to_owned());
        self.model = None;
        self.effort = None;
        self.listing = self.listing.take().map(|l| Listing { models: vec![], models_for: None, ..l });
        let mut out = vec![];
        if let (Some(from), Ok(t)) = (from, self.thread()) && from != name {
            let entry = Entry::Switched { from, to: name.to_owned() };
            let _ = t.append(entry.clone());
            out.push(entry_push(entry_json(&entry, 0)));
        }
        self.reset();
        Ok(out)
    }

    pub fn set_model(&mut self, model: &str) -> Result<(), String> {
        if self.running { return Err("Stop the turn before changing the model".into()); }
        self.model = Some(model.to_owned());
        self.live = None;
        self.generation += 1;
        Ok(())
    }

    pub fn set_effort(&mut self, effort: &str) -> Result<(), String> {
        if self.running { return Err("Stop the turn before changing the effort".into()); }
        self.effort = Some(effort.to_owned());
        self.live = None;
        self.generation += 1;
        Ok(())
    }

    /// The agent of the brain asked for (the pane's pick, else `[brain] active`), installed or not.
    pub fn wanted_program(&self, profiles: &Profiles, person: &Person) -> Option<ProgramKey> {
        match profiles.get(self.brain.as_deref().unwrap_or(&person.brain_active)) { Profile::Cli(c) => Some(c.program), Profile::Api(_) => None }
    }

    /// Ends the brain process (the app is quitting, or the window closed).
    pub fn shutdown(&mut self) { self.reset(); }

    /// The next brain after the one in use, for the pane's "Switch brain" button.
    pub fn next_brain(&self, profiles: &Profiles, person: &Person) -> Option<String> {
        let offered = self.offered(profiles, person);
        let now = self.resolve(profiles, person).ok()?.name;
        let at = offered.iter().position(|n| *n == now)?;
        offered.get((at + 1) % offered.len()).cloned().filter(|n| *n != now)
    }

    /// What to start for the next turn.
    pub fn spec(&self, profiles: &Profiles, person: &Person) -> Result<BrainSpec, String> {
        let r = self.resolve(profiles, person)?;
        let thread = self.thread().map_err(|e| format!("cannot open the thread: {e}"))?;
        let cwd = self.current().folder.clone().filter(|f| f.is_dir()).unwrap_or_else(crate::mods::home);
        Ok(BrainSpec { session: thread.session(&r.program), program: r.program, model: r.model, effort: r.effort,
            cwd, instructions: ROLE.to_owned(), env: programs::terminal_env() })
    }

    /// Takes the started process. Events of an earlier process carry an older generation.
    pub fn attach(&mut self, brain: Brain, name: String, program: ProgramKey) -> u64 {
        self.generation += 1;
        self.live = Some(Live { brain, name, program, task: None });
        self.generation
    }

    pub fn set_task(&mut self, task: gpui::Task<()>) {
        if let Some(l) = &mut self.live { l.task = Some(task); }
    }

    /// The process ended (it exited, or its pipes closed).
    pub fn detach(&mut self, generation: u64) -> Vec<Value> {
        if generation != self.generation { return vec![]; }
        self.live = None;
        std::mem::take(&mut self.running).then(|| push("turn", json!({ "running": false }))).into_iter().collect()
    }

    // ---- turns --------------------------------------------------------------------------

    /// The person's message: recorded, shown, and the command for the brain (a turn already
    /// running is steered).
    pub fn send(&mut self, text: &str, brain: &str) -> (BrainCommand, Vec<Value>) {
        let command = if self.running { BrainCommand::Steer(text.to_owned()) } else { BrainCommand::SendUser(text.to_owned()) };
        let entry = Entry::User { text: text.to_owned() };
        if let Ok(t) = self.thread() {
            let _ = t.append(entry.clone());
            let _ = t.set_last_brain(brain);
            self.store.set_status(&t, Status::Working);
        }
        self.running = true;
        self.failed = false;
        (command, vec![entry_push(entry_json(&entry, 0)), push("turn", json!({ "running": true }))])
    }

    pub fn command(&self, command: BrainCommand) {
        if let Some(l) = &self.live { l.brain.send(command); }
    }

    /// One event of the running brain, if it belongs to the current process.
    pub fn on_event(&mut self, generation: u64, event: BrainEvent, now: u64) -> Option<Mapped> {
        if generation != self.generation { return None; }
        let live = self.live.as_ref()?;
        let mut m = self.turn.map(event, &live.name, now);
        if let Ok(t) = self.thread() {
            for e in &m.record {
                if let Err(err) = t.append(e.clone()) { m.problem.get_or_insert((format!("Could not save the chat history: {err}"), Fix::None)); }
            }
            if let Some(s) = &m.session { let _ = t.set_session(&live.program, s); }
            let status = if m.problem.is_some() { self.failed = true; Some(Status::Failed) }
                else if m.done.is_some() { Some(if self.failed { Status::Failed } else { Status::Idle }) }
                else if !self.turn.approvals.is_empty() { Some(Status::Waiting) }
                else if m.push.iter().any(|p| p["name"] == "entry") { Some(if self.failed { Status::Failed } else { Status::Working }) }
                else { None };
            if let Some(s) = status { self.store.set_status(&t, s); }
        }
        if let Some(u) = m.done { self.running = false; self.usage = usage_text(u); }
        Some(m)
    }
}

// ---- what the pane is told --------------------------------------------------------------

fn status_name(s: Status) -> &'static str {
    match s { Status::Idle => "idle", Status::Working => "working", Status::Waiting => "blocked", Status::Failed => "error" }
}

fn brain_json(name: &str, profiles: &Profiles) -> Value {
    let Profile::Cli(cli) = profiles.get(name) else { return json!({ "name": name, "label": name, "kind": "api" }) };
    let saved = programs::saved_program(&cli.program);
    let label = if name == cli.program.0 { saved["name"].as_str().unwrap_or(name).to_owned() } else { name.to_owned() };
    json!({ "name": name, "label": label, "kind": "cli", "icon": saved["icon"], "tint": saved["tint"] })
}

impl Chat {
    /// Everything the header and composer show.
    pub fn state(&self, profiles: &Profiles, person: &Person) -> Value {
        let resolved = self.resolve(profiles, person).ok();
        let efforts = resolved.as_ref().map(|r| self.efforts(r)).unwrap_or_default();
        let mut threads: Vec<(Project, String)> = vec![(Project::general(), "General".into())];
        for (p, name) in &self.spaces {
            if !threads.iter().any(|(t, _)| t.slug == p.slug) { threads.push((p.clone(), name.clone())); }
        }
        let status_of = |p: &Project| self.store.open(p, &ThreadId::main()).map(|t| status_name(self.store.status(&t))).unwrap_or("idle");
        let row = |(p, name): &(Project, String)| json!({ "slug": p.slug.as_str(), "name": name, "status": status_of(p) });
        let here = threads.iter().find(|(p, _)| p.slug == self.current().slug).map(row)
            .unwrap_or_else(|| json!({ "slug": self.current().slug.as_str(), "name": "General", "status": "idle" }));
        json!({
            "brain": resolved.as_ref().map(|r| brain_json(&r.name, profiles)),
            "brains": self.offered(profiles, person).iter().map(|n| brain_json(n, profiles)).collect::<Vec<_>>(),
            "model": resolved.as_ref().map_or("", |r| r.model.as_str()),
            "models": self.listing.as_ref().map(|l| l.models.iter().map(|m| m.id.clone()).collect::<Vec<_>>()).unwrap_or_default(),
            "effort": resolved.as_ref().map_or("", |r| r.effort.as_str()),
            "efforts": efforts,
            "project": here,
            "threads": threads.iter().map(row).collect::<Vec<_>>(),
            "follow": self.follow,
            "running": self.running,
            "steer": true,
            "usage": if self.usage.is_empty() { Value::Null } else { json!(self.usage) },
        })
    }

    /// The effort names to offer: the agent's list, else what the chosen model accepts.
    fn efforts(&self, r: &Resolved) -> Vec<String> {
        let own = programs::headless(&r.program).map(|h| h.efforts).unwrap_or_default();
        if !own.is_empty() { return own; }
        let models = self.listing.as_ref().map(|l| l.models.as_slice()).unwrap_or_default();
        models.iter().find(|m| m.id == r.model).or_else(|| models.iter().find(|m| m.is_default)).map(|m| m.efforts.clone()).unwrap_or_default()
    }

    /// The thread's transcript, plus approvals still waiting for an answer.
    pub fn history(&self) -> Value {
        let stored = self.thread().map(|t| t.entries()).unwrap_or_default();
        let mut entries: Vec<Value> = stored.iter().enumerate().map(|(i, e)| entry_json(&e.entry, i)).collect();
        entries.extend(self.turn.approvals.iter().map(|(id, (tool, detail))| json!({ "kind": "approval", "id": id, "tool": tool, "detail": detail, "state": "pending" })));
        push("history", json!({ "entries": entries }))
    }

    /// The person answered an approval: the command for the brain and the updated entry for the pane.
    pub fn approve(&mut self, id: &str, decision: Decision) -> Result<(BrainCommand, Value), String> {
        let (pane, entry) = self.turn.answer(id, decision).ok_or("that approval is no longer waiting")?;
        if let Ok(t) = self.thread() {
            let _ = t.append(entry);
            self.store.set_status(&t, if self.turn.approvals.is_empty() { Status::Working } else { Status::Waiting });
        }
        let allow = decision != Decision::Denied;
        Ok((BrainCommand::Approve { id: ApprovalId(id.to_owned()), allow, always: decision == Decision::Always }, pane))
    }

    /// The command that reopens this thread's session in a terminal, and the folder to run it in.
    pub fn terminal(&self, profiles: &Profiles, person: &Person) -> Result<(Vec<String>, Option<PathBuf>), String> {
        let r = self.resolve(profiles, person)?;
        let session = self.thread().map_err(|e| e.to_string())?.session(&r.program)
            .ok_or("this thread has no session yet: send a message first")?;
        let argv = programs::resume_argv(&r.program, Some(&session))
            .ok_or_else(|| format!("{} has no resume command in programs.json", r.program.0))?;
        Ok((argv, self.current().folder.clone().filter(|f| f.is_dir())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::{claude::Claude, fixture, Protocol};

    fn profiles(text: &str) -> Profiles { Profiles::from_root(&crate::config::parse(text).unwrap()).unwrap() }
    fn installed(cmds: &[&str]) -> (BTreeMap<String, String>, Vec<String>) {
        (agent_commands(), cmds.iter().map(|c| c.to_string()).collect())
    }
    fn chat(name: &str) -> (Chat, PathBuf) {
        let dir = std::env::temp_dir().join(format!("canopy-chat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (Chat::new(Store::new(dir.clone()), true), dir)
    }

    #[test]
    fn a_recorded_turn_becomes_pane_events_and_a_transcript() {
        let (mut claude, mut turn) = (Claude::default(), Turn::default());
        let mapped: Vec<Mapped> = fixture("claude-turn.jsonl").lines()
            .flat_map(|l| claude.line(l).events).map(|e| turn.map(e, "claude", 0)).collect();
        let push: Vec<&Value> = mapped.iter().flat_map(|m| &m.push).collect();
        let record: Vec<&Entry> = mapped.iter().flat_map(|m| &m.record).collect();
        assert_eq!(push[0]["name"], "delta");
        assert_eq!(push[0]["args"]["text"], "Let me ");
        // The call chip and its result share an id, so the pane updates the chip in place.
        let tools: Vec<&Value> = push.iter().filter(|p| p["args"]["entry"]["kind"] == "tool").map(|p| &p["args"]["entry"]).collect();
        assert_eq!(tools[0]["id"], tools[1]["id"]);
        assert_eq!((&tools[0]["ok"], &tools[1]["ok"]), (&json!(null), &json!(true)));
        assert_eq!(record, [
            &Entry::Assistant { text: "Let me look.".into(), brain: "claude".into() },
            &Entry::Tool { name: "Bash".into(), summary: "t1 claude working".into(), ok: Some(true) },
            &Entry::Tool { name: "tool".into(), summary: "No such pane".into(), ok: Some(false) },
            &Entry::Assistant { text: "Two panes are open.".into(), brain: "claude".into() },
        ]);
        assert_eq!(push.last().unwrap()["args"]["running"], false);
        assert!(mapped.last().unwrap().done.is_some());
        assert!(mapped[0].session.is_some());
    }

    #[test]
    fn an_approval_is_pending_until_answered_and_then_recorded() {
        let mut turn = Turn::default();
        let id = ApprovalId("req_1".into());
        let m = turn.map(BrainEvent::ApprovalRequest { id: id.clone(), tool: "Bash".into(), detail: "git push".into() }, "claude", 0);
        assert_eq!(m.push[0]["args"]["entry"]["state"], "pending");
        assert!(m.record.is_empty(), "nothing is recorded before the person decides");
        let (pane, entry) = turn.answer("req_1", Decision::Always).unwrap();
        assert_eq!(pane["args"]["entry"]["state"], "allowed");
        assert_eq!(entry, Entry::Approval { tool: "Bash".into(), detail: "git push".into(), decision: Decision::Always });
        assert!(turn.answer("req_1", Decision::Denied).is_none(), "an answer counts once");
    }

    #[test]
    fn errors_and_limits_become_problems_not_entries() {
        let mut turn = Turn::default();
        let m = turn.map(BrainEvent::LimitHit { reset: Some(7200) }, "claude", 0);
        assert!(m.push.is_empty() && m.record.is_empty());
        let (message, fix) = m.problem.unwrap();
        assert!(message.contains("2 hours") || message.contains("120 minutes"), "{message}");
        assert_eq!(fix, Fix::SwitchBrain);
        assert_eq!(turn.map(BrainEvent::Error { message: "boom".into(), fix: Fix::Retry }, "claude", 0).problem, Some(("boom".into(), Fix::Retry)));
    }

    #[test]
    fn follow_space_picks_the_active_project_else_the_pane_pick() {
        let (a, b) = (Project::folder(std::path::Path::new("/work/a")), Project::folder(std::path::Path::new("/work/b")));
        assert_eq!(select(true, &a, &b), &a);
        assert_eq!(select(false, &a, &b), &b);
        let (mut chat, dir) = chat("follow");
        let spaces = vec![(a.clone(), "a".to_owned()), (b.clone(), "b".to_owned())];
        // Following: switching space switches thread.
        assert!(chat.set_spaces(spaces.clone(), a.clone()));
        assert_eq!(chat.current(), &a);
        assert!(!chat.set_spaces(spaces.clone(), a.clone()), "same space, same thread");
        assert!(chat.set_spaces(spaces.clone(), b.clone()));
        assert_eq!(chat.current(), &b);
        // Pinned: the pick holds while the active space moves.
        assert!(chat.pick_project(Some(a.slug.as_str())).unwrap());
        assert!(!chat.set_spaces(spaces.clone(), b.clone()));
        assert_eq!(chat.current(), &a);
        assert!(chat.pick_project(Some("nope-00000000")).is_err());
        // Following again returns to the active space; a new thread of the same project is its own thread.
        assert!(chat.pick_project(None).unwrap());
        assert_eq!(chat.current(), &b);
        let main = chat.thread_id.clone();
        chat.new_thread();
        assert_ne!(chat.thread_id, main);
        // Unfollowing returns to the earlier pick, on that project's own main thread.
        assert!(chat.set_follow(false) && chat.current() == &a && chat.thread_id == ThreadId::main());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn only_installed_headless_agents_are_offered() {
        let person = Person::default();
        let none = profiles("");
        let (commands, have) = installed(&["claude"]);
        assert_eq!(brain_list(&none, &person, &commands, &have), ["claude"]);
        assert!(brain_list(&none, &person, &commands, &[]).is_empty());
        let (commands, both) = installed(&["claude", "codex"]);
        assert_eq!(brain_list(&none, &person, &commands, &both), ["claude", "codex"]);
        // A profile counts when its agent is installed; one naming an agent with no headless entry never does.
        let custom = profiles("[brains.fast]\nprogram = \"claude\"\nmodel = \"sonnet\"\n[brains.pi]\n");
        assert_eq!(brain_list(&custom, &person, &commands, &have), ["claude", "fast"]);
        // The fallback is the first other brain on offer, and `switch = off` offers none.
        let offered = brain_list(&none, &person, &commands, &both);
        assert_eq!(fallback(&person, &offered, "claude"), Some("codex".into()));
        assert_eq!(fallback(&person, &offered, "codex"), None);
        assert_eq!(fallback(&Person { brain_switch: BrainSwitch::Off, ..person }, &offered, "claude"), None);
    }

    /// The brain's events are the transcript: they are appended to the thread, and the session id is saved to resume.
    #[cfg(unix)]
    #[test]
    fn events_are_recorded_on_the_thread_and_the_session_is_saved() {
        let (mut chat, dir) = chat("record");
        let (process, _events) = brain::spawn(&["sh".into(), "-c".into(), "sleep 5".into()], std::path::Path::new("."), &[], Box::new(Claude::default())).unwrap();
        let generation = chat.attach(process, "claude".into(), ProgramKey("claude".into()));
        let (_, shown) = chat.send("hi", "claude");
        assert_eq!(shown[1]["args"]["running"], true);
        let session = SessionId("s-1".into());
        for event in [BrainEvent::SessionStarted { session: session.clone() }, BrainEvent::Text("hello".into()), BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }] {
            chat.on_event(generation, event, 0).unwrap();
        }
        // An event of an earlier process is ignored.
        assert!(chat.on_event(generation - 1, BrainEvent::Text("stale".into()), 0).is_none());
        let thread = chat.thread().unwrap();
        assert_eq!(thread.entries().iter().map(|e| e.entry.clone()).collect::<Vec<_>>(),
            [Entry::User { text: "hi".into() }, Entry::Assistant { text: "hello".into(), brain: "claude".into() }]);
        assert_eq!(thread.session(&ProgramKey("claude".into())), Some(session));
        assert!(!chat.running);
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }
}
