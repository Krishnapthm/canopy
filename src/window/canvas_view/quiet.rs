//! The quiet channel: an agent asks a small question with `agent.ask` and waits for the reply.
//! The orchestrator chat answers what the user already settled (src/chat.rs runs that turn),
//! anything else goes to the user in the one-at-a-time question dialog. The command's result is
//! the only way the answer travels: nothing is typed into a terminal.
use super::*;
use crate::control::Asker;
use crate::orchestrator::Asking;
use crate::settings::{Inherit, RelayWhen};
use crate::thread::{Entry, Thread};

/// What the asker is told when nothing answered for as long as its request is held.
const LATE: &str = "no answer yet. Ask the same question again to keep waiting.";
/// Said with every answer.
const ADVICE: &str = "This is advice, not an approval: gated commands still ask the user.";
/// How much of the context the dialog shows.
const SHOWN_CONTEXT: usize = 600;

/// Agents' own questions: the open ones by id (also the dialog's overlay id), and the last
/// answer to each terminal in case its command was no longer there to read it.
#[derive(Default)]
pub(in crate::window) struct Quiet {
    open: HashMap<String, Question>,
    answered: HashMap<String, Answered>,
}

struct Question {
    asker: Asker,
    name: String,
    asked: Asking,
    reply: std::sync::mpsc::Sender<Value>,
}

struct Answered { asker: Asker, asked: Asking, result: Value, unread: bool }

impl Quiet {
    /// The command that asked was gone when its answer came: asking again returns it.
    pub(in crate::window) fn unread(&mut self, terminal: &str) {
        if let Some(a) = self.answered.get_mut(terminal) { a.unread = true; }
    }
}

/// Untrusted text for the dialog, its lines kept.
fn shown(text: &str) -> String { text.lines().map(|line| super::orchestrator::plain(line, 2_000)).collect::<Vec<_>>().join("\n") }

fn waiting(reply: &std::sync::mpsc::Sender<Value>) { let _ = reply.send(json!({"waiting": true, "late": LATE})); }

impl AppWindow {
    /// `agent.ask`: holds the command until someone answers. One open question per agent; the
    /// same one asked again joins it.
    pub(in crate::window) fn agent_ask(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(caller) = self.control_caller.clone().filter(|c| self.live.get(c).is_some_and(is_agent)) else { return self.fail("only an agent can ask with agent.ask") };
        let asked = match Asking::parse(args) { Ok(asked) => asked, Err(e) => return self.fail(e) };
        let Some(reply) = self.held_reply.take() else { return self.fail("agent.ask answers a command line request") };
        let asker = Asker::of(&caller, &self.live[&caller]);
        if let Some(kept) = self.quiet.answered.get(&caller).filter(|k| k.unread && k.asker == asker && k.asked == asked) {
            let _ = reply.send(kept.result.clone());
            self.quiet.answered.remove(&caller);
            return;
        }
        if let Some(open) = self.quiet.open.values_mut().find(|q| q.asker.terminal == caller) {
            if open.asker == asker && open.asked == asked {
                waiting(&reply);
                let _ = std::mem::replace(&mut open.reply, reply).send(json!({"error": "asked again: that command gets the answer"}));
            } else {
                let _ = reply.send(json!({"error": "you already have an open question: wait for its answer before asking another"}));
            }
            return;
        }
        waiting(&reply);
        let id = mods::new_overlay_id();
        let name = self.terminal_name(&caller);
        self.quiet.open.insert(id.clone(), Question { asker, name, asked, reply });
        if self.may_relay(&caller) { self.relay_question(id, window, cx) } else { self.ask_user(id, None, window, cx) }
    }

    /// Whether the orchestrator is asked first. It is never started for this.
    fn may_relay(&self, caller: &str) -> bool {
        let person = &self.person;
        // With `inherit` the CLI brings tools of its own, which a relayed turn could not refuse.
        person.orchestrator_relay == RelayWhen::Running && person.orchestrator_inherit == Inherit::None && person.orchestrator_ask_wait > 0
            && self.orchestrator().as_deref() != Some(caller) && self.chat.can_relay(person.orchestrator_relay_limit)
    }

    fn relay_question(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(q) = self.quiet.open.get(&id) else { return };
        let message = q.asked.message(&q.name);
        self.chat.trace.configure(&self.person);
        let (reply, thread) = self.chat.relay(message);
        // The one timer: it exists only while this turn is pending.
        let wait = std::time::Duration::from_secs(self.person.orchestrator_ask_wait.into());
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            use gpui::FutureExt as _;
            let reply = reply.recv().with_timeout(wait, &executor).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let reply = match reply {
                    Ok(Ok(text)) => Ok(text),
                    // The turn failed or was ended: a message of the user's, a Stop, a switch.
                    Ok(Err(_)) => Err("The orchestrator did not answer."),
                    Err(_) => {
                        this.chat.end_relay();
                        Err("The orchestrator did not answer in time.")
                    }
                };
                this.relayed(id, thread, reply, window, cx);
            });
        }).detach();
    }

    /// The relay turn is over: its reply answers the question, else the user is asked.
    fn relayed(&mut self, id: String, thread: Option<Thread>, reply: Result<String, &str>, window: &mut Window, cx: &mut Context<Self>) {
        self.chat_write_trace(window, cx);
        if let Ok(profiles) = crate::brain::profile::Profiles::load() { self.chat_push_state(&profiles, cx); }
        // The agent that asked may be gone.
        let Some(q) = self.quiet.open.get(&id) else { return };
        let verdict = reply.map_err(str::to_owned).and_then(|text| q.asked.verdict(&text));
        let (answer, note) = match &verdict { Ok(a) => (Some(a.clone()), String::new()), Err(why) => (None, why.clone()) };
        if let Some(thread) = thread {
            let events = self.chat.add_relayed(&thread, Entry::Asked { agent: q.name.clone(), question: q.asked.question.clone(), answer, note });
            self.chat_send(events, cx);
        }
        match verdict {
            Ok(answer) => self.deliver_answer(&id, json!({"answer": answer, "from": "orchestrator", "note": ADVICE})),
            Err(why) => self.ask_user(id, Some(why), window, cx),
        }
    }

    /// Asks in the dialog: the options as buttons, else a text field. `note`: why the
    /// orchestrator passed it on.
    fn ask_user(&mut self, id: String, note: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(q) = self.quiet.open.get(&id) else { return };
        let mut field = json!({"field": "answer", "label": "Your answer"});
        if !q.asked.options.is_empty() { field["choices"] = json!(q.asked.options.iter().map(|o| shown(o)).collect::<Vec<_>>()); }
        let context: String = q.asked.context.chars().take(SHOWN_CONTEXT).collect();
        let note = note.map(|n| format!("Orchestrator: {}", shown(&n)));
        let spec = json!({"mod": "prompt", "kind": "dialog", "width": 440, "props": {
            "title": format!("Question from {}", q.name), "detail": shown(&q.asked.question), "note": note,
            "fine": (!context.is_empty()).then(|| shown(&context)), "fields": [field], "submit": "Answer",
            "pick": !q.asked.options.is_empty(), "command": {"name": "agent.answer", "args": {"ask": id}},
        }});
        let asker = q.asker.clone();
        self.queue_question(id, asker, spec, window, cx);
    }

    /// `agent.answer`, run by the dialog.
    pub(in crate::window) fn agent_answer(&mut self, args: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let id = args["ask"].as_str().unwrap_or_default().to_owned();
        let Some(q) = self.quiet.open.get(&id) else { return self.fail("that question is no longer waiting") };
        let answer = args["answer"].as_str().unwrap_or_default().trim().to_owned();
        if answer.is_empty() { return self.fail("Type an answer, or press Cancel to decline."); }
        // The buttons show the options cleaned, so compare them that way.
        let answer = match q.asked.options.iter().find(|o| shown(o).trim() == answer) {
            Some(option) => option.clone(),
            None if q.asked.options.is_empty() => answer,
            None => return self.fail("pick one of the options"),
        };
        self.deliver_answer(&id, json!({"answer": answer, "from": "user", "note": ADVICE}));
        // Taken first, so closing the dialog does not read as a no.
        self.asks.remove(&id);
        self.close_overlay(&id, window, cx);
    }

    /// The dialog was closed without an answer.
    pub(in crate::window) fn question_declined(&mut self, asker: &Asker) {
        let Some(id) = self.quiet.open.iter().find(|(_, q)| q.asker == *asker).map(|(id, _)| id.clone()) else { return };
        self.deliver_answer(&id, json!({"error": "the user declined to answer"}));
    }

    /// Gives the waiting command its result and keeps it until the next one, for a command that
    /// was killed meanwhile.
    fn deliver_answer(&mut self, id: &str, result: Value) {
        let Some(Question { asker, asked, reply, .. }) = self.quiet.open.remove(id) else { return };
        let mut sent = result.clone();
        sent["unread"] = json!(asker.terminal);
        let unread = reply.send(sent).is_err();
        self.quiet.answered.insert(asker.terminal.clone(), Answered { asker, asked, result, unread });
    }

    /// Drops the questions of agents that are gone; their dialogs close with the other asks.
    pub(in crate::window) fn close_stale_questions(&mut self) {
        let live = &self.live;
        let here = |asker: &Asker| live.get(&asker.terminal).is_some_and(|r| asker.still_in(r));
        self.quiet.open.retain(|_, q| {
            let stays = here(&q.asker);
            if !stays { let _ = q.reply.send(json!({"error": "the agent that asked is gone"})); }
            stays
        });
        self.quiet.answered.retain(|_, a| here(&a.asker));
    }
}
