//! What agents may do with a Simulator pane's device: the Look/Act switch, the order and pace of
//! their actions, and `canopy device`. The rules are pure (src/device.rs). The switch belongs to
//! the device, so a second pane on the same phone cannot get around it, and only a click in the
//! window changes it. See docs/site/content/simulator.md.
use super::*;
use crate::device::{self, Allowed, Control, Need, Operation, Pace, Spot, Tool};
use android::Cancel;

/// Actions one device keeps waiting before it refuses more.
const MAX_QUEUED: usize = 20;

/// One device's switch and the agents' work on it.
#[derive(Default)]
pub(in crate::window) struct Access {
    /// What the user chose; None follows the settings.
    control: Option<Control>,
    pace: Pace,
    /// Each action runs after the one before it. Dropping it answers every caller.
    queue: Option<Task<()>>,
    queued: usize,
    /// An agent was wired to it at the last look.
    wired: bool,
    /// Ends the programs agents started.
    cancel: Cancel,
}

/// A held reply that is always answered, also when the user cuts the device off meanwhile.
struct Reply(Option<Sender<Value>>);

impl Reply {
    fn send(mut self, result: Result<String, String>) {
        if let Some(tx) = self.0.take() { let _ = tx.send(result.map_or_else(|e| json!({"error": e}), |text| json!({"text": text}))); }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() { let _ = tx.send(json!({"error": "the user cut this device off. Stop using it"})); }
    }
}

/// What a command other than `canvas.sim_op` needs on the pane it names.
fn needs(command: &str) -> Option<Need> {
    Some(match command {
        "canvas.pane_read" | "canvas.pane_shot" | "canvas.sim_screenshot" | "canvas.sim_record" | "canvas.sim_annotate"
        | "canvas.sim_refresh" | "canvas.sim_pop" | "canvas.annotate_send" | "canvas.annotate_action" => Need::Look,
        "canvas.sim_home" | "canvas.sim_press" => Need::Act(Tool::Press),
        "canvas.pane_open" | "canvas.sim_device" => Need::Act(Tool::Open),
        "canvas.sim_shutdown" => Need::Act(Tool::Stop),
        _ => return None,
    })
}

impl AppWindow {
    pub(in crate::window) fn device_of(&self, pane: &str) -> Option<&str> {
        self.canvas_state.doc.panes.iter().find(|p| p.id == pane)?.sim().filter(|id| Id::parse(id) != Id::Unset)
    }

    /// Whether a pane shows a person's phone.
    pub(in crate::window) fn is_phone(&self, pane: &str) -> bool {
        self.device_of(pane).is_some_and(|id| Id::parse(id).platform() == Some(Platform::Android))
    }

    /// Whether a picture of the whole window would show a person's phone.
    pub(in crate::window) fn shows_phone(&self) -> bool { self.canvas_state.sims.iter().any(|(id, v)| v.session.is_some() && self.is_phone(id)) }

    pub(in crate::window::canvas_view) fn sim_control_of(&self, device: &str) -> Control {
        self.canvas_state.sim_access.get(device).and_then(|a| a.control).unwrap_or_else(|| match Id::parse(device).platform() {
            Some(Platform::Ios) => self.person.simulator_ios_agents.into(),
            Some(Platform::Android) => self.person.simulator_android_agents.into(),
            None => Control::Look,
        })
    }

    fn allowed(&self, platform: Platform) -> Allowed<'_> {
        let p = &self.person;
        Allowed { tools: match platform { Platform::Ios => &p.simulator_ios_tools, Platform::Android => &p.simulator_android_tools }, risky: &p.simulator_risky_tools }
    }

    /// Whether the terminal behind the request now running may do this to the pane's device. The
    /// user's own shell is only held back from a phone, which answers nobody it is not wired to, and
    /// from the tools that cannot be undone.
    pub(in crate::window) fn device_allows(&self, pane: &str, need: Need) -> Result<(), String> {
        self.allows(self.control_caller.as_deref(), self.lease_agent().is_some(), pane, need)
    }

    fn allows(&self, caller: Option<&str>, agent: bool, pane: &str, need: Need) -> Result<(), String> {
        let Some(id) = self.device_of(pane) else { return Ok(()) };
        let Some(platform) = Id::parse(id).platform() else { return Ok(()) };
        match platform {
            Platform::Ios if !agent && !matches!(need, Need::Risk(_)) => return Ok(()),
            Platform::Ios => {}
            Platform::Android => {
                let wires = crate::wire::neighbors(&self.canvas_state.doc.wires, pane);
                if !caller.is_some_and(|c| wires.iter().any(|w| w == c)) {
                    return Err(format!("{pane} shows a real phone, and only an agent the user wired to it may use it. Ask the user to draw a wire from you to {pane}"));
                }
            }
        }
        device::check(pane, self.sim_control_of(id), need, self.allowed(platform))
    }

    /// Refuses a command from the socket that the pane's switch does not allow. `None`: run it.
    pub(in crate::window) fn device_gate(&self, name: &str, args: &Value, agent: bool) -> Option<Value> {
        // Wiring is how the user hands a phone to an agent, so no agent can do it.
        if name == "wire.connect" && let Some(pane) = ["a", "b"].iter().filter_map(|k| args[*k].as_str()).find(|id| self.is_phone(id)) {
            return Some(json!({"error": format!("{pane} shows a real phone: only the user can wire an agent to it, on the canvas")}));
        }
        let need = needs(name)?;
        let pane = args["pane"].as_str().or_else(|| self.canvas_state.selected.last().map(String::as_str))?;
        self.allows(self.control_caller.as_deref(), agent, pane, need).err().map(|error| json!({"error": error}))
    }

    /// The person's click on the switch, the cut off button or Unlock.
    pub(super) fn sim_control(&mut self, pane: &str, to: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        let id = self.device_of(pane).ok_or("Choose a device first")?.to_owned();
        let killed = self.sim_control_of(&id) == Control::Killed;
        let access = self.canvas_state.sim_access.entry(id.clone()).or_default();
        match to {
            "look" if !killed => access.control = Some(Control::Look),
            "act" if !killed => access.control = Some(Control::Act),
            "kill" => self.kill_device(&id, window, cx),
            "unlock" => {
                access.control = None;
                for pane in self.panes_of(&id) { self.refresh_sim(&pane, false, window, cx); }
            }
            _ => return Err("canvas.sim_control: to is look, act, kill or unlock".into()),
        }
        cx.notify();
        Ok(json!({}))
    }

    pub(super) fn panes_of(&self, id: &str) -> Vec<String> {
        self.canvas_state.doc.panes.iter().filter(|p| p.sim() == Some(id)).map(|p| p.id.clone()).collect()
    }

    /// Cuts a device off from every agent, at once and in every pane. A phone is also
    /// disconnected; a simulator stays on for the user.
    fn kill_device(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let access = self.canvas_state.sim_access.entry(id.to_owned()).or_default();
        access.cancel.cancel();
        // The queue goes first: nothing it held may start after this line.
        *access = Access { control: Some(Control::Killed), wired: access.wired, ..Access::default() };
        if Id::parse(id).platform() == Some(Platform::Android) { self.kill_phone(id, window, cx); }
    }

    /// Puts the switch back where the settings start it, when a phone left or lost its last agent.
    pub(super) fn reset_access(&mut self, id: &str) {
        if self.sim_control_of(id) != Control::Killed && let Some(access) = self.canvas_state.sim_access.get_mut(id) { access.control = None; }
    }

    /// After the canvas changed: a phone whose last agent was unwired, or whose last pane closed,
    /// is handed back.
    pub(in crate::window::canvas_view) fn sync_access(&mut self) {
        let phones: HashSet<String> = self.canvas_state.doc.panes.iter().filter(|p| self.is_phone(&p.id)).filter_map(|p| p.sim().map(str::to_owned))
            .chain(self.canvas_state.sim_access.keys().filter(|id| Id::parse(id).platform() == Some(Platform::Android)).cloned()).collect();
        for id in phones {
            let panes = self.panes_of(&id);
            let wired = panes.iter().any(|p| !crate::wire::neighbors(&self.canvas_state.doc.wires, p).is_empty());
            let access = self.canvas_state.sim_access.entry(id.clone()).or_default();
            if std::mem::replace(&mut access.wired, wired) && !wired || panes.is_empty() { self.reset_access(&id); }
        }
    }

    pub(super) fn user_touched(&mut self, pane: &str) {
        let Some(id) = self.device_of(pane).map(str::to_owned) else { return };
        if let Some(access) = self.canvas_state.sim_access.get_mut(&id) { access.pace.user_touched(Instant::now()); }
    }

    /// The pane a device command means: the one it names, or the caller's only wired one.
    fn device_pane(&self, a: &Value) -> Result<String, String> {
        if let Some(pane) = a["pane"].as_str() {
            return if self.canvas_state.doc.panes.iter().any(|p| p.id == pane && p.sim().is_some()) { Ok(pane.to_owned()) } else { Err(format!("{pane} is not a Simulator pane: canopy device list shows them")) };
        }
        let caller = self.control_caller.as_deref().ok_or("name the pane with --pane")?;
        let wires = crate::wire::neighbors(&self.canvas_state.doc.wires, caller);
        let panes: Vec<&str> = self.canvas_state.doc.panes.iter().filter(|p| p.sim().is_some() && wires.contains(&p.id)).map(|p| p.id.as_str()).collect();
        match panes.as_slice() {
            [pane] => Ok((*pane).to_owned()),
            [] => Err("no device is wired to you. Open a simulator with canopy pane new sim booted, or ask the user to open a Simulator pane, choose their phone and wire it to you".into()),
            many => Err(format!("several devices are wired to you ({}): choose one with --pane", many.join(", "))),
        }
    }

    /// `canvas.sim_op`: one typed operation from an agent, run in its turn.
    pub(super) fn sim_op(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let parsed = serde_json::from_value::<Operation>(a["operation"].clone()).map_err(|e| format!("canvas.sim_op: {e}"));
        let (pane, op) = match self.device_pane(a).and_then(|pane| { let op = parsed?; op.validate()?; Ok((pane, op)) }) { Ok(found) => found, Err(e) => return self.fail(e) };
        self.run_operation(&pane, op, window, cx);
    }

    pub(in crate::window::canvas_view) fn run_operation(&mut self, pane: &str, op: Operation, window: &mut Window, cx: &mut Context<Self>) {
        let need = op.need();
        let (caller, agent) = (self.control_caller.clone(), self.lease_agent().is_some());
        let Some(id) = self.device_of(pane).map(str::to_owned) else { return self.fail(format!("{pane} has no device yet: ask the user to choose one in it")) };
        if let Err(e) = self.allows(caller.as_deref(), agent, pane, need) { return self.fail(e); }
        if need != Need::Look && let Some(refused) = self.lease_gate("canvas.sim_input", &json!({"pane": pane}), window, cx) {
            self.reply = Some(refused);
            return;
        }
        let rate = self.person.simulator_actions_per_second;
        let access = self.canvas_state.sim_access.entry(id.clone()).or_default();
        if access.queued >= MAX_QUEUED { return self.fail(format!("{MAX_QUEUED} actions are already waiting on {pane}: wait for them, then look at the screen")); }
        let Some(tx) = self.held_reply.take() else { return self.fail("canvas.sim_op answers only canopy device (an agent or script)") };
        let (reply, before, pane) = (Reply(Some(tx)), access.queue.take(), pane.to_owned());
        access.queued += 1;
        access.queue = Some(cx.spawn_in(window, async move |this, cx| {
            if let Some(before) = before { before.await; }
            if need != Need::Look {
                loop {
                    let wait = this.update(cx, |this, _| {
                        let pace = &mut this.canvas_state.sim_access.entry(id.clone()).or_default().pace;
                        let (now, wait) = (Instant::now(), pace.wait(Instant::now()));
                        if wait.is_zero() { pace.acted(now, rate); }
                        wait
                    });
                    match wait { Ok(wait) if wait.is_zero() => break, Ok(wait) => cx.background_executor().timer(wait).await, Err(_) => return }
                }
            }
            // The pane, its wires or its switch may have changed while this waited.
            let still = this.update(cx, |this, _| {
                if this.device_of(&pane) != Some(id.as_str()) { return Err(format!("{pane} shows another device now")); }
                this.allows(caller.as_deref(), agent, &pane, need)
            });
            let result = match still { Ok(Ok(())) => perform(&this, (caller.as_deref(), agent), &pane, &id, op, cx).await, Ok(Err(e)) => Err(e), Err(_) => return };
            let _ = this.update(cx, |this, _| if let Some(access) = this.canvas_state.sim_access.get_mut(&id) { access.queued = access.queued.saturating_sub(1); });
            reply.send(result);
        }));
    }

    /// `canvas.sim_devices`: every simulator and phone, where it is shown and what agents may do,
    /// and the tools of the caller's device.
    pub(super) fn sim_devices(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.device_pane(a).ok();
        let tools = pane.as_deref().and_then(|p| Some((p, Id::parse(self.device_of(p)?).platform()?))).map(|(pane, platform)| {
            let allowed = self.allowed(platform);
            let status = |name: String, need| json!({"name": name, "refused": self.device_allows(pane, need).err()});
            let mut tools = vec![status("look".into(), Need::Look)];
            tools.extend(device::TOOLS.iter().map(|t| status(device::name(t), Need::Act(*t))));
            tools.extend(allowed.risky.iter().filter(|r| platform == Platform::Android || **r == device::Risky::Uninstall).map(|r| status(device::name(r), Need::Risk(*r))));
            json!({"pane": pane, "platform": platform, "tools": tools})
        });
        let shown: Vec<(String, String, Control)> = self.canvas_state.doc.panes.iter()
            .filter_map(|p| { let id = self.device_of(&p.id)?; Some((id.to_owned(), p.id.clone(), self.sim_control_of(id))) }).collect();
        let Some(tx) = self.held_reply.take() else { return self.fail("canvas.sim_devices answers only canopy device list (an agent or script)") };
        let person = self.person.clone();
        cx.spawn_in(window, async move |_, cx| {
            let reply = cx.background_executor().spawn(async move {
                let mut errors = vec![];
                let mut devices = vec![];
                if sim::available() {
                    match sim::devices() {
                        Ok(found) => devices.extend(found.iter().map(|d| { let mut v = json!(sim::Listing::from(d)); v["kind"] = json!("simulator"); v })),
                        Err(e) => errors.push(e),
                    }
                }
                if let Ok(adb) = android::Tools::adb(&person) {
                    match android::phones(&adb, &Cancel::default()) {
                        Ok(found) => devices.extend(found.iter().map(|p| json!({"udid": Id::android(&p.serial), "name": p.name, "runtime": "Android", "state": p.state, "kind": "phone", "link": p.link}))),
                        Err(e) => errors.push(e),
                    }
                }
                for device in &mut devices {
                    if let Some((_, pane, control)) = shown.iter().find(|s| device["udid"] == s.0) {
                        device["pane"] = json!(pane);
                        device["agents"] = json!(control);
                    }
                }
                if devices.is_empty() && let Some(error) = errors.pop() { return json!({"error": error}); }
                json!({"devices": devices, "yours": tools})
            }).await;
            let _ = tx.send(reply);
        }).detach();
    }

    /// The switch and the cut off button, as a Simulator pane's header and its tab show them.
    pub(in crate::window::canvas_view) fn sim_switch(&self, pane: &canvas::Pane, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.device_of(&pane.id)?;
        let control = self.sim_control_of(id);
        let click = |to: &'static str| {
            let pane = pane.id.clone();
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.run("canvas.sim_control", json!({"pane": pane, "to": to}), window, cx);
            })
        };
        let row = div().flex().flex_none().items_center().text_size(wpx(12.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let choice = |label: &'static str, tip: &'static str, on: bool, to: &'static str| div()
            .id(SharedString::from(format!("sim-{}-{to}", pane.id))).debug_selector(move || format!("sim-{to}"))
            .role(gpui::Role::Button).aria_label(tip).aria_selected(on)
            .px(wpx(5.)).h(wpx(20.)).flex().items_center().rounded(wpx(5.)).cursor_pointer()
            .text_color(c(if on { "foreground" } else { "muted-foreground" })).when(on, |d| d.bg(c("hover")))
            .hover(|d| d.text_color(c("foreground"))).child(label)
            .tooltip(strip_tooltip(tip.into(), None)).on_click(click(to));
        if control == Control::Killed {
            return Some(row.gap(wpx(6.)).child(div().text_color(c("muted-foreground")).child("Cut off")).child(choice("Unlock", "Let agents see it again", true, "unlock")).into_any_element());
        }
        let group = format!("sim-{}-kill", pane.id);
        let tip = if self.is_phone(&pane.id) { "Cut off: stop agents and disconnect the phone" } else { "Cut off: stop agents using this simulator" };
        Some(row
            .child(div().flex().p(wpx(1.)).rounded(wpx(6.)).bg(c("foreground").opacity(0.05))
                .child(choice("Look", "Agents can see this device", control == Control::Look, "look"))
                .child(choice("Act", "Agents can use this device", control == Control::Act, "act")))
            .child(pane_action(SharedString::from(group.clone()), group, "icons/unplug.svg", tip, false, cx)
                .debug_selector(|| "sim-kill".into()).tooltip(strip_tooltip(tip.into(), None)).on_click(click("kill")))
            .into_any_element())
    }
}

/// Runs an operation whose turn has come, and says what happened.
async fn perform(this: &WeakEntity<AppWindow>, (caller, agent): (Option<&str>, bool), pane: &str, id: &str, op: Operation, cx: &mut AsyncWindowContext) -> Result<String, String> {
    let gone = |_| "the pane closed".to_owned();
    let (session, cancel) = this.update(cx, |this, _| (
        this.canvas_state.sims.get(pane).and_then(|v| v.session.clone()),
        this.canvas_state.sim_access.entry(id.to_owned()).or_default().cancel.clone(),
    )).map_err(gone)?;
    let phone = Id::parse(id).platform() == Some(Platform::Android);
    if phone && session.is_none() { return Err(format!("the phone in {pane} is not connected: ask the user to reconnect it")); }
    if !matches!(op, Operation::See {} | Operation::Tap { .. } | Operation::Swipe { .. } | Operation::Type { .. } | Operation::Press { .. }) {
        let udid = id.to_owned();
        return cx.background_executor().spawn(async move {
            match session { Some(session) => session.run(&op), None => sim::run(&udid, &op, &cancel) }
        }).await;
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = op; Err("the live screen needs macOS for now".into()) }
    #[cfg(target_os = "macos")]
    {
        let screen = this.update(cx, |this, _| this.canvas_state.sims.get(pane).and_then(|v| v.live.clone())).map_err(gone)?
            .ok_or_else(|| format!("the simulator in {pane} is not booted: canopy pane open {pane} <udid>"))?;
        screen.update(cx, |s, cx| s.hold_for_agent(cx));
        let started = Instant::now();
        loop {
            let (ready, failed) = screen.read_with(cx, |s, _| (s.input_ready(), if let Live::Failed(e) = &s.live { Some(e.clone()) } else { None }));
            if ready { break; }
            if let Some(error) = failed { return Err(format!("the screen is not live: {error}")); }
            if started.elapsed() > Duration::from_secs(20) { return Err("the screen did not come up in time. Try again in a moment".into()); }
            cx.background_executor().timer(Duration::from_millis(100)).await;
        }
        let read = |cx: &AsyncWindowContext| {
            let session = session.clone();
            cx.background_executor().spawn(async move { session.map(|s| s.elements()) })
        };
        if matches!(op, Operation::See {}) {
            let elements = read(cx).await;
            let path = std::env::temp_dir().join("canopy").join(format!("sim-{pane}-now.png"));
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            return screen.read_with(cx, |s, _| {
                if !s.save_now(&path) { return Err("the screen could not be saved".to_owned()); }
                let [w, h] = s.points().unwrap_or_default();
                let text = match elements {
                    None => "Look at the screenshot: a simulator does not list what is on its screen.".to_owned(),
                    Some(Ok(all)) if all.is_empty() => "Nothing on this screen has a name. Look at the screenshot.".to_owned(),
                    Some(Ok(all)) => all.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n"),
                    Some(Err(e)) => e,
                };
                let (points, shot) = (format!("{w}x{h}"), path.to_string_lossy().into_owned());
                Ok(canvas::envelope(pane, "sim", &[("device", &s.device.name), ("runtime", &s.device.runtime), ("points", &points), ("screenshot", &shot)], &text))
            });
        }
        let at = match &op {
            Operation::Tap { at } => {
                let elements = match at { Spot::Text { .. } => read(cx).await, Spot::At { .. } => None };
                Some(android::locate(at, || elements.unwrap_or_else(|| Err("a simulator does not list what is on its screen: tap a point from the screenshot".into())))?)
            }
            _ => None,
        };
        // Getting here took a moment, in which the user may have switched back to Look.
        this.update(cx, |this, _| this.allows(caller, agent, pane, op.need())).map_err(gone)??;
        let (steps, takes, done) = screen.read_with(cx, |s, _| live_steps(&op, at, s.points(), phone, &s.buttons()))?;
        screen.update(cx, |s, _| s.run_steps(steps));
        cx.background_executor().timer(takes).await;
        Ok(done)
    }
}

/// An operation as input steps, how long they take, and what to tell the agent. Points are
/// checked against the screen.
#[cfg(target_os = "macos")]
pub(super) fn live_steps(op: &Operation, at: Option<[f64; 2]>, points: Option<[f32; 2]>, phone: bool, buttons: &[&str]) -> Result<(Vec<AgentStep>, Duration, String), String> {
    use crate::sim_live::Input;
    let [w, h] = points.ok_or("the screen size is not known yet; try again in a moment")?;
    let on_screen = |x: f64, y: f64| -> Result<[f64; 2], String> {
        if !(0.0..=w as f64).contains(&x) || !(0.0..=h as f64).contains(&y) { return Err(format!("({x}, {y}) is outside the {w}x{h} point screen")); }
        Ok([x / w as f64, y / h as f64])
    };
    let gesture = |ms, from, to, line: String| Ok((vec![AgentStep::Input(Input::Gesture { ms, from, to }), AgentStep::Note(line.clone())], Duration::from_millis(ms), line));
    match op {
        Operation::Tap { .. } => {
            let [x, y] = at.ok_or("nothing to tap")?;
            let p = on_screen(x, y)?;
            gesture(60, p, p, format!("tapped ({x}, {y})"))
        }
        Operation::Swipe { x1, y1, x2, y2, ms } => gesture(*ms, on_screen(*x1, *y1)?, on_screen(*x2, *y2)?, format!("swiped from ({x1}, {y1}) to ({x2}, {y2}) in {ms} ms")),
        Operation::Type { text } => {
            let skipped = if phone { 0 } else { crate::sim_live::type_text(text).1 };
            if skipped > 0 { return Err(format!("{skipped} characters can't be typed on a US hardware keyboard; paste them instead")); }
            Ok((vec![AgentStep::Type(text.clone())], Duration::from_millis(100), "typed it".into()))
        }
        Operation::Press { button } => {
            if !buttons.contains(&button.as_str()) { return Err(format!("unknown button {button:?}; use one of: {}", buttons.join(", "))); }
            Ok((vec![AgentStep::Press(button.clone())], Duration::from_millis(100), format!("pressed {button}")))
        }
        _ => Err("this does not touch the screen".into()),
    }
}

/// `canopy pane tap|swipe|type|press`'s flat arguments as an operation.
pub(super) fn flat_operation(a: &Value) -> Result<Operation, String> {
    let mut op = a.clone();
    if let Some(op) = op.as_object_mut() {
        op.remove("pane");
        if a["action"] == "tap" {
            op.remove("x");
            op.remove("y");
            op.insert("at".into(), json!({"x": a["x"], "y": a["y"]}));
        }
    }
    let op: Operation = serde_json::from_value(op).map_err(|e| format!("canvas.sim_input: {e}"))?;
    op.validate()?;
    Ok(op)
}
