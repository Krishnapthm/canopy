//! Android phones in a Simulator pane: the device picker, pairing over Wi-Fi, the phones used
//! before, connecting and cutting off. src/android/ does the talking. See
//! docs/site/content/simulator.md.
use super::*;
use android::{Cancel, Known, Link, Nearby, Phone, Seen, Session, State, Tools};
use gpui_base::input::{InputEvent, InputState};

/// What every picker shows about phones. It listens to adb only while a picker is open.
#[derive(Default)]
pub(in crate::window) struct Hub { tools: Option<Tools>, phones: Vec<Phone>, nearby: Vec<Nearby>, watch: Option<Watch> }

struct Watch { cancel: Cancel, _task: Task<()> }
impl Drop for Watch { fn drop(&mut self) { self.cancel.cancel(); } }

/// The pairing form in one picker.
pub(in crate::window::canvas_view) struct Pairing {
    code: Entity<InputState>,
    address: Entity<InputState>,
    step: Step,
    cancel: Cancel,
    _enter: Subscription,
    _task: Option<Task<()>>,
}
impl Drop for Pairing { fn drop(&mut self) { self.cancel.cancel(); } }

enum Step {
    Form,
    /// The code is to be shown as soon as adb is found ([`AppWindow::show_pairing_code`]).
    Asked,
    Waiting,
    Scan(Arc<RenderImage>),
}

/// Where shared.json keeps the phones used before, and how many.
const KNOWN: &str = "phones";
const MAX_KNOWN: usize = 12;
/// Set once the user has dismissed the line that explains the switch.
const EXPLAINED: &str = "sim.explained";

fn known() -> Vec<Known> { mods::shared(KNOWN).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default() }

fn remember(phone: &Phone) {
    let last_used = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let mut all = known();
    all.retain(|k| k.serial != phone.serial);
    all.insert(0, Known { serial: phone.serial.clone(), name: phone.name.clone(), link: phone.link, last_used });
    all.truncate(MAX_KNOWN);
    mods::set_shared(KNOWN.into(), json!(all));
}

fn link(link: Link) -> &'static str { match link { Link::Usb => "USB", Link::Wifi => "Wi-Fi" } }

/// A row of the picker: the device, what to say about it, and whether it can be chosen.
fn phone_rows(phones: &[Phone], known: &[Known], nearby: &[Nearby], wireless: bool) -> Vec<(String, String, String, bool)> {
    let mut rows: Vec<_> = phones.iter().map(|p| {
        let (say, ready) = match p.state {
            State::Ready if p.link == Link::Wifi && !wireless => ("Wi-Fi phones are turned off in Settings", false),
            State::Ready => (link(p.link), true),
            State::Unauthorized => ("Unlock the phone and tap Allow", false),
            State::Offline => ("Not answering: plug it in again", false),
            State::Forbidden => ("No permission to use USB: add adb's udev rules", false),
            State::Unencrypted => ("Unencrypted connection: pair it over Wi-Fi, or use USB", false),
        };
        (p.serial.clone(), p.name.clone(), say.to_owned(), ready)
    }).collect();
    for k in known.iter().filter(|k| !phones.iter().any(|p| p.serial == k.serial)) {
        let near = wireless && nearby.iter().any(|n| !n.pairing && n.serial() == Some(&k.serial));
        rows.push((k.serial.clone(), k.name.clone(), if near { "Nearby on Wi-Fi" } else { "Not nearby" }.to_owned(), near));
    }
    rows
}

impl AppWindow {
    // ---- Finding phones ----

    fn picking(&self) -> bool { self.canvas_state.sims.values().any(|v| matches!(v.screen, Screen::Pick(_))) }

    /// Starts listening for phones while a picker is open, and stops when the last one closes.
    pub(super) fn sync_hub(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.picking() { return self.rest_hub(); }
        // A test never talks to the adb and the phones of the computer it runs on.
        if cfg!(test) || self.canvas_state.phones.watch.is_some() { return; }
        let (person, cancel) = (self.person.clone(), Cancel::default());
        let watching = cancel.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let tools = cx.background_executor().spawn(async move { Tools::find(&person) }).await;
            let adb = tools.adb.clone();
            let found = this.update_in(cx, |this, window, cx| {
                this.canvas_state.phones.tools = Some(tools);
                let asked: Vec<String> = this.canvas_state.sims.iter()
                    .filter(|(_, v)| v.pairing.as_ref().is_some_and(|f| matches!(f.step, Step::Asked))).map(|(id, _)| id.clone()).collect();
                for pane in asked { this.pair_scan(&pane, window, cx); }
                cx.notify();
            });
            if found.is_err() { return; }
            let Ok(adb) = adb else { return };
            let (tx, rx) = async_channel::unbounded();
            android::watch(adb, tx, watching);
            while let Ok(seen) = rx.recv().await {
                let updated = this.update(cx, |this, cx| {
                    let hub = &mut this.canvas_state.phones;
                    match seen { Seen::Phones(phones) => hub.phones = phones, Seen::Nearby(nearby) => hub.nearby = nearby }
                    cx.notify();
                });
                if updated.is_err() { break; }
            }
        });
        self.canvas_state.phones.watch = Some(Watch { cancel, _task: task });
    }

    pub(super) fn rest_hub(&mut self) {
        if !self.picking() { self.canvas_state.phones = Hub::default(); }
    }

    // ---- Connecting ----

    /// Connects the phone a pane is set to and shows it.
    pub(super) fn connect_phone(&mut self, pane: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.device_of(pane).map(str::to_owned) else { return };
        let Id::Android(serial) = Id::parse(&id) else { return };
        let (serial, person) = (serial.to_owned(), self.person.clone());
        let killed = self.sim_control_of(&id) == device::Control::Killed;
        let view = self.new_sim_view(pane);
        if killed {
            if !matches!(view.screen, Screen::Killed(_)) { set_screen(view, Screen::Killed(CUT_OFF.into()), cx); }
            let pending = std::mem::take(&mut view.pending);
            self.answer_waiters(pane, pending, &Err(CUT_OFF.into()), None, cx);
            return cx.notify();
        }
        set_screen(view, Screen::Booting, cx);
        cx.notify();
        if view._task.is_some() { return; }
        let (pane, revision) = (pane.to_owned(), view.revision);
        view._task = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx.background_executor().spawn(async move { Session::open(&person, &serial) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(view) = this.canvas_state.sims.get_mut(&pane) else { return };
                view._task = None;
                if view.revision == revision { this.phone_found(&pane, &id, found, window, cx) } else { this.refresh_sim(&pane, true, window, cx) }
            });
        }));
        self.sync_hub(window, cx);
    }

    fn phone_found(&mut self, pane: &str, id: &str, found: Result<Session, String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.canvas_state.sims.get_mut(pane) else { return };
        let pending = std::mem::take(&mut view.pending);
        let result = found.map(|session| {
            remember(&session.phone);
            view.device = Some(Device {
                udid: id.to_owned(), name: session.name.clone(), runtime: session.release.clone(),
                booted: true, last_used: String::new(), device_type: String::new(),
            });
            let old = view.session.replace(session);
            set_screen(view, if cfg!(target_os = "macos") { Screen::Live } else { Screen::Failed("Connected. The live picture needs macOS for now; a wired agent can still read logs and run apps.".into()) }, cx);
            old
        });
        let result = match result {
            Ok(old) => {
                #[cfg(target_os = "macos")]
                self.attach_live(pane, window, cx);
                if let Some(old) = old { old.cancel.cancel(); }
                Ok(None)
            }
            Err(error) => { set_screen(view, Screen::Failed(error.clone()), cx); Err(error) }
        };
        #[cfg(not(target_os = "macos"))]
        let _ = window;
        let device = self.canvas_state.sims.get(pane).and_then(|v| v.device.clone());
        self.answer_waiters(pane, pending, &result, device.as_ref(), cx);
        cx.notify();
    }

    /// The mirror ended by itself: unplugged, out of range, or refused.
    #[cfg(target_os = "macos")]
    pub(super) fn phone_dropped(&mut self, pane: &str, reason: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.device_of(pane).map(str::to_owned) else { return };
        let Some(view) = self.canvas_state.sims.get_mut(pane) else { return };
        let steady = view.live.as_ref().is_some_and(|s| s.read(cx).was_steady());
        if let Some(session) = view.session.take() { session.cancel.cancel(); }
        set_screen(view, Screen::Failed(reason.to_owned()), cx);
        self.reset_access(&id);
        if steady && self.person.simulator_android_reconnect { self.connect_phone(pane, window, cx); }
        cx.notify();
    }

    /// `canvas.sim_reconnect`: mirrors every phone again, so changed picture settings apply.
    pub(super) fn reconnect_phones(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panes: Vec<String> = self.canvas_state.sims.iter().filter(|(_, v)| v.session.is_some()).map(|(id, _)| id.clone()).collect();
        for pane in panes { self.connect_phone(&pane, window, cx); }
    }

    // ---- Cutting off ----

    /// Ends everything Canopy runs on a phone, then has the phone turn debugging off
    /// (`simulator.android.kill`). `kill_device` has already refused agents.
    pub(super) fn kill_phone(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Id::Android(serial) = Id::parse(id) else { return };
        let (how, person, serial, panes) = (self.person.simulator_android_kill, self.person.clone(), serial.to_owned(), self.panes_of(id));
        self.forget_annotations(&panes, cx);
        let mut session = None;
        #[cfg(target_os = "macos")]
        let mut recordings = vec![];
        for pane in &panes {
            let Some(view) = self.canvas_state.sims.get_mut(pane) else { continue };
            view.revision += 1;
            view._task = None;
            #[cfg(target_os = "macos")]
            {
                view._events = None;
                if let Some(screen) = view.live.take() {
                    screen.update(cx, |s, cx| {
                        recordings.extend(s.finish_recording(By::You, cx));
                        s.shown = false;
                        s.stop(cx);
                    });
                }
                if let Some(handle) = view.popped.take() { let _ = handle.update(cx, |_, window, _| window.remove_window()); }
            }
            if let Some(open) = view.session.take() { open.cancel.cancel(); session = Some(open); }
            set_screen(view, Screen::Killed("Disconnecting the phone…".into()), cx);
            let pending = std::mem::take(&mut view.pending);
            self.answer_waiters(pane, pending, &Err(CUT_OFF.into()), None, cx);
        }
        let id = id.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_executor().spawn(async move {
                match session.map_or_else(|| Session::open(&person, &serial), Ok) {
                    Ok(session) => session.kill(how),
                    Err(_) if how == device::Kill::Connection => Ok(()),
                    Err(_) => Err("Agents are cut off. Canopy could not reach the phone, so debugging may still be on: turn it off in the phone's Developer options.".into()),
                }
            }).await;
            let say = match (&done, how) {
                (Err(error), _) => error.clone(),
                (Ok(()), device::Kill::Phone) => "Disconnected, and debugging is off on the phone. To use it again, turn USB or Wireless debugging back on in its Developer options, then unlock.".to_owned(),
                (Ok(()), device::Kill::Connection) => "Disconnected from Canopy. Debugging is still on, so other programs can reach the phone.".to_owned(),
            };
            let _ = this.update(cx, |this, cx| {
                for pane in this.panes_of(&id) {
                    if let Some(view) = this.canvas_state.sims.get_mut(&pane) && matches!(view.screen, Screen::Killed(_)) { set_screen(view, Screen::Killed(say.clone()), cx); }
                }
                cx.notify();
            });
            #[cfg(target_os = "macos")]
            for saved in recordings {
                let event = saved.await;
                let _ = this.update_in(cx, |this, window, cx| if let Some(pane) = panes.first() { this.sim_event(pane, &event, window, cx) });
            }
        }).detach();
    }

    // ---- Pairing ----

    fn open_pairing(&mut self, pane: &str, window: &mut Window, cx: &mut Context<Self>) {
        let code = cx.new(|cx| InputState::new(window, cx).placeholder("Six digits"));
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("192.168.1.20:37123"));
        let id = pane.to_owned();
        let enter = cx.subscribe_in(&code, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) { this.pair_code(&id, window, cx); }
        });
        code.update(cx, |input, cx| input.focus(window, cx));
        let Some(view) = self.canvas_state.sims.get_mut(pane) else { return };
        view.pairing = Some(Pairing { code, address, step: Step::Form, cancel: Cancel::default(), _enter: enter, _task: None });
        cx.notify();
    }

    /// Opens a pane's pairing form at the QR code, for a command. The scan stays the user's, so it
    /// connects nothing by itself.
    pub(in crate::window::canvas_view) fn show_pairing_code(&mut self, pane: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.canvas_state.sims.get(pane).is_some_and(|v| v.pairing.is_some()) { return; }
        self.open_pairing(pane, window, cx);
        let Some(form) = self.pairing(pane) else { return };
        form.step = Step::Asked;
        self.pair_scan(pane, window, cx);
    }

    fn pair_code(&mut self, pane: &str, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = self.waiting_phone();
        let Some(form) = self.canvas_state.sims.get(pane).and_then(|v| v.pairing.as_ref()) else { return };
        let code: String = form.code.read(cx).value().chars().filter(|c| !c.is_whitespace()).collect();
        let typed = form.address.read(cx).value().trim().to_owned();
        let Some(address) = Some(typed).filter(|a| !a.is_empty()).or(waiting) else {
            return self.command_error("Pair", "Type the address shown next to the code on the phone", window, cx);
        };
        self.pair_with(pane, window, cx, move |adb, _, cancel| android::pair(adb, &address, &code, cancel));
    }

    fn pair_scan(&mut self, pane: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.pair_with(pane, window, cx, |adb, show, cancel| android::pair_qr(adb, move |picture| { let _ = show.send_blocking(picture); }, cancel));
    }

    /// The only phone on the network waiting to be paired, so its address need not be typed.
    fn waiting_phone(&self) -> Option<String> {
        let mut waiting = self.canvas_state.phones.nearby.iter().filter(|n| n.pairing);
        waiting.next().filter(|_| waiting.next().is_none()).map(|n| n.address.clone())
    }

    /// Runs one way of pairing, then shows the phone.
    fn pair_with(&mut self, pane: &str, window: &mut Window, cx: &mut Context<Self>, how: impl FnOnce(&android::Adb, async_channel::Sender<image::RgbaImage>, &Cancel) -> Result<Option<String>, String> + Send + 'static) {
        let Some(Ok(adb)) = self.canvas_state.phones.tools.as_ref().map(|t| t.adb.clone()) else { return };
        let Some(form) = self.canvas_state.sims.get_mut(pane).and_then(|v| v.pairing.as_mut()).filter(|f| matches!(f.step, Step::Form | Step::Asked)) else { return };
        form.step = Step::Waiting;
        form.cancel = Cancel::default();
        let (cancel, pane) = (form.cancel.clone(), pane.to_owned());
        form._task = Some(cx.spawn_in(window, async move |this, cx| {
            let (show, shown) = async_channel::bounded(1);
            let job = cx.background_executor().spawn(async move {
                let serial = how(&adb, show, &cancel)?;
                android::after_pairing(&adb, serial.as_deref(), &cancel)
            });
            // One picture for each code; the channel closes when there are no more.
            while let Ok(picture) = shown.recv().await {
                let _ = this.update(cx, |this, cx| if let Some(form) = this.pairing(&pane) {
                    let next = Step::Scan(Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(picture)])));
                    if let Step::Scan(old) = std::mem::replace(&mut form.step, next) { drop_shot(old, cx); }
                    cx.notify();
                });
            }
            let result = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(phone) => {
                        this.close_pairing(&pane, cx);
                        if let Err(e) = this.point_sim(&pane, Some(Target::Udid(Id::android(&phone.serial))), window, cx) { this.command_error("Pair", &e, window, cx); }
                    }
                    Err(error) => {
                        if let Some(form) = this.pairing(&pane) && let Step::Scan(qr) = std::mem::replace(&mut form.step, Step::Form) { drop_shot(qr, cx); }
                        this.command_error("Pair", &error, window, cx);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn pairing(&mut self, pane: &str) -> Option<&mut Pairing> { self.canvas_state.sims.get_mut(pane)?.pairing.as_mut() }

    pub(super) fn close_pairing(&mut self, pane: &str, cx: &mut App) {
        let Some(mut form) = self.canvas_state.sims.get_mut(pane).and_then(|v| v.pairing.take()) else { return };
        if let Step::Scan(qr) = std::mem::replace(&mut form.step, Step::Form) { drop_shot(qr, cx); }
    }

    // ---- The picker ----

    /// The devices to choose from: simulators, phones, and pairing a new one.
    pub(super) fn device_picker(&self, pane: &str, devices: &[Device], cx: &mut Context<Self>) -> AnyElement {
        let muted = || c("muted-foreground");
        let heading = |title: &str, aside: &str| div().flex().items_center().gap(px(6.)).px(px(8.)).pt(px(10.)).pb(px(4.)).text_size(px(12.))
            .child(div().text_color(c("foreground")).child(title.to_owned()))
            .children((!aside.is_empty()).then(|| div().text_color(muted()).child(aside.to_owned())));
        let note = |text: String| div().px(px(8.)).py(px(4.)).text_size(px(12.)).text_color(muted()).child(text);
        let row = |id: String, name: String, say: String, ready: bool, cx: &mut Context<Self>| {
            let (pane, udid) = (pane.to_owned(), id.clone());
            div().id(SharedString::from(format!("sim-{pane}-{id}"))).role(gpui::Role::Button).aria_label(name.clone())
                .flex().flex_col().px(px(8.)).py(px(6.)).rounded(px(ui::RADIUS_SM))
                .child(div().text_ellipsis().text_color(c(if ready { "foreground" } else { "muted-foreground" })).child(name))
                .child(div().text_size(px(12.)).text_color(muted()).child(say))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when(ready, |d| d.cursor_pointer().hover(|s| s.bg(c("hover"))).on_click(cx.listener(move |this, _, window, cx| {
                    this.run("canvas.sim_point", json!({"pane": pane, "udid": udid}), window, cx);
                })))
        };
        let mut list = div().id(SharedString::from(format!("sim-{pane}-list"))).size_full().overflow_y_scroll().p(px(4.)).bg(c("canvas"));
        // While pairing, the code is what matters: a long list of simulators would push it out of sight.
        let pairing = self.canvas_state.sims.get(pane).is_some_and(|v| v.pairing.is_some());
        if pairing {
        } else if sim::available() {
            list = list.child(heading("iOS simulators", ""));
            if devices.is_empty() { list = list.child(note("None yet. Add one in Xcode's Device Hub.".into())); }
            for d in devices {
                let say = if d.booted { format!("{} · Booted", d.runtime) } else { d.runtime.clone() };
                list = list.child(row(d.udid.clone(), d.name.clone(), say, true, cx));
            }
        } else if cfg!(target_os = "macos") {
            list = list.child(heading("iOS simulators", "")).child(note("Install Xcode to use them.".into()));
        }
        list = list.child(heading("Android phones", "Experimental"));
        let hub = &self.canvas_state.phones;
        let Some(tools) = &hub.tools else { return list.child(note("Looking…".into())).into_any_element() };
        if let Err(missing) = &tools.adb { return list.child(note(missing.clone())).into_any_element(); }
        let wireless = self.person.simulator_android_wireless;
        let rows = phone_rows(&hub.phones, &known(), &hub.nearby, wireless);
        if let Err(missing) = &tools.scrcpy { list = list.child(note(missing.clone())); }
        else if rows.is_empty() && !pairing {
            list = list.child(note("On the phone, open Developer options, turn on USB debugging and plug it in.".into()));
        }
        for (serial, name, say, ready) in rows { list = list.child(row(Id::android(&serial), name, say, ready && tools.scrcpy.is_ok(), cx)); }
        if wireless {
            list = list.child(match self.canvas_state.sims.get(pane).and_then(|v| v.pairing.as_ref()) {
                Some(form) => self.pairing_form(pane, form, cx),
                None => div().px(px(8.)).pt(px(8.)).flex().child(phone_button(pane, "Pair over Wi-Fi", cx, Self::open_pairing)).into_any_element(),
            });
        }
        list.into_any_element()
    }

    fn pairing_form(&self, pane: &str, form: &Pairing, cx: &mut Context<Self>) -> AnyElement {
        let note = |text: &str| div().text_size(px(12.)).text_color(c("muted-foreground")).child(text.to_owned());
        let field = |label: &'static str, input: &Entity<InputState>| div().flex().flex_col().gap(px(4.)).child(note(label))
            .child(div().px(px(8.)).py(px(5.)).rounded(px(ui::RADIUS_SM)).border_1().border_color(c("border")).child(gpui_base::Input::new(input)));
        let body = div().flex().flex_col().gap(px(10.)).p(px(8.)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        // Said before the scan: that is when the user lets the phone in.
        let agents: Vec<String> = crate::wire::neighbors(&self.canvas_state.doc.wires, pane).iter().filter(|w| self.live.contains_key(*w)).map(|w| self.terminal_name(w)).collect();
        let body = body.children((!agents.is_empty()).then(|| note(&format!("Wired to {}, which will be able to see the phone's screen.", agents.join(", ")))));
        let cancel = |cx: &mut Context<Self>| phone_button(pane, "Cancel", cx, |this, pane, _, cx| { this.close_pairing(pane, cx); cx.notify(); });
        match &form.step {
            Step::Asked | Step::Waiting => body.child(note("Waiting for the phone…")).child(div().flex().child(cancel(cx))),
            Step::Scan(qr) => body.child(note("On the phone, open Wireless debugging and tap Pair device with QR code."))
                .child(img(qr.clone()).w_full().h(px(220.)).object_fit(ObjectFit::Contain)).child(div().flex().child(cancel(cx))),
            Step::Form => {
                let waiting = self.waiting_phone();
                body.child(note("On the phone, open Wireless debugging and tap Pair device with pairing code. Use the same Wi-Fi, one you trust."))
                    .child(field("Code", &form.code))
                    // A phone found by itself needs only its code.
                    .map(|d| match waiting { Some(address) => d.child(note(&format!("Found a phone at {address}"))), None => d.child(field("Address", &form.address)) })
                    .child(div().flex().gap(px(6.)).child(phone_button(pane, "Pair", cx, Self::pair_code)).child(phone_button(pane, "Show QR code", cx, Self::pair_scan)).child(cancel(cx)))
            }
        }.into_any_element()
    }

    /// The line over the first device shown, until it is dismissed.
    pub(super) fn sim_explainer(&self, pane: &canvas::Pane, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.device_of(&pane.id)?;
        if mods::shared(EXPLAINED).is_some() || self.canvas_state.sims.get(&pane.id).is_some_and(|v| matches!(v.screen, Screen::Killed(_))) { return None; }
        Some(div().absolute().top(px(8.)).left(px(8.)).right(px(8.)).p(px(10.)).flex().flex_col().gap(px(8.)).occlude()
            .rounded(px(ui::RADIUS_SM)).border_1().border_color(c("border")).bg(c("popover")).text_size(px(12.)).text_color(c("foreground"))
            .child("An agent wired to this pane can see the screen, messages included. Act in the header lets it tap and type. The plug beside it cuts the device off at once.")
            .child(div().flex().child(phone_button(&pane.id, "Got it", cx, |_, _, _, cx| { mods::set_shared(EXPLAINED.into(), json!(true)); cx.notify(); })))
            .into_any_element())
    }
}

/// What a cut off device answers.
const CUT_OFF: &str = "You cut this phone off. Unlock it to connect again.";

/// The pane's plain bordered button.
pub(super) fn phone_button(pane: &str, label: &'static str, cx: &mut Context<AppWindow>, action: fn(&mut AppWindow, &str, &mut Window, &mut Context<AppWindow>)) -> gpui::Stateful<Div> {
    let id = pane.to_owned();
    div().id(SharedString::from(format!("sim-{id}-{label}"))).role(gpui::Role::Button).aria_label(label).flex_none()
        .px(px(12.)).py(px(4.)).rounded(px(ui::RADIUS_SM)).border_1().border_color(c("border")).cursor_pointer()
        .hover(|d| d.bg(c("hover"))).child(label)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| action(this, &id, window, cx)))
}

#[cfg(test)]
mod tests {
    use super::{Known, Link, Nearby, Phone, State, phone_rows};

    #[test]
    fn picker_rows_offer_only_phones_that_can_connect() {
        let phone = |serial: &str, link, state| Phone { serial: serial.into(), name: serial.into(), link, state, address: String::new(), transport: 1 };
        let phones = [phone("A", Link::Usb, State::Ready), phone("B", Link::Wifi, State::Ready), phone("C", Link::Wifi, State::Unencrypted)];
        let known = ["A", "D", "E"].map(|s| Known { serial: s.into(), name: s.into(), link: Link::Wifi, last_used: 0 });
        let nearby = [Nearby { instance: "adb-D-x1".into(), address: "192.168.1.2:4".into(), pairing: false }];
        let ready = |wireless| phone_rows(&phones, &known, &nearby, wireless).into_iter().filter(|r| r.3).map(|r| r.0).collect::<Vec<_>>();
        assert_eq!(ready(true), ["A", "B", "D"]);
        assert_eq!(ready(false), ["A"]);
        assert_eq!(phone_rows(&phones, &known, &nearby, true).len(), 5, "a known phone that is connected is listed once");
    }
}
