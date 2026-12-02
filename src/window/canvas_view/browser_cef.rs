//! Opt-in Linux windowless browser experiment. Both placements paint this same entity.
use super::*;
use std::{
    cell::Cell,
    io::{self, BufReader, Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Mutex, mpsc},
};

const MAX_SIDE: u32 = 2048;
const ORIGIN: &str = "http://127.0.0.1:8765";

pub(super) fn helper() -> Option<PathBuf> {
    std::env::var_os("CANOPY_CEF_HELPER")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

pub(super) fn check_url(url: &str) -> Result<(), String> {
    if url
        .strip_prefix(ORIGIN)
        .is_some_and(|tail| tail.is_empty() || tail.starts_with('/'))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        Ok(())
    } else {
        Err(format!(
            "The CEF prototype only opens its local fixture at {ORIGIN}/"
        ))
    }
}

enum Output {
    Frame(image::RgbaImage),
    Error(String),
}

fn output(reader: &mut impl Read) -> io::Result<Output> {
    let mut header = [0; 9];
    reader.read_exact(&mut header)?;
    let w = u32::from_le_bytes(header[1..5].try_into().unwrap());
    let h = u32::from_le_bytes(header[5..9].try_into().unwrap());
    match header[0] {
        b'F' if (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h) => {
            let mut pixels = vec![0; (w * h * 4) as usize];
            reader.read_exact(&mut pixels)?;
            Ok(Output::Frame(
                image::RgbaImage::from_raw(w, h, pixels).unwrap(),
            ))
        }
        b'E' if w <= 4096 && h == 0 => {
            let mut error = vec![0; w as usize];
            reader.read_exact(&mut error)?;
            Ok(Output::Error(String::from_utf8_lossy(&error).into_owned()))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid CEF message",
        )),
    }
}

pub(super) struct View {
    owner: WeakEntity<AppWindow>,
    pane: String,
    input: mpsc::Sender<String>,
    frame: Option<Arc<RenderImage>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    size: Rc<Cell<[u32; 2]>>,
    /// The window scale last sent with the size; 0 until the first layout.
    scale: Rc<Cell<f32>>,
    focus: FocusHandle,
    _blur: Subscription,
}

impl View {
    pub(super) fn open(
        url: &str,
        id: String,
        window: &mut Window,
        cx: &mut Context<AppWindow>,
    ) -> Result<Entity<Self>, String> {
        check_url(url)?;
        let helper = helper()
            .ok_or("Set CANOPY_CEF_HELPER to the absolute path of the CEF prototype helper")?;
        let mut child = Command::new(helper)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|err| format!("Could not start the CEF helper: {err}"))?;
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (input, commands) = mpsc::channel::<String>();
        let (ready, notifications) = async_channel::bounded(1);
        let latest = Arc::new(Mutex::new(None));
        let frames = latest.clone();
        let (errors, failures) = async_channel::unbounded();
        let exit = errors.clone();
        std::thread::spawn(move || {
            for line in commands {
                if writeln!(stdin, "{line}").is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let reason = loop {
                match output(&mut stdout) {
                    Ok(Output::Frame(frame)) => {
                        *frames.lock().unwrap() = Some(frame);
                        let _ = ready.try_send(());
                    }
                    Ok(Output::Error(error)) => {
                        let _ = errors.try_send(error);
                    }
                    Err(error) => break error,
                }
            };
            // A protocol error can leave the child blocked writing to its pipe.
            if reason.kind() != io::ErrorKind::UnexpectedEof {
                let _ = child.kill();
            }
            let status = child.wait();
            let _ = exit.try_send(format!("CEF helper disconnected: {reason} ({status:?})"));
        });
        let owner = cx.entity().downgrade();
        let pane = id.clone();
        let view = cx.new(|cx| {
            let focus = cx.focus_handle();
            cx.on_release(|this: &mut Self, cx| {
                if let Some(frame) = this.frame.take() {
                    cx.drop_image(frame, None);
                }
            })
            .detach();
            Self {
                owner,
                pane,
                input,
                frame: None,
                bounds: Rc::default(),
                size: Rc::default(),
                scale: Rc::default(),
                _blur: cx.on_blur(&focus, window, |this, _, _| {
                    let _ = this.input.send("A 0".into());
                }),
                focus,
            }
        });
        let weak = view.downgrade();
        let log_frames = std::env::var_os("CANOPY_CEF_FRAME_LOG").is_some();
        cx.spawn_in(window, async move |_, cx| {
            while notifications.recv().await.is_ok() {
                let Some(frame) = latest.lock().unwrap().take() else {
                    continue;
                };
                if weak
                    .update(cx, |this, cx| {
                        let (width, height) = frame.dimensions();
                        // CEF already outputs BGRA, the byte order GPUI's RenderImage expects.
                        let next =
                            Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
                                frame
                            )]));
                        if let Some(old) = this.frame.replace(next) {
                            cx.defer(move |cx| cx.drop_image(old, None));
                        }
                        cx.notify();
                        if log_frames {
                            eprintln!("CEF frame {}x{}", width, height);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let weak = view.downgrade();
        cx.spawn_in(window, async move |owner, cx| {
            while let Ok(error) = failures.recv().await {
                if weak.upgrade().is_none() {
                    break;
                }
                let _ = owner.update_in(cx, |this, window, cx| {
                    this.toast(
                        Toast {
                            title: "CEF prototype".into(),
                            body: Some(error),
                            level: Level::Error,
                            action: Some(("pane.focus".into(), json!({"pane":id}))),
                        },
                        window,
                        cx,
                    );
                });
            }
        })
        .detach();
        view.read(cx).navigate(url)?;
        Ok(view)
    }

    pub(super) fn navigate(&self, url: &str) -> Result<(), String> {
        check_url(url)?;
        self.send(format!("N {url}"))
    }

    pub(super) fn history(&self, command: &str) -> Result<(), String> {
        self.send(command.into())
    }

    fn send(&self, command: String) -> Result<(), String> {
        self.input
            .send(command)
            .map_err(|_| "The CEF helper has exited. Close the tab and open a new one.".into())
    }

    fn mouse(&self, at: Point<Pixels>, mods: u32) -> String {
        let bounds = self.bounds.get();
        let offset = at - bounds.origin;
        let [w, h] = self.size.get();
        let coordinate = |value: Pixels, extent: Pixels, side| {
            (f32::from(value) * side as f32 / f32::from(extent).max(1.)).round() as i32
        };
        format!(
            "{} {} {mods}",
            coordinate(offset.x, bounds.size.width, w),
            coordinate(offset.y, bounds.size.height, h)
        )
    }
}

impl Drop for View {
    fn drop(&mut self) {
        let _ = self.input.send("Q".into());
    }
}

fn modifiers(mods: gpui::Modifiers) -> u32 {
    // cef_event_flags_t shifts.
    (u32::from(mods.shift) << 1)
        | (u32::from(mods.control) << 2)
        | (u32::from(mods.alt) << 3)
        | (u32::from(mods.platform) << 7)
}

fn key_code(key: &str) -> u32 {
    match key {
        "backspace" => 8,
        "tab" => 9,
        "enter" => 13,
        "escape" => 27,
        "space" => 32,
        "pageup" => 33,
        "pagedown" => 34,
        "end" => 35,
        "home" => 36,
        "left" => 37,
        "up" => 38,
        "right" => 39,
        "down" => 40,
        "delete" => 46,
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => {
            u32::from(key.as_bytes()[0].to_ascii_uppercase())
        }
        _ => 0,
    }
}

/// The view's logical side, capped so its device-pixel frame stays within MAX_SIDE.
/// CEF lays the page out at this size and paints at `scale` for HiDPI sharpness.
fn view_dimension(logical: f32, scale: f32) -> u32 {
    (logical.round() as u32).clamp(1, (MAX_SIDE as f32 / scale.max(1.)) as u32)
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = self.input.clone();
        let (bounds, size, scale_cell) = (self.bounds.clone(), self.size.clone(), self.scale.clone());
        div()
            .id("cef-page")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(gpui::white())
            .track_focus(&self.focus)
            .children(self.frame.clone().map(|frame| {
                img(ImageSource::Render(frame))
                    .size_full()
                    .object_fit(gpui::ObjectFit::Fill)
            }))
            .child(
                canvas(
                    move |rect, window, _| {
                        bounds.set(rect);
                        let scale = window.scale_factor().max(1.);
                        let dimension = |v| view_dimension(f32::from(v), scale);
                        let next = [dimension(rect.size.width), dimension(rect.size.height)];
                        let (old_size, old_scale) = (size.replace(next), scale_cell.replace(scale));
                        if old_size != next || old_scale != scale {
                            let _ = input.send(format!("S {} {} {scale}", next[0], next[1]));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    let _ = this
                        .owner
                        .update(cx, |owner, cx| owner.enter_cef_page(&this.pane, window, cx));
                    this.focus.focus(window, cx);
                    let _ = this.input.send("A 1".into());
                    let _ = this.input.send(format!(
                        "D {} 0 {}",
                        this.mouse(e.position, modifiers(e.modifiers) | (1 << 4)),
                        e.click_count
                    ));
                    cx.stop_propagation();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &gpui::MouseUpEvent, _, cx| {
                    let _ = this.input.send(format!(
                        "D {} 1 {}",
                        this.mouse(e.position, modifiers(e.modifiers)),
                        e.click_count
                    ));
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, _| {
                // GPUI delivers every window move here; forward hovers over the page and drags that started on it.
                if !e.dragging() && !this.bounds.get().contains(&e.position) { return; }
                let flags = modifiers(e.modifiers) | (u32::from(e.dragging()) << 4);
                let _ = this
                    .input
                    .send(format!("M {}", this.mouse(e.position, flags)));
            }))
            .on_scroll_wheel(cx.listener(|this, e: &gpui::ScrollWheelEvent, window, cx| {
                if !this.focus.is_focused(window) {
                    return;
                }
                let delta = match e.delta {
                    gpui::ScrollDelta::Pixels(at) => point(f32::from(at.x), f32::from(at.y)),
                    gpui::ScrollDelta::Lines(at) => at * 32.,
                };
                let _ = this.input.send(format!(
                    "W {} {} {}",
                    this.mouse(e.position, modifiers(e.modifiers)),
                    delta.x.round() as i32,
                    delta.y.round() as i32
                ));
                cx.stop_propagation();
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let key = &e.keystroke;
                if key.key == "escape" {
                    let _ = this
                        .owner
                        .update(cx, |owner, cx| owner.focus.focus(window, cx));
                    cx.stop_propagation();
                    return;
                }
                let code = key_code(&key.key);
                let flags = modifiers(key.modifiers);
                // shortcut: printable keystrokes only, add GPUI IME composition and physical keys for parity.
                let character = key
                    .key_char
                    .as_deref()
                    .and_then(|s| s.encode_utf16().next())
                    .unwrap_or(0);
                let _ = this.input.send(format!("K {code} {flags} {character}"));
                window.prevent_default();
                cx.stop_propagation();
            }))
            .on_key_up(cx.listener(|this, e: &gpui::KeyUpEvent, _, cx| {
                let _ = this.input.send(format!(
                    "U {} {}",
                    key_code(&e.keystroke.key),
                    modifiers(e.keystroke.modifiers)
                ));
                cx.stop_propagation();
            }))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_view_logical_and_device_frame_in_bounds() {
        assert_eq!(super::view_dimension(100.0, 2.0), 100);
        assert_eq!(super::view_dimension(0.0, 2.0), 1);
        assert_eq!(super::view_dimension(100000.0, 2.0), super::MAX_SIDE / 2);
    }

    #[test]
    fn rejects_unknown_navigation_commands() {
        assert_eq!(super::super::browser::cef_navigation_command("history.back()"), Ok("B"));
        assert!(super::super::browser::cef_navigation_command("unknown").is_err());
    }

    #[test]
    fn accepts_only_the_fixture_origin() {
        assert!(super::check_url("http://127.0.0.1:8765/index.html").is_ok());
        for url in [
            "http://127.0.0.1:87650/",
            "http://127.0.0.1:8765@outside.test/",
            "http://127.0.0.1:8765/\nQ",
        ] {
            assert!(super::check_url(url).is_err());
        }
    }

    #[test]
    fn parses_a_pixel_and_rejects_an_oversized_frame() {
        use super::{Output, output};
        let Ok(Output::Frame(image)) =
            output(&mut &[b'F', 1, 0, 0, 0, 1, 0, 0, 0, 3, 2, 1, 255][..])
        else {
            panic!("expected a frame");
        };
        assert_eq!(image.as_raw(), &[3, 2, 1, 255]);
        assert!(output(&mut &[b'F', 1, 8, 0, 0, 1, 0, 0, 0][..]).is_err());
    }
}
