//! `app.propose` and `app.propose_undo`: asks the user about a checked proposal (src/propose.rs),
//! applies it on a yes and keeps what undoes it. See docs/site/content/layouts-and-mods.md.
use super::*;
use crate::propose::{Home, Prepared, Proposal, Record};
use crate::tier::AgentAllowed;
use std::sync::mpsc;

/// A proposal the user has not answered: what a yes writes.
pub(crate) struct Ready {
    title: String,
    /// `program@folder` of the agent that asks, `None` for the user or the orchestrator chat.
    agent: Option<String>,
    /// What Always allow would remember.
    entry: Option<AgentAllowed>,
    prepared: Prepared,
}

/// `canopy check`, on a mod the user has not seen yet (see [`crate::mods::unapproved`]).
#[cfg(not(test))]
fn check(dir: &std::path::Path) -> Result<(), String> { crate::mods::check_unapproved(dir) }

/// Tests start no second Canopy: a file that says `BROKEN` fails.
#[cfg(test)]
fn check(dir: &std::path::Path) -> Result<(), String> {
    let main = std::fs::read_to_string(dir.join("main.js")).map_err(|e| e.to_string())?;
    if main.contains("BROKEN") { Err("SyntaxError: BROKEN".into()) } else { Ok(()) }
}

fn refused(problems: &[String]) -> Value {
    json!({"error": format!("not proposed, the user saw nothing: {}", problems.join("; ")), "problems": problems})
}

impl AppWindow {
    fn identity(&self, caller: Option<&str>) -> Option<String> {
        let record = self.live.get(caller?).filter(|r| is_agent(r))?;
        Some(format!("{}@{}", record["program"]["key"].as_str()?, record["cwd"].as_str()?))
    }

    pub(in crate::window) fn propose_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let reply = match name {
            "app.propose" => match self.propose(a.clone(), window, cx) { Some(reply) => reply, None => return },
            "app.propose_undo" => self.propose_undo(a, window, cx),
            other => json!({"error": format!("{other} is not a proposal command")}),
        };
        self.answer(Ok(reply));
    }

    /// `None` once the held request will carry the reply.
    fn propose(&mut self, args: Value, window: &mut Window, cx: &mut Context<Self>) -> Option<Value> {
        if !self.person.agents_propose { return Some(json!({"error": "proposals are off: the user set agents.propose = false"})); }
        let caller = self.control_caller.clone();
        let home = Home::app();
        let proposal = match crate::propose::parse(&args, &home.dir.join("mods")) {
            Ok(proposal) => proposal,
            Err(problems) => return Some(refused(&problems)),
        };
        // A dialog that runs what its props say is the user's to open, in a layout or on a key too.
        let mut runs: Vec<(String, Value)> = proposal.bound();
        runs.extend(proposal.layouts().into_iter().map(|layout| ("layout.set".to_owned(), json!({ "layout": layout }))));
        if let Some(name) = runs.iter().find_map(|(name, args)| self.dialog_named(name, args)) {
            return Some(refused(&[format!("{name} runs what it is told: only the user opens it")]));
        }
        if proposal.mods().is_empty() { return Some(self.proposal_ready(proposal, args, caller, window, cx)); }
        // Loading a mod takes a moment: off the window thread, with the request held.
        let reply = self.held_reply.take();
        let asked_as = self.identity(caller.as_deref());
        let checked = cx.background_executor().spawn(async move { (proposal.check_mods(&Home::app(), &check), proposal) });
        cx.spawn_in(window, async move |this, cx| {
            let (result, proposal) = checked.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let outer = std::mem::replace(&mut this.held_reply, reply);
                let answer = match result {
                    Ok(()) if this.identity(caller.as_deref()) != asked_as => json!({"error": "the agent that asked is gone; nothing was proposed"}),
                    Ok(()) => this.proposal_ready(proposal, args, caller, window, cx),
                    Err(problems) => refused(&problems),
                };
                // Still held: no question took it, so this is the reply.
                if let Some(reply) = this.held_reply.take() { let _ = reply.send(answer); }
                this.held_reply = outer;
            });
        }).detach();
        None
    }

    /// Asks about a proposal that passed its checks, or applies it when Always allow covers it.
    fn proposal_ready(&mut self, proposal: Proposal, args: Value, caller: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let prepared = match proposal.prepare(&Home::app()) {
            Ok(prepared) => prepared,
            Err(problems) => return refused(&problems),
        };
        let agent = self.identity(caller.as_deref());
        let targets = prepared.allowable();
        let entry = agent.as_deref().zip(targets.as_ref()).and_then(|(agent, targets)| {
            AgentAllowed::new(agent, "app.propose", &targets.iter().map(String::as_str).collect::<Vec<_>>())
        });
        let ready = Ready { title: proposal.title, agent, entry, prepared };
        if ready.entry.as_ref().is_some_and(|e| self.person.agents_allow.contains(e)) { return self.apply_proposal(ready, false, window, cx); }
        let who = match caller.as_deref() {
            Some(caller) if ready.agent.is_some() => self.terminal_name(caller),
            _ if caller.is_some() => "A command".into(),
            _ => "Canopy".into(),
        };
        let mut detail = format!("{who} proposes this change. {}", proposal.why);
        if ready.prepared.has_mod() { detail.push_str("\nA mod is code that runs in Canopy. Apply it only if you trust it."); }
        let props = json!({
            "title": ready.title, "detail": detail, "changes": ready.prepared.rows(),
            "accept": "Apply", "cancel": "Cancel", "clickOnly": true, "width": 640,
            "dontAsk": ready.entry.is_some(),
            "dontAskLabel": targets.filter(|_| ready.entry.is_some()).map(|t| format!("Always allow this agent to change {}", t.join(", "))),
        });
        self.ask_proposal(caller.as_deref(), args, Box::new(ready), props, window, cx)
    }

    /// The user's yes: writes exactly what was shown, or nothing.
    pub(super) fn apply_proposal(&mut self, ready: Ready, always: bool, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let Ready { title, agent, entry, prepared } = ready;
        if always && let Some(entry) = entry && let Err(e) = self.agents_allow(entry) {
            self.toast(Toast { title: "Could not save agents.allow".into(), body: Some(e), level: Level::Error, action: None }, window, cx);
        }
        let home = Home::app();
        let mods = prepared.has_mod();
        let (steps, config) = match prepared.apply(&home) {
            Ok(applied) => applied,
            Err(error) => {
                self.toast(Toast { title: format!("Could not apply {title}"), body: Some(error.clone()), level: Level::Error, action: None }, window, cx);
                return json!({"applied": false, "error": error});
            }
        };
        let record = Record { id: Record::new_id(&home), agent, title: title.clone(), steps, config };
        if let Err(e) = record.save(&home) {
            self.toast(Toast { title: format!("Applied {title}, but it cannot be undone"), body: Some(e), level: Level::Error, action: None }, window, cx);
            return json!({"applied": true});
        }
        let body = mods.then(|| "Undo puts the files back, not what a mod has already done.".to_owned());
        self.toast(Toast { title: format!("Applied: {title}"), body, level: Level::Success, action: Some(("app.propose_undo".into(), json!({"id": record.id}))) }, window, cx);
        json!({"applied": true, "undo": record.id})
    }

    /// The user, or the agent that proposed it, puts it back.
    fn propose_undo(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Value {
        let home = Home::app();
        let caller = self.control_caller.clone();
        let asking = self.identity(caller.as_deref());
        let result = Record::load(&home, a["id"].as_str().unwrap_or_default()).and_then(|record| {
            if asking.is_some() && asking != record.agent { return Err("only the user or the agent that proposed it can undo it".into()); }
            record.undo(&home).map(|()| record)
        });
        match result {
            Ok(record) => {
                let body = record.has_mod().then(|| "What the mod already did is not undone.".to_owned());
                let mut reply = json!({"undone": record.id});
                if let Some(note) = &body { reply["note"] = json!(note); }
                self.toast(Toast { title: format!("Undone: {}", record.title), body, level: Level::Success, action: None }, window, cx);
                reply
            }
            Err(error) => {
                self.toast(Toast { title: "Could not undo".into(), body: Some(error.clone()), level: Level::Error, action: None }, window, cx);
                json!({"error": error})
            }
        }
    }

    /// The orchestrator chat's `propose` action: the same checks and card, answered with what was
    /// said first (problems, or that the user is being asked).
    pub(super) fn chat_propose(&mut self, args: Value, window: &mut Window, cx: &mut Context<Self>) -> gpui::Task<Result<Value, String>> {
        let (tx, rx) = mpsc::channel();
        let held = self.held_reply.replace(tx);
        let outer = self.control_caller.take();
        let now = self.propose(args, window, cx);
        self.control_caller = outer;
        self.held_reply = held;
        cx.background_executor().spawn(async move {
            match now {
                Some(reply) => Ok(reply),
                // A mod is being checked: the first word is its problems, or that the card is up.
                None => rx.recv().map_err(|_| "the proposal was lost".to_owned()),
            }
        })
    }
}

#[cfg(test)]
mod tests;
