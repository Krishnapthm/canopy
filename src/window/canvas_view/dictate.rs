//! Dictation in the window: what the microphone button shows, what a press or `voice.toggle`
//! does, and voice setup. The chat and the comment box share all of it; the recording itself is
//! src/voice/.

use super::*;
use crate::brain::profile::Profiles;
use crate::comments::CommentId;
use crate::settings::{VoiceProvider, VoiceSend};
use crate::voice::{self, Dictation, DictationEvent, Plan, Problem, State};
use ai_elements::{Mic, MicState};

/// What the buttons last found, so drawing them reads no file or keychain. Until then a press
/// finds out whether voice is set up.
pub(in crate::window) struct VoiceReady {
    ready: bool,
    /// `voice.toggle`'s key for the tooltip, as ` (key)`.
    key: String,
}
impl Global for VoiceReady {}

/// The dictation of the comment box last dictated into.
pub(super) struct CommentVoice {
    id: CommentId,
    pub(super) dictation: Entity<Dictation>,
    _events: [Subscription; 2],
}

impl CommentVoice {
    pub(super) fn holds(&self, id: &CommentId) -> bool { &self.id == id }
}

/// The button for a box whose dictation is `dictation`, `None` before the first press.
pub(in crate::window) fn mic(dictation: Option<&Dictation>, cx: &App) -> Mic {
    let found = cx.try_global::<VoiceReady>();
    let key = found.map_or("", |found| found.key.as_str());
    let (state, tooltip) = match dictation.map_or(State::Idle, Dictation::state) {
        State::Idle if found.is_some_and(|found| !found.ready) => (MicState::Muted, "Set up voice mode".to_owned()),
        State::Idle => (MicState::Ready, format!("Dictate{key}")),
        State::Connecting => (MicState::Connecting, "Recording while it connects: stop".to_owned()),
        State::Listening => (MicState::Listening, format!("Stop dictation{key}")),
        State::Phrases => (MicState::Listening, "Stop dictation. This server has no live transcription: words arrive at each pause".to_owned()),
        State::Finishing => (MicState::Connecting, "Adding the last words".to_owned()),
    };
    Mic { state, tooltip: tooltip.into() }
}

fn recording(state: State) -> bool { matches!(state, State::Connecting | State::Listening | State::Phrases) }

fn plan(person: &crate::settings::Person) -> Result<Plan, Problem> {
    Plan::new(person, &Profiles::load().map_err(Problem::Config)?)
}

impl AppWindow {
    /// Looks up in the background whether voice has what it needs, for the buttons.
    pub(in crate::window) fn voice_refresh(&mut self, cx: &mut Context<Self>) {
        // A test never reads the real keychain.
        if cfg!(test) { return; }
        let plan = plan(&self.person).ok();
        let key = action_key(&crate::keys::listing(), "voice.toggle").map_or_else(String::new, |k| format!(" ({k})"));
        let ready = cx.background_executor().spawn(async move { plan.is_some_and(|plan| plan.key(crate::secret::get).is_ok()) });
        cx.spawn(async move |this, cx| {
            let ready = ready.await;
            let _ = this.update(cx, |_, cx| {
                cx.set_global(VoiceReady { ready, key });
                cx.notify();
            });
        }).detach();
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
        if cx.try_global::<VoiceReady>().is_some_and(|found| !found.ready) { return self.voice_setup_form(window, cx); }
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

    /// `voice.toggle`: stops what records, else dictates into the focused comment box, else the
    /// orchestrator's.
    pub(in crate::window) fn voice_toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = cx.try_global::<voice::Active>().and_then(|a| a.0.upgrade()).filter(|d| recording(d.read(cx).state()));
        if let Some(active) = active { return active.update(cx, |d, cx| d.stop(true, cx)); }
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
        if problem == Problem::NotSetUp { return self.voice_setup_form(window, cx); }
        let (title, body) = problem.toast();
        let action = problem.fixed_in_setup().then(|| ("voice.setup".to_owned(), json!({})));
        self.toast(Toast { title: title.into(), body: Some(body), level: Level::Error, action }, window, cx);
    }

    /// The form. The key is typed only here and goes from it to the keychain.
    fn voice_setup_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        const ID: &str = "voice-setup";
        if self.overlays.iter().any(|o| o.id == ID) { return; }
        let provider = self.person.voice_provider.unwrap_or(VoiceProvider::Openai);
        let spec = json!({ "mod": "prompt", "kind": "dialog", "width": 460, "props": {
            "title": "Set up voice mode", "submit": "Save", "command": { "name": "voice.setup", "args": {} },
            "fields": [
                { "field": "provider", "label": "Provider", "value": provider, "choices": ["openai", "compatible", "elevenlabs"] },
                { "field": "model", "label": "Model", "value": self.person.voice_model, "hint": "Empty uses the provider's model for live dictation" },
                { "field": "base_url", "label": "Base URL", "value": self.person.voice_base_url, "hint": "Only for compatible, such as http://localhost:8000/v1" },
                { "field": "key", "label": "Key", "value": "", "secret": true, "hint": "Kept in your system keychain, never in config.toml. Empty keeps the saved one" },
            ] } });
        self.open_overlay(ID.into(), spec, window, cx);
    }

    /// `voice.setup`: without a provider, the form; with one, saves it.
    pub(in crate::window) fn voice_setup(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let text = |k: &str| a.get(k).and_then(Value::as_str).map(str::trim);
        let Some(provider) = text("provider") else { return self.voice_setup_form(window, cx) };
        let saved = self.voice_save(provider, text("model"), text("base_url"), text("key").unwrap_or_default());
        let (title, body, level, action) = match saved {
            Ok(true) => ("Voice mode is set up", "Press the microphone button and speak.".to_owned(), Level::Success, None),
            Ok(false) => ("Voice mode needs a key", "Add the provider's key in voice setup.".to_owned(), Level::Warning, Some(("voice.setup".to_owned(), json!({})))),
            Err(e) => ("Voice setup was not saved", e, Level::Error, Some(("voice.setup".to_owned(), json!({})))),
        };
        self.toast(Toast { title: title.into(), body: Some(body), level, action }, window, cx);
        self.voice_refresh(cx);
    }

    /// Writes `[voice]` and the key, then says whether dictation has what it needs.
    fn voice_save(&mut self, provider: &str, model: Option<&str>, base_url: Option<&str>, key: &str) -> Result<bool, String> {
        let provider: VoiceProvider = serde_json::from_value(json!(provider)).map_err(|_| "provider is openai, compatible or elevenlabs".to_owned())?;
        let mut person = self.person.clone();
        person.voice_provider = Some(provider);
        if let Some(model) = model { person.voice_model = model.to_owned(); }
        if let Some(base_url) = base_url { person.voice_base_url = base_url.to_owned(); }
        // Checked before anything is written.
        let plan = plan(&person).map_err(|p| p.toast().1)?;
        crate::settings::set_setting("voice.provider", &json!(provider))?;
        crate::settings::set_setting("voice.model", &json!(person.voice_model))?;
        crate::settings::set_setting("voice.base_url", &json!(person.voice_base_url))?;
        self.person = person;
        // The plan's first name is the one for this server.
        if !key.is_empty() && let Some(account) = plan.accounts.first() { crate::secret::set(account, key)?; }
        Ok(plan.key(crate::secret::get).is_ok())
    }
}
