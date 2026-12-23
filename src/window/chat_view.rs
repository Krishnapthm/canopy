//! The orchestrator chat pane's view: one GPUI entity that draws the header, the transcript and
//! the composer, and sends `chat.*` commands. The controller (src/chat.rs) owns the thread and
//! the brain; src/window/chat_pane.rs runs the commands and hands this view what it shows.
//!
//! The window creates it when a chat pane first comes into view and draws the same entity
//! wherever the pane is (canvas, Files panel, layout block). Every part is a component of
//! crates/ai-elements; this file gives them the chat's data and turns their events into commands.
//! Events change only the items they name in a virtual list, so a streamed reply redraws its last
//! item, once a frame. Everything a brain writes is untrusted: markdown draws formatting only (no
//! images are loaded, a link opens in a browser pane when clicked), and `chat.markdown = false`
//! draws the plain text.

use super::*;
use crate::chat::{BrainInfo, BrainKind, ChatState};
use crate::thread::Status;
use crate::brain::catalog::{self, Access};
use ai_elements::{self as ai, Width, u};
use gpui_base::TextViewState;
use serde::Deserialize;
use std::collections::HashMap;
use std::ops::Range;

/// CSS px at 100%, as the components count (`ai_elements::u`).
const HEADER: f32 = 44.;
const COLUMN: f32 = 768. + 32.;

const EXAMPLES: [&str; 3] = [
    "What is every agent on the canvas doing right now?",
    "The login screen breaks on small phones. Find out why, fix it, and show me it working.",
    "Start a reviewer for the open diff and tell me when it has notes.",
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
    Notice { text: String },
    Error { message: String, #[serde(default)] fix: Option<String>, #[serde(default)] action: Option<Fix> },
}

impl Entry {
    /// Whether `new` is a newer version of this entry: the same approval or tool call.
    fn updated_by(&self, new: &Entry) -> bool {
        match (self, new) {
            (Entry::Approval { id: a, .. }, Entry::Approval { id: b, .. }) => a == b,
            (Entry::Tool { id: Some(a), .. }, Entry::Tool { id: Some(b), .. }) => a == b,
            _ => false,
        }
    }
}

/// An event of the chat, `{name, args}`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "name", content = "args", rename_all = "lowercase")]
pub(in crate::window) enum Event {
    History { entries: Vec<Entry> },
    Entry { entry: Entry },
    Delta { text: String },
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
}

impl Transcript {
    pub fn len(&self) -> usize { self.entries.len() + usize::from(self.running || !self.live.is_empty()) }

    /// Whether item `ix` goes on with the answer above it. A person's message and a notice stand alone.
    pub fn joined(&self, ix: usize) -> bool {
        let alone = |e: &Entry| matches!(e, Entry::User { .. } | Entry::Notice { .. });
        ix > 0 && ix < self.len() && self.entries.get(ix - 1).is_some_and(|e| !alone(e)) && self.entries.get(ix).is_none_or(|e| !alone(e))
    }

    pub fn apply(&mut self, event: Event) -> Change {
        let before = self.len();
        match event {
            Event::History { entries } => {
                self.entries = entries;
                self.live.clear();
                Change::Reset(self.len())
            }
            Event::Delta { text } => {
                if text.is_empty() { return Change::None; }
                let at = self.entries.len();
                self.live.push_str(&text);
                if before > at { Change::Redraw(at) } else { Change::Splice(at..at, 1) }
            }
            Event::Turn { running } => self.set_running(running),
            Event::Entry { entry } => {
                if matches!(entry, Entry::Assistant { .. }) { self.live.clear(); }
                if let Some(at) = self.entries.iter().rposition(|e| e.updated_by(&entry)) {
                    self.entries[at] = entry;
                    return Change::Redraw(at);
                }
                let at = self.entries.len();
                self.entries.push(entry);
                Change::Splice(at..before, self.len() - at)
            }
        }
    }

    pub fn set_running(&mut self, running: bool) -> Change {
        let dropped_reply = !running && !self.live.is_empty();
        let before = self.len();
        self.running = running;
        if !running { self.live.clear(); }
        if before == self.len() && !dropped_reply { return Change::None; }
        let at = self.entries.len();
        Change::Splice(at..before, self.len() - at)
    }
}

/// A list that drops down from the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::window) enum Menu { Project, Effort }

/// One row of an open list and the command it runs.
pub(in crate::window) struct Pick {
    pub label: String,
    pub on: bool,
    pub command: &'static str,
    pub args: Value,
}

/// The rows of `menu`.
pub(in crate::window) fn picks(menu: Menu, s: &ChatState) -> Vec<Pick> {
    let pick = |label: &str, on, command, args| Pick { label: label.to_owned(), on, command, args };
    match menu {
        Menu::Project => std::iter::once(pick("Follow the active space", s.follow, "chat.project", json!({"follow": true})))
            .chain(s.threads.iter().map(|t| pick(&t.name, !s.follow && t.slug == s.project.slug, "chat.project", json!({"slug": t.slug.as_str()})))).collect(),
        Menu::Effort => std::iter::once("").chain(s.efforts.iter().map(String::as_str))
            .map(|e| pick(if e.is_empty() { "Default effort" } else { e }, e == s.effort, "chat.effort", json!({"effort": e}))).collect(),
    }
}

/// The model selector's groups: an agent CLI or API that cannot be used yet says why instead of listing models.
pub(in crate::window) fn selector_groups(groups: &[catalog::ModelGroup]) -> Vec<ai::ModelGroup> {
    groups.iter().map(|g| {
        let note = |text: &str, action: &str| Some(ai::GroupNote { text: text.to_owned().into(), action: Some(action.to_owned().into()) });
        ai::ModelGroup {
            id: g.brain.clone().into(),
            label: g.label.clone().into(),
            logo: g.icon.clone().map(|path| ai::Logo::new(path, g.tint)),
            models: g.models.iter().map(|m| ai::Model { id: m.id.clone().into(), name: m.name.clone().into(), detail: None }).collect(),
            note: match g.access {
                Access::Ready => note("Its default model", "Use"),
                Access::SignedOut => note("Not signed in", "Check again"),
                Access::NeedsKey => note("No API key", "Set API key"),
            },
        }
    }).collect()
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

/// The message as the brain gets it. Brains take text only, so files go as their paths.
pub(in crate::window) fn with_files(text: &str, files: &[ai::Attachment]) -> String {
    let mut out = text.trim().to_owned();
    if files.is_empty() { return out; }
    if !out.is_empty() { out.push_str("\n\n"); }
    out.push_str("Attached files:");
    for file in files { out.push_str(&format!("\n- `{}`", file.path.display())); }
    out
}

fn status_color(status: Status) -> Hsla {
    c(match status { Status::Idle => "muted", Status::Working => "working", Status::Waiting => "blocked", Status::Failed => "ansi1" })
}

struct OpenMenu { menu: Menu, view: Entity<ai::Menu>, _events: Subscription }

pub(in crate::window) struct ChatPane {
    app: WeakEntity<AppWindow>,
    this: WeakEntity<Self>,
    pub(in crate::window) state: Option<ChatState>,
    pub(in crate::window) transcript: Transcript,
    thread: Entity<ai::ConversationState>,
    pub(in crate::window) prompt: Entity<ai::PromptInput>,
    pub(in crate::window) models: Entity<ai::ModelSelector>,
    menu: Option<OpenMenu>,
    /// The formatted text of entries drawn so far, and of the reply that streams.
    texts: HashMap<usize, Entity<TextViewState>>,
    live: Option<Entity<TextViewState>>,
    /// Cards the person opened or closed, by entry.
    open: HashMap<usize, bool>,
    width: Width,
    /// `chat.markdown`.
    markdown: bool,
    _events: [Subscription; 2],
}

impl ChatPane {
    pub fn new(app: WeakEntity<AppWindow>, markdown: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let models = cx.new(|cx| ai::ModelSelector::new(window, cx));
        let (selector, this) = (models.clone(), cx.weak_entity());
        let prompt = cx.new(|cx| {
            let mut prompt = ai::PromptInput::new(window, cx);
            prompt.set_placeholder("Ask the orchestrator", window, cx);
            // A message sent during a turn steers it or waits for it: the controller decides.
            prompt.set_submit_while_streaming(true);
            prompt.tools(move |width, _, cx| {
                let effort = this.upgrade().and_then(|this| this.read(cx).effort_button(width));
                std::iter::once(selector.read(cx).trigger(width).into_any_element()).chain(effort).collect()
            }, cx);
            prompt
        });
        let events = [cx.subscribe_in(&prompt, window, Self::prompted), cx.subscribe_in(&models, window, Self::model_picked)];
        let thread = cx.new(ai::ConversationState::new);
        Self {
            app, this: cx.weak_entity(), state: None, transcript: Transcript::default(), thread, prompt, models, menu: None,
            texts: HashMap::new(), live: None, open: HashMap::new(), width: Width::Regular, markdown, _events: events,
        }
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
        match &event {
            Event::History { .. } => { self.texts.clear(); self.open.clear(); self.live = None; }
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
            Event::Entry { .. } | Event::Turn { .. } => {}
        }
        let change = self.transcript.apply(event);
        self.changed(change, cx);
    }

    pub fn set_state(&mut self, state: ChatState, cx: &mut Context<Self>) {
        let change = self.transcript.set_running(state.running);
        self.changed(change, cx);
        let selected = state.brain.as_ref().map(|brain| {
            let default = || state.model_groups.iter().find(|g| g.brain == brain.name).and_then(|g| g.models.iter().find(|m| m.default)).map(|m| m.id.clone());
            let model = Some(state.model.clone()).filter(|m| !m.is_empty()).or_else(default).unwrap_or_default();
            (brain.name.clone().into(), model.into())
        });
        self.models.update(cx, |models, cx| {
            models.set_groups(selector_groups(&state.model_groups), cx);
            models.set_selected(selected, cx);
        });
        // The key of an API brain lives in the system keychain, never in config.toml.
        let mut items = vec![ai::MenuItem::add_attachments()];
        if matches!(state.brain, Some(BrainInfo { kind: BrainKind::Api { .. }, .. })) {
            items.push(ai::MenuItem::new("chat.api_key", "Set API key…").icon("key-round"));
            items.push(ai::MenuItem::new("chat.api_key_remove", "Remove API key").icon("trash-2"));
        }
        self.prompt.update(cx, |prompt, cx| prompt.set_menu(items, cx));
        self.state = Some(state);
        self.sync_status(cx);
        cx.notify();
    }

    pub fn set_markdown(&mut self, markdown: bool, cx: &mut Context<Self>) {
        self.markdown = markdown;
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
                let (text, before) = (with_files(text, attachments), self.transcript.entries.len());
                if text.is_empty() { return; }
                self.act("chat.send", json!({ "text": text }), window, cx);
                // Runs after the command. The draft stays when the message was refused (a toast says why).
                let this = cx.weak_entity();
                window.defer(cx, move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        let sent = this.transcript.entries.get(before..).is_some_and(|new| new.iter().any(|e| matches!(e, Entry::User { .. })));
                        if sent {
                            this.prompt.update(cx, |prompt, cx| prompt.clear(window, cx));
                            this.thread.update(cx, |thread, cx| thread.scroll_to_bottom(cx));
                        }
                    });
                });
            }
            ai::PromptEvent::Stop => self.act("chat.stop", json!({}), window, cx),
            ai::PromptEvent::Menu(command) => self.act(command.to_string(), json!({}), window, cx),
            ai::PromptEvent::PasteImage(image) => match crate::terminal::save_image(image) {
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

    fn model_picked(&mut self, _: &Entity<ai::ModelSelector>, event: &ai::ModelSelectorEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ai::ModelSelectorEvent::Select { group, model } => self.act("chat.brain", json!({"name": group.as_ref(), "model": model.as_ref()}), window, cx),
            ai::ModelSelectorEvent::Note { group } => {
                let Some((command, args)) = self.state.as_ref().and_then(|s| s.model_groups.iter().find(|g| g.brain == group.as_ref())).map(note_command) else { return };
                self.act(command, args, window, cx);
            }
            ai::ModelSelectorEvent::Closed => {}
        }
    }

    fn toggle_menu(&mut self, menu: Menu, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.menu.take().is_some_and(|open| open.menu == menu) { return; }
        let Some(state) = &self.state else { return };
        let items = picks(menu, state).into_iter().enumerate().map(|(ix, pick)| ai::MenuItem::new(ix.to_string(), pick.label).checked(pick.on)).collect();
        let view = cx.new(|cx| ai::Menu::new(items, keyboard, cx));
        window.focus(&view.focus_handle(cx), cx);
        let events = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            this.menu = None;
            cx.notify();
            if let ai::MenuEvent::Select(id) = event
                && let Some(state) = &this.state
                && let Some(pick) = id.parse().ok().and_then(|ix: usize| picks(menu, state).into_iter().nth(ix))
            {
                this.act(pick.command, pick.args, window, cx);
            }
            this.prompt.update(cx, |prompt, cx| prompt.focus(window, cx));
        });
        self.menu = Some(OpenMenu { menu, view, _events: events });
    }

    // ---- header ---------------------------------------------------------------

    /// The project this thread belongs to, and how full the model's context is.
    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = ai::Tokens::of(cx);
        let s = self.state.as_ref();
        let project = s.map_or("General", |s| s.project.name.as_str()).to_owned();
        let follows = if s.is_none_or(|s| s.follow) { "follows space" } else { "pinned" };
        div().debug_selector(|| "chat-header".into()).flex_none().flex().items_center().justify_between().gap(u(8.)).h(u(HEADER)).px(u(8.))
            .border_b_1().border_color(t.border)
            .child(ai::Button::new("chat-project").variant(ai::Variant::Ghost).size(ai::ButtonSize::Sm).shrink().label(format!("Project: {project}, {follows}"))
                .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| this.toggle_menu(Menu::Project, event.is_keyboard(), window, cx)))
                .child(div().size(u(8.)).flex_none().rounded_full().bg(status_color(s.map_or(Status::Idle, |s| s.project.status))))
                .child(div().min_w_0().truncate().child(project))
                .when(self.width > Width::Compact, |b| b.child(div().flex_none().text_color(t.muted_foreground).child(follows)))
                .child(ai::Icon::new("chevron-down").color(t.muted_foreground)))
            .children(s.and_then(|s| s.usage).map(|used| {
                let cached = used.cache_read + used.cache_write;
                ai::ContextUsage::new("chat-context").usage(ai::Usage {
                    used: used.input + cached, max: (used.window > 0).then_some(used.window),
                    input: used.input, output: used.output, cached, ..Default::default()
                })
            }))
            .into_any_element()
    }

    /// The effort picker beside the model, for a model that has levels.
    fn effort_button(&self, width: Width) -> Option<AnyElement> {
        let s = self.state.as_ref().filter(|s| !s.efforts.is_empty())?;
        let label = if s.effort.is_empty() { "effort".to_owned() } else { s.effort.clone() };
        let this = self.this.clone();
        Some(ai::Button::new("chat-effort").variant(ai::Variant::Ghost).size(ai::ButtonSize::Sm).label(format!("Effort: {label}"))
            .on_click(move |event, window, cx| { this.update(cx, |this, cx| this.toggle_menu(Menu::Effort, event.is_keyboard(), window, cx)).ok(); })
            .child(ai::Icon::new("gauge"))
            .when(width > Width::Compact, |b| b.child(label))
            .into_any_element())
    }

    /// The open list, over the pane: below the header or above the input, where its button is.
    fn menu_layer(&self) -> Option<AnyElement> {
        let open = self.menu.as_ref()?;
        Some(div().absolute().left(u(8.)).right(u(8.)).flex()
            .map(|d| match open.menu {
                Menu::Project => d.top(u(HEADER - 2.)),
                Menu::Effort => d.bottom(u(68.)).justify_center(),
            })
            .child(div().id("chat-menu").max_w_full().max_h(u(280.)).overflow_y_scroll().child(open.view.clone()))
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
        let response = ai::MessageResponse::new(state)
            .on_link(move |url, window, cx| {
                if !(url.starts_with("https://") || url.starts_with("http://")) { return; }
                link.update(cx, |this, cx| this.act("canvas.pane_new", json!({"kind": "browser", "url": url}), window, cx)).ok();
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

    /// A card the person can fold: open or closed as they left it, else `default`.
    fn card(&self, ix: usize, title: String, state: ai::ToolState, default: bool, cx: &mut Context<Self>) -> ai::Tool {
        let this = cx.weak_entity();
        ai::Tool::new(("chat-card", ix)).title(title).state(state).open(self.open.get(&ix).copied().unwrap_or(default))
            .on_toggle(move |open, _, cx| { this.update(cx, |this, cx| { this.open.insert(ix, open); cx.notify(); }).ok(); })
    }

    fn tool(&self, ix: usize, name: &str, input: Option<&str>, summary: &str, ok: Option<bool>, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let code = |id: &'static str, text: &str| ai::CodeBlock::new((id, ix), text.to_owned(), "");
        let state = match ok { None if live => ai::ToolState::InputAvailable, Some(false) => ai::ToolState::OutputError, None | Some(true) => ai::ToolState::OutputAvailable };
        // Until the result is in, the summary is the call.
        let call = input.or(ok.is_none().then_some(summary)).filter(|t| !t.is_empty());
        let result = ok.map(|_| summary).filter(|t| !t.is_empty() && Some(*t) != call);
        self.card(ix, name.to_owned(), state, false, cx).summary(call.unwrap_or(summary).to_owned())
            .children(call.map(|text| ai::ToolSection::new("Parameters").child(code("chat-input", text))))
            .children(result.map(|text| match ok {
                Some(false) => ai::ToolSection::new("Error").error(text.to_owned()),
                None | Some(true) => ai::ToolSection::new("Result").child(code("chat-output", text)),
            }))
            .into_any_element()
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
        // Wraps, unlike a code block: nobody should approve a command whose end is out of sight.
        let detail = (!detail.is_empty()).then(|| div().id(("chat-detail", ix)).p(u(12.)).max_h(u(200.)).overflow_y_scroll().rounded(u(8.))
            .border_1().border_color(t.border).bg(t.background).text_color(t.foreground).font_family(t.font_mono.clone()).text_size(u(13.)).line_height(u(20.))
            .child(detail.to_owned()));
        ai::Confirmation::new(("chat-approval", ix))
            .state(match state {
                ApprovalState::Pending => ai::ConfirmationState::Requested,
                ApprovalState::Allowed => ai::ConfirmationState::Accepted,
                ApprovalState::Denied => ai::ConfirmationState::Rejected,
            })
            .title(ai::Sentence::new().text("The orchestrator wants to use ").code(tool.to_owned()).text(". Do you approve?"))
            .children(detail)
            .action("deny", "Deny", ai::Variant::Outline).action("always", "Always allow", ai::Variant::Outline).action("allow", "Allow", ai::Variant::Default)
            .on_action(move |decision, window, cx| {
                this.update(cx, |this, cx| this.act("chat.approve", json!({"id": id, "decision": decision.as_ref()}), window, cx)).ok();
            })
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
            Entry::User { text } => { let body = self.text(ix, &text, cx); Self::message(ix, ai::Role::User, body).into_any_element() }
            Entry::Assistant { text } => self.assistant(ix, text, cx),
            Entry::Tool { id, name, input, summary, ok } => Self::part(ix, self.tool(ix, &name, input.as_deref(), &summary, ok, id.is_some() && self.transcript.running, cx)),
            Entry::Helper { terminal, name } => Self::part(ix, self.helper(ix, &terminal, &name, cx)),
            Entry::Approval { id, tool, detail, state } => Self::part(ix, self.approval(ix, &id, &tool, &detail, state, cx)),
            Entry::Verify { check, ok, shots, steps } => Self::part(ix, self.verify(ix, &check, ok, &shots, steps.as_deref(), cx)),
            Entry::Notice { text } => ai::Checkpoint::new(("chat-notice", ix)).label(text).into_any_element(),
            Entry::Error { message, fix, action } => Self::part(ix, self.error(ix, &message, fix.as_deref(), action.as_ref(), cx)),
        }
    }

    /// The reply being streamed, or "Thinking…" before its first word.
    fn tail(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let body = match &self.live {
            Some(live) => self.response(live, cx),
            None => ai::Shimmer::new("Thinking…").id("chat-thinking").into_any_element(),
        };
        Self::message(ix, ai::Role::Assistant, body).into_any_element()
    }

    fn empty(&self) -> impl IntoElement {
        let no_brain = self.state.as_ref().is_some_and(|s| s.brain.is_none());
        ai::ConversationEmptyState::new().icon("message-square").title("One chat that runs Canopy").description(if no_brain {
            "No brain is set up. Install an agent CLI, or add an API under [brains] in config.toml."
        } else {
            "It reads every pane, starts helper agents you can watch, and checks their work. It never edits files itself."
        })
    }

    fn suggestions(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        div().flex_none().w_full().max_w(u(COLUMN)).mx_auto().px(u(16.)).child(ai::Suggestions::new("chat-examples").children(EXAMPLES.iter().enumerate().map(|(i, example)| {
            let this = this.clone();
            ai::Suggestion::new(("chat-example", i), *example)
                .on_click(move |text, window, cx| { this.update(cx, |this, cx| this.act("chat.send", json!({"text": text.as_ref()}), window, cx)).ok(); })
        }))).into_any_element()
    }
}

impl Render for ChatPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = ai::Tokens::of(cx);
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
            .child(self.header(cx))
            .child(conversation)
            .when(self.transcript.len() == 0, |d| d.child(self.suggestions(cx)))
            .child(div().debug_selector(|| "chat-composer".into()).flex_none().w_full().max_w(u(COLUMN)).mx_auto().p(u(16.)).child(self.prompt.clone()))
            .children(self.menu_layer())
            .child(self.models.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{ApprovalState, Change, Entry, Event, Transcript};
    use serde::Deserialize;
    use serde_json::{Value, json};
    use crate::chat::entry_json;
    use crate::thread::{Decision, Entry as Stored};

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
        ];
        let read: Vec<Entry> = stored.iter().enumerate().map(|(i, e)| Entry::deserialize(&entry_json(e, i)).unwrap()).collect();
        assert_eq!(read[0], Entry::User { text: "hi".into() });
        assert_eq!(read[2], Entry::Tool { id: None, name: "Bash".into(), input: None, summary: "ls".into(), ok: None });
        assert_eq!(read[3], Entry::Approval { id: "h3".into(), tool: "Bash".into(), detail: "git push".into(), state: ApprovalState::Denied });
        assert_eq!(read[4], Entry::Helper { terminal: "t2".into(), name: "reviewer".into() });
        assert_eq!(read[5], Entry::Verify { check: "login".into(), ok: true, shots: vec!["/tmp/a.png".into()], steps: None });
        assert!(matches!((&read[6], &read[7]), (Entry::Notice { .. }, Entry::Notice { .. })));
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
    fn a_tool_result_and_an_answer_update_their_entry() {
        let mut t = Transcript::default();
        t.apply(entry(json!({"kind":"tool","id":"tool-1","name":"Bash","summary":"ls","ok":null})));
        t.apply(entry(json!({"kind":"approval","id":"a1","tool":"Bash","detail":"rm","state":"pending"})));
        assert_eq!(t.apply(entry(json!({"kind":"tool","id":"tool-1","name":"Bash","summary":"ok","ok":true}))), Change::Redraw(0));
        assert_eq!(t.apply(entry(json!({"kind":"approval","id":"a1","tool":"Bash","detail":"rm","state":"allowed"}))), Change::Redraw(1));
        assert_eq!(t.len(), 2);
        assert_eq!(t.apply(event("history", json!({"entries":[]}))), Change::Reset(0));
    }
}
