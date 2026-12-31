//! The canvas.pane_* commands: open, read, shoot and point canvas panes. See docs/site/content/teach-agents.md.
use super::*;
use super::verify::agent_who;

#[derive(serde::Deserialize)]
struct PlanArgs { path: String, opener: Option<crate::comments::AgentAddr>, wire: Option<crate::comments::AgentAddr> }

/// A wired simulator or browser can satisfy a terminal's open request in place.
pub(super) enum ReuseTarget<'a> {
    Browser(&'a str),
    Sim(Option<&'a crate::sim::Target>),
    /// A phone, or an empty picker to pair one in.
    Phone,
}

/// WebKit spells an empty HTTP path as a root slash.
pub(super) fn same_browser_address(a: &str, b: &str) -> bool {
    let root = |url: &str| {
        url.split_once("://").is_some_and(|(scheme, rest)| {
            matches!(scheme, "http" | "https") && !rest.contains(['/', '?', '#'])
        })
    };
    a == b || a.strip_suffix('/').is_some_and(|host| host == b && root(b))
        || b.strip_suffix('/').is_some_and(|host| host == a && root(a))
}

/// The pane wired to `caller` that a reused open should use, ignoring panes `skip` names (leased ones).
/// Several equally good ones are an error, unless `any` of them will do (a helper's device).
pub(super) fn wired_pane<'a>(doc: &'a Document, caller: &crate::comments::AgentAddr, target: ReuseTarget<'_>, any: bool, skip: &dyn Fn(&str) -> bool) -> Result<Option<&'a canvas::Pane>, String> {
    let neighbors = crate::wire::neighbors(&doc.wires, &caller.0);
    // "booted" never means a phone: only its id names one.
    let simulator = |udid: &str| crate::device::Id::parse(udid).platform() == Some(crate::device::Platform::Ios);
    let candidates: Vec<_> = doc.panes.iter().filter(|pane| neighbors.contains(&pane.id) && !skip(&pane.id)).filter_map(|pane| {
        let priority = match (&target, &pane.kind) {
            // The pane already showing the address, else an empty one; each other page has its own.
            (ReuseTarget::Browser(url), canvas::Kind::Browser { page, .. }) if same_browser_address(&page.url, url) => 2,
            (ReuseTarget::Browser(url), canvas::Kind::Browser { page, .. }) if url.is_empty() || page.url.is_empty() => 1,
            (ReuseTarget::Sim(None | Some(crate::sim::Target::Booted)), canvas::Kind::Sim { udid }) if udid.is_empty() || simulator(udid) => u8::from(!udid.is_empty()),
            (ReuseTarget::Sim(Some(crate::sim::Target::Udid(wanted))), canvas::Kind::Sim { udid }) if udid == wanted || udid.is_empty() => u8::from(udid == wanted),
            (ReuseTarget::Phone, canvas::Kind::Sim { udid }) if udid.is_empty() || !simulator(udid) => u8::from(!udid.is_empty()),
            _ => return None,
        };
        Some((priority, pane))
    }).collect();
    let Some(priority) = candidates.iter().map(|(priority, _)| *priority).max() else { return Ok(None); };
    let matches: Vec<_> = candidates.into_iter().filter_map(|(p, pane)| (p == priority).then_some(pane)).collect();
    match matches.as_slice() {
        [] => Ok(None),
        [pane] => Ok(Some(pane)),
        // The first on the canvas, so the pick does not change from one call to the next.
        [first, ..] if any => Ok(Some(first)),
        _ => Err(format!("Multiple wired panes ({}): use canopy pane open <pane> <target> or --fresh",
            matches.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(", "))),
    }
}

impl AppWindow {
    /// Runs one canvas.pane_* command and answers the caller. `person` is false for agents and
    /// scripts on the control socket.
    pub(in crate::window) fn pane_command(&mut self, name: &str, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut r = match name {
            "canvas.pane_new" => self.pane_new(a, person, window, cx),
            "canvas.pane_comment_add" | "canvas.pane_comment_send" | "canvas.pane_comment_target" | "canvas.comments_target" => self
                .pane_comment_command(name, a, person, window, cx)
                .map(|()| json!({})),
            "canvas.pane_pin" => {
                let id = a["pane"].as_str().map(str::to_owned).or_else(|| self.canvas_state.selected.last().cloned());
                match id {
                    Some(id) => self.pin_pane(&id, a["pinned"].as_bool(), false, cx).map(|pinned| json!({"pane":id,"pinned":pinned})),
                    None => Err("canvas.pane_pin needs pane".into()),
                }
            }
            "canvas.pane_dock" => {
                let id = a["pane"].as_str().map(str::to_owned).or_else(|| self.canvas_state.selected.last().cloned());
                match (id, &a["docked"]) {
                    (None, _) => Err("canvas.pane_dock needs pane".into()),
                    (Some(id), value @ (Value::Null | Value::Bool(_))) => self.pane_dock(&id, value.as_bool(), window, cx).map(|docked| {
                        // What the user put on the canvas is shown to them.
                        if person && !docked { self.show_full_size(&id, window, cx); }
                        json!({"pane":id,"docked":docked})
                    }),
                    (Some(_), _) => Err("canvas.pane_dock: docked must be a boolean".into()),
                }
            }
            // An HTML visual's page is read and shot like a browser's.
            "canvas.pane_read" | "canvas.pane_shot" if self.names_pane(a, |p| p.url().is_some()) => {
                let shot = (name == "canvas.pane_shot").then(|| self.shot_path(a));
                match shot.transpose().and_then(|shot| self.browser_reply(a["pane"].as_str().unwrap(), shot, window, cx)) {
                    // The page answers the held reply once it has loaded.
                    Ok(()) => return,
                    Err(e) => Err(e),
                }
            }
            // A sim pane still asking simctl answers once it knows.
            "canvas.pane_read" if a["pane"].as_str().is_some_and(|id| self.sim_loading(id)) => {
                let id = a["pane"].as_str().unwrap().to_owned();
                if self.hold_sim_reply(&id, super::sim::Waiter::Read) { return; }
                self.pane_read(a, cx)
            }
            // A PDF is read and its text extracted off the UI thread; the held reply carries it.
            "canvas.pane_read" if self.held_reply.is_some() && self.pane_pdf(a).is_some() => {
                let (id, path) = self.pane_pdf(a).unwrap();
                let tx = self.held_reply.take().unwrap();
                cx.background_executor().spawn(async move {
                    let _ = tx.send(match pdf::read_pdf(&id, &path) { Ok(text) => json!({"text": text}), Err(error) => json!({"error": error}) });
                }).detach();
                return;
            }
            "canvas.pane_read" => self.pane_read(a, cx),
            "canvas.pane_set" => self.pane_set(a, person, cx),
            "canvas.pane_shot" => match self.pane_shot(a, window, cx) {
                Ok(Some(reply)) => Ok(reply),
                // The reply comes from the background thread.
                Ok(None) => return,
                Err(e) => Err(e),
            },
            _ if self.names_pane(a, canvas::Pane::is_browser) => self.browser_open(a["pane"].as_str().unwrap(), a["target"].as_str().unwrap_or_default(), &a["tab"], window, cx),
            _ => self.pane_open(a, window, cx),
        };
        // An agent hears how a simulator or page it opened turned out, not just that it started.
        if let Ok(reply) = &r && matches!(name, "canvas.pane_new" | "canvas.pane_open") {
            match self.hold_opened(name, a, reply, window, cx) {
                Ok(true) => return,
                Ok(false) => {}
                Err(error) => r = Err(error),
            }
        }
        self.answer(r);
    }

    /// Holds an open reply until its simulator request or browser navigation finishes.
    fn hold_opened(&mut self, name: &str, a: &Value, reply: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<bool, String> {
        let Some(id) = reply["pane"].as_str() else { return Ok(false); };
        if self.held_reply.is_none() { return Ok(false); }
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return Ok(false); };
        match &pane.kind {
            canvas::Kind::Sim { .. } => {
                let named = name == "canvas.pane_open" || a["udid"].is_string() || a["url"].is_string();
                Ok(named && self.hold_sim_reply(id, |tx| super::sim::Waiter::Opened { tx, reply: reply.clone() }))
            }
            canvas::Kind::Browser { .. } if reply["url"].as_str().is_some_and(|url| !url.is_empty()) => {
                self.browser_opened(id, reply, window, cx)?;
                Ok(true)
            }
            canvas::Kind::Browser { .. } | canvas::Kind::Terminal { .. } | canvas::Kind::File { .. } | canvas::Kind::Image { .. } | canvas::Kind::Pdf { .. } | canvas::Kind::Mod { .. } | canvas::Kind::Visual { .. } => Ok(false),
        }
    }

    /// Whether `a["pane"]` names a pane that is `such`.
    fn names_pane(&self, a: &Value, such: impl Fn(&canvas::Pane) -> bool) -> bool {
        a["pane"].as_str().is_some_and(|id| self.canvas_state.doc.panes.iter().any(|p| p.id == id && such(p)))
    }

    /// canvas.pane_new. With `device` (a helper's name) the pane is held for that helper from
    /// this moment, so one starting at the same time is given another.
    pub(super) fn pane_new(&mut self, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let reply = self.open_new_pane(a, person, window, cx)?;
        if let (Some(helper), Some(parent), Some(pane)) = (a["device"].as_str(), a["wire"].as_str(), reply["pane"].as_str()) {
            self.leases.reserve(pane, parent, helper, std::time::Instant::now())?;
            self.arm_lease_clock(window, cx);
        }
        Ok(reply)
    }

    fn open_new_pane(&mut self, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        // "mod:chat" was the chat's kind while it was a mod.
        let kind = match a["kind"].as_str().unwrap_or_default() { "mod:chat" => "chat", kind => kind };
        if kind == "plan" {
            let PlanArgs { path, opener, wire } = serde_json::from_value(json!({"path":a["path"],"opener":a["opener"],"wire":a["wire"]}))
                .map_err(|_| "canvas.pane_new: plan needs an absolute path and an optional terminal opener")?;
            return self.open_plan_tab(&path, opener, wire, window, cx);
        }
        // Its own surface, not a pane; callers such as toast jumps still ask for one.
        if kind == "chat" {
            self.open_orchestrator(person, window, cx);
            return Ok(json!({"kind":"chat","wired":false}));
        }
        // A phone is a Simulator pane that starts at the code that pairs one.
        let pairs = kind == "phone";
        if pairs && !a["udid"].is_null() { return Err(super::sim::CHOOSE_PHONE.into()); }
        let kind = if pairs { "sim" } else { kind };
        let mut kinds = ["file", "browser", "sim", "phone", "chat"].map(str::to_owned).to_vec();
        kinds.extend(self.folders.iter().filter(|(_, f)| f.hint.pane.is_some()).map(|(id, _)| format!("mod:{id}")));
        if !kinds.iter().any(|k| k == kind) {
            return Err(format!("canvas.pane_new: kind must be one of: {}", kinds.join(", ")));
        }
        use super::dock::Home;
        let tabs = match kind {
            "browser" | "sim" => canophy::TabUse::Default,
            "file" | "plan" => canophy::TabUse::File,
            kind => if crate::mods::pane_shape(kind).is_some_and(|shape| shape.dock) { canophy::TabUse::Default } else { canophy::TabUse::OnRequest },
        };
        // `canvas.new_browser` is about browsers and simulators; a mod's pane always opens as a tab.
        let tab_first = !matches!(kind, "browser" | "sim") || self.person.canvas_new_browser == settings::NewBrowser::Tab;
        let home = Home::parse(a, tabs, tab_first)?;
        let wire: Option<crate::comments::AgentAddr> = serde_json::from_value(a["wire"].clone())
            .map_err(|_| "canvas.pane_new: wire must be a terminal address")?;
        let reuse: Option<bool> = serde_json::from_value(a["reuse"].clone())
            .map_err(|_| "canvas.pane_new: reuse must be a boolean")?;
        let doc = &self.canvas_state.doc;
        let (spawn, space) = if let Some(crate::comments::AgentAddr(t)) = &wire {
            let pane = doc.panes.iter().find(|p| &p.id == t && p.terminal().is_some()).ok_or_else(|| format!("{t} is not a terminal pane on the canvas"))?;
            (Spawn::Beside(t.clone(), crate::settings::Side::Right), pane.space.clone())
        } else {
            let spawn = match a.get("point") {
                Some(p) => match serde_json::from_value::<canophy::Point>(p.clone()) {
                    Ok(p) if p.iter().all(|v| v.is_finite()) => Spawn::Exact(p),
                    _ => return Err("invalid canvas point".into()),
                },
                None => self.user_spawn(person, window),
            };
            let space = if !a["space"].is_null() {
                let id = a["space"].as_str().filter(|id| self.model.space(id).is_some()).ok_or("canvas.pane_new: space must be a space ID")?;
                Some(id.to_owned())
            } else if home == Home::Panel {
                self.canvas_state.active_dock_space().map(str::to_owned)
            } else {
                doc.room.clone()
            };
            (spawn, space)
        };
        let url = if kind == "browser" {
            Some(match &a["url"] {
                Value::Null => String::new(),
                Value::String(url) => super::browser::browser_target_url(url)?,
                _ => return Err("canvas.pane_new: url must be a string".into()),
            })
        } else { None };
        // A sim's target and URL resolve in its refresh, off the UI thread; parse them here.
        let (target, sim_url) = if kind == "sim" {
            let target = match &a["udid"] { Value::Null => None, Value::String(t) => Some(crate::sim::Target::parse(t)), _ => return Err("canvas.pane_new: udid must be a string".into()) };
            let sim_url = match &a["url"] { Value::Null => None, Value::String(u) => Some(crate::sim::Url::parse(u)?), _ => return Err("canvas.pane_new: url must be a string".into()) };
            let phone = matches!(&target, Some(crate::sim::Target::Udid(id)) if crate::device::Id::parse(id).platform() == Some(crate::device::Platform::Android));
            if phone && self.asked_from_outside() { return Err(super::sim::CHOOSE_PHONE.into()); }
            if !phone && target.is_some() && !crate::sim::available() { return Err("simulators need Xcode on macOS".into()); }
            if sim_url.is_some() && target.is_none() { return Err("canvas.pane_new: a sim url needs udid (a simulator or \"booted\")".into()); }
            if let Some(crate::sim::Target::Udid(udid)) = &target && self.canvas_state.shutting_down_sims.contains(udid) { return Err("The simulator is shutting down".into()); }
            (target, sim_url)
        } else { (None, None) };
        // An agent never reuses a pane another agent holds, and a helper's device is never a held one.
        let device = a["device"].is_string();
        let agent = self.lease_agent();
        let leased = |id: &str| if device { self.leases.holder(id).is_some() } else { self.leases.refuses(id, agent_who(&agent)) };
        if !person && reuse == Some(true) && let Some(caller) = &wire {
            if let Some(url) = &url && let Some(pane) = wired_pane(doc, caller, ReuseTarget::Browser(url), device, &leased)? {
                let id = pane.id.clone();
                let mut reply = json!({"pane":id,"kind":"browser","url":url,"wired":true,"reused":true});
                // An empty pane takes the page.
                if !url.is_empty() && pane.url() == Some("") {
                    if self.canvas_state.annotations.get(&id).is_some_and(|a| a.annotating()) {
                        return Err(format!("{id} is being annotated; finish annotating before switching pages"));
                    }
                    reply = self.browser_open(&id, url, &Value::Null, window, cx)?;
                    reply["kind"] = json!("browser");
                    reply["wired"] = json!(true);
                    reply["reused"] = json!(true);
                }
                return Ok(reply);
            }
            if pairs && let Some(pane) = wired_pane(doc, caller, ReuseTarget::Phone, device, &leased)? {
                let (id, empty) = (pane.id.clone(), pane.sim() == Some(""));
                if empty { self.show_pairing_code(&id, window, cx); }
                return Ok(json!({"pane":id,"kind":"sim","wired":true,"reused":true}));
            }
            if kind == "sim" && !pairs && let Some(pane) = wired_pane(doc, caller, ReuseTarget::Sim(target.as_ref()), device, &leased)? {
                let id = pane.id.clone();
                let udid = pane.sim().filter(|udid| !udid.is_empty()).map(str::to_owned);
                if let Some(target) = target {
                    // A wired device is the user's choice; resolve booted only for an empty picker.
                    let target = match target {
                        crate::sim::Target::Booted => udid.map_or(crate::sim::Target::Booted, crate::sim::Target::Udid),
                        crate::sim::Target::Udid(_) => target,
                    };
                    self.point_sim_at(&id, Some(target), sim_url, window, cx)?;
                }
                return Ok(json!({"pane":id,"kind":"sim","wired":true,"reused":true}));
            }
        }
        // A file pane is arranged as it opens (pinning it puts the others back); the rest are
        // arranged here, and only when they land on the canvas.
        let arranged = kind == "file";
        let before = (home == Home::Pinned && arranged).then(|| canvas::Rest::capture(doc));
        let (id, path, kind) = if let Some(url) = url.clone() {
            let id = self.add_browser_pane(url, Default::default(), space, None, cx);
            self.seat_new(&id, &spawn);
            (id, None, kind.to_owned())
        } else if kind == "file" {
            let path = a["path"].as_str().filter(|p| std::path::Path::new(p).is_absolute()).ok_or("canvas.pane_new: path must be absolute")?;
            match self.add_file_pane(Path::new(path), &spawn, space, canvas::FileRole::Doc, false, window, cx) {
                Ok((id, path, kind)) => (id, Some(path), kind),
                Err(error) => {
                    self.file_preview_error(Path::new(path), error.clone(), window, cx);
                    return Err(error);
                }
            }
        } else if kind == "sim" {
            // A new simulator is the memory-hungry thing: look first, and refuse a helper's.
            if target.is_some() { self.memory_gate(device, window, cx)?; }
            let id = self.add_sim_pane(target, sim_url, Default::default(), space, window, cx);
            self.seat_new(&id, &spawn);
            if pairs { self.show_pairing_code(&id, window, cx); }
            (id, None, kind.to_owned())
        } else {
            let drawn = canvas::Kind::Mod { kind: kind.to_owned(), props: Default::default() };
            let id = self.add_app_pane(drawn, Default::default(), space, cx);
            self.seat_new(&id, &spawn);
            (id, None, kind.to_owned())
        };
        if let Some(before) = before { self.canvas_state.step(canophy::Intent::Restore(before)); }
        match home {
            Home::Pinned => { self.pin_pane(&id, Some(true), true, cx)?; }
            Home::Panel => self.dock_pane(&id, window, cx),
            Home::Canvas if !arranged => self.solve_layout(Some(&id), None, cx),
            Home::Canvas => {}
        }
        let wired = wire.is_some_and(|t| !self.is_quick_command(&t.0) && self.canvas_state.doc.connect(&id, &t.0));
        if wired { self.canvas_changed(cx); }
        if person { self.show_full_size(&id, window, cx); } else { self.toast_out_of_view(&id, window, cx); }
        let mut reply = json!({"pane":id,"kind":kind,"wired":wired});
        if home == Home::Pinned { reply["pinned"] = json!(true); }
        if home == Home::Panel { reply["docked"] = json!(true); }
        if let Some(path) = path { reply["path"] = json!(path); }
        if let Some(url) = url { reply["url"] = json!(url); }
        Ok(reply)
    }

    /// Docks a pane as a tab (any but a file, which has its own), or (`dock` false) puts it
    /// back on the canvas; None toggles. Returns whether it is docked.
    pub(super) fn pane_dock(&mut self, id: &str, dock: Option<bool>, window: &mut Window, cx: &mut Context<Self>) -> Result<bool, String> {
        let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        if canophy::traits(&pane.kind).tabs == canophy::TabUse::File {
            return Err(format!("pane {id} is a file: it opens as a tab with preview.open"));
        }
        let was_docked = self.canvas_state.doc.docked(id);
        let dock = dock.unwrap_or(!was_docked);
        // A popped-out terminal comes back before it becomes a tab.
        if dock && self.canvas_state.popped.contains_key(id) { self.pop_canvas(id.to_owned(), true, window, cx); }
        if dock { self.dock_pane(id, window, cx) } else if was_docked { self.undock_pane(id, window, cx) }
        Ok(dock)
    }

    /// Pins a pane (`pin` None toggles) where it shows on screen, or with `corner` at the canvas's
    /// top right, stepped in from panes already pinned there. Unpinning leaves it on the canvas
    /// where it was showing, and the panes around it make room. Returns whether it is pinned.
    pub(super) fn pin_pane(&mut self, id: &str, pin: Option<bool>, corner: bool, cx: &mut Context<Self>) -> Result<bool, String> {
        const MARGIN: f32 = 16.;
        let size = self.canvas_state.viewport.size;
        if self.canvas_state.doc.docked(id) {
            return if pin == Some(false) { Ok(false) } else { Err("Move the pane to the canvas before pinning it".into()) };
        }
        let doc = &self.canvas_state.doc;
        let camera = doc.camera;
        let stacked = doc.panes.iter().filter(|p| p.pinned.is_some() && p.id != id && doc.shows(p.space.as_ref())).count() as f32 * 24.;
        let pane = doc.panes.iter().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        let pin = pin.unwrap_or(pane.pinned.is_none());
        if !pin {
            self.canvas_state.step(canophy::Intent::Pin { id: id.to_owned(), screen: None });
        } else if pane.pinned.is_none() {
            let [x, y, w, h] = camera.rect_to_screen(pane.rect);
            // It keeps its shape, at most the window's height and (in the corner) 60% of its width.
            let room = if corner { size[0] * 0.6 } else { size[0] - 2. * MARGIN };
            let k = (room / w).min((size[1] - 2. * MARGIN) / h).min(1.);
            let [w, h] = [(w * k).max(240.), (h * k).max(120.)];
            let screen = if corner { [size[0] - w - MARGIN - stacked, MARGIN + stacked, w, h] } else { [x, y, w, h] };
            self.canvas_state.step(canophy::Intent::Pin { id: id.to_owned(), screen: Some(screen) });
        }
        if self.canvas_state.doc.stack(&[id.to_owned()], true) { self.canvas_changed(cx); }
        if !pin { self.solve_layout(Some(id), None, cx); }
        self.canvas_changed(cx);
        cx.notify();
        Ok(pin)
    }

    /// Shallow-merges mod state only after validating the complete saved props. An agent's change
    /// keeps whole whatever text the person wrote: it may fill an empty pane, add to the text,
    /// and replace text it wrote itself that nobody changed since.
    fn pane_set(&mut self, a: &Value, person: bool, cx: &mut Context<Self>) -> Result<Value, String> {
        let Some(id) = a["pane"].as_str() else { return Err("canvas.pane_set needs pane".into()); };
        let pane = self.canvas_state.doc.panes.iter_mut().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        let kind = pane.kind_name().to_owned();
        let canvas::Kind::Mod { props, .. } = &mut pane.kind else { return Err(format!("pane {id} is a {kind}: only mod panes take canvas.pane_set")); };
        let patch = a["props"].as_object().ok_or("canvas.pane_set: props must be an object")?;
        let mut merged = props.clone();
        merged.extend(patch.clone());
        if serde_json::to_vec(&merged).unwrap().len() > 1024 * 1024 { return Err("canvas.pane_set: props over 1 MiB".into()); }
        let text = |props: &serde_json::Map<String, Value>| props.get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
        let (old, new) = (text(props), text(&merged));
        if old != new {
            let agents = old.trim().is_empty() || self.canvas_state.agent_text.get(id) == Some(&old);
            if !person && !agents && !new.contains(old.trim()) {
                return Err(format!("canvas.pane_set: pane {id} holds text the person wrote, which this would remove. Keep it whole and add to it: read it with `canopy pane read {id}`, then send it unchanged with your text before or after it. Or write in a new note (`canopy pane new mod:note`)."));
            }
            // What an agent added to the person's text is not its own to replace.
            if !person && agents { self.canvas_state.agent_text.insert(id.to_owned(), new); }
            else { self.canvas_state.agent_text.remove(id); }
        }
        *props = merged;
        self.canvas_changed(cx);
        Ok(json!({}))
    }

    /// The pane id and file of a PDF pane `a["pane"]` names.
    fn pane_pdf(&self, a: &Value) -> Option<(String, String)> {
        let id = a["pane"].as_str()?;
        match &self.canvas_state.doc.panes.iter().find(|p| p.id == id)?.kind {
            canvas::Kind::Pdf { path, .. } => Some((id.to_owned(), path.clone())),
            _ => None,
        }
    }

    fn pane_read(&self, a: &Value, cx: &App) -> Result<Value, String> {
        let Some(id) = a["pane"].as_str() else { return Err("canvas.pane_read needs pane".into()); };
        let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        match &pane.kind {
            canvas::Kind::File { path, .. } => {
                let text = canvas::read_preview(std::path::Path::new(path)).map_err(|e| format!("cannot read {path}: {e}"))?;
                Ok(json!({"text":canvas::envelope(id, "file", &[("path", path)], &text)}))
            }
            canvas::Kind::Image { path } => {
                let &(w, h) = self.canvas_state.image_sizes.get(path).ok_or_else(|| format!("cannot read {path}: not a readable image"))?;
                Ok(json!({"text":canvas::envelope(id, "image", &[("path", path), ("size", &format!("{w}x{h}"))], "")}))
            }
            canvas::Kind::Pdf { path, .. } => Ok(json!({"text":pdf::read_pdf(id, path)?})),
            canvas::Kind::Visual { path, .. } => {
                // What an agent needs to redraw it: the file it shows and the versions it has.
                let visual = crate::visual::Visual::parse(std::path::Path::new(path)).ok_or_else(|| format!("{path} is not a visual"))?;
                let working = crate::visual::working(&visual.dir()).map(|p| p.display().to_string()).unwrap_or_default();
                let versions: Vec<String> = crate::visual::snapshots(&visual.dir()).unwrap_or_default().iter().map(|s| format!("v{}", s.n)).collect();
                let text = format!("Redraw it by rewriting {working}. Versions: {}", if versions.is_empty() { "none yet".into() } else { versions.join(" ") });
                Ok(json!({"text":canvas::envelope(id, "visual", &[("name", visual.name.as_str()), ("shows", &visual.at.label()), ("path", path)], &text)}))
            }
            canvas::Kind::Mod { kind, props } => Ok(json!({"text":canvas::envelope(id, kind, &[], props.get("text").and_then(Value::as_str).unwrap_or(""))})),
            canvas::Kind::Sim { udid } => Ok(json!({"text":self.sim_read(id, udid, cx)})),
            canvas::Kind::Terminal { .. } => Err(format!("pane {id} is a terminal: read it with hc read {id}")),
            canvas::Kind::Browser { .. } => Err(format!("pane {id} is a browser pane: its page answers only `canopy pane read`")),
        }
    }

    /// The window is drawn to an image here (the GPU needs the UI thread); cropping and encoding
    /// the PNG run on a background thread and answer the held reply. Without one (a person's
    /// own call) the whole shot is made before returning, which is `Some`.
    fn pane_shot(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Option<Value>, String> {
        let Some(id) = a["pane"].as_str() else { return Err("canvas.pane_shot needs pane".into()); };
        let doc = &self.canvas_state.doc;
        let pane = doc.panes.iter().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        let (bounds, [x, y, w, h]) = if doc.docked(id) {
            let bounds = self.docked_bounds(id).ok_or_else(|| format!("pane {id} is in a background tab: bring its tab forward first"))?;
            (bounds, [0., 0., f32::from(bounds.size.width), f32::from(bounds.size.height)])
        } else {
            if !doc.shows(pane.space.as_ref()) { return Err(format!("pane {id} is in another space: go there first")); }
            let r = if pane.boxed() { pane.rect.array() } else { self.wire_cell(doc, id).ok_or_else(|| format!("pane {id} is not drawn in this view"))? };
            let bounds = self.bounds.borrow().get("canopy-canvas").copied().ok_or("the canvas is not shown")?;
            (bounds, doc.camera.rect_to_screen(r))
        };
        let (x0, y0) = (x.max(0.), y.max(0.));
        let (x1, y1) = ((x + w).min(f32::from(bounds.size.width)), (y + h).min(f32::from(bounds.size.height)));
        if x1 <= x0 || y1 <= y0 { return Err(format!("pane {id} is off screen: bring it into view first")); }
        let path = self.shot_path(a)?;
        let image = window.render_to_image().map_err(|e| format!("cannot take the shot: {e:#}"))?;
        let s = window.scale_factor();
        let physical = |origin: Pixels, local: f32, limit: u32| ((f32::from(origin) + local) * s).round().clamp(0., limit as f32) as u32;
        let (x0, x1) = (physical(bounds.origin.x, x0, image.width()), physical(bounds.origin.x, x1, image.width()));
        let (y0, y1) = (physical(bounds.origin.y, y0, image.height()), physical(bounds.origin.y, y1, image.height()));
        let save = move || -> Result<Value, String> {
            let crop = image::imageops::crop_imm(&image, x0, y0, x1 - x0, y1 - y0).to_image();
            crate::control::save_png(&crop, &path).map_err(|e| format!("cannot save the shot: {e:#}"))?;
            Ok(json!({"path":path}))
        };
        let Some(tx) = self.held_reply.take() else { return save().map(Some) };
        cx.background_executor().spawn(async move {
            let _ = tx.send(save().unwrap_or_else(|error| json!({"error": error})));
        }).detach();
        Ok(None)
    }

    /// Where canvas.pane_shot saves: `path` (absolute, .png), else <temp>/canopy/<pane>.png.
    fn shot_path(&self, a: &Value) -> Result<std::path::PathBuf, String> {
        if let Some(value) = a.get("path") {
            return value.as_str().map(std::path::PathBuf::from).filter(|p| p.is_absolute() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
                .ok_or_else(|| "canvas.pane_shot: path must be an absolute .png path".into());
        }
        let path = std::env::temp_dir().join("canopy").join(format!("{}.png", a["pane"].as_str().unwrap_or_default().replace(':', "-")));
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("cannot create the shot directory: {e}"))?;
        Ok(path)
    }

    fn pane_open(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let Some(id) = a["pane"].as_str() else { return Err("canvas.pane_open needs pane".into()); };
        let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id).ok_or_else(|| format!("no pane {id}"))?;
        if pane.sim().is_none() { return Err(format!("pane {id} ({}) has no verb open", pane.kind_name())); }
        // A sim pane shows a simulator (a udid or "booted"), booting it, or opens a URL on it.
        let target = a["target"].as_str().ok_or("canvas.pane_open needs target")?;
        let id = id.to_owned();
        let open = crate::sim::Open::parse(target)?;
        let phone = match &open {
            crate::sim::Open::Device(crate::sim::Target::Udid(udid)) => crate::device::Id::parse(udid).platform() == Some(crate::device::Platform::Android),
            crate::sim::Open::Device(crate::sim::Target::Booted) => false,
            crate::sim::Open::Url(_) => self.is_phone(&id),
        };
        if !phone && !crate::sim::available() { return Err("Simulators need Xcode on macOS".into()); }
        match open {
            crate::sim::Open::Url(url) if phone => {
                // Answers by itself once the phone has opened it.
                self.run_operation(&id, crate::device::Operation::Open { url: url.as_str().to_owned() }, window, cx);
                // Refused at once: the reply already says why.
                return if self.held_reply.is_some() { Err(self.reply.take().and_then(|r| r["error"].as_str().map(str::to_owned)).unwrap_or_else(|| "refused".into())) } else { Ok(json!({"pane":id})) };
            }
            crate::sim::Open::Device(device) => self.point_sim(&id, Some(device), window, cx)?,
            crate::sim::Open::Url(url) => self.open_sim_url(&id, url, window, cx)?,
        }
        Ok(json!({"pane":id}))
    }
}

#[cfg(test)]
mod tests {
    use super::{canvas, json, FileHost, FileMode, Bounds, point, px, size, TestAppContext, Value, wired_pane, ReuseTarget};
    use crate::window::tests::{in_own_process, open_window, running_alone};
    #[test]
    fn reuse_resolves_manual_wires_by_kind_and_target() {
        use crate::{comments::AgentAddr, sim::Target};
        let mut doc = canvas::Document::default();
        doc.place("t1", [0., 0.], [200., 100.]);
        let mut add = |id: &str, kind| {
            doc.panes.push(canvas::Pane { id: id.into(), kind, rect: [0., 0., 560., 420.].into(),
                z: 0, space: None, color: None, pinned: None });
            assert!(doc.connect("t1", id));
        };
        let browser = |url: &str| canvas::Kind::Browser {
            page: canvas::Tab { id: "t1".into(), url: url.into(), title: String::new() },
            home: String::new(), viewport: None, source: None,
        };
        add("p1", browser("http://localhost:3000/"));
        add("p2", browser("https://example.test/"));
        add("p5", browser("https://example.test/"));
        add("p3", canvas::Kind::Sim { udid: "my-device".into() });
        add("p4", canvas::Kind::Sim { udid: String::new() });
        let caller = AgentAddr("t1".into());
        let resolve = |target| wired_pane(&doc, &caller, target, false, &|_| false).map(|p| p.map(|p| p.id.as_str()));
        assert_eq!(resolve(ReuseTarget::Browser("http://localhost:3000")).unwrap(), Some("p1"));
        assert!(resolve(ReuseTarget::Browser("https://example.test/")).is_err());
        // A helper's device takes the first of two equally good panes instead of refusing.
        let any = wired_pane(&doc, &caller, ReuseTarget::Browser("https://example.test/"), true, &|_| false).unwrap();
        assert_eq!(any.map(|p| p.id.as_str()), Some("p2"));
        // No wired pane shows it and none is empty: the address gets a pane of its own.
        assert_eq!(resolve(ReuseTarget::Browser("https://other.test/")).unwrap(), None);
        assert_eq!(resolve(ReuseTarget::Sim(Some(&Target::Booted))).unwrap(), Some("p3"));
        assert_eq!(resolve(ReuseTarget::Sim(Some(&Target::Udid("other-device".into())))).unwrap(), Some("p4"));
        assert!(wired_pane(&doc, &AgentAddr("t2".into()), ReuseTarget::Sim(None), false, &|_| false).unwrap().is_none());
        // A shared device skips panes another helper holds: p3 is leased, so the empty p4 is taken.
        let free = wired_pane(&doc, &caller, ReuseTarget::Sim(Some(&Target::Booted)), false, &|id| id == "p3").unwrap().map(|p| p.id.as_str());
        assert_eq!(free, Some("p4"));
        assert!(wired_pane(&doc, &caller, ReuseTarget::Sim(None), false, &|id| id == "p3" || id == "p4").unwrap().is_none());
    }

    const REUSE_TEST: &str = "window::canvas_view::pane_commands::tests::leased_pane_reuse_headless_run";

    #[test]
    fn an_agent_never_reuses_a_pane_another_agent_holds() { in_own_process(REUSE_TEST); }

    #[gpui::test]
    fn leased_pane_reuse_headless_run(cx: &mut TestAppContext) {
        if !running_alone(REUSE_TEST) { return; }
        let (view, cx) = open_window(cx, "leased-pane-reuse", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            for t in ["t1", "t2"] { this.live.insert(t.into(), json!({"program":{"agent":true}})); }
            this.canvas_state.doc.place("t1", [0., 0.], [220., 36.]);
            let open = json!({"kind":"browser","url":"localhost:3000","wire":"t1","place":"canvas","reuse":true});
            let first = this.pane_new(&open, false, window, cx).unwrap()["pane"].as_str().unwrap().to_owned();
            this.leases.acquire(&first, "t2", std::time::Instant::now()).unwrap();
            let mut reuse = |this: &mut crate::window::AppWindow, caller: Option<&str>| {
                this.control_caller = caller.map(str::to_owned);
                this.pane_new(&open, false, window, cx).unwrap()["pane"].as_str().unwrap().to_owned()
            };
            // The person and the holder still reuse it; another agent gets a pane of its own.
            assert_eq!(reuse(this, None), first);
            assert_eq!(reuse(this, Some("t2")), first);
            let second = reuse(this, Some("t1"));
            assert_ne!(second, first);
            assert_eq!(reuse(this, Some("t1")), second);
            this.control_caller = None;
        });
    }

    const START_TEST: &str = "window::canvas_view::pane_commands::tests::shared_device_start_headless_run";

    #[test]
    fn helpers_started_together_get_different_devices() { in_own_process(START_TEST); }

    #[gpui::test]
    fn shared_device_start_headless_run(cx: &mut TestAppContext) {
        if !running_alone(START_TEST) { return; }
        let (view, cx) = open_window(cx, "shared-device-start", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.live.insert("t1".into(), json!({"state":"live","program":{"agent":true}}));
            this.canvas_state.doc.place("t1", [0., 0.], [220., 36.]);
            this.control_caller = Some("t1".into());
            let args = |name: &str| crate::verify::DeviceSpec::Browser(None).pane_args("t1", name, true);
            let open = |this: &mut crate::window::AppWindow, name: &str, window: &mut _, cx: &mut _| {
                this.pane_new(&args(name), false, window, cx).unwrap()["pane"].as_str().unwrap().to_owned()
            };
            let first = open(this, "a", window, cx);
            let second = open(this, "b", window, cx);
            assert_ne!(first, second, "the second helper does not get the pane the first one is starting on");
            // A start that fails frees its pane for the next one.
            this.verify_command("canvas.pane_release", &json!({"starting":"a"}), window, cx);
            assert_eq!(open(this, "c", window, cx), first);
            // The helper takes its reservation when its terminal shows up; one that ended frees it.
            let label = |pane: &str, state: &str| json!({"state":state,"program":{"agent":true},"labels":{"canopy.device":pane}});
            this.live.insert("t2".into(), label(&second, "live"));
            this.live.insert("t3".into(), label(&first, "finished"));
            this.sync_verify(window, cx);
            assert_eq!((this.leases.holder(&second), this.leases.holder(&first)), (Some("t2"), None));
            this.control_caller = None;
        });
    }

    const TEST: &str = "window::canvas_view::pane_commands::tests::pane_commands_headless";

    #[test]
    fn pane_commands_open_read_move_refuse_and_close() { in_own_process(TEST); }

    const MOD_TEST: &str = "window::canvas_view::pane_commands::tests::mod_pane_commands_headless";

    #[test]
    fn mod_pane_commands() { in_own_process(MOD_TEST); }

    #[gpui::test]
    fn mod_pane_commands_headless(cx: &mut TestAppContext) {
        if !running_alone(MOD_TEST) { return; }
        let (view, cx) = open_window(cx, "mod-pane-commands", "", json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            this.folders.insert("note".into(), crate::mods::Found {
                id: "note".into(), dir: std::path::PathBuf::from("/tmp/note"),
                hint: crate::mods::Hint { pane: Some(crate::mods::PaneHint { label: "Note".into(), icon: "mods/note/sticky-note.svg".into(), actions: vec![], ..Default::default() }), ..Default::default() },
                stamp: std::time::UNIX_EPOCH,
            });
            this.canvas_state.doc.place("t1", [0., 0.], [220., 36.]);
            assert_eq!(this.pane_new(&json!({"kind":"mod:nope"}), false, window, cx).unwrap_err(), format!("canvas.pane_new: kind must be one of: file, browser, sim, phone, chat, mod:changes, mod:memory, mod:note"));
            let reply = this.pane_new(&json!({"kind":"mod:note","wire":"t1"}), false, window, cx).unwrap();
            assert_eq!(reply, json!({"pane":"p1","kind":"mod:note","wired":true}));
            assert_eq!(crate::wire::neighbors(&this.canvas_state.doc.wires, "t1"), ["p1"]);
            assert_eq!(this.pane_read(&json!({"pane":"p1"}), cx).unwrap()["text"], canvas::envelope("p1", "mod:note", &[], ""));
            assert!(this.pane_set(&json!({"pane":"p1","props":{"text":"hello"}}), true, cx).is_ok());
            assert_eq!(this.pane_read(&json!({"pane":"p1"}), cx).unwrap()["text"], canvas::envelope("p1", "mod:note", &[], "hello"));
            assert_eq!(this.pane_set(&json!({"pane":"p1","props":3}), true, cx).unwrap_err(), "canvas.pane_set: props must be an object");
            assert_eq!(this.pane_set(&json!({"pane":"t1","props":{}}), true, cx).unwrap_err(), "pane t1 is a terminal: only mod panes take canvas.pane_set");
            assert_eq!(this.pane_set(&json!({"pane":"p1","props":{"text":"x".repeat(1024 * 1024 + 1)}}), true, cx).unwrap_err(), "canvas.pane_set: props over 1 MiB");
            assert_eq!(this.pane_read(&json!({"pane":"p1"}), cx).unwrap()["text"], canvas::envelope("p1", "mod:note", &[], "hello"));
            assert_eq!(this.pane_set(&json!({"props":{}}), true, cx).unwrap_err(), "canvas.pane_set needs pane");
            // An agent adds to the person's text but never removes any of it.
            let set = |this: &mut crate::window::AppWindow, pane: &str, text: Value, person: bool, window: &mut gpui::Window, cx: &mut gpui::Context<crate::window::AppWindow>|
                this.run_as("canvas.pane_set", json!({"pane":pane,"props":{"text":text}}), person, window, cx)["error"].as_str().map(str::to_owned);
            for erase in [json!(""), json!("bye"), json!(null)] {
                assert!(set(this, "p1", erase, false, window, cx).unwrap().contains("Keep it whole"));
            }
            assert_eq!(set(this, "p1", json!("hello\nand more"), false, window, cx), None);
            assert!(set(this, "p1", json!("and more"), false, window, cx).is_some(), "the person's part stays the person's");
            let mine = this.pane_new(&json!({"kind":"mod:note"}), false, window, cx).unwrap()["pane"].as_str().unwrap().to_owned();
            assert_eq!(set(this, &mine, json!("draft"), false, window, cx), None, "an empty note is filled");
            assert_eq!(set(this, &mine, json!("better"), false, window, cx), None, "and what the agent wrote replaced");
            // The note saves the same text back as it shows it: that changes nothing.
            assert_eq!(set(this, &mine, json!("better"), true, window, cx), None);
            assert_eq!(set(this, &mine, json!("best"), false, window, cx), None);
            assert_eq!(set(this, &mine, json!("best, says the person"), true, window, cx), None);
            assert!(set(this, &mine, json!("worst"), false, window, cx).is_some(), "once the person typed, it is theirs");
            this.canvas_state.doc.panes.retain(|p| p.id != mine);
            // An agent cannot delete the person's text; the confirmed dialog's list can.
            this.close_canvas_cell(&json!({"pane":"p1"}), window, cx);
            assert!(this.canvas_state.doc.panes.iter().any(|p| p.id == "p1"));
            // Nor with a list: it is refused whole, the empty note in it too.
            let other = this.pane_new(&json!({"kind":"mod:note"}), false, window, cx).unwrap()["pane"].clone();
            for list in [json!({"panes":[other, "p1"]}), json!({"wired":"confirmed","panes":[other, "p1"],"terminals":[]})] {
                let reply = this.run_as("canvas.close", list, false, window, cx);
                assert!(reply["error"].as_str().unwrap().contains("only they can close it"), "{reply}");
                assert!(["p1", other.as_str().unwrap()].iter().all(|id| this.canvas_state.doc.panes.iter().any(|p| p.id == *id)));
            }
            this.run_as("canvas.close", json!({"panes":[other]}), false, window, cx);
            assert!(!this.canvas_state.doc.panes.iter().any(|p| p.id == other), "an agent still closes an empty one");
            this.close_canvas_cell(&json!({"panes":["p1"]}), window, cx);
            assert!(!this.canvas_state.doc.panes.iter().any(|p| p.id == "p1"));
            let blank = this.pane_new(&json!({"kind":"mod:note"}), false, window, cx).unwrap();
            this.close_canvas_cell(&json!({"pane":blank["pane"]}), window, cx);
            assert!(!this.canvas_state.doc.panes.iter().any(|p| p.id == blank["pane"]), "a blank note closes without asking");
            assert!(this.canvas_state.doc.wires.is_empty());
            // A sim pane before simctl answers: read says what it knows; open needs a target.
            this.canvas_state.doc.panes.push(canvas::Pane { id: "p9".into(), kind: canvas::Kind::Sim { udid: String::new() }, rect: [0., 0., 320., 720.].into(), z: 9, space: None, color: None, pinned: None });
            assert_eq!(this.pane_read(&json!({"pane":"p9"}), cx).unwrap()["text"], canvas::envelope("p9", "sim", &[("udid", "")], "No device picked yet."));
            assert_eq!(this.pane_open(&json!({"pane":"p9"}), window, cx).unwrap_err(), "canvas.pane_open needs target");
            // Without an agent behind it a script uses a simulator freely, except to erase an app.
            this.canvas_state.doc.panes.last_mut().unwrap().kind = canvas::Kind::Sim { udid: "U1".into() };
            assert!(this.device_allows("p9", crate::device::Need::Act(crate::device::Tool::Tap)).is_ok());
            assert!(this.device_allows("p9", crate::device::Need::Risk(crate::device::Risky::Uninstall)).unwrap_err().contains("config.toml"));
            // The pairing code may be shown for an agent; choosing a phone stays the user's.
            this.control_caller = Some("t1".into());
            assert_eq!(this.pane_new(&json!({"kind":"phone","udid":"android:R5CT"}), false, window, cx).unwrap_err(), super::super::sim::CHOOSE_PHONE);
            this.control_caller = None;
            let pairing = this.pane_new(&json!({"kind":"phone"}), false, window, cx).unwrap();
            assert!(pairing["kind"] == "sim" && this.canvas_state.sims[pairing["pane"].as_str().unwrap()].pairing.is_some(), "{pairing}");
            this.canvas_state.doc.panes.retain(|p| p.id != pairing["pane"]);
            // A real phone answers only the agent wired to it, does what its switch says, and no
            // agent can wire itself, move the switch or lift a cut off.
            let phone = "android:R5CT";
            this.canvas_state.doc.panes.last_mut().unwrap().kind = canvas::Kind::Sim { udid: phone.into() };
            this.control_caller = Some("t1".into());
            let refused = |this: &crate::window::AppWindow, name: &str, args: Value| this.device_gate(name, &args, true).map(|v| v["error"].as_str().unwrap().to_owned());
            let p9 = || json!({"pane":"p9"});
            for name in ["canvas.pane_read", "canvas.pane_shot", "canvas.sim_record", "canvas.sim_home"] { assert!(refused(this, name, p9()).unwrap().contains("wired"), "{name}"); }
            assert!(refused(this, "wire.connect", json!({"a":"t1","b":"p9"})).unwrap().contains("only the user"));
            this.canvas_state.doc.wires.push(canvas::Wire { a: "t1".into(), b: "p9".into(), born: false });
            this.sync_access();
            assert_eq!(refused(this, "canvas.pane_read", p9()), None, "wired agents look");
            for name in ["canvas.sim_home", "canvas.sim_press", "canvas.pane_open", "canvas.sim_shutdown"] { assert!(refused(this, name, p9()).unwrap().contains("off"), "{name}"); }
            for to in ["act", "unlock"] { assert!(this.run_as("canvas.sim_control", json!({"pane":"p9","to":to}), false, window, cx)["error"].is_string(), "an agent set {to}"); }
            assert_eq!(this.sim_control_of(phone), crate::device::Control::Look);
            this.control_caller = None;
            this.run("canvas.sim_control", json!({"pane":"p9","to":"act"}), window, cx);
            this.control_caller = Some("t1".into());
            assert_eq!(refused(this, "canvas.sim_home", p9()), None, "the user switched it to Act");
            this.canvas_state.doc.wires.clear();
            this.sync_access();
            assert_eq!(this.sim_control_of(phone), crate::device::Control::Look, "a phone goes back when its last agent is unwired");
            this.control_caller = None;
            this.run("canvas.sim_control", json!({"pane":"p9","to":"act"}), window, cx);
            this.canvas_state.doc.panes.retain(|p| p.id != "p9");
            this.sync_access();
            assert_eq!(this.sim_control_of(phone), crate::device::Control::Look, "and when its pane closes");
            // A mod pane whose mod.json sets dock opens as a panel tab, moves nothing on the
            // canvas, and moves to the canvas and back.
            let dir = crate::mods::mods_dir().join("dockprobe");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("main.js"), "").unwrap();
            std::fs::write(dir.join("mod.json"), r#"{"place":"none","pane":{"label":"Probe","icon":"x.svg","dock":true}}"#).unwrap();
            let found = crate::mods::scan().into_iter().find(|f| f.id == "dockprobe").unwrap();
            this.folders.insert("dockprobe".into(), found);
            this.canvas_state.doc.place("t2", [0., 0.], [220., 36.]);
            // A note stands by on the canvas; sync drops terminal panes that are not live, so rects skips them.
            this.pane_new(&json!({"kind":"mod:note"}), false, window, cx).unwrap();
            let rects = |this: &crate::window::AppWindow| this.canvas_state.doc.panes.iter().filter(|p| p.terminal().is_none()).map(|p| (p.id.clone(), p.rect)).collect::<Vec<_>>();
            let before = rects(this);
            let docked = this.pane_new(&json!({"kind":"mod:dockprobe"}), false, window, cx).unwrap();
            let id = docked["pane"].as_str().unwrap().to_owned();
            assert_eq!(docked["docked"], json!(true));
            assert!(this.canvas_state.doc.docked(&id));
            assert_eq!(rects(this).into_iter().filter(|(i, _)| *i != id).collect::<Vec<_>>(), before);
            assert_eq!(this.docked_tab(&id, cx).1, "Probe");
            assert_eq!(this.pane_dock(&id, Some(false), window, cx), Ok(false));
            assert!(!this.canvas_state.doc.docked(&id));
            assert_eq!(this.pane_dock(&id, Some(true), window, cx), Ok(true));
            assert!(this.pane_dock("t2", Some(true), window, cx).is_err(), "a terminal never docks");
        });
    }

    const CHAT_TEST: &str = "window::canvas_view::pane_commands::tests::the_chat_pane_headless";

    #[test]
    fn the_chat_takes_events_in_its_surface() { in_own_process(CHAT_TEST); }

    #[gpui::test]
    fn the_chat_pane_headless(cx: &mut TestAppContext) {
        use crate::brain::profile::Profiles;
        use crate::window::chat_pane::ChatSlot;
        use crate::window::chat_view::{ApprovalState, ChatPane, Entry, project_picks};
        use gpui::{AppContext as _, px, size};
        if !running_alone(CHAT_TEST) { return; }
        let (view, cx) = open_window(cx, "chat-test", "", json!({"id":"root","type":"canvas"}));
        cx.simulate_resize(size(px(1400.), px(900.)));
        // The surface slides in; what it holds is checked where it comes to rest.
        cx.update(|_, cx| cx.set_reduce_motion(true));
        let chat = view.update_in(cx, |this, window, cx| {
            // The view is in place before the pane, so no `chat.hello` looks for installed CLIs.
            let app = cx.weak_entity();
            let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
            this.chat_view = Some(ChatSlot { view: chat.clone(), stale: false });
            let reply = this.pane_new(&json!({"kind":"mod:chat","place":"canvas"}), false, window, cx).unwrap();
            assert_eq!(reply, json!({"kind":"chat","wired":false}));
            // Asking again shows the same one, and neither adds a pane.
            assert_eq!(this.pane_new(&json!({"kind":"chat"}), false, window, cx).unwrap(), reply);
            assert!(this.canvas_state.doc.panes.is_empty() && this.canvas_state.doc.orchestrator.open);
            let profiles = Profiles::default();
            this.chat_push_state(&profiles, cx);
            let helper = this.chat.add(crate::thread::Entry::Helper { pane: "t7".into(), name: "reviewer".into(), task: String::new() }).unwrap();
            this.chat_send(helper, cx);
            this.chat_send(vec![
                json!({"name":"entry","args":{"entry":{"kind":"user","text":"Fix **it**"}}}),
                json!({"name":"entry","args":{"entry":{"kind":"approval","id":"a1","tool":"Bash","detail":"git push","state":"pending"}}}),
            ], cx);
            chat
        });
        chat.read_with(cx, |chat, _| {
            assert!(matches!(&chat.transcript.entries[..], [Entry::Helper { .. }, Entry::User { .. }, Entry::Approval { state: ApprovalState::Pending, .. }]));
            let state = chat.state.as_ref().expect("the state reached the view");
            assert!(project_picks(state).iter().any(|p| p.command == "chat.project" && p.on));
        });
        for width in [320., 460., 900.] {
            view.update_in(cx, |this, _, cx| {
                this.canvas_state.doc.orchestrator.width = Some(width);
                cx.notify();
            });
            cx.run_until_parked();
            // The pane measures itself, so its layout for a new width comes a frame later.
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let bounds = |cx: &mut gpui::VisualTestContext, name: &'static str| cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not drawn at {width}"));
            let (header, composer) = (bounds(cx, "chat-header"), bounds(cx, "chat-composer"));
            for name in ["prompt-submit", "confirm-allow", "confirm-deny", "confirm-always"] {
                let part = bounds(cx, name);
                assert!(part.left() >= composer.left() && part.right() <= composer.right(), "{name} fits at {width}: {part:?} in {composer:?}");
            }
            assert!(header.bottom() <= composer.top());
        }
        view.update_in(cx, |this, window, cx| this.close_orchestrator(window, cx));
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| this.open_orchestrator(true, window, cx));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |this, _| this.chat_view.as_ref().map(|s| s.view.entity_id())), Some(chat.entity_id()), "closing keeps the view and its draft");
        // A rename reaches the header at once: the thread is the same, only its name moved.
        let folder = crate::mods::app_dir().to_string_lossy().into_owned();
        for name in ["harbor", "quay"] {
            view.update_in(cx, |this, window, cx| {
                if this.model.spaces.is_empty() { this.model.add_space("sp1", name, &folder, crate::model::Tab::new("tab-1", "", "pane-1", "t1")); }
                this.model.spaces[0].name = name.into();
                this.canvas_state.doc.room = Some("sp1".into());
                this.chat_follow_space(window, cx);
            });
            cx.run_until_parked();
            assert_eq!(chat.read_with(cx, |chat, _| chat.state.as_ref().unwrap().project.name.clone()), name);
        }
    }

    #[cfg(unix)]
    const SEND_TEST: &str = "window::canvas_view::pane_commands::tests::a_sent_message_headless";

    #[cfg(unix)]
    #[test]
    fn a_sent_message_reaches_the_agent_and_a_refused_one_stays_in_the_input() { in_own_process(SEND_TEST); }

    /// The whole way: typed text, Enter, an agent process (a script that plays a recorded turn)
    /// and its answer in the thread.
    #[cfg(unix)]
    #[gpui::test]
    fn a_sent_message_headless(cx: &mut TestAppContext) {
        use crate::window::chat_pane::ChatSlot;
        use crate::window::chat_view::{ChatPane, Entry};
        use gpui::{AppContext as _, px, size};
        if !running_alone(SEND_TEST) { return; }
        let home = crate::mods::app_dir();
        std::fs::create_dir_all(&home).unwrap();
        let (got, turn) = (home.join("got"), concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/headless/claude-turn.jsonl"));
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        // Asks for the tool list as Claude Code does, then takes the message.
        let list = r#"{"type":"control_request","request_id":"m","request":{"subtype":"mcp_message","message":{"id":1,"method":"tools/list"}}}"#;
        // The chat starts with `initialize`; the memory tidy that follows sends its prompt at once.
        std::fs::write(bin.join("claude"), format!("#!/bin/sh\nread -r line; case \"$line\" in *canopy-init*) read -r settings; printf '%s\\n' '{list}'; read -r listed; read -r line;; esac; printf '%s\\n' \"$line\" >>'{}'; cat '{turn}'; cat >/dev/null\n", got.display())).unwrap();
        std::fs::set_permissions(bin.join("claude"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        // Never the real CLI, which would run a paid turn: the stand-in comes first on this process's own PATH.
        // SAFETY: the test has this process to itself and no other thread reads the environment yet.
        unsafe { std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display())); }
        assert_eq!(std::process::Command::new("sh").args(["-c", "command -v claude"]).output().unwrap().stdout, format!("{}\n", bin.join("claude").display()).into_bytes());
        let (view, cx) = open_window(cx, "chat-test", "", json!({"id":"root","type":"canvas"}));
        cx.executor().allow_parking();
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.update(|_, cx| cx.set_reduce_motion(true));
        let chat = view.update_in(cx, |this, window, cx| {
            let app = cx.weak_entity();
            let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
            this.chat_view = Some(ChatSlot { view: chat.clone(), stale: false });
            this.chat.listing = Some(crate::chat::Listing::default());
            this.pane_new(&json!({"kind":"chat"}), true, window, cx).unwrap();
            chat
        });
        let send = |cx: &mut gpui::VisualTestContext, text: &str| {
            chat.update_in(cx, |chat, window, cx| chat.prompt.update(cx, |prompt, cx| { prompt.set_text(text.to_owned(), window, cx); prompt.focus(window, cx); }));
            cx.run_until_parked();
            cx.simulate_keystrokes("enter");
            cx.run_until_parked();
        };
        let draft = |cx: &mut gpui::VisualTestContext| chat.read_with(cx, |chat, cx| chat.prompt.read(cx).text(cx).to_string());

        send(cx, "nobody is here");
        assert_eq!(draft(cx), "nobody is here", "no agent is installed, so the message is not lost");
        assert_eq!(chat.read_with(cx, |chat, _| chat.transcript.entries.len()), 0);

        view.update(cx, |this, _| this.chat.listing = Some(crate::chat::Listing { installed: vec!["claude".into()], ..Default::default() }));
        send(cx, "what is open?");
        assert_eq!(draft(cx), "", "an accepted message leaves the input");
        let answered = |cx: &mut gpui::VisualTestContext| chat.read_with(cx, |chat, _| !chat.transcript.running
            && matches!(chat.transcript.entries.last(), Some(Entry::Assistant { text }) if text == "Two panes are open."));
        for _ in 0..200 {
            if answered(cx) { break; }
            std::thread::sleep(std::time::Duration::from_millis(25));
            cx.run_until_parked();
        }
        assert!(answered(cx), "{:?}", chat.read_with(cx, |chat, _| chat.transcript.entries.clone()));
        chat.read_with(cx, |chat, _| {
            assert_eq!(chat.transcript.entries[0], Entry::User { text: "what is open?".into() });
            assert!(chat.transcript.entries.iter().any(|e| matches!(e, Entry::Trace(trace) if trace.label(false) == "2 steps")));
        });
        let line: serde_json::Value = serde_json::from_str(std::fs::read_to_string(&got).unwrap().lines().next().unwrap()).unwrap();
        // The canvas goes in front of the message; the user's words end it.
        assert!(line["message"]["content"].as_str().is_some_and(|c| c.starts_with("<canvas") && c.ends_with("\n\nwhat is open?")), "{line}");
    }

    const MENU_TEST: &str = "window::canvas_view::pane_commands::tests::the_model_menu_headless";

    #[test]
    fn the_model_menu_picks_by_keyboard_and_stays_in_its_pane() { in_own_process(MENU_TEST); }

    /// The model button, its menu and the context card, on a listing made up here: no process runs.
    #[gpui::test]
    fn the_model_menu_headless(cx: &mut TestAppContext) {
        use crate::brain::ModelInfo;
        use crate::brain::catalog::{Access, Found};
        use crate::window::chat_pane::ChatSlot;
        use crate::window::chat_view::ChatPane;
        use gpui::{AppContext as _, Focusable as _, Modifiers, px, size};
        if !running_alone(MENU_TEST) { return; }
        let (view, cx) = open_window(cx, "chat-test", "", json!({"id":"root","type":"canvas"}));
        cx.simulate_resize(size(px(1400.), px(900.)));
        cx.update(|_, cx| cx.set_reduce_motion(true));
        let chat = view.update_in(cx, |this, window, cx| {
            let app = cx.weak_entity();
            let chat = cx.new(|cx| ChatPane::new(app, true, window, cx));
            this.chat_view = Some(ChatSlot { view: chat.clone(), stale: false });
            // Picks stay within the brain in use, which looks into no CLI again.
            let model = |id: &str| ModelInfo { id: id.into(), name: id.into(), efforts: ["low", "medium", "high"].map(Into::into).into(), default_effort: None, is_default: id == "opus", text_only: false };
            let found = Found { access: Access::Ready, models: ["opus", "sonnet", "fable"].map(model).into() };
            this.chat.listing = Some(crate::chat::Listing { installed: vec!["claude".into()], found: [("claude".to_owned(), found)].into() });
            this.pane_new(&json!({"kind":"chat"}), true, window, cx).unwrap();
            this.chat_push_state(&crate::brain::profile::Profiles::default(), cx);
            chat
        });
        let settle = |cx: &mut gpui::VisualTestContext| for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
        };
        let bounds = |cx: &mut gpui::VisualTestContext, name: &'static str| cx.debug_bounds(name);
        let click = |cx: &mut gpui::VisualTestContext, name: &'static str| {
            let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not drawn")).center();
            cx.simulate_click(at, Modifiers::default());
            settle(cx);
        };
        let keys = |cx: &mut gpui::VisualTestContext, keys: &str| for key in keys.split_whitespace() {
            cx.simulate_keystrokes(key);
            settle(cx);
        };
        let picked = |cx: &mut gpui::VisualTestContext| chat.read_with(cx, |chat, _| chat.state.as_ref().map(|s| (s.model.clone(), s.effort.clone())).unwrap());
        for (width, beside) in [(560., true), (320., false), (900., true)] {
            view.update_in(cx, |this, _, cx| {
                this.canvas_state.doc.orchestrator.width = Some(width);
                cx.notify();
            });
            settle(cx);
            let inside = |cx: &mut gpui::VisualTestContext, name: &'static str| {
                let (part, header, composer) = (cx.debug_bounds(name).unwrap(), cx.debug_bounds("chat-header").unwrap(), cx.debug_bounds("chat-composer").unwrap());
                assert!(part.left() >= header.left() && part.right() <= header.right() && part.top() >= header.top() && part.bottom() <= composer.bottom(),
                    "{name} leaves the pane at {width}: {part:?}");
            };
            click(cx, "model-trigger");
            inside(cx, "menu");
            // The second row, by its digit.
            keys(cx, "2");
            assert_eq!(bounds(cx, "menu"), None);
            assert_eq!(picked(cx).0, "sonnet");
            // Three models, then Effort.
            click(cx, "model-trigger");
            keys(cx, "down down down down right");
            assert_eq!((bounds(cx, "submenu").is_some(), bounds(cx, "menu-back").is_some()), (beside, !beside), "at {width}");
            inside(cx, if beside { "submenu" } else { "menu" });
            keys(cx, "left");
            assert_eq!((bounds(cx, "submenu"), bounds(cx, "menu-back")), (None, None));
            assert!(bounds(cx, "menu").is_some(), "Left goes back one level");
            // Default effort, Low, Medium, High.
            keys(cx, "enter home down down down enter");
            assert_eq!(bounds(cx, "menu"), None);
            assert_eq!(picked(cx), ("sonnet".to_owned(), "high".to_owned()), "at {width}");
            click(cx, "model-trigger");
            keys(cx, "down down down down right enter");
            assert_eq!(picked(cx).1, "high", "the efforts open on the one in use at {width}");
            click(cx, "model-trigger");
            keys(cx, "down enter");
            assert_eq!(picked(cx).0, "opus", "Enter picks the highlighted row at {width}");
            click(cx, "model-trigger");
            keys(cx, "down down down down right escape");
            assert!(bounds(cx, "menu").is_some(), "Escape goes back one level");
            keys(cx, "escape");
            assert_eq!(bounds(cx, "menu"), None);
            let focused = chat.update_in(cx, |chat, window, cx| chat.prompt.focus_handle(cx).is_focused(window));
            assert!(focused, "Escape gives the input its focus back");
            // The pointer: a hover opens the efforts beside the menu, a press opens them in its place.
            click(cx, "model-trigger");
            let effort = bounds(cx, "menu-Effort").unwrap().center();
            cx.simulate_mouse_move(effort, None, Modifiers::default());
            settle(cx);
            if beside {
                let over = bounds(cx, "submenu").expect("opened by hover").center();
                cx.simulate_mouse_move(over, None, Modifiers::default());
                settle(cx);
                cx.simulate_click(over, Modifiers::default());
                settle(cx);
                assert!(bounds(cx, "menu").is_none() || bounds(cx, "submenu").is_some(), "a press in the submenu is not one outside");
                if bounds(cx, "menu").is_some() { keys(cx, "escape escape"); }
            } else {
                assert_eq!(bounds(cx, "menu-back"), None, "a hover does not swap the rows under the pointer");
                click(cx, "menu-Effort");
                click(cx, "menu-back");
                assert!(bounds(cx, "menu-Effort").is_some());
                keys(cx, "escape");
            }
            assert_eq!(bounds(cx, "menu"), None);
            click(cx, "model-trigger");
            // The header's own left edge, where no button reaches.
            let edge = cx.debug_bounds("chat-header").unwrap();
            cx.simulate_click(gpui::point(edge.left() + px(2.), edge.center().y), Modifiers::default());
            settle(cx);
            assert_eq!(bounds(cx, "menu"), None, "a press outside closes it");
        }
        chat.update(cx, |chat, cx| {
            let mut state = chat.state.clone().unwrap();
            state.usage = Some(crate::brain::TokenUsage { input: 10, output: 1, cache_read: 0, cache_write: 0, window: 100, turn_total: 11 });
            chat.set_state(state, cx);
        });
        settle(cx);
        let trigger = bounds(cx, "chat-context").unwrap();
        cx.simulate_mouse_move(trigger.center(), None, Modifiers::default());
        settle(cx);
        assert!(bounds(cx, "context-card").unwrap().bottom() <= trigger.top(), "the context card opens upwards");
    }

    #[gpui::test]
    fn pane_commands_headless(cx: &mut TestAppContext) {
        if !running_alone(TEST) { return; }
        let (view, cx) = open_window(cx, "files", r#"
import { View, div } from "gpui-kit";
export default class extends View { render() { return div(); } }
"#, json!({"id":"root","type":"canvas"}));
        view.update_in(cx, |this, window, cx| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
            this.canvas_state.doc.place("t1", [0., 0.], [220., 36.]);
            assert_eq!(this.pane_new(&json!({"kind":"video","path":path}), false, window, cx).unwrap_err(), format!("canvas.pane_new: kind must be one of: file, browser, sim, phone, chat, mod:changes, mod:memory, mod:note"));
            let overlay_count = this.overlays.len();
            assert_eq!(this.run_as("canvas.pane_new", json!({"kind":"browser","place":"canvas"}), true, window, cx), json!({"pane":"p1","kind":"browser","wired":false,"url":""}));
            assert_eq!(this.run_as("canvas.pane_open", json!({"pane":"p1"}), true, window, cx), json!({"asked":"url"}));
            this.canvas_state.selected = vec!["p1".into()];
            assert_eq!(this.run_as("canvas.pane_open", Value::Null, true, window, cx), json!({"asked":"url"}));
            assert_eq!(this.overlays.len(), overlay_count);
            this.canvas_state.selected.clear();
            let active = |this: &crate::window::AppWindow, id: &str| {
                this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap().page().unwrap().clone()
            };
            assert_eq!(active(this, "p1").url, "");
            let (new, select, close) = ("canvas.browser_tab_new", "canvas.browser_tab_select", "canvas.browser_tab_close");
            // A "new tab" is a pane of its own, next to the one it was asked of.
            assert_eq!(this.run_as(new, json!({"pane":"p1"}), false, window, cx), json!({"pane":"p2","tab":"t1"}));
            assert_eq!(this.run_as(select, json!({"pane":"p2","tab":"t1"}), false, window, cx), json!({"ok":true}));
            assert_eq!(this.run_as(select, json!({"pane":"p1","tab":"missing"}), false, window, cx)["error"], "no tab missing in browser pane p1");
            assert!(this.run_as(new, json!({"pane":"p1","url":"file:///tmp/page.html"}), false, window, cx)["error"].is_string());
            assert_eq!(this.canvas_state.doc.panes.iter().filter(|p| p.is_browser()).count(), 2);
            assert_eq!(this.run_as(close, json!({"pane":"p1","tab":"t1"}), false, window, cx), json!({"ok":true}));
            assert!(!this.canvas_state.doc.panes.iter().any(|p| p.id == "p1"));
            assert_eq!(this.run_as(close, json!({"pane":"p2"}), false, window, cx), json!({"ok":true}));
            assert!(!this.canvas_state.doc.panes.iter().any(|p| p.id == "p2"));
            assert_eq!(this.run_as("canvas.pane_new", json!({"kind":"browser","url":null,"place":"canvas"}), false, window, cx)["url"], "");
            assert!(this.pane_new(&json!({"kind":"browser","url":"file:///etc"}), false, window, cx).is_err());
            // Dispatch above resyncs the canvas, which drops this test's stand-in terminal.
            this.canvas_state.doc.place("t1", [0., 0.], [220., 36.]);
            let web = this.pane_new(&json!({"kind":"browser","url":"localhost:3000","wire":"t1","place":"canvas"}), false, window, cx).unwrap();
            assert_eq!(web, json!({"pane":"p4","kind":"browser","wired":true,"url":"http://localhost:3000"}));
            assert_eq!(active(this, "p4").url, "http://localhost:3000");
            let url = "http://localhost:3000/pricing";
            assert_eq!(this.run_as("canvas.pane_open", json!({"pane":"p4","target":url,"tab":"new"}), false, window, cx), json!({"pane":"p5","url":url,"tab":"t1"}));
            assert_eq!((active(this, "p4").url.as_str(), active(this, "p5").url.as_str()), ("http://localhost:3000", url));
            assert_eq!(this.run_as(new, json!({"pane":"p4"}), false, window, cx)["pane"], "p6");
            let (tx, rx) = std::sync::mpsc::channel();
            this.held_reply = Some(tx);
            this.pane_command("canvas.pane_read", &json!({"pane":"p6"}), false, window, cx);
            assert_eq!(rx.try_recv().unwrap()["text"], canvas::envelope("p6", "browser", &[("url", "")], "New tab"));
            // Pinned: it opens in the top right corner, and nothing on the canvas moves for it.
            let rects = |this: &crate::window::AppWindow| this.canvas_state.doc.panes.iter().filter(|p| p.pinned.is_none()).map(|p| (p.id.clone(), p.rect)).collect::<Vec<_>>();
            let before = rects(this);
            let pinned = this.pane_new(&json!({"kind":"browser","url":"localhost:3000","pinned":true}), false, window, cx).unwrap();
            let id = pinned["pane"].as_str().unwrap().to_owned();
            assert_eq!(pinned["pinned"], json!(true));
            assert_eq!(rects(this), before);
            let view = this.bounds.borrow()["canopy-canvas"].size;
            let s = this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap().pinned.unwrap();
            assert_eq!((s[0] + s[2], s[1]), (f32::from(view.width) - 16., 16.), "flush with the top right margin");
            // Toggling moves it onto the canvas right where it showed, then pins it again there.
            let shown = this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap().rect;
            assert_eq!(this.pin_pane(&id, None, false, cx), Ok(false));
            let pane = this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap();
            assert_eq!((pane.pinned, &pane.rect.array()[..2]), (None, &shown.array()[..2]));
            assert_eq!(this.pin_pane(&id, None, false, cx), Ok(true));
            this.canvas_state.doc.panes.retain(|p| p.id != id);
            // Docked is the default: a panel tab that moves nothing on the canvas, until it moves back.
            let before = rects(this);
            let docked = this.pane_new(&json!({"kind":"browser","url":"localhost:3000"}), false, window, cx).unwrap();
            let did = docked["pane"].as_str().unwrap().to_owned();
            assert_eq!(docked["docked"], json!(true));
            assert!(this.canvas_state.doc.docked(&did));
            assert_eq!(this.canvas_state.file, Some(canvas::PanelTab::Pane(did.clone())));
            assert_eq!(rects(this).into_iter().filter(|(i, _)| *i != did).collect::<Vec<_>>(), before);
            assert!(this.pin_pane(&did, Some(true), false, cx).is_err());
            assert_eq!(this.run_as("canvas.pane_dock", json!({"pane":did,"docked":"false"}), false, window, cx)["error"], "canvas.pane_dock: argument docked must be true or false (or null to omit it)");
            assert!(this.canvas_state.doc.docked(&did));
            // The layout solve leaves a docked pane's saved rect alone, even under another pane.
            let rect_of = |this: &crate::window::AppWindow| this.canvas_state.doc.panes.iter().find(|p| p.id == did).unwrap().rect;
            let kept = rect_of(this);
            let other = this.canvas_state.doc.panes.iter().find(|p| p.id != did && p.pinned.is_none()).unwrap().id.clone();
            this.canvas_state.doc.panes.iter_mut().find(|p| p.id == other).unwrap().rect = kept;
            this.solve_layout_now(Some(&other), None);
            this.solve_layout_now(Some(&did), None);
            assert_eq!(rect_of(this), kept);
            this.canvas_state.doc.place("t3", [5., 5.], [220., 36.]);
            this.canvas_state.doc.place("t4", [5., 5.], [220., 36.]);
            this.canvas_state.doc.panes.iter_mut().find(|p| p.id == "t4").unwrap().color = Some(canvas::Hue::Teal);
            this.live.insert("t4".into(), json!({"program":{"agent":true}}));
            let visible_wires = this.wire_edges().len();
            assert!(this.canvas_state.doc.connect(&did, "t3"));
            assert!(this.canvas_state.doc.connect(&did, "t4"));
            assert_eq!(this.docked_tab(&did, cx).2.as_deref(), Some("tint-teal"));
            assert!(this.wire_cell(&this.canvas_state.doc, &did).is_none());
            assert_eq!(this.wire_edges().len(), visible_wires);
            this.live.remove("t4");
            this.canvas_state.doc.panes.retain(|p| p.id != "t3" && p.id != "t4");
            assert_eq!(this.pane_dock(&did, None, window, cx), Ok(false));
            assert!(!this.canvas_state.doc.docked(&did) && this.canvas_state.file.is_none());
            let draft_path = path.to_str().unwrap().to_owned();
            let draft = canvas::PanelTab::doc(draft_path.clone());
            this.canvas_state.doc.panel.tabs.push(draft.clone());
            this.canvas_state.file = Some(draft.clone());
            this.canvas_state.modes.insert((FileHost::Panel, draft_path.clone()), FileMode::Source);
            this.panel_editor(&json!({"path":draft_path,"dirty":true}), window, cx);
            let target = json!({"root":path.parent().unwrap(),"branch":"topic"});
            assert_eq!(this.run_as("files.branch_switch", target, false, window, cx)["error"],
                "Save your edits in this checkout before switching branches");
            assert_eq!(this.pane_dock(&did, Some(true), window, cx), Ok(true));
            assert!(this.canvas_state.doc.docked(&did));
            assert_eq!(this.canvas_state.file.as_ref(), Some(&draft));
            assert_eq!(this.canvas_state.file_mode(&FileHost::Panel, &draft_path), FileMode::Source);
            assert!(this.canvas_state.dirty.contains_key(&draft_path));
            assert!(this.pane_dock("t1", None, window, cx).is_err(), "a terminal does not dock");
            assert_eq!(this.run_as(close, json!({"pane":did}), false, window, cx), json!({"ok":true}));
            assert!(!this.canvas_state.doc.panes.iter().any(|p| p.id == did));
            assert_eq!(this.canvas_state.doc.panel.tabs, [draft.clone()]);
            this.close_panel_tab(&draft, window, cx);
            assert!(this.canvas_state.doc.panel.tabs.contains(&draft), "a dirty tab asks before it closes");
            let asked = this.canvas_state.dirty[&draft_path];
            // The draft was saved and edited again after the dialog opened: the old confirm is stale.
            this.panel_editor(&json!({"path":draft_path,"dirty":false}), window, cx);
            this.panel_editor(&json!({"path":draft_path,"dirty":true}), window, cx);
            this.dispatch("panel.close_tab", &json!({"path":draft_path,"confirmed":true,"generation":asked}), true, window, cx);
            assert!(this.canvas_state.doc.panel.tabs.contains(&draft) && this.canvas_state.dirty.contains_key(&draft_path));
            this.dispatch("panel.close_tab", &json!({"path":draft_path,"confirmed":true,"generation":asked + 1}), false, window, cx);
            assert!(this.canvas_state.doc.panel.tabs.contains(&draft), "an agent cannot close a file tab");
            this.canvas_state.doc.panel.file_spaces.insert(draft_path.clone(), vec![Some(canvas::SpaceId("another-space".into()))]);
            this.dispatch("panel.close_tab", &json!({"path":draft_path,"confirmed":true,"generation":asked + 1}), true, window, cx);
            assert!(this.canvas_state.doc.panel.tabs.is_empty() && this.canvas_state.file.is_none());
            assert!(this.browser_reply("p1", None, window, cx).unwrap_err().contains("canopy pane"), "a read with no caller to answer refuses");
            this.close_canvas_cell(&json!({"pane":"p3"}), window, cx);
            assert_eq!(this.pane_new(&json!({"kind":"file","path":"README.md"}), false, window, cx).unwrap_err(), "canvas.pane_new: path must be absolute");
            assert_eq!(this.pane_new(&json!({"kind":"file","path":path,"point":null}), false, window, cx).unwrap_err(), "invalid canvas point");
            assert_eq!(this.pane_new(&json!({"kind":"file","path":path,"wire":"missing"}), false, window, cx).unwrap_err(), "missing is not a terminal pane on the canvas");
            this.canvas_state.doc.place("t1", [0., 0.], [220., 36.]);
            let reply = this.pane_new(&json!({"kind":"file","path":path,"wire":"t1"}), false, window, cx).unwrap();
            let id = reply["pane"].as_str().unwrap();
            assert_eq!(reply["wired"], true);
            assert_eq!(crate::wire::neighbors(&this.canvas_state.doc.wires, "t1"), [id]);
            let refused = this.pane_new(&json!({"kind":"file","path":path,"wire":"t1"}), false, window, cx).unwrap();
            assert_eq!(refused["pane"], id);
            assert_eq!(refused["wired"], false, "connect refuses the already-existing wire");
            let read = this.pane_read(&json!({"pane":id}), cx).unwrap();
            assert_eq!(read["text"], canvas::envelope(id, "file", &[("path", reply["path"].as_str().unwrap())], &canvas::read_preview(&path).unwrap()));
            assert_eq!(this.pane_read(&json!({"pane":"missing"}), cx).unwrap_err(), "no pane missing");
            assert_eq!(this.pane_read(&json!({"pane":"t1"}), cx).unwrap_err(), "pane t1 is a terminal: read it with hc read t1");
            assert_eq!(this.pane_open(&json!({"pane":id,"target":"x"}), window, cx).unwrap_err(), format!("pane {id} (file) has no verb open"));
            this.model.add_space("other", "Fixture", path.parent().unwrap().to_str().unwrap(), crate::model::Tab::new("tb1", "", "fixture", "t99"));
            this.canvas_state.doc.room = Some("other".into());
            assert_eq!(this.pane_shot(&json!({"pane":id}), window, cx).unwrap_err(), format!("pane {id} is in another space: go there first"));
            let moved = this.pane_new(&json!({"kind":"file","path":path,"point":[10000,10000]}), false, window, cx).unwrap();
            assert_eq!(moved["pane"], id);
            assert_eq!(this.canvas_state.doc.panes.iter().find(|p| p.id == id).unwrap().space.as_deref(), Some("other"));
            assert!(this.canvas_state.doc.wires.is_empty(), "a pane moved to another space leaves its wires");
            this.bounds.borrow_mut().insert("canopy-canvas".into(), Bounds::new(point(px(0.), px(0.)), size(px(800.), px(600.))));
            assert_eq!(this.pane_shot(&json!({"pane":id}), window, cx).unwrap_err(), format!("pane {id} is off screen: bring it into view first"));
            let source = reply["path"].as_str().unwrap();
            let preview = json!({"path":source,"pane":id,"mode":"preview"});
            assert_eq!(this.run_as("file.mode", json!({"path":source,"pane":id,"mode":"source"}), false, window, cx)["ok"], true);
            this.panel_editor(&json!({"path":source,"pane":id,"dirty":true}), window, cx);
            assert!(this.run_as("file.mode", preview, false, window, cx)["error"].is_string());
            let slot = FileHost::Card { pane: id.into() }.slot(source);
            let editor = this.copies[&slot].id;
            assert!(this.copies[&slot].root.is_some());
            this.go_room(None, window, cx);
            assert!(!this.panel_mods().iter().any(|(key, _)| key == &slot));
            assert_eq!(this.copies.get(&slot).map(|copy| copy.id), Some(editor), "a hidden draft keeps its editor");
            assert!(this.run_as("canvas.close", json!({"pane":id}), false, window, cx)["error"].is_string());
            assert!(this.run_as("canvas.close", json!({"panes":[id]}), false, window, cx)["error"].is_string());
            assert!(this.run_as("panel.editor", json!({"path":source,"pane":id,"dirty":false}), false, window, cx)["error"].is_string());
            this.dispatch("space.close", &json!({"id":"other","confirmed":true}), false, window, cx);
            assert!(this.model.space("other").is_some(), "deleting a space must keep its draft");
            this.go_room(Some("other".into()), window, cx);
            this.canvas_state.selected = vec![id.into()];
            assert!(this.run_as("canvas.close_focused", json!({}), true, window, cx)["error"].is_string());
            assert_eq!(this.copies[&slot].id, editor);
            this.panel_editor(&json!({"path":source,"pane":id,"done":true}), window, cx);
            assert_eq!(this.canvas_state.file_mode(&FileHost::Card { pane: id.into() }, source), FileMode::Source);
            this.panel_editor(&json!({"path":source,"pane":id,"dirty":false}), window, cx);
            this.panel_editor(&json!({"path":source,"pane":id,"done":true}), window, cx);
            assert_eq!(this.canvas_state.file_mode(&FileHost::Card { pane: id.into() }, source), FileMode::Preview);
            this.close_canvas_cell(&json!({"pane":id}), window, cx);
            assert!(!this.canvas_state.doc.panes.iter().any(|p| p.id == id));
            assert!(this.canvas_state.doc.wires.is_empty());
            // macOS uses the browser viewer. Other platforms keep the rendered text in the file pane.
            let html = std::env::temp_dir().join(format!("canopy-mode-{}.html", std::process::id()));
            std::fs::write(&html, "<p>hi</p>").unwrap();
            let opened = this.pane_new(&json!({"kind":"file","path":html}), false, window, cx).unwrap();
            let (id, html) = (opened["pane"].as_str().unwrap().to_owned(), opened["path"].as_str().unwrap().to_owned());
            let panes = this.canvas_state.doc.panes.len();
            let kind = |this: &crate::window::AppWindow| this.canvas_state.doc.panes.iter().find(|p| p.id == id).map(|p| p.kind.clone());
            let preview = json!({"path":html,"pane":id,"mode":"preview"});
            let has_mode_action = |this: &crate::window::AppWindow| {
                let pane = this.canvas_state.doc.panes.iter().find(|pane| pane.id == id).unwrap();
                super::super::helper_bar::pane_actions(pane, None, false, None)
                    .iter().any(|action| action.command == "file.mode")
            };
            if cfg!(target_os = "macos") {
                assert!(matches!(kind(this), Some(canvas::Kind::Browser { source: Some(s), .. }) if s == html));
                assert_eq!(this.run_as("file.mode", json!({"path":html,"pane":id,"mode":"source"}), false, window, cx)["ok"], true);
                assert!(matches!(kind(this), Some(canvas::Kind::File { path, .. }) if path == html));
                assert!(has_mode_action(this));
                assert_eq!(this.run_as("file.mode", preview, false, window, cx)["ok"], true);
                assert!(matches!(kind(this), Some(canvas::Kind::Browser { source: Some(s), .. }) if s == html));
            } else {
                assert!(matches!(kind(this), Some(canvas::Kind::File { path, .. }) if path == html));
                assert!(has_mode_action(this));
                assert_eq!(this.run_as("file.mode", preview, false, window, cx)["ok"], true);
                assert!(matches!(kind(this), Some(canvas::Kind::File { path, .. }) if path == html));
            }
            assert_eq!(this.pane_new(&json!({"kind":"file","path":html}), false, window, cx).unwrap()["pane"], id.as_str());
            assert_eq!(this.canvas_state.doc.panes.len(), panes, "no pane added or left behind");
            this.close_canvas_cell(&json!({"pane":id}), window, cx);
            this.open_preview(json!({"path":html}), false, window, cx);
            if cfg!(target_os = "macos") {
                assert_eq!(this.canvas_state.file, this.html_panel_tab(&html));
                assert!(this.canvas_state.active_panel_pane().is_some());
            } else {
                assert_eq!(this.canvas_state.file_path(), Some(&html));
                // Without a browser pane, HTML previews in the panel like any previewable file.
                assert_eq!(this.canvas_state.shown_mode(&FileHost::Panel, &html), FileMode::Preview);
            }
            let _ = std::fs::remove_file(&html);
        });
    }
    const VIEWERS_TEST: &str = "window::canvas_view::pane_commands::tests::viewer_pane_commands_headless";

    #[test]
    fn viewer_pane_commands() { in_own_process(VIEWERS_TEST); }

    #[gpui::test]
    fn viewer_pane_commands_headless(cx: &mut TestAppContext) {
        if !running_alone(VIEWERS_TEST) { return; }
        let (view, cx) = open_window(cx, "viewer-panes", "", json!({"id":"root","type":"canvas"}));
        let dir = crate::mods::app_dir();
        let image = dir.join("viewer.PNG");
        let pdf = dir.join("viewer.pdf");
        let bytes = sample_pdf();
        image::RgbaImage::new(10, 6).save(&image).unwrap();
        std::fs::write(&pdf, &bytes).unwrap();
        view.update_in(cx, |this, window, cx| {
            let png = this.run_as("canvas.pane_new", json!({"kind":"file","path":image}), false, window, cx);
            assert_eq!(png["kind"], "image", "{png}");
            let read = this.pane_read(&json!({"pane":png["pane"]}), cx).unwrap();
            assert!(read["text"].as_str().unwrap().contains("kind=\"image\""));
            assert!(read["text"].as_str().unwrap().contains("size=\"10x6\""));
            // A PNG saved as .jpg still opens: the size is read from the bytes.
            let lie = dir.join("lie.jpg");
            image::RgbaImage::new(3, 2).save_with_format(&lie, image::ImageFormat::Png).unwrap();
            assert_eq!(this.run_as("canvas.pane_new", json!({"kind":"file","path":lie}), false, window, cx)["kind"], "image");

            let reply = this.run_as("canvas.pane_new", json!({"kind":"file","path":pdf}), false, window, cx);
            assert_eq!(reply["kind"], "pdf", "{reply}");
            assert_eq!(std::fs::read(&pdf).unwrap(), bytes);
            let id = reply["pane"].as_str().unwrap();
            let read = this.pane_read(&json!({"pane":id}), cx).unwrap();
            let text = read["text"].as_str().unwrap();
            assert!(text.contains("pages=\"1\""), "{text}");
            assert!(text.contains("[page 1]\nHello canvas"), "{text}");
            assert_eq!(std::fs::read(&pdf).unwrap(), bytes);
            let target = crate::comments::Target::Pdf(pdf.canonicalize().unwrap());
            let anchor = crate::comments::Anchor::PageQuote { page: 1, quote: "Hello canvas".into(), occurrence: 0 };
            this.persist_pdf_highlight(target.clone(), anchor, window, cx).unwrap();
            assert!(this.canvas_state.comment_sets[&target].comments.iter().any(|comment| comment.text.is_empty()));
            assert_eq!(std::fs::read(&pdf).unwrap(), bytes);
            // Clear removes the saved marks of the selected pane and never touches the file.
            this.canvas_state.selected = vec![id.to_owned()];
            this.pdf_command("canvas.pdf_clear", None, window, cx);
            assert!(this.canvas_state.comment_sets[&target].comments.is_empty());
            assert!(this.canvas_state.doc.panes.iter().any(|p| p.id == id && matches!(&p.kind, canvas::Kind::Pdf { highlights, .. } if highlights.is_empty())));
            assert_eq!(std::fs::read(&pdf).unwrap(), bytes);
            this.close_canvas_cell(&json!({"pane":id}), window, cx);
            assert!(this.canvas_state.pdfs.is_empty());
            assert_eq!(this.canvas_state.pdf_drops.len(), 1);
            this.release_pdf_drops(window, cx);
        });
    }

    const FILE_PREVIEWS: &str = "window::canvas_view::pane_commands::tests::preview_surfaces_headless";

    #[test]
    fn file_kinds_open_on_both_surfaces_and_pdf_selection_needs_a_gesture() { in_own_process(FILE_PREVIEWS); }

    #[gpui::test]
    fn preview_surfaces_headless(cx: &mut TestAppContext) {
        if !running_alone(FILE_PREVIEWS) { return; }
        use gpui::{Modifiers, MouseButton, point};
        use std::{io::Write, path::Path};
        let (app, cx) = open_window(cx, "preview-surfaces", "", json!({"id":"root","type":"canvas"}));
        let dir = crate::mods::app_dir();
        for (name, bytes, kind) in [
            ("notes.md", b"**Markdown**".as_slice(), "file"),
            ("plain.txt", b"plain text".as_slice(), "file"),
            ("report.jsonl", b"{}\n".as_slice(), "file"),
            ("diagram.svg", b"<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'/>".as_slice(), "file"),
            ("page.html", b"<p>Local HTML</p>".as_slice(), "file"),
            ("report.docx", b"".as_slice(), "file"),
            ("figure.png", b"".as_slice(), "image"),
            ("reference.pdf", sample_pdf().as_slice(), "pdf"),
        ] {
            let path = dir.join(name);
            match name {
                "report.docx" => {
                    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
                    zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated)).unwrap();
                    write!(zip, "<w:document xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main'><w:body><w:p><w:r><w:t>Word &amp; text</w:t></w:r></w:p></w:body></w:document>").unwrap();
                    zip.finish().unwrap();
                    assert_eq!(canvas::read_preview(&path).unwrap(), "Word & text\n");
                }
                "figure.png" => image::RgbaImage::new(3, 2).save(&path).unwrap(),
                _ => std::fs::write(&path, bytes).unwrap(),
            }
            app.update_in(cx, |this, window, cx| {
                let opened = this.run_as("canvas.pane_new", json!({"kind":"file","path":path}), false, window, cx);
                let canvas_pane = opened["pane"].as_str().expect("a canvas file pane opened").to_owned();
                let browser = name == "page.html" && cfg!(target_os = "macos");
                assert_eq!(opened["kind"], if browser { "browser" } else { kind });
                let opened = this.run_as("preview.open", json!({"path":path}), true, window, cx);
                assert!(opened["error"].is_null(), "{opened}");
                let tab = this.canvas_state.file.as_ref().unwrap();
                if matches!(kind, "pdf" | "image") || browser {
                    let id = tab.pane().expect("the dock mounts the same specialized viewer");
                    assert_ne!(id, &canvas_pane);
                    assert!(this.docked_panel(id, cx).is_some());
                } else {
                    assert_eq!(tab.file().map(|path| Path::new(path)), Some(path.canonicalize().unwrap().as_path()));
                }
                this.close_canvas_cell(&json!({"pane":canvas_pane}), window, cx);
                if name != "reference.pdf" {
                    let tab = this.canvas_state.file.clone().unwrap();
                    this.close_panel_tab(&tab, window, cx);
                }
            });
        }
        cx.run_until_parked();
        let page = cx.debug_bounds("pdf-page-0").expect("the dock displays the PDF page");
        let from = point(page.origin.x + page.size.width * 0.053, page.origin.y + page.size.height * 0.55);
        let to = point(page.origin.x + page.size.width * 0.42, from.y);
        let mods = Modifiers::default();
        cx.simulate_mouse_move(from, None, mods);
        cx.simulate_mouse_move(to, None, mods);
        assert!(cx.debug_bounds("pdf-selection-bar").is_none());
        cx.simulate_mouse_down(from, MouseButton::Left, mods);
        cx.simulate_mouse_move(to, MouseButton::Left, mods);
        assert!(cx.debug_bounds("pdf-selection-bar").is_none(), "the gesture is still in progress");
        cx.simulate_mouse_up(to, MouseButton::Left, mods);
        cx.run_until_parked();
        assert!(cx.debug_bounds("pdf-selection-bar").is_some(), "the selection has its actions");
        app.update_in(cx, |this, window, cx| {
            this.pdf_command("canvas.pdf_copy_selection", None, window, cx);
            let copy = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
            assert_eq!(copy, "Hello canvas");
        });
        cx.simulate_mouse_down(from, MouseButton::Left, mods);
        cx.simulate_mouse_up(from, MouseButton::Left, mods);
        assert!(cx.debug_bounds("pdf-selection-bar").is_none(), "clearing hides the actions");
        cx.simulate_mouse_move(to, None, mods);
        assert!(cx.debug_bounds("pdf-selection-bar").is_none(), "hover cannot restart the gesture");
        cx.simulate_mouse_down(from, MouseButton::Left, mods);
        cx.simulate_mouse_move(to, MouseButton::Left, mods);
        cx.simulate_mouse_up(to, MouseButton::Left, mods);
        app.update_in(cx, |this, window, cx| {
            this.pdf_command("canvas.pdf_highlight", None, window, cx);
            let target = crate::comments::Target::Pdf(dir.join("reference.pdf").canonicalize().unwrap());
            let comments = &this.canvas_state.comment_sets[&target].comments;
            assert!(matches!(&comments[0].anchor, crate::comments::Anchor::PageQuote { page: 1, quote, .. }
                if quote == "Hello canvas"));
        });
        assert!(cx.debug_bounds("pdf-selection-bar").is_none());
        // A file that cannot be watched is recorded and toasted once, not retried on every sync.
        app.update_in(cx, |this, window, cx| {
            let path = "/canopy-no-such-dir/gone.txt".to_owned();
            this.canvas_state.doc.panes.push(canvas::Pane { id: "unwatched".into(),
                kind: canvas::Kind::File { path: path.clone(), role: canvas::FileRole::default() },
                rect: [0., 0., 300., 200.].into(), z: 0, space: None, color: None, pinned: None });
            let toasts = |this: &crate::window::AppWindow| this.overlays.iter()
                .filter(|overlay| overlay.kind == crate::window::OverlayKind::Toast).count();
            let before = toasts(this);
            this.sync_file_watches(window, cx);
            this.sync_file_watches(window, cx);
            assert_eq!(toasts(this), before + 1, "one toast, however often the watches sync");
            assert!(this.canvas_state.file_watch_failed.contains(&path));
            assert!(!this.canvas_state.file_watches.contains_key(&path));
            this.canvas_state.doc.panes.retain(|pane| pane.id != "unwatched");
            this.sync_file_watches(window, cx);
            assert!(!this.canvas_state.file_watch_failed.contains(&path), "closing forgets the failure");
        });
    }

    fn sample_pdf() -> Vec<u8> {
        use std::fmt::Write;
        let text = "BT /F1 12 Tf 10 40 Td (Hello canvas) Tj ET\n";
        let mut pdf = "%PDF-1.4\n".to_owned();
        let mut offsets = Vec::new();
        for (i, object) in [
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".into(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
            format!("<< /Length {} >>\nstream\n{text}endstream", text.len()),
        ].iter().enumerate() {
            offsets.push(pdf.len());
            writeln!(pdf, "{} 0 obj\n{object}\nendobj", i + 1).unwrap();
        }
        let xref = pdf.len();
        let size = offsets.len() + 1;
        writeln!(pdf, "xref\n0 {size}\n0000000000 65535 f ").unwrap();
        for offset in offsets {
            writeln!(pdf, "{offset:010} 00000 n ").unwrap();
        }
        writeln!(pdf, "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF").unwrap();
        pdf.into_bytes()
    }

}
