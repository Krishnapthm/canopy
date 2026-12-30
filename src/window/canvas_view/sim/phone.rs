use super::*;
use android::{
    Phone, Session, Setup,
    tools::{Access, Operation},
};
pub(in crate::window::canvas_view) struct Picker {
    pub(super) session: Option<Session>,
    setup: Setup,
    phones: Vec<Phone>,
    pub(in crate::window::canvas_view) grants: Vec<(String, Access)>,
    focus: FocusHandle,
    entry: String,
    pub(super) pending: Option<PendingTool>,
    busy: bool,
    pub(super) qr: Option<Arc<RenderImage>>,
}
impl AppWindow {
    pub(super) fn android_setup(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let p = self.person.clone();
        let pane = id.to_owned();
        self.forget_annotations(std::slice::from_ref(&pane), cx);
        self.forget_sims(std::slice::from_ref(&pane), cx);
        let view = self.new_sim_view(id);
        view._task = Some(cx.spawn_in(window, async move |this, cx| {
            let setup = cx.background_executor().spawn(async move { android::probe(&p) }).await;
            let _ = this.update_in(cx, |this, _, cx| {
                let Some(view) = this.canvas_state.sims.get_mut(&pane) else { return };
                view.phone = Some(Picker {
                    session: None,
                    setup,
                    phones: vec![],
                    grants: vec![],
                    focus: cx.focus_handle(),
                    entry: String::new(),
                    pending: None,
                    busy: false,
                    qr: None,
                });
                view.screen = Screen::Pick(vec![]);
                cx.notify();
            });
        }));
        cx.notify();
    }
}
pub(super) struct PendingTool {
    caller: String,
    op: Operation,
    reply: Sender<Value>,
    at: std::time::Instant,
}
#[derive(Clone)]
enum Choice {
    Scan,
    Pair,
    Connect,
    Qr,
    Select(Phone),
    Allow,
    Deny,
    Cancel,
}
impl AppWindow {
    pub(super) fn android_picker(&self, id: &str, p: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let button = |label: String, choice: Choice| {
            let pane = id.to_owned();
            div()
                .id(SharedString::from(format!("phone-{pane}-{label}")))
                .role(gpui::Role::Button)
                .aria_label(label.clone())
                .px(px(12.))
                .py(px(5.))
                .rounded(px(ui::RADIUS_SM))
                .border_1()
                .border_color(c("border"))
                .cursor_pointer()
                .hover(|d| d.bg(c("hover")))
                .child(label)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(
                    cx.listener(move |this, _, window, cx| this.android_choose(&pane, choice.clone(), window, cx)),
                )
        };
        let note = |s: String| div().text_size(px(12.)).text_color(c("muted-foreground")).child(s);
        let mut body = div()
            .id(SharedString::from(format!("android-{id}")))
            .size_full()
            .overflow_y_scroll()
            .bg(c("canvas"))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.));
        if let Some(pending) = &p.pending {
            let what = match pending.op.access() {
                Access::Read => "Read device details, apps, UI and screenshots".to_owned(),
                Access::Control => "Control input and launch or stop apps".to_owned(),
                Access::Confirm => format!("Run once: {:?}", pending.op),
            };
            return body
                .child(format!("Allow {}?", pending.caller))
                .child(what)
                .child(note("Choose Android device again to revoke access.".into()))
                .child(button("Allow".into(), Choice::Allow))
                .child(button("Deny".into(), Choice::Deny))
                .into_any_element();
        }
        body = body
            .child("Android")
            .child(note(if p.setup.adb.is_some() {
                "ADB ready".into()
            } else {
                "Install Android SDK Platform Tools from developer.android.com/tools/releases/platform-tools".into()
            }))
            .child(note(p.setup.server.as_ref().map_or_else(
                || "Get scrcpy from github.com/Genymobile/scrcpy".into(),
                |(_, v)| format!("scrcpy {v} ready"),
            )))
            .child(note(
                "Your computer manages both tools. Mirroring temporarily copies the local scrcpy server to your phone."
                    .into(),
            ));
        if p.busy {
            return body
                .child(note(if p.qr.is_some() {
                    "Scan in Wireless debugging on the phone.".into()
                } else {
                    "Waiting for ADB…".into()
                }))
                .when_some(p.qr.clone(), |d, qr| d.child(img(qr).w_full().h(px(260.)).object_fit(ObjectFit::Contain)))
                .child(button("Cancel".into(), Choice::Cancel))
                .into_any_element();
        }
        if p.setup.adb.is_none() {
            return body.child(button("Check again".into(), Choice::Cancel)).into_any_element();
        }
        body = body
            .child(note("Enable USB debugging and approve this computer on the phone.".into()))
            .child(button("Find devices".into(), Choice::Scan));
        for phone in &p.phones {
            let label = format!("{} · {}", phone.model, phone.transport);
            body = match phone.state {
                android::State::Ready if p.setup.server.is_some() && cfg!(target_os = "macos") => {
                    body.child(button(label, Choice::Select(phone.clone())))
                }
                android::State::Ready => body.child(note(format!("{label} · mirroring needs macOS and scrcpy"))),
                android::State::Unauthorized => body.child(note(format!("{label} · allow debugging on the phone"))),
                android::State::Offline => body.child(note(format!("{label} · offline"))),
            }
        }
        if self.person.android_wireless {
            if p.setup.qr {
                body = body.child(button("Pair with QR code".into(), Choice::Qr))
            }
            let pane = id.to_owned();
            let focus = p.focus.clone();
            let display = match p.entry.split_once(' ') {
                Some((addr, code)) => format!("{addr} {}", "•".repeat(code.len())),
                None if p.entry.is_empty() => "IP:port  code".into(),
                None => p.entry.clone(),
            };
            body=body.child(note("Wireless debugging · Enter the pairing address, a space and the six-digit code. To connect, enter only the debugging address.".into()))
                .child(div().id("android-address").track_focus(&p.focus).border_1().border_color(c("border")).focus(|d|d.border_color(c("foreground"))).rounded(px(ui::RADIUS_SM)).p(px(8.)).child(display)
                .on_mouse_down(MouseButton::Left,move|_,window,cx|{focus.focus(window,cx);cx.stop_propagation()})
                .on_key_down(cx.listener(move|this,e:&KeyDownEvent,_,cx|{
                    let Some(p)=this.canvas_state.sims.get_mut(&pane).and_then(|v|v.phone.as_mut()) else{return};
                    match e.keystroke.key.as_str(){
                        "backspace"=>{p.entry.pop();},
                        "space" if !p.entry.contains(' ')=>p.entry.push(' '),
                        _=>if let Some(c)=e.keystroke.key_char.as_deref().and_then(|s|s.chars().next()) && (c.is_ascii_digit()||".:".contains(c)) && p.entry.len()<32{p.entry.push(c)},
                    }
                    cx.stop_propagation();cx.notify()
                }))).child(button("Pair with code".into(),Choice::Pair)).child(button("Connect".into(),Choice::Connect));
        }
        body.into_any_element()
    }
    fn android_choose(&mut self, id: &str, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.canvas_state.sims.get_mut(id) else { return };
        let Some(p) = view.phone.as_mut() else { return };
        match choice {
            Choice::Cancel => return self.android_setup(id, window, cx),
            Choice::Allow | Choice::Deny => {
                let Some(request) = p.pending.take() else { return };
                cx.notify();
                if matches!(choice, Choice::Deny) || request.at.elapsed() > Duration::from_secs(20) {
                    let _ = request.reply.send(json!({"error":"Android permission denied or expired"}));
                    return;
                }
                return self.run_phone(id, request, window, cx);
            }
            Choice::Select(phone) => {
                if p.busy || !p.phones.contains(&phone) || phone.state != android::State::Ready {
                    return;
                }
                p.session = Some(Session { setup: p.setup.clone(), phone: phone.clone() });
                view.device = Some(Device {
                    udid: android::PICKER.into(),
                    name: phone.model.replace(['/', '\\'], "_"),
                    runtime: "Android".into(),
                    booted: true,
                    last_used: String::new(),
                    device_type: "android".into(),
                });
                view.screen = Screen::Loading;
                #[cfg(target_os = "macos")]
                self.attach_live(id, window, cx);
                cx.notify();
                return;
            }
            Choice::Scan | Choice::Pair | Choice::Connect | Choice::Qr => {}
        }
        if p.busy {
            return;
        }
        let Some(path) = p.setup.adb.clone() else { return };
        let entry = std::mem::take(&mut p.entry);
        let pane = id.to_owned();
        p.busy = true;
        view._task = Some(cx.spawn_in(window, async move |this, cx| {
            let (tx, rx) = async_channel::bounded(1);
            let job = cx.background_executor().spawn(async move {
                match choice {
                    Choice::Scan => {}
                    Choice::Qr => android::qr(&path, tx)?,
                    Choice::Pair => {
                        let (addr, code) = entry.split_once(' ').ok_or("Enter the address and code")?;
                        android::pair(&path, addr, Some(code))?;
                    }
                    Choice::Connect => android::pair(&path, &entry, None)?,
                    _ => unreachable!(),
                }
                android::devices(&path)
            });
            if let Ok(qr) = rx.recv().await {
                let _ = this.update_in(cx, |this, _, cx| {
                    if let Some(p) = this.canvas_state.sims.get_mut(&pane).and_then(|v| v.phone.as_mut()) {
                        p.qr = Some(Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(qr)])));
                        cx.notify()
                    }
                });
            }
            let result = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(p) = this.canvas_state.sims.get_mut(&pane).and_then(|v| v.phone.as_mut()) else { return };
                p.busy = false;
                if let Some(qr) = p.qr.take() {
                    drop_shot(qr, cx)
                }
                match result {
                    Ok(phones) => {
                        p.phones = phones;
                        if p.phones.is_empty() {
                            this.command_error(
                                "Android",
                                "No phones connected. Check debugging and the connection port.",
                                window,
                                cx,
                            )
                        }
                    }
                    Err(error) => this.command_error("Android", &error, window, cx),
                }
                cx.notify()
            });
        }));
        cx.notify()
    }
    pub(super) fn android_tool(&mut self, id: &str, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(caller) = self.control_caller.clone() else { return self.fail("A wired agent must request access") };
        if !self.person.android_agents || !crate::wire::neighbors(&self.canvas_state.doc.wires, id).contains(&caller) {
            return self.fail("Wire this agent to the Android pane first");
        }
        let Ok(op) = serde_json::from_value::<Operation>(a["operation"].clone()) else {
            return self.fail("Invalid Android operation");
        };
        if let Err(e) = op.validate() {
            return self.fail(e);
        }
        let Some(p) = self.canvas_state.sims.get_mut(id).and_then(|v| v.phone.as_mut()).filter(|p| p.session.is_some())
        else {
            return self.fail("Choose a phone first");
        };
        if p.pending.is_some() {
            return self.fail("An Android permission request is pending");
        }
        let Some(reply) = self.held_reply.take() else { return self.fail("A control reply is required") };
        let request = PendingTool { caller: caller.clone(), op, reply, at: std::time::Instant::now() };
        if p.grants.contains(&(caller, request.op.access())) {
            return self.run_phone(id, request, window, cx);
        }
        let _ = request.reply.send(json!({"waiting":true}));
        let pane = id.to_owned();
        p.pending = Some(request);
        self.canvas_state.sims.get_mut(id).unwrap()._task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(20)).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(request) =
                    this.canvas_state.sims.get_mut(&pane).and_then(|v| v.phone.as_mut()).and_then(|p| p.pending.take())
                {
                    let _ = request.reply.send(json!({"error":"Android permission expired"}));
                    cx.notify();
                }
            });
        }));
        cx.notify()
    }
    fn run_phone(&mut self, id: &str, request: PendingTool, window: &mut Window, cx: &mut Context<Self>) {
        let PendingTool { caller, op, reply, .. } = request;
        let fail = |msg: &str| {
            let _ = reply.send(json!({"error":msg}));
        };
        if !self.person.android_agents
            || !crate::wire::neighbors(&self.canvas_state.doc.wires, id).contains(&caller)
            || self.leases.refuses(id, crate::lease::Who::Agent(&caller))
        {
            return fail("Android access revoked");
        }
        let Some(view) = self.canvas_state.sims.get_mut(id) else { return fail("Pane closed") };
        let Some(p) = view.phone.as_mut() else { return fail("Android pane closed") };
        let grant = (caller, op.access());
        if grant.1 != Access::Confirm && !p.grants.contains(&grant) {
            p.grants.push(grant);
        }
        view._task = None;
        let Some(session) = p.session.clone() else { return fail("Phone disconnected") };
        #[cfg(target_os = "macos")]
        if matches!(
            op,
            Operation::Tap { .. } | Operation::Swipe { .. } | Operation::Type { .. } | Operation::Screenshot
        ) {
            let Some(screen) = view.live.as_ref().filter(|s| s.read(cx).live == Live::On { input: true }) else {
                return fail("Screen unavailable");
            };
            let points = screen.read(cx).points();
            if matches!(op, Operation::Screenshot) {
                let result = screen.update(cx, |s, cx| s.screenshot(By::Agent, cx));
                let _ = reply.send(match result {
                    Ok(path) => json!({"path":path,"size":points}),
                    Err(e) => json!({"error":e}),
                });
                return;
            }
            let steps = match agent_steps(&json!(op), points) {
                Ok(steps) => steps,
                Err(e) => return fail(&e),
            };
            screen.update(cx, |s, cx| s.agent(steps, cx));
            let _ = reply.send(json!({"queued":true}));
            return;
        }
        cx.spawn_in(window, async move |_, cx| {
            let result = cx.background_executor().spawn(async move { op.execute(&session) }).await;
            let _ = reply.send(result.unwrap_or_else(|e| json!({"error":e})));
        })
        .detach()
    }
}
