//! Window glue for device leases and verification reports: the commands `canvas.pane_lease`,
//! `canvas.pane_release` and `verify.report`, the lease check every driving command passes, the
//! one clock that ends idle leases, the follow-up of a helper started with `--device`, and the
//! low-memory look before a simulator opens. The rules are pure: src/lease.rs and src/verify.rs.
//! See docs/site/content/verification.md.
use super::*;
use crate::lease::{Who, needs_lease};
use crate::verify::{self, DEVICE_LABEL, Report};
use crate::thread::Entry;
use std::time::Instant;

/// The agent behind the control request now running, and whether it is the orchestrator. None is
/// the person: no caller, or a shell in Canopy that is not an agent.
pub(super) fn agent_who(agent: &Option<(String, bool)>) -> Who<'_> {
    match agent {
        None => Who::User,
        Some((_, true)) => Who::Orchestrator,
        Some((a, false)) => Who::Agent(a),
    }
}

impl AppWindow {
    pub(in crate::window) fn lease_agent(&self) -> Option<(String, bool)> {
        let caller = self.control_caller.as_deref()?;
        self.live.get(caller).filter(|r| is_agent(r))?;
        Some((caller.to_owned(), self.orchestrator().as_deref() == Some(caller)))
    }

    fn lease_timeout(&self) -> Duration { Duration::from_secs(self.person.verify_lease_timeout.into()) }

    /// Refuses a driving command from an agent that does not hold the pane's lease. `None`: run it.
    pub(in crate::window) fn lease_gate(&mut self, name: &str, args: &Value, window: &mut Window, cx: &mut Context<Self>) -> Option<Value> {
        if !needs_lease(name) { return None; }
        let pane = args["pane"].as_str().map(str::to_owned).or_else(|| self.canvas_state.selected.last().cloned())?;
        let agent = self.lease_agent();
        let error = self.leases.check(&pane, agent_who(&agent), Instant::now()).err()?;
        if let Some((caller, _)) = agent {
            let who = self.terminal_name(&caller);
            self.toast(Toast { title: format!("{who} was refused {name}"), body: Some(error.clone()), level: Level::Warning,
                action: Some(("pane.focus".into(), json!({"pane": pane}))) }, window, cx);
        }
        Some(json!({"error": error}))
    }

    /// `canvas.pane_lease`, `canvas.pane_release` and `verify.report`, as the caller who sent them.
    pub(in crate::window) fn verify_command(&mut self, name: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let r = match name {
            "canvas.pane_lease" => self.lease_pane(a, window, cx),
            "canvas.pane_release" => self.release_pane(a, cx),
            _ => self.verify_report(a, window, cx),
        };
        self.answer(r);
    }

    fn lease_pane(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let pane = a["pane"].as_str().ok_or("canvas.pane_lease needs pane")?;
        let Some((agent, _)) = self.lease_agent() else { return Err("only an agent can hold a lease: the person is never refused a pane".into()) };
        match self.canvas_state.doc.panes.iter().find(|p| p.id == pane).map(|p| &p.kind) {
            None => return Err(format!("no pane {pane}")),
            Some(canvas::Kind::Sim { .. } | canvas::Kind::Browser { .. }) => {}
            Some(_) => return Err(format!("{pane} is not a simulator or browser pane: only those are leased")),
        }
        self.leases.acquire(pane, &agent, Instant::now())?;
        self.arm_lease_clock(window, cx);
        cx.notify();
        Ok(json!({"pane": pane, "holder": agent}))
    }

    fn release_pane(&mut self, a: &Value, cx: &mut Context<Self>) -> Result<Value, String> {
        // `canopy spawn` gave up on the helper it was starting.
        if let Some(helper) = a["starting"].as_str() {
            let parent = self.control_caller.as_deref().ok_or("only the terminal that starts a helper can free its device")?;
            let released = self.leases.cancel(parent, helper);
            cx.notify();
            return Ok(json!({"released": released}));
        }
        let pane = a["pane"].as_str().ok_or("canvas.pane_release needs pane")?;
        let agent = self.lease_agent();
        let holder = self.leases.release(pane, agent_who(&agent))?;
        cx.notify();
        Ok(json!({"pane": pane, "holder": holder}))
    }

    /// A helper's report goes to the thread that started it and counts as its evidence.
    fn verify_report(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let Some((helper, _)) = self.lease_agent() else { return Err("only an agent reports a check: run canopy verify report from the helper".into()) };
        let r = Report::parse(a)?;
        self.chat.note_check(&helper, crate::orchestrator::Check { what: r.check.clone(), passed: r.pass });
        let entry = Entry::Verification { summary: r.check.clone(), ok: r.pass, evidence: r.shots, steps: r.steps };
        let events = self.chat.add_for_helper(&helper, entry)?;
        self.chat_send(events, cx);
        self.device_helpers.reported(&helper);
        if !r.pass {
            let who = self.terminal_name(&helper);
            self.toast(Toast { title: format!("{who} reported a failing check"), body: Some(r.check), level: Level::Warning,
                action: Some(("canvas.pane_new".into(), json!({"kind": "chat"}))) }, window, cx);
        }
        Ok(json!({"ok": true}))
    }

    /// Runs the clock that ends idle leases, if it is not running: one task, asleep until the first
    /// deadline, and gone as soon as no lease is left.
    pub(in crate::window) fn arm_lease_clock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lease_clock.is_some() { return; }
        self.lease_clock = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let wait = this.update(cx, |this, _| {
                    let wait = this.leases.next_deadline(this.lease_timeout()).map(|d| d.saturating_duration_since(Instant::now()));
                    if wait.is_none() { this.lease_clock = None; }
                    wait
                });
                let Ok(Some(wait)) = wait else { break };
                cx.background_executor().timer(wait).await;
                if this.update_in(cx, |this, window, cx| this.expire_leases(window, cx)).is_err() { break; }
            }
        }));
    }

    fn expire_leases(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ended = self.leases.expire(Instant::now(), self.lease_timeout());
        self.lease_ended(ended, "was idle too long", window, cx);
    }

    /// Tells the person which leases ended and why, for panes still on the canvas.
    fn lease_ended(&mut self, ended: Vec<(String, String)>, why: &str, window: &mut Window, cx: &mut Context<Self>) {
        for (pane, holder) in ended {
            if !self.canvas_state.doc.panes.iter().any(|p| p.id == pane) { continue; }
            let who = self.terminal_name(&holder);
            self.toast(Toast { title: format!("{who} no longer holds {pane}"), body: Some(format!("The lease {why}.")), level: Level::Info,
                action: Some(("pane.focus".into(), json!({"pane": pane}))) }, window, cx);
        }
        cx.notify();
    }

    /// After every terminal list from the core: leases whose holder exited or whose pane is gone
    /// end, a helper started with `--device` gets its pane wired and leased, and one that
    /// finished without a report is flagged. Nothing here polls: it rides on the core's events.
    pub(in crate::window) fn sync_verify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let running = |live: &HashMap<String, Value>, t: &str| live.get(t).is_some_and(|r| r["state"] != "finished");
        let (live, panes) = (&self.live, &self.canvas_state.doc.panes);
        let ended = self.leases.retain(|pane, holder| running(live, holder) && panes.iter().any(|p| p.id == pane));
        self.lease_ended(ended, "ended with its terminal", window, cx);
        let devices: Vec<(String, String, bool)> = self.live.iter()
            .filter(|(a, _)| !self.device_helpers.knows(a))
            .filter_map(|(a, r)| Some((a.clone(), r["labels"][DEVICE_LABEL].as_str().filter(|p| !p.is_empty())?.to_owned(), r["state"] == "finished"))).collect();
        for (helper, pane, ended) in devices {
            if ended {
                self.device_helpers.skip(&helper);
                self.leases.unreserve(&pane);
                continue;
            }
            self.device_helpers.add(&helper);
            let exists = self.canvas_state.doc.panes.iter().any(|p| p.id == pane);
            if exists && self.canvas_state.doc.connect(&pane, &helper) { self.canvas_changed(cx); }
            let leased = if exists { self.leases.start(&pane, &helper, Instant::now()) } else { Err(format!("{pane} is gone")) };
            match leased {
                Ok(()) => self.arm_lease_clock(window, cx),
                Err(e) => {
                    let who = self.terminal_name(&helper);
                    self.toast(Toast { title: format!("{who} has no device"), body: Some(e), level: Level::Warning,
                        action: Some(("agent.focus".into(), json!({"terminal": helper}))) }, window, cx);
                }
            }
        }
        for helper in self.device_helpers.terminals() {
            let word = running(&self.live, &helper).then(|| self.model.status(&helper)).flatten();
            if !self.device_helpers.observe(&helper, word) { continue; }
            let who = self.terminal_name(&helper);
            match self.chat.add_for_helper(&helper, Entry::Unverified { helper: who.clone() }) {
                Ok(events) => self.chat_send(events, cx),
                Err(e) => tracing::warn!("{e}"),
            }
            self.toast(Toast { title: format!("Unverified: {who} finished without evidence"), body: Some("It reported no check. Ask it to run canopy verify report, or check the device yourself.".into()), level: Level::Warning,
                action: Some(("canvas.pane_new".into(), json!({"kind": "chat"}))) }, window, cx);
        }
    }

    /// Before a new simulator opens: warns when free memory is low, with a way to look at the
    /// running devices and a way to share them instead. An agent's `--device` spawn is refused.
    pub(in crate::window) fn memory_gate(&mut self, device: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.person.verify_memory_warning { return Ok(()); }
        let Some(free) = verify::free_memory().filter(|f| *f < verify::LOW_MEMORY) else { return Ok(()) };
        let sims: Vec<String> = self.canvas_state.doc.panes.iter().filter(|p| matches!(p.kind, canvas::Kind::Sim { .. })).map(|p| p.id.clone()).collect();
        let mut actions = vec![];
        if let Some(first) = sims.first() { actions.push(json!({"label": "Show devices", "name": "pane.focus", "args": {"pane": first}})); }
        actions.push(json!({"label": "Share devices instead", "name": "config.set", "args": {"key": "verify.devices", "value": "shared"}}));
        let spec = json!({"kind": "toast", "notification": {"title": format!("Memory is getting full: {} simulator{} running", sims.len(), if sims.len() == 1 { "" } else { "s" }),
            "body": format!("About {} MB is free. Share one device between helpers (verify.devices = shared) instead of opening another.", free >> 20),
            "level": "warning", "actions": actions}});
        self.open_overlay(mods::new_overlay_id(), spec, window, cx);
        if device && self.lease_agent().is_some() {
            return Err(format!("free memory is low (about {} MB): not opening another simulator for a helper. Reuse a shared device (the person can set verify.devices = shared) or wait", free >> 20));
        }
        Ok(())
    }
}
