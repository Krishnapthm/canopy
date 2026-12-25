//! The orchestrator chat's view: one GPUI entity that draws the transcript and
//! the composer, and sends `chat.*` commands. The controller (src/chat.rs) owns the thread and
//! the brain; src/window/chat_pane.rs runs the commands and hands this view what it shows.
//!
//! The window creates it when the chat first comes into view and draws the same entity in the
//! orchestrator's surface (window/canvas_view/surface.rs, which owns the header) or a layout block. Every part is a component of
//! crates/ai-elements; this file gives them the chat's data and turns their events into commands.
//! Events change only the items they name in a virtual list, so a streamed reply redraws its last
//! item, once a frame. A turn's reasoning and tool calls are one item, its trace
//! (`chat.trace`, `chat.reasoning`). Everything a brain writes is untrusted: markdown draws
//! formatting only (no images are loaded, a link opens in a browser pane when clicked, a file
//! name opens only a file that exists inside the thread's folder), and `chat.markdown = false`
//! draws the plain text.

use super::*;
use super::chat_previews;
use crate::brain::files;
use crate::chat::{BrainInfo, BrainKind, ChatState};
use crate::programs::{Note, Tone};
use crate::settings::{Fold, Person};
use crate::thread::Status;
use crate::voice::{Dictation, DictationEvent};
use crate::brain::catalog::{self, Access};
use ai_elements::{self as ai, Width, u};
use gpui_base::TextViewState;
use serde::Deserialize;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::cell::RefCell;
use std::rc::Rc;

/// CSS px at 100%, as the components count (`ai_elements::u`).
/// The composer's side padding, which the suggestions share.
fn side(width: Width) -> f32 { if width == Width::Compact { 8. } else { 16. } }
const COLUMN: f32 = 768. + 32.;

/// Short enough to fit the narrowest pane whole.
const EXAMPLES: [&str; 3] = [
    "What is every agent doing?",
    "Start a reviewer for the diff",
    "Open a terminal and tile the canvas",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::window) enum ApprovalState { Pending, Allowed, Denied }

/// The button of an error entry: a command that fixes it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(in crate::window) struct Fix {
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub args: Value,
}

/// One item of the transcript, as `chat::entry_json` writes it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(in crate::window) enum Entry {
    User { text: String },
    Assistant { text: String },
    /// `id` pairs a call with its result while the turn runs; a stored call has none.
    Tool { #[serde(default)] id: Option<String>, name: String, #[serde(default)] input: Option<String>, summary: String, ok: Option<bool> },
    Approval { id: String, tool: String, detail: String, state: ApprovalState },
    Helper { terminal: String, name: String },
    Verify { check: String, ok: bool, shots: Vec<String>, steps: Option<String> },
    /// What the orchestrator did to the canvas. The latest offers Undo. `detail`: the text it
    /// changed in files, shown when the line is opened.
    Act { id: String, line: String, #[serde(default)] failed: bool, #[serde(default)] detail: String },
    /// A helper's report, in one line.
    Report { line: String },
    /// The brain's choices. `answers` is `None` while it waits, one list per question once
    /// answered, and empty when the turn went on without one.
    Question { id: String, questions: Vec<Asked>, answers: Option<Vec<Vec<String>>> },
    /// Folded into the turn's [`Trace`] as it arrives.
    Reasoning { text: String, seconds: u64 },
    #[serde(skip)]
    Trace(Trace),
    Notice { text: String },
    Error { message: String, #[serde(default)] fix: Option<String>, #[serde(default)] action: Option<Fix> },
}

impl Entry {
    /// Whether `new` is a newer version of this entry: the card still waiting under that id. A new
    /// process may number its requests like the last one did.
    fn updated_by(&self, new: &Entry) -> bool {
        match (self, new) {
            (Entry::Approval { id: a, state: ApprovalState::Pending, .. }, Entry::Approval { id: b, .. }) => a == b,
            (Entry::Question { id: a, answers: None, .. }, Entry::Question { id: b, .. }) => a == b,
            _ => false,
        }
    }
}

/// One question of an [`Entry::Question`].
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(in crate::window) struct Asked { pub text: String, pub multi: bool, pub options: Vec<Offer> }

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(in crate::window) struct Offer { pub label: String, pub description: String }

/// One tool call of a turn. `ok` is `None` until its result is in; `error` is why it failed.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::window) struct Step { id: Option<String>, name: String, summary: String, ok: Option<bool>, error: Option<String>, progress: Option<String> }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::window) enum PlanMark { Pending, Running, Done }

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(in crate::window) struct PlanLine { pub text: String, pub state: PlanMark }

/// What one turn did before and between its replies.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::window) struct Trace {
    thought: Vec<String>,
    /// The reasoning still streaming.
    live: String,
    steps: Vec<Step>,
    plan: Vec<PlanLine>,
    seconds: u64,
}

impl Trace {
    /// The line: what is happening now, or what the turn did.
    pub fn label(&self, running: bool) -> String {
        if running {
            if let Some(step) = self.steps.iter().rev().find(|s| s.ok.is_none()) {
                return format!("{} {}", step.name, step.progress.as_deref().unwrap_or(&step.summary)).trim_end().to_owned();
            }
            if !self.live.is_empty() { return "Thinking…".into(); }
            let planned = self.plan.iter().find(|p| p.state == PlanMark::Running);
            return planned.map_or_else(|| if self.steps.is_empty() { "Thinking…" } else { "Working…" }.to_owned(), |p| p.text.clone());
        }
        let mut parts = vec![];
        if !self.thought.is_empty() || !self.live.is_empty() {
            parts.push(if self.seconds > 0 { format!("Thought for {} s", self.seconds) } else { "Thought".into() });
        }
        match self.steps.len() {
            0 => {}
            1 => parts.push("1 step".into()),
            n => parts.push(format!("{n} steps")),
        }
        if parts.is_empty() { parts.push("Planned".into()); }
        parts.join(", ")
    }

    /// The plan, then the calls, as the lines under the trace.
    fn lines(&self, running: bool) -> Vec<ai::TraceStep> {
        let plan = self.plan.iter().map(|p| ai::TraceStep { text: p.text.clone().into(), state: match p.state {
            PlanMark::Pending => ai::StepState::Pending,
            PlanMark::Running => if running { ai::StepState::Running } else { ai::StepState::Pending },
            PlanMark::Done => ai::StepState::Done,
        } });
        let steps = self.steps.iter().map(|s| {
            let mut text = format!("{} {}", s.name, s.progress.as_deref().filter(|_| s.ok.is_none() && running).unwrap_or(&s.summary)).trim_end().to_owned();
            if let Some(error) = &s.error { text = format!("{text}: {error}"); }
            ai::TraceStep { text: text.into(),
                state: match s.ok { Some(false) => ai::StepState::Failed, None if running => ai::StepState::Running, Some(true) | None => ai::StepState::Done } }
        });
        plan.chain(steps).collect()
    }

    fn has(&self, step: &str) -> bool { self.steps.iter().any(|s| s.id.as_deref() == Some(step)) }

    /// The thinking as paragraphs of plain text.
    fn paragraphs(&self) -> Vec<SharedString> {
        self.thought.iter().chain([&self.live]).flat_map(|t| t.split("\n\n"))
            .map(|p| p.trim().replace("**", "")).filter(|p| !p.is_empty()).map(SharedString::from).collect()
    }
}

/// An event of the chat, `{name, args}`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "name", content = "args", rename_all = "lowercase")]
pub(in crate::window) enum Event {
    History { entries: Vec<Entry> },
    Entry { entry: Entry },
    Delta { text: String },
    /// A piece of reasoning.
    Thought { text: String },
    Plan { steps: Vec<PlanLine> },
    Progress { id: String, text: String },
    Turn { running: bool },
}

/// What an event did to the list's items, so only those are measured again.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::window) enum Change {
    None,
    Reset(usize),
    Splice(Range<usize>, usize),
    /// Same item, new content: the scroll position inside it stays.
    Redraw(usize),
}

/// The list's items: the entries, then one tail item while a reply streams or a turn runs.
#[derive(Default)]
pub(in crate::window) struct Transcript {
    pub entries: Vec<Entry>,
    pub live: String,
    pub running: bool,
    /// Where the running turn's entries begin: a turn that answers a helper's report has no
    /// message of the user's to start it.
    from: usize,
}

impl Transcript {
    pub fn len(&self) -> usize { self.entries.len() + usize::from(self.running || !self.live.is_empty()) }

    /// Whether item `ix` goes on with the answer above it. A person's message and a notice stand alone.
    pub fn joined(&self, ix: usize) -> bool {
        let alone = |e: &Entry| matches!(e, Entry::User { .. } | Entry::Notice { .. });
        ix > 0 && ix < self.len() && self.entries.get(ix - 1).is_some_and(|e| !alone(e)) && self.entries.get(ix).is_none_or(|e| !alone(e))
    }

    /// The trace of the turn that is last, if it has one.
    pub fn trace_at(&self) -> Option<usize> {
        self.entries.iter().enumerate().skip(self.from).rev().take_while(|(_, e)| !matches!(e, Entry::User { .. }))
            .find(|(_, e)| matches!(e, Entry::Trace(_))).map(|(at, _)| at)
    }

    /// Adds to the last turn's trace, which starts where its first piece arrives.
    fn trace(&mut self, add: impl FnOnce(&mut Trace)) -> Change {
        if let Some(at) = self.trace_at() {
            if let Entry::Trace(trace) = &mut self.entries[at] { add(trace); }
            return Change::Redraw(at);
        }
        let mut trace = Trace::default();
        add(&mut trace);
        self.push(Entry::Trace(trace))
    }

    /// Adds to the trace of this turn that holds the step `id`, else to the last one: a message
    /// sent mid-turn starts a new trace while earlier calls still run.
    fn trace_step(&mut self, id: Option<&str>, add: impl FnOnce(&mut Trace)) -> Change {
        let holds = |e: &Entry| matches!(e, Entry::Trace(t) if id.is_some_and(|id| t.has(id)));
        let Some(at) = self.entries.iter().enumerate().skip(self.from).rev().find(|(_, e)| holds(e)).map(|(at, _)| at) else { return self.trace(add) };
        if let Entry::Trace(trace) = &mut self.entries[at] { add(trace); }
        Change::Redraw(at)
    }

    /// Whether the trace at `ix` is still at work: the last one until the reply streams, and any
    /// of this turn's with a call still out.
    fn working(&self, ix: usize, trace: &Trace) -> bool {
        self.running && (self.live.is_empty() && self.trace_at() == Some(ix) || ix >= self.from && trace.steps.iter().any(|s| s.ok.is_none()))
    }

    fn push(&mut self, entry: Entry) -> Change {
        let (before, at) = (self.len(), self.entries.len());
        self.entries.push(entry);
        Change::Splice(at..before, self.len() - at)
    }

    pub fn apply(&mut self, event: Event) -> Change {
        let before = self.len();
        match event {
            Event::History { entries } => {
                self.entries.clear();
                self.live.clear();
                self.from = 0;
                for entry in entries { self.apply(Event::Entry { entry }); }
                Change::Reset(self.len())
            }
            Event::Delta { text } => {
                if text.is_empty() { return Change::None; }
                let at = self.entries.len();
                self.live.push_str(&text);
                if before > at { Change::Redraw(at) } else { Change::Splice(at..at, 1) }
            }
            Event::Thought { text } => self.trace(|t| t.live.push_str(&text)),
            Event::Plan { steps } => self.trace(|t| t.plan = steps),
            Event::Progress { id, text } => self.trace_step(Some(&id), |t| if let Some(step) = t.steps.iter_mut().find(|s| s.id.as_ref() == Some(&id)) { step.progress = Some(text); }),
            Event::Turn { running } => self.set_running(running),
            Event::Entry { entry: Entry::Reasoning { text, seconds } } => self.trace(|t| {
                t.live.clear();
                t.thought.push(text);
                t.seconds += seconds;
            }),
            Event::Entry { entry: Entry::Tool { id, name, input, summary, ok } } => self.trace_step(id.clone().as_deref(), |t| {
                let failed = ok == Some(false);
                match t.steps.iter_mut().find(|s| id.is_some() && s.id == id) {
                    Some(open) => {
                        // What was asked for reads better than what came back; a failure adds why.
                        let error = Some(summary).filter(|s| failed && !s.is_empty() && *s != open.summary);
                        *open = Step { id, name, summary: std::mem::take(&mut open.summary), ok, error, progress: None };
                    }
                    None => {
                        // A result keeps the call's own words when it has none.
                        let asked = input.unwrap_or_default();
                        let (summary, error) = match summary {
                            s if s.is_empty() => (asked, None),
                            s if failed && s != asked => (asked, Some(s)),
                            s => (s, None),
                        };
                        t.steps.push(Step { id, name, summary, ok, error, progress: None });
                    }
                }
            }),
            Event::Entry { entry } => {
                if matches!(entry, Entry::Assistant { .. }) { self.live.clear(); }
                if let Some(at) = self.entries.iter().rposition(|e| e.updated_by(&entry)) {
                    self.entries[at] = entry;
                    return Change::Redraw(at);
                }
                self.push(entry)
            }
        }
    }

    pub fn set_running(&mut self, running: bool) -> Change {
        let dropped_reply = !running && !self.live.is_empty();
        let before = self.len();
        if running && !self.running { self.from = self.entries.len(); }
        self.running = running;
        if !running { self.live.clear(); }
        if before == self.len() && !dropped_reply { return Change::None; }
        let at = self.entries.len();
        Change::Splice(at..before, self.len() - at)
    }
}

/// One row of an open list and the command it runs.
pub(in crate::window) struct Pick {
    pub label: String,
    pub on: bool,
    pub command: &'static str,
    pub args: Value,
}

/// The rows of the project list.
pub(in crate::window) fn project_picks(s: &ChatState) -> Vec<Pick> {
    let pick = |label: &str, on, args| Pick { label: label.to_owned(), on, command: "chat.project", args };
    std::iter::once(pick("Follow the active space", s.follow, json!({"follow": true})))
        .chain(s.threads.iter().map(|t| pick(&t.name, !s.follow && t.slug == s.project.slug && t.id == s.project.id,
            json!({"slug": t.slug.as_str(), "thread": t.id.as_str()})))).collect()
}

/// Rows of the model menu that a digit picks.
const DIGITS: usize = 9;
const EFFORT_TEXT: &str = "Higher effort means more thorough responses, but takes longer and uses more tokens.";

/// Who makes a model, which groups the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::window) enum Maker { OpenAi, Anthropic, Other }

/// By the model's name, else by the mark of the agent that lists it.
fn maker(icon: Option<&str>, id: &str, name: &str) -> Maker {
    let text = format!("{id} {name}").to_lowercase();
    let named = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if named(&["claude", "opus", "sonnet", "haiku", "fable"]) { return Maker::Anthropic; }
    // OpenAI's `o3`, `o4-mini`.
    let o = text.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.strip_prefix('o').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())));
    if o || named(&["gpt", "codex"]) { return Maker::OpenAi; }
    match icon {
        Some("icons/claude.svg") => Maker::Anthropic,
        Some("icons/codex.svg") => Maker::OpenAi,
        _ => Maker::Other,
    }
}

/// Effort names are lowercase in the data; what is drawn is the maker's own word.
fn effort_name(effort: &str, maker: Maker) -> String {
    if effort == "xhigh" { return if maker == Maker::Anthropic { "xHigh" } else { "Extra high" }.into(); }
    let mut letters = effort.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// The maker of the model in use.
fn current_maker(s: &ChatState) -> Maker {
    let (group, chosen) = in_use(s);
    let name = group.and_then(|g| g.models.iter().find(|m| m.id == chosen)).map_or("", |m| m.name.as_str());
    maker(group.and_then(|g| g.icon.as_deref()), chosen, name)
}

fn badge(note: Option<&Note>) -> Option<ai::MenuBadge> {
    note.map(|note| {
        let icon = match note.tone { Tone::Plain => None, Tone::Info => Some("info".into()), Tone::Warning => Some("triangle-alert".into()) };
        ai::MenuBadge { text: note.text.clone().into(), icon, warning: note.tone == Tone::Warning }
    })
}

/// The group of the brain in use and the id of its model: the picked one, else its default.
fn in_use(s: &ChatState) -> (Option<&catalog::ModelGroup>, &str) {
    let group = s.brain.as_ref().and_then(|brain| s.model_groups.iter().find(|g| g.brain == brain.name));
    let default = || group.and_then(|g| g.models.iter().find(|m| m.default)).map_or("", |m| m.id.as_str());
    (group, if s.model.is_empty() { default() } else { &s.model })
}

/// The effort the brain in use runs at: the picked one, else what its running process said
/// (Claude), else the default its model list names (Codex). `None` when none is known. Only
/// shown: nothing is sent from it.
fn effort_in_use(s: &ChatState) -> Option<&str> {
    if s.efforts.is_empty() { return None; }
    let (group, chosen) = in_use(s);
    let listed = || group?.models.iter().find(|m| m.id == chosen)?.effort.as_deref();
    Some(s.effort.as_str()).filter(|e| !e.is_empty()).or(s.applied_effort.as_deref()).or_else(listed)
}

/// What the model button says: the model, its effort when the brain has any, and its name for
/// assistive tech.
struct Trigger { name: String, effort: Option<String>, label: String }

fn trigger(s: &ChatState) -> Trigger {
    let (group, chosen) = in_use(s);
    // A model the group does not list goes by its id, and no model at all by the brain.
    let brain = s.brain.as_ref().map(|b| b.label.clone());
    let name = group.and_then(|g| g.models.iter().find(|m| m.id == chosen)).map(|m| m.name.clone())
        .or_else(|| Some(chosen.to_owned()).filter(|m| !m.is_empty())).or_else(|| brain.clone()).unwrap_or_else(|| "Select model".into());
    let effort = effort_in_use(s).map(|e| effort_name(e, current_maker(s)));
    let label = std::iter::once(format!("Model: {name}")).chain(brain.filter(|b| *b != name))
        .chain(effort.as_ref().map(|e| format!("effort {e}"))).collect::<Vec<_>>().join(", ");
    Trigger { name, effort, label }
}

/// The model menu: every model of every brain that can be used, grouped by maker with a line
/// between groups; what `brain.models_last` names ends its group. A row says where it comes from
/// in a tooltip. Below the list
/// stay the efforts of the selected model's brain, then a note for each brain that cannot be used yet
/// or whose sign-in is not confirmed (its models are listed all the same). A row's
/// id is the index of its pick.
pub(in crate::window) fn model_menu(s: &ChatState) -> (Vec<ai::MenuItem>, Vec<Pick>) {
    let picks = std::cell::RefCell::new(Vec::new());
    let row = |label: &str, on: bool, command: &'static str, args: Value| {
        let mut picks = picks.borrow_mut();
        picks.push(Pick { label: label.to_owned(), on, command, args });
        ai::MenuItem::new((picks.len() - 1).to_string(), label.to_owned())
    };
    let (current, chosen) = in_use(s);
    let ready = || s.model_groups.iter().filter(|g| g.access != Access::NeedsKey);
    let mut listed: Vec<(&catalog::ModelGroup, Option<&catalog::Model>)> = ready().flat_map(|g| {
        // A brain with no list is still offered, with the model it starts with.
        let bare = g.models.is_empty().then_some((g, None));
        bare.into_iter().chain(g.models.iter().map(move |m| (g, Some(m))))
    }).collect();
    let by = |g: &catalog::ModelGroup, m: Option<&catalog::Model>| maker(g.icon.as_deref(), m.map_or("", |m| &m.id), m.map_or("", |m| &m.name));
    listed.sort_by_key(|(g, m)| (by(g, *m), m.is_some_and(|m| m.last)));
    let mut items: Vec<ai::MenuItem> = vec![];
    let mut group = None;
    for (n, (g, m)) in listed.into_iter().enumerate() {
        let now = by(g, m);
        if group.replace(now).is_some_and(|before| before != now) { items.push(ai::MenuItem::separator()); }
        let here = current.is_some_and(|c| c.brain == g.brain);
        let item = match m {
            Some(m) => {
                let on = here && m.id == chosen;
                row(&m.name, on, "chat.brain", json!({"name": g.brain, "model": m.id})).selected(on)
                    .badge(badge(m.note.as_ref())).source(format!("via {}", g.label))
            }
            None => row(&format!("{} default model", g.label), here, "chat.brain", json!({"name": g.brain})).selected(here),
        };
        items.push(if n < DIGITS { item.digit(n as u8 + 1) } else { item });
    }
    if !s.efforts.is_empty() {
        let level = effort_in_use(s);
        let efforts = s.efforts.iter().map(|e| {
            let on = level == Some(e.as_str());
            row(&effort_name(e, current_maker(s)), on, "chat.effort", json!({"effort": e})).selected(on).badge(badge(s.effort_notes.get(e)))
        });
        let rows = std::iter::once(ai::MenuItem::text(EFFORT_TEXT)).chain(efforts).collect();
        if !items.is_empty() { items.push(ai::MenuItem::separator().pinned()); }
        let menu = ai::MenuItem::new("effort", "Effort").submenu(rows).pinned();
        items.push(match level { Some(level) => menu.value(effort_name(level, current_maker(s))), None => menu });
    }
    for (n, g) in s.model_groups.iter().filter(|g| g.access != Access::Ready).enumerate() {
        let (why, action) = match g.access {
            Access::Ready => continue,
            Access::SignedOut => ("Sign-in not confirmed", "Check again"),
            Access::NeedsKey => ("No API key", "Set API key"),
        };
        let (command, args) = note_command(g);
        if n == 0 && !items.is_empty() { items.push(ai::MenuItem::separator().pinned()); }
        items.push(row(&g.label, false, command, args).detail(why).value(action).pinned());
    }
    (items, picks.into_inner())
}

/// What choosing a group's note does.
fn note_command(group: &catalog::ModelGroup) -> (&'static str, Value) {
    match group.access {
        Access::Ready => ("chat.brain", json!({"name": group.brain})),
        // Looks into every brain again.
        Access::SignedOut => ("chat.hello", json!({})),
        Access::NeedsKey => ("chat.api_key", json!({"name": group.brain})),
    }
}

/// The file `token` names, if it exists inside `folder`. The token is a brain's text: it is only
/// looked up, and a `:line` after it is ignored.
pub(in crate::window) fn file_in(folder: &Path, token: &str) -> Option<PathBuf> {
    let mut token = token.trim();
    while let Some((head, line)) = token.rsplit_once(':') && !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit()) { token = head; }
    // A word without a dot or a slash is a word, whatever file happens to share it.
    if token.len() > 512 || !token.contains(['.', '/']) || token.contains("://") || token.chars().any(char::is_control) { return None; }
    let path = folder.join(token).canonicalize().ok()?;
    (path.starts_with(folder.canonicalize().ok()?) && path.is_file()).then_some(path)
}

fn status_color(status: Status) -> Hsla {
    c(match status { Status::Idle => "muted", Status::Working => "working", Status::Waiting => "blocked", Status::Failed => "ansi1" })
}

struct OpenMenu { view: Entity<ai::Menu>, _events: Subscription }

pub(in crate::window) struct ChatPane {
    app: WeakEntity<AppWindow>,
    pub(in crate::window) state: Option<ChatState>,
    pub(in crate::window) transcript: Transcript,
    thread: Entity<ai::ConversationState>,
    pub(in crate::window) prompt: Entity<ai::PromptInput>,
    /// Dictation into the composer.
    pub(in crate::window) voice: Entity<Dictation>,
    /// The project list, under the header.
    menu: Option<OpenMenu>,
    /// The model button under the input, with its menu, and what the open menu's rows run.
    pub(in crate::window) model: Entity<ai::ModelPicker>,
    picks: Rc<RefCell<Vec<Pick>>>,
    /// What each attached file looks like, made once.
    previews: HashMap<PathBuf, ai::Preview>,
    /// The formatted text of entries drawn so far, and of the reply that streams.
    texts: HashMap<usize, Entity<TextViewState>>,
    live: Option<Entity<TextViewState>>,
    /// Traces and cards the user opened or closed, by entry.
    open: HashMap<usize, bool>,
    /// Choices pressed on a question that is not sent yet, by entry.
    picked: HashMap<usize, Vec<Vec<String>>>,
    /// What each file name of a reply resolved to, so a frame does not ask the disk again.
    files: Rc<RefCell<HashMap<String, Option<SharedString>>>>,
    /// The composer asks for an answer.
    asking: bool,
    /// The user's messages changed since the composer last took them.
    history_stale: bool,
    /// `chat.trace` and `chat.reasoning`.
    trace: Fold,
    reasoning: Fold,
    width: Width,
    /// `chat.markdown`.
    markdown: bool,
    _events: [Subscription; 5],
}

impl ChatPane {
    pub fn new(app: WeakEntity<AppWindow>, markdown: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        let picks: Rc<RefCell<Vec<Pick>>> = Rc::default();
        let model = cx.new(|_| {
            let (this, picks) = (this.clone(), picks.clone());
            ai::ModelPicker::new(move |cx| {
                // The rows and their commands are taken together, so a later state cannot move them apart.
                let Some((items, rows)) = this.upgrade().and_then(|this| this.read(cx).state.as_ref().map(model_menu)) else { return vec![] };
                *picks.borrow_mut() = rows;
                items
            })
        });
        let picked = cx.subscribe_in(&model, window, |this: &mut Self, _, event, window, cx| {
            if let ai::ModelPickerEvent::Picked(id) = event {
                let pick = id.parse().ok().and_then(|ix: usize| this.picks.borrow().get(ix).map(|p| (p.command, p.args.clone())));
                if let Some((command, args)) = pick { this.act(command, args, window, cx); }
            }
            this.prompt.update(cx, |prompt, cx| prompt.focus(window, cx));
        });
        let picker = model.clone();
        let prompt = cx.new(|cx| {
            let mut prompt = ai::PromptInput::new(window, cx);
            prompt.set_placeholder("Ask the orchestrator", window, cx);
            // A message sent during a turn steers it or waits for it: the controller decides.
            prompt.set_submit_while_streaming(true);
            prompt.set_placement(ai::Placement::Below, cx);
            prompt.set_model(picker, cx);
            let previews = this.clone();
            prompt.set_previews(Rc::new(move |file, cx| previews.update(cx, |this, cx| this.preview(&file.path, cx)).unwrap_or_default()), cx);
            prompt.tools(move |_, _, cx| this.upgrade().map_or_else(Vec::new, |this| this.read(cx).tools()), cx);
            prompt
        });
        let events = cx.subscribe_in(&prompt, window, Self::prompted);
        let input = prompt.read(cx).input().clone();
        let voice = cx.new(|cx| Dictation::new(&input, window, cx));
        let spoke = cx.subscribe_in(&voice, window, |this: &mut Self, _, event, window, cx| match event {
            DictationEvent::Send => this.prompt.update(cx, |prompt, cx| prompt.submit(cx)),
            DictationEvent::Failed(problem) => {
                let (app, problem) = (this.app.clone(), problem.clone());
                window.defer(cx, move |window, cx| { let _ = app.update(cx, |app, cx| app.voice_problem(problem, window, cx)); });
            }
        });
        let heard = cx.observe(&voice, |this: &mut Self, _, cx| this.sync_mic(cx));
        let set_up = cx.observe_global::<canvas_view::VoiceReady>(|this: &mut Self, cx| this.sync_mic(cx));
        let button = canvas_view::mic(None, cx);
        prompt.update(cx, |prompt, cx| prompt.set_mic(button, cx));
        let thread = cx.new(ai::ConversationState::new);
        Self {
            app, state: None, transcript: Transcript::default(), thread, prompt, menu: None, model, picks, previews: HashMap::new(),
            texts: HashMap::new(), live: None, open: HashMap::new(), picked: HashMap::new(), files: Rc::default(), asking: false, history_stale: false,
            trace: Fold::default(), reasoning: Fold::default(), width: Width::Regular, markdown, _events: [events, picked, spoke, heard, set_up], voice,
        }
    }

    fn sync_mic(&mut self, cx: &mut Context<Self>) {
        let mic = canvas_view::mic(Some(self.voice.read(cx)), cx);
        self.prompt.update(cx, |prompt, cx| prompt.set_mic(mic, cx));
    }

    /// Takes the chat's `{name, args}` events. A bad one is skipped and reported.
    pub fn apply(&mut self, events: Vec<Value>, cx: &mut Context<Self>) -> Result<(), String> {
        let mut bad = Ok(());
        for event in events {
            match Event::deserialize(&event) {
                Ok(event) => self.event(event, cx),
                Err(e) => bad = Err(format!("the chat pane cannot read an event: {e}")),
            }
        }
        self.sync_status(cx);
        cx.notify();
        bad
    }

    fn event(&mut self, event: Event, cx: &mut Context<Self>) {
        self.history_stale |= matches!(event, Event::History { .. } | Event::Entry { entry: Entry::User { .. } });
        match &event {
            Event::History { .. } => { self.previews.retain(|_, p| !matches!(p, ai::Preview::Missing)); self.texts.clear(); self.open.clear(); self.picked.clear(); self.files.borrow_mut().clear(); self.live = None; }
            Event::Delta { text } => match &self.live {
                Some(live) => live.update(cx, |live, cx| live.push_str(text, cx)),
                None if text.is_empty() => {}
                None => self.live = Some(ai::markdown(text, cx)),
            },
            // The streamed text becomes the entry's, so nothing is laid out again.
            Event::Entry { entry: Entry::Assistant { text } } => if let Some(live) = self.live.take() {
                live.update(cx, |live, cx| live.set_text(text, cx));
                self.texts.insert(self.transcript.entries.len(), live);
            },
            // The turn may have made or removed files.
            Event::Turn { .. } => self.files.borrow_mut().clear(),
            Event::Entry { .. } | Event::Thought { .. } | Event::Plan { .. } | Event::Progress { .. } => {}
        }
        let change = self.transcript.apply(event);
        self.changed(change, cx);
    }

    pub fn set_state(&mut self, state: ChatState, cx: &mut Context<Self>) {
        let change = self.transcript.set_running(state.running);
        self.changed(change, cx);
        // The key of an API brain lives in the system keychain, never in config.toml.
        let mut items = vec![ai::MenuItem::add_attachments()];
        if matches!(state.brain, Some(BrainInfo { kind: BrainKind::Api { .. }, .. })) {
            items.push(ai::MenuItem::new("chat.api_key", "Set API key…").icon("key-round"));
            items.push(ai::MenuItem::new("chat.api_key_remove", "Remove API key").icon("trash-2"));
        }
        self.prompt.update(cx, |prompt, cx| prompt.set_menu(items, cx));
        let Trigger { name, effort, label } = trigger(&state);
        let tip = state.brain.as_ref().map_or_else(|| "Model and effort".to_owned(), |b| format!("Model and effort, via {}", b.label));
        self.model.update(cx, |model, cx| model.set_label(name, effort.map(Into::into), label, tip, cx));
        self.state = Some(state);
        self.sync_status(cx);
        cx.notify();
    }

    /// The preview of an attached file: made once, off the UI thread, the card's size meanwhile.
    fn preview(&mut self, path: &Path, cx: &mut Context<Self>) -> ai::Preview {
        if let Some(preview) = self.previews.get(path) { return preview.clone(); }
        self.previews.insert(path.to_owned(), ai::Preview::Loading);
        let path = path.to_owned();
        cx.spawn(async move |this, cx| {
            let file = path.clone();
            let preview = cx.background_executor().spawn(async move { chat_previews::preview(&file) }).await;
            let _ = this.update(cx, |this, cx| {
                this.previews.insert(path, preview);
                // A card can turn out wider than its placeholder and wrap: the messages are measured
                // again where the reader left them.
                this.thread.update(cx, |thread, cx| { let count = thread.count(); thread.splice(0..count, count, cx); });
                this.prompt.update(cx, |_, cx| cx.notify());
                cx.notify();
            });
        }).detach();
        ai::Preview::Loading
    }

    /// The message `sent` is on its way: the composer lets go of it, unless the draft changed.
    pub(in crate::window) fn accepted(&mut self, sent: &str, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.prompt.read(cx);
        if files::with_files(&draft.text(cx), draft.attachments().iter().map(|a| a.path.as_path())) != sent { return; }
        self.prompt.update(cx, |prompt, cx| prompt.clear(window, cx));
        // The empty box holds no dictated words.
        self.voice.update(cx, |voice, cx| voice.observe(cx));
        self.thread.update(cx, |thread, cx| thread.scroll_to_bottom(cx));
    }

    pub fn set_prefs(&mut self, person: &Person, cx: &mut Context<Self>) {
        (self.markdown, self.trace, self.reasoning) = (person.chat_markdown, person.chat_trace, person.chat_reasoning);
        // Every entry is measured again where the reader left it.
        self.thread.update(cx, |thread, cx| { let count = thread.count(); thread.splice(0..count, count, cx); });
        cx.notify();
    }

    fn sync_status(&mut self, cx: &mut Context<Self>) {
        // The first moments of a turn, before the brain answers with anything.
        let waiting = self.live.is_none() && matches!(self.transcript.entries.last(), Some(Entry::User { .. }));
        let status = match (self.transcript.running, waiting) {
            (false, _) => ai::PromptStatus::Ready,
            (true, true) => ai::PromptStatus::Submitted,
            (true, false) => ai::PromptStatus::Streaming,
        };
        self.prompt.update(cx, |prompt, cx| prompt.set_status(status, cx));
    }

    fn changed(&mut self, change: Change, cx: &mut Context<Self>) {
        if self.transcript.live.is_empty() { self.live = None; }
        self.thread.update(cx, |thread, cx| match change {
            Change::None => {}
            Change::Reset(count) => thread.reset(count, cx),
            Change::Splice(old, count) => thread.splice(old, count, cx),
            Change::Redraw(at) => thread.remeasure(at, cx),
        });
    }

    /// Runs a command once this view is free: the command's events come back to it.
    fn act(&self, command: impl Into<String>, args: Value, window: &mut Window, cx: &mut Context<Self>) {
        let (app, command) = (self.app.clone(), command.into());
        window.defer(cx, move |window, cx| { let _ = app.update(cx, |app, cx| app.run(&command, args, window, cx)); });
    }

    fn fail(&self, message: String, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.clone();
        window.defer(cx, move |window, cx| { let _ = app.update(cx, |app, cx| app.command_error("chat.send", &message, window, cx)); });
    }

    // ---- input ----------------------------------------------------------------

    fn prompted(&mut self, prompt: &Entity<ai::PromptInput>, event: &ai::PromptEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ai::PromptEvent::Submit { text, attachments } => {
                let text = files::with_files(text, attachments.iter().map(|a| a.path.as_path()));
                // The draft stays until the command says it is on its way: a refusal is a toast.
                // Only the cards are read and sent: typed or pasted text that looks like the list names
                // no file, and a file name the list cannot hold is not cut short.
                if !files::split(&text).1.iter().eq(attachments.iter().map(|a| &a.path)) {
                    return self.fail("The message ends like a list of attached files, or a file has a line break in its name. Change that, then send.".into(), window, cx);
                }
                // Enter sends exactly what the box shows and ends dictation.
                let spoken = self.voice.update(cx, |voice, cx| { voice.cancel(cx); voice.dictated(cx) });
                if !text.is_empty() { self.act("chat.send", json!({ "text": text, "spoken": spoken }), window, cx); }
            }
            ai::PromptEvent::Open(path) => self.act("preview.open", json!({ "path": path }), window, cx),
            ai::PromptEvent::Stop => self.act("chat.stop", json!({}), window, cx),
            ai::PromptEvent::Mic => {
                let app = self.app.clone();
                window.defer(cx, move |window, cx| { let _ = app.update(cx, |app, cx| app.voice_press_chat(window, cx)); });
            }
            ai::PromptEvent::MicMenu { keyboard } => {
                let (app, keyboard) = (self.app.clone(), *keyboard);
                window.defer(cx, move |window, cx| { let _ = app.update(cx, |app, cx| app.voice_mic_menu(keyboard, window, cx)); });
            }
            ai::PromptEvent::MicPick(id) => {
                let (app, id) = (self.app.clone(), id.clone());
                window.defer(cx, move |window, cx| { let _ = app.update(cx, |app, cx| app.voice_mic_pick(&id, window, cx)); });
            }
            // Escape keeps the text and sends nothing.
            ai::PromptEvent::MicStop => self.voice.update(cx, |voice, cx| voice.stop(false, cx)),
            ai::PromptEvent::Menu(command) => self.act(command.to_string(), json!({}), window, cx),
            // In the app's own folder, as the thread keeps the path and a temporary file would not last.
            // shortcut: never pruned; prune with the thread once threads can be deleted.
            ai::PromptEvent::PasteImage(image) => match save_pasted(image) {
                Some(path) => prompt.update(cx, |prompt, cx| prompt.add_attachments(vec![ai::Attachment::from_path(path)], cx)),
                None => self.fail("The pasted image could not be saved.".into(), window, cx),
            },
            ai::PromptEvent::PickFiles => {
                let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Attach".into()) });
                cx.spawn_in(window, async move |this, cx| {
                    let picked = picked.await;
                    let _ = this.update_in(cx, |this, window, cx| match picked {
                        Ok(Ok(Some(paths))) => this.prompt.update(cx, |prompt, cx| {
                            prompt.add_attachments(paths.into_iter().map(ai::Attachment::from_path).collect(), cx);
                            prompt.focus(window, cx);
                        }),
                        Ok(Err(e)) => this.fail(format!("The file picker did not open: {e}"), window, cx),
                        Ok(Ok(None)) | Err(_) => {}
                    });
                }).detach();
            }
        }
    }

    pub(in crate::window) fn toggle_projects(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.menu.take().is_some() { return; }
        let Some(state) = &self.state else { return };
        // The rows and their commands are taken together, so a later state cannot move them apart.
        let picks = project_picks(state);
        let items: Vec<ai::MenuItem> = picks.iter().enumerate().map(|(ix, pick)| ai::MenuItem::new(ix.to_string(), pick.label.clone()).checked(pick.on)).collect();
        let view = cx.new(|cx| ai::Menu::new(items, keyboard, cx));
        window.focus(&view.focus_handle(cx), cx);
        let events = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            this.menu = None;
            cx.notify();
            if let ai::MenuEvent::Select(id) = event
                && let Some(pick) = id.parse().ok().and_then(|ix: usize| picks.get(ix))
            {
                this.act(pick.command, pick.args.clone(), window, cx);
            }
            this.prompt.update(cx, |prompt, cx| prompt.focus(window, cx));
        });
        self.menu = Some(OpenMenu { view, _events: events });
    }

    // ---- header and the row under the input -----------------------------------

    /// The project this thread belongs to, for the surface's header; its menu opens below.
    pub(in crate::window) fn project_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = ai::Tokens::of(cx);
        let s = self.state.as_ref();
        let project = s.map_or("General", |s| s.project.name.as_str()).to_owned();
        let follows = if s.is_none_or(|s| s.follow) { "follows space" } else { "pinned" };
        div().flex().min_w_0()
            .child(ai::Button::new("chat-project").variant(ai::Variant::Ghost).size(ai::ButtonSize::Sm).shrink().label(format!("Project: {project}, {follows}"))
                .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| this.toggle_projects(event.is_keyboard(), window, cx)))
                .child(div().size(u(8.)).flex_none().rounded_full().bg(status_color(s.map_or(Status::Idle, |s| s.project.status))))
                .child(div().min_w_0().truncate().child(project))
                .when(self.width > Width::Compact, |b| b.child(div().flex_none().text_color(t.muted_foreground).child(follows)))
                .child(ai::Icon::new("chevron-down").color(t.muted_foreground)))
            .into_any_element()
    }

    /// Beside the model button: how full the context is.
    fn tools(&self) -> Vec<AnyElement> {
        let Some(used) = self.state.as_ref().and_then(|s| s.usage) else { return vec![] };
        let cached = used.cache_read + used.cache_write;
        vec![div().flex_none().debug_selector(|| "chat-context".into()).child(ai::ContextUsage::new("chat-context").size(ai::ButtonSize::Sm).usage(ai::Usage {
            used: used.input + cached, max: (used.window > 0).then_some(used.window),
            input: used.input, output: used.output, cached, ..Default::default()
        })).into_any_element()]
    }

    /// The project list, under the header, over a layer that takes a press outside it.
    fn menu_layer(&self) -> Option<AnyElement> {
        let open = self.menu.as_ref()?;
        Some(div().absolute().inset_0()
            .child(div().absolute().inset_0().occlude().on_any_mouse_down(|_, window, _| window.prevent_default()))
            .child(div().absolute().left(u(8.)).right(u(8.)).top(u(2.)).flex()
                .child(div().id("chat-menu").max_w_full().max_h(u(280.)).overflow_y_scroll().child(open.view.clone())))
            .into_any_element())
    }

    // ---- transcript -----------------------------------------------------------

    /// What a brain or the person wrote.
    fn text(&mut self, ix: usize, text: &str, cx: &mut Context<Self>) -> AnyElement {
        let state = self.texts.entry(ix).or_insert_with(|| ai::markdown(text, cx)).clone();
        self.response(&state, cx)
    }

    fn response(&self, state: &Entity<TextViewState>, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let link = this.clone();
        let (folder, known) = (self.state.as_ref().and_then(|s| s.folder.clone()), self.files.clone());
        let response = ai::MessageResponse::new(state)
            .on_link(move |url, window, cx| {
                link.update(cx, |this, cx| {
                    if url.starts_with("https://") || url.starts_with("http://") {
                        this.act("canvas.pane_new", json!({"kind": "browser", "url": url}), window, cx);
                    // Looked up again: the text of a link is the brain's.
                    } else if let Some(path) = this.state.as_ref().and_then(|s| s.folder.as_deref()).and_then(|folder| file_in(folder, url)) {
                        this.act("preview.open", json!({"path": path}), window, cx);
                    }
                }).ok();
            })
            .files(move |token| {
                let folder = folder.as_deref()?;
                known.borrow_mut().entry(token.to_owned())
                    .or_insert_with(|| file_in(folder, token).map(|p| p.display().to_string().into())).clone()
            })
            .on_download(move |name, text, window, cx| { this.update(cx, |this, cx| this.download(name, text.to_owned(), window, cx)).ok(); });
        if self.markdown { response } else { response.plain() }.into_any_element()
    }

    /// Asks where to save a code block or table, then writes it.
    fn download(&mut self, name: &str, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_new_path(&mods::home(), Some(name));
        cx.spawn_in(window, async move |this, cx| {
            let error = match picked.await {
                Ok(Ok(Some(path))) => match cx.background_executor().spawn(async move { std::fs::write(path, text) }).await {
                    Ok(()) => return,
                    Err(e) => format!("The file was not saved: {e}"),
                },
                Ok(Err(e)) => format!("The save dialog did not open: {e}"),
                Ok(Ok(None)) | Err(_) => return,
            };
            let _ = this.update_in(cx, |this, window, cx| this.fail(error, window, cx));
        }).detach();
    }

    /// A part of the answer that is not text, as wide as the text around it.
    fn part(ix: usize, body: AnyElement) -> AnyElement { Self::message(ix, ai::Role::Assistant, body).into_any_element() }

    fn message(ix: usize, role: ai::Role, text: AnyElement) -> ai::Message {
        ai::Message::new(("chat-message", ix), role).child(ai::MessageContent::new(role).child(text))
    }

    fn assistant(&mut self, ix: usize, text: String, cx: &mut Context<Self>) -> AnyElement {
        let body = self.text(ix, &text, cx);
        // The actions belong to the whole answer, so they wait for its last part.
        let last = !self.transcript.joined(ix + 1) && !(self.transcript.running && ix + 1 >= self.transcript.entries.len());
        Self::message(ix, ai::Role::Assistant, body)
            .when(last, |m| m.child(ai::MessageActions::new().child(ai::MessageAction::new(("chat-copy", ix), "copy-lucide").label("Copy").tooltip("Copy")
                .on_click(move |_, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()))))))
            .into_any_element()
    }

    /// The user's message: its files, then the bubble. The copy button shows on hover, and hangs
    /// into the gap under the bubble, so it takes no room; the group spans both and the gap between
    /// them, so the pointer can reach it.
    fn user(&mut self, ix: usize, text: &str, cx: &mut Context<Self>) -> AnyElement {
        let (typed, paths) = files::split(text);
        let cards = (!paths.is_empty()).then(|| {
            // Ids that stay the same between draws, which hover and focus hang on.
            let items = paths.into_iter().enumerate().map(|(n, path)| ai::Attachment { id: format!("sent-{ix}-{n}").into(), ..ai::Attachment::from_path(path) });
            let (previews, open) = (cx.weak_entity(), cx.weak_entity());
            ai::Attachments::new(items).end()
                .previews(Rc::new(move |file, cx| previews.update(cx, |this, cx| this.preview(&file.path, cx)).unwrap_or_default()))
                .on_open(move |file, window, cx| { open.update(cx, |this, cx| this.act("preview.open", json!({ "path": file.path }), window, cx)).ok(); })
        });
        let message = ai::Message::new(("chat-message", ix), ai::Role::User).children(cards);
        if typed.is_empty() { return message.into_any_element(); }
        // The person's own words, as typed: line breaks kept, nothing read as markdown.
        let state = self.texts.entry(ix).or_insert_with(|| ai::markdown(typed, cx));
        let body = ai::MessageResponse::new(state).plain();
        let group = SharedString::from(format!("chat-user-{ix}"));
        let copied = typed.to_owned();
        message
            .child(div().group(group.clone()).flex().flex_col().items_end().gap(u(6.)).max_w_full().min_w_0().mb(u(-24.))
                .child(div().debug_selector(move || format!("chat-user-bubble-{ix}")).max_w_full().child(ai::MessageContent::new(ai::Role::User).child(body)))
                .child(div().debug_selector(move || format!("chat-user-copy-{ix}")).child(ai::MessageAction::new(("chat-copy", ix), "copy-lucide")
                    .label("Copy").tooltip("Copy").reveal(group)
                    .on_click(move |_, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(copied.clone()))))))
            .into_any_element()
    }

    /// Gives the composer the messages Up and Down walk.
    fn sync_history(&self, window: &mut Window, cx: &mut Context<Self>) {
        let history = self.transcript.entries.iter()
            .filter_map(|e| match e { Entry::User { text } => Some(SharedString::from(files::split(text).0.to_owned())), _ => None }).collect();
        self.prompt.update(cx, |prompt, cx| prompt.set_history(history, window, cx));
    }

    /// A card the person can fold: open or closed as they left it, else `default`.
    fn card(&self, ix: usize, title: String, state: ai::ToolState, default: bool, cx: &mut Context<Self>) -> ai::Tool {
        let this = cx.weak_entity();
        ai::Tool::new(("chat-card", ix)).title(title).state(state).open(self.open.get(&ix).copied().unwrap_or(default))
            .on_toggle(move |open, _, cx| { this.update(cx, |this, cx| { this.open.insert(ix, open); cx.notify(); }).ok(); })
    }

    /// A helper agent that started: its pane is one click away.
    fn helper(&self, ix: usize, terminal: &str, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let pane = terminal.to_owned();
        let muted = ai::Tokens::of(cx).muted_foreground;
        div().flex().child(ai::Button::new(("chat-helper", ix)).variant(ai::Variant::Outline).size(ai::ButtonSize::Sm).shrink()
            .label(format!("Show {name}")).tooltip("Show its pane")
            .on_click(cx.listener(move |this, _, window, cx| this.act("pane.focus", json!({"pane": pane}), window, cx)))
            .child(ai::Icon::new("bot"))
            .child(div().min_w_0().truncate().child(name.to_owned()))
            .child(div().flex_none().text_color(muted).child(terminal.to_owned()))).into_any_element()
    }

    fn approval(&self, ix: usize, id: &str, tool: &str, detail: &str, state: ApprovalState, cx: &mut Context<Self>) -> AnyElement {
        let (this, id, t) = (cx.weak_entity(), id.to_owned(), ai::Tokens::of(cx));
        // `act` lists what will happen in words; another tool shows its command as written.
        let act = tool == "act";
        // Wraps, unlike a code block: nobody should approve a command whose end is out of sight.
        // No box of its own, so it lines up with the title.
        let detail = (!detail.is_empty()).then(|| div().id(("chat-detail", ix)).max_h(u(200.)).overflow_y_scroll()
            .text_color(t.foreground).text_size(u(13.)).line_height(u(20.))
            .when(!act, |d| d.font_family(t.font_mono.clone()))
            .children(detail.lines().map(|line| div().child(line.to_owned()))));
        let title = if act { ai::Sentence::new().text("Allow the orchestrator to do this?") }
            else { ai::Sentence::new().text("Allow the orchestrator to use ").code(tool.to_owned()).text("?") };
        ai::Confirmation::new(("chat-approval", ix))
            .state(match state {
                ApprovalState::Pending => ai::ConfirmationState::Requested,
                ApprovalState::Allowed => ai::ConfirmationState::Accepted,
                ApprovalState::Denied => ai::ConfirmationState::Rejected,
            })
            .title(title)
            .children(detail)
            .action("always", "Always allow", ai::Variant::Ghost).action("deny", "Deny", ai::Variant::Outline).action("allow", "Allow", ai::Variant::Default)
            .on_action(move |decision, window, cx| {
                this.update(cx, |this, cx| this.act("chat.approve", json!({"id": id, "decision": decision.as_ref()}), window, cx)).ok();
            })
            .into_any_element()
    }

    /// The brain's choices. One question that takes one answer is sent by pressing it; otherwise
    /// the button under them sends what is pressed. Typing in the composer answers in own words.
    fn question(&self, ix: usize, id: &str, questions: &[Asked], answers: Option<&[Vec<String>]>, cx: &mut Context<Self>) -> AnyElement {
        let picked = self.picked.get(&ix);
        let asks = questions.iter().enumerate().map(|(n, q)| ai::Question {
            text: q.text.clone().into(), multi: q.multi,
            options: q.options.iter().map(|o| (o.label.clone().into(), o.description.clone().into())).collect(),
            picked: picked.and_then(|p| p.get(n)).into_iter().flatten().map(|l| l.clone().into()).collect(),
        }).collect();
        let card = ai::Questions::new(("chat-question", ix), asks);
        if let Some(answers) = answers {
            return card.done(answers.iter().map(|a| a.join(", ").into()).collect()).into_any_element();
        }
        let direct = matches!(questions, [only] if !only.multi);
        let multi: Vec<bool> = questions.iter().map(|q| q.multi).collect();
        let (this, send, id, sent) = (cx.weak_entity(), cx.weak_entity(), id.to_owned(), id.to_owned());
        let card = card.on_pick(move |n, label, window, cx| {
            let label = label.to_string();
            this.update(cx, |this, cx| {
                if direct { return this.act("chat.answer", json!({"id": id, "answers": [[label]]}), window, cx); }
                let picks = this.picked.entry(ix).or_insert_with(|| vec![vec![]; multi.len()]);
                choose(&mut picks[n], multi[n], label);
                cx.notify();
            }).ok();
        });
        if direct { return card.into_any_element(); }
        card.on_send(move |window, cx| {
            send.update(cx, |this, cx| {
                let Some(answers) = this.picked.get(&ix) else { return };
                this.act("chat.answer", json!({"id": sent, "answers": answers}), window, cx);
            }).ok();
        }).into_any_element()
    }

    /// What the turn thought and did, as one line.
    fn trace(&self, ix: usize, trace: &Trace, cx: &mut Context<Self>) -> AnyElement {
        // Once the reply streams, the line is done: the reply shows what happens.
        let running = self.transcript.working(ix, trace);
        let reasoning = if self.reasoning == Fold::Hidden { vec![] } else { trace.paragraphs() };
        let this = cx.weak_entity();
        ai::Trace::new(("chat-trace", ix), trace.label(running)).running(running).line(self.trace != Fold::Hidden)
            .open(self.open.get(&ix).copied().unwrap_or(self.trace == Fold::Expanded))
            .steps(trace.lines(running)).reasoning(reasoning, self.reasoning == Fold::Expanded)
            .on_toggle(move |open, _, cx| { this.update(cx, |this, cx| {
                this.open.insert(ix, open);
                this.thread.update(cx, |thread, cx| thread.remeasure(ix, cx));
                cx.notify();
            }).ok(); })
            .into_any_element()
    }

    /// A helper's report: plain text only. A screenshot path opens as an image pane.
    fn verify(&self, ix: usize, check: &str, ok: bool, shots: &[String], steps: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let t = ai::Tokens::of(cx);
        let state = if ok { ai::ToolState::OutputAvailable } else { ai::ToolState::OutputError };
        let shots_row = div().flex().flex_wrap().gap(u(8.)).children(shots.iter().enumerate().map(|(j, path)| {
            let open = path.clone();
            let name = std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
            ai::Button::new(ElementId::Name(format!("chat-shot-{ix}-{j}").into())).variant(ai::Variant::Outline).size(ai::ButtonSize::Sm).shrink().label(format!("Open {path}"))
                .on_click(cx.listener(move |this, _, window, cx| this.act("canvas.pane_new", json!({"kind":"file","path":open}), window, cx)))
                .child(ai::Icon::new("image")).child(div().min_w_0().truncate().child(name))
        }));
        self.card(ix, check.to_owned(), state, true, cx)
            .children(steps.map(|s| div().text_size(u(14.)).line_height(u(20.)).child(s.to_owned())))
            .child(if shots.is_empty() {
                div().text_size(u(12.)).text_color(t.destructive).child("No screenshot attached: no evidence")
            } else { shots_row })
            .into_any_element()
    }

    fn error(&self, ix: usize, message: &str, fix: Option<&str>, action: Option<&Fix>, cx: &mut Context<Self>) -> AnyElement {
        let muted = ai::Tokens::of(cx).muted_foreground;
        div().flex().flex_col().gap(u(8.)).text_size(u(14.)).line_height(u(20.))
            .child(ai::ToolSection::new("Error").error(message.to_owned()))
            .children(fix.map(|f| div().text_color(muted).child(f.to_owned())))
            .children(action.cloned().map(|action| div().flex()
                .child(ai::Button::new(("chat-fix", ix)).variant(ai::Variant::Outline).size(ai::ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, window, cx| this.act(action.command.clone(), action.args.clone(), window, cx)))
                    .child(action.label))))
            .into_any_element()
    }

    fn item(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = self.transcript.entries.get(ix).cloned() else { return self.tail(ix, cx) };
        match entry {
            Entry::User { text } => self.user(ix, &text, cx),
            Entry::Assistant { text } => self.assistant(ix, text, cx),
            // Folded into the trace before they get here.
            Entry::Tool { .. } | Entry::Reasoning { .. } => div().into_any_element(),
            Entry::Trace(trace) => Self::part(ix, self.trace(ix, &trace, cx)),
            Entry::Report { line } => Self::part(ix, ai::Activity::new(("chat-report", ix), "bot", line).into_any_element()),
            Entry::Question { id, questions, answers } => Self::part(ix, self.question(ix, &id, &questions, answers.as_deref(), cx)),
            Entry::Helper { terminal, name } => Self::part(ix, self.helper(ix, &terminal, &name, cx)),
            Entry::Approval { id, tool, detail, state } => Self::part(ix, self.approval(ix, &id, &tool, &detail, state, cx)),
            Entry::Verify { check, ok, shots, steps } => Self::part(ix, self.verify(ix, &check, ok, &shots, steps.as_deref(), cx)),
            Entry::Notice { text } => ai::Checkpoint::new(("chat-notice", ix)).label(text).into_any_element(),
            Entry::Act { id, line, failed, detail } => Self::part(ix, self.act_line(ix, &id, line, failed, detail, cx)),
            Entry::Error { message, fix, action } => Self::part(ix, self.error(ix, &message, fix.as_deref(), action.as_ref(), cx)),
        }
    }

    /// The one muted line an action leaves, with Undo on the latest.
    fn act_line(&self, ix: usize, id: &str, line: String, failed: bool, detail: String, cx: &mut Context<Self>) -> AnyElement {
        let undo = self.state.as_ref().is_some_and(|s| s.undo.as_deref() == Some(id));
        let this = cx.weak_entity();
        ai::Activity::new(("chat-act", ix), if failed { "circle-x" } else { "check-lucide" }, line)
            .failed(failed).detail(detail)
            .when(undo, |a| a.action("Undo", move |window, cx| { this.update(cx, |this, cx| this.act("chat.undo", json!({}), window, cx)).ok(); }))
            .into_any_element()
    }

    /// The reply being streamed, or "Thinking…" before anything of the turn shows.
    fn tail(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let body = match &self.live {
            Some(live) => self.response(live, cx),
            None if self.trace != Fold::Hidden && self.transcript.trace_at().is_some() => return div().into_any_element(),
            None => ai::Shimmer::new("Thinking…").id("chat-thinking").into_any_element(),
        };
        Self::message(ix, ai::Role::Assistant, body).into_any_element()
    }

    fn empty(&self) -> impl IntoElement {
        let no_brain = self.state.as_ref().is_some_and(|s| s.brain.is_none());
        ai::ConversationEmptyState::new().title("What should happen on the canvas?").description(if no_brain {
            "No brain is set up. Install an agent CLI, or add an API under [brains] in config.toml."
        } else {
            "It reads every pane and starts helpers you can watch."
        })
    }

    /// Ways to begin, wrapped so none is cut off at the edge.
    fn suggestions(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        div().flex_none().w_full().max_w(u(COLUMN)).mx_auto().px(u(side(self.width))).child(ai::Suggestions::new("chat-examples").wrap().children(EXAMPLES.iter().enumerate().map(|(i, example)| {
            let this = this.clone();
            ai::Suggestion::new(("chat-example", i), *example)
                .on_click(move |text, window, cx| { this.update(cx, |this, cx| this.act("chat.send", json!({"text": text.as_ref()}), window, cx)).ok(); })
        }))).into_any_element()
    }
}

/// Presses `label` on one question: its only choice, or one of several.
fn choose(picks: &mut Vec<String>, multi: bool, label: String) {
    if let Some(at) = picks.iter().position(|p| *p == label) { picks.remove(at); return; }
    if !multi { picks.clear(); }
    picks.push(label);
}

impl Render for ChatPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = ai::Tokens::of(cx);
        let asking = self.transcript.entries.iter().any(|e| matches!(e, Entry::Question { answers: None, .. }));
        if std::mem::replace(&mut self.asking, asking) != asking {
            let text = if asking { "Type your own answer" } else { "Ask the orchestrator" };
            self.prompt.update(cx, |prompt, cx| prompt.set_placeholder(text, window, cx));
        }
        if std::mem::take(&mut self.history_stale) { self.sync_history(window, cx); }
        let (rows, joins, measured) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let conversation = ai::Conversation::new("chat-thread", &self.thread, move |ix, _, _, cx| {
                rows.update(cx, |this, cx| this.item(ix, cx)).unwrap_or_else(|_| div().into_any_element())
            })
            .joined(move |ix, cx| joins.upgrade().is_some_and(|this| this.read(cx).transcript.joined(ix)))
            .empty(self.empty());
        div().size_full().min_h_0().relative().flex().flex_col().bg(t.background).text_color(t.foreground).font_family(t.font_sans.clone())
            // `[keys."mod:chat"]` bindings from when the chat was a mod keep working.
            .key_context("Mod mod = chat")
            .child(gpui_base::TextSelectionLayer)
            // The layout follows the pane's own width: a dock, a tile or any size on the canvas.
            .child(canvas(move |bounds, window, cx| {
                let width = Width::of(bounds.size.width, window.rem_size());
                let changed = measured.update(cx, |this, cx| {
                    let changed = std::mem::replace(&mut this.width, width) != width;
                    if changed { this.prompt.update(cx, |prompt, cx| prompt.set_width(width, cx)); }
                    changed
                }).unwrap_or(false);
                if changed { window.request_animation_frame(); }
            }, |_, _, _, _| {}).absolute().inset_0())
            .child(conversation)
            .when(self.transcript.len() == 0, |d| d.child(self.suggestions(cx)))
            .child(div().debug_selector(|| "chat-composer".into()).flex_none().w_full().max_w(u(COLUMN)).mx_auto().px(u(side(self.width))).pt(u(8.)).pb(u(4.)).child(self.prompt.clone()))
            .children(self.menu_layer())
    }
}

/// Saves a pasted picture for the thread to point at.
fn save_pasted(image: &gpui::Image) -> Option<PathBuf> {
    let dir = mods::app_dir().join("chat-attachments");
    std::fs::create_dir_all(&dir).ok()?;
    crate::terminal::save_image_in(image, &dir)
}

#[cfg(test)]
mod tests {
    use super::{ApprovalState, Change, Entry, Event, Transcript, choose, file_in, model_menu, trigger};
    use crate::brain::catalog::{Access, Kind, Model, ModelGroup};
    use crate::chat::{BrainInfo, BrainKind, ChatState, ThreadRow};
    use crate::programs::{Note, Tone};
    use crate::thread::{ProjectSlug, Status};
    use ai_elements as ai;
    use serde::Deserialize;
    use serde_json::{Value, json};
    use crate::chat::entry_json;
    use crate::thread::{Decision, Entry as Stored};

    fn group(brain: &str, label: &str, access: Access, models: &[&str]) -> ModelGroup {
        let models = models.iter().map(|name| {
            let id = name.to_lowercase().replace(' ', "-");
            Model { default: false, last: id.contains("fable"), note: id.contains("fable").then(|| Note { text: "Credits".into(), tone: Tone::Info }), id, name: (*name).into(), effort: None }
        }).collect();
        ModelGroup { brain: brain.into(), label: label.into(), kind: Kind::Cli, icon: None, tint: false, access, models }
    }

    fn state(current: &str, model: &str, groups: Vec<ModelGroup>, efforts: &[&str]) -> ChatState {
        let brain = groups.iter().find(|g| g.brain == current).map(|g| BrainInfo { name: g.brain.clone(), label: g.label.clone(), icon: None, kind: BrainKind::Cli });
        ChatState {
            brain, brains: vec![], model: model.into(), model_groups: groups, effort: String::new(), applied_effort: None,
            efforts: efforts.iter().map(|e| (*e).into()).collect(), effort_notes: [("max".to_owned(), Note { text: "Much".into(), tone: Tone::Warning })].into(),
            project: ThreadRow { slug: ProjectSlug::general(), id: crate::thread::ThreadId::main(), name: "General".into(), status: Status::Idle }, threads: vec![],
            follow: true, running: false, steer: true, usage: None, undo: None, folder: None,
        }
    }

    fn labels(rows: &[ai::MenuItem]) -> Vec<&str> { rows.iter().map(|r| r.label.as_ref()).filter(|l| !l.is_empty()).collect() }

    #[test]
    fn models_are_grouped_by_maker_with_the_last_ones_ending_their_group() {
        let s = state("b", "opus-5", vec![
            group("a", "Claude Code", Access::Ready, &["Fable 5", "Opus 5"]),
            group("x", "Codex", Access::SignedOut, &[]),
            group("o", "Codex", Access::Ready, &["GPT 6", "o3 mini"]),
            group("b", "Claude API", Access::Ready, &["Opus 5"]),
            group("c", "local", Access::Ready, &["Nova"]),
            group("k", "OpenAI API", Access::NeedsKey, &[]),
        ], &["low", "xhigh", "max"]);
        let (rows, picks) = model_menu(&s);
        // A separator has no label.
        let listed: Vec<&str> = rows.iter().take_while(|r| r.label != "Effort").map(|r| r.label.as_ref()).collect();
        assert_eq!(listed, ["GPT 6", "o3 mini", "", "Opus 5", "Opus 5", "Fable 5", "", "Codex default model", "Nova", ""]);
        assert_eq!(rows.iter().filter(|r| r.selected).map(|r| r.source.as_deref()).collect::<Vec<_>>(), [Some("via Claude API")]);
        assert_eq!(rows.iter().filter_map(|r| r.digit).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6, 7]);
        // Badges come from the data alone.
        assert_eq!(rows.iter().filter_map(|r| r.badge.as_ref().map(|b| (r.label.as_ref(), b.text.as_ref()))).collect::<Vec<_>>(), [("Fable 5", "Credits")]);
        let effort = rows.iter().find(|r| r.label == "Effort").unwrap();
        assert_eq!(labels(&effort.submenu)[1..], ["Low", "xHigh", "Max"]);
        assert_eq!(effort.submenu.last().unwrap().badge.as_ref().map(|b| (b.text.as_ref(), b.warning)), Some(("Much", true)));
        let commands: Vec<_> = picks.iter().map(|p| (p.command, p.args.clone())).collect();
        assert_eq!(commands[0], ("chat.brain", json!({"name": "o", "model": "gpt-6"})));
        assert!(commands.contains(&("chat.effort", json!({"effort": "max"}))));
        assert_eq!(commands[commands.len() - 2..], [("chat.hello", json!({})), ("chat.api_key", json!({"name": "k"}))]);
    }

    #[test]
    fn the_effort_word_is_the_makers() {
        let at = |model: &str| {
            let mut s = state("a", model, vec![group("a", "Agent", Access::Ready, &["Opus 5", "GPT 6"])], &["xhigh"]);
            s.effort = "xhigh".into();
            trigger(&s).effort
        };
        assert_eq!((at("opus-5").as_deref(), at("gpt-6").as_deref()), (Some("xHigh"), Some("Extra high")));
    }

    #[test]
    fn only_nine_rows_take_a_digit_and_no_effort_means_no_row() {
        let names: Vec<String> = (0..12).map(|n| format!("m{n}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (rows, _) = model_menu(&state("a", "m0", vec![group("a", "Codex", Access::Ready, &names)], &[]));
        assert_eq!(rows.len(), 12);
        assert_eq!(rows.iter().filter_map(|r| r.digit).collect::<Vec<_>>(), (1..=9).collect::<Vec<_>>());
    }

    #[test]
    fn an_unpicked_effort_shows_the_level_the_model_runs_at() {
        let mut listed = group("a", "Claude Code", Access::Ready, &["Opus 5", "Haiku 5"]);
        listed.models[0].effort = Some("high".into());
        let shown = |model: &str, picked: &str, applied: Option<&str>| {
            let mut s = state("a", model, vec![listed.clone()], &["low", "high"]);
            s.effort = picked.into();
            s.applied_effort = applied.map(str::to_owned);
            let ticked: Vec<String> = model_menu(&s).0.iter().flat_map(|r| &r.submenu).filter(|r| r.selected).map(|r| r.label.to_string()).collect();
            (trigger(&s).effort, ticked)
        };
        assert_eq!(shown("opus-5", "", None), (Some("High".into()), vec!["High".into()]));
        assert_eq!(shown("opus-5", "", Some("low")), (Some("Low".into()), vec!["Low".into()]));
        assert_eq!(shown("opus-5", "high", Some("low")), (Some("High".into()), vec!["High".into()]));
        // A model whose level is not known goes by its name alone.
        assert_eq!(shown("haiku-5", "", None), (None, vec![]));
    }

    #[test]
    fn the_button_names_the_model_and_its_effort() {
        let groups = || vec![group("a", "Claude Code", Access::Ready, &["Opus 5"])];
        let mut s = state("a", "opus-5", groups(), &["medium"]);
        s.effort = "medium".into();
        let t = trigger(&s);
        assert_eq!((t.name.as_str(), t.effort.as_deref(), t.label.as_str()), ("Opus 5", Some("Medium"), "Model: Opus 5, Claude Code, effort Medium"));
        assert_eq!(trigger(&state("a", "opus-5", groups(), &[])).effort, None);
    }

    fn event(name: &str, args: Value) -> Event { Event::deserialize(&json!({"name": name, "args": args})).unwrap() }
    fn entry(e: Value) -> Event { event("entry", json!({"entry": e})) }

    #[test]
    fn every_stored_entry_reads_as_a_pane_entry() {
        let stored = [
            Stored::User { text: "hi".into() },
            Stored::Assistant { text: "hello".into(), brain: "claude".into() },
            Stored::Tool { name: "Bash".into(), summary: "ls".into(), ok: None },
            Stored::Approval { tool: "Bash".into(), detail: "git push".into(), decision: Decision::Denied },
            Stored::Helper { pane: "t2".into(), name: "reviewer".into(), task: "review".into() },
            Stored::Verification { summary: "login".into(), ok: true, evidence: vec!["/tmp/a.png".into()], steps: None },
            Stored::Unverified { helper: "tester".into() },
            Stored::Switched { from: "claude".into(), to: "codex".into() },
            Stored::Report { line: "login-test finished".into() },
            Stored::Reasoning { text: "look first".into(), seconds: 2 },
            Stored::Act { id: "act-1".into(), line: "Opened terminal".into(), failed: false, detail: String::new() },
        ];
        let read: Vec<Entry> = stored.iter().enumerate().map(|(i, e)| Entry::deserialize(&entry_json(e, i)).unwrap()).collect();
        assert_eq!(read[0], Entry::User { text: "hi".into() });
        assert_eq!(read[2], Entry::Tool { id: None, name: "Bash".into(), input: None, summary: "ls".into(), ok: None });
        assert_eq!(read[3], Entry::Approval { id: "h3".into(), tool: "Bash".into(), detail: "git push".into(), state: ApprovalState::Denied });
        assert_eq!(read[4], Entry::Helper { terminal: "t2".into(), name: "reviewer".into() });
        assert_eq!(read[5], Entry::Verify { check: "login".into(), ok: true, shots: vec!["/tmp/a.png".into()], steps: None });
        assert!(matches!((&read[6], &read[7]), (Entry::Notice { .. }, Entry::Notice { .. })));
        assert_eq!(read[8], Entry::Report { line: "login-test finished".into() });
        assert_eq!(read[9], Entry::Reasoning { text: "look first".into(), seconds: 2 });
        assert!(Entry::deserialize(&json!({"kind":"video"})).is_err());
    }

    #[test]
    fn deltas_change_only_the_last_item() {
        let mut t = Transcript::default();
        assert_eq!(t.apply(entry(json!({"kind":"user","text":"hi"}))), Change::Splice(0..0, 1));
        assert_eq!(t.apply(event("turn", json!({"running":true}))), Change::Splice(1..1, 1));
        // The "Thinking…" item becomes the reply in place.
        assert_eq!(t.apply(event("delta", json!({"text":"Let "}))), Change::Redraw(1));
        assert_eq!(t.apply(event("delta", json!({"text":"me."}))), Change::Redraw(1));
        assert_eq!((t.len(), t.live.as_str()), (2, "Let me."));
        assert_eq!(t.apply(entry(json!({"kind":"assistant","text":"Let me."}))), Change::Splice(1..2, 2));
        assert_eq!((t.len(), t.live.as_str()), (3, ""));
        assert_eq!(t.apply(event("turn", json!({"running":false}))), Change::Splice(2..3, 0));
        assert_eq!(t.apply(event("turn", json!({"running":false}))), Change::None);
    }

    #[test]
    fn a_result_and_an_answer_update_their_entry() {
        let mut t = Transcript::default();
        t.apply(entry(json!({"kind":"tool","id":"tool-1","name":"Bash","summary":"ls","ok":null})));
        t.apply(entry(json!({"kind":"approval","id":"a1","tool":"Bash","detail":"rm","state":"pending"})));
        assert_eq!(t.apply(entry(json!({"kind":"tool","id":"tool-1","name":"Bash","input":"ls","summary":"a b","ok":true}))), Change::Redraw(0));
        assert_eq!(t.apply(entry(json!({"kind":"approval","id":"a1","tool":"Bash","detail":"rm","state":"allowed"}))), Change::Redraw(1));
        t.apply(entry(json!({"kind":"question","id":"q1","questions":[],"answers":null})));
        assert_eq!(t.apply(entry(json!({"kind":"question","id":"q1","questions":[],"answers":[["Yes"]]}))), Change::Redraw(2));
        assert_eq!(t.len(), 3);
        assert_eq!(t.apply(event("history", json!({"entries":[]}))), Change::Reset(0));
    }

    fn traced(t: &Transcript) -> &super::Trace {
        match &t.entries[t.trace_at().unwrap()] { Entry::Trace(trace) => trace, other => panic!("{other:?}") }
    }

    #[test]
    fn a_turn_has_one_trace_that_says_what_is_happening_and_then_what_it_did() {
        let mut t = Transcript::default();
        t.apply(entry(json!({"kind":"user","text":"hi"})));
        t.apply(event("turn", json!({"running":true})));
        assert_eq!(t.apply(event("thought", json!({"text":"Look "}))), Change::Splice(1..2, 2));
        assert_eq!(traced(&t).label(true), "Thinking…");
        t.apply(entry(json!({"kind":"reasoning","text":"**Look** first.\n\nThen act.","seconds":4})));
        t.apply(entry(json!({"kind":"tool","id":"tool-1","name":"Read pane","summary":"t2","ok":null})));
        assert_eq!(traced(&t).label(true), "Read pane t2");
        t.apply(event("progress", json!({"id":"tool-1","text":"line 4"})));
        assert_eq!(traced(&t).label(true), "Read pane line 4");
        t.apply(entry(json!({"kind":"tool","id":"tool-2","name":"Bash","summary":"ls","ok":null})));
        t.apply(entry(json!({"kind":"tool","id":"tool-2","name":"Bash","input":"ls","summary":"denied","ok":false})));
        assert_eq!(traced(&t).label(false), "Thought for 4 s, 2 steps");
        assert_eq!(traced(&t).paragraphs(), ["Look first.", "Then act."]);
        let states: Vec<_> = traced(&t).lines(false).into_iter().map(|s| (s.text.to_string(), s.state)).collect();
        assert_eq!(states, [("Read pane t2".to_owned(), ai::StepState::Done), ("Bash ls: denied".to_owned(), ai::StepState::Failed)]);
        assert_eq!(t.entries.iter().filter(|e| matches!(e, Entry::Trace(_))).count(), 1);
        // A turn that answers a report starts its own too.
        t.apply(event("turn", json!({"running":false})));
        t.apply(entry(json!({"kind":"report","line":"fix finished"})));
        t.apply(event("turn", json!({"running":true})));
        assert_eq!(t.trace_at(), None);
        // The next turn starts its own, and a reload folds the same way.
        t.apply(entry(json!({"kind":"user","text":"again"})));
        assert_eq!(t.trace_at(), None);
        t.apply(event("plan", json!({"steps":[{"text":"Open a terminal","state":"running"}]})));
        assert_eq!((traced(&t).label(true).as_str(), traced(&t).label(false).as_str()), ("Open a terminal", "Planned"));
        t.apply(event("turn", json!({"running":false})));
        t.apply(event("history", json!({"entries":[{"kind":"user","text":"hi"},{"kind":"reasoning","text":"a","seconds":0},{"kind":"tool","name":"Bash","summary":"ls","ok":null}]})));
        assert_eq!((t.len(), traced(&t).label(false).as_str()), (2, "Thought, 1 step"));
    }

    #[test]
    fn a_question_takes_one_choice_or_several() {
        let mut picks = vec![];
        choose(&mut picks, false, "a".into());
        choose(&mut picks, false, "b".into());
        assert_eq!(picks, ["b"]);
        choose(&mut picks, true, "a".into());
        assert_eq!(picks, ["b", "a"]);
        choose(&mut picks, true, "b".into());
        assert_eq!(picks, ["a"]);
    }

    #[test]
    fn only_files_inside_the_threads_folder_become_links() {
        let root = std::env::temp_dir().join(format!("canopy-files-{}", std::process::id()));
        let folder = root.join("project");
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/main.rs"), "").unwrap();
        std::fs::write(folder.join("Makefile"), "").unwrap();
        std::fs::write(root.join("secret.txt"), "").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("secret.txt"), folder.join("out.txt")).unwrap();
        let found = folder.join("src/main.rs").canonicalize().unwrap();
        for token in ["src/main.rs", "src/main.rs:12", "src/main.rs:12:4", "./src/main.rs"] {
            assert_eq!(file_in(&folder, token), Some(found.clone()), "{token}");
        }
        let outside = root.join("secret.txt").display().to_string();
        for token in ["../secret.txt", "out.txt", outside.as_str(), "src", "src/", "missing.rs", "Makefile", "cargo test", "", "https://example.com/src/main.rs", "src/\nmain.rs", "rm -rf ./src"] {
            assert_eq!(file_in(&folder, token), None, "{token:?}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_decided_card_is_not_rewritten_by_a_later_request_with_its_id() {
        let mut t = Transcript::default();
        let approval = |state: &str| entry(json!({"kind":"approval","id":"1","tool":"Bash","detail":"rm","state":state}));
        let question = |answers: Value| entry(json!({"kind":"question","id":"1","questions":[],"answers":answers}));
        for e in [approval("pending"), approval("allowed"), question(json!(null)), question(json!([["Yes"]]))] { t.apply(e); }
        t.apply(approval("pending"));
        t.apply(question(json!(null)));
        assert_eq!(t.len(), 4);
        assert!(matches!(&t.entries[0], Entry::Approval { state: ApprovalState::Allowed, .. }));
        assert!(matches!(&t.entries[1], Entry::Question { answers: Some(_), .. }));
    }

    #[test]
    fn a_result_finds_its_step_after_a_message_sent_mid_turn() {
        let mut t = Transcript::default();
        t.apply(entry(json!({"kind":"user","text":"hi"})));
        t.apply(event("turn", json!({"running":true})));
        let step = |ok: Value, summary: &str| entry(json!({"kind":"tool","id":"tool-1","name":"Bash","summary":summary,"ok":ok}));
        t.apply(step(json!(null), "ls"));
        t.apply(entry(json!({"kind":"user","text":"also"})));
        t.apply(event("progress", json!({"id":"tool-1","text":"line 4"})));
        t.apply(step(json!(false), "denied"));
        let traces: Vec<_> = t.entries.iter().filter_map(|e| match e { Entry::Trace(t) => Some(t), _ => None }).collect();
        assert_eq!(traces.len(), 1);
        assert_eq!(traces[0].lines(false)[0].state, ai::StepState::Failed);
    }

    #[test]
    fn a_failed_step_says_why_after_a_colon() {
        let line = |events: &[Value]| {
            let mut t = Transcript::default();
            for e in events { t.apply(entry(e.clone())); }
            traced(&t).lines(false)[0].text.to_string()
        };
        let step = |id: Value, name: &str, summary: &str, ok: Value| json!({"kind":"tool","id":id,"name":name,"summary":summary,"ok":ok});
        assert_eq!(line(&[step(json!(null), "WebSearch", "no network", json!(false))]), "WebSearch: no network");
        assert_eq!(line(&[step(json!("a"), "server.tool", "", json!(null)), step(json!("a"), "server.tool", "error", json!(false))]), "server.tool: error");
        assert_eq!(line(&[step(json!("a"), "server.tool", "", json!(null)), step(json!("a"), "server.tool", "", json!(false))]), "server.tool");
        assert_eq!(line(&[step(json!("a"), "Bash", "ls", json!(null)), step(json!("a"), "Bash", "ls", json!(false))]), "Bash ls");
    }
}
