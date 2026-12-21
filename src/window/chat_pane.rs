//! Window glue for the orchestrator chat (controller in src/chat.rs, pane in defaults/mods/chat).
//! It runs the `chat.*` commands, starts the brain process on a thread's first message, carries
//! its events to the pane and raises the toasts. Nothing here polls: the event loop awaits the
//! brain's channel and exists only while a process does.
use super::*;
use crate::brain::{self, BrainCommand, BrainEvent, Fix, profile::Profiles};
use crate::chat;
use crate::settings::BrainSwitch;
use crate::thread::{Decision, Project};

/// Opens the chat pane (a toast's jump target).
fn open_chat() -> (String, Value) { ("canvas.pane_new".into(), json!({"kind": "mod:chat"})) }
fn open_config() -> (String, Value) { ("canvas.pane_new".into(), json!({"kind": "file", "path": crate::config::path()})) }

impl AppWindow {
    /// Sends `{name, args}` events to every shown chat pane. A closed pane misses them: it asks
    /// for the state and history again when it opens.
    fn chat_send(&self, events: Vec<Value>) {
        for event in events { mods::send_command("chat", &event.to_string()); }
    }

    fn chat_push_state(&self, profiles: &Profiles) {
        self.chat_send(vec![json!({"name": "state", "args": self.chat.state(profiles, &self.person)})]);
    }

    /// Replaces the pane's view of the thread: history, then state.
    fn chat_push_thread(&self, profiles: &Profiles) {
        self.chat_send(vec![self.chat.history()]);
        self.chat_push_state(profiles);
    }

    fn chat_toast(&mut self, title: &str, body: String, level: Level, action: Option<(String, Value)>, window: &mut Window, cx: &mut Context<Self>) {
        self.toast(Toast { title: title.into(), body: Some(body), level, action }, window, cx);
    }

    /// Runs one `chat.*` command, sent by the pane.
    pub(in crate::window) fn chat_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let profiles = match Profiles::load() {
            Ok(p) => p,
            Err(e) => return self.chat_toast("The chat cannot read its brains", e, Level::Error, Some(open_config()), window, cx),
        };
        let text = |k: &str| a.get(k).and_then(Value::as_str);
        match name {
            "chat.hello" => {
                self.chat_follow_space(window, cx);
                self.chat_send(vec![self.chat.history()]);
                if self.chat.listing.is_some() { self.chat_push_state(&profiles); }
                self.chat_refresh(window, cx);
            }
            "chat.send" => {
                let Some(body) = text("text").map(str::trim).filter(|t| !t.is_empty()) else { return self.fail("chat.send needs text") };
                self.chat_message(body, &profiles, window, cx);
            }
            "chat.stop" => self.chat.command(BrainCommand::Interrupt),
            "chat.approve" => {
                let decision = match text("decision") {
                    Some("allow") => Decision::Allowed,
                    Some("deny") => Decision::Denied,
                    Some("always") => Decision::Always,
                    _ => return self.fail("chat.approve decision is allow, deny or always"),
                };
                match self.chat.approve(text("id").unwrap_or_default(), decision) {
                    Ok((command, entry)) => { self.chat.command(command); self.chat_send(vec![entry]); self.chat_push_state(&profiles); }
                    Err(e) => self.fail(e),
                }
            }
            "chat.brain" => {
                let Some(next) = text("name").map(str::to_owned).or_else(|| self.chat.next_brain(&profiles, &self.person)) else { return self.fail("no other brain is installed") };
                self.chat_switch_brain(&next, false, &profiles, window, cx);
            }
            "chat.model" => match self.chat.set_model(text("model").unwrap_or_default()) {
                Ok(()) => self.chat_push_state(&profiles),
                Err(e) => self.fail(e),
            },
            "chat.effort" => match self.chat.set_effort(text("effort").unwrap_or_default()) {
                Ok(()) => self.chat_push_state(&profiles),
                Err(e) => self.fail(e),
            },
            "chat.project" => {
                let follow = a.get("follow").and_then(Value::as_bool) == Some(true);
                if !follow && text("slug").is_none() { return self.fail("chat.project needs slug or follow: true"); }
                match self.chat.pick_project(if follow { None } else { text("slug") }) {
                    Ok(true) => self.chat_push_thread(&profiles),
                    Ok(false) => self.chat_push_state(&profiles),
                    Err(e) => self.fail(e),
                }
            }
            "chat.new_thread" => { self.chat.new_thread(); self.chat_push_thread(&profiles); }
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

    /// Switches the brain: a notice in the thread, then the new brain's models are listed.
    fn chat_switch_brain(&mut self, name: &str, force: bool, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        if !self.chat.offered(profiles, &self.person).iter().any(|n| n == name) {
            return self.fail(format!("{name} is not an installed brain"));
        }
        match self.chat.set_brain(name, force) {
            Ok(events) => {
                self.chat_send(events);
                self.chat_push_state(profiles);
                self.chat_refresh(window, cx);
            }
            Err(e) => self.fail(e),
        }
    }

    /// Lists the installed brains and the current brain's models off the UI thread, then tells the pane.
    fn chat_refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(profiles) = Profiles::load() else { return };
        let program = self.chat.wanted_program(&profiles, &self.person);
        let (commands, cwd) = (chat::agent_commands(), self.chat.current().folder.clone().unwrap_or_else(mods::home));
        cx.spawn_in(window, async move |this, cx| {
            let (checked, listing) = cx.background_executor().spawn(async move { chat::load_listing(&commands, program, &cwd) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.chat.listing = Some(listing);
                if let Err(e) = checked {
                    this.chat_toast("Could not check which agents are installed", e, Level::Error, Some(open_chat()), window, cx);
                }
                let Ok(profiles) = Profiles::load() else { return };
                this.chat_push_state(&profiles);
                // The brain in use may differ from the one asked for (not installed): its models come next.
                let listed = this.chat.listing.as_ref().and_then(|l| l.models_for.clone());
                if this.chat.resolve(&profiles, &this.person).is_ok_and(|r| listed.as_ref() != Some(&r.program)) {
                    this.chat_refresh(window, cx);
                }
            });
        }).detach();
    }

    /// The person's message: starts the brain when the thread has none, then sends it.
    fn chat_message(&mut self, text: &str, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        if !self.chat.is_live()
            && let Err(e) = self.chat_start(profiles, window, cx)
        {
            return self.chat_toast("The brain could not start", e, Level::Error, Some(open_config()), window, cx);
        }
        let Ok(brain) = self.chat.resolve(profiles, &self.person) else { return };
        let (command, events) = self.chat.send(text, &brain.name);
        self.chat.command(command);
        self.chat_send(events);
        self.chat_push_state(profiles);
    }

    /// Starts the brain for the current thread, resuming its saved session, and its event loop.
    fn chat_start(&mut self, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if self.chat.listing.is_none() {
            // The pane's first listing has not finished (it normally has): the cached check is quick.
            let installed = mods::installed_cached(None, chat::agent_commands().into_values().collect(), crate::programs::installed)?;
            self.chat.listing = Some(chat::Listing { installed, ..Default::default() });
        }
        let spec = self.chat.spec(profiles, &self.person)?;
        let name = self.chat.resolve(profiles, &self.person)?.name;
        let (process, events) = brain::start(&spec).map_err(|e| match e { BrainEvent::Error { message, .. } => message, other => format!("{other:?}") })?;
        let generation = self.chat.attach(process, name, spec.program);
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update_in(cx, |this, window, cx| this.chat_event(generation, Some(event), window, cx)).is_err() { return; }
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
            if !ended.is_empty() && let Ok(profiles) = Profiles::load() { self.chat_send(ended); self.chat_push_state(&profiles); }
            return;
        };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let Some(mapped) = self.chat.on_event(generation, event, now) else { return };
        self.chat_send(mapped.push);
        if mapped.done.is_none() && mapped.problem.is_none() { return; }
        let Ok(profiles) = Profiles::load() else { return };
        if mapped.done.is_some() { self.chat_push_state(&profiles); }
        if let Some((message, fix)) = mapped.problem { self.chat_problem(&message, fix, &profiles, window, cx); }
    }

    /// A brain failure as a toast. With a fallback brain it offers the switch (`[brain] switch =
    /// "ask"`), makes it (`"auto"`) or only reports.
    fn chat_problem(&mut self, message: &str, fix: Fix, profiles: &Profiles, window: &mut Window, cx: &mut Context<Self>) {
        let title = match fix {
            Fix::Login => "The brain needs you to sign in",
            Fix::Install => "The brain's CLI is missing",
            Fix::Retry | Fix::None | Fix::SwitchBrain => "The brain stopped",
        };
        let current = self.chat.resolve(profiles, &self.person).map(|r| r.name).unwrap_or_default();
        let next = chat::fallback(&self.person, &self.chat.offered(profiles, &self.person), &current);
        match (self.person.brain_switch, next) {
            (BrainSwitch::Auto, Some(next)) => {
                self.chat_toast(title, format!("{message} Switched to {next}: send your message again."), Level::Warning, Some(open_chat()), window, cx);
                if let Ok(events) = self.chat.set_brain(&next, true) {
                    self.chat_send(events);
                    self.chat_push_state(profiles);
                    self.chat_refresh(window, cx);
                }
            }
            (BrainSwitch::Ask, Some(next)) => {
                self.chat_toast(title, format!("{message} Click to switch to {next}."), Level::Warning, Some(("chat.brain".into(), json!({"name": next}))), window, cx);
            }
            _ => self.chat_toast(title, message.to_owned(), Level::Error, Some(open_chat()), window, cx),
        }
    }

    /// Follows the active space: its folder's thread, or the general one at Home.
    pub(in crate::window) fn chat_follow_space(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        let local = |s: &model::Space| (s.machine.is_none() && !s.folder.is_empty()).then(|| (Project::folder(std::path::Path::new(&s.folder)), self.model.space_name(s, &home())));
        let spaces: Vec<_> = self.model.spaces.iter().filter_map(local).collect();
        let shown = if self.has_canvas() { self.canvas_state.doc.room.as_deref().and_then(|r| self.model.space(r)) } else { self.model.active_space() };
        let active = shown.and_then(local).map_or_else(Project::general, |(p, _)| p);
        if self.chat.set_spaces(spaces, active)
            && let Ok(profiles) = Profiles::load()
        {
            self.chat_push_thread(&profiles);
        }
    }

    /// config.toml or programs.json changed: follow_space, and brain profiles that name an agent that cannot run.
    pub(in crate::window) fn chat_config_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A broken file was already reported by the settings loader.
        let Ok(profiles) = Profiles::load() else { return };
        if self.chat.set_follow(self.person.orchestrator_follow_space) { self.chat_push_thread(&profiles); }
        let problems = profiles.program_problems(&self.person);
        if !problems.is_empty() {
            self.chat_toast("A brain profile cannot run", problems.join("\n"), Level::Warning, Some(open_config()), window, cx);
        }
    }

    /// The app is quitting: end the brain process.
    pub fn stop_chat(&mut self) { self.chat.shutdown(); }
}
