//! Device leases: a simulator or browser pane has at most one agent driving it. The state is
//! in memory only (a restart frees every device) and pure: the window gathers who is asking and
//! calls in here. A pane nobody leased is driven freely; a leased one refuses other agents. The
//! person and the orchestrator are never refused and may release any lease.
//! See docs/site/content/verification.md.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Whether a helper started with `--device` gets its own device pane or a free shared one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Devices {
    #[default]
    #[serde(rename = "per-helper")]
    PerHelper,
    #[serde(rename = "shared")]
    Shared,
}

/// Who is asking, as the window works it out from the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who<'a> {
    /// The person at the window, or a script or shell outside an agent.
    User,
    /// The agent holding the orchestrator role.
    Orchestrator,
    /// Any other agent, by terminal address.
    Agent(&'a str),
}

/// Commands that change what a device shows or does. `read` and `shot` are not here: looking
/// never needs the lease. A browser pane has no click, type or eval verb in this build; its
/// driving verbs are the ones that load or move a page.
pub fn needs_lease(command: &str) -> bool {
    matches!(command,
        "canvas.sim_input" | "canvas.sim_home" | "canvas.sim_shutdown" | "canvas.pane_open"
        | "canvas.browser_tab_new" | "canvas.browser_tab_close" | "canvas.browser_tab_select"
        | "canvas.browser_back" | "canvas.browser_forward" | "canvas.browser_reload"
        | "canvas.browser_home" | "canvas.browser_viewport")
}

#[derive(Default)]
pub struct Leases {
    /// Pane to (holder terminal, last driving action).
    held: HashMap<String, (String, Instant)>,
}

impl Leases {
    /// Every held lease as (pane, holder terminal).
    pub fn held(&self) -> impl Iterator<Item = (&str, &str)> {
        self.held.iter().map(|(p, (h, _))| (p.as_str(), h.as_str()))
    }

    pub fn holder(&self, pane: &str) -> Option<&str> {
        self.held.get(pane).map(|(h, _)| h.as_str())
    }

    /// Whether another agent's lease on `pane` keeps `who` off it.
    pub fn refuses(&self, pane: &str, who: Who) -> bool {
        matches!(who, Who::Agent(a) if self.holder(pane).is_some_and(|holder| holder != a))
    }

    /// A driving action on `pane`. Other agents are refused with the holder and the fix; the
    /// holder's own action restarts its timeout.
    pub fn check(&mut self, pane: &str, who: Who, now: Instant) -> Result<(), String> {
        let Some((holder, last)) = self.held.get_mut(pane) else { return Ok(()) };
        match who {
            Who::User | Who::Orchestrator => Ok(()),
            Who::Agent(a) if a == holder => { *last = now; Ok(()) }
            Who::Agent(_) => Err(format!("{pane} is leased by {holder}: only {holder} may drive it. Wait for {holder} to finish, open your own device (canopy pane new sim --fresh), or ask the orchestrator or the person to release it (canopy pane release {pane})")),
        }
    }

    /// `agent` takes the lease on `pane`. Taking one it already holds just restarts the timeout.
    pub fn acquire(&mut self, pane: &str, agent: &str, now: Instant) -> Result<(), String> {
        if let Some(holder) = self.holder(pane).filter(|h| *h != agent) {
            return Err(format!("{pane} is already leased by {holder}: ask the orchestrator or the person to release it (canopy pane release {pane})"));
        }
        self.held.insert(pane.to_owned(), (agent.to_owned(), now));
        Ok(())
    }

    /// Ends the lease on `pane`: its holder, the orchestrator or the person may. Returns the holder.
    pub fn release(&mut self, pane: &str, who: Who) -> Result<String, String> {
        let holder = self.holder(pane).ok_or_else(|| format!("{pane} is not leased"))?.to_owned();
        if let Who::Agent(a) = who && a != holder {
            return Err(format!("{pane} is leased by {holder}: only {holder}, the orchestrator or the person may release it"));
        }
        self.held.remove(pane);
        Ok(holder)
    }

    /// Keeps the leases `keep(pane, holder)` accepts (the pane is still there and the holder's
    /// terminal still runs). Returns the (pane, holder) of each one ended.
    pub fn retain(&mut self, keep: impl Fn(&str, &str) -> bool) -> Vec<(String, String)> {
        let gone: Vec<(String, String)> = self.held.iter().filter(|(p, (h, _))| !keep(p, h)).map(|(p, (h, _))| (p.clone(), h.clone())).collect();
        for (p, _) in &gone { self.held.remove(p); }
        gone
    }

    /// Ends leases idle for `timeout`. Returns (pane, holder) for each.
    pub fn expire(&mut self, now: Instant, timeout: Duration) -> Vec<(String, String)> {
        let gone: Vec<(String, String)> = self.held.iter()
            .filter(|(_, (_, last))| now.saturating_duration_since(*last) >= timeout)
            .map(|(p, (h, _))| (p.clone(), h.clone())).collect();
        for (p, _) in &gone { self.held.remove(p); }
        gone
    }

    /// When the first lease runs out, or None with no lease (then no clock needs to run).
    pub fn next_deadline(&self, timeout: Duration) -> Option<Instant> {
        self.held.values().map(|(_, last)| *last + timeout).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Duration = Duration::from_secs(300);

    #[test]
    fn an_unleased_pane_is_driven_by_anyone() {
        let mut l = Leases::default();
        let now = Instant::now();
        for who in [Who::User, Who::Orchestrator, Who::Agent("t1")] { assert!(l.check("p1", who, now).is_ok() && !l.refuses("p1", who)); }
    }

    #[test]
    fn a_leased_pane_refuses_other_agents_and_names_the_holder() {
        let mut l = Leases::default();
        let now = Instant::now();
        l.acquire("p1", "t1", now).unwrap();
        let e = l.check("p1", Who::Agent("t2"), now).unwrap_err();
        assert!(e.contains("leased by t1") && e.contains("canopy pane release p1"), "{e}");
        assert!(l.check("p1", Who::Agent("t1"), now).is_ok());
        assert!(l.check("p1", Who::User, now).is_ok() && l.check("p1", Who::Orchestrator, now).is_ok());
        assert!(l.refuses("p1", Who::Agent("t2")) && !l.refuses("p1", Who::Agent("t1")));
        assert!(!l.refuses("p1", Who::User) && !l.refuses("p1", Who::Orchestrator));
        assert!(l.acquire("p1", "t2", now).unwrap_err().contains("already leased by t1"));
        assert!(l.acquire("p1", "t1", now).is_ok());
    }

    #[test]
    fn the_holder_the_orchestrator_and_the_user_release_but_another_agent_does_not() {
        let now = Instant::now();
        for (who, ok) in [(Who::Agent("t1"), true), (Who::Orchestrator, true), (Who::User, true), (Who::Agent("t2"), false)] {
            let mut l = Leases::default();
            l.acquire("p1", "t1", now).unwrap();
            assert_eq!(l.release("p1", who).is_ok(), ok, "{who:?}");
            assert_eq!(l.holder("p1").is_none(), ok);
        }
        assert!(Leases::default().release("p1", Who::User).unwrap_err().contains("not leased"));
    }

    #[test]
    fn a_holder_that_exits_or_a_pane_that_closes_frees_the_lease() {
        let mut l = Leases::default();
        let now = Instant::now();
        l.acquire("p1", "t1", now).unwrap();
        l.acquire("p2", "t1", now).unwrap();
        l.acquire("p3", "t2", now).unwrap();
        let mut dropped = l.retain(|_, holder| holder != "t1");
        dropped.sort();
        assert_eq!(dropped, [("p1".to_owned(), "t1".to_owned()), ("p2".to_owned(), "t1".to_owned())]);
        assert_eq!(l.retain(|pane, _| pane != "p3"), [("p3".to_owned(), "t2".to_owned())]);
        assert_eq!(l.next_deadline(T), None);
    }

    #[test]
    fn idle_leases_time_out_and_a_driving_action_restarts_the_clock() {
        let mut l = Leases::default();
        let t0 = Instant::now();
        l.acquire("p1", "t1", t0).unwrap();
        l.acquire("p2", "t2", t0).unwrap();
        l.check("p1", Who::Agent("t1"), t0 + Duration::from_secs(200)).unwrap();
        // The user driving does not keep a lease alive.
        l.check("p2", Who::User, t0 + Duration::from_secs(200)).unwrap();
        assert!(l.expire(t0 + Duration::from_secs(299), T).is_empty());
        assert_eq!(l.expire(t0 + Duration::from_secs(300), T), [("p2".to_owned(), "t2".to_owned())]);
        assert_eq!(l.next_deadline(T), Some(t0 + Duration::from_secs(500)));
    }

    #[test]
    fn the_deadline_exists_only_while_a_lease_does() {
        let mut l = Leases::default();
        assert_eq!(l.next_deadline(T), None);
        let now = Instant::now();
        l.acquire("p1", "t1", now).unwrap();
        assert_eq!(l.next_deadline(T), Some(now + T));
        l.release("p1", Who::User).unwrap();
        assert_eq!(l.next_deadline(T), None);
    }

    #[test]
    fn only_driving_verbs_need_the_lease() {
        for c in ["canvas.sim_input", "canvas.pane_open", "canvas.browser_reload", "canvas.browser_tab_new"] { assert!(needs_lease(c), "{c}"); }
        for c in ["canvas.pane_read", "canvas.pane_shot", "canvas.browser_shot", "canvas.sim_screenshot", "canvas.pane_list", "canvas.pane_lease"] { assert!(!needs_lease(c), "{c}"); }
    }
}
