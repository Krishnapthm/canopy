//! Window glue for the orchestrator chat (controller in src/chat.rs, view in chat_view.rs).
//! It runs the `chat.*` commands, starts the brain process on a thread's first message, carries
//! its events to the pane's view and raises the toasts. Nothing here polls: the event loop awaits the
//! brain's channel and exists only while a process does.
use super::*;
use super::chat_view::ChatPane;
use crate::brain::{self, BrainCommand, BrainEvent, Fix, files, profile::{Profile, Profiles}};
use crate::chat::{self, Requested, Switch, SwitchPlan};
use crate::handoff::{Helper, OpenWork};
use crate::memory;
use crate::runtime::Runtime as _;
use crate::orchestrator::{self, HelperReport, Need};
use crate::brain::{ToolCallId, ToolReply};
use crate::settings::{AfterAction, NotifyWhen, Warm};
use serde::Deserialize as _;
use crate::thread::{Decision, Project};

/// How long a warm process outlives a closed chat.
const COOL: std::time::Duration = std::time::Duration::from_secs(300);

/// The most a streaming reply waits before it is drawn.
const FRAME: std::time::Duration = std::time::Duration::from_millis(16);

/// Joins neighbouring pieces of a reply, or of reasoning, into one.
fn coalesce(events: Vec<BrainEvent>) -> Vec<BrainEvent> {
    let mut out: Vec<BrainEvent> = Vec::with_capacity(events.len());
    for event in events {
        match (out.last_mut(), event) {
            (Some(BrainEvent::TextDelta(all)), BrainEvent::TextDelta(more))
            | (Some(BrainEvent::ReasoningDelta(all)), BrainEvent::ReasoningDelta(more)) => all.push_str(&more),
            (_, event) => out.push(event),
        }
    }
    out
}

/// Opens the orchestrator (a toast's jump target).
fn open_chat() -> (String, Value) { ("canvas.pane_new".into(), json!({"kind": "chat"})) }
fn open_config() -> (String, Value) { ("canvas.pane_new".into(), json!({"kind": "file", "path": crate::config::path()})) }

/// The body of a problem's system notification.
const SEE_WHY: &str = "Open Canopy to see why.";

/// A brain failure as its toast, the same wherever it is delivered, and the switch `[brain] switch
/// = "auto"` made with it. `request` asks for that switch.
fn problem_report(message: &str, fix: Fix, plan: SwitchPlan, request: impl FnOnce(Switch) -> Requested) -> (Toast, Option<Switch>) {
    let title = match fix {
        Fix::Login => "The brain needs you to sign in",
        Fix::Install => "The brain's CLI is missing",
        Fix::KeyMissing => "No API key set",
        Fix::KeyRefused => "The API key was refused",
        Fix::Config => "The brain's endpoint needs attention",
        Fix::Retry | Fix::None | Fix::SwitchBrain | Fix::Compact => "The brain stopped",
        Fix::StartOver => "The thread is too long",
    };
    let toast = |title: &str, body: String, level, action| Toast { title: title.into(), body: Some(body), level, action: Some(action) };
    let report = match fix {
        // A key problem is fixed in place: the toast opens the prompt for it, whatever fallback exists.
        Fix::KeyMissing | Fix::KeyRefused => toast(title, message.to_owned(), Level::Error, ("chat.api_key".into(), json!({}))),
        Fix::Config => toast(title, message.to_owned(), Level::Error, open_config()),
        Fix::StartOver => toast(title, message.to_owned(), Level::Error, ("chat.start_over".into(), json!({}))),
        Fix::Login | Fix::Install | Fix::Retry | Fix::None | Fix::SwitchBrain | Fix::Compact => match plan {
            SwitchPlan::Auto(next) => {
                let switch = Switch::Brain(next.clone());
                return match request(switch.clone()) {
                    Requested::Applied => (toast(title, format!("{message} Switched to {next}: send your message again."), Level::Warning, open_chat()), Some(switch)),
                    Requested::Queued => (toast(&format!("Switching to {next} after this turn"), format!("{message} The turn in progress finishes first."),
                        Level::Warning, ("chat.apply_now".into(), json!({}))), None),
                };
            }
            SwitchPlan::Ask(next) => toast(title, format!("{message} Click to switch to {next}."), Level::Warning, ("chat.brain".into(), json!({"name": next}))),
            SwitchPlan::Report => toast(title, message.to_owned(), Level::Error, open_chat()),
        },
    };
    (report, None)
}

impl AppWindow {
    /// Whether the chat is drawn now: in its surface, or as a `chat` block of the layout.
    pub(in crate::window) fn chat_shown(&self) -> bool {
        self.canvas_state.doc.orchestrator.open
            || self.chrome.walk().iter().any(|n| matches!(n.content(), Some(Content::Mod { name, .. }) if name == "chat"))
    }

    /// Before a frame: creates the chat's view when it first comes into sight and loads it again
    /// when it missed events while hidden. The view stays, so a draft survives closing.
    pub(in crate::window) fn sync_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.chat_shown();
        self.chat_keep_warm(shown, window, cx);
        if !shown { return; }
        match &mut self.chat_view {
            Some(slot) if !slot.stale => return,
            Some(slot) => slot.stale = false,
            None => {
                let app = cx.weak_entity();
                let view = cx.new(|cx| ChatPane::new(app, true, window, cx));
                view.update(cx, |view, cx| view.set_prefs(&self.person, cx));
                self.chat_view = Some(ChatSlot { view, stale: false });
                self.voice_refresh(cx);
            }
        }
        cx.defer_in(window, |this, window, cx| this.run("chat.hello", json!({}), window, cx));
    }

    /// Ends an unused process a while after the chat closed (`orchestrator.warm = chat`), and
    /// starts one with the app (`app`). The only timer waits for that one end.
    fn chat_keep_warm(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.person.orchestrator_warm == Warm::App && !self.chat.warmed {
            self.chat.warmed = true;
            cx.defer_in(window, |this, window, cx| this.chat_refresh(window, cx));
        }
        if shown || self.person.orchestrator_warm == Warm::App || !self.chat.is_live() {
            self.chat.idle = None;
            return;
        }
        if self.chat.idle.is_some() || self.chat.running() { return; }
        self.chat.idle = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(COOL).await;
            let _ = this.update_in(cx, |this, _, _| {
                this.chat.idle = None;
                if !this.chat_shown() { this.chat.cool(); }
            });
        }));
    }

    /// Starts the brain before the first message, so that message is answered at once. No tokens
    /// are used. A CLI that cannot start is reported when the user sends.
    pub(in crate::window) fn chat_warm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = match self.person.orchestrator_warm { Warm::Message => false, Warm::App => true, Warm::Chat => self.chat_shown() };
        // A test must never start the real CLI by opening a chat pane.
        if cfg!(test) || !wanted || self.chat.is_live() || self.chat.listing.is_none() { return; }
        let Ok(profiles) = Profiles::load() else { return };
        if let Err(e) = self.chat_start(&profiles, window, cx) { tracing::debug!("warm start: {e}"); }
    }

    /// The chat's body, in its surface or a layout block.
    pub(in crate::window) fn chat_body(&self) -> AnyElement {
        div().size_full().children(self.chat_view.as_ref().map(|slot| slot.view.clone())).into_any_element()
    }

    /// The view, when it is on screen; a hidden one is marked to load again instead.
    fn chat_listener(&mut self) -> Option<Entity<ChatPane>> {
        let shown = self.chat_shown();
        let slot = self.chat_view.as_mut()?;
        slot.stale |= !shown;
        shown.then(|| slot.view.clone())
    }

    /// Hands `{name, args}` events to the pane's view. With no pane on screen nothing is done.
    pub(in crate::window) fn chat_send(&mut self, events: Vec<Value>, cx: &mut Context<Self>) {
        if events.is_empty() { return; }
        let Some(view) = self.chat_listener() else { return };
        if let Err(error) = view.update(cx, |view, cx| view.apply(events, cx)) { self.fail(error); }
    }

    pub(in crate::window) fn chat_push_state(&mut self, profiles: &Profiles, cx: &mut Context<Self>) {
        let Some(view) = self.chat_listener() else { return };
        let state = self.chat.state(profiles, &self.person);
        view.update(cx, |view, cx| view.set_state(state, cx));
    }

    /// Replaces the pane's view of the thread: history, then state.
    fn chat_push_thread(&mut self, profiles: &Profiles, cx: &mut Context<Self>) {
        self.chat_send(vec![self.chat.history()], cx);
        self.chat_push_state(profiles, cx);
    }

    fn chat_toast(&mut self, title: &str, body: String, level: Level, action: Option<(String, Value)>, window: &mut Window, cx: &mut Context<Self>) {
        self.toast(Toast { title: title.into(), body: Some(body), level, action }, window, cx);
    }

    /// Whether the user is looking at something else: the chat is closed or the window is not.
    fn chat_away(&self, window: &Window) -> bool { !self.chat_shown() || !window.is_window_active() }

    /// One notification that jumps to the chat: a system one while Canopy is in the background,
    /// else a toast. `orchestrator.notify` says when. A system notification never carries the
    /// brain's words (see src/notice.rs): the toast keeps them.
    fn chat_alert(&mut self, alert: chat::Alert, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = match self.person.orchestrator_notify {
            NotifyWhen::Away => self.chat_away(window),
            NotifyWhen::Always => true,
            NotifyWhen::Never => false,
        };
        if !wanted { return; }
        let (title, level, body, system) = match alert {
            chat::Alert::Finished(body) => ("The orchestrator finished", Level::Success, body, "Open Canopy to read the reply."),
            chat::Alert::Question(body) => ("The orchestrator has a question", Level::Warning, body, "Open Canopy to answer it."),
            chat::Alert::Approval(body) => ("The orchestrator needs your approval", Level::Warning, body, "Open Canopy to allow or deny it."),
        };
        self.chat_deliver(Toast { title: title.into(), body: Some(body), level, action: Some(open_chat()) }, system, false, window, cx);
    }

    /// `toast`, or while Canopy is in the background a system notification that says only `system`.
    /// `offer`: clicking that notification shows the whole toast, for what the chat does not show.
    fn chat_deliver(&mut self, toast: Toast, system: &str, offer: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut notification = toast_json(&toast)["notification"].clone();
        notification["system_body"] = json!(system);
        notification["offer"] = json!(offer);
        self.deliver(&crate::notice::Jump::Chat, notification, false, window, cx);
    }

    /// Runs one `chat.*` command, sent by the pane.
    pub(in crate::window) fn chat_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        // Needs no brain, so it works even when the profiles do not load.
        if name == "chat.toggle" {
            return if a["expand"] == true { self.expand_orchestrator(cx) } else { self.toggle_orchestrator(window, cx) };
        }
        if name == "chat.stop" { return self.chat_stop(cx); }
        let profiles = match Profiles::load() {
            Ok(p) => p,
            Err(e) => return self.chat_toast("The chat cannot read its brains", e, Level::Error, Some(open_config()), window, cx),
        };
        let text = |k: &str| a.get(k).and_then(Value::as_str);
        match name {
            "chat.hello" => {
                self.chat_follow_space(window, cx);
                self.chat_send(vec![self.chat.history()], cx);
                if self.chat.listing.is_some() { self.chat_push_state(&profiles, cx); }
                self.chat_refresh(window, cx);
                self.voice_refresh(cx);
            }
            "chat.instructions" => match orchestrator::edit_instructions() {
                Ok(path) => {
                    let reply = self.run_as("canvas.pane_new", json!({"kind": "file", "path": path}), true, window, cx);
                    if let Some(e) = reply["error"].as_str() { self.chat_toast("Could not open your instructions", e.to_owned(), Level::Error, None, window, cx); }
                }
                Err(e) => self.chat_toast("Could not create your instructions", e.to_string(), Level::Error, None, window, cx),
            },
            "chat.memory" => if self.has_canvas() {
                self.uncover_orchestrator(window, cx);
                self.show_dock("mod:memory", window, cx)
            } else {
                self.chat_toast("Memory opens beside the canvas", "Its tab needs a layout with the canvas.".into(), Level::Info, None, window, cx)
            },
            "chat.send" => {
                let Some(body) = text("text").map(str::trim).filter(|t| !t.is_empty()) else { return self.fail("chat.send needs text") };
                let spoken = a.get("spoken").and_then(Value::as_bool) == Some(true);
                if files::split(body).1.is_empty() { return self.chat_message(body, vec![], spoken, &profiles, window, cx); }
                // One message's files at a time: a second Enter would send it twice. A retry
                // after a fold is not held back by this.
                if self.chat.loading { return; }
                self.chat.loading = true;
                let text = body.to_owned();
                self.chat_load(body, &profiles, window, cx, move |this, loaded, window, cx| {
                    this.chat.loading = false;
                    match (loaded, Profiles::load()) {
                        (Ok(files), Ok(profiles)) => this.chat_message(&text, files, spoken, &profiles, window, cx),
                        (Err(e), _) => this.chat_toast("Not sent", e, Level::Warning, Some(open_chat()), window, cx),
                        (_, Err(e)) => this.chat_toast("The chat cannot read its brains", e, Level::Error, Some(open_config()), window, cx),
                    }
                    // The chat held this thread while the files were read: with no turn now, it
                    // moves to the space shown.
                    this.chat_follow_space(window, cx);
                });
            }
            "chat.undo" => self.chat_undo(&profiles, window, cx),
            "chat.answer" => {
                let Some(chosen) = a.get("answers").and_then(|v| Vec::<Vec<String>>::deserialize(v).ok()) else { return self.fail("chat.answer answers is one list of choices per question") };
                match self.chat.answer(text("id").unwrap_or_default(), &chosen) {
                    Ok((command, events)) => { self.chat.command(command); self.chat_send(events, cx); self.chat_push_state(&profiles, cx); }
                    Err(e) => self.fail(e),
                }
            }
            "chat.approve" => {
                let decision = match text("decision") {
                    Some("allow") => Decision::Allowed,
                    Some("deny") => Decision::Denied,
                    Some("always") => Decision::Always,
                    _ => return self.fail("chat.approve decision is allow, deny or always"),
                };
                if let Some((pending, card)) = self.chat.answer_act(text("id").unwrap_or_default(), decision) {
                    self.chat_send(vec![card], cx);
                    return self.chat_act_answered(pending, decision, &profiles, window, cx);
                }
                match self.chat.approve(text("id").unwrap_or_default(), decision) {
                    Ok((command, entry)) => { self.chat.command(command); self.chat_send(vec![entry], cx); self.chat_push_state(&profiles, cx); }
                    Err(e) => self.fail(e),
                }
            }
            "chat.brain" => {
                let Some(next) = text("name").map(str::to_owned).or_else(|| self.chat.next_brain(&profiles, &self.person)) else { return self.fail("no other brain is installed") };
                let switch = self.chat.choice(next, text("model"), &profiles, &self.person);
                self.chat_request(switch, &profiles, window, cx);
            }
            "chat.model" => {
                self.chat.keep_brain(&profiles, &self.person);
                self.chat_request(Switch::Model(text("model").unwrap_or_default().to_owned()), &profiles, window, cx)
            }
            "chat.effort" => {
                self.chat.keep_brain(&profiles, &self.person);
                self.chat_request(Switch::Effort(text("effort").unwrap_or_default().to_owned()), &profiles, window, cx)
            }
            // The toast's "Apply now": stop the turn and make the waiting change.
            "chat.apply_now" => {
                self.chat.command(BrainCommand::Interrupt);
                if let Some((cards, switch)) = self.chat.pick_now() {
                    self.chat_send(cards, cx);
                    self.chat_push_thread(&profiles, cx);
                    if let Some(switch) = switch { self.chat_switched(&switch, &profiles, window, cx); }
                    // A pick that is gone by now is told here.
                    self.chat_follow_space(window, cx);
                    return self.chat_housekeeping(window, cx);
                }
                match self.chat.apply_now() {
                    Some((switch, cards)) => {
                        self.chat_send(cards, cx);
                        self.chat_switched(&switch, &profiles, window, cx);
                        // The stopped turn may have switched spaces.
                        self.chat_follow_space(window, cx);
                    }
                    None => self.fail("no switch is waiting"),
                }
            }
            "chat.project" => {
                let follow = a.get("follow").and_then(Value::as_bool) == Some(true);
                if !follow && text("slug").is_none() { return self.fail("chat.project needs slug or follow: true"); }
                match self.chat.pick_project(if follow { None } else { text("slug") }, text("thread")) {
                    Ok(moved) => self.chat_picked(moved, &profiles, window, cx),
                    Err(e) => self.fail(e),
                }
            }
            "chat.api_key" => self.chat_api_key(text("name"), text("key"), &profiles, window, cx),
            "chat.api_key_remove" => self.chat_api_key_remove(text("name"), &profiles, window, cx),
            "chat.start_over" => match self.chat.start_over() {
                Ok(()) => {
                    self.chat_picked(true, &profiles, window, cx);
                    self.chat_warm(window, cx);
                }
                Err(e) => self.chat_toast("Could not start over", e, Level::Warning, Some(open_chat()), window, cx),
            },
            "chat.terminal" => match self.chat.terminal(&profiles, &self.person) {
                Ok((argv, folder)) => {
                    let mut args = json!({"argv": argv, "name": "Orchestrator"});
                    if let Some(f) = folder { args["folder"] = json!(f); }
                    if let Some(e) = self.run_as("tab.new", args, true, window, cx).get("error").and_then(Value::as_str) {
                        self.chat_toast("Could not open the terminal", e.to_owned(), Level::Error, Some(open_chat()), window, cx);
                    }
                }
                Err(e) => self.chat_toast("Cannot open the thread in a terminal", e, Level::Error, Some(open_chat()), window, cx),
            },
            other => self.fail(format!("{other} is not a chat command")),
        }
    }

    /// Stops the turn: its list, the question or card that waits, and the brain's own work.
    fn chat_stop(&mut self, cx: &mut Context<Self>) {
        // A relayed question goes to the user instead.
        self.chat.end_relay();
        self.chat.stop_act();
        let asked = self.chat.stop_ask();
        self.chat_send(asked, cx);
        if let Some((pending, card)) = self.chat.drop_act() {
            self.chat.tool_reply(pending.call, ToolReply::error("The user stopped the turn. Nothing was changed."));
            self.chat_send(vec![card], cx);
        }
        self.chat.command(BrainCommand::Interrupt);
    }

    /// The API profile `name`, else the one in use, or a toast that says there is none.
    fn chat_api_brain(&mut self, name: Option<&str>, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) -> Option<String> {
        let found = match name {
            Some(name) => matches!(profiles.get(name), Profile::Api(_)).then(|| name.to_owned()),
            None => self.chat.resolve(profiles, &self.person).ok().filter(|r| r.api.is_some()).map(|r| r.name),
        };
        if found.is_none() {
            self.chat_toast("This brain needs no API key", "Only a brain with kind = \"api\" has one. Pick one in the model picker.".into(), Level::Info, Some(open_chat()), window, cx);
        }
        found
    }

    /// Without a key, asks for it (masked); with one, stores it in the system keychain. The key
    /// is never logged, shown or written by Canopy: it goes from the prompt to the keychain.
    fn chat_api_key(&mut self, name: Option<&str>, key: Option<&str>, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.chat_api_brain(name, profiles, window, cx) else { return };
        let Some(key) = key else {
            let spec = json!({ "mod": "prompt", "kind": "dialog", "width": 420, "props": {
                "title": format!("API key for {name}"), "label": "Key", "field": "key", "value": "", "submit": "Save", "secret": true,
                "hint": "Kept in your system keychain, never in config.toml", "command": { "name": "chat.api_key", "args": { "name": name } } } });
            return self.open_overlay(mods::new_overlay_id(), spec, window, cx);
        };
        match crate::secret::set(&name, key) {
            Ok(()) => {
                self.chat_toast("API key saved", format!("Stored in your system keychain for {name}. Send your message again."), Level::Success, Some(open_chat()), window, cx);
                self.chat_refresh(window, cx);
            }
            Err(e) => self.chat_toast("Could not save the API key", e, Level::Error, Some(open_chat()), window, cx),
        }
    }

    fn chat_api_key_remove(&mut self, name: Option<&str>, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.chat_api_brain(name, profiles, window, cx) else { return };
        match crate::secret::remove(&name) {
            Ok(()) => {
                self.chat_toast("API key removed", format!("The key for {name} is gone from your system keychain."), Level::Info, Some(open_chat()), window, cx);
                self.chat_refresh(window, cx);
            }
            Err(e) => self.chat_toast("Could not remove the API key", e, Level::Error, Some(open_chat()), window, cx),
        }
    }

    /// A pick in the header: the thread it moved to, or the toast that says it waits for the turn.
    fn chat_picked(&mut self, moved: bool, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = self.chat.waiting_pick() {
            self.chat_push_state(profiles, cx);
            return self.chat_toast(&format!("Switching to {to} after this turn"),
                "The turn in progress finishes first. Apply now stops it.".into(), Level::Info, Some(("chat.apply_now".into(), json!({}))), window, cx);
        }
        if !moved { return self.chat_push_state(profiles, cx); }
        self.chat_push_thread(profiles, cx);
        self.chat_housekeeping(window, cx);
    }

    /// The pane asked for a new brain, model or effort. During a turn it waits for the turn to
    /// end; the toast says so and can apply it at once.
    fn chat_request(&mut self, switch: Switch, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = switch.brain() && !self.chat.offered(profiles, &self.person).iter().any(|n| n == name) {
            return self.fail(format!("{name} is not an installed brain"));
        }
        match self.chat.request(switch.clone()) {
            Requested::Applied => self.chat_switched(&switch, profiles, window, cx),
            Requested::Queued => self.chat_toast(&format!("Switching to {} after this turn", switch.target()),
                "The turn in progress finishes first. Apply now stops it.".into(), Level::Info, Some(("chat.apply_now".into(), json!({}))), window, cx),
        }
    }

    /// A switch took effect: the pane shows it, and a new brain is looked into again.
    fn chat_switched(&mut self, switch: &Switch, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        // A switch applied during a turn cut it off.
        self.chat_write_trace(window, cx);
        self.chat_push_state(profiles, cx);
        if switch.brain().is_some() { self.chat_refresh(window, cx); }
    }

    /// One `look` or `act` call of the brain.
    fn chat_tool(&mut self, call: ToolCallId, tool: orchestrator::Tool, args: Value, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        match tool {
            // The controller turns `ask` into a question card; none reaches the window.
            orchestrator::Tool::Ask => self.chat.tool_reply(call, ToolReply::error(orchestrator::NO_TOOLS)),
            orchestrator::Tool::Look => self.orchestrator_look(call, &args, window, cx),
            orchestrator::Tool::Act => {
                if self.chat.report_turn() {
                    return self.chat.tool_reply(call, ToolReply::error("This turn answers a helper's report: tell the user. Nothing may change until they write."));
                }
                if self.chat.act_waiting() {
                    return self.chat.tool_reply(call, ToolReply::error("Another list is waiting for the user's answer. Put every change in one list."));
                }
                if self.chat.acting() {
                    return self.chat.tool_reply(call, ToolReply::error("The last list is still running. Put every change in one list."));
                }
                let scene = self.orchestrator_scene();
                let checked = match orchestrator::parse(&args, &scene) {
                    Ok(checked) => checked,
                    Err(e) => return self.chat.tool_reply(call, ToolReply::error(format!("Nothing was changed. {e}"))),
                };
                let Some(detail) = orchestrator::card(&checked.actions, &scene, self.chat_gate()) else {
                    return self.chat_run_act(call, checked, profiles, window, cx);
                };
                let said = orchestrator::said(&checked.actions, &scene);
                let card = self.chat.ask_act(call, checked, said, detail.clone());
                self.chat_send(vec![card], cx);
                self.chat_alert(chat::Alert::Approval(detail), window, cx);
            }
        }
    }

    /// The user answered an `act` card. Yes runs the whole list, no runs nothing.
    fn chat_act_answered(&mut self, pending: chat::PendingAct, decision: Decision, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        if decision == Decision::Denied {
            return self.chat.tool_reply(pending.call, ToolReply::error("The user said no. Nothing was changed."));
        }
        // The canvas may have changed while the card waited.
        let scene = self.orchestrator_scene();
        let still = orchestrator::check(&pending.list.actions, &scene).and_then(|()| {
            let now = orchestrator::said(&pending.list.actions, &scene);
            if now == pending.said { Ok(()) } else { Err(format!("The card said:\n{}\nIt would now read:\n{now}", pending.said)) }
        });
        match still {
            Ok(()) => {
                if decision == Decision::Always { self.chat_always_allow(&pending.list.actions, &scene, window, cx); }
                self.chat_run_act(pending.call, pending.list, profiles, window, cx)
            }
            Err(e) => self.chat.tool_reply(pending.call, ToolReply::error(format!("The canvas changed. Nothing was done. {e}"))),
        }
    }

    /// What decides whether the running turn's actions wait for the user.
    fn chat_gate(&self) -> crate::tier::Gate<'_> {
        crate::tier::Gate { origin: self.chat.origin(), policy: self.person.orchestrator_confirm, allow: &self.person.orchestrator_allow }
    }

    /// "Always allow" on a card: remembers the kinds of action that made it ask, and says when
    /// one of them will be asked again.
    fn chat_always_allow(&mut self, actions: &[orchestrator::Action], scene: &orchestrator::Scene, window: &mut Window, cx: &mut Context<Self>) {
        let gate = self.chat_gate();
        let kinds: Vec<String> = actions.iter().filter(|a| a.allowable(scene, gate.origin) && a.asks(scene, gate)).map(|a| a.kind()).collect();
        if let Err(e) = self.orchestrator_allow(&kinds.iter().map(String::as_str).collect::<Vec<_>>()) {
            self.chat_toast("Could not save orchestrator.allow", e, Level::Error, Some(open_config()), window, cx);
        }
        if actions.iter().any(|a| a.guarded()) {
            self.chat_toast("Canopy will ask about this again", "Guarded settings, rules and memory are asked about every time.".into(), Level::Info, Some(open_config()), window, cx);
        }
        if actions.iter().any(|a| a.slash()) {
            self.chat_toast("Canopy will ask again before a command to an agent", "Text that starts with / or ! can change the agent's settings or run a shell command.".into(), Level::Info, Some(open_config()), window, cx);
        }
        if actions.iter().any(|a| matches!(a, orchestrator::Action::CloseSpace { .. })) {
            self.chat_toast("Canopy will ask again before closing a space", "A closed space does not come back.".into(), Level::Info, Some(open_config()), window, cx);
        }
    }

    fn chat_run_act(&mut self, call: ToolCallId, checked: orchestrator::Call, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let (generation, go_on, profiles) = (self.chat.start_act(), checked.go_on, profiles.clone());
        self.orchestrator_act(orchestrator::Run::new(checked.actions), move |this, outcome, window, cx| {
            let end = outcome.ok && !go_on && this.person.orchestrator_after_action == AfterAction::Quiet;
            let reply = ToolReply { text: outcome.text.clone(), ok: outcome.ok, end, image: None };
            // Before the line is written: the turn may have ended while a message was typed.
            this.chat.trace.steps(&call, &outcome.steps);
            if this.chat_act_done(generation, outcome, &profiles, window, cx) { this.chat.tool_reply(call, reply); }
        }, window, cx);
    }

    /// Records what a list did, with its Undo, in the thread now shown. False when a new thread or
    /// brain came meanwhile: there is no brain to tell, so the user is told instead.
    pub(in crate::window) fn chat_act_done(&mut self, generation: u64, outcome: orchestrator::Outcome, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let same = self.chat.finish_act(generation);
        self.chat_write_trace(window, cx);
        let report = outcome.text.clone();
        let events = self.chat.acted(outcome);
        self.chat_send(events, cx);
        // A list that outlived its turn: the chat can follow its switch now.
        self.chat_follow_space(window, cx);
        self.chat_push_state(profiles, cx);
        if !same {
            self.chat_toast("The last actions finished after the chat changed", report, Level::Warning, Some(open_chat()), window, cx);
        }
        same
    }

    /// Takes the last act back.
    fn chat_undo(&mut self, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let Some((line, reverses)) = self.chat.take_undo() else { return self.fail("there is nothing to undo") };
        let skipped = self.orchestrator_undo(&reverses, window, cx);
        self.chat.undid(&line, &skipped);
        if !skipped.is_empty() {
            self.chat_toast("Not everything was undone", skipped.join("\n"), Level::Warning, Some(open_chat()), window, cx);
        }
        self.chat_push_state(profiles, cx);
    }

    /// A helper the orchestrator started finished, asks or failed: a short report to the chat.
    pub(in crate::window) fn chat_helper_notice(&mut self, addr: &str, kind: crate::notice::Kind, turn: u64, window: &mut Window, cx: &mut Context<Self>) {
        use crate::notice::Kind;
        let need = match kind { Kind::Finished => Need::Nothing, Kind::Question => Need::Answer, Kind::Permission => Need::Permission, Kind::Failed => Need::Failed, Kind::Usage => Need::Limit, Kind::Waiting | Kind::Note => return };
        let Some((pane, name)) = self.chat.helpers().into_iter().find(|(pane, _)| pane == addr) else { return };
        if !self.chat.news(&pane, turn, need) { return; }
        let core = self.core.clone();
        let read = cx.background_executor().spawn({
            let pane = pane.clone();
            async move { core.read(&pane, 12).unwrap_or_default() }
        });
        cx.spawn_in(window, async move |this, cx| {
            let tail = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let proof = this.chat.check_of(&pane);
                this.chat.trace.configure(&this.person);
                let (command, events) = this.chat.report(HelperReport { pane, name, need, proof, tail });
                if let Some(command) = command { this.chat.command(command); }
                this.chat_send(events, cx);
                // A report with no turn is a finished trace of its own: write it now.
                this.chat_write_trace(window, cx);
                if let Ok(profiles) = Profiles::load() { this.chat_push_state(&profiles, cx); }
            });
        }).detach();
    }

    /// What is still open in the current thread, for the handoff packet: the helpers the chat
    /// started that still run, and the device leases they hold.
    fn chat_open_work(&self) -> OpenWork {
        let helpers: Vec<Helper> = self.chat.helpers().into_iter()
            .filter(|(terminal, _)| self.live.get(terminal).is_some_and(|r| r["state"] != "finished"))
            .map(|(terminal, name)| Helper { state: self.model.status(&terminal).unwrap_or("running").to_owned(), name, terminal }).collect();
        let mut leases: Vec<(String, String)> = self.leases.held()
            .filter(|(_, holder)| helpers.iter().any(|h| h.terminal == *holder)).map(|(p, h)| (p.to_owned(), h.to_owned())).collect();
        leases.sort();
        OpenWork { helpers, leases, approvals: vec![] }
    }

    /// Looks into the installed brains (sign-in, keys, models) off the UI thread, then tells the pane.
    pub(in crate::window) fn chat_refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(profiles) = Profiles::load() else { return };
        let cwd = self.chat.current().folder.clone().unwrap_or_else(mods::home);
        let mut request = chat::listing_request(&profiles, &self.person, cwd);
        if let Some(listing) = &self.chat.listing { request.known = listing.found.clone(); }
        let asked = self.chat.asks_listing();
        let (send, listings) = async_channel::unbounded();
        let checked = cx.background_executor().spawn(async move { chat::load_listing(request, |listing| { let _ = send.try_send(listing); }) });
        cx.spawn_in(window, async move |this, cx| {
            // Each brain shows as it answers.
            while let Ok(listing) = listings.recv().await {
                let _ = this.update_in(cx, |this, _, cx| {
                    if this.chat.listed(asked, listing) && let Ok(profiles) = Profiles::load() { this.chat_push_state(&profiles, cx); }
                });
            }
            let checked = checked.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.chat.current_listing(asked) { return; }
                if let Err(e) = checked {
                    this.chat_toast("Could not check which agents are installed", e, Level::Error, Some(open_chat()), window, cx);
                }
                this.chat_warm(window, cx);
            });
        }).detach();
    }

    /// Reads the files `text` lists, off the UI thread, for the brain in use, then runs `then`,
    /// always: a load that ends on another thread gets an error.
    fn chat_load(&mut self, text: &str, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Result<Vec<files::Part>, String>, &mut Window, &mut Context<Self>) + 'static)
    {
        let accepts = match self.chat_installed().and_then(|()| self.chat.accepts(profiles, &self.person)) {
            Ok(accepts) => accepts,
            Err(e) => return then(self, Err(e), window, cx),
        };
        let (thread, text) = (self.chat.trace_thread(), text.to_owned());
        let paths = files::split(&text).1;
        cx.spawn_in(window, async move |this, cx| {
            let loaded = cx.background_executor().spawn(async move { files::load(&paths, accepts) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                // The brain may be another by now: read again, so a file it cannot take is said.
                if let Ok(profiles) = Profiles::load()
                    && this.chat.accepts(&profiles, &this.person).is_ok_and(|now| now != accepts)
                {
                    return this.chat_load(&text, &profiles, window, cx, then);
                }
                let loaded = if this.chat.trace_thread() == thread { loaded } else { Err("The chat moved to another thread while the files were read.".into()) };
                then(this, loaded, window, cx);
            });
        }).detach();
    }

    /// Which agents are installed, when the pane's first listing has not said yet.
    fn chat_installed(&mut self) -> Result<(), String> {
        if self.chat.listing.is_none() {
            // It normally has: the cached check is quick.
            let installed = mods::installed_cached(None, chat::agent_commands().into_values().collect(), crate::programs::installed)?;
            self.chat.listing = Some(chat::Listing { installed, ..Default::default() });
        }
        Ok(())
    }

    /// The person's message: starts the brain when the thread has none, then sends it.
    fn chat_message(&mut self, text: &str, files: Vec<files::Part>, spoken: bool, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        if !files.is_empty() && self.chat.question_waiting() {
            return self.chat_toast("Not sent", "The question above takes text only. Answer it, then send the files.".into(), Level::Info, Some(open_chat()), window, cx);
        }
        if self.chat.compacting() {
            return self.chat_toast("The thread is being summarized", "Its older turns are being folded into a summary. Send your message again in a moment.".into(), Level::Info, Some(open_chat()), window, cx);
        }
        self.chat.note_send_day(&memory::day(memory::now()));
        let notes = orchestrator::Instructions::of(self.person.orchestrator_instructions);
        if !notes.problems.is_empty() && notes.problems != self.chat.told_problems {
            self.chat_toast("Some of your instructions are not used", notes.problems.join("\n"), Level::Warning, Some(("chat.instructions".into(), json!({}))), window, cx);
        }
        self.chat.told_problems = notes.problems.clone();
        // The running agent has the instructions it started with: edited ones need a new start,
        // which resumes the thread.
        if self.chat.is_live() && !self.chat.running() && notes.section() != self.chat.notes { self.chat.cool(); }
        // The user wins over a relayed question, which goes to them.
        self.chat.end_relay();
        self.chat.drop_stale(profiles, &self.person);
        if !self.chat.is_live()
            && let Err(e) = self.chat_start(profiles, window, cx)
        {
            return self.chat_toast("The brain could not start", e, Level::Error, Some(open_config()), window, cx);
        }
        let Ok(brain) = self.chat.resolve(profiles, &self.person) else { return };
        self.chat.trace.configure(&self.person);
        self.chat.trace.brain(&brain.model, &brain.effort);
        let scene = self.orchestrator_scene();
        // A turn under way keeps its brain, also when the config now names another.
        let name = self.chat.live_brain().map_or(brain.name, str::to_owned);
        let (mut command, events) = self.chat.send(text, &name, scene);
        // Dictated words may be misheard, so this turn asks before more.
        if spoken { self.chat.spoken(); }
        if let BrainCommand::SendUser(prompt) | BrainCommand::Steer(prompt) = &mut command { prompt.files = files; }
        self.chat.command(command);
        self.chat_send(events, cx);
        self.chat_push_state(profiles, cx);
        // The composer lets go of the draft only now that the message is on its way.
        if let Some(view) = self.chat_view.as_ref().map(|slot| slot.view.clone()) {
            let sent = text.to_owned();
            window.defer(cx, move |window, cx| view.update(cx, |view, cx| view.accepted(&sent, window, cx)));
        }
    }

    /// Starts the brain for the current thread, resuming its saved session, and its event loop.
    fn chat_start(&mut self, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        self.chat_installed()?;
        let spec = self.chat.spec(profiles, &self.person, self.chat_open_work())?;
        let resolved = self.chat.resolve(profiles, &self.person)?;
        let (process, events) = brain::start_any(&spec).map_err(|e| match e { BrainEvent::Error { message, .. } => message, other => format!("{other:?}") })?;
        let model = match spec { brain::Start::Cli(spec) => spec.model, brain::Start::Api(_) => String::new() };
        let generation = self.chat.attach(process, resolved.name.clone(), resolved.program.clone(), model);
        self.chat.started_as(resolved);
        self.chat.notes = orchestrator::Instructions::of(self.person.orchestrator_instructions).section();
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(first) = events.recv().await {
                // A streaming reply is drawn once a frame: its pieces are gathered for one.
                if matches!(first, BrainEvent::TextDelta(_) | BrainEvent::ReasoningDelta(_)) { cx.background_executor().timer(FRAME).await; }
                let mut batch = vec![first];
                while let Ok(next) = events.try_recv() { batch.push(next); }
                for event in coalesce(batch) {
                    if this.update_in(cx, |this, window, cx| this.chat_event(generation, Some(event), window, cx)).is_err() { return; }
                }
            }
            let _ = this.update_in(cx, |this, window, cx| this.chat_event(generation, None, window, cx));
        });
        self.chat.set_task(task);
        Ok(())
    }

    /// One brain event (`None`: the process ended).
    fn chat_event(&mut self, generation: u64, event: Option<BrainEvent>, window: &mut Window, cx: &mut Context<Self>) {
        // config.toml is read only for the events that need it: a reply streams many deltas.
        let Some(event) = event else {
            let ended = self.chat.detach(generation);
            if !ended.is_empty() {
                self.chat_send(ended, cx);
                if let Ok(profiles) = Profiles::load() { self.chat_push_state(&profiles, cx); }
            }
            self.chat_apply_queued(window, cx);
            self.chat_follow_space(window, cx);
            return self.chat_housekeeping(window, cx);
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let Some(mapped) = self.chat.on_event(generation, event, now) else { return };
        self.chat_send(mapped.push, cx);
        if mapped.state && let Ok(profiles) = Profiles::load() { self.chat_push_state(&profiles, cx); }
        // Every call gets an answer: a brain waits for it.
        if let Some((call, tool, args)) = mapped.tool {
            match Profiles::load() {
                Ok(profiles) => self.chat_tool(call, tool, args, &profiles, window, cx),
                Err(e) => {
                    let reply = ToolReply::error(format!("Nothing was done. config.toml cannot be read: {e}"));
                    let step = self.chat.looked(&call, &reply);
                    self.chat_send(step, cx);
                    self.chat.tool_reply(call, reply);
                    self.chat_toast("The chat cannot read its brains", e, Level::Error, Some(open_config()), window, cx);
                }
            }
        }
        if let Some(alert) = mapped.alert { self.chat_alert(alert, window, cx); }
        if mapped.done.is_none() && mapped.problem.is_none() { return; }
        // The journal does not depend on config.toml reading well.
        if let Some(line) = &mapped.journal
            && self.person.memory_enabled
            && let Err(e) = memory::journal_append(&line.project, &line.brain, &line.ask, &line.outcome)
        {
            self.chat_toast("Could not write the memory journal", e, Level::Error, None, window, cx);
        }
        let profiles = match Profiles::load() {
            Ok(profiles) => profiles,
            Err(e) => {
                // Nothing can be folded or sent again: the turn is over, and the person is told why.
                self.chat.overflow_cancel();
                self.chat_follow_space(window, cx);
                let why = mapped.problem.map_or(e.clone(), |(message, _)| format!("{message} {e}"));
                return self.chat_toast("The chat cannot read its brains", why, Level::Error, Some(open_config()), window, cx);
            }
        };
        if mapped.done.is_some() { self.chat_push_state(&profiles, cx); }
        if let Some((message, fix)) = mapped.problem { self.chat_problem(&message, fix, &profiles, window, cx); }
        if let Some(usage) = mapped.done {
            self.chat_compact(usage, &profiles, window, cx);
            self.chat_overflowed(&profiles, window, cx);
            self.chat_apply_queued(window, cx);
            self.chat_check_plan(&profiles, window, cx);
            // A turn that switched spaces takes the chat there now.
            self.chat_follow_space(window, cx);
            self.chat_housekeeping(window, cx);
        }
    }

    /// The turn ended: a brain, model or effort change made during it takes effect now.
    fn chat_apply_queued(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(switch), Ok(profiles)) = (self.chat.take_queued(), Profiles::load()) else { return };
        self.chat_switched(&switch, &profiles, window, cx);
    }

    /// A turn ended without a problem: has the brain's plan used up its 5-hour or weekly limit?
    /// The check reads the agent's own usage files, so it runs off the UI thread and only here,
    /// at a turn's end. A hit takes the same path as a limit error.
    fn chat_check_plan(&mut self, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(r) = self.chat.resolve(profiles, &self.person) else { return };
        if self.chat.failed() || r.api.is_some() { return; }
        cx.spawn_in(window, async move |this, cx| {
            let agent = r.program.0.clone();
            if !cx.background_executor().spawn(async move { crate::usage::agent_exhausted(&agent) }).await { return; }
            let _ = this.update_in(cx, |this, window, cx| {
                let Ok(profiles) = Profiles::load() else { return };
                if this.chat.note_limit(&r.name) { this.chat_problem(&chat::plan_limit_message(&chat::brain_label(&r.name, &profiles)), Fix::SwitchBrain, &profiles, window, cx); }
            });
        }).detach();
    }

    /// A turn filled the context past `thread.compact_at`: one headless turn folds the older turns
    /// into the thread's summary, and the next message starts a new session from it.
    fn chat_compact(&mut self, usage: brain::TokenUsage, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.chat.start_compaction(usage, &self.person) else { return };
        self.chat_fold(job, profiles, window, cx);
    }

    /// One headless turn summarizes a fold's part.
    fn chat_fold(&mut self, job: chat::Compaction, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let spec = match self.chat.job_spec(profiles, &self.person, "") {
            Ok(spec) => spec,
            Err(e) => return self.chat_compacted(job, Err(e), window, cx),
        };
        let prompt = job.prompt();
        cx.spawn_in(window, async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { brain::oneshot_any(&spec, &prompt) }).await;
            let _ = this.update_in(cx, |this, window, cx| this.chat_compacted(job, reply, window, cx));
        }).detach();
    }

    fn chat_compacted(&mut self, job: chat::Compaction, reply: Result<String, String>, window: &mut Window, cx: &mut Context<Self>) {
        let (resend, here) = (self.chat.overflow_resend(&job), self.chat.shows(&job));
        match self.chat.finish_compaction(job, reply) {
            // The message waits until every part is folded.
            Ok(Some(next)) => match Profiles::load() {
                Ok(profiles) => return self.chat_fold(next, &profiles, window, cx),
                Err(e) => return self.chat_compacted(next, Err(e), window, cx),
            },
            Ok(None) => if let Some(sent) = resend {
                let profiles = match Profiles::load() {
                    Ok(profiles) => profiles,
                    Err(e) => return self.chat_not_resent(e, window, cx),
                };
                // The thread keeps paths only, so the files are read again. A report's text
                // names none: what a helper printed is never read as a file list.
                let paths: Vec<std::path::PathBuf> = match sent {
                    chat::Sent::User { texts, .. } => texts.iter().flat_map(|t| files::split(t).1).collect(),
                    chat::Sent::Report(_) => vec![],
                };
                if paths.is_empty() { return self.chat_resend(vec![], &profiles, window, cx); }
                let text = files::with_files("", paths.iter().map(std::path::PathBuf::as_path));
                return self.chat_load(&text, &profiles, window, cx, |this, loaded, window, cx| match (loaded, Profiles::load()) {
                    (Ok(files), Ok(profiles)) => this.chat_resend(files, &profiles, window, cx),
                    (loaded, profiles) => this.chat_not_resent(loaded.err().or(profiles.err()).unwrap_or_default(), window, cx),
                });
            },
            Err(e) => {
                // Another thread's wait is not this fold's to end.
                if here { self.chat.overflow_cancel(); }
                self.chat_toast("Could not summarize the thread", e, Level::Warning, Some(open_chat()), window, cx);
            }
        }
        // No retry is coming: a switch that waited for it happens now.
        self.chat_follow_space(window, cx);
        self.chat_housekeeping(window, cx);
    }

    /// The message that overflowed cannot go again: the person is told, and the chat is free.
    fn chat_not_resent(&mut self, why: String, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.overflow_cancel();
        self.chat_follow_space(window, cx);
        self.chat_toast("Not sent again", why, Level::Warning, Some(open_chat()), window, cx);
    }

    /// The thread was too long for the model: its older turns are folded, so the same message goes again, once.
    fn chat_resend(&mut self, files: Vec<files::Part>, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = self.chat_start(profiles, window, cx) {
            self.chat.overflow_cancel();
            self.chat_follow_space(window, cx);
            return self.chat_toast("The brain could not start", e, Level::Error, Some(open_config()), window, cx);
        }
        let scene = self.orchestrator_scene();
        let (mut command, events) = self.chat.resend(scene);
        if let BrainCommand::SendUser(prompt) = &mut command { prompt.files = files; }
        self.chat.command(command);
        self.chat_send(events, cx);
        self.chat_push_state(profiles, cx);
    }

    /// A turn ended for length: fold the older turns now, whatever `thread.compact_at` says.
    fn chat_overflowed(&mut self, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let job = match self.chat.overflow_fold(&self.person) {
            None => return,
            Some(Ok(job)) => job,
            Some(Err(e)) => return self.chat_toast("The message does not fit", e, Level::Error, Some(open_chat()), window, cx),
        };
        self.chat_fold(job, profiles, window, cx);
    }

    /// Appends the finished turns to the trace files off the UI thread. A full disk or an
    /// unwritable folder is told once; the chat goes on.
    pub(in crate::window) fn chat_write_trace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let batches = self.chat.trace.take();
        if batches.is_empty() { return; }
        let write = cx.background_executor().spawn(async move { batches.iter().try_for_each(|b| b.write()) });
        cx.spawn_in(window, async move |this, cx| {
            let Err(e) = write.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if !std::mem::replace(&mut this.chat.trace.told, true) {
                    this.chat_toast("Could not write the trace", e, Level::Warning, Some(open_config()), window, cx);
                }
            });
        }).detach();
    }

    /// Memory upkeep that waits for a quiet moment: notes a thread end, and starts the tidy when
    /// one is wanted and due (see `Chat::next_tidy`). Called when a turn, a thread or a process ends.
    fn chat_housekeeping(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat_write_trace(window, cx);
        let ended = self.chat.take_ended();
        let Some(store) = memory::Store::open() else { return };
        if ended && let Err(e) = store.note_thread_end() {
            self.chat_toast("Could not note the end of the thread in memory", e.to_string(), Level::Error, None, window, cx);
        }
        let review = self.person.memory_review;
        // With review off a tidy's proposals are dropped, so do not spend a turn on one.
        let due = || review != crate::settings::ReviewMode::Off && store.tidy_due(memory::now());
        if !self.chat.next_tidy(due) { return; }
        let spec = Profiles::load().and_then(|p| self.chat.job_spec(&p, &self.person, &self.person.memory_tidy_model));
        let spec = match spec {
            Ok(spec) => spec,
            Err(e) => return self.chat_tidied(Err(e), review, window, cx),
        };
        let prompt = store.tidy_prompt(memory::now(), Some(&self.chat.current().slug));
        cx.spawn_in(window, async move |this, cx| {
            let reply = cx.background_executor().spawn(async move { brain::oneshot_any(&spec, &prompt) }).await;
            let _ = this.update_in(cx, |this, window, cx| this.chat_tidied(reply, review, window, cx));
        }).detach();
    }

    /// The tidy's reply: proposals are applied or queued per `memory.review`. A failed tidy is
    /// toasted and counts as run for the day, so it does not repeat at every turn.
    fn chat_tidied(&mut self, reply: Result<String, String>, review: crate::settings::ReviewMode, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.tidy_finished();
        let Some(store) = memory::Store::open() else { return };
        let now = memory::now();
        let result = reply.and_then(|text| memory::apply_proposals(&store, &text, review, "tidy", now));
        if let Err(e) = store.tidy_done(now) { tracing::warn!("memory tidy state: {e}"); }
        match result {
            Ok(done) if !done.queued.is_empty() => {
                let body = format!("{} change{} to review: {}", done.queued.len(), if done.queued.len() == 1 { "" } else { "s" }, done.queued.join("; "));
                self.chat_toast("Memory tidy has suggestions", body, Level::Info, Some(("chat.memory".into(), json!({}))), window, cx);
            }
            Ok(_) => {}
            Err(e) => self.chat_toast("The memory tidy failed", e, Level::Warning, Some(open_chat()), window, cx),
        }
        self.chat_housekeeping(window, cx);
    }

    /// A brain failure. With a fallback brain it offers the switch (`[brain] switch = "ask"`),
    /// makes it (`"auto"`) or only reports.
    fn chat_problem(&mut self, message: &str, fix: Fix, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.chat.resolve(profiles, &self.person).map(|r| r.name).unwrap_or_default();
        let plan = chat::plan_switch(&self.person, &self.chat.offered(profiles, &self.person), &current);
        let (report, switched) = problem_report(message, fix, plan, |switch| self.chat.request(switch));
        // While Canopy is in the background a toast would be missed: one system notification instead.
        if !window.is_window_active() && self.person.orchestrator_notify != NotifyWhen::Never {
            self.chat_deliver(report, SEE_WHY, true, window, cx);
        } else {
            self.toast(report, window, cx);
        }
        if let Some(switch) = switched { self.chat_switched(&switch, profiles, window, cx); }
    }

    /// Follows the active space: its folder's thread, or the general one at Home.
    pub(in crate::window) fn chat_follow_space(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // First, so that a brain change that waited is not dropped by a move to another thread.
        self.chat_apply_queued(window, cx);
        let local = |s: &model::Space| (s.machine.is_none() && !s.folder.is_empty()).then(|| (Project::folder(std::path::Path::new(&s.folder)), self.model.space_name(s, &home())));
        let spaces: Vec<_> = self.model.spaces.iter().filter_map(local).collect();
        let shown = if self.has_canvas() { self.canvas_state.doc.room.as_deref().and_then(|r| self.model.space(r)) } else { self.model.active_space() };
        let active = shown.and_then(local).map_or_else(Project::general, |(p, _)| p);
        let before = self.chat.spaces().to_vec();
        if self.chat.set_spaces(spaces, active) {
            if let Ok(profiles) = Profiles::load() {
                self.chat_push_thread(&profiles, cx);
                // The thread left behind may still have a trace to write.
                self.chat_write_trace(window, cx);
            }
        // The header names its space, so a rename shows at once.
        } else if self.chat.spaces() != before && let Ok(profiles) = Profiles::load() {
            self.chat_push_state(&profiles, cx);
        }
        if let Some(why) = self.chat.take_lost_pick() {
            self.chat_toast("Could not open the thread you picked", why, Level::Warning, Some(open_chat()), window, cx);
        }
    }

    /// config.toml or programs.json changed: follow_space, and brain profiles that name an agent that cannot run.
    pub(in crate::window) fn chat_config_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A broken file was already reported by the settings loader.
        if let Some(slot) = &self.chat_view { slot.view.update(cx, |view, cx| view.set_prefs(&self.person, cx)); }
        // A changed provider or base URL changes what the microphone buttons show.
        self.voice_refresh(cx);
        let Ok(profiles) = Profiles::load() else { return };
        self.chat.configure_follow(self.person.orchestrator_follow_space);
        self.chat_follow_space(window, cx);
        self.chat_push_state(&profiles, cx);
        let problems = profiles.program_problems(&self.person);
        if !problems.is_empty() {
            self.chat_toast("A brain profile cannot run", problems.join("\n"), Level::Warning, Some(open_config()), window, cx);
        }
    }

    /// One command of the Memory pane (defaults/mods/memory): it asks for the index, forgets a file
    /// or answers a review item, and then gets the fresh index. Edits made elsewhere reach it when
    /// its own folder watch asks again.
    pub(in crate::window) fn memory_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let text = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or_default();
        let done = match name {
            // The person chose Forget on a file the pane names: that is the confirmation.
            "memory.forget" => memory::run_as_person(&["forget", "--yes", text("file")]),
            "memory.review" => memory::run_as_person(&["review", text("action"), &a["n"].as_u64().unwrap_or(0).to_string()]),
            _ => Ok(String::new()),
        };
        if let Err(e) = done { self.chat_toast("Memory was not changed", e, Level::Error, None, window, cx); }
        // The folder must exist for the pane to watch it.
        let index = memory::Store::open().map_or_else(|| json!({"enabled": false}), |s| { let _ = std::fs::create_dir_all(s.root()); s.index() });
        mods::send_command("memory", &json!({"name": "index", "args": index}).to_string());
    }

    /// The app is quitting: end the brain process.
    pub fn stop_chat(&mut self) {
        self.chat.shutdown();
        // The app is closing: no executor left to hand the last turn to.
        for batch in self.chat.trace.take() {
            if let Err(e) = batch.write() { tracing::warn!("{e}"); }
        }
    }
}

/// The chat pane's view. `stale`: it was hidden and missed events.
pub(in crate::window) struct ChatSlot {
    pub(in crate::window) view: Entity<ChatPane>,
    pub(in crate::window) stale: bool,
}

#[cfg(test)]
mod tests {
    use super::{BrainEvent, Fix, Requested, Switch, SwitchPlan, coalesce, problem_report};
    use serde_json::json;

    #[test]
    fn neighbouring_pieces_join_and_their_order_stays() {
        let text = |t: &str| BrainEvent::TextDelta(t.into());
        let thought = |t: &str| BrainEvent::ReasoningDelta(t.into());
        let events = vec![thought("a"), thought("b"), text("c"), text("d"), BrainEvent::Text("cd".into()), text("e")];
        assert_eq!(coalesce(events), [thought("ab"), text("cd"), BrainEvent::Text("cd".into()), text("e")]);
    }

    #[test]
    fn a_failure_offers_or_makes_the_switch_wherever_it_is_shown() {
        let next = || "codex".to_owned();
        let action = |t: &super::Toast| t.action.as_ref().map(|a| a.0.clone()).unwrap_or_default();
        let (ask, made) = problem_report("Limit.", Fix::SwitchBrain, SwitchPlan::Ask(next()), |_| panic!("asked, not made"));
        assert_eq!((action(&ask).as_str(), made), ("chat.brain", None));
        let (_, made) = problem_report("Limit.", Fix::SwitchBrain, SwitchPlan::Auto(next()), |_| Requested::Applied);
        assert_eq!(made, Some(Switch::Brain(next())));
        let (queued, made) = problem_report("Limit.", Fix::SwitchBrain, SwitchPlan::Auto(next()), |_| Requested::Queued);
        assert_eq!((action(&queued).as_str(), made), ("chat.apply_now", None));
        // A thread too long for its model gets a button, whatever brain it could switch to.
        let (stuck, made) = problem_report("Too long.", Fix::StartOver, SwitchPlan::Auto(next()), |_| panic!("asked, not made"));
        assert_eq!((action(&stuck).as_str(), made), ("chat.start_over", None));
        let note = crate::window::toast_json(&stuck);
        assert_eq!((&note["notification"]["actions"][0]["label"], &note["notification"]["action"]["name"]), (&json!("Start over"), &json!("canvas.pane_new")));
        let undo = crate::window::toast_json(&crate::window::Toast { title: "Applied".into(), body: None, level: crate::window::Level::Success, action: Some(("app.propose_undo".into(), json!({"id": "1"}))) });
        assert_eq!((&undo["notification"]["actions"][0]["label"], &undo["notification"]["action"]), (&json!("Undo"), &serde_json::Value::Null), "only the button undoes");
        let (key, _) = problem_report("No key.", Fix::KeyMissing, SwitchPlan::Auto(next()), |_| panic!("a key is fixed in place"));
        assert_eq!(action(&key), "chat.api_key");
    }
}

#[cfg(all(test, unix))]
#[path = "chat_pane_tests.rs"]
mod window_tests;
