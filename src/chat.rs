//! The orchestrator chat's controller. The chat pane (src/window/chat_view.rs) only draws and
//! sends `chat.*` commands; this file owns what it shows: the thread, the brain process, the
//! header's [`ChatState`] and the events pushed to the pane (`history`, `entry`, `delta`, `turn`).
//!
//! No GPUI here: the window glue (src/window/chat_pane.rs) starts the process, runs the event loop
//! and sends what this returns. The turn record is the brain's own events: each one is mapped
//! to a pane event and, where it belongs in a transcript, appended to the thread (no Stop hook).
//!
//! Idle costs nothing: a brain starts on the first message of a thread and ends when the
//! thread is left, the brain or model changes, or the app quits. Nothing polls.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::brain::catalog::{self, Found, ModelGroup, Probe};
use crate::brain::files::Accepts;
use crate::brain::profile::{ApiProfile, ApiWire, CliProfile, Profile, Profiles};
use crate::handoff::{Handoff, OpenWork};
use crate::brain::{self, ApprovalId, Brain, BrainCommand, BrainEvent, BrainSpec, CallId, PlanState, Question, ToolCallId, ToolReply, DEFAULT_WINDOW, Fix, ModelInfo, Start, TokenUsage, api};
use crate::orchestrator::{self, Check, HelperReport, Need, Reverse, Scene, Tool};
use crate::tier::Origin;
use crate::programs::{self, EventFormat, Mode, Note, ProgramKey, SessionId};
use crate::settings::{BrainSwitch, Person};
use crate::thread::{Decision, Entry, Project, ProjectSlug, Stamped, Status, Store, Thread, ThreadId, transcript_text};

/// The environment of a chat brain: none of Canopy's terminal hooks, whose plugin carries the guide
/// and shell commands an orchestrator does not use.
pub(crate) fn brain_env() -> Vec<(String, String)> {
    // And its MCP tools in every request, not behind a search tool it does not have.
    vec![("CLAUDE_CODE_PLUGIN_DIRS".into(), String::new()), ("ENABLE_TOOL_SEARCH".into(), "false".into())]
}

/// Which thread the chat shows: the active space's project when following, else the pane's pick.
pub fn select<'a>(follow: bool, active: &'a Project, pick: &'a Project) -> &'a Project {
    if follow { active } else { pick }
}

/// What a background check found: the agent commands on the PATH and, for every brain on offer,
/// whether it can be used and its models.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub installed: Vec<String>,
    /// By profile name.
    pub found: BTreeMap<String, Found>,
}

/// What [`load_listing`] looks into, read on the UI thread (programs.json is loaded there).
pub struct Request {
    commands: BTreeMap<String, String>,
    brains: Vec<(String, Probe)>,
    list_models: bool,
    cwd: PathBuf,
    /// The last listing's findings, which stand until each brain answers again.
    pub known: BTreeMap<String, Found>,
}

pub fn listing_request(profiles: &Profiles, person: &Person, cwd: PathBuf) -> Request {
    let commands = agent_commands();
    // Every brain that is on offer if its agent is installed, which is not known yet.
    let any: Vec<String> = commands.values().cloned().collect();
    let brains = brain_list(profiles, person, &commands, &any).into_iter().filter_map(|name| {
        let probe = match profiles.get(&name) {
            Profile::Cli(cli) => Probe::Cli { command: commands.get(&cli.program.0)?.clone(), headless: Box::new(programs::headless(&cli.program)?) },
            Profile::Api(api) => Probe::Api(api),
        };
        Some((name, probe))
    }).collect();
    Request { commands, brains, list_models: person.brain_list_models, cwd, known: BTreeMap::new() }
}

/// The slow part of a listing (a login shell, sign-in checks, model lists): run it off the UI
/// thread. Brains are looked into side by side, and `each` gets the listing so far after the
/// install check and after every brain's answer, so a slow one holds up no other. Returns why
/// the install check failed, if it did; API brains are listed anyway.
pub fn load_listing(request: Request, mut each: impl FnMut(Listing)) -> Result<(), String> {
    let Request { commands, brains, list_models, cwd, known } = request;
    let checked = crate::mods::installed_cached(None, commands.into_values().collect(), programs::installed);
    let installed = checked.as_deref().unwrap_or_default().to_vec();
    let looked: Vec<_> = brains.into_iter()
        .filter(|(_, probe)| match probe { Probe::Cli { command, .. } => installed.contains(command), Probe::Api(_) => true })
        .collect();
    let mut listing = Listing { installed, found: known };
    listing.found.retain(|name, _| looked.iter().any(|(n, _)| n == name));
    each(listing.clone());
    let finds = looked.into_iter().map(|(name, probe)| {
        let cwd = cwd.clone();
        move || { let found = catalog::find(&name, &probe, list_models, &cwd); (name, found) }
    });
    side_by_side(finds, |(name, found)| {
        listing.found.insert(name, found);
        each(listing.clone());
    });
    checked.map(|_| ())
}

/// Runs `jobs` at once and hands `done` each result as it comes.
fn side_by_side<T: Send>(jobs: impl Iterator<Item = impl FnOnce() -> T + Send>, mut done: impl FnMut(T)) {
    std::thread::scope(|scope| {
        let (send, results) = std::sync::mpsc::channel();
        for job in jobs {
            let send = send.clone();
            scope.spawn(move || { let _ = send.send(job()); });
        }
        drop(send);
        for result in results { done(result); }
    });
}

/// programs.json agent key -> the command that starts it, for install checks.
pub fn agent_commands() -> BTreeMap<String, String> {
    programs::startable().iter()
        .filter_map(|a| Some((a["key"].as_str()?.to_owned(), a["run"][0].as_str()?.to_owned())))
        .collect()
}

/// The brain names to offer: CLI profiles whose agent has a `headless` entry in programs.json
/// and is installed, and every `api` profile (it needs no CLI). The active and fallback names come first, then `[brains.*]`, then every
/// other headless agent by name, and last OpenAI's API, which needs only a key.
pub fn brain_list(profiles: &Profiles, person: &Person, commands: &BTreeMap<String, String>, installed: &[String]) -> Vec<String> {
    let mut names: Vec<String> = std::iter::once(person.brain_active.clone()).chain(person.brain_fallback.iter().cloned())
        .chain(profiles.defined().map(str::to_owned))
        .chain(programs::headless_programs().into_iter().map(|k| k.0))
        .chain(profiles.built_in().map(str::to_owned)).collect();
    let mut seen = std::collections::HashSet::new();
    names.retain(|n| seen.insert(n.clone()));
    names.retain(|n| match profiles.get(n) {
        Profile::Cli(cli) => programs::headless(&cli.program).is_some() && commands.get(&cli.program.0).is_some_and(|c| installed.contains(c)),
        Profile::Api(_) => true,
    });
    names
}

/// The brain to try after `current` failed: the first fallback that is offered. `None` when the
/// person chose to only be told (`[brain] switch = "off"`).
pub fn fallback(person: &Person, offered: &[String], current: &str) -> Option<String> {
    if person.brain_switch == BrainSwitch::Off { return None; }
    person.brain_fallback.iter().find(|n| n.as_str() != current && offered.contains(n)).cloned()
}

/// What a brain failing for its plan's limit leads to, by `[brain] switch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchPlan {
    /// Only tell the person (`switch = "off"`, or no fallback is installed).
    Report,
    /// Offer the switch to this brain in the toast (`"ask"`).
    Ask(String),
    /// Switch to this brain and tell the person (`"auto"`).
    Auto(String),
}

pub fn plan_switch(person: &Person, offered: &[String], current: &str) -> SwitchPlan {
    let next = fallback(person, offered, current);
    match person.brain_switch {
        BrainSwitch::Off => SwitchPlan::Report,
        BrainSwitch::Ask => next.map_or(SwitchPlan::Report, SwitchPlan::Ask),
        BrainSwitch::Auto => next.map_or(SwitchPlan::Report, SwitchPlan::Auto),
    }
}

/// The text of a limit problem found in the plan's usage reading rather than a failed turn.
pub fn plan_limit_message(brain: &str) -> String { format!("The {brain} plan's usage limit is used up.") }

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
        Entry::Verification { summary, ok, evidence, steps } => json!({ "kind": "verify", "check": summary, "ok": ok, "shots": evidence, "steps": steps }),
        Entry::Unverified { helper } => json!({ "kind": "notice", "text": format!("unverified: {helper} finished without evidence") }),
        Entry::Switched { from, to } => json!({ "kind": "notice", "text": format!("Handed over from {from} to {to}") }),
        Entry::Act { id, line, failed, detail } => json!({ "kind": "act", "id": id, "line": line, "failed": failed, "detail": detail }),
        Entry::Report { line } => json!({ "kind": "report", "line": line }),
        Entry::Asked { agent, question, answer, note } => {
            let (line, rest) = match answer {
                Some(a) => ("answered", format!("Answer: {a}")),
                None => ("passed to you", format!("Why: {note}")),
            };
            json!({ "kind": "asked", "line": format!("{agent} asked, {line}"), "detail": format!("Question: {question}\n{rest}") })
        }
        Entry::Reasoning { text, seconds } => json!({ "kind": "reasoning", "text": text, "seconds": seconds }),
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
    /// The turn ended: the line for the memory journal (set by [`Chat::on_event`]).
    pub journal: Option<JournalLine>,
    /// A `look` or `act` call for the window to answer.
    pub tool: Option<(ToolCallId, Tool, Value)>,
    /// Worth telling the user when they are looking elsewhere.
    pub alert: Option<Alert>,
    /// What to tell a brain that still waits for something it will not get: a question a newer
    /// one replaced, or an `ask` that cannot be shown.
    pub decline: Option<BrainCommand>,
    /// What the header shows changed (set by [`Chat::on_event`]).
    pub state: bool,
}

/// Why the chat wants the user's eyes (`orchestrator.notify`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alert {
    /// A turn ended without a problem, with its reply in one line.
    Finished(String),
    Question(String),
    Approval(String),
}

/// An `act` that waits for the user's yes. Nothing in it has run.
pub struct PendingAct {
    /// The approval card's id.
    pub card: String,
    pub call: ToolCallId,
    /// The list as checked when the card was made: exactly this runs on a yes.
    pub list: orchestrator::Call,
    /// What the card said it does ([`orchestrator::said`]).
    pub said: String,
}

/// One finished turn, for `memory::journal_append`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalLine {
    pub project: ProjectSlug,
    pub brain: String,
    pub ask: String,
    pub outcome: String,
}

/// The most transcript one summarizing turn is given; a longer fold takes several.
const FOLD_BYTES: usize = 60_000;
/// The most of the latest turns a fresh session is shown beside the summary.
const RESUME_BYTES: usize = 20_000;
/// The most instructions a CLI brain is started with when it takes them in an argument: Linux
/// limits one argument to 128 KiB.
const ARGUMENT_BYTES: usize = 120 * 1024;

/// A summary of older turns being written: what to fold, and where the fold ends.
pub struct Compaction {
    thread: Thread,
    fold: Vec<Stamped>,
    upto: usize,
    summary: String,
    /// `thread.keep_turns` as this fold was started, and the turns it must not touch, for its
    /// next part.
    keep: usize,
    floor: usize,
}

impl Compaction {
    /// The instruction for the brain: the summary so far and the turns to add to it.
    pub fn prompt(&self) -> String {
        format!("You keep the running summary of a conversation between a person and an orchestrator that drives a Canopy canvas \
of terminals and agents. Update the summary with the new turns. Keep decisions, facts about the work, open tasks, \
helper panes and how they ended, and what the person prefers. Drop chit-chat and tool noise. Stay under 400 words. \
Reply with only the new summary text.\n\n## Summary so far\n{}\n\n## New turns\n{}",
            if self.summary.trim().is_empty() { "(none yet)" } else { self.summary.trim() }, transcript_text(&self.fold, FOLD_BYTES))
    }
}

/// What a fresh session of a thread with a summary needs to carry on: the summary and the turns
/// after it, as text for the system prompt. Empty when the thread has no summary.
pub fn resume_context(thread: &Thread, entries: &[Stamped]) -> String {
    let summary = thread.summary();
    if summary.trim().is_empty() { return String::new(); }
    format!("\n\nEarlier in this conversation (a summary, then the latest turns):\n{}\n\n{}", summary.trim(), transcript_text(entries, RESUME_BYTES))
}

/// The latest turns of a thread for a fresh session of a brain that cannot resume one.
fn recent_context(thread: &Thread, entries: &[Stamped]) -> String {
    let summary = thread.summary();
    let turns = transcript_text(entries, RESUME_BYTES);
    if summary.trim().is_empty() && turns.is_empty() { return String::new(); }
    format!("\n\nEarlier in this conversation:\n{}\n\n{turns}", summary.trim())
}

/// A tool call that runs: the pane's entry id, its name and its summary.
struct OpenCall { call: CallId, id: String, name: String, summary: String }

/// A `look` call as a step of the turn's trace.
fn look_step(args: &Value) -> Option<(&'static str, String)> {
    Some(match orchestrator::Look::parse(args).ok()? {
        orchestrator::Look::Pane(pane) => ("Read pane", pane),
        orchestrator::Look::Memory(terms) => ("Searched memory", terms),
        orchestrator::Look::Setting(key) => ("Read setting", key),
        orchestrator::Look::Screenshot(pane) => ("Took a screenshot of", pane),
        orchestrator::Look::Changes(pane) => ("Read the changes of", pane),
        orchestrator::Look::Instructions(name) => ("Read instructions", name),
        orchestrator::Look::Sims => ("Listed simulators", String::new()),
    })
}

/// A `look` among the open calls, apart from the ids the brain gives its own tools.
fn look_call(id: &ToolCallId) -> CallId { CallId(format!("look:{}", id.0)) }

/// A question card: `answers` is `None` while it waits, one list per question once answered, and
/// empty when the turn went on without an answer.
fn question_card(id: &ApprovalId, questions: &[Question], answers: Option<&[Vec<String>]>) -> Value {
    let questions: Vec<Value> = questions.iter().map(|q| json!({ "text": q.text, "multi": q.multi,
        "options": q.options.iter().map(|o| json!({ "label": o.label, "description": o.description })).collect::<Vec<_>>() })).collect();
    entry_push(json!({ "kind": "question", "id": id.0, "questions": questions, "answers": answers }))
}

/// The questions as a message the person can answer by writing back.
fn question_text(questions: &[Question]) -> String {
    questions.iter().map(|q| {
        let options: String = q.options.iter().map(|o| {
            if o.description.is_empty() { format!("\n- **{}**", o.label) } else { format!("\n- **{}**: {}", o.label, o.description) }
        }).collect();
        format!("{}{options}", q.text)
    }).collect::<Vec<_>>().join("\n\n")
}

/// A question waiting for the user: the brain's own, or a call of our `ask` tool.
struct Waiting {
    id: ApprovalId,
    questions: Vec<Question>,
    tool: bool,
}

impl Waiting {
    /// The user's answers, one list per question, as the brain takes them.
    fn answered(&self, chosen: &[Vec<String>]) -> BrainCommand {
        let answers = self.questions.iter().zip(chosen);
        if !self.tool {
            return BrainCommand::Answer { id: self.id.clone(), answers: answers.map(|(q, picks)| (q.id.clone(), picks.clone())).collect() };
        }
        let text = answers.map(|(q, picks)| format!("{}: {}", q.text, picks.join(", "))).collect::<Vec<_>>().join("\n");
        BrainCommand::ToolReply { id: ToolCallId(self.id.0.clone()), reply: ToolReply::ok(format!("The user answered.\n{text}")) }
    }

    /// No answer is coming.
    fn unanswered(&self, why: &str) -> BrainCommand {
        if self.tool { return BrainCommand::ToolReply { id: ToolCallId(self.id.0.clone()), reply: ToolReply::error(why) }; }
        BrainCommand::Approve { id: self.id.clone(), allow: false, always: false }
    }
}

/// The mapping state of one turn: the tool calls waiting for their results, open approvals and
/// the questions waiting for an answer.
#[derive(Default)]
pub struct Turn {
    seq: u64,
    tools: Vec<OpenCall>,
    question: Option<Waiting>,
    /// When the reasoning that is streaming began, unix seconds.
    thinking_since: Option<u64>,
    approvals: BTreeMap<String, (String, String)>,
}

impl Turn {
    /// Tool calls that never got a result are still part of the record.
    fn flush(&mut self, m: &mut Mapped) {
        for OpenCall { name, summary, .. } in self.tools.drain(..) { m.record.push(Entry::Tool { name, summary, ok: None }); }
    }

    fn approval(id: &str, tool: &str, detail: &str, state: &str) -> Value {
        entry_push(json!({ "kind": "approval", "id": id, "tool": tool, "detail": detail, "state": state }))
    }

    /// `brain` is the profile name that wrote the reply; `now` is unix seconds.
    pub fn map(&mut self, event: BrainEvent, brain: &str, now: u64) -> Mapped {
        let mut m = Mapped::default();
        match event {
            BrainEvent::SessionStarted { session } => m.session = Some(session),
            BrainEvent::SessionLost => m.problem = Some(("The saved session could not be resumed. Send your message again: a fresh session starts from the thread's history.".into(), Fix::Retry)),
            BrainEvent::TextDelta(text) => m.push.push(push("delta", json!({ "text": text }))),
            BrainEvent::Text(text) => {
                m.push.push(entry_push(json!({ "kind": "assistant", "text": text })));
                m.record.push(Entry::Assistant { text, brain: brain.to_owned() });
            }
            // The trace draws each call's usage; the transcript does not.
            // The chat keeps it with the process (`Chat::on_event`).
            BrainEvent::ModelCall(_) | BrainEvent::Applied { .. } => {}
            BrainEvent::ReasoningDelta(text) => {
                self.thinking_since.get_or_insert(now);
                m.push.push(push("thought", json!({ "text": text })));
            }
            BrainEvent::Reasoning(text) => {
                let seconds = self.thinking_since.take().map_or(0, |since| now.saturating_sub(since).max(1));
                let entry = Entry::Reasoning { text, seconds };
                m.push.push(entry_push(entry_json(&entry, 0)));
                m.record.push(entry);
            }
            BrainEvent::Plan(steps) => {
                let steps: Vec<Value> = steps.iter().map(|s| json!({ "text": s.text, "state": match s.state {
                    PlanState::Pending => "pending", PlanState::Running => "running", PlanState::Done => "done" } })).collect();
                m.push.push(push("plan", json!({ "steps": steps })));
            }
            BrainEvent::Progress { id: call, text } => if let Some(open) = self.tools.iter().find(|t| t.call == call) {
                m.push.push(push("progress", json!({ "id": open.id, "text": text })));
            },
            BrainEvent::Tool { id, tool: Tool::Ask, args } => match orchestrator::questions(&args) {
                Ok(questions) => self.ask(Waiting { id: ApprovalId(id.0), questions, tool: true }, brain, &mut m),
                Err(e) => m.decline = Some(BrainCommand::ToolReply { id, reply: ToolReply::error(format!("The user was not asked. {e}")) }),
            },
            BrainEvent::Tool { id, tool, args } => {
                // `act` leaves its own line; a `look` is a step like any tool, ended by
                // [`Chat::looked`].
                if tool == Tool::Look && let Some((name, summary)) = look_step(&args) {
                    self.seq += 1;
                    let step = format!("tool-{}", self.seq);
                    m.push.push(entry_push(json!({ "kind": "tool", "id": step, "name": name, "summary": summary, "ok": null })));
                    self.tools.push(OpenCall { call: look_call(&id), id: step, name: name.into(), summary });
                }
                m.tool = Some((id, tool, args));
            }
            BrainEvent::Question { id, questions } => self.ask(Waiting { id, questions, tool: false }, brain, &mut m),
            BrainEvent::ToolCall { id: call, name, summary } => {
                self.seq += 1;
                let id = format!("tool-{}", self.seq);
                m.push.push(entry_push(json!({ "kind": "tool", "id": id, "name": name, "summary": summary, "ok": null })));
                self.tools.push(OpenCall { call, id, name, summary });
            }
            BrainEvent::ToolResult { id: call, ok, summary } => {
                let open = self.tools.iter().position(|t| t.call == call).map(|at| self.tools.remove(at));
                let (id, name, call) = open.map(|t| (t.id, t.name, t.summary)).unwrap_or_else(|| { self.seq += 1; (format!("tool-{}", self.seq), "tool".into(), String::new()) });
                let summary = if summary.is_empty() { call.clone() } else { summary };
                m.push.push(entry_push(json!({ "kind": "tool", "id": id, "name": name, "input": call, "summary": summary, "ok": ok })));
                m.record.push(Entry::Tool { name, summary, ok: Some(ok) });
            }
            BrainEvent::ApprovalRequest { id, tool, detail } => {
                m.alert = Some(Alert::Approval(brain::one_line(&format!("{tool}: {detail}"), 160)));
                m.push.push(Self::approval(&id.0, &tool, &detail, "pending"));
                self.approvals.insert(id.0, (tool, detail));
            }
            BrainEvent::ApprovalCancelled { id } => {
                if self.question.as_ref().is_some_and(|open| open.id == id) { self.drop_question(brain, &mut m); }
                if let Some((tool, detail)) = self.approvals.remove(&id.0) { m.push.push(Self::approval(&id.0, &tool, &detail, "denied")); }
            }
            BrainEvent::TurnDone { usage, .. } => {
                self.flush(&mut m);
                self.approvals.clear();
                self.drop_question(brain, &mut m);
                self.thinking_since = None;
                m.push.push(push("turn", json!({ "running": false })));
                m.done = Some(usage);
            }
            BrainEvent::LimitHit { reset } => m.problem = Some((limit_message(reset, now), Fix::SwitchBrain)),
            BrainEvent::Error { message, fix } => m.problem = Some((message, fix)),
        }
        m
    }

    /// Shows a question. One card at a time: an earlier one closes and its request is answered.
    fn ask(&mut self, new: Waiting, brain: &str, m: &mut Mapped) {
        m.decline = self.question.as_ref().filter(|open| open.id != new.id).map(|open| open.unanswered("a newer question replaced this one"));
        self.drop_question(brain, m);
        m.push.push(question_card(&new.id, &new.questions, None));
        m.alert = Some(Alert::Question(brain::one_line(&question_text(&new.questions), 160)));
        self.question = Some(new);
    }

    /// The person's message as the answer to the open question, if there is one, and its card as
    /// answered. With several questions each gets the whole message, so the brain reads the
    /// answers from it.
    fn answer_question(&mut self, text: &str) -> Option<(BrainCommand, Value, String)> {
        let open = self.question.take()?;
        let chosen = vec![vec![text.to_owned()]; open.questions.len()];
        let card = question_card(&open.id, &open.questions, Some(&chosen));
        Some((open.answered(&chosen), card, question_text(&open.questions)))
    }

    /// The buttons' answer to the question `id`, one list per question in order: the command, the
    /// answered card, the question and the answer as the thread keeps them.
    fn choose(&mut self, id: &str, chosen: &[Vec<String>]) -> Option<(BrainCommand, Value, String, String)> {
        let open = self.question.as_ref()?;
        if open.id.0 != id || chosen.len() != open.questions.len() || chosen.iter().any(Vec::is_empty) { return None; }
        // Only the offered answers, one of them unless the question takes more.
        if open.questions.iter().zip(chosen).any(|(q, picks)| (!q.multi && picks.len() > 1) || picks.iter().any(|p| !q.options.iter().any(|o| o.label == *p))) { return None; }
        let open = self.question.take()?;
        let card = question_card(&open.id, &open.questions, Some(chosen));
        let said = chosen.iter().map(|picks| picks.join(", ")).collect::<Vec<_>>().join("\n");
        Some((open.answered(chosen), card, question_text(&open.questions), said))
    }

    /// The turn went on without an answer: the card says so and the thread keeps the question.
    fn drop_question(&mut self, brain: &str, m: &mut Mapped) {
        let Some(Waiting { id, questions, .. }) = self.question.take() else { return };
        m.push.push(question_card(&id, &questions, Some(&[])));
        m.record.push(Entry::Assistant { text: question_text(&questions), brain: brain.to_owned() });
    }

    /// The person answered an open approval: the pane's updated entry and the transcript line.
    pub fn answer(&mut self, id: &str, decision: Decision) -> Option<(Value, Entry)> {
        let (tool, detail) = self.approvals.remove(id)?;
        let state = if decision == Decision::Denied { "denied" } else { "allowed" };
        Some((Self::approval(id, &tool, &detail, state), Entry::Approval { tool, detail, decision }))
    }
}

/// A change of the brain, its model or its effort. One made during a turn waits for the turn to end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Switch {
    Brain(String),
    Model(String),
    Effort(String),
    /// A model of another brain, picked in one go.
    Choice { brain: String, model: String },
}

impl Switch {
    /// What the person is switching to, for the toast.
    pub fn target(&self) -> &str { match self { Switch::Brain(s) | Switch::Model(s) | Switch::Effort(s) | Switch::Choice { brain: s, .. } => s } }

    /// The brain this changes to, when it changes the brain.
    pub fn brain(&self) -> Option<&str> {
        match self { Switch::Brain(brain) | Switch::Choice { brain, .. } => Some(brain), Switch::Model(_) | Switch::Effort(_) => None }
    }
}

/// A pick in the header (a project, Follow the active space) made while the chat was
/// busy: it waits, so that no turn is ended or left behind.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Move {
    Follow,
    To { slug: String, thread: ThreadId },
}

/// What became of a [`Switch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requested {
    Applied,
    /// A turn is running: it applies when the turn ends, or on [`Chat::apply_now`].
    Queued,
}

/// A brain process of the current thread.
struct Live {
    brain: Brain,
    /// The profile name and agent it runs.
    name: String,
    program: ProgramKey,
    /// The model it was started with, and the effort it said it runs at.
    model: String,
    effort: Option<String>,
    /// What [`Chat::resolve`] said when it was started.
    from: Option<Resolved>,
    /// Ends the event loop with the process.
    task: Option<gpui::Task<()>>,
    /// The running turn answers an agent's question. It lives with the process, so whatever
    /// ends that drops the sender, and the question goes to the user.
    relay: Option<Relay>,
}

/// A turn given an agent's question: its latest text, sent once it ends.
struct Relay { reply: String, done: async_channel::Sender<String> }

/// The brain a thread runs now: its profile, with the pane's model and effort picks on top.
#[derive(PartialEq)]
pub struct Resolved {
    pub name: String,
    /// The agent a CLI brain runs; for an API brain, the profile's name (it has no agent).
    pub program: ProgramKey,
    /// The endpoint of an API brain, with the pane's model pick applied.
    pub api: Option<ApiProfile>,
    pub model: String,
    pub effort: String,
}

pub struct Chat {
    store: Store,
    follow: bool,
    /// `orchestrator.follow_space` as last read, and a change of it that waits for a quiet chat.
    configured: bool,
    follow_due: Option<bool>,
    pick: Project,
    /// The space the chat follows: the shown one, except while a turn holds its thread.
    active: Project,
    /// The space the window shows now.
    shown: Project,
    /// The space the orchestrator's own list showed during the running turn. New things of the
    /// turn start in its folder, and its helper cards go to its thread.
    going: Option<Project>,
    /// The canvas is switching spaces because an action of ours says so.
    ours: bool,
    /// The local spaces, for the project picker: each project and its name.
    spaces: Vec<(Project, String)>,
    thread_id: ThreadId,
    /// The pane's picks; `None`: the config's (brain) or the profile's (model, effort).
    brain: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    pub listing: Option<Listing>,
    /// Counts listings asked for, so a slow earlier one does not replace a later one.
    listing_asked: u64,
    turn: Turn,
    running: bool,
    /// A problem this turn: the thread shows failed instead of idle.
    failed: bool,
    usage: Option<TokenUsage>,
    /// Counts brain starts, so the events of an ended process are ignored.
    generation: u64,
    live: Option<Live>,
    /// The message that started the running turn, and the one line its reply came to (the journal).
    ask: String,
    outcome: String,
    /// A thread ended since the glue last looked: memory notes it and a tidy may be due.
    ended: bool,
    /// The day of the latest send, so the first send of a day asks for a tidy.
    sent_day: Option<String>,
    tidy_wanted: bool,
    tidy_running: bool,
    /// The threads whose older turns are being folded.
    compacting: Vec<Thread>,
    /// The files of the user's message are being read.
    pub loading: bool,
    overflow: Overflow,
    /// What the running turn was asked, to build it again after a fold.
    sent: Sent,
    /// The change asked for during a turn; a later one replaces it.
    queued: Option<Switch>,
    held: Option<Move>,
    /// Why a pick that waited could not be made, until [`Chat::take_lost_pick`].
    lost: Option<String>,
    /// Approvals the previous brain left open when the brain changed, for the handoff packet.
    dropped_approvals: Vec<(String, String)>,
    /// The brain whose plan limit was already reported from its usage reading, so it is said once.
    limit_told: Option<String>,
    /// The canvas as the last message showed it, for what changed since.
    scene: Option<Scene>,
    /// Helper reports the next message carries.
    reports: Vec<HelperReport>,
    /// The last check each helper reported, by pane: its proof.
    checks: BTreeMap<String, Check>,
    pending_act: Option<PendingAct>,
    /// Numbers the act cards and lines.
    acts: u64,
    /// The last act that can be undone: the thread of its line, the line's id and text, and the
    /// reverses.
    undo: Option<(ProjectSlug, ThreadId, String, String, Vec<Reverse>)>,
    /// What the user took back since the last message. The next one says so: the brain still has
    /// the change in its conversation, and would go on as if it held.
    undone: String,
    /// An `act` list is running (a message of it is being typed), and whether it was stopped.
    acting: bool,
    act_stopped: bool,
    /// Who started the running turn. A helper report's turn may not change anything.
    origin: Origin,
    /// The local trace of each turn (`trace.enabled`); the window configures and writes it.
    pub trace: crate::trace::Tracer,
    /// The terminals of the helpers the chat started, in every thread: read from disk when
    /// first asked, then added to.
    started: std::cell::OnceCell<BTreeSet<String>>,
    /// Agent questions relayed since the user's last message (`orchestrator.relay_limit`).
    relayed: u32,
    /// The wait before an unused warm process ends. Only exists while that is pending.
    pub idle: Option<gpui::Task<()>>,
    /// The app-long warm start happened (`orchestrator.warm = app`).
    pub warmed: bool,
    /// The turn and need of each helper's last report, so one turn reports once.
    reported: BTreeMap<String, (u64, Need)>,
    /// The thread each helper was started from, by pane.
    homes: BTreeMap<String, (Project, ThreadId)>,
    /// The user's instructions as the running process was started with them, and the problems
    /// already told.
    pub notes: String,
    pub told_problems: Vec<String>,
}

/// The helper cards of `thread`, as (terminal, name).
fn helpers_of(thread: &Thread) -> impl Iterator<Item = (String, String)> {
    thread.entries().into_iter().filter_map(|e| match e.entry { Entry::Helper { pane, name, .. } => Some((pane, name)), _ => None })
}

/// What the chat does when the model says the thread outgrew its window: fold the older turns
/// into the summary and send the message again, once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Overflow {
    #[default]
    None,
    /// The turn failed for length; once it ends the older turns are folded, then it is sent again.
    Folding,
    /// The message was sent again after a fold; another overflow is reported as an error.
    Retried,
}

/// What a turn was asked: all that its message holds besides the canvas, which a fresh session
/// is shown anew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// The person's messages (the first, then what was said during the turn), with the helper
    /// reports and the Undo notes that went with them.
    User { texts: Vec<String>, reports: Vec<HelperReport>, undone: String },
    /// A helper's report as the brain got it. Such a turn may only answer.
    Report(String),
}

impl Default for Sent {
    fn default() -> Self { Sent::User { texts: vec![], reports: vec![], undone: String::new() } }
}

impl Chat {
    pub fn new(store: Store, follow: bool) -> Self {
        Self { store, follow, configured: follow, follow_due: None, pick: Project::general(), active: Project::general(), shown: Project::general(), going: None, ours: false, spaces: vec![], thread_id: ThreadId::main(),
            started: Default::default(), held: None, lost: None,
            brain: None, model: None, effort: None, listing: None, listing_asked: 0, turn: Turn::default(), running: false, failed: false,
            usage: None, generation: 0, live: None, ask: String::new(), outcome: String::new(), ended: false,
            sent_day: None, tidy_wanted: false, tidy_running: false, compacting: vec![], loading: false, overflow: Overflow::None, sent: Sent::default(),
            queued: None, dropped_approvals: vec![], limit_told: None, scene: None, reports: vec![], checks: BTreeMap::new(),
            pending_act: None, acts: 0, undo: None, undone: String::new(), acting: false, act_stopped: false, origin: Origin::Typed, idle: None, trace: Default::default(),
            relayed: 0, warmed: false, reported: BTreeMap::new(), homes: BTreeMap::new(), notes: String::new(), told_problems: vec![] }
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
        self.queued = None;
        self.usage = None;
        self.scene = None;
        self.reports.clear();
        self.pending_act = None;
        self.act_stopped = true;
        // Choosing an answer lifts a report's limits, not the care a dictated or an agent's turn gets.
        if self.origin == Origin::Report { self.origin = Origin::Typed; }
        self.idle = None;
        self.trace.stop();
        self.generation += 1;
    }

    /// Ends a process nobody uses. The thread stays; the next message starts it again.
    pub fn cool(&mut self) {
        if self.running || self.relaying() { return; }
        self.live = None;
        self.generation += 1;
    }

    /// Runs `change`; when it moved the chat to another project, the thread is that project's own.
    /// Returns whether the shown thread changed.
    fn moving(&mut self, change: impl FnOnce(&mut Self)) -> bool {
        let before = (self.current().clone(), self.thread_id.clone());
        let was = self.thread().ok();
        change(self);
        if self.current() == &before.0 && self.thread_id == before.1 { return false; }
        if let Some(t) = was {
            self.store.set_status(&t, Status::Idle);
            if !t.entries().is_empty() { self.thread_ended(); }
        }
        // A change of project alone lands on its own thread.
        if self.current() != &before.0 && self.thread_id == before.1 { self.thread_id = ThreadId::main(); }
        // What waited on the thread left behind: a follow, and a message to send again.
        (self.going, self.overflow) = (None, Overflow::None);
        self.undone.clear();
        self.reset();
        true
    }

    fn thread_ended(&mut self) { self.ended = true; self.tidy_wanted = true; }

    /// Whether a thread ended since the last call (reset by it), so memory can note it.
    pub fn take_ended(&mut self) -> bool { std::mem::take(&mut self.ended) }

    /// Set around an action that switches spaces: what it shows is where the running turn went.
    pub fn switching_spaces(&mut self, on: bool) { self.ours = on; }

    /// The space the running turn's actions went to, if they left the thread's.
    pub fn going(&self) -> Option<&Project> { self.going.as_ref() }

    /// The spaces as last given, with the names the header shows.
    pub fn spaces(&self) -> &[(Project, String)] { &self.spaces }

    /// The window's spaces changed or the active one did. Returns whether the thread changed.
    /// While the chat is busy it keeps its thread, whoever switched: it follows the space shown,
    /// and makes a pick that waited, when all of it has ended. Only a switch of the turn's own
    /// says where the turn went ([`Chat::going`]).
    pub fn set_spaces(&mut self, mut spaces: Vec<(Project, String)>, active: Project) -> bool {
        self.shown = active.clone();
        if self.busy() {
            // A space closed under its turn keeps its name in the header until the chat leaves.
            if let Some(here) = self.spaces.iter().find(|(p, _)| p.slug == self.current().slug)
                && !spaces.iter().any(|(p, _)| p.slug == here.0.slug)
            { spaces.push(here.clone()); }
            self.spaces = spaces;
            if self.ours { self.going = Some(active); }
            return false;
        }
        self.settle(spaces, active)
    }

    /// A message's files are read, or a turn, its list or the retry of an overflowed message runs.
    /// A stopped turn's list may still be typing a message: its line belongs in the thread too.
    fn busy(&self) -> bool { self.loading || self.running || self.acting || self.overflow == Overflow::Folding }

    /// Takes the spaces as they are, and makes what waited: a change of `follow_space`, then the
    /// person's pick, which wins over it.
    fn settle(&mut self, spaces: Vec<(Project, String)>, active: Project) -> bool {
        self.going = None;
        // Reports of helpers that run in the thread now shown still go with its next message.
        let reports = std::mem::take(&mut self.reports);
        let held = self.held.take();
        let moved = self.moving(|c| {
            (c.spaces, c.active) = (spaces, active);
            if let Some(follow) = c.follow_due.take() { c.follow = follow; }
            match held {
                None => {}
                Some(Move::Follow) => c.follow = true,
                // In the project the chat is in by now, which is where the person looks.
                Some(Move::To { slug, thread }) => match c.project(&slug, &thread) {
                    Ok(project) => (c.follow, c.pick, c.thread_id) = (false, project, thread),
                    Err(e) => c.lost = Some(e),
                },
            }
        });
        if moved {
            let here = self.helpers();
            self.reports = reports.into_iter().filter(|r| here.iter().any(|(pane, _)| *pane == r.pane)).collect();
        } else {
            self.reports = reports;
        }
        moved
    }

    /// `orchestrator.follow_space` was read. Only a change of it counts, so another setting's
    /// reload leaves the person's pick alone. It applies at the next [`Chat::set_spaces`] that no
    /// turn holds back.
    pub fn configure_follow(&mut self, follow: bool) {
        if std::mem::replace(&mut self.configured, follow) != follow { self.follow_due = Some(follow); }
    }

    pub fn set_follow(&mut self, follow: bool) -> bool {
        self.moving(|c| {
            // Following again goes to the space shown now, not one a running turn was held on.
            if follow && !c.follow { c.active = c.shown.clone(); }
            c.follow = follow;
        })
    }

    /// The pane picked a project (`Some(slug)` pins it, on its `thread` or its own) or "follow
    /// the active space" (`None`). A pick that would leave a busy chat's thread waits
    /// ([`Chat::waiting_pick`]); each pick replaces the one before.
    pub fn pick_project(&mut self, slug: Option<&str>, thread: Option<&str>) -> Result<bool, String> {
        let Some(slug) = slug else {
            (self.follow_due, self.held) = (None, None);
            if self.busy() && !self.follow {
                self.held = Some(Move::Follow);
                return Ok(false);
            }
            return Ok(self.set_follow(true));
        };
        let id = thread.map_or_else(|| Ok(ThreadId::main()), ThreadId::parse)?;
        let shown = slug == self.current().slug.as_str() && id == self.thread_id;
        let project = if shown { self.current().clone() } else { self.project(slug, &id)? };
        self.held = None;
        if self.busy() && !shown {
            self.held = Some(Move::To { slug: slug.to_owned(), thread: id });
            return Ok(false);
        }
        Ok(self.moving(|c| { (c.follow, c.follow_due, c.pick, c.thread_id) = (false, None, project, id); }))
    }

    /// The project `slug` names: General, a space's, or that of a saved thread, which need not
    /// have a space any more.
    fn project(&self, slug: &str, id: &ThreadId) -> Result<Project, String> {
        if slug == ProjectSlug::general().as_str() { return Ok(Project::general()); }
        if let Some((project, _)) = self.spaces.iter().find(|(p, _)| p.slug.as_str() == slug) { return Ok(project.clone()); }
        let saved = self.store.threads().into_iter().find(|t| t.project.as_str() == slug && t.id == *id);
        saved.map(|t| Project { folder: t.meta().folder, slug: t.project }).ok_or_else(|| format!("no project {slug:?}: it is not a space folder"))
    }

    /// Starts the shown thread over: its history moves to a thread of its own, which the project
    /// list still has, and this one is empty. For a thread too long to go on.
    pub fn start_over(&mut self) -> Result<(), String> {
        if self.busy() { return Err("A turn is running: stop it first.".into()); }
        self.thread().and_then(|t| t.set_aside(&ThreadId::fresh())).map_err(|e| format!("Could not start over: {e}"))?;
        self.overflow = Overflow::None;
        self.undone.clear();
        self.reset();
        Ok(())
    }

    /// A test's extra thread of the current project.
    #[cfg(test)]
    pub fn extra_thread(&mut self) {
        self.moving(|c| c.thread_id = ThreadId::fresh());
    }

    /// Where the pick that waits goes, for its toast.
    pub fn waiting_pick(&self) -> Option<String> {
        Some(match self.held.as_ref()? {
            Move::Follow => "the active space".into(),
            Move::To { slug, .. } if slug == ProjectSlug::general().as_str() => "General".into(),
            Move::To { slug, .. } => self.spaces.iter().find(|(p, _)| p.slug.as_str() == slug).map_or_else(|| slug.clone(), |(_, name)| name.clone()),
        })
    }

    /// The toast's "Apply now" for a waiting pick: the caller has told the brain to stop. The turn
    /// ends here, a waiting brain change applies, and the pick is made. Returns the pane events
    /// that close the stopped turn's cards and the brain change applied, or `None` when no pick
    /// waits.
    pub fn pick_now(&mut self) -> Option<(Vec<Value>, Option<Switch>)> {
        self.held.as_ref()?;
        self.dropped_approvals.clear();
        let cards = self.close_cards();
        let switch = self.queued.take();
        self.reset();
        if let Some(switch) = switch.clone() { self.apply(switch); }
        self.overflow = Overflow::None;
        self.settle(self.spaces.clone(), self.shown.clone());
        Some((cards, switch))
    }

    /// Why a pick that waited was not made, once.
    pub fn take_lost_pick(&mut self) -> Option<String> { self.lost.take() }

    // ---- brains -------------------------------------------------------------------------

    pub fn offered(&self, profiles: &Profiles, person: &Person) -> Vec<String> {
        let installed = self.listing.as_ref().map(|l| l.installed.as_slice()).unwrap_or_default();
        brain_list(profiles, person, &agent_commands(), installed)
    }

    /// A new listing is on its way; [`Chat::listed`] takes it with the number returned.
    pub fn asks_listing(&mut self) -> u64 {
        self.listing_asked += 1;
        self.listing_asked
    }

    /// Whether no listing was asked for after `asked`.
    pub fn current_listing(&self, asked: u64) -> bool { asked == self.listing_asked }

    /// Keeps `listing` unless a later one was asked for since.
    pub fn listed(&mut self, asked: u64, listing: Listing) -> bool {
        if !self.current_listing(asked) { return false; }
        self.listing = Some(listing);
        true
    }

    /// The change that picks `brain`, with `model` of it when given: a model of the brain in use
    /// is only a model change, which keeps the effort.
    pub fn choice(&self, brain: String, model: Option<&str>, profiles: &Profiles, person: &Person) -> Switch {
        let Some(model) = model.filter(|m| !m.is_empty()).map(str::to_owned) else { return Switch::Brain(brain) };
        if self.resolve(profiles, person).is_ok_and(|r| r.name == brain) { Switch::Model(model) } else { Switch::Choice { brain, model } }
    }

    /// The brain in use: the pane's pick, else `[brain] active`, else the first one offered.
    pub fn resolve(&self, profiles: &Profiles, person: &Person) -> Result<Resolved, String> {
        let offered = self.offered(profiles, person);
        let wanted = self.brain.clone().unwrap_or_else(|| person.brain_active.clone());
        let name = if offered.contains(&wanted) { wanted } else { offered.first().cloned().ok_or("no brain is installed: install claude or codex")? };
        let cli = match profiles.get(&name) {
            Profile::Cli(cli) => cli,
            Profile::Api(api) => {
                let model = self.model.clone().unwrap_or_else(|| api.model.clone());
                if model.is_empty() { return Err("no model is picked: pick one in the model menu, or install claude or codex".into()); }
                return Ok(Resolved { program: ProgramKey(name.clone()), name, model: model.clone(), effort: String::new(), api: Some(ApiProfile { model, ..api }) });
            }
        };
        if programs::headless(&cli.program).is_none() {
            return Err(format!("brains.{name}: `{}` has no headless support in programs.json", cli.program.0));
        }
        let CliProfile { program, model, effort } = cli;
        let model = if model.is_empty() { programs::headless(&program).map(|h| h.default_model).unwrap_or_default() } else { model };
        let mut r = Resolved { name, program, api: None, model: self.model.clone().unwrap_or(model), effort: self.effort.clone().unwrap_or(effort) };
        // A level the model does not have is never passed on, such as Max after a model switch.
        // With no listed model and no list of the agent's, the levels are unknown: it stands.
        let levels = self.efforts(&r);
        let known = !levels.is_empty() || self.model_of(&r).is_some();
        if !r.effort.is_empty() && known && !levels.contains(&r.effort) { r.effort.clear(); }
        Ok(r)
    }

    /// The pane changed the brain, model or effort. During a turn it waits for the turn to end
    /// (a later change replaces it); otherwise it applies to the next turn.
    pub fn request(&mut self, switch: Switch) -> Requested {
        if !self.running { self.apply(switch); return Requested::Applied; }
        self.queued = Some(switch);
        Requested::Queued
    }

    /// The queued change, once its turn has ended. Not while an overflowed message waits to go again.
    pub fn take_queued(&mut self) -> Option<Switch> {
        if self.running || self.overflow == Overflow::Folding { return None; }
        let switch = self.queued.take()?;
        self.apply(switch.clone());
        Some(switch)
    }

    /// The queued change, applied now: the caller has told the brain to stop. Also returns the
    /// pane events that close the stopped turn's cards. `None` when none waits.
    pub fn apply_now(&mut self) -> Option<(Switch, Vec<Value>)> {
        let switch = self.queued.take()?;
        let cards = self.apply_in_flight(switch.clone());
        Some((switch, cards))
    }

    fn apply_in_flight(&mut self, switch: Switch) -> Vec<Value> {
        self.dropped_approvals = self.turn.approvals.values().cloned().collect();
        let cards = self.close_cards();
        self.reset();
        self.apply(switch);
        cards
    }

    fn apply(&mut self, switch: Switch) {
        match switch {
            Switch::Brain(name) => {
                self.brain = Some(name);
                self.model = None;
                self.effort = None;
                self.limit_told = None;
                self.reset();
            }
            Switch::Choice { brain, model } => {
                self.apply(Switch::Brain(brain));
                self.model = Some(model);
            }
            Switch::Model(model) => { self.model = Some(model); self.live = None; self.generation += 1; }
            Switch::Effort(effort) => { self.effort = Some(effort); self.live = None; self.generation += 1; }
        }
    }

    /// Whether the plan limit of `brain` is news: true once per brain until the brain changes.
    pub fn note_limit(&mut self, brain: &str) -> bool {
        if self.limit_told.as_deref() == Some(brain) { return false; }
        self.limit_told = Some(brain.to_owned());
        true
    }

    /// The turn that ended had a problem.
    pub fn failed(&self) -> bool { self.failed }

    /// Ends the brain process (the app is quitting, or the window closed).
    pub fn shutdown(&mut self) { self.reset(); }

    /// The next brain after the one in use, for the pane's "Switch brain" button.
    pub fn next_brain(&self, profiles: &Profiles, person: &Person) -> Option<String> {
        let offered = self.offered(profiles, person);
        let now = self.resolve(profiles, person).ok()?.name;
        let at = offered.iter().position(|n| *n == now)?;
        offered.get((at + 1) % offered.len()).cloned().filter(|n| *n != now)
    }

    /// What to start for the next turn. `work` is what is still open in the thread, for the
    /// handoff packet when the brain differs from the one that took the last turn.
    pub fn spec(&self, profiles: &Profiles, person: &Person, mut work: OpenWork) -> Result<Start, String> {
        let r = self.resolve(profiles, person)?;
        let thread = self.thread().map_err(|e| format!("cannot open the thread: {e}"))?;
        let cwd = self.current().folder.clone().filter(|f| f.is_dir()).unwrap_or_else(crate::mods::home);
        work.approvals.extend(self.dropped_approvals.iter().cloned());
        let from = thread.meta().last_brain.filter(|b| *b != r.name).map(|b| brain_label(&b, profiles));
        if let Some(profile) = r.api {
            return Ok(Start::Api(self.api_spec(r.name, profile, &thread, from.map(|f| (f, work)), person.orchestrator_instructions)));
        }
        let headless = programs::headless(&r.program);
        // Codex takes its two tools at `thread/start` only, so it always starts anew.
        let resumes = headless.as_ref().is_none_or(|h| h.format == EventFormat::ClaudeStreamJson);
        let session = thread.session(&r.program).filter(|_| resumes);
        let notes = orchestrator::Instructions::of(person.orchestrator_instructions).section();
        let prompt = format!("{}{notes}", orchestrator::PROMPT);
        // An agent with an `instructions` argument takes them on its command line.
        let limit = if headless.as_ref().is_some_and(|h| !h.instructions.is_empty()) { ARGUMENT_BYTES } else { usize::MAX };
        let instructions = match from {
            // A new brain starts from the packet: the memory, the summary and the turns are in it.
            Some(from) => format!("{prompt}\n\n{}", self.packet(&thread, &from, &work, DEFAULT_WINDOW as usize, true, limit.saturating_sub(prompt.len() + 2))),
            None => {
                let boot = crate::memory::chat_boot(Some(&self.current().slug), DEFAULT_WINDOW as u32).map(|b| format!("\n\n{b}")).unwrap_or_default();
                // A fresh session starts from the summary and the turns after it.
                let mut entries = thread.since_fold();
                self.pop_resent(&mut entries);
                let history = if session.is_some() { String::new() } else if resumes { resume_context(&thread, &entries) } else { recent_context(&thread, &entries) };
                format!("{prompt}{boot}{history}")
            }
        };
        let model = self.launch_model(&r);
        let instructions = crate::handoff::fit(instructions, limit);
        Ok(Start::Cli(BrainSpec { session, program: r.program, model, effort: r.effort, cwd, instructions, mode: Mode::Chat(person.orchestrator_inherit), env: brain_env() }))
    }

    /// The model a CLI brain is started with. Named, so a CLI whose own default is slow is never
    /// used by accident.
    fn launch_model(&self, r: &Resolved) -> String {
        if !r.model.is_empty() { return r.model.clone(); }
        self.models_of(&r.name).iter().find(|m| m.is_default).map(|m| m.id.clone()).unwrap_or_default()
    }

    /// The effort the running process said it runs at, while `r` is still what it runs.
    fn applied_effort(&self, r: &Resolved) -> Option<String> {
        let live = self.live.as_ref().filter(|l| l.name == r.name && l.model == self.launch_model(r))?;
        live.effort.clone()
    }

    /// The handoff packet of `thread` for a brain of `window` tokens that takes over from `from`.
    /// `turns` false leaves the latest turns out (an API brain is sent them as history).
    fn packet(&self, thread: &Thread, from: &str, work: &OpenWork, window: usize, turns: bool, bytes: usize) -> String {
        let boot = crate::memory::chat_boot(Some(&self.current().slug), window as u32).unwrap_or_default();
        let summary = thread.summary();
        let mut entries = thread.since_fold();
        // A message being sent again after a fold is not in the history twice.
        self.pop_resent(&mut entries);
        Handoff { boot: &boot, summary: &summary, entries: &entries, work, from }.packet(window, turns, bytes)
    }

    /// Takes the messages about to be sent again out of `entries`, so a fresh session is not told
    /// them twice. What the failed turn did in between stays.
    fn pop_resent(&self, entries: &mut Vec<Stamped>) {
        if self.overflow != Overflow::Folding { return; }
        let Sent::User { texts, .. } = &self.sent else { return };
        let mut before = entries.len();
        for ask in texts.iter().rev() {
            let Some(at) = entries[..before].iter().rposition(|e| matches!(&e.entry, Entry::User { text } if text == ask)) else { break };
            entries.remove(at);
            before = at;
        }
    }

    /// An API brain keeps no session of its own: each start gets the role, the memory boot packet,
    /// the thread's summary and the turns since it, so a restart or a compaction loses nothing. After
    /// a brain change the boot packet and summary come in the handoff packet, with the open work.
    fn api_spec(&self, name: String, profile: ApiProfile, thread: &Thread, handoff: Option<(String, OpenWork)>, instructions: bool) -> api::ApiSpec {
        let mut system = format!("{}{}", orchestrator::PROMPT, orchestrator::Instructions::of(instructions).section());
        if let Some((from, work)) = handoff {
            system.push_str(&format!("\n\n{}", self.packet(thread, &from, &work, profile.window() as usize, false, usize::MAX)));
        } else {
            if let Some(boot) = crate::memory::chat_boot(Some(&self.current().slug), profile.window() as u32) { system.push_str(&format!("\n\n{boot}")); }
            let summary = thread.summary();
            if !summary.trim().is_empty() { system.push_str(&format!("\n\n## Earlier in this conversation (a summary)\n{}", summary.trim())); }
        }
        let mut entries = thread.since_fold();
        self.pop_resent(&mut entries);
        api::ApiSpec { name, profile, system, history: api::history(&entries), tools: true }
    }

    /// A one-off brain for a memory job (tidy, summary): the brain in use, `model` in place of its
    /// own when not empty, no role, no hooks, a fresh session.
    pub fn job_spec(&self, profiles: &Profiles, person: &Person, model: &str) -> Result<Start, String> {
        let r = self.resolve(profiles, person)?;
        let model = if model.is_empty() { r.model } else { model.to_owned() };
        if let Some(profile) = r.api {
            return Ok(Start::Api(api::ApiSpec { name: r.name, profile: ApiProfile { model, ..profile }, system: "You are a careful assistant. Follow the instruction in the user message.".into(),
                history: vec![], tools: false }));
        }
        Ok(Start::Cli(BrainSpec { session: None, program: r.program, model, effort: r.effort, cwd: crate::mods::home(), instructions: String::new(), mode: Mode::Job, env: brain_env() }))
    }

    // ---- memory jobs --------------------------------------------------------------------

    /// The first send of a day asks for a tidy (it runs once no turn does).
    pub fn note_send_day(&mut self, day: &str) {
        if self.sent_day.as_deref() != Some(day) { self.sent_day = Some(day.to_owned()); self.tidy_wanted = true; }
    }

    /// Whether to start a tidy now. Never during a turn or a summary, one at a time; a wanted tidy
    /// waits for the next call. `due` is asked only when everything else allows it.
    pub fn next_tidy(&mut self, due: impl FnOnce() -> bool) -> bool {
        if !self.tidy_wanted || self.running || self.tidy_running || !self.compacting.is_empty() { return false; }
        self.tidy_wanted = false;
        self.tidy_running = due();
        self.tidy_running
    }

    pub fn tidy_finished(&mut self) { self.tidy_running = false; }

    /// When the turn that just ended filled the brain's context past `thread.compact_at`: the
    /// older turns to fold into the summary, keeping the last `thread.keep_turns`.
    pub fn start_compaction(&mut self, usage: TokenUsage, person: &Person) -> Option<Compaction> {
        if self.compacting() || self.running || usage.context_share() < person.thread_compact_at { return None; }
        let thread = self.thread().ok()?;
        self.fold_part(thread, person.thread_keep_turns as usize, 1)
    }

    /// The next part of `thread`'s fold, marked as being folded.
    fn fold_part(&mut self, thread: Thread, keep: usize, floor: usize) -> Option<Compaction> {
        let (fold, upto) = thread.to_fold(keep, floor, RESUME_BYTES, FOLD_BYTES)?;
        self.compacting.push(thread.clone());
        Some(Compaction { summary: thread.summary(), thread, fold, upto, keep, floor })
    }

    /// Whether the shown thread is being folded.
    pub fn compacting(&self) -> bool { self.thread().is_ok_and(|t| self.compacting.contains(&t)) }

    /// After a turn ended for length: the fold to run, whatever `thread.compact_at` says. `None`
    /// when no overflow waits. Err: there is nothing older to fold, so the message alone is too long.
    pub fn overflow_fold(&mut self, person: &Person) -> Option<Result<Compaction, String>> {
        if self.overflow != Overflow::Folding || self.compacting() || self.running { return None; }
        let thread = self.thread().ok()?;
        // The messages about to go again are never folded: they are sent as they are.
        let asked = match &self.sent { Sent::User { texts, .. } => texts.len().max(1), Sent::Report(_) => 1 };
        let job = self.fold_part(thread.clone(), person.thread_keep_turns as usize, asked).or_else(|| self.fold_part(thread, asked, asked));
        if job.is_none() { self.overflow = Overflow::None; }
        Some(job.ok_or_else(|| "The message alone does not fit the model's context window: shorten it, or pick a model with a larger window.".into()))
    }

    /// The fold `job` is over: what overflowed, to send again (`None` when none waits for it,
    /// such as after the chat moved to another thread).
    pub fn overflow_resend(&self, job: &Compaction) -> Option<Sent> {
        (self.overflow == Overflow::Folding && self.shows(job)).then(|| self.sent.clone())
    }

    /// Whether `job` folds the thread now shown.
    pub fn shows(&self, job: &Compaction) -> bool { self.thread().is_ok_and(|t| t == job.thread) }

    /// The fold failed: forget the waiting message.
    pub fn overflow_cancel(&mut self) { self.overflow = Overflow::None; }

    /// Sends the turn's message again after a fold, to the fresh session: with the whole canvas
    /// and with what was to go along. It is already in the thread, so only the turn starts.
    pub fn resend(&mut self, scene: Scene) -> (BrainCommand, Vec<Value>) {
        self.overflow = Overflow::Retried;
        let message = match &mut self.sent {
            Sent::User { texts, reports, undone } => {
                // What arrived while the older turns were folded goes along.
                reports.append(&mut self.reports);
                undone.push_str(&std::mem::take(&mut self.undone));
                let framed = format!("{}\n\n{undone}{}", scene.snapshot(None, reports), texts.join("\n\n"));
                self.scene = Some(scene);
                framed
            }
            Sent::Report(message) => { self.origin = Origin::Report; message.clone() }
        };
        if let Ok(t) = self.thread() { self.store.set_status(&t, Status::Working); }
        self.running = true;
        self.failed = false;
        self.trace.begin(&self.trace_thread(), "turn", &self.ask);
        (BrainCommand::SendUser(message.into()), vec![push("turn", json!({ "running": true }))])
    }

    /// The brain answered (or failed): save the summary and start the next session from it.
    /// Returns the fold's next part, when it did not fit in one.
    pub fn finish_compaction(&mut self, job: Compaction, reply: Result<String, String>) -> Result<Option<Compaction>, String> {
        self.compacting.retain(|t| *t != job.thread);
        let summary = reply?;
        if summary.trim().is_empty() { return Err("the brain wrote an empty summary".into()); }
        let io = |e: std::io::Error| format!("could not save the summary: {e}");
        job.thread.set_summary(summary.trim(), job.upto).map_err(io)?;
        job.thread.clear_sessions().map_err(io)?;
        // The running process still holds the old, long session: end it. The next message starts anew.
        // The new one has seen no canvas either.
        if self.shows(&job) { (self.live, self.scene) = (None, None); self.generation += 1; }
        Ok(self.fold_part(job.thread, job.keep, job.floor))
    }

    /// Takes the started process. Events of an earlier process carry an older generation.
    pub fn attach(&mut self, brain: Brain, name: String, program: ProgramKey, model: String) -> u64 {
        self.generation += 1;
        self.live = Some(Live { brain, name, program, model, effort: None, from: None, task: None, relay: None });
        self.generation
    }

    /// What the attached process was started as.
    pub fn started_as(&mut self, resolved: Resolved) {
        if let Some(l) = &mut self.live { l.from = Some(resolved); }
    }

    /// Ends an idle process that no longer is what the next turn would start, such as after
    /// `brain.active` or a profile's model changed. The menu's picks are part of `resolve`, so
    /// they stand.
    pub fn drop_stale(&mut self, profiles: &Profiles, person: &Person) {
        let stale = self.live.as_ref().and_then(|l| l.from.as_ref())
            .is_some_and(|from| self.resolve(profiles, person).is_ok_and(|now| now != *from));
        if stale && !self.acting { self.cool(); }
    }

    /// The brain that takes what is sent now: the running process's.
    pub fn live_brain(&self) -> Option<&str> { self.live.as_ref().map(|l| l.name.as_str()) }

    /// A model or effort is picked of the brain in use: that brain stays, whatever the config's
    /// becomes.
    pub fn keep_brain(&mut self, profiles: &Profiles, person: &Person) {
        if self.brain.is_none() { self.brain = self.resolve(profiles, person).ok().map(|r| r.name); }
    }

    pub fn set_task(&mut self, task: gpui::Task<()>) {
        if let Some(l) = &mut self.live { l.task = Some(task); }
    }

    /// The process that asked is gone or going: its open cards close, and the thread keeps the
    /// question.
    fn close_cards(&mut self) -> Vec<Value> {
        let brain = self.live.as_ref().map_or_else(String::new, |l| l.name.clone());
        let mut m = Mapped::default();
        self.turn.drop_question(&brain, &mut m);
        for (id, (tool, detail)) in std::mem::take(&mut self.turn.approvals) { m.push.push(Turn::approval(&id, &tool, &detail, "denied")); }
        self.pending_act = None;
        if let Ok(t) = self.thread() {
            for e in m.record { if let Err(err) = t.append(e) { tracing::warn!("chat history: {err}"); } }
        }
        m.push
    }

    /// The process ended (it exited, or its pipes closed).
    pub fn detach(&mut self, generation: u64) -> Vec<Value> {
        if generation != self.generation { return vec![]; }
        let mut events = self.close_cards();
        self.live = None;
        self.trace.stop();
        self.thread_ended();
        if std::mem::take(&mut self.running) { events.push(push("turn", json!({ "running": false }))); }
        events
    }

    // ---- an agent's question ------------------------------------------------------------

    pub fn relaying(&self) -> bool { self.live.as_ref().is_some_and(|l| l.relay.is_some()) }

    /// Whether a question can be relayed now: the brain already runs and nothing of the user's
    /// runs, folds or waits, and fewer than `limit` were relayed since their last message.
    pub fn can_relay(&self, limit: u32) -> bool {
        self.live.is_some() && !self.relaying() && !self.busy() && !self.compacting() && self.turn.question.is_none()
            && self.turn.approvals.is_empty() && self.pending_act.is_none() && self.relayed < limit
    }

    /// Starts the relay turn. The receiver gets the turn's reply, or closes when none is coming.
    /// The thread is where its line belongs. Nothing of it is shown while it runs.
    pub fn relay(&mut self, message: String) -> (async_channel::Receiver<String>, Option<Thread>) {
        let (done, reply) = async_channel::bounded(1);
        self.relayed += 1;
        self.origin = Origin::Relay;
        self.trace.begin(&self.trace_thread(), "relay", &message);
        if let Some(live) = &mut self.live {
            live.relay = Some(Relay { reply: String::new(), done });
            live.brain.send(BrainCommand::SendUser(message.into()));
        }
        (reply, self.thread().ok())
    }

    /// Gives up on a running relay turn by ending its process: nothing of it can then reach the
    /// next turn, which resumes the session.
    pub fn end_relay(&mut self) {
        if !self.relaying() { return; }
        (self.live, self.scene, self.origin) = (None, None, Origin::Typed);
        self.trace.stop();
        self.generation += 1;
    }

    /// The line a relay turn leaves in `thread`. Returns the pane events when it is shown.
    pub fn add_relayed(&mut self, thread: &Thread, entry: Entry) -> Vec<Value> {
        if let Err(e) = thread.append(entry.clone()) { tracing::warn!("chat history: {e}"); }
        if self.thread().is_ok_and(|t| t == *thread) { vec![entry_push(entry_json(&entry, 0))] } else { vec![] }
    }

    /// One event of a relay turn. Every tool is refused, whatever the user allowed.
    fn on_relay(&mut self, event: BrainEvent) -> Mapped {
        const REFUSED: &str = "This turn answers an agent's question: no tool runs. Reply with the JSON object only.";
        let mut m = Mapped::default();
        let thread = self.thread().ok();
        let Some(live) = &mut self.live else { return m };
        match event {
            BrainEvent::SessionStarted { session } => if let Some(t) = &thread { let _ = t.set_session(&live.program, &session); },
            BrainEvent::Tool { id, .. } => live.brain.send(BrainCommand::ToolReply { id, reply: ToolReply::error(REFUSED) }),
            BrainEvent::Question { id, .. } | BrainEvent::ApprovalRequest { id, .. } => live.brain.send(BrainCommand::Approve { id, allow: false, always: false }),
            BrainEvent::ModelCall(usage) => self.trace.model_call(&usage),
            BrainEvent::Text(text) => if let Some(relay) = &mut live.relay {
                self.trace.said(&text);
                relay.reply = text;
            },
            BrainEvent::TurnDone { usage, .. } => {
                if let Some(relay) = live.relay.take() { let _ = relay.done.try_send(relay.reply); }
                (self.usage, self.origin) = (Some(usage), Origin::Typed);
                self.trace.finish(Some(&usage));
                m.state = true;
            }
            // A tool of the CLI's own is already at work, or the turn failed.
            BrainEvent::ToolCall { .. } | BrainEvent::Error { .. } | BrainEvent::LimitHit { .. } => self.end_relay(),
            BrainEvent::SessionLost => {
                if let Some(t) = &thread { let _ = t.forget_session(&live.program); }
                self.end_relay();
            }
            BrainEvent::Applied { .. } | BrainEvent::TextDelta(_) | BrainEvent::ReasoningDelta(_) | BrainEvent::Reasoning(_) | BrainEvent::Plan(_)
            | BrainEvent::Progress { .. } | BrainEvent::ToolResult { .. } | BrainEvent::ApprovalCancelled { .. } => {}
        }
        m
    }

    // ---- turns --------------------------------------------------------------------------

    /// The person's message: recorded, shown, and the command for the brain (a turn already
    /// running is steered).
    pub fn send(&mut self, text: &str, brain: &str, scene: Scene) -> (BrainCommand, Vec<Value>) {
        self.relayed = 0;
        let answer = self.turn.answer_question(text);
        let mut answered = None;
        let command = answer.map(|(command, card, asked)| { answered = Some((card, asked)); command }).unwrap_or_else(|| {
            // The brain reads the canvas in front of the message; the thread keeps the user's words.
            let (reports, undone) = (std::mem::take(&mut self.reports), std::mem::take(&mut self.undone));
            let framed = format!("{}\n\n{undone}{text}", scene.snapshot(self.scene.as_ref(), &reports));
            self.scene = Some(scene);
            match &mut self.sent {
                // Steering adds to the turn's message.
                Sent::User { texts, reports: with, undone: notes } if self.running => { texts.push(text.to_owned()); with.extend(reports); notes.push_str(&undone); }
                // A first message, or one that takes a report's turn over.
                sent => *sent = Sent::User { texts: vec![text.to_owned()], reports, undone },
            }
            if self.running { BrainCommand::Steer(framed.into()) } else { BrainCommand::SendUser(framed.into()) }
        });
        // A typed word during a dictated turn does not lift the care that turn gets.
        if !(self.running && self.origin == Origin::Spoken) { self.origin = Origin::Typed; }
        if answered.is_some() {
            // An answer is one of the turn's messages too: a retry takes it along.
            if let Sent::User { texts, .. } = &mut self.sent && self.running { texts.push(text.to_owned()); }
            self.trace.answered(text);
            self.trace.waiting(false);
        }
        let entry = Entry::User { text: text.to_owned() };
        let mut events = vec![];
        if let Some((card, asked)) = answered {
            events.push(card);
            if let Ok(t) = self.thread() { let _ = t.append(Entry::Assistant { text: asked, brain: brain.to_owned() }); }
        }
        if let Ok(t) = self.thread() {
            // The brain differs from the one that took the last turn: `spec` gave it the handoff packet.
            if let Some(from) = t.meta().last_brain.filter(|b| b != brain) {
                let handed = Entry::Switched { from, to: brain.to_owned() };
                let _ = t.append(handed.clone());
                events.push(entry_push(entry_json(&handed, 0)));
            }
            let _ = t.append(entry.clone());
            let _ = t.set_last_brain(brain);
            self.store.set_status(&t, Status::Working);
        }
        self.dropped_approvals.clear();
        if !self.running {
            self.ask = text.to_owned();
            self.outcome.clear();
            self.trace.begin(&self.trace_thread(), "turn", text);
        }
        self.overflow = Overflow::None;
        self.running = true;
        self.failed = false;
        events.extend([entry_push(entry_json(&entry, 0)), push("turn", json!({ "running": true }))]);
        (command, events)
    }

    /// The name of the current thread's trace files.
    pub fn trace_thread(&self) -> String { format!("{}.{}", self.current().slug.as_str(), self.thread_id.as_str()) }

    /// The thread of the space the turn went to, while the chat shows another.
    fn there(&self) -> Option<Thread> {
        let there = self.going.as_ref().filter(|p| self.follow && p.slug != self.current().slug)?;
        self.store.open(there, &ThreadId::main()).ok()
    }

    /// The helpers the chat started, as (terminal, name), oldest first: this thread's, and those
    /// of the thread the turn went to.
    pub fn helpers(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        for t in self.thread().ok().into_iter().chain(self.there()) {
            for (pane, name) in helpers_of(&t) {
                if !out.iter().any(|(p, _)| *p == pane) { out.push((pane, name)); }
            }
        }
        out
    }

    /// The terminals of every helper the chat started, whichever thread or project it was in:
    /// what `orchestrator.max_helpers` counts.
    pub fn started_helpers(&self) -> &BTreeSet<String> {
        self.started.get_or_init(|| self.store.threads().iter().flat_map(helpers_of).map(|(pane, _)| pane).collect())
    }

    /// A line the window adds to the thread: a helper's report, or the note that a helper
    /// finished without one. Returns the pane events that show it.
    pub fn add(&mut self, entry: Entry) -> Result<Vec<Value>, String> {
        self.note_started(&entry);
        self.thread().and_then(|t| t.append(entry.clone())).map_err(|e| format!("could not save to the chat thread: {e}"))?;
        Ok(vec![entry_push(entry_json(&entry, 0))])
    }

    /// Keeps [`Chat::started_helpers`] current once it has been read.
    fn note_started(&mut self, entry: &Entry) {
        if let (Some(started), Entry::Helper { pane, .. }) = (self.started.get_mut(), entry) { started.insert(pane.clone()); }
    }

    // ---- the orchestrator's tools --------------------------------------------------------

    pub fn running(&self) -> bool { self.running }

    #[cfg(test)]
    pub fn generation(&self) -> u64 { self.generation }

    /// The user stopped the turn while our `ask` waited: the brain is told and the card closes.
    /// A CLI's own question is withdrawn by the CLI itself.
    pub fn stop_ask(&mut self) -> Vec<Value> {
        let Some(open) = self.turn.question.as_ref().filter(|q| q.tool) else { return vec![] };
        self.command(open.unanswered("The user stopped the turn."));
        let brain = self.live.as_ref().map_or_else(String::new, |l| l.name.clone());
        let mut m = Mapped::default();
        self.turn.drop_question(&brain, &mut m);
        self.trace.waiting(false);
        if let Ok(t) = self.thread() {
            for e in m.record { if let Err(err) = t.append(e) { tracing::warn!("chat history: {err}"); } }
        }
        m.push
    }

    /// The user picked answers on the card `id`: what to tell the brain and the pane.
    pub fn answer(&mut self, id: &str, chosen: &[Vec<String>]) -> Result<(BrainCommand, Vec<Value>), String> {
        let (command, card, asked, said) = self.turn.choose(id, chosen).ok_or("that question is no longer waiting, or the answer is not one of its choices")?;
        self.origin = Origin::Typed;
        self.relayed = 0;
        if let Ok(t) = self.thread() {
            let brain = self.live.as_ref().map_or_else(String::new, |l| l.name.clone());
            let _ = t.append(Entry::Assistant { text: asked, brain });
            let _ = t.append(Entry::User { text: said.clone() });
            self.store.set_status(&t, Status::Working);
        }
        self.trace.answered(&said);
        self.trace.waiting(false);
        Ok((command, vec![card]))
    }

    pub fn report_turn(&self) -> bool { self.origin == Origin::Report }

    pub fn origin(&self) -> Origin { self.origin }

    /// The message just sent was dictated.
    pub fn spoken(&mut self) { self.origin = Origin::Spoken; }

    pub fn act_waiting(&self) -> bool { self.pending_act.is_some() }

    pub fn tool_reply(&mut self, id: ToolCallId, reply: ToolReply) {
        self.trace.tool_ended(&id, reply.ok, &reply.text);
        self.command(BrainCommand::ToolReply { id, reply });
    }

    /// The reply of a `look`: ends its step, recorded as ok or not. Returns the pane events; the
    /// brain still needs [`Chat::tool_reply`].
    pub fn looked(&mut self, call: &ToolCallId, reply: &ToolReply) -> Vec<Value> {
        let id = look_call(call);
        // The turn may have ended while the pane was being read.
        if !self.turn.tools.iter().any(|t| t.call == id) { return vec![]; }
        let summary = if reply.ok { String::new() } else { brain::one_line(&reply.text, 160) };
        let m = self.turn.map(BrainEvent::ToolResult { id, ok: reply.ok, summary }, "", 0);
        if let Ok(t) = self.thread() {
            for e in m.record { if let Err(err) = t.append(e) { tracing::warn!("chat history: {err}"); } }
        }
        m.push
    }

    /// One list runs at a time, so messages to an agent arrive in order.
    pub fn acting(&self) -> bool { self.acting }
    pub fn act_stopped(&self) -> bool { self.act_stopped }
    pub fn stop_act(&mut self) { self.act_stopped = true; }
    /// Returns the thread's generation: a run that ends in another one records nothing.
    pub fn start_act(&mut self) -> u64 { (self.acting, self.act_stopped) = (true, false); self.generation }
    pub fn finish_act(&mut self, generation: u64) -> bool { self.acting = false; self.generation == generation }
    /// The run ends without finishing: nothing is running any more.
    pub fn drop_act_run(&mut self) { self.acting = false; }

    /// Holds an `act` until the user answers. Returns the card to show.
    pub fn ask_act(&mut self, call: ToolCallId, list: orchestrator::Call, said: String, detail: String) -> Value {
        self.acts += 1;
        let card = format!("act-{}", self.acts);
        let entry = Turn::approval(&card, "act", &detail, "pending");
        self.turn.approvals.insert(card.clone(), ("act".into(), detail));
        self.pending_act = Some(PendingAct { card, call, list, said });
        self.trace.waiting(true);
        if let Ok(t) = self.thread() { self.store.set_status(&t, Status::Waiting); }
        entry
    }

    /// The user answered the card `id`: the held call, and the card as answered.
    pub fn answer_act(&mut self, id: &str, decision: Decision) -> Option<(PendingAct, Value)> {
        if self.pending_act.as_ref()?.card != id { return None; }
        let pending = self.pending_act.take()?;
        let (pane, entry) = self.turn.answer(id, decision)?;
        self.trace.waiting(false);
        if let Ok(t) = self.thread() {
            let _ = t.append(entry);
            self.store.set_status(&t, Status::Working);
        }
        Some((pending, pane))
    }

    /// The held call, when the turn is being stopped: it is answered with a no.
    pub fn drop_act(&mut self) -> Option<(PendingAct, Value)> {
        let card = self.pending_act.as_ref()?.card.clone();
        self.answer_act(&card, Decision::Denied)
    }

    /// Records what an `act` did: its muted line, and Undo when it can be taken back.
    pub fn acted(&mut self, outcome: orchestrator::Outcome) -> Vec<Value> {
        let orchestrator::Outcome { ok, line, detail, undo: reverses, .. } = outcome;
        if line.is_empty() { return vec![]; }
        self.acts += 1;
        // The thread keeps the id, and the count starts again with the app: the time keeps a
        // saved line's Undo from naming a newer one.
        let id = format!("act-{}-{}", crate::model::now_ms(), self.acts);
        if !reverses.is_empty() { self.undo = Some((self.current().slug.clone(), self.thread_id.clone(), id.clone(), line.clone(), reverses)); }
        self.add(Entry::Act { id, line, failed: !ok, detail }).unwrap_or_default()
    }

    /// The last act's line and what takes it back. Undo works once.
    pub fn take_undo(&mut self) -> Option<(String, Vec<Reverse>)> {
        self.offers_undo()?;
        self.undo.take().map(|(_, _, _, line, reverses)| (line, reverses))
    }

    /// Notes for the next message that the user took the act with this `line` back, all but `kept`.
    pub fn undid(&mut self, line: &str, kept: &[String]) {
        let kept = if kept.is_empty() { String::new() } else { format!(" Not undone: {}.", kept.join("; ")) };
        self.undone += &format!("(The user pressed Undo on this change of yours, so it no longer holds: {line}.{kept})\n\n");
    }

    /// The id of the act line that offers Undo, when its thread is the one shown.
    fn offers_undo(&self) -> Option<&str> {
        let (slug, thread, id, ..) = self.undo.as_ref()?;
        (*slug == self.current().slug && *thread == self.thread_id).then_some(id.as_str())
    }

    /// A helper's card. It goes to the thread of the space the helper runs in, which is where
    /// its reports are read: after a `go`, not the thread the turn runs in.
    pub fn add_helper(&mut self, entry: Entry) -> Result<Vec<Value>, String> {
        if let Entry::Helper { pane, .. } = &entry {
            let home = match self.there() {
                Some(_) => (self.going.clone().unwrap_or_else(|| self.current().clone()), ThreadId::main()),
                None => (self.current().clone(), self.thread_id.clone()),
            };
            self.homes.insert(pane.clone(), home);
        }
        let Some(there) = self.there() else { return self.add(entry) };
        self.note_started(&entry);
        there.append(entry).map_err(|e| format!("could not save to the chat thread: {e}"))?;
        Ok(vec![])
    }

    /// A line about the helper in `pane`, added to the thread that started it, whichever thread is
    /// shown. A helper the chat did not start has no such thread: its line goes to the shown one.
    pub fn add_for_helper(&mut self, pane: &str, entry: Entry) -> Result<Vec<Value>, String> {
        let shown = (&self.current().slug, &self.thread_id);
        let home = self.home(pane).filter(|(project, id)| (&project.slug, id) != shown);
        let Some((project, id)) = home else { return self.add(entry) };
        self.store.open(&project, &id).and_then(|t| t.append(entry)).map_err(|e| format!("could not save to the chat thread: {e}"))?;
        Ok(vec![])
    }

    /// The thread the helper in `pane` was started from. After a restart only the cards say:
    /// the newest one for this pane among the spaces' own threads.
    fn home(&self, pane: &str) -> Option<(Project, ThreadId)> {
        if let Some(home) = self.homes.get(pane) { return Some(home.clone()); }
        let projects = self.spaces.iter().map(|(p, _)| p.clone()).chain([Project::general()]);
        projects.map(|p| (p, ThreadId::main())).chain([(self.current().clone(), self.thread_id.clone())])
            .filter_map(|(project, id)| {
                let entries = self.store.open(&project, &id).ok()?.entries();
                let card = entries.iter().rev().find(|e| matches!(&e.entry, Entry::Helper { pane: p, .. } if p == pane))?;
                Some((card.ts, (project, id)))
            })
            .max_by_key(|(ts, _)| *ts).map(|(_, home)| home)
    }

    /// The check a helper reported: the proof its next report carries.
    pub fn note_check(&mut self, pane: &str, check: Check) { self.checks.insert(pane.to_owned(), check); }

    pub fn check_of(&mut self, pane: &str) -> Option<Check> { self.checks.remove(pane) }

    /// Whether the helper in `pane` was started with no first message.
    fn untasked(&self, pane: &str) -> bool {
        self.thread().ok().into_iter().chain(self.there()).flat_map(|t| t.entries())
            .any(|e| matches!(e.entry, Entry::Helper { pane: p, task, .. } if p == pane && task.is_empty()))
    }

    /// Whether `need` at `turn` of the helper in `pane` is news. A CLI's "waiting for you" after
    /// a finished turn is not, nor from a helper that has been given nothing to do.
    pub fn news(&mut self, pane: &str, turn: u64, need: Need) -> bool {
        if turn == 0 && matches!(need, Need::Nothing | Need::Answer) && self.untasked(pane) { return false; }
        let old = self.reported.insert(pane.to_owned(), (turn, need));
        !old.is_some_and(|(t, n)| t == turn && (n == need || (n == Need::Nothing && need == Need::Answer)))
    }

    /// A helper finished, asks or failed. The line shows at once, without a model call. One that
    /// needs the user also goes to a brain that is running and idle, which may only answer; else
    /// it waits for the next message. A helper in the space the turn went to is reported there.
    pub fn report(&mut self, report: HelperReport) -> (Option<BrainCommand>, Vec<Value>) {
        let line = report.line();
        let there = self.there().filter(|t| helpers_of(t).any(|(pane, _)| pane == report.pane));
        let mut events = match there {
            Some(t) => { if let Err(e) = t.append(Entry::Report { line: line.clone() }) { tracing::warn!("chat history: {e}"); } vec![] }
            None => self.add(Entry::Report { line: line.clone() }).unwrap_or_default(),
        };
        let need = format!("{:?}", report.need).to_lowercase();
        // Folding ends the process: a turn started on it now would never end.
        let folding = self.compacting() || self.overflow == Overflow::Folding;
        if !report.needs_user() || self.running || self.relaying() || folding || self.going.is_some() || self.live.is_none() {
            // A report during a turn is a span of it.
            self.trace.report(&self.trace_thread(), &need, &line);
            self.reports.push(report);
            return (None, events);
        }
        self.running = true;
        self.failed = false;
        self.origin = Origin::Report;
        self.sent = Sent::Report(report.message());
        self.trace.begin(&self.trace_thread(), "report", &report.message());
        self.trace.report(&self.trace_thread(), &need, &line);
        self.ask = line;
        self.outcome.clear();
        events.push(push("turn", json!({ "running": true })));
        (Some(BrainCommand::SendUser(report.message().into())), events)
    }

    pub fn command(&self, command: BrainCommand) {
        if let Some(l) = &self.live { l.brain.send(command); }
    }

    /// One event of the running brain, if it belongs to the current process.
    pub fn on_event(&mut self, generation: u64, event: BrainEvent, now: u64) -> Option<Mapped> {
        if generation != self.generation { return None; }
        if let BrainEvent::Applied { effort } = event {
            self.live.as_mut()?.effort = Some(effort);
            return Some(Mapped { state: true, ..Mapped::default() });
        }
        if self.relaying() { return Some(self.on_relay(event)); }
        let live = self.live.as_ref()?;
        match &event {
            BrainEvent::ModelCall(usage) => self.trace.model_call(usage),
            // An `ask` is time waiting for the user, which `trace_wait` records.
            BrainEvent::Tool { id, tool: tool @ (Tool::Look | Tool::Act), args } => self.trace.tool_started(id, *tool, args),
            _ => {}
        }
        // A reply streams many pieces: none of them is stored, so none of them reads the disk.
        let piece = matches!(event, BrainEvent::TextDelta(_) | BrainEvent::ReasoningDelta(_) | BrainEvent::Progress { .. } | BrainEvent::Plan(_));
        let lost = event == BrainEvent::SessionLost;
        let mut m = self.turn.map(event, &live.name, now);
        if let Some(command) = m.decline.take() { live.brain.send(command); }
        if piece { return Some(m); }
        if let Some(q) = &self.turn.question { self.trace.asked(&q.questions); }
        self.trace.waiting(self.turn.question.is_some() || !self.turn.approvals.is_empty());
        let live = self.live.as_ref()?;
        if let Some((_, Fix::Compact)) = &m.problem {
            if self.overflow == Overflow::Retried {
                self.overflow = Overflow::None;
                m.problem = Some(("The thread is still too long for the model's context window after folding it. Send a shorter message, pick a model with a larger window, or start over.".into(), Fix::StartOver));
            } else {
                // No toast: once the turn ends the older turns are folded and the message goes again.
                self.overflow = Overflow::Folding;
                m.problem = None;
            }
        }
        if let Ok(t) = self.thread() {
            for e in &m.record {
                if let Err(err) = t.append(e.clone()) { m.problem.get_or_insert((format!("Could not save the chat history: {err}"), Fix::None)); }
            }
            if let Some(s) = &m.session { let _ = t.set_session(&live.program, s); }
            if lost && let Err(err) = t.forget_session(&live.program) { m.problem = Some((format!("Could not forget the lost session: {err}"), Fix::None)); }
            let status = if m.problem.is_some() { self.failed = true; Some(Status::Failed) }
                else if m.done.is_some() { Some(if self.failed { Status::Failed } else { Status::Idle }) }
                else if !self.turn.approvals.is_empty() || self.turn.question.is_some() { Some(Status::Waiting) }
                else if m.push.iter().any(|p| p["name"] == "entry") { Some(if self.failed { Status::Failed } else { Status::Working }) }
                else { None };
            if let Some(s) = status { self.store.set_status(&t, s); }
        }
        for e in &m.record {
            if let Entry::Assistant { text, .. } = e {
                self.outcome = brain::one_line(text, 160);
                self.trace.said(text);
            }
        }
        if let Some((message, _)) = &m.problem {
            self.outcome = format!("failed: {}", brain::one_line(message, 120));
            self.trace.problem(message);
        }
        if m.done.is_some() && !self.failed && !self.report_turn() && self.overflow != Overflow::Folding {
            // A turn that only changed the canvas says nothing.
            m.alert = Some(Alert::Finished(if self.outcome.is_empty() { "Done.".into() } else { self.outcome.clone() }));
        }
        if let Some(u) = m.done {
            // The turn ended under a card nobody answered (the CLI gave up): nothing ran.
            self.pending_act = None;
            // A turn that goes again after a fold is as careful the second time. A report's retry
            // sets its own.
            if self.overflow != Overflow::Folding || self.origin == Origin::Report { self.origin = Origin::Typed; }
            self.running = false;
            self.usage = Some(u);
            self.trace.finish(Some(&u));
            let outcome = if self.outcome.is_empty() { "no reply".to_owned() } else { self.outcome.clone() };
            // A turn that ended for length is written once, when its second try ends.
            if self.overflow != Overflow::Folding {
                m.journal = Some(JournalLine { project: self.current().slug.clone(), brain: live.name.clone(), ask: self.ask.clone(), outcome });
            }
        }
        Some(m)
    }
}

// ---- what the pane is told --------------------------------------------------------------

/// The brain as the person reads it: an agent's own name, else the profile name.
pub fn brain_label(name: &str, profiles: &Profiles) -> String {
    match profiles.get(name) {
        Profile::Cli(cli) if name == cli.program.0 => programs::saved_program(&cli.program)["name"].as_str().unwrap_or(name).to_owned(),
        Profile::Cli(_) | Profile::Api(_) => name.to_owned(),
    }
}

/// How a brain is reached: an agent's CLI, or a model endpoint the person wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainKind {
    Cli,
    Api { model: String, local: bool },
}

/// A brain as the header and the brain picker draw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrainInfo {
    pub name: String,
    pub label: String,
    /// The agent's icon path and whether it takes the text color; an API brain has none.
    pub icon: Option<(String, bool)>,
    pub kind: BrainKind,
}

fn brain_info(name: &str, profiles: &Profiles) -> BrainInfo {
    let (icon, kind) = match profiles.get(name) {
        Profile::Cli(cli) => {
            let saved = programs::saved_program(&cli.program);
            (saved["icon"].as_str().map(|i| (i.to_owned(), saved["tint"].as_bool().unwrap_or(true))), BrainKind::Cli)
        }
        Profile::Api(api) => (None, BrainKind::Api { local: api.is_local(), model: api.model }),
    };
    BrainInfo { name: name.to_owned(), label: brain_label(name, profiles), icon, kind }
}

/// A project's thread as the project picker lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadRow {
    pub slug: ProjectSlug,
    pub id: ThreadId,
    pub name: String,
    pub status: Status,
}

/// Everything the header and composer show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatState {
    pub brain: Option<BrainInfo>,
    pub brains: Vec<BrainInfo>,
    /// The picked model and effort; empty is the CLI's default.
    pub model: String,
    /// Every brain on offer with its models.
    pub model_groups: Vec<ModelGroup>,
    pub effort: String,
    /// The effort the running process said it runs at. Only shown.
    pub applied_effort: Option<String>,
    pub efforts: Vec<String>,
    /// What the menu says beside an effort, by its name.
    pub effort_notes: BTreeMap<String, Note>,
    pub project: ThreadRow,
    pub threads: Vec<ThreadRow>,
    pub follow: bool,
    pub running: bool,
    /// A message sent during a turn steers it.
    pub steer: bool,
    /// What the last turn used.
    pub usage: Option<TokenUsage>,
    /// The id of the act line that offers Undo.
    pub undo: Option<String>,
    /// The thread's folder: a reply's file names open from inside it.
    pub folder: Option<PathBuf>,
}

impl Chat {
    /// Everything the header and composer show.
    pub fn state(&self, profiles: &Profiles, person: &Person) -> ChatState {
        let resolved = self.resolve(profiles, person).ok();
        let efforts = resolved.as_ref().map(|r| self.efforts(r)).unwrap_or_default();
        let effort_notes = resolved.as_ref().filter(|r| r.api.is_none()).and_then(|r| programs::headless(&r.program)).map(|h| h.effort_notes).unwrap_or_default();
        let mut threads: Vec<(Project, String)> = vec![(Project::general(), "General".into())];
        for (p, name) in &self.spaces {
            if !threads.iter().any(|(t, _)| t.slug == p.slug) { threads.push((p.clone(), name.clone())); }
        }
        let row = |project: &Project, id: ThreadId, name: String| {
            let status = self.store.open(project, &id).map(|t| self.store.status(&t)).unwrap_or_default();
            ThreadRow { slug: project.slug.clone(), id, name, status }
        };
        let name_of = |slug: &ProjectSlug| threads.iter().find(|(p, _)| p.slug == *slug).map(|(_, name)| name.clone());
        let here = row(self.current(), self.thread_id.clone(), name_of(&self.current().slug).unwrap_or_else(|| "General".into()));
        // Each project's own thread, then every other saved one, the latest used first: New
        // thread's, and those of spaces that are closed.
        let mut saved: Vec<(u64, Thread)> = self.store.threads().into_iter()
            .filter(|t| t.id != ThreadId::main() || name_of(&t.project).is_none())
            .map(|t| (t.meta().updated, t)).collect();
        saved.sort_by(|a, b| b.0.cmp(&a.0));
        let mut rows: Vec<ThreadRow> = threads.iter().map(|(p, name)| row(p, ThreadId::main(), name.clone())).collect();
        rows.extend(saved.into_iter().filter_map(|(_, t)| {
            let project = Project { slug: t.project.clone(), folder: t.meta().folder };
            let name = name_of(&t.project).or_else(|| Some(project.folder.as_ref()?.file_name()?.to_string_lossy().into_owned()))
                .unwrap_or_else(|| t.project.to_string());
            let name = if t.id == ThreadId::main() { name } else { format!("{name}: {}", t.title()?) };
            Some(row(&project, t.id, name))
        }));
        ChatState {
            brain: resolved.as_ref().map(|r| brain_info(&r.name, profiles)),
            brains: self.offered(profiles, person).iter().map(|n| brain_info(n, profiles)).collect(),
            model: resolved.as_ref().map_or_else(String::new, |r| r.model.clone()),
            model_groups: self.model_groups(profiles, person),
            effort: resolved.as_ref().map_or_else(String::new, |r| r.effort.clone()),
            applied_effort: resolved.as_ref().and_then(|r| self.applied_effort(r)),
            efforts,
            effort_notes,
            project: here,
            threads: rows,
            follow: self.follow,
            running: self.running,
            steer: true,
            usage: self.usage,
            undo: self.offers_undo().map(str::to_owned),
            folder: self.current().folder.clone(),
        }
    }

    fn models_of(&self, brain: &str) -> &[ModelInfo] {
        self.listing.as_ref().and_then(|l| l.found.get(brain)).map(|f| f.models.as_slice()).unwrap_or_default()
    }

    /// The model menu's groups: the brains on offer that have been looked into.
    fn model_groups(&self, profiles: &Profiles, person: &Person) -> Vec<ModelGroup> {
        let Some(listing) = &self.listing else { return vec![] };
        self.offered(profiles, person).iter()
            .filter_map(|name| {
                let mut group = catalog::group(name, profiles, listing.found.get(name)?);
                catalog::put_last(&mut group.models, &person.brain_models_last);
                Some(group)
            })
            .collect()
    }

    /// The effort names to offer: the agent's list, else what the chosen model accepts.
    fn efforts(&self, r: &Resolved) -> Vec<String> {
        if let Some(model) = self.model_of(r) { return model.efforts.clone(); }
        programs::headless(&r.program).map(|h| h.efforts).unwrap_or_default()
    }

    /// What the brain in use can be shown besides text. Codex has no document input, and only
    /// OpenAI's own API is known to take a PDF in chat completions.
    pub fn accepts(&self, profiles: &Profiles, person: &Person) -> Result<Accepts, String> {
        let r = self.resolve(profiles, person)?;
        let images = self.model_of(&r).is_none_or(|m| !m.text_only);
        let pdf = match &r.api {
            Some(api) => api.wire() == ApiWire::Anthropic || api.host() == "api.openai.com",
            None => programs::headless(&r.program).is_some_and(|h| h.format == EventFormat::ClaudeStreamJson),
        };
        Ok(Accepts { images, pdf })
    }

    /// A question card waits for an answer, which takes text only.
    pub fn question_waiting(&self) -> bool { self.turn.question.is_some() }

    /// The listed model `r` runs, once the listing has it.
    fn model_of(&self, r: &Resolved) -> Option<&ModelInfo> {
        let models = self.models_of(&r.name);
        models.iter().find(|m| m.id == r.model).or_else(|| models.iter().find(|m| r.model.is_empty() && m.is_default))
    }

    /// The thread's transcript, plus approvals still waiting for an answer.
    pub fn history(&self) -> Value {
        let stored = self.thread().map(|t| t.entries()).unwrap_or_default();
        let mut entries: Vec<Value> = stored.iter().enumerate().map(|(i, e)| entry_json(&e.entry, i)).collect();
        entries.extend(self.turn.question.as_ref().map(|q| question_card(&q.id, &q.questions, None)["args"]["entry"].clone()));
        entries.extend(self.turn.approvals.iter().map(|(id, (tool, detail))| json!({ "kind": "approval", "id": id, "tool": tool, "detail": detail, "state": "pending" })));
        push("history", json!({ "entries": entries }))
    }

    /// The person answered an approval: the command for the brain and the updated entry for the pane.
    pub fn approve(&mut self, id: &str, decision: Decision) -> Result<(BrainCommand, Value), String> {
        let (pane, entry) = self.turn.answer(id, decision).ok_or("that approval is no longer waiting")?;
        self.trace.waiting(!self.turn.approvals.is_empty() || self.turn.question.is_some());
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
        if r.api.is_some() { return Err(format!("{} is an API brain: it has no terminal session to resume", r.name)); }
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
    fn tools_that_run_side_by_side_keep_their_own_results() {
        let mut turn = Turn::default();
        let id = |s: &str| CallId(s.into());
        for (call, name) in [("a", "Read"), ("b", "Bash")] { turn.map(BrainEvent::ToolCall { id: id(call), name: name.into(), summary: name.into() }, "claude", 0); }
        let first = turn.map(BrainEvent::ToolResult { id: id("a"), ok: true, summary: "text".into() }, "claude", 0);
        assert_eq!(first.record, [Entry::Tool { name: "Read".into(), summary: "text".into(), ok: Some(true) }]);
        assert_eq!(first.push[0]["args"]["entry"]["id"], "tool-1");
        // The one that never answered is still recorded when the turn ends.
        let end = turn.map(BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, "claude", 0);
        assert_eq!(end.record, [Entry::Tool { name: "Bash".into(), summary: "Bash".into(), ok: None }]);
    }

    #[test]
    fn pressed_answers_are_only_the_offered_ones() {
        let choice = |label: &str| brain::Choice { label: label.into(), description: String::new() };
        let question = |id: &str, multi| Question { id: id.into(), text: id.into(), options: vec![choice("Blue"), choice("Red")], multi };
        let mut turn = Turn::default();
        turn.map(BrainEvent::Question { id: ApprovalId("7".into()), questions: vec![question("one", false), question("many", true)] }, "claude", 0);
        let picks = |a: &[&[&str]]| a.iter().map(|p| p.iter().map(|s| (*s).to_owned()).collect()).collect::<Vec<Vec<String>>>();
        for bad in [picks(&[&["Blue"]]), picks(&[&["Blue"], &[]]), picks(&[&["Blue", "Red"], &["Red"]]), picks(&[&["Green"], &["Red"]])] {
            assert!(turn.choose("7", &bad).is_none(), "{bad:?}");
        }
        assert!(turn.choose("8", &picks(&[&["Blue"], &["Red"]])).is_none());
        let (command, card, _, said) = turn.choose("7", &picks(&[&["Blue"], &["Blue", "Red"]])).unwrap();
        let answers = [("one".to_owned(), picks(&[&["Blue"]]).remove(0)), ("many".to_owned(), picks(&[&["Blue", "Red"]]).remove(0))].into();
        assert_eq!(command, BrainCommand::Answer { id: ApprovalId("7".into()), answers });
        assert_eq!((said.as_str(), card["args"]["entry"]["answers"].clone()), ("Blue\nBlue, Red", json!([["Blue"], ["Blue", "Red"]])));
        assert!(turn.choose("7", &picks(&[&["Blue"], &["Red"]])).is_none(), "once");
    }

    #[test]
    fn the_next_message_answers_an_open_question_once() {
        let mut turn = Turn::default();
        let question = |id: &str| Question { id: id.into(), text: "Which color?".into(), options: vec![brain::Choice { label: "Blue".into(), description: "calm".into() }], multi: false };
        let m = turn.map(BrainEvent::Question { id: ApprovalId("7".into()), questions: vec![question("q1"), question("q2")] }, "codex", 0);
        assert_eq!(m.push[0]["args"]["entry"]["questions"][1]["options"], json!([{"label": "Blue", "description": "calm"}]));
        let answers = [("q1".to_owned(), vec!["Blue".to_owned()]), ("q2".to_owned(), vec!["Blue".to_owned()])].into();
        assert_eq!(turn.answer_question("Blue").map(|a| a.0), Some(BrainCommand::Answer { id: ApprovalId("7".into()), answers }));
        assert_eq!(turn.answer_question("Blue"), None);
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
        assert!(chat.pick_project(Some(a.slug.as_str()), None).unwrap());
        assert!(!chat.set_spaces(spaces.clone(), b.clone()));
        assert_eq!(chat.current(), &a);
        assert!(chat.pick_project(Some("nope-00000000"), None).is_err());
        // Following again returns to the active space; another thread of the same project is its own thread.
        assert!(chat.pick_project(None, None).unwrap());
        assert_eq!(chat.current(), &b);
        let main = chat.thread_id.clone();
        chat.extra_thread();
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
        assert_eq!(brain_list(&none, &person, &commands, &have), ["claude", "openai"]);
        assert_eq!(brain_list(&none, &person, &commands, &[]), ["openai"]);
        let (commands, both) = installed(&["claude", "codex"]);
        assert_eq!(brain_list(&none, &person, &commands, &both), ["claude", "codex", "openai"]);
        // A profile counts when its agent is installed; one naming an agent with no headless entry never does.
        let custom = profiles("[brains.fast]\nprogram = \"claude\"\nmodel = \"sonnet\"\n[brains.pi]\n");
        assert_eq!(brain_list(&custom, &person, &commands, &have), ["claude", "fast", "openai"]);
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
        let generation = chat.attach(process, "claude".into(), ProgramKey("claude".into()), String::new());
        let (_, shown) = chat.send("hi", "claude", Scene::default());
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

    fn turn_with_reply(chat: &mut Chat, generation: u64, ask: &str, reply: &str, usage: TokenUsage) -> Mapped {
        chat.send(ask, "claude", Scene::default());
        chat.on_event(generation, BrainEvent::Text(reply.into()), 0).unwrap();
        chat.on_event(generation, BrainEvent::TurnDone { usage, cost: None }, 0).unwrap()
    }

    #[test]
    fn a_helper_line_goes_to_the_thread_that_started_it() {
        let (mut chat, dir) = chat("helper-home");
        let (old, new) = (space("/work/old"), space("/work/new"));
        let spaces = || vec![(old.clone(), "old".to_owned()), (new.clone(), "new".to_owned())];
        chat.set_spaces(spaces(), old.clone());
        // Started from an extra thread of the old space, which no other list names.
        chat.extra_thread();
        let extra = chat.thread_id.clone();
        chat.add_helper(Entry::Helper { pane: "t9".into(), name: "fix".into(), task: "go".into() }).unwrap();
        chat.set_spaces(spaces(), new.clone());
        let line = || Entry::Unverified { helper: "fix".into() };
        assert!(chat.add_for_helper("t9", line()).unwrap().is_empty(), "nothing to draw in the shown thread");
        let count = |chat: &Chat, p: &Project, id: &ThreadId| chat.store.open(p, id).unwrap().entries().len();
        assert_eq!((count(&chat, &old, &extra), count(&chat, &new, &ThreadId::main())), (2, 0));
        // After a restart the card in the space's own thread says where.
        chat.add_helper(Entry::Helper { pane: "t8".into(), name: "look".into(), task: String::new() }).unwrap();
        chat.homes.clear();
        chat.set_spaces(spaces(), old.clone());
        chat.add_for_helper("t8", line()).unwrap();
        assert_eq!(count(&chat, &new, &ThreadId::main()), 2);
        // A helper with no card is reported where the person is.
        assert_eq!(chat.add_for_helper("t1", line()).unwrap().len(), 1);
        std::fs::remove_dir_all(dir).ok();
    }

    fn did(line: &str, undo: Vec<Reverse>) -> orchestrator::Outcome { orchestrator::Outcome { ok: true, line: line.into(), undo, ..Default::default() } }

    #[cfg(unix)]
    fn live_chat(name: &str) -> (Chat, PathBuf, u64) {
        let (mut chat, dir) = chat(name);
        let (process, _events) = brain::spawn(&["sh".into(), "-c".into(), "sleep 5".into()], std::path::Path::new("."), &[], Box::new(Claude::default())).unwrap();
        let generation = chat.attach(process, "claude".into(), ProgramKey("claude".into()), String::new());
        (chat, dir, generation)
    }

    /// A session the CLI cannot resume is not passed to it again.
    #[cfg(unix)]
    #[test]
    fn a_lost_session_is_forgotten() {
        let (mut chat, dir, generation) = live_chat("lost");
        chat.send("hi", "claude", Scene::default());
        let claude = ProgramKey("claude".into());
        chat.thread().unwrap().set_session(&claude, &SessionId("old".into())).unwrap();
        let shown = chat.on_event(generation, BrainEvent::SessionLost, 0).unwrap();
        assert!(matches!(shown.problem, Some((_, Fix::Retry))));
        assert_eq!(chat.thread().unwrap().session(&claude), None);
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    /// A turn that ends yields one journal line: the first ask of the turn (steering does not
    /// replace it), the last reply cut to a line, and a failure as the outcome.
    #[cfg(unix)]
    #[test]
    fn a_finished_turn_yields_a_journal_line() {
        let (mut chat, dir, generation) = live_chat("journal");
        chat.send("fix the login page", "claude", Scene::default());
        chat.send("and the tests", "claude", Scene::default());
        chat.on_event(generation, BrainEvent::Text("Done.\nSecond line.".into()), 0).unwrap();
        let mid = chat.on_event(generation, BrainEvent::ToolCall { id: CallId("c1".into()), name: "Bash".into(), summary: "ls".into() }, 0).unwrap();
        assert!(mid.journal.is_none(), "only the end of a turn journals");
        let m = chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        assert_eq!(m.journal, Some(JournalLine { project: ProjectSlug::general(), brain: "claude".into(), ask: "fix the login page".into(), outcome: "Done.".into() }));
        chat.send("again", "claude", Scene::default());
        chat.on_event(generation, BrainEvent::Error { message: "boom".into(), fix: Fix::Retry }, 0).unwrap();
        let m = chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        let line = m.journal.unwrap();
        assert_eq!((line.ask.as_str(), line.outcome.as_str()), ("again", "failed: boom"));
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    /// A thread end, a new day or an unfinished tidy ask for one; it starts only between turns, once.
    #[test]
    fn a_tidy_starts_between_turns_one_at_a_time() {
        let (mut chat, dir) = chat("tidy");
        assert!(!chat.next_tidy(|| panic!("nothing asked for a tidy")));
        chat.note_send_day("2026-12-21");
        chat.note_send_day("2026-12-21");
        chat.running = true;
        assert!(!chat.next_tidy(|| panic!("never asked during a turn")), "queued while a turn runs");
        chat.running = false;
        assert!(chat.next_tidy(|| true), "the queued tidy starts when the turn ends");
        // One at a time: a second request waits for the first to finish.
        chat.note_send_day("2026-12-22");
        assert!(!chat.next_tidy(|| panic!("one tidy at a time")));
        chat.tidy_finished();
        assert!(chat.next_tidy(|| true));
        chat.tidy_finished();
        // Not due (memory says so): the request is spent without a run.
        chat.note_send_day("2026-12-23");
        assert!(!chat.next_tidy(|| false) && !chat.next_tidy(|| panic!("asked once")));
        // A thread ending (here: moving to another project) asks for one, and tells memory.
        let (a, b) = (Project::folder(std::path::Path::new("/work/a")), Project::folder(std::path::Path::new("/work/b")));
        let spaces = vec![(a.clone(), "a".to_owned()), (b.clone(), "b".to_owned())];
        chat.set_spaces(spaces.clone(), a);
        chat.send("hello", "claude", Scene::default());
        chat.running = false;
        assert!(!chat.take_ended(), "an empty thread's leaving ended nothing");
        chat.set_spaces(spaces, b);
        assert!(chat.take_ended() && !chat.take_ended());
        assert!(chat.next_tidy(|| true));
        std::fs::remove_dir_all(dir).ok();
    }

    /// Past `compact_at` the older turns are folded (the last `keep_turns` stay), once; the next
    /// session starts from the summary and the kept turns.
    #[cfg(unix)]
    #[test]
    fn a_full_context_folds_older_turns_and_restarts_from_the_summary() {
        let (mut chat, dir, generation) = live_chat("compact");
        let person = Person { thread_keep_turns: 2, thread_compact_at: 0.7, ..Person::default() };
        let (low, high) = (TokenUsage { input: 100_000, window: 200_000, ..Default::default() }, TokenUsage { input: 150_000, window: 200_000, ..Default::default() });
        for n in 1..=4 { turn_with_reply(&mut chat, generation, &format!("q{n}"), &format!("a{n}"), low); }
        assert!(chat.start_compaction(low, &person).is_none(), "half full is not full enough");
        let job = chat.start_compaction(high, &person).unwrap();
        assert!(chat.compacting() && chat.start_compaction(high, &person).is_none(), "one at a time");
        let prompt = job.prompt();
        assert!(prompt.contains("(none yet)") && prompt.contains("User: q1") && prompt.contains("a2") && !prompt.contains("q3"), "{prompt}");
        chat.thread().unwrap().set_session(&ProgramKey("claude".into()), &SessionId("old".into())).unwrap();
        assert!(chat.finish_compaction(job, Ok("Fixed things 1 and 2.".into())).is_ok());
        let thread = chat.thread().unwrap();
        assert_eq!(thread.summary(), "Fixed things 1 and 2.");
        assert!(thread.session(&ProgramKey("claude".into())).is_none() && !chat.is_live(), "the next turn starts a new session");
        let context = resume_context(&thread, &thread.since_fold());
        assert!(context.contains("Fixed things 1 and 2.") && context.contains("User: q3") && context.contains("a4") && !context.contains("q2"), "{context}");
        assert!(chat.start_compaction(high, &person).is_none(), "nothing left to fold: both turns are kept");
        // A failed summary leaves the thread as it was and lets the next turn try again.
        let (mut chat2, dir2, g2) = live_chat("compact-fail");
        for n in 1..=3 { turn_with_reply(&mut chat2, g2, &format!("q{n}"), "a", low); }
        let job = chat2.start_compaction(high, &person).unwrap();
        assert!(chat2.finish_compaction(job, Err("offline".into())).is_err() && !chat2.compacting() && chat2.is_live());
        assert!(chat2.thread().unwrap().summary().is_empty());
        chat.shutdown();
        chat2.shutdown();
        std::fs::remove_dir_all(dir).ok();
        std::fs::remove_dir_all(dir2).ok();
    }

    /// A report that needs the user waits while older turns are folded: the fold ends the
    /// process, so a turn started on it would never end.
    #[cfg(unix)]
    #[test]
    fn a_report_during_folding_waits_for_the_next_message() {
        let (mut chat, dir, generation) = live_chat("fold-report");
        let person = Person { thread_keep_turns: 1, thread_compact_at: 0.7, ..Person::default() };
        let high = TokenUsage { input: 150_000, window: 200_000, ..Default::default() };
        for n in 1..=3 { turn_with_reply(&mut chat, generation, &format!("q{n}"), "a", high); }
        let job = chat.start_compaction(high, &person).unwrap();
        let (command, events) = chat.report(HelperReport { pane: "t9".into(), name: "h".into(), need: Need::Permission, proof: None, tail: String::new() });
        assert!(command.is_none() && !chat.running() && !events.is_empty(), "its line shows");
        chat.finish_compaction(job, Ok("Summary.".into())).unwrap();
        assert!(!chat.running());
        assert_eq!(chat.reports.len(), 1, "it goes with the next message");
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    /// Folding one project's thread leaves the others free, and its end resends only its own.
    #[cfg(unix)]
    #[test]
    fn folding_is_per_thread() {
        let (mut chat, dir, generation) = live_chat("fold-each");
        let person = Person { thread_keep_turns: 1, thread_compact_at: 0.7, ..Person::default() };
        let high = TokenUsage { input: 150_000, window: 200_000, ..Default::default() };
        let (a, b) = (space("/work/a"), space("/work/b"));
        for p in [&b, &a] {
            chat.set_spaces(vec![], p.clone());
            for n in 1..=3 { chat.send(&format!("q{n}"), "claude", Scene::default()); chat.running = false; }
        }
        chat.attach(brain::spawn(&["sh".into(), "-c".into(), "sleep 5".into()], std::path::Path::new("."), &[], Box::new(Claude::default())).unwrap().0, "claude".into(), ProgramKey("claude".into()), String::new());
        let first = chat.start_compaction(high, &person).unwrap();
        assert!(chat.compacting());
        chat.set_spaces(vec![], b.clone());
        assert!(!chat.compacting() && !chat.next_tidy(|| true), "free to talk, not to tidy");
        // B overflows while A is still being folded: A's end sends nothing of B's.
        chat.overflow = Overflow::Folding;
        let second = chat.overflow_fold(&person).unwrap().unwrap();
        assert!(chat.overflow_resend(&first).is_none() && chat.overflow_resend(&second).is_some());
        chat.finish_compaction(first, Ok("A.".into())).unwrap();
        assert!(chat.compacting(), "B is still being folded");
        chat.finish_compaction(second, Ok("B.".into())).unwrap();
        assert!(!chat.compacting());
        let _ = generation;
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn only_a_change_of_follow_space_moves_a_pinned_chat() {
        let (mut chat, dir) = chat("configure-follow");
        let (a, b) = (space("/work/a"), space("/work/b"));
        let spaces = || vec![(a.clone(), "a".to_owned()), (b.clone(), "b".to_owned())];
        chat.set_spaces(spaces(), a.clone());
        chat.pick_project(Some(b.slug.as_str()), None).unwrap();
        // Another setting's reload reads the same value.
        chat.configure_follow(true);
        assert!(!chat.set_spaces(spaces(), a.clone()));
        assert_eq!((chat.current(), chat.follow), (&b, false), "still pinned");
        chat.configure_follow(false);
        chat.set_spaces(spaces(), a.clone());
        // Turned on in the config: it waits for a running turn, then follows.
        chat.running = true;
        chat.configure_follow(true);
        assert!(!chat.set_spaces(spaces(), a.clone()));
        assert_eq!(chat.current(), &b);
        chat.running = false;
        assert!(chat.set_spaces(spaces(), a.clone()));
        assert_eq!(chat.current(), &a);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn an_act_lines_id_is_new_after_a_restart() {
        let id = |chat: &mut Chat| chat.acted(did("Opened a note", vec![Reverse::Go(None)]))[0]["args"]["entry"]["id"].clone();
        let (mut first, dir) = chat("ids");
        let before = id(&mut first);
        std::thread::sleep(std::time::Duration::from_millis(2));
        let mut again = Chat::new(Store::new(dir.clone()), true);
        let after = id(&mut again);
        assert_ne!(before, after);
        assert_eq!(again.state(&profiles(""), &Person::default()).undo.as_deref(), after.as_str());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn helpers_are_counted_across_threads_projects_and_restarts() {
        let (mut chat, dir) = chat("count");
        let helper = |pane: &str| Entry::Helper { pane: pane.into(), name: "h".into(), task: "go".into() };
        chat.set_spaces(vec![], space("/work/a"));
        chat.add_helper(helper("t1")).unwrap();
        chat.extra_thread();
        chat.add_helper(helper("t2")).unwrap();
        // A second run reads them from disk, then adds its own.
        let mut again = Chat::new(Store::new(dir.clone()), true);
        again.set_spaces(vec![], space("/work/b"));
        assert_eq!(again.started_helpers().len(), 2);
        again.add_helper(helper("t3")).unwrap();
        assert_eq!(again.started_helpers().iter().map(String::as_str).collect::<Vec<_>>(), ["t1", "t2", "t3"]);
        std::fs::remove_dir_all(dir).ok();
    }

    /// A long fold goes in parts, none cut, and only what was summarized is marked; turns too
    /// long for a fresh session to be shown are summarized rather than cut.
    #[cfg(unix)]
    #[test]
    fn a_long_fold_goes_in_parts_and_loses_no_turn() {
        let (mut chat, dir, generation) = live_chat("fold-parts");
        let person = Person { thread_keep_turns: 4, thread_compact_at: 0.7, ..Person::default() };
        let high = TokenUsage { input: 150_000, window: 200_000, ..Default::default() };
        let filler = "x".repeat(9_000);
        for n in 1..=12 { turn_with_reply(&mut chat, generation, &format!("q{n} {filler}"), "a", high); }
        let mut job = chat.start_compaction(high, &person);
        let mut seen = String::new();
        let mut parts = 0;
        while let Some(part) = job {
            let prompt = part.prompt();
            assert!(prompt.len() < FOLD_BYTES + 2_000);
            seen.push_str(&prompt);
            parts += 1;
            job = chat.finish_compaction(part, Ok("S.".into())).unwrap();
        }
        assert!(parts > 1 && !chat.compacting(), "{parts}");
        // Every turn is either in a summarizing prompt or shown to the next session.
        let context = resume_context(&chat.thread().unwrap(), &chat.thread().unwrap().since_fold());
        for n in 1..=12 { assert!(seen.contains(&format!("User: q{n} ")) != context.contains(&format!("User: q{n} ")), "q{n}"); }
        assert!(context.contains("User: q11 ") && !context.contains("User: q10 "), "four turns do not fit");
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_handoff_to_an_agent_that_takes_it_in_an_argument_fits_it() {
        let person = Person::default();
        let (mut chat, dir) = chat("argument");
        chat.listing = Some(Listing { installed: vec!["claude".into()], ..Default::default() });
        chat.brain = Some("claude".into());
        let thread = chat.thread().unwrap();
        for n in 0..3 { thread.append(Entry::User { text: format!("q{n} {}", "é".repeat(45_000)) }).unwrap(); }
        thread.set_last_brain("codex").unwrap();
        let Start::Cli(spec) = chat.spec(&profiles(""), &person, OpenWork::default()).unwrap() else { panic!("a CLI") };
        assert!(spec.instructions.len() <= ARGUMENT_BYTES && spec.instructions.contains("q2 "), "{}", spec.instructions.len());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn every_saved_thread_is_listed_and_can_be_opened_again() {
        let (person, none) = (Person::default(), profiles(""));
        let (mut chat, dir) = chat("saved");
        let a = space("/work/a");
        let spaces = || vec![(a.clone(), "a".to_owned())];
        chat.set_spaces(spaces(), a.clone());
        chat.extra_thread();
        chat.thread().unwrap().append(Entry::User { text: "fix the login".into() }).unwrap();
        let extra = chat.thread_id.clone();
        chat.extra_thread();
        // Its space is closed, and the chat is elsewhere.
        chat.set_spaces(vec![], Project::general());
        let row = chat.state(&none, &person).threads.into_iter().find(|t| t.id == extra).unwrap();
        assert_eq!((row.slug.clone(), row.name.as_str()), (a.slug.clone(), "a: fix the login"));
        assert!(chat.pick_project(Some(row.slug.as_str()), Some(row.id.as_str())).unwrap());
        assert_eq!((chat.current(), &chat.thread_id, &chat.state(&none, &person).project.id), (&a, &extra, &extra));
        assert!(chat.pick_project(Some(a.slug.as_str()), Some("../x")).is_err());
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_config_change_of_the_brain_or_model_restarts_it_but_a_menu_pick_stands() {
        let person = Person::default();
        let was = profiles("[brains.claude]\nprogram = \"claude\"\nmodel = \"opus\"\n");
        let now = profiles("[brains.claude]\nprogram = \"claude\"\nmodel = \"haiku\"\n");
        let (mut chat, dir, _) = live_chat("stale");
        chat.listing = Some(Listing { installed: vec!["claude".into(), "codex".into()], ..Default::default() });
        chat.started_as(chat.resolve(&was, &person).unwrap());
        chat.drop_stale(&was, &person);
        assert!(chat.is_live());
        // Not under a running turn.
        chat.running = true;
        chat.drop_stale(&now, &person);
        assert!(chat.is_live());
        chat.running = false;
        chat.drop_stale(&now, &person);
        assert!(!chat.is_live(), "the profile's model changed");
        // A model picked in the menu keeps its brain when the config names another.
        chat.keep_brain(&was, &person);
        chat.request(Switch::Model("sonnet".into()));
        let other = Person { brain_active: "codex".into(), ..Person::default() };
        let r = chat.resolve(&now, &other).unwrap();
        assert_eq!((r.name.as_str(), r.model.as_str()), ("claude", "sonnet"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_slow_brain_holds_up_no_other() {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let wait = std::sync::Mutex::new(wait);
        let jobs = [true, false].map(|slow| { let wait = &wait; move || {
            // Ends only once the quick one was handed over.
            if slow { wait.lock().unwrap().recv_timeout(std::time::Duration::from_secs(5)).expect("the quick one first"); }
            slow
        } });
        let mut order = vec![];
        side_by_side(jobs.into_iter(), |slow| { order.push(slow); let _ = go.send(()); });
        assert_eq!(order, [false, true]);
    }

    #[test]
    fn an_api_profile_is_offered_without_any_cli_and_resolves_to_its_endpoint() {
        let person = Person { brain_active: "local".into(), ..Person::default() };
        let all = profiles("[brains.local]\nkind = \"api\"\nbase_url = \"http://localhost:11434/v1\"\nmodel = \"qwen3\"\n");
        assert_eq!(brain_list(&all, &person, &BTreeMap::new(), &[]), ["local", "openai"]);
        let (mut chat, dir) = chat("api-resolve");
        chat.listing = Some(Listing::default());
        let r = chat.resolve(&all, &person).unwrap();
        assert_eq!((r.name.as_str(), r.model.as_str(), r.api.as_ref().map(|a| a.url())), ("local", "qwen3", Some("http://localhost:11434/v1/chat/completions".into())));
        // The pane's model pick wins, and the brain has no session to resume in a terminal.
        assert_eq!(chat.request(Switch::Model("other".into())), Requested::Applied);
        assert_eq!(chat.resolve(&all, &person).unwrap().api.unwrap().model, "other");
        assert!(chat.terminal(&all, &person).unwrap_err().contains("no terminal session"));
        assert_eq!(brain_info("local", &all).kind, BrainKind::Api { model: "qwen3".into(), local: true });
        std::fs::remove_dir_all(dir).ok();
    }

    /// What goes again after a fold is the whole message: the canvas a fresh session never saw,
    /// the report and Undo note that went along, and a report turn's limit to answering.
    #[cfg(unix)]
    #[test]
    fn a_retry_after_folding_is_the_whole_message_and_keeps_its_limits() {
        let (mut chat, dir, generation) = live_chat("retry-whole");
        let low = TokenUsage::default();
        let said = |command: BrainCommand| match command { BrainCommand::SendUser(prompt) => prompt.text, other => panic!("{other:?}") };
        let overflow = |chat: &mut Chat| {
            chat.on_event(generation, BrainEvent::Error { message: "too long".into(), fix: Fix::Compact }, 0).unwrap();
            chat.on_event(generation, BrainEvent::TurnDone { usage: low, cost: None }, 0).unwrap();
        };
        let report = |name: &str| HelperReport { pane: "t9".into(), name: name.into(), need: Need::Answer, proof: None, tail: String::new() };
        let scene = Scene::default();
        chat.reports.push(report("early"));
        chat.undid("opened a note", &[]);
        let (first, _) = chat.send("q1", "claude", scene.clone());
        chat.spoken();
        let first = said(first);
        overflow(&mut chat);
        assert_eq!(said(chat.resend(scene.clone()).0), first);
        assert_eq!(chat.origin(), Origin::Spoken, "the retry of a dictated message is dictated too");
        chat.on_event(generation, BrainEvent::TurnDone { usage: low, cost: None }, 0).unwrap();
        let (command, _) = chat.report(report("late"));
        let asked = said(command.unwrap());
        overflow(&mut chat);
        assert_eq!(said(chat.resend(scene).0), asked);
        assert!(chat.report_turn(), "the retry may only answer too");
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    /// A turn the model refused for length folds the older turns and goes again once; a second
    /// refusal is an error, and the message is not in the history twice.
    #[cfg(unix)]
    #[test]
    fn a_turn_too_long_for_the_model_folds_the_thread_and_retries_once() {
        let (mut chat, dir, generation) = live_chat("overflow");
        let person = Person { thread_keep_turns: 2, ..Person::default() };
        let low = TokenUsage { input: 1000, window: 200_000, ..Default::default() };
        for n in 1..=3 { turn_with_reply(&mut chat, generation, &format!("q{n}"), &format!("a{n}"), low); }
        assert!(chat.overflow_fold(&person).is_none(), "nothing overflowed yet");
        chat.send("q4", "claude", Scene::default());
        let too_long = chat.on_event(generation, BrainEvent::Error { message: "too long".into(), fix: Fix::Compact }, 0).unwrap();
        assert!(too_long.problem.is_none(), "no toast: the fold is next");
        chat.on_event(generation, BrainEvent::TurnDone { usage: low, cost: None }, 0).unwrap();
        let job = chat.overflow_fold(&person).unwrap().unwrap();
        assert!(matches!(chat.overflow_resend(&job), Some(Sent::User { texts, .. }) if texts == ["q4"]));
        chat.finish_compaction(job, Ok("Summary.".into())).unwrap();
        // The fold ended the old process; the glue starts a new one and sends the message again.
        let (process, _events) = brain::spawn(&["sh".into(), "-c".into(), "sleep 5".into()], std::path::Path::new("."), &[], Box::new(Claude::default())).unwrap();
        let generation = chat.attach(process, "claude".into(), ProgramKey("claude".into()), String::new());
        let (command, _) = chat.resend(Scene::default());
        let BrainCommand::SendUser(again) = command else { panic!("{command:?}") };
        assert!(again.text.starts_with("<canvas") && again.text.ends_with("\n\nq4"), "{}", again.text);
        let again = chat.on_event(generation, BrainEvent::Error { message: "too long".into(), fix: Fix::Compact }, 0).unwrap();
        let (message, fix) = again.problem.unwrap();
        assert!(message.contains("still too long") && fix == Fix::StartOver, "{message}");
        assert!(chat.overflow != Overflow::Folding);
        assert!(chat.start_over().is_err(), "not while the turn runs");
        chat.on_event(generation, BrainEvent::TurnDone { usage: low, cost: None }, 0).unwrap();
        // Starting over empties this thread and keeps what was said in another.
        chat.start_over().unwrap();
        let thread = chat.thread().unwrap();
        assert!(thread.entries().is_empty() && thread.summary().is_empty() && thread.meta().sessions.is_empty());
        assert!(chat.store.threads().iter().any(|t| t.entries().iter().any(|e| matches!(&e.entry, Entry::User { text } if text == "q4"))));
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    /// A second message sent during the turn that overflows goes again with the first: the brain
    /// gets each once and in order, and no summary holds either.
    #[cfg(unix)]
    #[test]
    fn an_overflowed_turn_sends_each_of_its_messages_again_once() {
        let (mut chat, dir, generation) = live_chat("overflow-steered");
        chat.listing = Some(Listing { installed: vec!["claude".into()], ..Default::default() });
        let person = Person { thread_keep_turns: 1, ..Person::default() };
        let low = TokenUsage { input: 1000, window: 200_000, ..Default::default() };
        for n in 1..=3 { turn_with_reply(&mut chat, generation, &format!("q{n}"), &format!("a{n}"), low); }
        chat.send("first ask", "claude", Scene::default());
        chat.on_event(generation, BrainEvent::Text("Looking.".into()), 0).unwrap();
        chat.send("second ask", "claude", Scene::default());
        chat.on_event(generation, BrainEvent::Error { message: "too long".into(), fix: Fix::Compact }, 0).unwrap();
        chat.on_event(generation, BrainEvent::TurnDone { usage: low, cost: None }, 0).unwrap();
        let job = chat.overflow_fold(&person).unwrap().unwrap();
        assert!(!job.prompt().contains("first ask") && !job.prompt().contains("second ask"), "{}", job.prompt());
        chat.finish_compaction(job, Ok("Summary.".into())).unwrap();
        // What the fresh session is started with names neither message.
        let Start::Cli(spec) = chat.spec(&profiles(""), &person, OpenWork::default()).unwrap() else { panic!("a CLI") };
        assert!(spec.instructions.contains("Looking.") && !spec.instructions.contains("first ask") && !spec.instructions.contains("second ask"), "{}", spec.instructions);
        let thread = chat.thread().unwrap();
        let api = profiles("[brains.local]\nkind = \"api\"\nbase_url = \"http://localhost/v1\"\nmodel = \"m\"\n");
        let api = chat.resolve(&api, &Person { brain_active: "local".into(), ..Person::default() }).unwrap().api.unwrap();
        let history = format!("{:?}", chat.api_spec("local".into(), api, &thread, None, false).history);
        assert!(!history.contains("first ask") && !history.contains("second ask"), "{history}");
        let (process, _events) = brain::spawn(&["sh".into(), "-c".into(), "sleep 5".into()], std::path::Path::new("."), &[], Box::new(Claude::default())).unwrap();
        chat.attach(process, "claude".into(), ProgramKey("claude".into()), String::new());
        let (command, _) = chat.resend(Scene::default());
        let BrainCommand::SendUser(again) = command else { panic!("{command:?}") };
        assert!(again.text.ends_with("\n\nfirst ask\n\nsecond ask") && again.text.matches("first ask").count() == 1 && again.text.matches("second ask").count() == 1, "{}", again.text);
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    /// Picking a model of another brain is one change: the brain and its model, with no effort kept.
    #[cfg(unix)]
    #[test]
    fn a_model_of_another_brain_is_picked_in_one_switch() {
        let person = Person::default();
        let all = profiles("[brains.local]\nkind = \"api\"\nbase_url = \"http://localhost:11434/v1\"\nmodel = \"qwen3\"\n");
        let (mut chat, dir, generation) = live_chat("choice");
        let have = installed(&["claude"]).1;
        chat.listing = Some(Listing { installed: have, ..Default::default() });
        assert_eq!(chat.choice("local".into(), None, &all, &person), Switch::Brain("local".into()));
        assert_eq!(chat.choice("claude".into(), Some("opus"), &all, &person), Switch::Model("opus".into()), "the brain in use keeps its effort");
        let pick = chat.choice("local".into(), Some("other"), &all, &person);
        assert_eq!(pick, Switch::Choice { brain: "local".into(), model: "other".into() });
        assert_eq!((pick.brain(), pick.target()), (Some("local"), "local"));
        // During a turn it waits, and applies as a whole.
        chat.send("go", "claude", Scene::default());
        assert_eq!(chat.request(pick.clone()), Requested::Queued);
        assert_eq!(chat.resolve(&all, &person).unwrap().name, "claude");
        chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        assert_eq!(chat.take_queued(), Some(pick));
        let r = chat.resolve(&all, &person).unwrap();
        assert_eq!((r.name.as_str(), r.model.as_str()), ("local", "other"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn model_groups_follow_what_was_found_and_a_stale_listing_is_dropped() {
        let person = Person::default();
        let none = profiles("");
        let (mut chat, dir) = chat("groups");
        assert_eq!(chat.state(&none, &person).model_groups, []);
        let first = chat.asks_listing();
        let second = chat.asks_listing();
        let found = BTreeMap::from([("claude".to_owned(), Found { access: catalog::Access::SignedOut, models: vec![] })]);
        assert!(!chat.listed(first, Listing::default()));
        assert!(chat.listed(second, Listing { installed: vec!["claude".into()], found }));
        let state = chat.state(&none, &person);
        assert_eq!(json!(state.model_groups), json!([{ "brain": "claude", "label": "Claude Code", "kind": "cli", "icon": "icons/claude.svg", "tint": true, "access": "signed_out", "models": [] }]));
        std::fs::remove_dir_all(dir).ok();
    }

    fn person_with(switch: BrainSwitch) -> Person { Person { brain_switch: switch, brain_fallback: vec!["codex".into()], ..Person::default() } }

    /// A limit, from a failed turn or a plan reading, leads where `[brain] switch` says.
    #[test]
    fn a_limit_leads_to_ask_auto_or_a_report_by_the_switch_setting() {
        let offered = vec!["claude".to_owned(), "codex".to_owned()];
        assert_eq!(plan_switch(&person_with(BrainSwitch::Ask), &offered, "claude"), SwitchPlan::Ask("codex".into()));
        assert_eq!(plan_switch(&person_with(BrainSwitch::Auto), &offered, "claude"), SwitchPlan::Auto("codex".into()));
        assert_eq!(plan_switch(&person_with(BrainSwitch::Off), &offered, "claude"), SwitchPlan::Report);
        // No fallback installed, or already on it: only a report.
        assert_eq!(plan_switch(&person_with(BrainSwitch::Auto), &["claude".to_owned()], "claude"), SwitchPlan::Report);
        assert_eq!(plan_switch(&person_with(BrainSwitch::Auto), &offered, "codex"), SwitchPlan::Report);
        // Both ways in end as the same problem: the event, and the failure text.
        let from_event = Turn::default().map(BrainEvent::LimitHit { reset: None }, "claude", 0).problem.unwrap().1;
        assert_eq!((from_event, brain::classify_failure("Claude usage limit reached")), (Fix::SwitchBrain, Fix::SwitchBrain));
    }

    /// A change made during a turn waits for the turn; a second one replaces it; Apply now takes it at once.
    #[cfg(unix)]
    #[test]
    fn a_switch_during_a_turn_waits_for_the_turn_to_end() {
        let (mut idle, idle_dir) = chat("idle-switch");
        assert_eq!(idle.request(Switch::Model("a".into())), Requested::Applied, "idle: no wait");
        let (mut chat, dir, generation) = live_chat("queued-switch");
        chat.send("go", "claude", Scene::default());
        assert_eq!(chat.request(Switch::Brain("codex".into())), Requested::Queued);
        assert_eq!(chat.request(Switch::Model("m".into())), Requested::Queued, "the later change replaces the first");
        assert!(chat.take_queued().is_none() && chat.is_live(), "the turn is still running");
        chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        assert_eq!(chat.take_queued(), Some(Switch::Model("m".into())));
        assert!(!chat.is_live(), "the next message starts the new brain");
        assert!(chat.take_queued().is_none());
        // Apply now: the turn is cut and the change is made without waiting.
        chat.send("again", "claude", Scene::default());
        assert_eq!(chat.request(Switch::Effort("high".into())), Requested::Queued);
        chat.turn.map(colour("3"), "claude", 0);
        let (switch, cards) = chat.apply_now().unwrap();
        assert_eq!(switch, Switch::Effort("high".into()));
        assert!(cards.iter().any(closed), "{cards:?}");
        assert!(!chat.running && chat.take_queued().is_none() && chat.apply_now().is_none());
        std::fs::remove_dir_all(dir).ok();
        std::fs::remove_dir_all(idle_dir).ok();
    }

    /// The first message to a different brain than the last turn's leaves one handoff line, once.
    #[test]
    fn a_message_to_a_new_brain_records_the_handover_once() {
        let (mut chat, dir) = chat("handover");
        let notices = |events: &[Value]| events.iter().filter(|e| e["args"]["entry"]["kind"] == "notice").map(|e| e["args"]["entry"]["text"].clone()).collect::<Vec<_>>();
        assert!(notices(&chat.send("hi", "claude", Scene::default()).1).is_empty(), "a new thread has no previous brain");
        assert_eq!(notices(&chat.send("again", "codex", Scene::default()).1), [json!("Handed over from claude to codex")]);
        assert!(notices(&chat.send("more", "codex", Scene::default()).1).is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_message_carries_the_canvas_and_the_thread_keeps_the_users_words() {
        let (mut chat, dir, generation) = live_chat("scene");
        let row = |id: &str| crate::orchestrator::Row { id: id.into(), kind: crate::orchestrator::PaneKind::Terminal, name: "shell".into(), status: None, space: None, group: None };
        let (command, _) = chat.send("hi", "claude", Scene { rows: vec![row("t1")], ..Default::default() });
        let BrainCommand::SendUser(sent) = command else { panic!("{command:?}") };
        assert!(sent.starts_with("<canvas") && sent.contains("t1 terminal \"shell\"") && sent.ends_with("\n\nhi"), "{sent}");
        assert_eq!(chat.thread().unwrap().entries()[0].entry, Entry::User { text: "hi".into() });
        chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        let (command, _) = chat.send("again", "claude", Scene { rows: vec![row("t1"), row("t2")], ..Default::default() });
        assert!(matches!(command, BrainCommand::SendUser(sent) if sent.contains("new t2")));
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn the_next_message_says_what_the_user_took_back_once() {
        let (mut chat, dir, _) = live_chat("undone");
        let said = |chat: &mut Chat| match chat.send("hi", "claude", Scene::default()).0 {
            BrainCommand::SendUser(p) | BrainCommand::Steer(p) => p.text,
            other => panic!("{other:?}"),
        };
        chat.acted(did("Added to rules: Call me Sam", vec![Reverse::Go(None)]));
        let (line, _) = chat.take_undo().unwrap();
        chat.undid(&line, &["rules.md changed since".into()]);
        // Changed rules restart the brain before the message goes out.
        chat.cool();
        let first = said(&mut chat);
        assert!(first.contains("pressed Undo") && first.contains("Call me Sam") && first.contains("Not undone: rules.md changed since") && first.ends_with("hi"), "{first}");
        assert!(!said(&mut chat).contains("Undo"));
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn an_act_waits_on_its_card_and_only_a_reversible_one_offers_undo() {
        let (mut chat, dir, generation) = live_chat("act");
        chat.send("close it", "claude", Scene::default());
        let call = chat.on_event(generation, BrainEvent::Tool { id: ToolCallId("r1".into()), tool: Tool::Act, args: json!({}) }, 0).unwrap();
        assert!(call.tool.is_some() && call.push.is_empty(), "no chip for our own tool");
        let list = orchestrator::Call { actions: vec![], go_on: false };
        let card = chat.ask_act(ToolCallId("r1".into()), list, String::new(), "end api (t2)".into());
        assert_eq!(card["args"]["entry"]["state"], "pending");
        let id = card["args"]["entry"]["id"].as_str().unwrap().to_owned();
        assert!(chat.answer_act("act-99", Decision::Allowed).is_none());
        let (pending, shown) = chat.answer_act(&id, Decision::Denied).unwrap();
        assert_eq!((pending.call, shown["args"]["entry"]["state"].as_str()), (ToolCallId("r1".into()), Some("denied")));
        assert!(chat.answer_act(&id, Decision::Allowed).is_none(), "an answer counts once");
        chat.acted(did("Messaged api", vec![]));
        assert!(chat.take_undo().is_none());
        chat.acted(did("Tiled the canvas", vec![Reverse::Go(None)]));
        assert_eq!(chat.take_undo().map(|(_, r)| r.len()), Some(1));
        assert!(chat.take_undo().is_none());
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_report_reaches_the_model_only_when_it_needs_the_user() {
        let (mut chat, dir, generation) = live_chat("report");
        let report = |need| HelperReport { pane: "t4".into(), name: "fix".into(), need, proof: None, tail: String::new() };
        let (command, shown) = chat.report(report(crate::orchestrator::Need::Nothing));
        assert!(command.is_none() && !chat.running());
        assert_eq!(shown[0]["args"]["entry"]["line"], "fix finished");
        let (command, _) = chat.report(report(crate::orchestrator::Need::Permission));
        assert!(matches!(command, Some(BrainCommand::SendUser(m)) if m.contains("<helper-report")) && chat.report_turn());
        chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        assert!(!chat.report_turn());
        // With no process running, nothing starts: it goes with the next message.
        chat.cool();
        assert!(chat.report(report(crate::orchestrator::Need::Failed)).0.is_none());
        chat.shutdown();
        std::fs::remove_dir_all(dir).ok();
    }

    fn colour(id: &str) -> BrainEvent {
        let choice = brain::Choice { label: "Blue".into(), description: String::new() };
        BrainEvent::Question { id: ApprovalId(id.into()), questions: vec![Question { id: "q".into(), text: "Which color?".into(), options: vec![choice], multi: false }] }
    }

    fn closed(card: &Value) -> bool { card["args"]["entry"]["kind"] == "question" && card["args"]["entry"]["answers"] == json!([]) }

    /// A look is a step that ends with the reply, ok or not: not at the call.
    #[test]
    fn a_look_is_recorded_with_its_own_result() {
        let mut turn = Turn::default();
        let m = turn.map(BrainEvent::Tool { id: ToolCallId("l1".into()), tool: Tool::Look, args: json!({"what": "pane", "target": "t9"}) }, "claude", 0);
        assert_eq!(m.push[0]["args"]["entry"]["ok"], json!(null));
        assert!(m.record.is_empty(), "no result yet");
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_look_shows_and_records_its_error() {
        let (mut chat, dir, generation) = live_chat("look");
        chat.trace.set(Some(crate::trace::Config { dir: dir.join("traces"), content: false, keep_days: 30 }));
        chat.send("look", "claude", Scene::default());
        let id = ToolCallId("l1".into());
        chat.on_event(generation, BrainEvent::Tool { id: id.clone(), tool: Tool::Look, args: json!({"what": "pane", "target": "t9"}) }, 0).unwrap();
        let shown = chat.looked(&id, &ToolReply::error("no pane \"t9\""));
        assert_eq!((&shown[0]["args"]["entry"]["ok"], &shown[0]["args"]["entry"]["summary"]), (&json!(false), &json!("no pane \"t9\"")));
        assert!(matches!(chat.thread().unwrap().entries().last().map(|e| e.entry.clone()), Some(Entry::Tool { ok: Some(false), .. })));
        assert!(chat.looked(&id, &ToolReply::ok("late")).is_empty());
        chat.tool_reply(id, ToolReply::error("no pane \"t9\""));
        chat.shutdown();
        for batch in chat.trace.take() { batch.write().unwrap(); }
        let file = std::fs::read_dir(dir.join("traces")).unwrap().next().unwrap().unwrap().path();
        let traced = std::fs::read_to_string(file).unwrap();
        let span: Value = serde_json::from_str(traced.lines().find(|l| l.contains("look pane")).unwrap()).unwrap();
        assert_eq!((&span["ok"], &span["error"]), (&json!(false), &json!("no pane \"t9\"")));
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_question_card_closes_with_the_process_that_asked() {
        let (mut chat, dir, generation) = live_chat("detach-question");
        chat.send("go", "claude", Scene::default());
        chat.on_event(generation, colour("7"), 0).unwrap();
        assert!(chat.detach(generation).iter().any(closed));
        assert!(chat.answer("7", &[vec!["Blue".into()]]).is_err());
        assert!(chat.thread().unwrap().entries().iter().any(|e| matches!(&e.entry, Entry::Assistant { text, .. } if text.starts_with("Which color?"))));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_second_question_closes_the_first() {
        let mut turn = Turn::default();
        turn.map(colour("1"), "claude", 0);
        let m = turn.map(colour("2"), "claude", 0);
        assert!(closed(&m.push[0]) && m.push[1]["args"]["entry"]["id"] == "2", "{:?}", m.push);
        assert_eq!(m.record.len(), 1);
    }

    /// The running process's effort is shown, never sent, and goes with its model and process.
    #[cfg(unix)]
    #[test]
    fn the_applied_effort_belongs_to_the_running_process_and_its_model() {
        let (person, all) = (Person::default(), Profiles::default());
        let (mut chat, dir, generation) = live_chat("applied");
        chat.listing = Some(Listing { installed: installed(&["claude"]).1, ..Default::default() });
        let model = chat.launch_model(&chat.resolve(&all, &person).unwrap());
        chat.live.as_mut().unwrap().model = model;
        let applied = || BrainEvent::Applied { effort: "high".into() };
        assert!(chat.on_event(generation - 1, applied(), 0).is_none(), "an ended process");
        assert_eq!(chat.state(&all, &person).applied_effort, None);
        assert!(chat.on_event(generation, applied(), 0).unwrap().state);
        let state = chat.state(&all, &person);
        assert_eq!((state.applied_effort.as_deref(), state.effort.as_str()), (Some("high"), ""));
        assert_eq!(chat.resolve(&all, &person).unwrap().effort, "", "nothing is passed on");
        chat.request(Switch::Model("haiku".into()));
        assert_eq!(chat.state(&all, &person).applied_effort, None);
        assert!(chat.on_event(generation, applied(), 0).is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn what_a_brain_can_be_shown_depends_on_its_wire_and_model() {
        let person = Person::default();
        let all = profiles("[brains.fast]\nprogram = \"codex\"\n[brains.local]\nkind = \"api\"\nbase_url = \"http://localhost:11434/v1\"\nmodel = \"qwen3\"\n[brains.work]\nkind = \"api\"\nbase_url = \"https://api.anthropic.com\"\nmodel = \"opus\"\n");
        let (mut chat, dir) = chat("accepts");
        chat.listing = Some(Listing { installed: vec!["codex".into()], ..Default::default() });
        let mut accepts = |brain: &str| { chat.brain = Some(brain.into()); let a = chat.accepts(&all, &person).unwrap(); (a.images, a.pdf) };
        assert_eq!([accepts("fast"), accepts("local"), accepts("work")], [(true, false), (true, false), (true, true)]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn an_effort_stands_until_the_models_levels_are_known() {
        let person = Person::default();
        let fast = profiles("[brains.fast]\nprogram = \"codex\"\neffort = \"high\"\n");
        let (mut chat, dir) = chat("effort");
        chat.brain = Some("fast".into());
        chat.model = Some("m".into());
        chat.listing = Some(Listing { installed: vec!["codex".into()], ..Default::default() });
        assert_eq!(chat.resolve(&fast, &person).unwrap().effort, "high");
        let model = |efforts: &[&str]| ModelInfo { id: "m".into(), name: "M".into(), efforts: efforts.iter().map(|e| (*e).into()).collect(), default_effort: None, is_default: false, text_only: false };
        for (efforts, kept) in [(&["high"][..], "high"), (&["low"][..], ""), (&[][..], "")] {
            chat.listing.as_mut().unwrap().found.insert("fast".into(), Found { access: catalog::Access::Ready, models: vec![model(efforts)] });
            assert_eq!(chat.resolve(&fast, &person).unwrap().effort, kept, "{efforts:?}");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    fn space(path: &str) -> Project { Project::folder(std::path::Path::new(path)) }

    #[cfg(unix)]
    #[test]
    fn a_switch_the_turn_made_waits_for_its_end_and_loses_nothing() {
        let (mut chat, dir) = chat("going");
        let (old, new) = (space("/work/old"), space("/work/new"));
        let spaces = || vec![(old.clone(), "old".to_owned()), (new.clone(), "new".to_owned())];
        chat.set_spaces(spaces(), old.clone());
        // Attached once the chat is in its space: moving there ends a process.
        let (process, _events) = brain::spawn(&["sh".into(), "-c".into(), "sleep 5".into()], std::path::Path::new("."), &[], Box::new(Claude::default())).unwrap();
        let generation = chat.attach(process, "claude".into(), ProgramKey("claude".into()), String::new());
        chat.send("open a space and a terminal", "claude", Scene::default());
        // `[open space, open terminal]`: the list shows the new space, then adds to it.
        chat.switching_spaces(true);
        assert!(!chat.set_spaces(spaces(), new.clone()));
        chat.switching_spaces(false);
        assert!(!chat.set_spaces(spaces(), new.clone()), "a later sync of the same space holds too");
        assert_eq!((chat.current(), chat.going()), (&old, Some(&new)));
        chat.add_helper(Entry::Helper { pane: "t9".into(), name: "fix".into(), task: "go".into() }).unwrap();
        chat.add_helper(Entry::Helper { pane: "t8".into(), name: "idle".into(), task: String::new() }).unwrap();
        assert!(!chat.news("t8", 0, Need::Answer) && chat.news("t8", 0, Need::Permission) && chat.news("t9", 0, Need::Answer));
        chat.start_act();
        // The turn ends while a message of the list is still being typed.
        chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        assert!(!chat.set_spaces(spaces(), new.clone()), "the list's line is not written yet");
        assert!(chat.finish_act(generation));
        chat.acted(did("Opened a space at /work/new, opened a terminal", vec![Reverse::Go(None)]));
        assert!(chat.set_spaces(spaces(), new.clone()), "the turn is over: the chat follows");
        assert_eq!((chat.current(), chat.going()), (&new, None));
        // The new thread has only the helper that runs there; the line stayed where the turn was.
        let entries = |p: &Project| chat.store.open(p, &ThreadId::main()).unwrap().entries().into_iter().map(|e| e.entry).collect::<Vec<_>>();
        assert!(matches!(entries(&new).as_slice(), [Entry::Helper { .. }, Entry::Helper { .. }]), "{:?}", entries(&new));
        assert!(matches!(entries(&old).as_slice(), [Entry::User { .. }, Entry::Act { .. }]), "{:?}", entries(&old));
        // Its Undo is offered with its line, not in the other thread.
        assert!(chat.take_undo().is_none());
        chat.set_spaces(spaces(), old.clone());
        assert_eq!(chat.take_undo().map(|(_, r)| r), Some(vec![Reverse::Go(None)]));
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_space_the_user_picks_during_a_turn_waits_for_its_end() {
        let (mut chat, dir, _) = live_chat("going-user");
        let (old, new, other) = (space("/work/old"), space("/work/new"), space("/work/other"));
        let spaces = || vec![(old.clone(), "old".to_owned()), (new.clone(), "new".to_owned()), (other.clone(), "other".to_owned())];
        chat.set_spaces(spaces(), old.clone());
        let (process, _events) = brain::spawn(&["sh".into(), "-c".into(), "sleep 5".into()], std::path::Path::new("."), &[], Box::new(Claude::default())).unwrap();
        let generation = chat.attach(process, "claude".into(), ProgramKey("claude".into()), String::new());
        chat.send("go", "claude", Scene::default());
        // Several switches by the user: the turn stays, and none of them is where it went.
        for p in [&new, &old, &other] {
            assert!(!chat.set_spaces(spaces(), p.clone()));
            assert_eq!((chat.current(), chat.going(), chat.running()), (&old, None, true));
        }
        // The turn's own switch says where it went, and a later one of the user's leaves that.
        chat.switching_spaces(true);
        chat.set_spaces(spaces(), new.clone());
        chat.switching_spaces(false);
        assert!(!chat.set_spaces(spaces(), other.clone()));
        assert_eq!((chat.current(), chat.going()), (&old, Some(&new)));
        // A space closed under the turn keeps its name.
        assert!(!chat.set_spaces(vec![(other.clone(), "other".to_owned())], other.clone()));
        assert!(chat.spaces.iter().any(|(p, name)| *p == old && name == "old"));
        // The last switch wins.
        chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        assert!(chat.set_spaces(spaces(), other.clone()));
        assert_eq!((chat.current(), chat.going()), (&other, None));
        // Switching back during a turn means no move at all.
        chat.send("again", "claude", Scene::default());
        chat.set_spaces(spaces(), new.clone());
        chat.set_spaces(spaces(), other.clone());
        // The move reset the process, so the turn is ended by hand.
        chat.running = false;
        assert!(!chat.set_spaces(spaces(), other.clone()));
        std::fs::remove_dir_all(dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn following_again_during_a_turn_goes_to_the_shown_space() {
        let (mut chat, dir, _) = live_chat("follow-held");
        let (old, new) = (space("/work/old"), space("/work/new"));
        chat.set_spaces(vec![], old.clone());
        chat.send("go", "claude", Scene::default());
        chat.set_spaces(vec![], new.clone());
        assert!(!chat.set_follow(true), "already following: the turn keeps its thread");
        assert_eq!((chat.current(), chat.running()), (&old, true));
        // Pinned, then a turn during which the user moves, then following again.
        chat.set_follow(false);
        chat.send("go", "claude", Scene::default());
        chat.set_spaces(vec![], old.clone());
        assert!(chat.set_follow(true));
        assert_eq!(chat.current(), &old);
        std::fs::remove_dir_all(dir).ok();
    }

    /// A pick in the header never ends a turn: it waits, however the turn ends, and the last one
    /// stands.
    #[cfg(unix)]
    #[test]
    fn a_pick_during_a_turn_waits_for_every_kind_of_end() {
        let (old, new, other) = (space("/work/old"), space("/work/new"), space("/work/other"));
        let spaces = || vec![(old.clone(), "old".to_owned()), (new.clone(), "new".to_owned()), (other.clone(), "other".to_owned())];
        let (mut chat, dir) = chat("held-pick");
        chat.set_spaces(spaces(), old.clone());
        let attach = |chat: &mut Chat| {
            let (process, _events) = brain::spawn(&["sh".into(), "-c".into(), "sleep 5".into()], std::path::Path::new("."), &[], Box::new(Claude::default())).unwrap();
            chat.attach(process, "claude".into(), ProgramKey("claude".into()), String::new())
        };
        let generation = attach(&mut chat);
        chat.send("go", "claude", Scene::default());
        chat.pick_project(Some(new.slug.as_str()), None).unwrap();
        assert_eq!((chat.current(), chat.running(), chat.waiting_pick().as_deref()), (&old, true, Some("new")));
        // A later pick replaces it, and the shown thread cancels it.
        chat.pick_project(Some(other.slug.as_str()), None).unwrap();
        assert_eq!(chat.waiting_pick().as_deref(), Some("other"));
        chat.pick_project(Some(old.slug.as_str()), None).unwrap();
        assert!(chat.waiting_pick().is_none() && chat.running() && chat.is_live());
        // It wins over the space the person moved to, after an error too.
        chat.set_follow(true);
        chat.pick_project(Some(new.slug.as_str()), None).unwrap();
        chat.set_spaces(spaces(), other.clone());
        chat.on_event(generation, BrainEvent::Error { message: "boom".into(), fix: Fix::Retry }, 0).unwrap();
        assert!(!chat.set_spaces(spaces(), other.clone()), "the turn has not ended yet");
        chat.on_event(generation, BrainEvent::TurnDone { usage: TokenUsage::default(), cost: None }, 0).unwrap();
        assert!(chat.set_spaces(spaces(), other.clone()));
        assert_eq!((chat.current(), chat.waiting_pick()), (&new, None));
        // A dead process ends the turn too. Follow waits the same way.
        let generation = attach(&mut chat);
        chat.send("go", "claude", Scene::default());
        chat.pick_project(None, None).unwrap();
        assert_eq!(chat.current(), &new);
        chat.detach(generation);
        assert!(chat.set_spaces(spaces(), other.clone()) && chat.current() == &other);
        assert!(chat.set_spaces(spaces(), old.clone()));
        // A space closed meanwhile, with nothing saved: said, not opened.
        attach(&mut chat);
        chat.send("go", "claude", Scene::default());
        chat.pick_project(Some(other.slug.as_str()), None).unwrap();
        chat.detach(chat.generation());
        let gone = vec![(old.clone(), "old".to_owned()), (new.clone(), "new".to_owned())];
        std::fs::remove_file(dir.join(other.slug.as_str()).join("main.jsonl")).ok();
        chat.set_spaces(gone, old.clone());
        assert_eq!(chat.current(), &old);
        assert!(chat.take_lost_pick().unwrap().contains("not a space folder") && chat.take_lost_pick().is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    fn ask_tool(id: &str, args: Value) -> BrainEvent { BrainEvent::Tool { id: ToolCallId(id.into()), tool: Tool::Ask, args } }

    fn colours() -> Value { json!({"questions": [{"text": "Which color?", "choices": [{"label": "Blue", "description": "calm"}, {"label": "Red"}]}]}) }

    #[cfg(unix)]
    #[test]
    fn the_ask_tool_is_a_question_card_answered_as_the_tool_result() {
        let answer = |command: &BrainCommand| match command {
            BrainCommand::ToolReply { id, reply } => (id.0.clone(), reply.ok, reply.text.clone()),
            other => panic!("{other:?}"),
        };
        let mut turn = Turn::default();
        let m = turn.map(ask_tool("c1", colours()), "codex", 0);
        assert_eq!(m.push[0]["args"]["entry"]["kind"], "question");
        assert!(m.tool.is_none() && m.alert.is_some());
        let (command, ..) = turn.choose("c1", &[vec!["Red".into()]]).unwrap();
        assert_eq!(answer(&command), ("c1".into(), true, "The user answered.\nWhich color?: Red".into()));
        // A typed answer is the tool result too.
        turn.map(ask_tool("c2", colours()), "codex", 0);
        let (command, ..) = turn.answer_question("teal").unwrap();
        assert!(answer(&command).2.ends_with("Which color?: teal"));
        // A newer question closes it and says so to the call that waits.
        turn.map(ask_tool("c3", colours()), "codex", 0);
        let m = turn.map(ask_tool("c4", colours()), "codex", 0);
        assert!(closed(&m.push[0]));
        assert_eq!(answer(&m.decline.unwrap()), ("c3".into(), false, "a newer question replaced this one".into()));
        // A bad call never shows a card.
        for bad in [json!({}), json!({"questions": []}), json!({"questions": [{"text": "x", "choices": [{"label": "only"}]}]}), json!({"questions": [{"text": " ", "choices": [{"label": "a"}, {"label": "b"}]}]})] {
            let mut turn = Turn::default();
            let m = turn.map(ask_tool("b", bad.clone()), "codex", 0);
            assert!(m.push.is_empty() && !answer(&m.decline.unwrap()).1, "{bad}");
        }
        // Stopping the turn closes the card; a CLI's own question is left to the CLI.
        let (mut chat, dir, generation) = live_chat("stop-ask");
        chat.send("go", "codex", Scene::default());
        chat.on_event(generation, ask_tool("c5", colours()), 0).unwrap();
        assert!(chat.stop_ask().iter().any(closed));
        assert!(chat.answer("c5", &[vec!["Red".into()]]).is_err());
        chat.on_event(generation, colour("7"), 0).unwrap();
        assert!(chat.stop_ask().is_empty());
        std::fs::remove_dir_all(dir).ok();
    }
}
