//! Sim panes: an iOS Simulator on the canvas. A booted simulator is live on macOS (its
//! framebuffer, touch and keys, in Xcode's bezel; see sim_screen.rs) while the pane is shown;
//! a simctl screenshot, taken when the pane opens, on Refresh and on `canopy pane open`, is the
//! resting and fallback picture. Nothing polls. See docs/site/content/simulator.md.
use super::*;
use crate::menu::Item;
use crate::android;
mod phone;
use crate::sim::{self, Device, Target};
use std::sync::mpsc::Sender;
#[cfg(target_os = "macos")]
use super::helper_bar::{pane_actions, sim_device_actions};
#[cfg(target_os = "macos")]
use super::sim_screen::{AgentStep, By, DeviceRoom, Live, SimEvent, SimScreen};

const DEFAULT_SIZE: [f32; 2] = [canophy::traits::SIM.w, canophy::traits::SIM.h];

/// Space for the shared pill and its bottom margin in world px, even when the pill is hidden.
#[cfg(target_os = "macos")]
pub(super) const DEVICE_BAR_ROW: f32 = 42.;

#[cfg(target_os = "macos")]
pub(super) fn device_room([w, h]: [f32; 2], zoom: f32) -> [f32; 2] {
    [w, (h - DEVICE_BAR_ROW * zoom).max(1.)]
}

/// The world size of a sim pane whose device (`outer` points, bezel included) draws at `scale`
/// world px per point. Only the frame stays in screen px and converts at the pane's `zoom`.
#[cfg(target_os = "macos")]
fn sim_pane_size(outer: [f32; 2], scale: f32, zoom: f32) -> [f32; 2] {
    let fixed = 2. * super::sim_screen::MARGIN + 2. / zoom;
    [outer[0] * scale + fixed, outer[1] * scale + fixed + canvas::HEADER + DEVICE_BAR_ROW]
}

#[cfg(target_os = "macos")]
fn bottom_bar_scale(zoom: f32, body_w: f32, buttons: usize) -> Option<f32> {
    // The pill follows the pane zoom up to the scale that fits. Its two borders and side margins stay fixed.
    let scaled_width = 24. * buttons as f32 + 2. * buttons.saturating_sub(1) as f32 + 4.;
    let max_scale = (body_w - 16. - 2.) / scaled_width;
    let scale = zoom.min(max_scale);
    (scale >= 0.5).then_some(scale)
}

/// What a sim pane's body shows.
pub(super) enum Screen {
    Loading,
    /// No simulator picked yet: the available ones.
    Pick(Vec<Device>),
    /// The picked simulator is shut down.
    Off,
    Booting,
    Shot(Arc<RenderImage>),
    /// The udid is no longer an available simulator.
    Gone,
    NoXcode,
    Failed(String),
}

/// A sim pane's runtime state; nothing here is saved.
pub(super) struct SimView {
    pub(super) phone: Option<phone::Picker>,
    pub screen: Screen,
    pub device: Option<Device>,
    /// Every available simulator as of the last refresh, for the picker menu.
    pub devices: Vec<Device>,
    /// The latest screenshot as a file, for `canopy pane read`.
    pub png: Option<std::path::PathBuf>,
    /// What the running refresh must do and who waits for it.
    pub pending: Pending,
    /// The device itself, once a booted simulator is known.
    #[cfg(target_os = "macos")]
    pub live: Option<Entity<SimScreen>>,
    /// The pop-out window showing the device.
    #[cfg(target_os = "macos")]
    pub popped: Option<WindowHandle<SimWindow>>,
    _task: Option<Task<()>>,
    revision: u64,
    #[cfg(target_os = "macos")]
    _events: Option<Subscription>,
}

/// The requested device and URL, together with the callers waiting for that refresh.
#[derive(Default)]
pub(super) struct Pending {
    /// A simulator named by an agent, not yet resolved to the pane's saved udid.
    pub target: Option<Target>,
    /// An address to open once the device is booted.
    pub url: Option<sim::Url>,
    /// Why live failed: told to the person only if the device is still booted.
    pub notice: Option<String>,
    pub waiting: Vec<Waiter>,
}

impl Pending {
    /// A newer open supersedes older open replies; a read still wants the pane's current screen.
    fn replace(&mut self, target: Option<Target>, url: Option<sim::Url>) {
        self.target = target;
        self.url = url;
        self.waiting.retain(|waiter| match waiter {
            Waiter::Opened { tx, .. } => {
                let _ = tx.send(json!({"error":"the simulator open was superseded"}));
                false
            }
            Waiter::Read(_) => true,
        });
    }
}

impl SimView {
    fn request(&mut self, target: Option<Target>, url: Option<sim::Url>) {
        self.revision += 1;
        self.pending.replace(target, url);
    }
}

/// A held `canopy pane` reply that the running refresh answers.
pub(super) enum Waiter {
    /// `pane new sim <target>` or `pane open`: `reply` is the immediate reply the result extends.
    Opened { tx: Sender<Value>, reply: Value },
    /// `pane read` while the pane was still loading.
    Read(Sender<Value>),
}

/// The device part of a sim pane's `new`/`open` reply.
#[derive(serde::Serialize)]
struct Opened {
    #[serde(flatten)]
    device: sim::Listing,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    screenshot: Option<std::path::PathBuf>,
}

/// `canvas.sim_shutdown`'s reply once the device is off.
#[derive(serde::Serialize)]
struct ShutDown { pane: String, udid: String, state: sim::State }

/// `canvas.sim_devices`'s reply.
#[derive(serde::Serialize)]
struct Devices { devices: Vec<sim::Listing> }

/// A `new`/`open` reply once the refresh finished: `reply` plus the device, the URL it opened
/// and, when no URL was opened, its screenshot; or the refresh's error.
fn opened_reply(mut reply: Value, result: &Result<Option<std::path::PathBuf>, String>, device: Option<&Device>, url: Option<&sim::Url>) -> Value {
    match (result, device) {
        (Ok(png), Some(device)) => {
            let url = url.filter(|_| device.booted).map(|u| u.as_str().to_owned());
            // A screenshot taken as the URL opens still shows the previous screen; a read gives a live one.
            let opened = Opened { device: device.into(), screenshot: png.clone().filter(|_| url.is_none()), url };
            if let (Value::Object(r), Ok(Value::Object(o))) = (&mut reply, serde_json::to_value(opened)) { r.extend(o); }
            reply
        }
        (Err(error), _) => json!({"error": error}),
        (Ok(_), None) => json!({"error": "The simulator is not available"}),
    }
}

/// What a background refresh found.
enum Found {
    Pick(Vec<Device>),
    Gone(Vec<Device>),
    /// The simulator an agent named does not exist (or none is booted).
    Missing(String, Vec<Device>),
    Off(Device, Vec<Device>),
    Shot(Device, Vec<Device>, Arc<RenderImage>, std::path::PathBuf),
}

/// Asks simctl about the pane's simulator (None: list devices to pick), boots it when asked,
/// opens `url` on it, and takes a screenshot of a booted device. `named` is true when an
/// agent just named the target, so a miss is its error rather than a vanished device. Blocking.
fn look(pane: &str, target: Option<Target>, named: bool, boot: bool, url: Option<sim::Url>) -> Result<Found, String> {
    let devices = sim::devices()?;
    sim::xcode_version();
    let Some(target) = target else { return Ok(Found::Pick(devices)) };
    let Some(mut device) = target.find(&devices).cloned() else {
        return Ok(if named { Found::Missing(target.missing(), devices) } else { Found::Gone(devices) });
    };
    let udid = device.udid.clone();
    if boot && !device.booted {
        sim::boot(&udid)?;
        device.booted = true;
    }
    if !device.booted { return Ok(Found::Off(device, devices)); }
    if let Some(url) = &url { sim::open_url(&udid, url)?; }
    let path = std::env::temp_dir().join("canopy").join(format!("sim-{pane}.png"));
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("Can't save the screenshot: {e}"))?;
    // A dropped refresh's simctl keeps running: each one writes its own file, then renames it.
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let fresh = path.with_file_name(format!("sim-{pane}-{nanos}.png"));
    let shot = sim::screenshot(&udid, &fresh).and_then(|_| std::fs::read(&fresh).map_err(|e| format!("Can't read the screenshot: {e}")));
    let saved = if shot.is_ok() { std::fs::rename(&fresh, &path) } else { std::fs::remove_file(&fresh) };
    let png = shot?;
    saved.map_err(|e| format!("Can't save the screenshot: {e}"))?;
    let mut rgba = image::load_from_memory_with_format(&png, image::ImageFormat::Png).map_err(|e| format!("simctl screenshot: {e}"))?.into_rgba8();
    // GPUI draws BGRA.
    for p in rgba.pixels_mut() { p.0.swap(0, 2); }
    Ok(Found::Shot(device, devices, Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(rgba)])), path))
}

impl AppWindow {
    /// Starts a refresh for each sim pane without a view, and drops views of closed panes.
    pub(super) fn load_sims(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.canvas_state.doc.panes.iter().filter(|p| p.sim().is_some()).map(|p| p.id.clone()).collect();
        let closed: Vec<String> = self.canvas_state.sims.keys().filter(|id| !ids.contains(id)).cloned().collect();
        self.forget_sims(&closed, cx);
        for id in ids {
            if !self.canvas_state.sims.contains_key(&id) { self.refresh_sim(&id, false, window, cx); }
        }
    }

    /// Adds a sim pane showing `target` (None: it lists simulators to pick), opening `url`
    /// once it is booted, and starts showing it.
    pub(super) fn add_sim_pane(&mut self, android: bool, target: Option<Target>, url: Option<sim::Url>, point: canophy::Point, space: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> String {
        let doc = &mut self.canvas_state.doc;
        let id = doc.next_file_id();
        let z = doc.panes.iter().map(|p| p.z).max().unwrap_or(0) + 1;
        // A phone in its bezel (about 1:2) under the header, in world px like every pane.
        let [w, h] = DEFAULT_SIZE;
        doc.panes.push(canvas::Pane { id: id.clone(), kind: canvas::Kind::Sim { udid: if android { android::PICKER.into() } else { String::new() } }, rect: canophy::WorldRect::new(point[0], point[1], w, h), z, space, color: None, pinned: None });
        self.canvas_changed(cx);
        self.new_sim_view(&id).request(target, url);
        self.refresh_sim(&id, true, window, cx);
        id
    }

    fn new_sim_view(&mut self, id: &str) -> &mut SimView {
        self.canvas_state.sims.entry(id.to_owned()).or_insert_with(|| SimView {
            phone: None, screen: Screen::Loading, device: None, devices: vec![], png: None, pending: Pending::default(), _task: None, revision: 0,
            #[cfg(target_os = "macos")] live: None,
            #[cfg(target_os = "macos")] popped: None,
            #[cfg(target_os = "macos")] _events: None,
        })
    }

    /// Makes the held `canopy pane` reply wait for the pane's running refresh. False when there
    /// is no held reply (the person ran the command) or no such pane.
    pub(super) fn hold_sim_reply(&mut self, id: &str, waiter: impl FnOnce(Sender<Value>) -> Waiter) -> bool {
        let Some(view) = self.canvas_state.sims.get_mut(id) else { return false };
        let Some(tx) = self.held_reply.take() else { return false };
        view.pending.waiting.push(waiter(tx));
        true
    }

    /// Whether the pane is waiting on simctl, so a read should wait for the result.
    pub(super) fn sim_loading(&self, id: &str) -> bool {
        self.canvas_state.doc.panes.iter().any(|p| p.id == id && p.sim() != Some(android::PICKER)) && self.canvas_state.sims.get(id).is_some_and(|v| v.phone.is_none() && matches!(v.screen, Screen::Loading | Screen::Booting))
    }

    /// Drops the views of closed sim panes: frees their screenshots, stops their helpers and
    /// recordings, and closes their pop-out windows.
    pub(super) fn forget_sims(&mut self, ids: &[String], cx: &mut App) {
        for id in ids {
            let Some(view) = self.canvas_state.sims.remove(id) else { continue };
            if let Some(qr) = view.phone.and_then(|p| p.qr) { drop_shot(qr, cx); }
            for waiter in view.pending.waiting {
                let (Waiter::Opened { tx, .. } | Waiter::Read(tx)) = waiter;
                let _ = tx.send(json!({"error": format!("the simulator pane {id} closed")}));
            }
            if let Screen::Shot(old) = view.screen { drop_shot(old, cx); }
            #[cfg(target_os = "macos")]
            {
                if let Some(screen) = &view.live {
                    screen.update(cx, |s, cx| {
                        if s.recording.is_some() { let _ = s.record(By::You, cx); }
                        s.shown = false;
                        s.stop(cx);
                    });
                }
                if let Some(handle) = view.popped { let _ = handle.update(cx, |_, window, _| window.remove_window()); }
            }
        }
    }

    /// Asks simctl again for a sim pane; `boot` boots a shut down simulator first. A pending
    /// target or URL (see Pending) boots too. The last screenshot stays up until the new one is ready.
    pub(super) fn refresh_sim(&mut self, id: &str, boot: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = self.canvas_state.doc.panes.iter().find(|p| p.id == id).and_then(|p| p.sim()).map(str::to_owned) else { return };
        if saved == android::PICKER { return self.android_setup(id, window, cx); }
        if self.canvas_state.shutting_down_sims.contains(&saved) { return; }
        let view = self.new_sim_view(id);
        if !sim::available() {
            view.screen = Screen::NoXcode;
            return;
        }
        let named = view.pending.target.is_some();
        let target = view.pending.target.clone().or_else(|| (!saved.is_empty()).then(|| Target::Udid(saved.clone())));
        let url = view.pending.url.clone();
        let boot = boot || named || url.is_some();
        let showing = |udid: &str| view.device.as_ref().is_some_and(|d| d.booted && d.udid == udid);
        let booting = boot && match &target { Some(Target::Udid(udid)) => !showing(udid), Some(Target::Booted) | None => false };
        if booting {
            set_screen(view, Screen::Booting, cx);
        } else if !matches!(view.screen, Screen::Shot(_)) {
            view.screen = Screen::Loading;
        }
        // Keep simctl calls serialized: dropping a task cannot undo a URL already sent to simctl.
        if view._task.is_some() {
            cx.notify();
            return;
        }
        let pane = id.to_owned();
        let revision = view.revision;
        view._task = Some(cx.spawn_in(window, async move |this, cx| {
            let look_pane = pane.clone();
            let found = cx.background_executor().spawn(async move { look(&look_pane, target, named, boot, url) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(view) = this.canvas_state.sims.get_mut(&pane) else { return };
                view._task = None;
                if view.revision == revision {
                    this.sim_found(&pane, found, window, cx);
                } else {
                    this.refresh_sim(&pane, true, window, cx);
                }
            });
        }));
        cx.notify();
    }

    /// Shows what a refresh found, saves a newly resolved device, and answers its waiters.
    fn sim_found(&mut self, pane: &str, found: Result<Found, String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.canvas_state.sims.get_mut(pane) else { return };
        let pending = std::mem::take(&mut view.pending);
        let result = match found {
            Ok(Found::Pick(devices)) => { view.device = None; view.devices = devices.clone(); set_screen(view, Screen::Pick(devices), cx); Err("No simulator picked yet".to_owned()) }
            Ok(Found::Missing(why, devices)) => {
                view.device = None;
                view.devices = devices.clone();
                set_screen(view, Screen::Pick(devices), cx);
                // The pane shows the picker, so it saves no device: a restart must not show "Gone".
                if let Some(p) = self.canvas_state.doc.panes.iter_mut().find(|p| p.id == pane) && let canvas::Kind::Sim { udid } = &mut p.kind && !udid.is_empty() {
                    udid.clear();
                    self.canvas_changed(cx);
                }
                Err(format!("{why}. The pane {pane} shows the simulator picker"))
            }
            Ok(Found::Gone(devices)) => { view.device = None; view.devices = devices; set_screen(view, Screen::Gone, cx); Err("This simulator no longer exists".to_owned()) }
            Ok(Found::Off(device, devices)) => { view.device = Some(device); view.devices = devices; set_screen(view, Screen::Off, cx); Ok(None) }
            Ok(Found::Shot(device, devices, image, png)) => {
                let notice = pending.notice.as_ref().map(|reason| format!("Live simulator: {reason}. Showing screenshots."));
                view.device = Some(device);
                view.devices = devices;
                view.png = Some(png.clone());
                set_screen(view, Screen::Shot(image), cx);
                if let Some(title) = notice { self.open_overlay(mods::new_overlay_id(), json!({"kind":"toast","notification":{"title":title}}), window, cx); }
                Ok(Some(png))
            }
            Err(error) => {
                set_screen(view, Screen::Failed(error.clone()), cx);
                // Only the person needs the toast: an agent that asked reads the error in its reply.
                if !pending.waiting.iter().any(|w| matches!(w, Waiter::Opened { .. })) {
                    self.open_overlay(mods::new_overlay_id(), json!({"kind":"toast","notification":{"title":error.clone(),"level":"error","action":{"name":"pane.focus","args":{"pane":pane}}}}), window, cx);
                }
                Err(error)
            }
        };
        let device = self.canvas_state.sims.get(pane).and_then(|v| v.device.clone());
        // An agent's target is now a known device: the pane keeps showing it.
        if let (Some(_), Some(device)) = (&pending.target, &device) {
            if let Some(p) = self.canvas_state.doc.panes.iter_mut().find(|p| p.id == pane) {
                if let canvas::Kind::Sim { udid } = &mut p.kind && *udid != device.udid {
                    *udid = device.udid.clone();
                    self.canvas_changed(cx);
                }
            }
        }
        #[cfg(target_os = "macos")]
        self.attach_live(pane, window, cx);
        for waiter in pending.waiting {
            match waiter {
                Waiter::Opened { tx, reply } => { let _ = tx.send(opened_reply(reply, &result, device.as_ref(), pending.url.as_ref())); }
                Waiter::Read(tx) => {
                    let udid = device.as_ref().map(|d| d.udid.clone()).unwrap_or_default();
                    let _ = tx.send(json!({"text": self.sim_read(pane, &udid, cx)}));
                }
            }
        }
        cx.notify();
    }

    /// Gives a sim pane its device view once its simulator is known and booted, and hands it
    /// the latest screenshot; a different simulator gets a new one.
    #[cfg(target_os = "macos")]
    fn attach_live(&mut self, pane: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.canvas_state.sims.get_mut(pane) else { return };
        let Some(device) = view.device.clone() else { return };
        if view.live.as_ref().is_some_and(|s| s.read(cx).device.udid != device.udid) {
            let old = view.live.take().unwrap();
            view._events = None;
            old.update(cx, |s, cx| { s.shown = false; s.sync(cx); });
            if let Some(handle) = view.popped.take() { let _ = handle.update(cx, |_, window, _| window.remove_window()); }
        }
        let shot = if let Screen::Shot(image) = &view.screen { Some(image.clone()) } else { None };
        let screen = view.live.get_or_insert_with(|| cx.new(|cx| SimScreen::new(pane.to_owned(), device.clone(), cx))).clone();
        if view._events.is_none() {
            let id = pane.to_owned();
            view._events = Some(cx.subscribe_in(&screen, window, move |this, _, event, window, cx| this.sim_event(&id, event, window, cx)));
        }
        screen.update(cx, |s, cx| {
            // A device booted again after live failed (shut down in Xcode, then Boot) streams again.
            let revived = !s.device.booted && device.booted;
            s.android = view.phone.as_ref().and_then(|p| p.session.clone());
            s.device = device;
            s.set_shot(shot, cx);
            if revived { s.retry(cx) } else { s.sync(cx) }
        });
    }

    #[cfg(target_os = "macos")]
    fn sim_event(&mut self, pane: &str, event: &SimEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SimEvent::Toast(title) => self.open_overlay(mods::new_overlay_id(), json!({"kind":"toast","notification":{"title":title}}), window, cx),
            SimEvent::Saved { title, path } => self.open_overlay(mods::new_overlay_id(), json!({"kind":"toast","notification":{
                "title":title, "body":path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "action":{"name":"canvas.sim_reveal","args":{"path":path}}}}), window, cx),
            SimEvent::Changed => cx.notify(),
            SimEvent::Fallback(reason) => {
                if self.canvas_state.sims.get(pane).is_some_and(|v| v.phone.is_some()) {
                    self.command_error("Android", reason, window, cx);
                    return self.android_setup(pane, window, cx);
                }
                self.new_sim_view(pane).pending.notice = Some(reason.clone());
                self.refresh_sim(pane, false, window, cx);
            }
            // Escape on a device screen also leaves the entered pane.
            SimEvent::FocusCanvas => {
                if self.canvas_state.entered() == Some(pane) { self.canvas_keyboard("canvas.mode", &json!({}), true, window, cx); }
                self.focus.focus(window, cx);
                window.activate_window();
            }
        }
    }

    /// Runs a helper for every sim pane drawn now (or popped out) and stops the rest. Called
    /// after a canvas render with the panes it drew; changes only what differs.
    #[cfg(target_os = "macos")]
    pub(super) fn show_sims(&self, drawn: &[String], cx: &mut Context<Self>) {
        let changed: Vec<(Entity<SimScreen>, bool)> = self.canvas_state.sims.iter().filter_map(|(id, view)| {
            let screen = view.live.as_ref()?;
            let shown = drawn.contains(id) || view.popped.is_some();
            (screen.read(cx).shown != shown).then(|| (screen.clone(), shown))
        }).collect();
        if changed.is_empty() { return; }
        cx.defer(move |cx| for (screen, shown) in changed { screen.update(cx, |s, cx| { s.shown = shown; s.sync(cx); }); });
    }

    /// Points a sim pane at a simulator (None: back to the list) and shows it, booting it if needed.
    /// `booted` resolves in the refresh, off the UI thread.
    pub(super) fn point_sim(&mut self, id: &str, target: Option<Target>, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        self.point_sim_at(id, target, None, window, cx)
    }

    pub(super) fn point_sim_at(&mut self, id: &str, target: Option<Target>, url: Option<sim::Url>, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        if let Some(Target::Udid(udid)) = &target && self.canvas_state.shutting_down_sims.contains(udid) {
            return Err("The simulator is shutting down".into());
        }
        let Some(pane) = self.canvas_state.doc.panes.iter_mut().find(|p| p.id == id) else { return Err(format!("no pane {id}")) };
        let canvas::Kind::Sim { udid: saved } = &mut pane.kind else { return Err(format!("pane {id} is not a simulator pane")) };
        let (udid, pending) = match target {
            // Named, so a UDID that is not a simulator is the caller's error and resets to the picker.
            Some(Target::Udid(udid)) => (udid.clone(), Some(Target::Udid(udid))),
            Some(Target::Booted) => (saved.clone(), Some(Target::Booted)),
            None => (String::new(), None),
        };
        if *saved != udid {
            *saved = udid;
            self.canvas_changed(cx);
        }
        self.new_sim_view(id).request(pending, url);
        self.refresh_sim(id, true, window, cx);
        Ok(())
    }

    /// Opens `url` on the pane's simulator, booting it first if needed.
    pub(super) fn open_sim_url(&mut self, id: &str, url: sim::Url, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let saved = self.canvas_state.doc.panes.iter().find(|p| p.id == id).and_then(|p| p.sim()).unwrap_or_default().to_owned();
        if self.canvas_state.shutting_down_sims.contains(&saved) { return Err("The simulator is shutting down".into()); }
        let view = self.new_sim_view(id);
        if saved.is_empty() && view.pending.target.is_none() {
            return Err(format!("Pick a simulator first: canopy pane open {id} booted (or a udid from canopy pane devices)"));
        }
        view.request(view.pending.target.clone(), Some(url));
        self.refresh_sim(id, true, window, cx);
        Ok(())
    }

    /// The selected sim pane, for its helper bar commands.
    pub(super) fn selected_sim(&self) -> Option<String> {
        let doc = &self.canvas_state.doc;
        self.canvas_state.selected.iter().rev().find(|id| doc.panes.iter().any(|p| &p.id == *id && p.sim().is_some())).cloned()
    }

    /// Stops the device helpers before shutdown, then resets the originating pane or closes it.
    fn shutdown_sim(&mut self, id: &str, close: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        if !sim::available() { return Err("Simulator panes need Xcode on macOS".into()); }
        let doc = &self.canvas_state.doc;
        let udid = doc.panes.iter().find(|p| p.id == id).and_then(|p| p.sim())
            .filter(|udid| !udid.is_empty()).ok_or("Choose a simulator first")?.to_owned();
        let panes: Vec<_> = doc.panes.iter().filter(|p| p.sim() == Some(&udid)).map(|p| p.id.clone()).collect();
        if panes.iter().any(|p| self.canvas_state.sims.get(p).is_some_and(|v| matches!(v.screen, Screen::Booting))) {
            return Err("Wait for the simulator to finish opening before shutting it down".into());
        }
        if !self.canvas_state.shutting_down_sims.insert(udid.clone()) {
            return Err("The simulator is already shutting down".into());
        }
        let device_name = self.canvas_state.sims.get(id).and_then(|v| v.device.as_ref())
            .filter(|d| d.udid == udid).map_or_else(|| "Simulator".to_owned(), |d| d.name.clone());
        #[cfg(target_os = "macos")]
        let recordings: Vec<_> = panes.iter().filter_map(|id| {
            let screen = self.canvas_state.sims.get(id)?.live.as_ref()?;
            screen.update(cx, |s, cx| s.finish_recording(By::You, cx))
        }).collect();
        self.forget_sims(&panes, cx);
        cx.notify();
        // `canopy pane` hears the result; the person sees the toast.
        let caller = self.held_reply.take();
        let id = id.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            #[cfg(target_os = "macos")]
            for saved in recordings {
                let event = saved.await;
                let _ = this.update_in(cx, |this, window, cx| this.sim_event(&id, &event, window, cx));
            }
            let target = udid.clone();
            let result = cx.background_executor().spawn(async move { sim::shutdown(&target) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.canvas_state.shutting_down_sims.remove(&udid);
                let current = this.canvas_state.doc.panes.iter().any(|p| p.id == id && p.sim() == Some(&udid));
                if result.is_ok() {
                    this.canvas_state.booted_sims.remove(&udid);
                    let affected: Vec<_> = this.canvas_state.doc.panes.iter().filter(|p| p.sim() == Some(&udid)).map(|p| p.id.clone()).collect();
                    this.forget_annotations(&affected, cx);
                    if current && close {
                        this.close_boxed_panes(std::slice::from_ref(&id), cx);
                    } else if current {
                        let _ = this.point_sim(&id, None, window, cx);
                    }
                }
                this.load_sims(window, cx);
                if let Some(tx) = caller {
                    let _ = tx.send(match &result {
                        Ok(()) => serde_json::to_value(ShutDown { pane: id.clone(), udid: udid.clone(), state: sim::State::Shutdown }).unwrap_or_default(),
                        Err(error) => json!({"error": format!("Could not shut down {device_name}: {error}")}),
                    });
                }
                let mut notification = match result {
                    Ok(()) => json!({"title":format!("{device_name} shut down")}),
                    Err(error) => json!({"title":format!("Could not shut down {device_name}"),"body":error,"level":"error"}),
                };
                if let Some(pane) = this.canvas_state.doc.panes.iter().find(|p| p.id == id || p.sim() == Some(&udid)) {
                    notification["action"] = json!({"name":"pane.focus","args":{"pane":pane.id}});
                }
                this.open_overlay(mods::new_overlay_id(), json!({"kind":"toast","notification":notification}), window, cx);
                cx.notify();
            });
        }).detach();
        Ok(json!({}))
    }

    /// The `canvas.sim_*` commands; all but sim_hub, sim_reveal and sim_input act on the sim
    /// pane named by `pane`, else the selected one.
    pub(in crate::window) fn sim_command(&mut self, name: &str, a: &Value, person: bool, window: &mut Window, cx: &mut Context<Self>) {
        let toast = |this: &mut Self, e: &str, window: &mut Window, cx: &mut Context<Self>| this.open_overlay(mods::new_overlay_id(), json!({"kind":"toast","notification":{"title":e}}), window, cx);
        let selected = self.selected_sim();
        if let Some(id) = a["pane"].as_str().or(selected.as_deref()).filter(|id| self.canvas_state.doc.panes.iter().any(|p| p.id == *id && p.sim() == Some(android::PICKER)))
            && !matches!(name, "canvas.sim_hub" | "canvas.sim_reveal" | "canvas.sim_devices") {
            if name == "canvas.sim_android" { return self.android_tool(id, a, window, cx); }
            if !person || self.control_caller.is_some() { return self.fail("Use canvas.sim_android with a grant from the person"); }
            if matches!(name, "canvas.sim_device" | "canvas.sim_refresh") {
                self.android_setup(id, window, cx);
                return self.answer(Ok(json!({})));
            }
            if !matches!(name, "canvas.sim_home" | "canvas.sim_zoom" | "canvas.sim_screenshot") { return self.fail("Unavailable on Android"); }
        }
        match name {
            "canvas.sim_hub" => {
                let r = sim::open_device_hub();
                if let Err(e) = &r { toast(self, e, window, cx); }
                return self.answer(r.map(|_| json!({})));
            }
            "canvas.sim_reveal" => {
                let Some(path) = a["path"].as_str() else { return self.fail("path must be absolute") };
                let r = crate::file_ops::reveal(std::path::Path::new(path));
                return self.answer(r.map(|_| json!({})));
            }
            "canvas.sim_input" => return self.sim_input(a, window, cx),
            "canvas.sim_devices" => return self.sim_devices(window, cx),
            _ => {}
        }
        let named = a["pane"].as_str().filter(|id| self.canvas_state.doc.panes.iter().any(|p| &p.id == id && p.sim().is_some())).map(str::to_owned);
        if name == "canvas.sim_shutdown" && !a["pane"].is_null() && named.is_none() {
            return self.fail("canvas.sim_shutdown: pane must name a simulator pane");
        }
        let Some(id) = named.or_else(|| self.selected_sim()) else { return self.fail(format!("{name}: select a simulator pane first, or name one with pane")) };
        match name {
            "canvas.sim_shutdown" => {
                let close = match &a["close"] {
                    Value::Null => false,
                    Value::Bool(close) => *close,
                    _ => return self.fail("canvas.sim_shutdown: close must be a boolean"),
                };
                let result = self.shutdown_sim(&id, close, window, cx);
                return self.answer(result);
            }
            #[cfg(target_os = "macos")]
            "canvas.sim_zoom" => {
                let result = self.zoom_sim(&id, a["step"].as_str().unwrap_or("actual"), person, window, cx);
                return self.answer(result);
            }
            "canvas.sim_device" => return self.sim_picker(&id, window, cx),
            "canvas.sim_refresh" => {
                #[cfg(target_os = "macos")]
                if let Some(screen) = self.canvas_state.sims.get(&id).and_then(|v| v.live.clone()) { screen.update(cx, |s, cx| s.retry(cx)); }
                self.refresh_sim(&id, false, window, cx);
            }
            #[cfg(target_os = "macos")]
            _ => {
                let Some(screen) = self.canvas_state.sims.get(&id).and_then(|v| v.live.clone()) else {
                    return self.fail(format!("{name}: the simulator is not booted"));
                };
                let result = match name {
                    "canvas.sim_home" => { screen.update(cx, |s, _| s.press("home", By::You)); Ok(json!({})) }
                    "canvas.sim_screenshot" => screen.update(cx, |s, cx| s.screenshot(By::You, cx)).map(|p| json!({"path":p})),
                    "canvas.sim_record" => screen.update(cx, |s, cx| s.record(By::You, cx)).map(|p| json!({"path":p})),
                    "canvas.sim_pop" => { self.pop_sim(&id, &screen, window, cx); Ok(json!({})) }
                    _ => Err(format!("unknown command {name}")),
                };
                if let Err(e) = &result { toast(self, e, window, cx); }
                return self.answer(result);
            }
            #[cfg(not(target_os = "macos"))]
            _ => return self.fail("Live simulators need macOS"),
        }
        self.answer(Ok(json!({})));
    }

    /// `canopy pane devices`: every available simulator, listed off the UI thread and answered
    /// through the held reply.
    fn sim_devices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !sim::available() { return self.fail("Simulator panes need Xcode on macOS"); }
        let Some(tx) = self.held_reply.take() else { return self.fail("canvas.sim_devices answers only canopy pane devices (an agent or script)") };
        cx.spawn_in(window, async move |_, cx| {
            let found = cx.background_executor().spawn(async { sim::devices() }).await;
            let _ = tx.send(match found {
                Ok(devices) => serde_json::to_value(Devices { devices: devices.iter().map(sim::Listing::from).collect() }).unwrap_or_default(),
                Err(error) => json!({"error": error}),
            });
        }).detach();
    }

    /// The simulator picker: every available simulator, the current one checked, with Xcode's
    /// version on top. Picking one points the pane at it, booting it.
    fn sim_picker(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.canvas_state.sims.get(id) else { return self.answer(Ok(json!({}))) };
        let current = view.device.as_ref().map(|d| d.udid.as_str());
        let mut items = vec![Item::heading(sim::xcode_version().unwrap_or_else(|| "Xcode".into()))];
        for d in &view.devices {
            let state = if d.booted { " · Booted" } else { "" };
            items.push(Item::new(format!("{} · {}{state}", d.name, d.runtime), "canvas.pane_open", json!({"pane":id,"target":d.udid})).checked(Some(d.udid.as_str()) == current));
        }
        items.push(Item::new("Open Device Hub", "canvas.sim_hub", json!({})));
        self.open_list_menu(items, None, window, cx);
        self.answer(Ok(json!({})));
    }

    /// Resets the pane or sizes its device in canvas points. In and out step the drawn scale.
    #[cfg(target_os = "macos")]
    fn zoom_sim(&mut self, id: &str, step: &str, person: bool, window: &mut Window, cx: &mut Context<Self>) -> Result<Value, String> {
        if self.canvas_state.doc.docked(id) { return Err("Move the simulator to the canvas to change its size".into()); }
        let (size, result) = if step == "default" {
            (DEFAULT_SIZE, json!({}))
        } else {
            let s = self.canvas_state.sims.get(id).and_then(|v| v.live.as_ref())
                .ok_or("The device size is not known yet")?.read(cx);
            let (scale, points, zoom) = match step {
                "in" | "out" => {
                    let step = if step == "in" { 1.25 } else { 0.8 };
                    // The drawn scale is screen px per point; the pane's own is world px per point.
                    let pane_scale = self.canvas_state.doc.panes.iter().find(|p| p.id == id).map_or(1., |p| canophy::layout(self.canvas_state.doc.camera, p).scale);
                    ((s.scale().unwrap_or(1.) / pane_scale * step).clamp(0.2, 3.), s.points(), pane_scale)
                }
                // One world px per device point: the device's own size at 100%.
                "actual" => (1., s.live_points(), 1.),
                other => return Err(format!("Unknown simulator size {other:?}")),
            };
            let points = points.ok_or("The device size is not known yet")?;
            (sim_pane_size(s.outer_points(points), scale, zoom), json!({"scale":scale}))
        };
        self.set_sim_size(id, size);
        self.solve_layout(Some(id), None, cx);
        // Actual size is one world px per point, so it is only true on screen at 100%.
        if step == "actual" && person { self.show_full_size(id, window, cx); }
        self.canvas_changed(cx);
        cx.notify();
        Ok(result)
    }

    /// Snaps a finished resize to the same fit as the device inside the dragged bounds.
    #[cfg(target_os = "macos")]
    pub(super) fn snap_sim_size(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(s) = self.canvas_state.sims.get(id).and_then(|v| v.live.as_ref()).map(|s| s.read(cx)) else { return };
        let Some(points) = s.points() else { return };
        let Some(pane) = self.canvas_state.doc.panes.iter().find(|p| p.id == id) else { return };
        let layout = canophy::layout(self.canvas_state.doc.camera, pane);
        let room = device_room(layout.body_size(), layout.scale);
        let Some(fit) = s.fit_at(room, layout.scale) else { return };
        let scale = fit.scale / layout.scale;
        self.set_sim_size(id, sim_pane_size(s.outer_points(points), scale, layout.scale));
        self.solve_layout(Some(id), None, cx);
        self.canvas_changed(cx);
    }

    #[cfg(target_os = "macos")]
    /// Sizes a sim pane to `[w, h]` world px (a pinned pane draws at scale 1, so the same
    /// numbers in screen px).
    fn set_sim_size(&mut self, id: &str, [w, h]: [f32; 2]) {
        let state = &mut self.canvas_state;
        let Some(pane) = state.doc.panes.iter().find(|p| p.id == id) else { return };
        let (rect, pinned) = (canophy::WorldRect { w, h, ..pane.rect }, pane.pinned);
        state.step(canophy::Intent::Place(vec![(id.to_owned(), rect)]));
        if let Some([x, y, ..]) = pinned { state.step(canophy::Intent::Pin { id: id.to_owned(), screen: Some([x, y, w, h]) }); }
    }

    /// Pops a sim pane's device out into its own window, or brings it back.
    #[cfg(target_os = "macos")]
    fn pop_sim(&mut self, id: &str, screen: &Entity<SimScreen>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.canvas_state.sims.get_mut(id) else { return };
        if let Some(handle) = view.popped.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            screen.update(cx, |s, cx| { s.popped = false; cx.notify(); });
            return cx.notify();
        }
        let (name, runtime) = { let d = &screen.read(cx).device; (d.name.clone(), d.runtime.clone()) };
        let owner = window.window_handle().downcast::<AppWindow>().unwrap();
        let app = cx.entity().downgrade();
        let (pane, closed, shown) = (id.to_owned(), id.to_owned(), screen.clone());
        let outer = screen.read(cx).info.as_ref().and_then(|i| i.chrome.as_ref()).map_or([454., 908.], |c| [c.size[0] + 2. * c.pad, c.size[1]]);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(outer[0] * 0.8 + 40.), px(outer[1] * 0.8 + 80.)), cx))),
            ..Default::default()
        };
        let opened_by = owner;
        let id = id.to_owned();
        let screen = screen.clone();
        // Opening draws the window at once, and its helper bar reads this window: open it once
        // this update has ended, or gpui refuses the nested update.
        cx.defer(move |cx| {
            let opened = cx.open_window(options, move |window, cx| {
                window.set_window_title(&format!("{name} · {runtime}"));
                window.on_window_should_close(cx, move |_, cx| {
                    let _ = owner.update(cx, |this, _, cx| {
                        if let Some(view) = this.canvas_state.sims.get_mut(&closed) {
                            view.popped = None;
                            if let Some(s) = &view.live { s.update(cx, |s, cx| { s.popped = false; cx.notify(); }); }
                        }
                        cx.notify();
                    });
                    true
                });
                cx.new(|cx| {
                    // The bar's labels follow the pane's state.
                    let follow = app.upgrade().map(|app| cx.observe(&app, |_, _, cx| cx.notify()));
                    SimWindow { app, pane, screen: shown, _follow: follow }
                })
            });
            let _ = opened_by.update(cx, |this, window, cx| match opened {
                Ok(handle) => {
                    if let Some(view) = this.canvas_state.sims.get_mut(&id) { view.popped = Some(handle); }
                    screen.update(cx, |s, cx| { s.set_room(None); s.popped = true; s.shown = true; s.sync(cx); cx.notify(); });
                    cx.notify();
                }
                Err(e) => this.open_overlay(mods::new_overlay_id(), json!({"kind":"toast","notification":{"title":format!("Can't open a window: {e}")}}), window, cx),
            });
        });
        cx.notify();
    }

    /// A simulator bar's labels for its state: stop a recording, end an annotation,
    /// bring a popped-out device back.
    #[cfg(target_os = "macos")]
    pub(super) fn sim_relabel(&self, id: &str, mut actions: Vec<super::helper_bar::BarAction>, cx: &App) -> Vec<super::helper_bar::BarAction> {
        let Some(screen) = self.canvas_state.sims.get(id).and_then(|v| v.live.as_ref()) else { return actions };
        let s = screen.read(cx);
        for a in &mut actions {
            match a.command.as_str() {
                "canvas.sim_record" if s.recording.is_some() => { a.icon = "icons/square.svg".into(); a.label = "Stop recording".into(); }
                "canvas.sim_annotate" if self.canvas_state.annotations.get(id).is_some_and(|a| a.annotating()) => a.label = "Stop annotating".into(),
                "canvas.sim_pop" if s.popped => a.label = "Bring back".into(),
                _ => {}
            }
        }
        actions
    }

    /// The shared controls below the phone on the canvas or in a tab.
    #[cfg(target_os = "macos")]
    pub(super) fn sim_bottom_bar(&self, pane: &canvas::Pane, layout: &canophy::Layout, cx: &mut Context<Self>) -> Option<Div> {
        let state = &self.canvas_state;
        let id = &pane.id;
        if state.annotations.get(id).is_some_and(|a| a.annotating()) || self.bars_hidden() { return None; }
        let view = state.sims.get(id);
        if view.is_some_and(|view| view.popped.is_some()) { return None; }
        let send = self.kept_annotation_send(id, cx);
        // Shown on a fallback screenshot too: Refresh is how the live view comes back.
        // Docked, the row under the tabs has these buttons.
        let show_controls = !state.doc.docked(id) && (state.bar_hover.as_ref() == Some(id) || state.selected.contains(id))
            && pane.sim().is_some_and(|udid| !udid.is_empty())
            && view.is_some_and(|view| matches!(view.screen, Screen::Shot(_) | Screen::Loading)
                && view.live.as_ref().is_none_or(|s| pane.sim() == Some(s.read(cx).device.udid.as_str())));
        if !show_controls {
            return send.map(|button| super::helper_bar::bar_shell(1.).child(button).occlude());
        }
        let mut actions = sim_device_actions();
        if self.sim_device(pane).is_some_and(|device| device.booted) {
            if pane.sim() == Some(android::PICKER) {
                actions.retain(|a| !matches!(a.command.as_str(), "canvas.sim_record" | "canvas.sim_refresh"));
            } else { actions.push(super::helper_bar::sim_shutdown_action(id)); }
        }
        // A pinned pane keeps its screen size (scale 1), so its bar does too.
        let s = bottom_bar_scale(layout.scale, layout.body[2], actions.len())?;
        let actions = self.sim_relabel(id, actions, cx);
        Some(self.bar(id, actions, s, false, cx).children(send).occlude())
    }

    /// The pop-out's device bar also offers Bring back.
    #[cfg(target_os = "macos")]
    pub(super) fn sim_bar(&self, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.canvas_state.sims.get(id)?.live.as_ref()?;
        let pane = self.canvas_state.doc.panes.iter().find(|p| p.id == id)?;
        let mut actions = sim_device_actions();
        actions.push(pane_actions(pane, None, false, None).into_iter().find(|a| a.command == "canvas.sim_pop")?);
        let actions = self.sim_relabel(id, actions, cx);
        Some(self.bar(id, actions, 1., false, cx).children(self.kept_annotation_send(id, cx)).into_any_element())
    }

    /// `canopy pane tap|swipe|type|press`: an agent's input for a sim pane, in device points.
    fn sim_input(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_os = "macos"))]
        { let _ = (a, window, cx); return self.fail("Live simulators need macOS"); }
        #[cfg(target_os = "macos")]
        {
            let Some(id) = a["pane"].as_str() else { return self.fail("canvas.sim_input needs pane") };
            if !self.canvas_state.doc.panes.iter().any(|p| p.id == id && p.sim().is_some()) { return self.fail(format!("{id} is not a simulator pane")); }
            let Some(screen) = self.canvas_state.sims.get(id).and_then(|v| v.live.clone()) else {
                return self.fail(format!("{id}: the simulator is not booted; boot it with canopy pane open {id} <udid>"));
            };
            let steps = match agent_steps(a, screen.read(cx).points()) { Ok(steps) => steps, Err(e) => return self.fail(e) };
            screen.update(cx, |s, cx| s.agent(steps, cx));
            let _ = window;
            self.answer(Ok(json!({})));
        }
    }

    /// A sim pane's whole body as the canvas card and the panel draw it: the device, Annotate, and
    /// the bottom bar of device actions.
    pub(super) fn sim_card_body(&self, card: &canvas::Pane, layout: canophy::Layout, cx: &mut Context<Self>) -> AnyElement {
        #[cfg(target_os = "macos")]
        let has_row = self.has_device_row(card, cx);
        #[cfg(target_os = "macos")]
        if let Some(view) = self.canvas_state.sims.get(&card.id)
            && let Some(screen) = &view.live
            && view.popped.is_none()
        {
            let room = if has_row { device_room(layout.body_size(), layout.scale) } else { layout.body_size() };
            screen.update(cx, |s, cx| {
                let room = Some(DeviceRoom { room, zoom: layout.scale });
                if s.set_room(room) { cx.notify(); }
            });
        }
        let body = self.sim_body(card, cx);
        #[cfg(not(target_os = "macos"))]
        let _ = layout;
        #[cfg(target_os = "macos")]
        if has_row {
            let body = div().absolute().top_0().left_0().right_0().bottom(px(DEVICE_BAR_ROW * layout.scale)).child(body);
            let body = self.annotate_body(card, body.into_any_element(), layout.body_size(), cx);
            return div().relative().size_full().child(body)
                .when_some(self.sim_bottom_bar(card, &layout, cx), |d, bar| d.child(
                    div().id("sim-device-controls").absolute().bottom(px(12. * layout.scale)).left_0().right_0()
                        .flex().items_center().overflow_x_scroll()
                        .child(bar.flex_none().map(|mut bar| {
                            bar.style().margin.left = Some(Length::Auto);
                            bar.style().margin.right = Some(Length::Auto);
                            bar
                        }))))
                .into_any_element();
        }
        body
    }

    #[cfg(target_os = "macos")]
    fn has_device_row(&self, pane: &canvas::Pane, cx: &App) -> bool {
        self.canvas_state.annotations.contains_key(&pane.id) ||
            self.canvas_state.sims.get(&pane.id).is_some_and(|view|
                view.popped.is_none() && matches!(view.screen, Screen::Shot(_) | Screen::Loading) &&
                    view.live.as_ref().is_none_or(|screen| pane.sim() == Some(screen.read(cx).device.udid.as_str())))
    }

    /// Gives a device's screen the keyboard, when it shows one.
    pub(super) fn focus_sim(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if let Some(screen) = self.canvas_state.sims.get(id).and_then(|view| view.live.clone()) {
            screen.update(cx, |screen, cx| screen.take_keyboard(window, cx));
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (id, window, cx);
    }

    /// The body of a sim pane: its device, or what stands in for it.
    pub(super) fn sim_body(&self, card: &canvas::Pane, cx: &mut Context<Self>) -> AnyElement {
        let id = card.id.clone();
        let name = self.sim_device(card).map_or("the simulator".to_owned(), |d| d.name.clone());
        let center = || div().size_full().flex().flex_col().items_center().justify_center().gap(px(12.)).p(px(16.)).bg(c("canvas"));
        let note = |text: String| div().text_center().text_color(c("muted-foreground")).child(text);
        let button = |label: &'static str, cx: &mut Context<Self>, action: fn(&mut Self, &str, &mut Window, &mut Context<Self>)| {
            let id = id.clone();
            div().id(SharedString::from(format!("sim-{id}-{label}"))).role(gpui::Role::Button).aria_label(label)
                .px(px(12.)).py(px(4.)).rounded(px(ui::RADIUS_SM)).border_1().border_color(c("border")).cursor_pointer()
                .hover(|d| d.bg(c("hover"))).child(label)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| action(this, &id, window, cx)))
        };
        if card.sim().is_some_and(|udid| self.canvas_state.shutting_down_sims.contains(udid)) {
            return center().child(note("Shutting down…".into())).into_any_element();
        }
        let Some(view) = self.canvas_state.sims.get(&id) else { return center().into_any_element() };
        if let Some(p) = view.phone.as_ref().filter(|p| p.pending.is_some()) { return self.android_picker(&id, p, cx); }
        #[cfg(target_os = "macos")]
        if let Some(screen) = view.live.as_ref().filter(|_| matches!(view.screen, Screen::Shot(_) | Screen::Loading)) {
            if view.popped.is_some() {
                return center().child(note(format!("{name} is in its own window"))).child(button("Bring back", cx, |this, id, w, cx| {
                    if let Some(screen) = this.canvas_state.sims.get(id).and_then(|v| v.live.clone()) { this.pop_sim(id, &screen, w, cx); }
                })).into_any_element();
            }
            return div().size_full().bg(c("canvas")).child(AnyView::from(screen.clone()).cached(StyleRefinement::default().size_full())).into_any_element();
        }
        if let Some(picker) = &view.phone { return self.android_picker(&id, picker, cx); }
        match &view.screen {
            Screen::Shot(image) => center().p(px(8.)).child(img(image.clone()).size_full().object_fit(gpui::ObjectFit::Contain)).into_any_element(),
            Screen::Loading => center().into_any_element(),
            Screen::Booting => center().child(note(format!("Opening {name}…"))).into_any_element(),
            Screen::Off => center().child(note(format!("{name} is shut down"))).child(button("Boot", cx, |this, id, w, cx| this.refresh_sim(id, true, w, cx))).into_any_element(),
            Screen::Gone => center().child(note("This simulator no longer exists".into())).child(button("Choose another", cx, |this, id, w, cx| { let _ = this.point_sim(id, None, w, cx); })).into_any_element(),
            Screen::NoXcode => center().child(note("Simulator panes need Xcode on macOS".into())).into_any_element(),
            Screen::Failed(error) => center().child(note(error.clone())).child(button("Try again", cx, |this, id, w, cx| this.refresh_sim(id, false, w, cx))).into_any_element(),
            Screen::Pick(devices) if devices.is_empty() => center().child(note("No simulators. Add one in Xcode's Device Hub.".into())).into_any_element(),
            Screen::Pick(devices) => div().id(SharedString::from(format!("sim-{id}-list"))).size_full().overflow_y_scroll().p(px(4.)).bg(c("canvas"))
                .children(devices.iter().map(|d| {
                    let (pane, udid) = (id.clone(), d.udid.clone());
                    div().id(SharedString::from(format!("sim-{id}-{}", d.udid))).role(gpui::Role::Button).aria_label(d.name.clone())
                        .flex().flex_col().px(px(8.)).py(px(6.)).rounded(px(ui::RADIUS_SM)).cursor_pointer().hover(|s| s.bg(c("hover")))
                        .child(div().text_ellipsis().child(d.name.clone()))
                        .child(div().text_size(px(12.)).text_color(c("muted-foreground")).child(if d.booted { format!("{} · Booted", d.runtime) } else { d.runtime.clone() }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Err(e) = this.point_sim(&pane, Some(Target::Udid(udid.clone())), window, cx) { this.command_error("Choose simulator", &e, window, cx); }
                        }))
                })).into_any_element(),
        }
    }

    /// Whether the simulator shows in its own window, which only macOS has.
    pub(super) fn sim_popped(&self, id: &str) -> bool {
        #[cfg(target_os = "macos")]
        return self.canvas_state.sims.get(id).is_some_and(|v| v.popped.is_some());
        #[cfg(not(target_os = "macos"))]
        { let _ = id; false }
    }

    /// The known device of a sim pane, while it still is the pane's simulator.
    pub(super) fn sim_device(&self, card: &canvas::Pane) -> Option<&Device> {
        self.canvas_state.sims.get(&card.id)?.device.as_ref().filter(|d| card.sim() == Some(d.udid.as_str()))
    }

    /// The header title and detail of a sim pane: name, then runtime and live status.
    pub(super) fn sim_title(&self, card: &canvas::Pane, cx: &App) -> (String, String) {
        if card.sim() == Some(android::PICKER) && self.sim_device(card).is_none() { return ("Android".into(), "Choose a device".into()); }
        let Some(d) = self.sim_device(card) else { return ("Simulator".into(), String::new()) };
        if !d.booted { return (d.name.clone(), format!("{} · Shut down", d.runtime)); }
        #[cfg(target_os = "macos")]
        if let Some(screen) = self.canvas_state.sims.get(&card.id).and_then(|v| v.live.as_ref()) {
            return (d.name.clone(), format!("{} · {}", d.runtime, screen.read(cx).status()));
        }
        let _ = cx;
        (d.name.clone(), d.runtime.clone())
    }

    /// `canopy pane read` for a sim pane: the device, its screen as a fresh PNG, what you and
    /// agents did lately, and how to drive it.
    pub(super) fn sim_read(&self, id: &str, udid: &str, cx: &App) -> String {
        if udid == android::PICKER { return "Android device. Use canvas.sim_android with a pane grant.".into(); }
        let view = self.canvas_state.sims.get(id);
        let device = view.and_then(|v| v.device.as_ref());
        let mut png = view.and_then(|v| v.png.as_ref()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let mut attrs = vec![("udid", udid.to_owned())];
        let mut extra = String::new();
        #[cfg(target_os = "macos")]
        if let Some(screen) = view.and_then(|v| v.live.as_ref()).map(|s| s.read(cx)) {
            let fresh = std::env::temp_dir().join("canopy").join(format!("sim-{id}-now.png"));
            if std::fs::create_dir_all(fresh.parent().unwrap()).is_ok() && screen.save_now(&fresh) { png = fresh.to_string_lossy().into_owned(); }
            attrs.push(("live", (if matches!(screen.live, Live::On { input: true }) { "yes" } else { "no" }).to_owned()));
            if let Some([w, h]) = screen.points() { attrs.push(("points", format!("{w}x{h}"))); }
            if let Some(r) = &screen.recording { attrs.push(("recording", r.path.to_string_lossy().into_owned())); }
            if !screen.log.is_empty() { extra = format!("\n\nRecent activity (local time):\n{}", screen.log.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n")); }
            extra.push_str(&format!("\n\nDrive it in device points (0,0 is the top left): canopy pane tap {id} <x> <y>, canopy pane swipe {id} <x1> <y1> <x2> <y2> [ms], canopy pane type {id} <text>, canopy pane press {id} home|lock|siri|volume-up|volume-down|action."));
        }
        let _ = cx;
        if let Some(d) = device { attrs.extend([("name", d.name.clone()), ("runtime", d.runtime.clone()), ("state", (if d.booted { "booted" } else { "shutdown" }).to_owned())]); }
        if !png.is_empty() { attrs.push(("screenshot", png.clone())); }
        let body = match (udid.is_empty(), device, png.is_empty()) {
            _ if let Some(Screen::Failed(error)) = view.map(|v| &v.screen) => format!("The last refresh failed: {error}"),
            _ if matches!(view.map(|v| &v.screen), Some(Screen::Loading | Screen::Booting)) => "Refreshing; read again in a moment.".to_owned(),
            (true, ..) => "No simulator picked yet.".to_owned(),
            (_, None, _) => "The simulator is not available.".to_owned(),
            (_, Some(d), false) => format!("{} ({}). The screenshot file shows its screen.{extra}", d.name, d.runtime),
            (_, Some(d), true) => format!("{} ({}) has no screenshot yet. Boot it and show it with: canopy pane open {id} {udid}", d.name, d.runtime),
        };
        let attrs: Vec<(&str, &str)> = attrs.iter().map(|(k, v)| (*k, v.as_str())).collect();
        canvas::envelope(id, "sim", &attrs, &body)
    }
}

/// An agent's input request as steps, checked against the screen size in points.
#[cfg(target_os = "macos")]
fn agent_steps(a: &Value, points: Option<[f32; 2]>) -> Result<Vec<AgentStep>, String> {
    use crate::sim_live::Input;
    let [w, h] = points.ok_or("the screen size is not known yet; try again in a moment")?;
    let num = |key: &str| a[key].as_f64().ok_or_else(|| format!("canvas.sim_input: {key} must be a number"));
    let at = |x: f64, y: f64| -> Result<[f64; 2], String> {
        if !(0.0..=w as f64).contains(&x) || !(0.0..=h as f64).contains(&y) { return Err(format!("({x}, {y}) is outside the {w}x{h} point screen")); }
        Ok([x / w as f64, y / h as f64])
    };
    match a["action"].as_str().unwrap_or_default() {
        "tap" => {
            let (x, y) = (num("x")?, num("y")?);
            let p = at(x, y)?;
            Ok(vec![AgentStep::Input(Input::Gesture { ms: 60, from: p, to: p }), AgentStep::Note(format!("tapped ({x}, {y})"))])
        }
        "swipe" => {
            let (x1, y1, x2, y2) = (num("x1")?, num("y1")?, num("x2")?, num("y2")?);
            let (from, to) = (at(x1, y1)?, at(x2, y2)?);
            let ms = a["ms"].as_u64().unwrap_or(300).clamp(50, 5000);
            Ok(vec![AgentStep::Input(Input::Gesture { ms, from, to }), AgentStep::Note(format!("swiped from ({x1}, {y1}) to ({x2}, {y2}) in {ms} ms"))])
        }
        "type" => {
            let text = a["text"].as_str().filter(|t| !t.is_empty()).ok_or("canvas.sim_input: type needs text")?;
            let (_, skipped) = crate::sim_live::type_text(text);
            if skipped > 0 { return Err(format!("{skipped} characters can't be typed on a US hardware keyboard; paste them instead")); }
            Ok(vec![AgentStep::Type(text.to_owned())])
        }
        "press" => {
            let button = a["button"].as_str().unwrap_or_default();
            if !crate::sim_live::BUTTONS.iter().any(|(n, ..)| *n == button) {
                return Err(format!("unknown button {button:?}; use one of: {}", crate::sim_live::BUTTONS.iter().map(|b| b.0).collect::<Vec<_>>().join(", ")));
            }
            Ok(vec![AgentStep::Press(button.to_owned())])
        }
        other => Err(format!("canvas.sim_input: unknown action {other:?} (tap, swipe, type or press)")),
    }
}

/// A sim pane's device in its own window, with the pane's helper bar along the bottom.
#[cfg(target_os = "macos")]
pub(super) struct SimWindow {
    app: WeakEntity<AppWindow>,
    pane: String,
    screen: Entity<SimScreen>,
    _follow: Option<Subscription>,
}

#[cfg(target_os = "macos")]
impl Render for SimWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = self.app.update(cx, |app, cx| app.sim_bar(&self.pane, cx)).ok().flatten();
        div().size_full().flex().flex_col().bg(c("canvas")).text_color(c("foreground")).font_family(".SystemUIFont")
            .child(div().flex_1().min_h_0().child(AnyView::from(self.screen.clone())))
            .when_some(bar, |d, bar| d.child(div().flex().justify_center().pb(px(12.)).child(bar)))
    }
}

#[cfg(test)]
#[cfg(target_os = "macos")]
mod tests {
    use super::{AgentStep, agent_steps, bottom_bar_scale, device_room, sim_pane_size};
    use crate::sim_live::{Input, fit};
    use serde_json::json;

    fn inputs(steps: &[AgentStep]) -> Vec<Input> {
        steps.iter().filter_map(|s| if let AgentStep::Input(i) = s { Some(*i) } else { None }).collect()
    }

    #[test]
    fn pane_size_keeps_the_requested_device_scale_after_fit() {
        let points = [402., 874.];
        let scale = 0.75;
        for z in [0.5, 1., 2.] {
            let [w, h] = sim_pane_size(points, scale, z);
            let room = device_room([w * z - 2., (h - crate::canvas::HEADER) * z - 2.], z);
            assert!((fit(room, points, None, super::super::sim_screen::MARGIN * z).scale - scale * z).abs() < 1e-4);
        }
    }

    #[test]
    fn device_scale_follows_canvas_zoom() {
        let points = [402., 874.];
        let margin = super::super::sim_screen::MARGIN;
        let [w, h] = [330., 680.];
        let expected = fit(device_room([w, h], 1.), points, None, margin).scale;
        for zoom in [0.5, 1., 2.] {
            let room = device_room([w * zoom, h * zoom], zoom);
            let scale = fit(room, points, None, margin * zoom).scale;
            assert!((scale / zoom - expected).abs() < 1e-4);
        }
    }

    #[test]
    fn bottom_bar_scale_fits_available_width() {
        assert_eq!(bottom_bar_scale(1., 400., 5), Some(1.));
        assert_eq!(bottom_bar_scale(2., 400., 5), Some(2.));
        let s = bottom_bar_scale(1., 100., 5).unwrap();
        assert!(s >= 0.5 && (5. * 24. + 4. * 2. + 2. * 2.) * s + 2. <= 84.);
        assert_eq!(bottom_bar_scale(1., 84., 5), Some(0.5));
        assert_eq!(bottom_bar_scale(1., 83., 5), None);
        assert_eq!(bottom_bar_scale(1., 50., 5), None);
    }

    #[test]
    fn agent_points_map_to_the_screen() {
        let pts = Some([402., 874.]);
        let tap = agent_steps(&json!({"action":"tap","x":201,"y":437}), pts).unwrap();
        assert_eq!(inputs(&tap), [Input::Gesture { ms: 60, from: [0.5, 0.5], to: [0.5, 0.5] }]);
        assert_eq!(agent_steps(&json!({"action":"tap","x":500,"y":10}), pts).err().unwrap(), "(500, 10) is outside the 402x874 point screen");
        let swipe = agent_steps(&json!({"action":"swipe","x1":0,"y1":0,"x2":402,"y2":874,"ms":100}), pts).unwrap();
        assert_eq!(inputs(&swipe), [Input::Gesture { ms: 100, from: [0., 0.], to: [1., 1.] }]);
        assert!(agent_steps(&json!({"action":"type","text":"héllo"}), pts).unwrap_err().starts_with("1 characters"));
        assert!(agent_steps(&json!({"action":"press","button":"menu"}), pts).unwrap_err().starts_with("unknown button"));
        assert!(agent_steps(&json!({"action":"tap","x":1,"y":1}), None).is_err());
    }
}

fn set_screen(view: &mut SimView, screen: Screen, cx: &mut App) {
    if let Screen::Shot(old) = std::mem::replace(&mut view.screen, screen) { drop_shot(old, cx); }
}

/// Frees a replaced screenshot's texture once this window update ends.
fn drop_shot(image: Arc<RenderImage>, cx: &mut App) {
    cx.defer(move |cx| cx.drop_image(image, None));
}

/// Runs on every OS: CI tests Linux, where the macOS-only tests above do not build.
#[cfg(test)]
mod reply_tests {
    use super::{Device, opened_reply, sim};
    use serde_json::json;

    #[test]
    fn newer_open_cancels_the_old_reply_and_device_selection_clears_the_url() {
        use super::{Pending, Target, Waiter};
        use std::sync::mpsc;

        let (first, first_reply) = mpsc::channel();
        let (second, second_reply) = mpsc::channel();
        let (read, read_reply) = mpsc::channel();
        let first_url = sim::Url::parse("http://127.0.0.1:8000/first").unwrap();
        let second_url = sim::Url::parse("http://127.0.0.1:8000/second").unwrap();
        let mut pending = Pending {
            target: Some(Target::Udid("first-device".into())),
            url: Some(first_url),
            waiting: vec![Waiter::Opened { tx: first, reply: json!({}) }, Waiter::Read(read)],
            ..Pending::default()
        };

        pending.replace(pending.target.clone(), Some(second_url));
        assert_eq!(first_reply.try_recv().unwrap()["error"], "the simulator open was superseded");
        assert_eq!(pending.url.as_ref().unwrap().as_str(), "http://127.0.0.1:8000/second");
        pending.waiting.push(Waiter::Opened { tx: second, reply: json!({}) });

        pending.replace(Some(Target::Udid("second-device".into())), None);
        assert_eq!(second_reply.try_recv().unwrap()["error"], "the simulator open was superseded");
        assert!(matches!(&pending.target, Some(Target::Udid(udid)) if udid == "second-device"));
        assert!(pending.url.is_none());
        assert_eq!(pending.waiting.len(), 1);
        assert_eq!(read_reply.try_recv(), Err(mpsc::TryRecvError::Empty));
    }

    #[test]
    fn opened_reply_reports_the_device_and_drops_a_stale_screenshot() {
        let device = Device { udid: "U".into(), name: "iPhone 17".into(), runtime: "iOS 26.5".into(), booted: true, last_used: String::new(), device_type: String::new() };
        let png = Ok(Some(std::path::PathBuf::from("/tmp/s.png")));
        let url = sim::Url::parse("http://127.0.0.1:8000/").unwrap();
        let base = json!({"pane":"p3","wired":true});
        assert_eq!(opened_reply(base.clone(), &png, Some(&device), Some(&url)),
            json!({"pane":"p3","wired":true,"udid":"U","name":"iPhone 17","runtime":"iOS 26.5","state":"booted","url":"http://127.0.0.1:8000/"}));
        assert_eq!(opened_reply(base.clone(), &png, Some(&device), None)["screenshot"], "/tmp/s.png");
        assert_eq!(opened_reply(base.clone(), &Err("No simulator is booted".into()), None, Some(&url)), json!({"error":"No simulator is booted"}));
        assert_eq!(opened_reply(base, &Ok(None), None, None), json!({"error":"The simulator is not available"}));
    }
}
