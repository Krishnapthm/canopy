//! A phone's live screen and input, through scrcpy's server on the phone. The server is copied
//! there for the session and removes itself. Its sockets are abstract ones reached through adb,
//! so nothing listens on a port of this computer. The frames are decoded in decode.m.
use super::{Cancel, Mirror, Session, adb};
use crate::device::Rotation;
use crate::sim_live::{Event, Input, Phase, Surface};
use core_foundation::base::TCFType;
use core_video::pixel_buffer::{CVPixelBuffer, CVPixelBufferRef};
use std::ffi::c_void;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What Canopy sends to a phone.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// Input on a screen of this many video pixels. The phone drops touches made for another size.
    Input(Input, [u16; 2]),
    /// Text in any language, into whatever has focus.
    Text(String),
    /// An Android key code, pressed and released.
    Key(u32),
    Rotate,
    /// Start the video again with a whole frame.
    Restart,
    /// The phone's own display, while it keeps mirroring.
    Display(bool),
}

/// Buttons by the names `press` takes, as Android key codes.
pub const BUTTONS: &[(&str, u32)] = &[
    ("home", 3), ("back", 4), ("recents", 187), ("power", 26), ("lock", 26), ("volume-up", 24), ("volume-down", 25), ("enter", 66), ("delete", 67), ("tab", 61),
];

/// The control socket, and the finger still down on it.
#[derive(Default)]
struct Out { socket: Option<Arc<TcpStream>>, held: Option<[u8; 32]> }

impl Out {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut socket = self.socket.as_deref().ok_or(io::ErrorKind::NotConnected)?;
        socket.write_all(bytes)
    }
}

/// A running mirror. Dropping it lifts a held finger and ends everything it started.
pub struct Stream { out: Arc<Mutex<Out>>, input: async_channel::Sender<Control>, cancel: Cancel }

impl Drop for Stream {
    fn drop(&mut self) {
        self.input.close();
        let mut out = self.out.lock().unwrap();
        if let Some(mut up) = out.held.take() {
            up[1] = ACTION_UP;
            up[22..24].fill(0);
            let _ = out.write(&up);
        }
        if let Some(socket) = out.socket.take() { let _ = socket.shutdown(Shutdown::Both); }
        self.cancel.cancel();
    }
}

impl Stream {
    /// Frames replace each other in `events` (a channel of one), so a busy window skips to the
    /// newest instead of falling behind.
    pub fn start(session: Session, events: async_channel::Sender<Event>) -> Self {
        let (input, rx) = async_channel::bounded(2048);
        // Its own token: the mirror can stop while the phone stays connected.
        let stream = Self { out: Arc::default(), input: input.clone(), cancel: Cancel::default() };
        let (out, cancel) = (stream.out.clone(), stream.cancel.clone());
        std::thread::spawn(move || {
            // Frames wait for this thread: a build or an agent's tests must not go first.
            #[cfg(target_os = "macos")]
            unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
            if let Err(error) = play(&session, &out, &input, rx, &events, &cancel) { let _ = events.send_blocking(Event::Exit(Some(error))); }
        });
        stream
    }

    /// Queues input. A phone that stopped reading loses it, and its video ends by itself.
    pub fn send(&self, control: Control) { let _ = self.input.try_send(control); }
}

fn options(id: &str, major: u32, mirror: &Mirror) -> String {
    let Mirror { max_size, max_fps, mbps, rotation, keep_awake, screen_off: _, show_touches } = mirror;
    // The one option scrcpy renamed: it drops the header Canopy does not read.
    let meta = if major == 3 { "send_codec_meta" } else { "send_stream_meta" };
    let lock = match rotation { Rotation::Follow => "", Rotation::Locked => " capture_orientation=@" };
    format!("scid={id} tunnel_forward=true audio=false video_codec=h264 max_size={max_size} max_fps={max_fps} video_bit_rate={}000000 send_device_meta=false {meta}=false clipboard_autosync=false stay_awake={keep_awake} show_touches={show_touches}{lock}", mbps)
}

fn play(session: &Session, out: &Arc<Mutex<Out>>, input: &async_channel::Sender<Control>, rx: async_channel::Receiver<Control>, events: &async_channel::Sender<Event>, cancel: &Cancel) -> Result<(), String> {
    let (adb, scrcpy) = (&session.adb, &session.scrcpy);
    let mut random = [0; 4];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut random)).map_err(|e| e.to_string())?;
    let id = format!("{:08x}", u32::from_be_bytes(random) & 0x7fff_ffff);
    let jar = format!("/data/local/tmp/canopy-{id}.jar");
    adb::run(adb.command().args(["-t", &session.transport.to_string(), "push"]).arg(&scrcpy.server).arg(&jar), Duration::from_secs(20), cancel)
        .map_err(|e| format!("Could not copy scrcpy's server to the phone: {e}"))?;
    // scrcpy's cleanup stays on: it puts the phone's own settings back and deletes the copy.
    let start = format!("CLASSPATH={jar} app_process / com.genymobile.scrcpy.Server {} {}", scrcpy.version, options(&id, scrcpy.major, &session.mirror));
    let said = Arc::new(Mutex::new(String::new()));
    {
        let (adb, transport, cancel, said) = (adb.clone(), session.transport, cancel.clone(), said.clone());
        std::thread::spawn(move || {
            // Runs as long as the mirror does. The timeout only bounds a phone that never ends it.
            if let Err(error) = adb.shell(transport, &start, Duration::from_secs(7 * 24 * 3600), &cancel) { *said.lock().unwrap() = error; }
        });
    }
    let name = format!("localabstract:scrcpy_{id}");
    let until = Instant::now() + Duration::from_secs(10);
    // The server takes a moment to listen, and says so with one byte.
    let video = loop {
        if cancel.cancelled() { return Err(adb::STOPPED.into()); }
        let ready = adb.service(session.transport, &name, Duration::from_secs(3), cancel).ok().filter(|s| (&**s).read_exact(&mut [0]).is_ok());
        if let Some(video) = ready { break video; }
        let error = said.lock().unwrap().clone();
        if !error.is_empty() || Instant::now() > until {
            let _ = adb.shell(session.transport, &format!("rm -f {jar}"), Duration::from_secs(3), cancel);
            let why = error.lines().rfind(|l| l.contains("ERROR") || l.contains("Exception")).unwrap_or("no answer").trim().to_owned();
            return Err(format!("scrcpy did not start on the phone: {why}"));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let control = adb.service(session.transport, &name, Duration::from_millis(500), cancel)?;
    // A still screen sends nothing for as long as it is still.
    video.set_read_timeout(None).map_err(|e| e.to_string())?;
    out.lock().unwrap().socket = Some(control);
    if session.mirror.screen_off { let _ = input.try_send(Control::Display(false)); }
    let (ended, writer_out) = (video.clone(), out.clone());
    std::thread::spawn(move || {
        while let Ok(control) = rx.recv_blocking() {
            if send(&writer_out, control).is_err() { break; }
        }
        let _ = ended.shutdown(Shutdown::Both);
    });
    let result = decode(&mut &*video, scrcpy.major, events, input);
    input.close();
    if cancel.cancelled() { return Err(adb::STOPPED.into()); }
    result
}

// ---- Video ----

unsafe extern "C" {
    fn android_decoder(sps: *const u8, ns: usize, pps: *const u8, np: usize) -> *mut c_void;
    fn android_frame(d: *mut c_void, data: *mut u8, size: usize) -> *mut c_void;
    fn android_free(d: *mut c_void);
    fn android_same(a: CVPixelBufferRef, b: CVPixelBufferRef) -> bool;
    fn android_movie_start(path: *const std::ffi::c_char, first: CVPixelBufferRef) -> *mut c_void;
    fn android_movie_add(movie: *mut c_void, frame: CVPixelBufferRef);
    fn android_movie_finish(movie: *mut c_void) -> i32;
}

struct Decoder(*mut c_void);
impl Drop for Decoder { fn drop(&mut self) { unsafe { android_free(self.0) } } }

impl Decoder {
    /// From the parameter sets a config packet carries.
    fn new(config: &[u8]) -> Option<Self> {
        let param = |kind| units(config).find(|n| n[0] & 31 == kind);
        let (sps, pps) = (param(7)?, param(8)?);
        let decoder = unsafe { android_decoder(sps.as_ptr(), sps.len(), pps.as_ptr(), pps.len()) };
        (!decoder.is_null()).then_some(Self(decoder))
    }

    fn frame(&self, data: &[u8], sample: &mut Vec<u8>) -> Option<Surface> {
        sample.clear();
        for unit in units(data) {
            sample.extend_from_slice(&(unit.len() as u32).to_be_bytes());
            sample.extend_from_slice(unit);
        }
        if sample.is_empty() { return None; }
        let frame = unsafe { android_frame(self.0, sample.as_mut_ptr(), sample.len()) };
        (!frame.is_null()).then_some(Surface(frame as usize))
    }
}

/// The H.264 units between start codes.
fn units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let starts = data.windows(3).enumerate().filter_map(|(i, w)| (w == [0, 0, 1]).then_some(i));
    starts.clone().zip(starts.skip(1).chain([data.len()])).filter_map(move |(i, j)| {
        let unit = &data[i + 3..j];
        let unit = unit.strip_suffix(&[0]).unwrap_or(unit);
        (!unit.is_empty()).then_some(unit)
    })
}

#[derive(Debug, PartialEq)]
enum Packet { Config, Frame }

/// Reads a packet's 12-byte header: flags and time, then the length. scrcpy 4 took the top bit
/// for a packet Canopy asks it not to send, which moved the config flag down by one.
fn packet(header: [u8; 12], major: u32) -> Result<(Packet, usize), String> {
    let length = u32::from_be_bytes([header[8], header[9], header[10], header[11]]) as usize;
    if !(1..=16 << 20).contains(&length) { return Err("scrcpy sent a frame Canopy cannot read".into()); }
    let config = if major == 3 { 0x80 } else { 0x40 };
    Ok((if header[0] & config != 0 { Packet::Config } else { Packet::Frame }, length))
}

/// Damaged frames in a row before the picture counts as lost.
const MAX_DAMAGED: u32 = 120;

fn decode(video: &mut impl Read, major: u32, events: &async_channel::Sender<Event>, input: &async_channel::Sender<Control>) -> Result<(), String> {
    let (mut decoder, mut data, mut sample, mut damaged) = (None, vec![], vec![], 0);
    let mut last: Option<CVPixelBuffer> = None;
    loop {
        let mut header = [0; 12];
        video.read_exact(&mut header).map_err(|_| "The phone disconnected")?;
        let (kind, length) = packet(header, major)?;
        data.resize(length, 0);
        video.read_exact(&mut data).map_err(|_| "The phone disconnected")?;
        if kind == Packet::Config {
            decoder = Some(Decoder::new(&data).ok_or("This Mac cannot decode the phone's video")?);
            continue;
        }
        match decoder.as_ref().and_then(|d| d.frame(&data, &mut sample)) {
            Some(frame) => {
                damaged = 0;
                // SAFETY: `frame` is a live, retained pixel buffer.
                let picture = unsafe { CVPixelBuffer::wrap_under_get_rule(frame.0 as CVPixelBufferRef) };
                // A still phone repeats its picture ten times a second. Showing it again would
                // redraw the window and keep its second buffer alive for nothing.
                if last.as_ref().is_some_and(|l| unsafe { android_same(l.as_concrete_TypeRef(), picture.as_concrete_TypeRef()) }) { continue; }
                last = Some(picture);
                if events.force_send(Event::Surface(frame)).is_err() { return Ok(()); }
            }
            None => {
                // The next frames build on this one: ask for a whole one.
                if damaged == 0 { let _ = input.try_send(Control::Restart); }
                damaged += 1;
                if damaged > MAX_DAMAGED { return Err("The phone's video could not be decoded".into()); }
            }
        }
    }
}

/// A movie being written from the frames on screen.
pub struct Movie(*mut c_void);
// Used by one thread at a time: the window adds frames, then a background task finishes it.
unsafe impl Send for Movie {}

impl Movie {
    pub fn start(path: &std::path::Path, first: &CVPixelBuffer) -> Result<Self, String> {
        let name = std::ffi::CString::new(path.to_string_lossy().into_owned()).map_err(|e| e.to_string())?;
        let movie = unsafe { android_movie_start(name.as_ptr(), first.as_concrete_TypeRef()) };
        if movie.is_null() { Err(format!("Can't record to {}", path.display())) } else { Ok(Self(movie)) }
    }
    pub fn add(&self, frame: &CVPixelBuffer) { unsafe { android_movie_add(self.0, frame.as_concrete_TypeRef()) } }
    /// Waits until the file is written; false when it could not be. Blocking.
    pub fn finish(mut self) -> bool { self.end() }
    fn end(&mut self) -> bool {
        let movie = std::mem::replace(&mut self.0, std::ptr::null_mut());
        !movie.is_null() && unsafe { android_movie_finish(movie) } == 0
    }
}
impl Drop for Movie { fn drop(&mut self) { self.end(); } }

// ---- Input ----

const ACTION_UP: u8 = 1;

fn send(out: &Mutex<Out>, control: Control) -> io::Result<()> {
    if let Control::Input(Input::Gesture { ms, from, to }, size) = control {
        let steps = ms.div_ceil(16).clamp(1, 312);
        for i in 0..=steps {
            let at = |k: usize| from[k] + (to[k] - from[k]) * i as f64 / steps as f64;
            let phase = if i == 0 { Phase::Start } else { Phase::Move };
            send(out, Control::Input(Input::Touch { phase, x: at(0), y: at(1) }, size))?;
            if i < steps { std::thread::sleep(Duration::from_millis(ms / steps)); }
        }
        return send(out, Control::Input(Input::Touch { phase: Phase::End, x: to[0], y: to[1] }, size));
    }
    let bytes = message(&control);
    let mut out = out.lock().unwrap();
    if let Control::Input(Input::Touch { phase, .. }, _) = control {
        out.held = if phase == Phase::End { None } else { bytes.as_slice().try_into().ok() };
    }
    if bytes.is_empty() { Ok(()) } else { out.write(&bytes) }
}

/// scrcpy's bytes for one control. Empty when the phone has no such key.
fn message(control: &Control) -> Vec<u8> {
    match control {
        Control::Input(Input::Touch { phase, x, y }, [w, h]) => {
            let mut msg = [0u8; 32];
            msg[0] = 2;
            msg[1] = match phase { Phase::Start => 0, Phase::End => ACTION_UP, Phase::Move => 2 };
            // The pointer id scrcpy keeps for a finger that is not a mouse.
            msg[2..10].copy_from_slice(&(-2i64).to_be_bytes());
            for (i, n, size) in [(10, x, w), (14, y, h)] {
                let at = (n.clamp(0., 1.) * f64::from(*size)).floor() as u32;
                msg[i..i + 4].copy_from_slice(&at.min(size.saturating_sub(1).into()).to_be_bytes());
            }
            msg[18..20].copy_from_slice(&w.to_be_bytes());
            msg[20..22].copy_from_slice(&h.to_be_bytes());
            if *phase != Phase::End { msg[22..24].fill(255); }
            msg.to_vec()
        }
        Control::Input(Input::Key { usage, down }, _) => key_code(*usage).map(|code| key(code, *down)).unwrap_or_default(),
        // `send` splits gestures, and a phone's buttons are keys.
        Control::Input(Input::Gesture { .. } | Input::Button { .. }, _) => vec![],
        // Android types ASCII as key presses. Anything else goes in as a paste.
        Control::Text(text) if text.is_ascii() => [&[1][..], &(text.len() as u32).to_be_bytes(), text.as_bytes()].concat(),
        Control::Text(text) => [&[9][..], &[0; 8], &[1], &(text.len() as u32).to_be_bytes(), text.as_bytes()].concat(),
        Control::Key(code) => [key(*code, true), key(*code, false)].concat(),
        Control::Rotate => vec![11],
        Control::Restart => vec![17],
        Control::Display(on) => vec![10, u8::from(*on)],
    }
}

fn key(code: u32, down: bool) -> Vec<u8> {
    let mut msg = [0; 14];
    msg[1] = u8::from(!down);
    msg[2..6].copy_from_slice(&code.to_be_bytes());
    msg.to_vec()
}

/// A USB keyboard usage as an Android key code.
fn key_code(usage: u32) -> Option<u32> {
    Some(match usage {
        4..=29 => usage + 25,
        30..=38 => usage - 22,
        39 => 7,
        40 => 66, 41 => 4, 42 => 67, 43 => 61, 44 => 62, 45 => 69, 46 => 70, 47 => 71, 48 => 72, 49 => 73,
        51 => 74, 52 => 75, 53 => 68, 54 => 55, 55 => 56, 56 => 76,
        74 => 122, 75 => 92, 76 => 112, 77 => 123, 78 => 93, 79 => 22, 80 => 21, 81 => 20, 82 => 19,
        224 => 113, 225 => 59, 226 => 57,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(top: u8, length: u32) -> [u8; 12] {
        let mut h = [0; 12];
        h[0] = top;
        h[8..].copy_from_slice(&length.to_be_bytes());
        h
    }

    #[test]
    fn config_packets_are_found_in_every_supported_scrcpy() {
        // 3.x: config 63, key 62. 4.x and 5.x: session 63, config 62, key 61.
        assert_eq!(packet(header(0x80, 9), 3).unwrap(), (Packet::Config, 9));
        assert_eq!(packet(header(0x40, 9), 3).unwrap(), (Packet::Frame, 9));
        for major in [4, 5] {
            assert_eq!(packet(header(0x40, 9), major).unwrap(), (Packet::Config, 9));
            assert_eq!(packet(header(0x20, 9), major).unwrap(), (Packet::Frame, 9));
        }
        assert!(packet(header(0, 0), 5).is_err() && packet(header(0, u32::MAX), 5).is_err());
    }

    #[test]
    fn options_follow_the_version_and_settings() {
        let mirror = Mirror { max_size: 1600, max_fps: 60, mbps: 8, rotation: Rotation::Locked, keep_awake: true, screen_off: false, show_touches: false };
        let v5 = options("1", 5, &mirror);
        assert!(v5.contains("video_bit_rate=8000000 ") && v5.contains("send_stream_meta=false") && v5.contains("stay_awake=true") && v5.ends_with(" capture_orientation=@"));
        assert!(!v5.contains("cleanup"), "the phone's settings are put back");
        assert!(options("1", 3, &Mirror { rotation: Rotation::Follow, ..mirror }).contains("send_codec_meta=false"));
    }

    #[test]
    fn controls_match_scrcpys_wire_format() {
        assert_eq!(units(&[0, 0, 0, 1, 103, 5, 0, 0, 1, 104, 3]).collect::<Vec<_>>(), [&[103, 5][..], &[104, 3]]);
        let touch = message(&Control::Input(Input::Touch { phase: Phase::End, x: 1., y: -1. }, [1080, 1920]));
        assert_eq!((touch.len(), &touch[10..14], &touch[14..18]), (32, &1079u32.to_be_bytes()[..], &[0; 4][..]));
        assert_eq!(message(&Control::Text("ab".into())), [1, 0, 0, 0, 2, b'a', b'b']);
        let paste = message(&Control::Text("é".into()));
        assert_eq!((paste.len(), paste[0], paste[9], &paste[10..14]), (16, 9, 1, &[0, 0, 0, 2][..]));
        assert_eq!(message(&Control::Key(4)).len(), 28);
    }

    #[test]
    fn dropping_a_mirror_lifts_a_held_finger() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = Arc::new(TcpStream::connect(listener.local_addr().unwrap()).unwrap());
        let mut phone = listener.accept().unwrap().0;
        let out = Arc::new(Mutex::new(Out { socket: Some(socket), held: None }));
        send(&out, Control::Input(Input::Touch { phase: Phase::Start, x: 0.5, y: 0.5 }, [100, 100])).unwrap();
        drop(Stream { out, input: async_channel::bounded(1).0, cancel: Cancel::default() });
        let mut sent = vec![];
        phone.read_to_end(&mut sent).unwrap();
        assert_eq!((sent.len(), sent[1], sent[33]), (64, 0, ACTION_UP));
        assert_eq!(sent[42..50], sent[10..18], "it lifts where it was");
    }

    struct Video(CVPixelBuffer);
    impl gpui::Render for Video {
        fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
            use gpui::Styled;
            gpui::surface(self.0.clone()).size_full()
        }
    }

    /// The window draws the video's own format and screenshots convert it. Both must show the same
    /// colors, whichever of the two matrices the phone's encoder names.
    #[test]
    fn video_colors_match_on_screen_and_in_screenshots() {
        use core_video::{buffer::CVBufferSetAttachment, image_buffer::*};
        use gpui::AppContext;
        let clip = include_bytes!("testdata/clip.h264");
        let picture = units(clip).find(|u| u[0] & 31 == 5).unwrap();
        let frame = Decoder::new(clip).unwrap().frame(&[&[0, 0, 0, 1], picture].concat(), &mut vec![]).unwrap().take();
        let mut cx = gpui::HeadlessAppContext::with_platform(Arc::new(gpui_macos::MacTextSystem::new()), Arc::new(()), gpui_platform::current_headless_renderer);
        for (matrix, kr, kb) in unsafe { [(kCVImageBufferYCbCrMatrix_ITU_R_601_4, 0.299, 0.114), (kCVImageBufferYCbCrMatrix_ITU_R_709_2, 0.2126, 0.0722)] } {
            for rgb in [[200., 40., 40.], [40., 180., 60.], [50., 70., 210.], [128., 128., 128.]] {
                let y: f64 = kr * rgb[0] + (1. - kr - kb) * rgb[1] + kb * rgb[2];
                let cbcr = [(rgb[2] - y) / (2. - 2. * kb) + 128., (rgb[0] - y) / (2. - 2. * kr) + 128.];
                unsafe {
                    CVBufferSetAttachment(frame.as_concrete_TypeRef(), kCVImageBufferYCbCrMatrixKey, matrix.cast(), 1);
                    assert_eq!(frame.lock_base_address(0), 0);
                    let plane = |i| std::slice::from_raw_parts_mut(frame.get_base_address_of_plane(i).cast::<u8>(), frame.get_bytes_per_row_of_plane(i) * frame.get_height_of_plane(i));
                    plane(0).fill(y.round() as u8);
                    for pair in plane(1).chunks_exact_mut(2) { pair.copy_from_slice(&cbcr.map(|c| c.round() as u8)); }
                    frame.unlock_base_address(0);
                }
                let saved = crate::sim_live::rgba(&frame).unwrap();
                let window = cx.open_window(gpui::size(gpui::px(64.), gpui::px(128.)), |_, cx| cx.new(|_| Video(frame.clone()))).unwrap();
                let drawn = cx.update_window(window.into(), |_, window, cx| { let _ = window.draw(cx); window.render_to_image().unwrap() }).unwrap();
                for (name, image) in [("drawn", &drawn), ("saved", &saved)] {
                    let got = image.get_pixel(20, 20).0;
                    assert!((0..3).all(|c| (f64::from(got[c]) - rgb[c]).abs() <= 4.), "{name}: {got:?} for {rgb:?}");
                }
            }
        }
    }

    /// 0.4 s of a 64x128 test picture from ffmpeg (libx264, baseline), as scrcpy 5 frames it.
    #[test]
    fn a_real_clip_decodes_survives_damage_and_records() {
        let clip = include_bytes!("testdata/clip.h264");
        let mut stream = vec![];
        let mut add = |top: u8, data: &[u8]| { stream.extend(header(top, data.len() as u32)); stream.extend(data); };
        let start = |unit: &[u8]| [&[0, 0, 0, 1], unit].concat();
        let all: Vec<_> = units(clip).collect();
        let config: Vec<u8> = all.iter().filter(|u| matches!(u[0] & 31, 7 | 8)).take(2).flat_map(|u| start(u)).collect();
        add(0x40, &config);
        add(0, &[1, 2, 3]);
        let pictures: Vec<_> = all.iter().filter(|u| matches!(u[0] & 31, 1 | 5)).collect();
        for picture in &pictures { add(if picture[0] & 31 == 5 { 0x20 } else { 0 }, &start(picture)); }
        let (tx, rx) = async_channel::bounded(1);
        let (input, asked) = async_channel::bounded(8);
        assert_eq!(decode(&mut &stream[..], 5, &tx, &input).unwrap_err(), "The phone disconnected");
        assert_eq!(asked.try_recv().unwrap(), Control::Restart, "damage asks for a whole frame");
        assert!(asked.is_empty());
        let Event::Surface(frame) = rx.try_recv().unwrap() else { panic!("no frame") };
        assert!(rx.is_empty(), "only the newest frame waits");
        let frame = frame.take();
        assert_eq!((frame.get_width(), frame.get_height()), (64, 128));
        // The same whole picture three times, then a new one: a repeat is not shown again.
        let mut still = vec![];
        for (top, data) in [(0x40, &config), (0x20, &start(pictures[0])), (0x20, &start(pictures[0])), (0x20, &start(pictures[0])), (0, &start(pictures[1]))] {
            still.extend(header(top, data.len() as u32));
            still.extend(data);
        }
        let (tx, rx) = async_channel::unbounded();
        assert_eq!(decode(&mut &still[..], 5, &tx, &input).unwrap_err(), "The phone disconnected");
        assert_eq!(rx.len(), 2);
        let path = std::env::temp_dir().join(format!("canopy-movie-{}.mov", std::process::id()));
        let movie = Movie::start(&path, &frame).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        movie.add(&frame);
        assert!(movie.finish());
        assert!(std::fs::metadata(&path).unwrap().len() > 500);
        std::fs::remove_file(path).unwrap();
    }
}
