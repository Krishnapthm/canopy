//! Dictation in the window: what the microphone button shows, what a press or `voice.toggle`
//! does, and voice setup. The chat and the comment box share all of it; the recording itself is
//! src/voice/.

use super::*;
use crate::brain::profile::Profiles;
use crate::comments::CommentId;
use crate::settings::{KeyMode, VoiceProvider, VoiceSend};
use crate::voice::{self, Dictation, DictationEvent, Plan, Problem, State};
use ai_elements::{MenuItem, Mic, MicState};

/// The id of the microphone menu's row that opens Settings. No device id looks like it.
const VOICE_SETTINGS: &str = "voice-settings";

/// What the buttons last found, so drawing them reads no file or keychain.
pub(in crate::window) struct VoiceReady {
    /// Dictation can be used and `voice.button` is on.
    show: bool,
    /// `voice.toggle`'s key for the tooltip, as ` (key)`.
    key: String,
}
impl Global for VoiceReady {}

/// The dictation shortcut is held (`voice.key_mode = "hold"`): letting go stops.
pub(in crate::window) struct Hold {
    #[cfg(target_os = "macos")]
    monitor: Option<objc2::rc::Retained<objc2::runtime::AnyObject>>,
    _released: Task<()>,
    /// Letting go in another application is not seen here, so leaving the window stops too.
    _left: Subscription,
}

#[cfg(target_os = "macos")]
impl Drop for Hold {
    fn drop(&mut self) {
        // SAFETY: the token came from AppKit's local monitor API on the window thread.
        if let Some(monitor) = self.monitor.take() { unsafe { objc2_app_kit::NSEvent::removeMonitor(&monitor) } }
    }
}

/// The dictation of the comment box last dictated into.
pub(super) struct CommentVoice {
    id: CommentId,
    pub(super) dictation: Entity<Dictation>,
    _events: [Subscription; 2],
}

impl CommentVoice {
    pub(super) fn holds(&self, id: &CommentId) -> bool { &self.id == id }
}

/// The button for a box whose dictation is `dictation`, `None` before the first press. No button
/// while dictation cannot be used or is hidden, unless this one records.
pub(in crate::window) fn mic(dictation: Option<&Dictation>, cx: &App) -> Option<Mic> {
    let found = cx.try_global::<VoiceReady>();
    let key = found.map_or("", |found| found.key.as_str());
    let (state, tooltip) = match dictation.map_or(State::Idle, Dictation::state) {
        State::Idle if !found.is_some_and(|found| found.show) => return None,
        State::Idle => (MicState::Ready, format!("Dictate{key}")),
        State::Connecting => (MicState::Connecting, "Recording while it connects: stop".to_owned()),
        State::Listening => (MicState::Listening, format!("Stop dictation{key}")),
        State::Phrases => (MicState::Listening, "Stop dictation. This server has no live transcription: words arrive at each pause".to_owned()),
        State::Finishing => (MicState::Connecting, "Adding the last words".to_owned()),
    };
    Some(Mic { state, tooltip: tooltip.into(), menu: true })
}

fn recording(state: State) -> bool { matches!(state, State::Connecting | State::Listening | State::Phrases) }

fn plan(person: &crate::settings::Person) -> Result<Plan, Problem> {
    Plan::new(person, &Profiles::load().map_err(Problem::Config)?, voice::apple::supported())
}

impl AppWindow {
    /// Looks up in the background whether voice has what it needs, for the buttons.
    pub(in crate::window) fn voice_refresh(&mut self, cx: &mut Context<Self>) {
        // A test never reads the real keychain.
        if cfg!(test) { return; }
        let plan = plan(&self.person).ok();
        let key = action_key(&crate::keys::listing(), "voice.toggle").map_or_else(String::new, |k| format!(" ({k})"));
        let button = self.person.voice_button;
        let ready = cx.background_executor().spawn(async move { plan.is_some_and(|plan| plan.ready(crate::secret::get)) });
        cx.spawn(async move |this, cx| {
            let show = ready.await && button;
            let _ = this.update(cx, |_, cx| {
                cx.set_global(VoiceReady { show, key });
                cx.notify();
            });
        }).detach();
        // The Voice page shows what a setting it just changed did.
        if self.canvas_state.voice_page {
            self.canvas_state.voice_page = self.overlays.iter().any(|o| o.id == "settings");
            if self.canvas_state.voice_page { self.voice_tell(cx); }
        }
    }

    /// The names a speech model should know: what is open.
    fn voice_names(&self) -> Vec<String> {
        let scene = self.orchestrator_scene();
        scene.rows.into_iter().map(|row| row.name)
            .chain(scene.spaces.into_iter().map(|space| space.name))
            .chain(scene.agents)
            .collect()
    }

    /// A press on a box's microphone: start, or stop and take the last words.
    fn voice_press(&mut self, dictation: &Entity<Dictation>, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        match dictation.read(cx).state() {
            state if recording(state) => return dictation.update(cx, |d, cx| d.stop(true, cx)),
            State::Finishing => return,
            State::Idle | State::Connecting | State::Listening | State::Phrases => {}
        }
        match plan(&self.person) {
            Ok(plan) => {
                let keywords = voice::keywords(&self.voice_names());
                dictation.update(cx, |d, cx| d.start(plan, keywords, send, window, cx));
            }
            Err(problem) => self.voice_problem(problem, window, cx),
        }
    }

    pub(in crate::window) fn voice_press_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dictation) = self.chat_view.as_ref().map(|slot| slot.view.read(cx).voice.clone()) else { return };
        self.voice_press(&dictation, self.person.voice_send == VoiceSend::Auto, window, cx);
    }

    /// The comment box's microphone. A comment is never sent by stopping.
    pub(super) fn voice_press_comment(&mut self, id: CommentId, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.comment_voice.as_ref().is_none_or(|voice| !voice.holds(&id)) {
            let Some(input) = self.canvas_state.comment_inputs.get(&id).cloned() else { return };
            let dictation = cx.new(|cx| Dictation::new(&input, window, cx));
            let events = [
                cx.subscribe_in(&dictation, window, |this, _, event, window, cx| match event {
                    DictationEvent::Failed(problem) => this.voice_problem(problem.clone(), window, cx),
                    DictationEvent::Send => {}
                }),
                cx.observe(&dictation, |_, _, cx| cx.notify()),
            ];
            self.canvas_state.comment_voice = Some(CommentVoice { id, dictation, _events: events });
        }
        let Some(dictation) = self.canvas_state.comment_voice.as_ref().map(|voice| voice.dictation.clone()) else { return };
        self.voice_press(&dictation, false, window, cx);
    }

    /// The comment `id` is saved or sent as it reads now: no more words go into it.
    pub(super) fn voice_end_comment(&mut self, id: &CommentId, cx: &mut Context<Self>) {
        if let Some(voice) = self.canvas_state.comment_voice.as_ref().filter(|voice| voice.holds(id)) {
            voice.dictation.update(cx, |d, cx| d.cancel(cx));
        }
    }

    /// The dictation that records, if any.
    fn voice_active(&self, cx: &App) -> Option<Entity<Dictation>> {
        cx.try_global::<voice::Active>().and_then(|a| a.0.upgrade()).filter(|d| recording(d.read(cx).state()))
    }

    /// `voice.toggle`: stops what records, else dictates into the focused comment box, else the
    /// orchestrator's. With `voice.key_mode = "hold"` it records until the shortcut is let go.
    pub(in crate::window) fn voice_toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A held key repeats its command.
        if self.canvas_state.voice_hold.is_some() { return; }
        if let Some(active) = self.voice_active(cx) { return active.update(cx, |d, cx| d.stop(true, cx)); }
        self.voice_dictate(window, cx);
        // From the palette or a menu nothing is held, so it toggles.
        if self.person.voice_key_mode == KeyMode::Hold && window.modifiers().modified() && self.voice_active(cx).is_some() { self.voice_hold(window, cx); }
    }

    /// Watches for the shortcut being let go. macOS sends a window no key-up while Cmd is held, but
    /// an application's own event monitor sees it; the modifiers and other systems come through
    /// [`Self::voice_release`].
    fn voice_hold(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (release, released) = async_channel::bounded::<()>(1);
        #[cfg(target_os = "macos")]
        let monitor = {
            let handler = block2::RcBlock::new(move |event: std::ptr::NonNull<objc2_app_kit::NSEvent>| {
                let _ = release.try_send(());
                event.as_ptr()
            });
            // SAFETY: a local monitor sees only this application's events and returns them unchanged.
            unsafe { objc2_app_kit::NSEvent::addLocalMonitorForEventsMatchingMask_handler(objc2_app_kit::NSEventMask::KeyUp, &handler) }
        };
        #[cfg(not(target_os = "macos"))]
        drop(release);
        let task = cx.spawn_in(window, async move |this, cx| {
            if released.recv().await.is_ok() { let _ = this.update(cx, |this, cx| this.voice_release(cx)); }
        });
        let left = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() { this.voice_release(cx); }
        });
        self.canvas_state.voice_hold = Some(Hold { #[cfg(target_os = "macos")] monitor, _released: task, _left: left });
    }

    /// The held dictation shortcut, or part of it, was let go.
    pub(in crate::window) fn voice_release(&mut self, cx: &mut Context<Self>) {
        if self.canvas_state.voice_hold.take().is_none() { return; }
        if let Some(active) = self.voice_active(cx) { active.update(cx, |d, cx| d.stop(true, cx)); }
    }

    /// Starts dictating where the keyboard is, else in the orchestrator's box.
    fn voice_dictate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let comment = self.canvas_state.comment_inputs.iter()
            .find(|(_, input)| input.focus_handle(cx).is_focused(window)).map(|(id, _)| id.clone());
        if let Some(id) = comment { return self.voice_press_comment(id, window, cx); }
        if self.has_canvas() && !self.canvas_state.doc.orchestrator.open { self.open_orchestrator(true, window, cx); }
        self.sync_chat(window, cx);
        let Some(prompt) = self.chat_view.as_ref().map(|slot| slot.view.read(cx).prompt.clone()) else {
            return self.fail("Open the orchestrator or a comment box, then dictate.");
        };
        prompt.update(cx, |prompt, cx| prompt.focus(window, cx));
        self.voice_press_chat(window, cx);
    }

    /// Why dictation did not start or stopped, as a toast that says the fix.
    pub(in crate::window) fn voice_problem(&mut self, problem: Problem, window: &mut Window, cx: &mut Context<Self>) {
        if problem == Problem::NotSetUp { return self.voice_setup(window, cx); }
        let (title, body) = problem.toast();
        let fix = if problem == Problem::NeedsDownload { "voice.download" } else { "voice.setup" };
        let action = problem.fixed_in_setup().then(|| (fix.to_owned(), json!({})));
        // The dictation goes on with another microphone.
        let level = if problem == Problem::MicFallback { Level::Warning } else { Level::Error };
        self.toast(Toast { title: title.into(), body: Some(body), level, action }, window, cx);
    }

    /// `voice.setup`: Settings at its Voice page. A key is typed only there.
    pub(in crate::window) fn voice_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run("app.settings", json!({ "section": "voice" }), window, cx);
    }

    /// The microphones and the way to Settings, from the arrow beside the button. They are looked
    /// up now, so nothing watches for devices.
    pub(in crate::window) fn voice_mic_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.chat_view.as_ref().map(|slot| slot.view.read(cx).prompt.clone()) else { return };
        let chosen = self.person.voice_microphone.clone();
        let found = cx.background_executor().spawn(async { voice::microphones() });
        cx.spawn_in(window, async move |_, cx| {
            let rows: Vec<MenuItem> = std::iter::once(voice::Microphone { id: String::new(), name: "System default".into() }).chain(found.await)
                .map(|m| MenuItem::new(m.id.clone(), m.name).checked(m.id == chosen))
                .chain([MenuItem::separator(), MenuItem::new(VOICE_SETTINGS, "Voice settings")]).collect();
            let _ = prompt.update_in(cx, |prompt, window, cx| prompt.open_mic_menu(rows, keyboard, window, cx));
        }).detach();
    }

    pub(in crate::window) fn voice_mic_pick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if id == VOICE_SETTINGS { return self.voice_setup(window, cx); }
        match crate::settings::set_setting("voice.microphone", &json!(id)) {
            Ok(_) => self.person.voice_microphone = id.to_owned(),
            Err(e) => self.toast(Toast { title: "The microphone was not saved".into(), body: Some(e), level: Level::Error, action: None }, window, cx),
        }
    }

    /// `voice.status`, `voice.key`, `voice.key_remove` and `voice.download`, for the Voice page.
    pub(in crate::window) fn voice_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let done = match name {
            "voice.status" => { self.canvas_state.voice_page = true; Ok(()) }
            "voice.download" => { self.voice_download(window, cx); Ok(()) }
            _ => self.voice_key(a, name == "voice.key_remove"),
        };
        if let Err(e) = done {
            self.toast(Toast { title: "The key was not changed".into(), body: Some(e), level: Level::Error, action: None }, window, cx);
        }
        if name.starts_with("voice.key") {
            self.voice_refresh(cx);
            // The chat's model list has this provider's models too.
            self.chat_refresh(window, cx);
        } else {
            self.voice_tell(cx);
        }
    }

    /// Saves or removes the provider's key in the system keychain. Nothing else ever holds it.
    fn voice_key(&self, a: &Value, remove: bool) -> Result<(), String> {
        let text = |k: &str| a.get(k).and_then(Value::as_str).map(str::trim).unwrap_or_default();
        let provider: VoiceProvider = serde_json::from_value(json!(text("provider"))).map_err(|_| "provider is openai, elevenlabs or local".to_owned())?;
        let accounts = voice::accounts(provider, &self.person, &Profiles::load()?).map_err(|p| p.toast().1)?;
        let account = accounts.first().ok_or("Apple dictation needs no key")?;
        if remove { crate::secret::remove(account) } else { crate::secret::set(account, text("key")) }
    }

    fn voice_download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The Voice page says it in place; from the toast nothing else would.
        if !self.overlays.iter().any(|o| o.id == "settings") {
            self.toast(Toast { title: "Downloading Apple's speech model".into(), body: Some("You can keep working. Canopy tells you when it is ready.".into()), level: Level::Info, action: None }, window, cx);
        }
        let language = self.person.voice_language.clone();
        let done = cx.background_executor().spawn(async move { voice::apple::download(&language) });
        cx.spawn_in(window, async move |this, cx| {
            let done = done.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let (title, body, level) = match done {
                    Ok(()) => ("Apple dictation is ready", "Press the microphone button and speak.".to_owned(), Level::Success),
                    Err(e) => ("The speech model was not downloaded", e, Level::Error),
                };
                this.toast(Toast { title: title.into(), body: Some(body), level, action: None }, window, cx);
                this.voice_tell(cx);
            });
        }).detach();
    }

    /// Tells the open Voice page what there is: Apple's model, saved keys (never the keys), the
    /// live models and the microphones. OpenAI is asked for its models only with a key and only
    /// while it is the provider.
    fn voice_tell(&mut self, cx: &mut Context<Self>) {
        // A test never reads the real keychain or devices.
        if cfg!(test) { return; }
        let person = self.person.clone();
        let found = cx.background_executor().spawn(async move {
            let provider = voice::provider(&person, voice::apple::supported());
            let profiles = Profiles::load().unwrap_or_default();
            let key = |p: VoiceProvider| voice::accounts(p, &person, &profiles).ok()
                .and_then(|names| names.iter().find_map(|name| crate::secret::get(name).ok().flatten()));
            let openai = key(VoiceProvider::Openai);
            let listed = openai.as_deref().filter(|_| provider == Some(VoiceProvider::Openai) && person.brain_list_models)
                .map(crate::brain::catalog::openai_live_models);
            // An empty list means OpenAI answered without one, so the known one stands.
            let (models, problem) = match listed {
                Some(Ok(models)) if !models.is_empty() => (models, None),
                Some(Err(e)) => (vec![voice::OPENAI_MODEL.to_owned()], Some(e)),
                Some(Ok(_)) | None => (vec![voice::OPENAI_MODEL.to_owned()], None),
            };
            json!({ "voice": {
                "provider": provider, "apple": voice::apple::status(&person.voice_language), "apple_supported": voice::apple::supported(),
                "keys": { "openai": openai.is_some(), "elevenlabs": key(VoiceProvider::Elevenlabs).is_some(), "local": key(VoiceProvider::Local).is_some() },
                "models": { "openai": models, "elevenlabs": voice::ELEVENLABS_MODELS }, "models_problem": problem,
                "recommended": { "openai": voice::OPENAI_MODEL, "elevenlabs": voice::ELEVENLABS_MODELS[0] },
                "microphones": voice::microphones(),
            } })
        });
        cx.spawn(async move |_, _| { let found = found.await; crate::mods::send_command("frame-settings", &found.to_string()); }).detach();
    }
}
