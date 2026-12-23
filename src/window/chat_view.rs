//! The orchestrator chat pane's view: one GPUI entity that draws the header, the transcript and
//! the composer, and sends `chat.*` commands. The controller (src/chat.rs) owns the thread and
//! the brain; src/window/chat_pane.rs runs the commands and hands this view what it shows.
//!
//! The window creates it when a chat pane first comes into view and draws the same entity
//! wherever the pane is (canvas, Files panel, layout block). Events change only the items they
//! name in a virtual list, so a streamed reply redraws its last item, once a frame. Each part
//! of the pane is one function (`header`, `picker`, `entry`, `composer`, ...), so a part can be
//! restyled alone. Everything a brain writes is untrusted: markdown draws formatting only (no
//! images are loaded, a link opens in a browser pane when clicked), and `chat.markdown = false`
//! draws the plain text.

use super::*;
use crate::chat::{BrainInfo, BrainKind, ChatState};
use crate::thread::Status;
use gpui_base::input::{InputEvent, Textarea, TextareaState};
use serde::Deserialize;
use std::ops::Range;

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
    Tool { #[serde(default)] id: Option<String>, name: String, summary: String, ok: Option<bool> },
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

/// The picker open under the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::window) enum Menu { Project, Brain, Model, Effort }

/// One row of an open picker and the command it runs.
pub(in crate::window) struct Pick {
    pub label: String,
    pub on: bool,
    pub icon: Option<(String, bool)>,
    pub status: Option<Status>,
    pub note: Option<String>,
    pub command: &'static str,
    pub args: Value,
}

impl Pick {
    fn new(label: impl Into<String>, on: bool, command: &'static str, args: Value) -> Self {
        Self { label: label.into(), on, icon: None, status: None, note: None, command, args }
    }
}

/// The rows of `menu`.
pub(in crate::window) fn picks(menu: Menu, s: &ChatState) -> Vec<Pick> {
    let choices = |all: &[String], now: &str, command: &'static str, key: &str| {
        std::iter::once("").chain(all.iter().map(String::as_str))
            .map(|m| Pick::new(if m.is_empty() { "CLI default" } else { m }, m == now, command, json!({ key: m }))).collect::<Vec<_>>()
    };
    match menu {
        Menu::Project => std::iter::once(Pick::new("Follow the active space", s.follow, "chat.project", json!({"follow": true})))
            .chain(s.threads.iter().map(|t| Pick {
                status: Some(t.status),
                ..Pick::new(&t.name, !s.follow && t.slug == s.project.slug, "chat.project", json!({"slug": t.slug.as_str()}))
            })).collect(),
        Menu::Brain => {
            let now = s.brain.as_ref().map(|b| b.name.as_str());
            let mut rows: Vec<_> = s.brains.iter().map(|b| Pick {
                icon: b.icon.clone(),
                note: match &b.kind { BrainKind::Api { model, .. } => Some(model.clone()), BrainKind::Cli => None },
                ..Pick::new(&b.label, now == Some(b.name.as_str()), "chat.brain", json!({"name": b.name}))
            }).collect();
            // The key of the API brain in use lives in the system keychain, never in config.toml.
            if matches!(s.brain, Some(BrainInfo { kind: BrainKind::Api { .. }, .. })) {
                rows.push(Pick::new("Set API key…", false, "chat.api_key", json!({})));
                rows.push(Pick::new("Remove API key", false, "chat.api_key_remove", json!({})));
            }
            rows
        }
        Menu::Model => choices(&s.models, &s.model, "chat.model", "model"),
        Menu::Effort => choices(&s.efforts, &s.effort, "chat.effort", "effort"),
    }
}

fn status_color(status: Status) -> Hsla {
    c(match status { Status::Idle => "muted-foreground", Status::Working => "working", Status::Waiting => "blocked", Status::Failed => "ansi1" })
}

fn dot(color: Hsla) -> Div { div().size(px(8.)).flex_none().rounded_full().bg(color) }

fn glyph(icon: &(String, bool)) -> AnyElement {
    if icon.1 { svg().path(SharedString::from(icon.0.clone())).size(px(14.)).flex_none().text_color(c("foreground")).into_any_element() }
    else { img(icon.0.clone()).size(px(14.)).flex_none().into_any_element() }
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, fill: &str) -> Stateful<Div> {
    let label = label.into();
    div().id(id).role(gpui::Role::Button).aria_label(label.clone()).flex_none().px(px(10.)).py(px(4.)).rounded(px(ui::RADIUS_SM))
        .border_1().border_color(c("border")).bg(c(fill)).cursor_pointer().hover(|d| d.opacity(0.8)).child(label)
}

fn boxed_text(text: &str) -> Div {
    div().p(px(8.)).rounded(px(ui::RADIUS_SM)).bg(c("background")).border_1().border_color(c("border"))
        .font_family("monospace").text_size(px(12.)).child(text.to_owned())
}

fn card(border: &str) -> Div {
    div().flex().flex_col().gap(px(8.)).p(px(10.)).rounded(px(ui::RADIUS)).bg(c("popover")).border_1().border_color(c(border))
}

pub(in crate::window) struct ChatPane {
    app: WeakEntity<AppWindow>,
    pub(in crate::window) state: Option<ChatState>,
    pub(in crate::window) transcript: Transcript,
    list: ListState,
    input: Entity<TextareaState>,
    pub(in crate::window) menu: Option<Menu>,
    /// `chat.markdown`.
    markdown: bool,
    _submit: Subscription,
}

impl ChatPane {
    pub fn new(app: WeakEntity<AppWindow>, markdown: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 6).submit_on_enter(true).placeholder("Ask the orchestrator"));
        let submit = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) { this.submit(window, cx); }
        });
        let list = ListState::new(0, ListAlignment::Top, px(600.));
        list.set_follow_mode(FollowMode::Tail);
        Self { app, state: None, transcript: Transcript::default(), list, input, menu: None, markdown, _submit: submit }
    }

    /// Takes the chat's `{name, args}` events. A bad one is skipped and reported.
    pub fn apply(&mut self, events: Vec<Value>, cx: &mut Context<Self>) -> Result<(), String> {
        let mut bad = Ok(());
        for event in events {
            match Event::deserialize(&event) {
                Ok(event) => {
                    let change = self.transcript.apply(event);
                    self.changed(change);
                }
                Err(e) => bad = Err(format!("the chat pane cannot read an event: {e}")),
            }
        }
        cx.notify();
        bad
    }

    pub fn set_state(&mut self, state: ChatState, cx: &mut Context<Self>) {
        let change = self.transcript.set_running(state.running);
        self.changed(change);
        self.state = Some(state);
        cx.notify();
    }

    pub fn set_markdown(&mut self, markdown: bool, cx: &mut Context<Self>) {
        if self.markdown == markdown { return; }
        self.markdown = markdown;
        self.list.remeasure();
        cx.notify();
    }

    fn changed(&mut self, change: Change) {
        match change {
            Change::None => {}
            Change::Reset(count) => {
                self.list.reset(count);
                self.list.set_follow_mode(FollowMode::Tail);
            }
            Change::Splice(old, count) => self.list.splice(old, count),
            Change::Redraw(at) => self.list.remeasure_items(at..at + 1),
        }
    }

    /// Runs a command once this view is free: the command's events come back to it.
    fn act(&self, command: impl Into<String>, args: Value, window: &mut Window, cx: &mut Context<Self>) {
        let (app, command) = (self.app.clone(), command.into());
        window.defer(cx, move |window, cx| { let _ = app.update(cx, |app, cx| app.run(&command, args, window, cx)); });
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().trim().to_owned();
        if text.is_empty() { return; }
        self.input.update(cx, |input, cx| input.set_value("", window, cx));
        self.act("chat.send", json!({ "text": text }), window, cx);
    }

    // ---- header ---------------------------------------------------------------

    fn pill(&self, menu: Menu, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let open = self.menu == Some(menu);
        div().id(id).flex().items_center().gap(px(6.)).min_w_0().h(px(24.)).px(px(8.)).rounded(px(ui::RADIUS_SM))
            .border_1().border_color(c(if open { "accent" } else { "border" })).bg(c("background"))
            .text_size(px(12.)).cursor_pointer().hover(|d| d.bg(c("hover")))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.menu = if this.menu == Some(menu) { None } else { Some(menu) };
                cx.notify();
            }))
    }

    /// Project, brain, model and effort.
    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let s = self.state.as_ref();
        let project = s.map_or("General", |s| s.project.name.as_str()).to_owned();
        let brain = s.and_then(|s| s.brain.clone());
        div().debug_selector(|| "chat-header".into()).flex_none().flex().flex_wrap().items_center().gap(px(6.)).px(px(10.)).py(px(8.))
            .border_b_1().border_color(c("border"))
            .child(self.pill(Menu::Project, "chat-project", cx)
                .child(dot(status_color(s.map_or(Status::Idle, |s| s.project.status))))
                .child(div().truncate().max_w(px(180.)).child(project))
                .child(div().flex_none().text_color(c("muted-foreground")).child(if s.is_none_or(|s| s.follow) { "follows space" } else { "pinned" })))
            .child(div().flex_1())
            .child(self.pill(Menu::Brain, "chat-brain", cx)
                .children(brain.as_ref().and_then(|b| b.icon.as_ref()).map(glyph))
                .child(div().truncate().child(brain.map_or_else(|| "No brain".to_owned(), |b| b.label))))
            .when_some(s.filter(|s| !s.models.is_empty()), |d, s| d.child(self.pill(Menu::Model, "chat-model", cx)
                .child(div().truncate().child(if s.model.is_empty() { "default model".to_owned() } else { s.model.clone() }))))
            .when_some(s.filter(|s| !s.efforts.is_empty()), |d, s| d.child(self.pill(Menu::Effort, "chat-effort", cx)
                .child(div().truncate().child(if s.effort.is_empty() { "default effort".to_owned() } else { s.effort.clone() }))))
            .into_any_element()
    }

    /// The open picker: a short list under the header.
    fn picker(&self, menu: Menu, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.state.as_ref().map(|s| picks(menu, s)).unwrap_or_default();
        div().id("chat-picker").flex_none().flex().flex_col().mx(px(10.)).my(px(6.)).p(px(4.)).gap(px(2.))
            .rounded(px(ui::RADIUS)).bg(c("popover")).border_1().border_color(c("border")).max_h(px(220.)).overflow_y_scroll()
            .children(rows.into_iter().enumerate().map(|(i, row)| {
                let Pick { label, on, icon, status, note, command, args } = row;
                div().id(("chat-pick", i)).flex().items_center().gap(px(8.)).px(px(8.)).py(px(4.)).rounded(px(ui::RADIUS_SM))
                    .cursor_pointer().hover(|d| d.bg(c("hover"))).when(on, |d| d.bg(c("hover")))
                    .children(icon.as_ref().map(glyph))
                    .children(status.map(|s| dot(status_color(s))))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .children(note.map(|n| div().text_color(c("muted-foreground")).text_size(px(12.)).child(n)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.menu = None;
                        this.act(command, args.clone(), window, cx);
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }

    // ---- transcript -----------------------------------------------------------

    /// What a brain or the person wrote.
    fn text(&self, ix: usize, text: &str) -> AnyElement {
        if !self.markdown { return div().child(text.to_owned()).into_any_element(); }
        let app = self.app.clone();
        gpui_base::TextView::markdown(("chat-text", ix), text.to_owned())
            // Canopy makes no network requests of its own: no image is loaded.
            .image_source(|_| None)
            .on_link_click(move |url, _, window, cx| {
                if !(url.starts_with("https://") || url.starts_with("http://")) { return; }
                let url = url.to_string();
                let _ = app.update(cx, |app, cx| app.run("canvas.pane_new", json!({"kind":"browser","url":url}), window, cx));
            })
            .into_any_element()
    }

    fn user(&self, ix: usize, text: &str) -> AnyElement {
        div().flex().justify_end()
            .child(div().max_w(px(420.)).min_w_0().px(px(10.)).py(px(6.)).rounded(px(ui::RADIUS)).bg(c("hover")).child(self.text(ix, text)))
            .into_any_element()
    }

    fn assistant(&self, ix: usize, text: &str) -> AnyElement { self.text(ix, text) }

    fn tool(&self, name: &str, summary: &str, ok: Option<bool>) -> AnyElement {
        let failed = ok == Some(false);
        div().flex().items_center().gap(px(6.)).text_size(px(12.)).text_color(c("muted-foreground"))
            .child(div().flex_none().when(failed, |d| d.text_color(c("ansi1"))).child(if failed { "✕" } else { "›" }))
            .child(div().flex_none().text_color(c("foreground")).child(name.to_owned()))
            .child(div().min_w_0().truncate().child(summary.to_owned()))
            .into_any_element()
    }

    fn helper(&self, ix: usize, terminal: &str, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let pane = terminal.to_owned();
        div().id(("chat-helper", ix)).flex().items_center().gap(px(8.)).px(px(8.)).py(px(6.)).rounded(px(ui::RADIUS_SM))
            .border_1().border_color(c("border")).cursor_pointer().hover(|d| d.bg(c("hover")))
            .child(div().font_weight(FontWeight::MEDIUM).child(name.to_owned()))
            .child(div().text_color(c("muted-foreground")).text_size(px(12.)).child(terminal.to_owned()))
            .on_click(cx.listener(move |this, _, window, cx| this.act("pane.focus", json!({"pane": pane}), window, cx)))
            .into_any_element()
    }

    fn approval(&self, ix: usize, id: &str, tool: &str, detail: &str, state: ApprovalState, cx: &mut Context<Self>) -> AnyElement {
        let pending = state == ApprovalState::Pending;
        let title = match state { ApprovalState::Pending => "Approve?", ApprovalState::Allowed => "Allowed", ApprovalState::Denied => "Denied" };
        let decide = |decision: &'static str, label: &'static str, fill: &str| {
            let id = id.to_owned();
            button(ElementId::Name(format!("chat-{decision}-{ix}").into()), label, fill)
                .debug_selector(move || format!("chat-{decision}"))
                .on_click(cx.listener(move |this, _, window, cx| this.act("chat.approve", json!({"id": id, "decision": decision}), window, cx)))
        };
        card(if pending { "blocked" } else { "border" })
            .child(div().flex().items_center().gap(px(6.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_color(c("muted-foreground")).child(tool.to_owned())))
            .when(!detail.is_empty(), |d| d.child(boxed_text(detail)))
            .when(pending, |d| d.child(div().flex().flex_wrap().justify_end().gap(px(6.))
                .child(decide("deny", "Deny", "popover"))
                .child(decide("always", "Always allow", "hover"))
                .child(decide("allow", "Allow", "hover"))))
            .into_any_element()
    }

    /// A helper's report: plain text only. A screenshot path opens as an image pane.
    fn verify(&self, ix: usize, check: &str, ok: bool, shots: &[String], steps: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let color = if ok { "done" } else { "ansi1" };
        card(color)
            .child(div().flex().items_center().gap(px(6.))
                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(c(color)).child(if ok { "PASS" } else { "FAIL" }))
                .child(div().min_w_0().truncate().child(check.to_owned())))
            .children(steps.map(|s| div().text_size(px(12.)).text_color(c("muted-foreground")).child(s.to_owned())))
            .children(shots.iter().enumerate().map(|(j, path)| {
                let open = path.clone();
                div().id(ElementId::Name(format!("chat-shot-{ix}-{j}").into())).truncate().text_size(px(12.)).text_color(c("accent"))
                    .cursor_pointer().hover(|d| d.bg(c("hover"))).child(path.clone())
                    .on_click(cx.listener(move |this, _, window, cx| this.act("canvas.pane_new", json!({"kind":"file","path":open}), window, cx)))
            }))
            .when(shots.is_empty(), |d| d.child(div().text_color(c("blocked")).text_size(px(12.)).child("No screenshot attached: no evidence")))
            .into_any_element()
    }

    fn notice(&self, text: &str) -> AnyElement {
        let line = || div().h(px(1.)).flex_1().bg(c("border"));
        div().flex().items_center().gap(px(8.)).text_size(px(12.)).text_color(c("muted-foreground"))
            .child(line()).child(div().min_w_0().child(text.to_owned())).child(line())
            .into_any_element()
    }

    fn error(&self, ix: usize, message: &str, fix: Option<&str>, action: Option<&Fix>, cx: &mut Context<Self>) -> AnyElement {
        card("ansi1")
            .child(div().text_color(c("ansi1")).font_weight(FontWeight::MEDIUM).child(message.to_owned()))
            .children(fix.map(|f| div().text_color(c("muted-foreground")).child(f.to_owned())))
            .children(action.cloned().map(|action| div().flex().justify_end()
                .child(button(("chat-fix", ix), action.label, "hover")
                    .on_click(cx.listener(move |this, _, window, cx| this.act(action.command.clone(), action.args.clone(), window, cx))))))
            .into_any_element()
    }

    fn entry(&self, ix: usize, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        match entry {
            Entry::User { text } => self.user(ix, text),
            Entry::Assistant { text } => self.assistant(ix, text),
            Entry::Tool { name, summary, ok, id: _ } => self.tool(name, summary, *ok),
            Entry::Helper { terminal, name } => self.helper(ix, terminal, name, cx),
            Entry::Approval { id, tool, detail, state } => self.approval(ix, id, tool, detail, *state, cx),
            Entry::Verify { check, ok, shots, steps } => self.verify(ix, check, *ok, shots, steps.as_deref(), cx),
            Entry::Notice { text } => self.notice(text),
            Entry::Error { message, fix, action } => self.error(ix, message, fix.as_deref(), action.as_ref(), cx),
        }
    }

    /// The reply being streamed, or "Thinking…" before its first word.
    fn tail(&self, ix: usize) -> AnyElement {
        if self.transcript.live.is_empty() {
            div().text_color(c("muted-foreground")).text_size(px(12.)).child("Thinking…").into_any_element()
        } else {
            self.assistant(ix, &self.transcript.live)
        }
    }

    fn item(&mut self, ix: usize, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = match self.transcript.entries.get(ix) {
            Some(entry) => self.entry(ix, entry, cx),
            None => self.tail(ix),
        };
        div().w_full().px(px(12.)).py(px(5.)).child(body).into_any_element()
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let no_brain = self.state.as_ref().is_some_and(|s| s.brain.is_none());
        div().id("chat-empty").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().items_center().gap(px(10.)).p(px(24.))
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child("One chat that runs Canopy"))
            .child(div().max_w(px(380.)).text_color(c("muted-foreground"))
                .child("The orchestrator reads every pane, starts helper agents you can watch, and checks their work. It never edits files itself."))
            .child(div().flex().flex_col().gap(px(6.)).pt(px(6.)).children(EXAMPLES.iter().enumerate().map(|(i, example)| {
                div().id(("chat-example", i)).max_w(px(380.)).px(px(10.)).py(px(6.)).rounded(px(ui::RADIUS_SM))
                    .border_1().border_color(c("border")).cursor_pointer().hover(|d| d.bg(c("hover"))).child(*example)
                    .on_click(cx.listener(move |this, _, window, cx| this.act("chat.send", json!({"text": EXAMPLES[i]}), window, cx)))
            })))
            .when(no_brain, |d| d.child(div().pt(px(6.)).text_color(c("blocked")).child("No brain is set up. Add one under [brain] in config.toml.")))
            .into_any_element()
    }

    // ---- composer -------------------------------------------------------------

    fn composer(&self, cx: &mut Context<Self>) -> AnyElement {
        let running = self.transcript.running;
        let steer = self.state.as_ref().is_some_and(|s| s.steer);
        let usage = self.state.as_ref().map(|s| s.usage.clone()).filter(|u| !u.is_empty());
        let action = if running {
            button("chat-stop", "Stop", "popover").text_color(c("ansi1"))
                .on_click(cx.listener(|this, _, window, cx| this.act("chat.stop", json!({}), window, cx)))
        } else {
            button("chat-send", "Send", "hover").on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
        };
        let hint = match (running, steer) {
            (true, true) => "Working. Send to steer this turn.",
            (true, false) => "Working. Messages wait for this turn.",
            (false, _) => "Enter sends.",
        };
        div().debug_selector(|| "chat-composer".into()).flex_none().flex().flex_col().gap(px(6.)).p(px(10.)).border_t_1().border_color(c("border"))
            .child(div().flex().items_end().gap(px(6.))
                .child(div().flex_1().min_w_0().px(px(8.)).py(px(4.)).rounded(px(ui::RADIUS_SM)).border_1().border_color(c("border")).bg(c("background"))
                    .child(Textarea::new(&self.input)))
                .child(action.debug_selector(|| "chat-action".into())))
            .child(div().flex().gap(px(8.)).text_size(px(12.)).text_color(c("muted-foreground"))
                .child(div().flex_1().min_w_0().truncate().child(hint))
                .children(usage.map(|u| div().flex_none().child(u))))
            .into_any_element()
    }
}

impl Render for ChatPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.transcript.len() == 0 {
            self.empty(cx)
        } else {
            list(self.list.clone(), cx.processor(Self::item)).flex_1().min_h_0().py(px(5.)).into_any_element()
        };
        div().size_full().min_h_0().flex().flex_col().bg(c("background")).text_color(c("foreground"))
            .text_size(px(settings::ui_font_size()))
            // `[keys."mod:chat"]` bindings from when the chat was a mod keep working.
            .key_context("Mod mod = chat")
            .child(self.header(cx))
            .children(self.menu.map(|menu| self.picker(menu, cx)))
            .child(body)
            .child(self.composer(cx))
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
        assert_eq!(read[2], Entry::Tool { id: None, name: "Bash".into(), summary: "ls".into(), ok: None });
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
