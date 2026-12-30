//! The live device inside a sim pane (macOS): Xcode's bezel and hardware buttons around the
//! simulator's framebuffer, drawn with gpui's `surface()` straight from its IOSurface, plus
//! touch, keys, screenshots and recordings. It is its own entity so a frame redraws
//! only this view, and so a pop-out window can show it. src/sim_live.rs runs the helper.
//! See docs/site/content/simulator.md.
use super::*;
use crate::sim::Device;
use crate::sim_live::{self, Event, Input, Phase};
use core_video::pixel_buffer::CVPixelBuffer;
use std::collections::VecDeque;

/// Space around the bezel inside the pane, in world px.
pub(super) const MARGIN: f32 = 12.;
/// How long a hidden pane's helper keeps running before it stops.
const LINGER: Duration = Duration::from_secs(5);
/// Activity lines kept for `canopy pane read`.
const LOG: usize = 12;

/// What the screen tells its pane.
pub(super) enum SimEvent {
    Toast(String),
    /// A toast that runs a command when clicked.
    Saved { title: String, path: PathBuf },
    /// The header or device bar changed.
    Changed,
    /// Live failed with this reason: look the device up again. A booted one shows screenshots
    /// and the reason as a toast; a device shut down meanwhile (in Xcode) shows its picker state.
    Fallback(String),
    /// Escape returns keyboard input to the canvas, including from a pop-out.
    FocusCanvas,
}

/// The live state.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Live {
    Off,
    Starting,
    /// Frames arrive; `input` once touch and keys reach the guest.
    On { input: bool },
    Failed(String),
}

/// Who made an activity line, for agents reading the pane.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum By { You, Agent }

pub(super) struct Recording {
    child: std::process::Child,
    /// Closing it (stop, quit or crash) makes the wrapper SIGINT simctl, which saves the movie.
    stdin: Option<std::process::ChildStdin>,
    pub path: PathBuf,
    pub started: Instant,
    _tick: Task<()>,
}

/// The parent's body room in screen px and its pane zoom for this frame.
/// A popped-out window measures its own bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DeviceRoom {
    pub room: [f32; 2],
    pub zoom: f32,
}

pub(super) struct SimScreen {
    pub pane: String,
    pub device: Device,
    pub info: Option<sim_live::DeviceInfo>,
    /// The latest simctl screenshot: the resting and fallback picture.
    shot: Option<Arc<RenderImage>>,
    surface: Option<CVPixelBuffer>,
    helper: Option<sim_live::Helper>,
    pub android: Option<crate::android::Session>,
    stream: Option<crate::android::stream::Stream>,
    retried: bool,
    pub live: Live,
    /// Shown on the canvas or in a pop-out window: only then does a helper run.
    pub shown: bool,
    /// An agent's input keeps the helper running until then, shown or not.
    agent_until: Option<Instant>,
    bounds: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    room: Option<DeviceRoom>,
    touching: bool,
    scrolling: Option<[f64; 2]>,
    focus: FocusHandle,
    pub log: VecDeque<String>,
    typed: Option<(Instant, String)>,
    pub recording: Option<Recording>,
    pub popped: bool,
    /// The running helper's events; dropping it drops a stopped helper's late events.
    _pump: Option<Task<()>>,
    /// Agent input, each call after the one before it.
    _agent: Option<Task<()>>,
    /// Stops a helper an agent started, once agents go quiet.
    _agent_idle: Option<Task<()>>,
    /// Stops a helper whose pane left view, unless it comes back first.
    _linger: Option<Task<()>>,
    _tasks: Vec<Task<()>>,
}

impl EventEmitter<SimEvent> for SimScreen {}

impl SimScreen {
    /// What a touch does first: keys go to the device.
    pub(super) fn take_keyboard(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    pub fn new(pane: String, device: Device, cx: &mut Context<Self>) -> Self {
        let device_type = device.device_type.clone();
        // shortcut: the bezel's corner fill takes the theme's canvas color now; a theme switch keeps the old fill until the pane reopens.
        let bg = Rgba::from(c("canvas"));
        let fill = ((bg.r * 255.).round() as u32) << 16 | ((bg.g * 255.).round() as u32) << 8 | (bg.b * 255.).round() as u32;
        let info = cx.spawn(async move |this, cx| {
            if device_type == "android" { return; }
            let info = cx.background_executor().spawn(async move { sim_live::device_info(&device_type, 3., fill) }).await;
            let _ = this.update(cx, |this, cx| { this.info = info; cx.emit(SimEvent::Changed); cx.notify(); });
        });
        Self {
            pane, device, info: None, shot: None, surface: None, helper: None, android: None, stream: None, retried: false, live: Live::Off, shown: false, agent_until: None,
            bounds: Rc::default(), room: None, touching: false, scrolling: None, focus: cx.focus_handle(), log: VecDeque::new(), typed: None,
            recording: None, popped: false, _pump: None, _agent: None, _agent_idle: None, _linger: None, _tasks: vec![info],
        }
    }

    /// The pane's latest screenshot; the pane frees its texture.
    pub fn set_shot(&mut self, shot: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        self.shot = shot;
        cx.notify();
    }

    /// Starts or stops the helper to match `shown` (and recent agent input). A failed helper
    /// stays down until `retry`. A helper that is no longer wanted lingers for `LINGER`, so
    /// panning a pane out of view and back does not restart it.
    pub fn sync(&mut self, cx: &mut Context<Self>) {
        let want = self.wanted();
        match (&self.live, want) {
            (Live::Off, true) => self.start(cx),
            (Live::Starting | Live::On { .. }, false) => {
                if self._linger.is_none() {
                    self._linger = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(LINGER).await;
                        let _ = this.update(cx, |this, cx| {
                            this._linger = None;
                            if !this.wanted() && !matches!(this.live, Live::Off | Live::Failed(_)) { this.stop(cx); }
                        });
                    }));
                }
                return;
            }
            _ => {}
        }
        self._linger = None;
    }

    fn wanted(&self) -> bool {
        (self.shown || self.agent_until.is_some_and(|t| t > Instant::now())) && self.device.booted
    }

    /// Tries live again after a failure.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if matches!(self.live, Live::Failed(_)) { self.live = Live::Off; }
        self.sync(cx);
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = &self.android {
            let (tx, rx) = async_channel::bounded(1);
            self.stream = Some(crate::android::stream::Stream::start(session.clone(), tx));
            self.live = Live::Starting;
            self._pump = Some(cx.spawn(async move |this, cx| {
                while let Ok(event) = rx.recv().await {
                    if this.update(cx, |this, cx| this.event(event, cx)).is_err() { break; }
                }
            }));
            return;
        }
        let (tx, rx) = async_channel::unbounded();
        match sim_live::Helper::start(&self.device.udid, tx) {
            Ok(helper) => {
                let frame = helper.frame.clone();
                self.helper = Some(helper);
                self.live = Live::Starting;
                self._pump = Some(cx.spawn(async move |this, cx| {
                    while let Ok(event) = rx.recv().await {
                        if let Event::Frame = event {
                            frame.store(false, std::sync::atomic::Ordering::Release);
                        }
                        if this.update(cx, |this, cx| this.event(event, cx)).is_err() { break; }
                    }
                }));
            }
            Err(error) => self.fail(error, cx),
        }
        cx.emit(SimEvent::Changed);
    }

    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        // Dropping the helper closes its stdin and it exits; its last events go nowhere.
        self.stream = None;
        self.helper = None;
        self._pump = None;
        self.live = Live::Off;
        self.touching = false;
        cx.emit(SimEvent::Changed);
        cx.notify();
    }

    fn fail(&mut self, error: String, cx: &mut Context<Self>) {
        self.stream = None;
        self.helper = None;
        self._pump = None;
        self.surface = None;
        if !self.retried && self.wanted() && self.android.as_ref().is_some_and(|s| s.setup.reconnect) {
            self.retried = true;
            self.start(cx);
            return;
        }
        self.live = Live::Failed(error.clone());
        cx.emit(SimEvent::Fallback(error));
        cx.emit(SimEvent::Changed);
        cx.notify();
    }

    fn event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            // A frame nobody sees (a lingering helper) redraws nothing.
            Event::Frame => if self.shown { cx.notify() },
            Event::Surface(surface) => {
                self.surface = Some(surface.take());
                if self.android.is_some() {
                    let buffer = self.surface.as_ref().unwrap();
                    let points = [buffer.get_width() as f32, buffer.get_height() as f32];
                    if self.info.as_ref().is_none_or(|i| i.points != points) || self.live == Live::Starting {
                        self.info = Some(sim_live::DeviceInfo { points, scale: 1., chrome: None });
                        self.live = Live::On { input: true };
                        cx.emit(SimEvent::Changed);
                    }
                }
                if self.live == Live::Starting { self.live = Live::On { input: false }; cx.emit(SimEvent::Changed); }
                cx.notify();
            }
            Event::Input => {
                self.live = Live::On { input: true };
                cx.emit(SimEvent::Changed);
            }
            Event::Warn(text) => cx.emit(SimEvent::Toast(text)),
            Event::Exit(reason) => self.fail(reason.unwrap_or_else(|| "the helper stopped".into()), cx),
        }
    }

    fn input_ready(&self) -> bool { self.live == Live::On { input: true } }

    fn send(&mut self, input: Input) {
        if let (Some(stream), Some(info)) = (&self.stream, &self.info) {
            stream.send(input, info.points.map(|v| v as u16));
        }
        if let Some(helper) = &mut self.helper { helper.send(input); }
    }

    /// Adds an activity line for `canopy pane read`.
    pub fn note(&mut self, by: By, what: String) {
        self.flush_typing();
        let who = match by { By::You => "you", By::Agent => "agent" };
        self.log.push_back(format!("{} {who} {what}", clock()));
        while self.log.len() > LOG { self.log.pop_front(); }
    }

    /// A run of typing becomes one line once the person pauses or does something else.
    fn flush_typing(&mut self) {
        if let Some((_, text)) = self.typed.take() {
            self.log.push_back(format!("{} you typed {text:?}", clock()));
            while self.log.len() > LOG { self.log.pop_front(); }
        }
    }

    fn typed(&mut self, text: &str) {
        if self.android.is_some() { return; }
        match &mut self.typed {
            Some((at, run)) if at.elapsed() < Duration::from_secs(5) => { run.push_str(text); *at = Instant::now(); }
            _ => { self.flush_typing(); self.typed = Some((Instant::now(), text.to_owned())); }
        }
    }

    /// The screen's size in points (portrait), once known.
    pub fn points(&self) -> Option<[f32; 2]> {
        self.info.as_ref().map(|i| i.points).or_else(|| self.surface.as_ref().map(|s| [s.get_width() as f32 / 3., s.get_height() as f32 / 3.]))
    }

    /// The current live frame's pixel dimensions divided by the device scale.
    pub(super) fn live_points(&self) -> Option<[f32; 2]> {
        let surface = self.surface.as_ref()?;
        let scale = self.info.as_ref()?.scale;
        if !matches!(self.live, Live::On { .. }) || !scale.is_finite() || scale <= 0. { return None; }
        Some([surface.get_width() as f32 / scale, surface.get_height() as f32 / scale])
    }

    pub(super) fn outer_points(&self, points: [f32; 2]) -> [f32; 2] {
        sim_live::outer_size(points, self.info.as_ref().and_then(|i| i.chrome.as_ref()))
    }

    pub(super) fn set_room(&mut self, room: Option<DeviceRoom>) -> bool {
        if self.room == room { return false; }
        self.room = room;
        true
    }

    pub(super) fn zoom(&self) -> f32 { self.room.map_or(1., |r| r.zoom) }

    fn drawing_room(&self) -> Option<[f32; 2]> {
        self.room.map(|r| r.room).or_else(|| {
            self.bounds.get().map(|b| [f32::from(b.size.width), f32::from(b.size.height)])
        })
    }

    pub(super) fn fit(&self, room: [f32; 2]) -> Option<sim_live::Fit> {
        self.fit_at(room, self.zoom())
    }

    pub(super) fn fit_at(&self, room: [f32; 2], zoom: f32) -> Option<sim_live::Fit> {
        let points = self.points()?;
        Some(sim_live::fit(room, points, self.info.as_ref().and_then(|i| i.chrome.as_ref()), MARGIN * zoom))
    }

    /// The scale the device is drawn at now, in pixels per point.
    pub fn scale(&self) -> Option<f32> {
        Some(self.fit(self.drawing_room()?)?.scale)
    }

    /// The device's screen in window pixels. The guest keeps its own point dimensions.
    fn screen_bounds(&self) -> Option<Bounds<Pixels>> {
        let bounds = self.bounds.get()?;
        let room = self.drawing_room()?;
        let [x, y, w, h] = self.fit(room)?.screen;
        let sx = bounds.size.width / room[0].max(1.);
        let sy = bounds.size.height / room[1].max(1.);
        Some(Bounds::new(bounds.origin + point(sx * x, sy * y), size(sx * w, sy * h)))
    }

    /// A window position as 0..1 of the screen, or None outside it.
    fn to_screen(&self, at: Point<Pixels>) -> Option<[f64; 2]> {
        let bounds = self.screen_bounds()?;
        bounds.contains(&at).then(|| normalized_screen(bounds, at))
    }

    /// Like `to_screen`, clamped to the screen's edge for a drag that leaves it.
    fn to_screen_clamped(&self, at: Point<Pixels>) -> Option<[f64; 2]> {
        Some(normalized_screen(self.screen_bounds()?, at))
    }

    fn points_of(&self, at: [f64; 2]) -> String {
        let [w, h] = self.points().unwrap_or([0., 0.]);
        format!("({}, {})", (at[0] * w as f64).round(), (at[1] * h as f64).round())
    }

    // ---- Pointer and keys ----

    fn touch_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.focus.focus(window, cx);
        let Some(at) = self.to_screen(e.position) else { return };
        if !self.input_ready() { return self.retry(cx); }
        self.touching = true;
        self.send(Input::Touch { phase: Phase::Start, x: at[0], y: at[1] });
        let what = format!("tapped {}", self.points_of(at));
        self.note(By::You, what);
    }

    fn touch_move(&mut self, e: &MouseMoveEvent) {
        if !self.touching || e.pressed_button != Some(MouseButton::Left) { return; }
        if let Some(at) = self.to_screen_clamped(e.position) { self.send(Input::Touch { phase: Phase::Move, x: at[0], y: at[1] }); }
    }

    pub(super) fn touch_up(&mut self, at: Point<Pixels>) {
        if !self.touching { return; }
        self.touching = false;
        if let Some(to) = self.to_screen_clamped(at) {
            self.send(Input::Touch { phase: Phase::End, x: to[0], y: to[1] });
            // A tap that moved is a swipe: say where it ended.
            let end = self.points_of(to);
            if let Some(line) = self.log.back_mut().filter(|l| l.contains(" you tapped ")) {
                if !line.ends_with(&end) { *line = format!("{} to {end}", line.replacen(" tapped ", " swiped from ", 1)); }
            }
        }
    }

    /// Two-finger scrolling on a trackpad drags the screen, as a finger would.
    fn scroll(&mut self, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        // A screen that takes no touch leaves the wheel to the canvas, which pans.
        if !self.input_ready() { return; }
        cx.stop_propagation();
        let ScrollDelta::Pixels(delta) = e.delta else { return };
        let Some(bounds) = self.screen_bounds() else { return };
        let (w, h) = (f32::from(bounds.size.width).max(1.), f32::from(bounds.size.height).max(1.));
        match (e.touch_phase, self.scrolling) {
            // Momentum after the fingers lift arrives as Moved with no start: not a touch.
            (TouchPhase::Started, _) => {
                let Some(at) = self.to_screen(e.position) else { return };
                self.scrolling = Some(at);
                self.send(Input::Touch { phase: Phase::Start, x: at[0], y: at[1] });
                let what = format!("scrolled at {}", self.points_of(at));
                self.note(By::You, what);
            }
            (TouchPhase::Moved, Some([x, y])) => {
                let at = [(x + f64::from(f32::from(delta.x) / w)).clamp(0., 1.), (y + f64::from(f32::from(delta.y) / h)).clamp(0., 1.)];
                self.scrolling = Some(at);
                self.send(Input::Touch { phase: Phase::Move, x: at[0], y: at[1] });
            }
            (TouchPhase::Ended, Some([x, y])) => {
                self.scrolling = None;
                self.send(Input::Touch { phase: Phase::End, x, y });
            }
            _ => {}
        }
    }

    fn key_down(&mut self, e: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "escape" && !k.modifiers.modified() {
            cx.emit(SimEvent::FocusCanvas);
            return cx.stop_propagation();
        }
        if !self.input_ready() { return; }
        // Command shortcuts stay the app's, except paste (typed in) and Simulator's Home.
        if k.modifiers.platform {
            if k.key == "v" && !k.modifiers.shift {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) { self.type_text(&text, By::You); }
                return cx.stop_propagation();
            }
            if k.key == "h" && k.modifiers.shift { self.press("home", By::You); return cx.stop_propagation(); }
            return;
        }
        let key = (k.key_char.as_deref().and_then(|c| c.chars().next().filter(|_| c.chars().count() == 1)).and_then(sim_live::char_usage))
            .or_else(|| sim_live::named_key_usage(&k.key).map(|u| (u, false)));
        let Some((usage, shift)) = key else { return };
        let held: Vec<u32> = sim_live::MODIFIERS.iter().filter(|(name, _)| match *name {
            "shift" => shift || k.modifiers.shift, "control" => k.modifiers.control, "alt" => k.modifiers.alt, _ => false,
        }).map(|(_, u)| *u).collect();
        for &m in &held { self.send(Input::Key { usage: m, down: true }); }
        self.send(Input::Key { usage, down: true });
        self.send(Input::Key { usage, down: false });
        for &m in held.iter().rev() { self.send(Input::Key { usage: m, down: false }); }
        match k.key_char.as_deref().filter(|c| c.chars().count() == 1 && !k.modifiers.control) {
            Some(c) => self.typed(c),
            None => self.note(By::You, format!("pressed {}", k.key)),
        }
        cx.stop_propagation();
    }

    /// Types text on the simulator's hardware keyboard (US layout).
    pub fn type_text(&mut self, text: &str, by: By) -> usize {
        let (keys, skipped) = sim_live::type_text(text);
        for (usage, shift) in keys {
            if shift { self.send(Input::Key { usage: 0xe1, down: true }); }
            self.send(Input::Key { usage, down: true });
            self.send(Input::Key { usage, down: false });
            if shift { self.send(Input::Key { usage: 0xe1, down: false }); }
        }
        if self.android.is_some() { return skipped; }
        match by { By::You => self.typed(text), By::Agent => self.note(by, format!("typed {text:?}")) }
        skipped
    }

    /// Presses and releases a named hardware button (sim_live::BUTTONS).
    pub fn press(&mut self, name: &str, by: By) -> bool {
        let Some(&(_, page, usage)) = sim_live::BUTTONS.iter().find(|(n, ..)| *n == name) else { return false };
        self.send(Input::Button { page, usage, down: true });
        self.send(Input::Button { page, usage, down: false });
        self.note(by, format!("pressed {name}"));
        true
    }

    // ---- Agent input ----

    /// Runs an agent's input once touch reaches the guest, starting the helper if the pane is
    /// not shown; it then stays up for 15 seconds after the last input.
    pub fn agent(&mut self, steps: Vec<AgentStep>, cx: &mut Context<Self>) {
        self.agent_until = Some(Instant::now() + Duration::from_secs(15));
        if matches!(self.live, Live::Failed(_)) { self.live = Live::Off; }
        self.sync(cx);
        let before = self._agent.take();
        let run = cx.spawn(async move |this, cx| {
            if let Some(before) = before { before.await; }
            // Waits only while the helper starts; gives up after 20 s.
            let started = Instant::now();
            loop {
                let Ok(ready) = this.read_with(cx, |this, _| (this.input_ready(), matches!(this.live, Live::Failed(_)))) else { return };
                if ready.0 { break; }
                if ready.1 || started.elapsed() > Duration::from_secs(20) {
                    let _ = this.update(cx, |_, cx| cx.emit(SimEvent::Toast("An agent's input did not reach the simulator".into())));
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(100)).await;
            }
            for step in steps {
                let _ = this.update(cx, |this, _| match step {
                    AgentStep::Input(input) => this.send(input),
                    AgentStep::Note(line) => this.note(By::Agent, line),
                    AgentStep::Type(text) => { this.type_text(&text, By::Agent); }
                    AgentStep::Press(name) => { this.press(&name, By::Agent); }
                });
            }
        });
        self._agent = Some(run);
        // Stop a helper the agent started once nothing has asked for it for a while.
        self._agent_idle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(16)).await;
            let _ = this.update(cx, |this, cx| this.sync(cx));
        }));
    }

    // ---- Screenshot and recording ----

    /// Saves the screen to the Desktop as Simulator does, from the live framebuffer.
    pub fn screenshot(&mut self, by: By, cx: &mut Context<Self>) -> Result<PathBuf, String> {
        let surface = self.surface.as_ref().filter(|_| matches!(self.live, Live::On { .. })).ok_or("The simulator is not live: refresh the pane for a screenshot")?;
        let path = desktop().join(format!("Simulator Screenshot - {} - {}.png", self.device.name, stamp()));
        sim_live::save_png(surface, &path)?;
        self.note(by, format!("saved a screenshot to {}", path.display()));
        cx.emit(SimEvent::Saved { title: "Saved a screenshot".into(), path: path.clone() });
        Ok(path)
    }

    /// The live screen as a PNG at `path`, for `canopy pane read`; false when not live.
    pub fn save_now(&self, path: &std::path::Path) -> bool {
        self.surface.as_ref().filter(|_| matches!(self.live, Live::On { .. })).is_some_and(|s| sim_live::save_png(s, path).is_ok())
    }

    /// Starts recording the screen to the Desktop with `simctl io recordVideo`, or stops and
    /// saves a running recording.
    pub fn record(&mut self, by: By, cx: &mut Context<Self>) -> Result<Option<PathBuf>, String> {
        if let Some(saved) = self.finish_recording(by, cx) {
            self._tasks.push(cx.spawn(async move |this, cx| {
                let event = saved.await;
                let _ = this.update(cx, |_, cx| cx.emit(event));
            }));
            return Ok(None);
        }
        if !self.device.booted { return Err("Boot the simulator to record it".into()); }
        let path = desktop().join(format!("Simulator Screen Recording - {} - {}.mov", self.device.name, stamp()));
        // SIGINT is how simctl finishes the movie. The wrapper sends it when its stdin closes,
        // so a recording also ends cleanly if Canopy quits or crashes.
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", r#"xcrun simctl io "$0" recordVideo --codec=h264 --force "$1" & p=$!; read _; kill -INT $p; wait $p"#, &self.device.udid])
            .arg(&path)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
            .spawn().map_err(|e| format!("Can't start recording: {e}"))?;
        let stdin = child.stdin.take();
        // The header shows the time: a tick runs only while recording.
        let tick = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this.update(cx, |_, cx| cx.emit(SimEvent::Changed)).is_err() { break; }
        });
        self.recording = Some(Recording { child, stdin, path: path.clone(), started: Instant::now(), _tick: tick });
        self.note(by, format!("started recording to {}", path.display()));
        cx.emit(SimEvent::Changed);
        Ok(Some(path))
    }

    /// Stops capture and waits off-thread for simctl to finish writing the movie.
    pub(super) fn finish_recording(&mut self, by: By, cx: &mut Context<Self>) -> Option<Task<SimEvent>> {
        let Recording { mut child, stdin, path, started, .. } = self.recording.take()?;
        drop(stdin);
        let elapsed = started.elapsed().as_secs();
        self.note(by, format!("recorded {}:{:02} to {}", elapsed / 60, elapsed % 60, path.display()));
        cx.emit(SimEvent::Changed);
        Some(cx.background_executor().spawn(async move {
            if child.wait().is_ok_and(|status| status.success()) {
                SimEvent::Saved { title: "Saved a screen recording".into(), path }
            } else {
                SimEvent::Toast("The screen recording could not be saved".into())
            }
        }))
    }

    /// Copies the live framebuffer in RGBA for the shared annotation layer.
    pub(super) fn annotation_still(&self) -> Option<image::RgbaImage> {
        self.surface.as_ref().filter(|_| matches!(self.live, Live::On { .. })).and_then(sim_live::rgba)
    }

    /// The header's status after the runtime: Live, Recording 0:12, Screenshot...
    pub fn status(&self) -> String {
        if let Some(r) = &self.recording {
            let s = r.started.elapsed().as_secs();
            return format!("Recording {}:{:02}", s / 60, s % 60);
        }
        match &self.live {
            Live::On { .. } => "Live".into(),
            Live::Starting => "Connecting".into(),
            Live::Failed(_) | Live::Off => "Screenshot".into(),
        }
    }
}

/// One step of an agent's input.
#[derive(Debug)]
pub(super) enum AgentStep {
    Input(Input),
    Note(String),
    Type(String),
    Press(String),
}

fn desktop() -> PathBuf {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let desktop = home.join("Desktop");
    if desktop.is_dir() { desktop } else { home }
}

/// Local time as "2026-11-18 at 10.16.05", Simulator's file name style.
fn stamp() -> String { local("%Y-%m-%d at %H.%M.%S") }

/// Local time as "10:16:05", for activity lines.
fn clock() -> String { local("%H:%M:%S") }

fn local(format: &str) -> String {
    let mut buf = [0u8; 64];
    let format = std::ffi::CString::new(format).unwrap();
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        let n = libc::strftime(buf.as_mut_ptr().cast(), buf.len(), format.as_ptr(), &tm);
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

impl SimScreen {
    /// Draws the same device frame for live content and a captured annotation still.
    /// `still` is a frozen annotation frame and the marks drawn on it, clipped to the screen
    /// under the bezel.
    fn device_frame(&self, mut root: Div, fit: sim_live::Fit, still: Option<(Arc<RenderImage>, AnyElement)>, cx: Option<&Context<Self>>) -> Div {
        let at = |r: [f32; 4]| div().absolute().left(px(r[0])).top(px(r[1])).w(px(r[2])).h(px(r[3]));
        let chrome = self.info.as_ref().and_then(|i| i.chrome.as_ref());
        // Hardware buttons sit behind the body; a press pushes one in and shows its pressed art.
        if let Some(chrome) = chrome {
            for button in &chrome.buttons {
                let [bx, by, bw, bh] = button.rect;
                let rect = [fit.body[0] + bx * fit.scale, fit.body[1] + by * fit.scale, bw * fit.scale, bh * fit.scale];
                if let Some(cx) = cx {
                    let push = button.press * fit.scale * if bx < 0. { 1. } else { -1. };
                    let (page, usage, name) = (button.page, button.usage, button.name.clone());
                    let group = SharedString::from(format!("sim-{}-{}", self.pane, button.name));
                    root = root.child(at(rect).id(group.clone()).group(group.clone()).cursor_pointer()
                        .tooltip(strip_tooltip(button.label.clone(), None))
                        .child(img(button.image.clone()).size_full().group_active(group.clone(), |s| s.left(px(push))))
                        .child(img(button.down.clone()).absolute().top_0().left(px(push)).size_full().opacity(0.).group_active(group, |s| s.opacity(1.)))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.send(Input::Button { page, usage, down: true });
                            this.note(By::You, format!("pressed {name}"));
                        }))
                        .on_mouse_up(MouseButton::Left, cx.listener(move |this, _: &MouseUpEvent, _, _| this.send(Input::Button { page, usage, down: false })))
                        .on_mouse_up_out(MouseButton::Left, cx.listener(move |this, _: &MouseUpEvent, _, _| this.send(Input::Button { page, usage, down: false }))));
                } else {
                    root = root.child(at(rect).child(img(button.image.clone()).size_full()));
                }
            }
        }
        // The live framebuffer, or the last screenshot while it is unavailable.
        let screen = at(fit.screen).bg(gpui::black());
        root = root.child(match (still, &self.surface, &self.shot) {
            (Some((still, marks)), _, _) => screen.overflow_hidden().child(img(still).size_full()).child(marks),
            (_, Some(surface), _) if matches!(self.live, Live::On { .. }) => screen.child(gpui::surface(surface.clone()).size_full()),
            (_, _, Some(shot)) => screen.child(img(shot.clone()).size_full()),
            _ => screen,
        });
        if let Some(chrome) = chrome { root = root.child(img(chrome.body.clone()).absolute().left(px(fit.body[0])).top(px(fit.body[1])).w(px(fit.body[2])).h(px(fit.body[3]))); }
        root
    }

    pub(super) fn frozen_frame(&self, fit: sim_live::Fit, still: Arc<RenderImage>, marks: AnyElement) -> Div {
        self.device_frame(div().absolute().top_0().left_0().size_full(), fit, Some((still, marks)), None)
    }
}

fn normalized_screen(bounds: Bounds<Pixels>, at: Point<Pixels>) -> [f64; 2] {
    let offset = at - bounds.origin;
    let fraction = |offset: Pixels, edge: Pixels| (f64::from(offset) / f64::from(edge).max(1.)).clamp(0., 1.);
    [fraction(offset.x, bounds.size.width), fraction(offset.y, bounds.size.height)]
}

impl Render for SimScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let measured = self.bounds.clone();
        let entity = cx.entity();
        let needs_measure = self.room.is_none();
        let measure = canvas(
            move |b, window, cx| {
                // The first layout and every resize draw once more at the measured size.
                let drawn = window.drawn_bounds(b);
                if measured.replace(Some(drawn)).is_none_or(|old| old.size != drawn.size) && needs_measure {
                    entity.update(cx, |_, cx| cx.notify());
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        ).absolute().top_0().left_0().size_full();
        let mut root = div().id(SharedString::from(format!("sim-screen-{}", self.pane))).size_full().relative()
            .track_focus(&self.focus).on_key_down(cx.listener(Self::key_down))
            .child(measure);
        let room = self.drawing_room();
        let Some(fit) = room.and_then(|room| self.fit(room)) else {
            // Before the size is known: the screenshot alone, contain-fitted.
            return root.when_some(self.shot.clone(), |d, shot| d.child(img(shot).size_full().p(px(MARGIN * self.zoom())).object_fit(ObjectFit::Contain)));
        };
        root = root.child(self.device_frame(div().absolute().top_0().left_0().size_full(), fit, None, Some(cx)));
        // Touch lands on the screen only; a drag keeps going outside it.
        let pane = self.pane.clone();
        let [x, y, w, h] = fit.screen;
        root = root.child(div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).id(SharedString::from(format!("sim-{pane}-touch")))
            .cursor(CursorStyle::Arrow)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::touch_down))
            .on_scroll_wheel(cx.listener(|this, e: &ScrollWheelEvent, _, cx| this.scroll(e, cx))))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, _| this.touch_move(e)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, e: &MouseUpEvent, _, _| this.touch_up(e.position)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, e: &MouseUpEvent, _, _| this.touch_up(e.position)));

        root
    }
}
