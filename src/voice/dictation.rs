//! Dictation attached to one textarea: the chat's box or a comment's. The field stays an ordinary
//! field; words go in at a live insertion point as they arrive. One dictation records at a time,
//! and it stops when its box loses the keyboard, so the microphone is never on for a box the user
//! left.

use gpui::{App, Context, Entity, EntityInputHandler as _, EventEmitter, Global, Subscription, Task, WeakEntity, Window};
use gpui_base::input::{InputEvent, TextareaState};

use super::session::{Session, Update};
use super::{Plan, Problem, Reducer};

/// The dictation that records, if any.
pub struct Active(pub WeakEntity<Dictation>);
impl Global for Active {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Connecting,
    Listening,
    /// Listening to a server that answers at each pause.
    Phrases,
    /// The microphone is closed and the last words are on their way.
    Finishing,
}

#[derive(Debug)]
pub enum DictationEvent {
    /// The user stopped and `voice.send = auto`: send what is in the box.
    Send,
    Failed(Problem),
}

pub struct Dictation {
    field: WeakEntity<TextareaState>,
    reducer: Reducer,
    state: State,
    session: Option<Session>,
    events: Option<Task<()>>,
    send: bool,
    _field: [Subscription; 2],
}

impl EventEmitter<DictationEvent> for Dictation {}

impl Dictation {
    pub fn new(field: &Entity<TextareaState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.subscribe_in(field, window, |this, _, event, _, cx| match event {
                InputEvent::Change => this.observe(cx),
                InputEvent::Blur => this.stop(false, cx),
                _ => {}
            }),
            // A deleted comment takes its box with it.
            cx.observe_release(field, |this, _, cx| this.cancel(cx)),
        ];
        Self { field: field.downgrade(), reducer: Reducer::default(), state: State::Idle, session: None, events: None, send: false, _field: subscriptions }
    }

    pub fn state(&self) -> State { self.state }

    /// Records into the box at its caret. `send`: whether a stop by the user sends the text.
    pub fn start(&mut self, plan: Plan, keywords: Vec<String>, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.field.upgrade() else { return };
        let other = cx.try_global::<Active>().and_then(|a| a.0.upgrade()).filter(|other| *other != cx.entity());
        if let Some(other) = other { other.update(cx, |other, cx| other.stop(false, cx)); }
        let this = cx.weak_entity();
        cx.set_global(Active(this));
        let (text, at) = { let field = field.read(cx); (field.value(), field.selected_range().end) };
        self.reducer.begin(&text, at);
        let (session, events) = Session::start(plan, keywords);
        (self.session, self.send, self.state) = (Some(session), send, State::Connecting);
        self.events = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(update) = events.recv().await {
                if this.update_in(cx, |this, window, cx| this.apply(update, window, cx)).is_err() { break; }
            }
        }));
        field.update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }

    /// Closes the microphone now and takes the last words. `finish`: the user asked to stop, so
    /// `send` applies; otherwise the text only stays.
    pub fn stop(&mut self, finish: bool, cx: &mut Context<Self>) {
        self.send &= finish;
        if let Some(session) = &mut self.session && self.state != State::Finishing {
            session.stop();
            self.state = State::Finishing;
            cx.notify();
        }
    }

    /// Ends at once: the box keeps exactly what it shows.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        (self.session, self.events) = (None, None);
        self.end(cx);
    }

    /// Reads the box, whose text the user or the host changed.
    pub fn observe(&mut self, cx: &mut App) { self.see(cx); }

    /// Whether dictated words are in the box.
    pub fn dictated(&mut self, cx: &mut App) -> bool {
        self.see(cx);
        self.reducer.dictated()
    }

    fn end(&mut self, cx: &mut Context<Self>) {
        self.session = None;
        if self.state != State::Idle {
            self.state = State::Idle;
            cx.notify();
        }
    }

    fn see(&mut self, cx: &App) {
        let Some(field) = self.field.upgrade() else { return };
        let field = field.read(cx);
        self.reducer.observe(&field.value(), Some(field.selected_range().end));
    }


    fn apply(&mut self, update: Update, window: &mut Window, cx: &mut Context<Self>) {
        match update {
            Update::Listening => if self.state == State::Connecting { self.state = State::Listening },
            Update::Phrases => if self.state != State::Finishing { self.state = State::Phrases },
            Update::Words(id, words) => {
                self.reducer.hear(&id, words);
                self.flush(window, cx);
            }
            // Nobody asked to send, so the text stays.
            Update::Quiet => self.stop(false, cx),
            Update::MicFallback => cx.emit(DictationEvent::Failed(Problem::MicFallback)),
            Update::MicSilent => cx.emit(DictationEvent::Failed(Problem::MicSilent)),
            Update::Failed(problem) => {
                self.end(cx);
                cx.emit(DictationEvent::Failed(problem));
            }
            Update::Done => {
                let send = std::mem::take(&mut self.send);
                self.end(cx);
                if send { cx.emit(DictationEvent::Send); }
            }
        }
        cx.notify();
    }

    fn flush(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.see(cx);
        let Some(field) = self.field.upgrade() else { return };
        // While an input method composes, the words wait for the next update.
        if field.update(cx, |field, cx| field.marked_text_range(window, cx)).is_some() { return; }
        for patch in self.reducer.patches() {
            field.update(cx, |field, cx| {
                let (text, selected) = (field.value(), field.selected_range());
                let utf16 = |at: usize| text[..at].encode_utf16().count();
                let range = utf16(patch.range.start)..utf16(patch.range.end);
                field.replace_text_in_range(Some(range), &patch.text, window, cx);
                field.set_selected_range(patch.moved(selected.start)..patch.moved(selected.end), cx);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, IntoElement, Render, TestAppContext, div, prelude::*};

    use super::*;
    use crate::voice::Words;

    struct Field(Entity<TextareaState>);
    impl Render for Field {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(gpui_base::Textarea::new(&self.0))
        }
    }

    #[gpui::test]
    fn words_go_into_a_real_textarea_and_leave_the_users_caret(cx: &mut TestAppContext) {
        cx.update(gpui_base::init);
        let (view, cx) = cx.add_window_view(|window, cx| Field(cx.new(|cx| TextareaState::new(window, cx))));
        let field = view.read_with(cx, |view, _| view.0.clone());
        let dictation = cx.update(|window, cx| {
            field.update(cx, |field, cx| { field.focus(window, cx); field.insert("é🎉 ", window, cx) });
            cx.new(|cx| Dictation::new(&field, window, cx))
        });
        let hear = |words: Words, cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| dictation.update(cx, |d, cx| d.apply(Update::Words("a".into(), words), window, cx)));
            field.read_with(cx, |field, _| (field.value().to_string(), field.cursor()))
        };
        cx.update(|_, cx| dictation.update(cx, |d, cx| {
            let (text, at) = { let f = field.read(cx); (f.value(), f.cursor()) };
            d.reducer.begin(&text, at);
        }));
        assert_eq!(hear(Words::Replace("naïve".into()), cx), ("é🎉 naïve".into(), "é🎉 naïve".len()));
        // The user goes back to the start: later words do not pull the caret along.
        cx.update(|_, cx| field.update(cx, |field, cx| field.set_selected_range(0..0, cx)));
        assert_eq!(hear(Words::Final("naïve café".into()), cx), ("é🎉 naïve café".into(), 0));
        assert!(cx.update(|_, cx| dictation.update(cx, |d, cx| d.dictated(cx))));
    }
}
