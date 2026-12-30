//! scrcpy server only. ADB's localabstract service avoids listening on any host port.
use super::*;
use crate::sim_live::{Event, Input, Phase, Surface};
use std::{
    ffi::c_void,
    io,
    net::{Shutdown, TcpStream},
    sync::{Arc, Mutex},
    thread,
};
type Socket = Arc<Mutex<Option<TcpStream>>>;
pub struct Stream {
    socket: Socket,
    input: async_channel::Sender<(Input, [u16; 2])>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.input.close();
        if let Some(socket) = self.socket.lock().unwrap().take() {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}
impl Stream {
    pub fn send(&self, input: Input, size: [u16; 2]) {
        if self.input.try_send((input, size)).is_err() {
            if let Some(s) = self.socket.lock().unwrap().as_ref() {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
    }
    pub fn start(session: Session, events: async_channel::Sender<Event>) -> Self {
        let socket = Socket::default();
        let active = socket.clone();
        let (input, rx) = async_channel::bounded(2048);
        thread::spawn(move || {
            let result = play(&session, &active, &rx, &events);
            if let Err(err) = result {
                let _ = events.send_blocking(Event::Exit(Some(err.to_string())));
            }
        });
        Self { socket, input }
    }
}
struct Server(std::process::Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
type Error = Box<dyn std::error::Error>;
fn service(id: u64, name: &str) -> io::Result<TcpStream> {
    let mut socket = TcpStream::connect(("127.0.0.1", 5037))?;
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    socket.set_nodelay(true)?;
    for request in [format!("host:transport-id:{id}"), format!("localabstract:{name}")] {
        write!(socket, "{:04x}{request}", request.len())?;
        let mut status = [0; 4];
        socket.read_exact(&mut status)?;
        if &status != b"OKAY" {
            return Err(io::Error::other("ADB could not open the scrcpy channel"));
        }
    }
    Ok(socket)
}
fn play(
    session: &Session,
    active: &Socket,
    rx: &async_channel::Receiver<(Input, [u16; 2])>,
    events: &async_channel::Sender<Event>,
) -> Result<(), Error> {
    let setup = &session.setup;
    let (path, version) = setup.server.as_ref().ok_or("Install scrcpy with its server")?;
    session.verify()?;
    let mut random = [0; 4];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let id = format!("{:08x}", u32::from_be_bytes(random) & 0x7fffffff);
    let name = format!("scrcpy_{id}");
    let jar = format!("/data/local/tmp/canopy-{id}.jar");
    if rx.is_closed() {
        return Ok(());
    }
    run(session.command().arg("push").arg(path).arg(&jar), None)?;
    let meta = if version.starts_with("3.") { "send_codec_meta" } else { "send_stream_meta" };
    let server = format!(
        "CLASSPATH={jar} app_process / com.genymobile.scrcpy.Server {version} scid={id} tunnel_forward=true audio=false video_codec=h264 max_size={} max_fps={} video_bit_rate={} send_device_meta=false {meta}=false clipboard_autosync=false cleanup=false",
        setup.max_size, setup.fps, setup.bitrate
    );
    let _server = Server(
        session
            .command()
            .args(["shell", &server])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    );
    let mut video = (0..80).find_map(|_| {
        if rx.is_closed() {
            return None;
        }
        thread::sleep(Duration::from_millis(50));
        let mut s = service(session.phone.transport, &name).ok()?;
        s.read_exact(&mut [0]).ok()?;
        Some(s)
    });
    let _ = run(session.command().args(["shell", "rm", "-f", &jar]), None);
    let mut video =
        video.take().ok_or("scrcpy did not start. Check server compatibility and debugging permissions.")?;
    let mut control = service(session.phone.transport, &name)?;
    video.set_read_timeout(None)?;
    *active.lock().unwrap() = Some(video.try_clone()?);
    if rx.is_closed() {
        return Ok(());
    }
    let reader = video.try_clone()?;
    let commands = rx.clone();
    let writer = thread::spawn(move || {
        while let Ok((input, size)) = commands.recv_blocking() {
            if commands.is_closed() {
                break;
            }
            if inject(&mut control, input, size).is_err() {
                break;
            }
        }
        let _ = reader.shutdown(Shutdown::Both);
    });
    let result = decode(&mut video, events);
    rx.close();
    let _ = writer.join();
    result
}
unsafe extern "C" {
    fn android_decoder(sps: *const u8, ns: usize, pps: *const u8, np: usize) -> *mut c_void;
    fn android_frame(d: *mut c_void, data: *mut u8, size: usize) -> *mut c_void;
    fn android_free(d: *mut c_void);
}
struct Decoder(*mut c_void);
impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { android_free(self.0) }
    }
}
fn units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let starts = data.windows(3).enumerate().filter_map(|(i, w)| (w == [0, 0, 1]).then_some(i));
    starts.clone().zip(starts.skip(1).chain([data.len()])).filter_map(move |(i, j)| {
        let unit = &data[i + 3..j];
        let unit = unit.strip_suffix(&[0]).unwrap_or(unit);
        (!unit.is_empty()).then_some(unit)
    })
}
fn decode(video: &mut TcpStream, events: &async_channel::Sender<Event>) -> Result<(), Error> {
    let mut decoder = None;
    let mut data = vec![];
    let mut sample = vec![];
    loop {
        let mut header = [0; 12];
        video.read_exact(&mut header)?;
        let len = u32::from_be_bytes(header[8..].try_into()?) as usize;
        if !(1..=16 * 1024 * 1024).contains(&len) {
            return Err("Invalid scrcpy frame size".into());
        }
        data.resize(len, 0);
        video.read_exact(&mut data)?;
        if header[0] & 0x80 != 0 {
            let param = |kind| units(&data).find(|n| n[0] & 31 == kind).ok_or("Missing H.264 parameters");
            let (s, p) = (param(7)?, param(8)?);
            let d = unsafe { android_decoder(s.as_ptr(), s.len(), p.as_ptr(), p.len()) };
            if d.is_null() {
                return Err("Unsupported Android video format".into());
            }
            decoder = Some(Decoder(d));
            continue;
        }
        let d = decoder.as_ref().ok_or("Missing video configuration")?;
        sample.clear();
        for n in units(&data) {
            sample.extend_from_slice(&(n.len() as u32).to_be_bytes());
            sample.extend_from_slice(n);
        }
        if sample.is_empty() {
            return Err("Invalid Android video packet".into());
        }
        let frame = unsafe { android_frame(d.0, sample.as_mut_ptr(), sample.len()) };
        if frame.is_null() {
            return Err("Android video decode failed".into());
        }
        if events.send_blocking(Event::Surface(Surface(frame as usize))).is_err() {
            return Ok(());
        }
    }
}
fn inject(out: &mut impl Write, input: Input, [w, h]: [u16; 2]) -> io::Result<()> {
    let mut msg = [0u8; 32];
    match input {
        Input::Touch { phase, x, y } => {
            msg[0] = 2;
            msg[1] = match phase {
                Phase::Start => 0,
                Phase::End => 1,
                Phase::Move => 2,
            };
            msg[2..10].copy_from_slice(&(-2i64).to_be_bytes());
            for (i, n, size) in [(10, x, w), (14, y, h)] {
                let v = (n.clamp(0., 1.) * size as f64).floor() as u32;
                msg[i..i + 4].copy_from_slice(&v.min(size.saturating_sub(1) as u32).to_be_bytes());
            }
            msg[18..20].copy_from_slice(&w.to_be_bytes());
            msg[20..22].copy_from_slice(&h.to_be_bytes());
            if phase != Phase::End {
                msg[22..24].fill(255)
            }
            out.write_all(&msg)
        }
        Input::Gesture { ms, from, to } => {
            let steps = ms.div_ceil(16).clamp(1, 120);
            for i in 0..=steps {
                let coord = |k: usize| from[k] + (to[k] - from[k]) * i as f64 / steps as f64;
                inject(
                    out,
                    Input::Touch { phase: if i == 0 { Phase::Start } else { Phase::Move }, x: coord(0), y: coord(1) },
                    [w, h],
                )?;
                if i < steps {
                    thread::sleep(Duration::from_millis(ms / steps));
                }
            }
            inject(out, Input::Touch { phase: Phase::End, x: to[0], y: to[1] }, [w, h])
        }
        Input::Key { usage, down } | Input::Button { usage, down, .. } => {
            let code = if matches!(input, Input::Button { .. }) {
                match usage {
                    64 => 3,
                    48 => 26,
                    233 => 24,
                    234 => 25,
                    _ => return Ok(()),
                }
            } else {
                match usage {
                    4..=29 => usage + 25,
                    30..=38 => usage - 22,
                    39 => 7,
                    40 => 66,
                    41 => 4,
                    42 => 67,
                    43 => 61,
                    44 => 62,
                    45 => 69,
                    46 => 70,
                    47 => 71,
                    48 => 72,
                    49 => 73,
                    51 => 74,
                    52 => 75,
                    53 => 68,
                    54 => 55,
                    55 => 56,
                    56 => 76,
                    79 => 22,
                    80 => 21,
                    81 => 20,
                    82 => 19,
                    225 => 59,
                    224 => 113,
                    226 => 57,
                    _ => return Ok(()),
                }
            };
            msg[1] = u8::from(!down);
            msg[2..6].copy_from_slice(&code.to_be_bytes());
            out.write_all(&msg[..14])
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packet_boundaries() {
        assert_eq!(units(&[0, 0, 0, 1, 103, 5, 0, 0, 1, 104, 3]).collect::<Vec<_>>(), vec![&[103, 5][..], &[104, 3]]);
        let mut bytes = vec![];
        inject(&mut bytes, Input::Touch { phase: Phase::End, x: 1., y: -1. }, [1080, 1920]).unwrap();
        assert_eq!(bytes.len(), 32);
        assert_eq!(&bytes[10..14], &1079u32.to_be_bytes());
        assert_eq!(&bytes[14..18], &[0; 4]);
    }
}
