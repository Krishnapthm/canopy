//! The local adb server, spoken to directly: one loopback socket per request instead of a process.
//! Every request belongs to a `Cancel`, so Kill ends whatever is running at once.
//! See docs/canopy/harness-notes/android-adb.md.
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const SERVER: (&str, u16) = ("127.0.0.1", 5037);
/// The largest reply kept: a UI tree or a log.
const MAX_REPLY: usize = 4 << 20;

/// Ends the requests that share it. Once cancelled it refuses new ones.
#[derive(Clone, Default)]
pub struct Cancel(Arc<Mutex<(bool, Vec<Weak<TcpStream>>)>>);

impl Cancel {
    pub fn cancel(&self) {
        let mut state = self.0.lock().unwrap();
        state.0 = true;
        for socket in state.1.drain(..).filter_map(|s| s.upgrade()) { let _ = socket.shutdown(Shutdown::Both); }
    }
    pub fn cancelled(&self) -> bool { self.0.lock().unwrap().0 }
    fn watch(&self, socket: &Arc<TcpStream>) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        if state.0 { return Err(STOPPED.into()); }
        state.1.retain(|s| s.strong_count() > 0);
        state.1.push(Arc::downgrade(socket));
        Ok(())
    }
}

pub const STOPPED: &str = "the device was cut off";

/// The adb program, for the few things its server does not do.
#[derive(Clone, Debug, PartialEq)]
pub struct Adb { pub path: PathBuf }

impl Adb {
    pub fn command(&self) -> Command {
        let mut cmd = Command::new(&self.path);
        cmd.args(["-P", "5037"]).stdin(Stdio::null()).stderr(Stdio::piped()).stdout(Stdio::piped());
        // The server Canopy talks to is the local one, whatever this shell points adb at.
        for name in ["ADB_SERVER_SOCKET", "ANDROID_ADB_SERVER_ADDRESS", "ANDROID_ADB_SERVER_PORT", "ANDROID_SERIAL", "ADB_TRACE"] { cmd.env_remove(name); }
        cmd
    }

    fn connect(&self) -> Result<TcpStream, String> {
        if let Ok(socket) = TcpStream::connect(SERVER) { return Ok(socket); }
        run(self.command().arg("start-server"), Duration::from_secs(10), &Cancel::default())?;
        TcpStream::connect(SERVER).map_err(|e| format!("Can't reach adb: {e}"))
    }

    fn open(&self, requests: &[&str], cancel: &Cancel, timeout: Duration) -> Result<Arc<TcpStream>, String> {
        let socket = Arc::new(self.connect()?);
        cancel.watch(&socket)?;
        let timeouts = socket.set_read_timeout(Some(timeout)).and_then(|_| socket.set_write_timeout(Some(timeout))).and_then(|_| socket.set_nodelay(true));
        timeouts.map_err(|e| e.to_string())?;
        for request in requests { ask(&mut &*socket, request).map_err(|e| said(e, cancel))?; }
        Ok(socket)
    }

    /// One `host:` request and its whole reply.
    pub fn host(&self, request: &str, timeout: Duration, cancel: &Cancel) -> Result<String, String> {
        let socket = self.open(&[request], cancel, timeout)?;
        block(&mut &*socket).map_err(|e| said(e, cancel))
    }

    /// A `host:track-*` request: `each` gets every pushed update until it returns false.
    pub fn track(&self, request: &str, cancel: &Cancel, mut each: impl FnMut(String) -> bool) -> Result<(), String> {
        let socket = self.open(&[request], cancel, Duration::from_secs(5))?;
        socket.set_read_timeout(None).map_err(|e| e.to_string())?;
        loop {
            let update = block(&mut &*socket).map_err(|e| said(e, cancel))?;
            if !each(update) { return Ok(()); }
        }
    }

    /// Opens a service on one connected phone, such as `localabstract:<name>`.
    pub fn service(&self, transport: u64, service: &str, timeout: Duration, cancel: &Cancel) -> Result<Arc<TcpStream>, String> {
        self.open(&[&format!("host:transport-id:{transport}"), service], cancel, timeout)
    }

    /// Runs `script` on the phone. A failing exit code is an error with what it printed.
    pub fn shell(&self, transport: u64, script: &str, timeout: Duration, cancel: &Cancel) -> Result<String, String> {
        let until = Instant::now() + timeout;
        let socket = self.service(transport, &format!("shell,v2,raw:{script}"), timeout, cancel)?;
        shell_reply(&mut &*socket, || {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() { return Err(io::ErrorKind::TimedOut.into()); }
            socket.set_read_timeout(Some(left))
        }).map_err(|e| said(e, cancel))?
    }

    /// Lets the phone reach a port on this computer as its own localhost.
    pub fn reverse(&self, transport: u64, port: u16, cancel: &Cancel) -> Result<(), String> {
        let socket = self.service(transport, &format!("reverse:forward:tcp:{port};tcp:{port}"), Duration::from_secs(5), cancel)?;
        status(&mut &*socket).map_err(|e| said(e, cancel))
    }
}

fn said(error: io::Error, cancel: &Cancel) -> String {
    if cancel.cancelled() { return STOPPED.into(); }
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "the phone took too long to answer".into(),
        io::ErrorKind::UnexpectedEof => "the phone disconnected".into(),
        _ => error.to_string(),
    }
}

fn ask(socket: &mut (impl Read + Write), request: &str) -> io::Result<()> {
    socket.write_all(format!("{:04x}{request}", request.len()).as_bytes())?;
    status(socket)
}

fn status(socket: &mut impl Read) -> io::Result<()> {
    let mut status = [0; 4];
    socket.read_exact(&mut status)?;
    match &status {
        b"OKAY" => Ok(()),
        b"FAIL" => Err(io::Error::other(block(socket)?)),
        _ => Err(io::Error::other("adb sent an unknown reply")),
    }
}

/// Four hex digits of length, then the text.
fn block(socket: &mut impl Read) -> io::Result<String> {
    let mut length = [0; 4];
    socket.read_exact(&mut length)?;
    let length = std::str::from_utf8(&length).ok().and_then(|s| usize::from_str_radix(s, 16).ok()).ok_or_else(|| io::Error::other("adb sent a bad length"))?;
    let mut text = vec![0; length];
    socket.read_exact(&mut text)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// The shell protocol: packets of an id, a little-endian length and bytes. 1 and 2 are the
/// output streams, 3 the exit code.
fn shell_reply(socket: &mut impl Read, mut before: impl FnMut() -> io::Result<()>) -> io::Result<Result<String, String>> {
    let (mut out, mut err) = (vec![], vec![]);
    loop {
        before()?;
        let mut head = [0; 5];
        socket.read_exact(&mut head)?;
        let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
        if out.len() + err.len() + length > MAX_REPLY { return Err(io::Error::other("the phone sent too much")); }
        let mut data = vec![0; length];
        socket.read_exact(&mut data)?;
        match head[0] {
            1 => out.append(&mut data),
            2 => err.append(&mut data),
            3 => {
                let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_owned();
                if data == [0] { return Ok(Ok(String::from_utf8_lossy(&out).into_owned())); }
                let why = [text(&err), text(&out)].into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| "the phone refused".into());
                return Ok(Err(why));
            }
            _ => {}
        }
    }
}

/// Runs a local program to its end, or stops it at `timeout` or on cancel. Its last line of
/// complaint is the error.
pub fn run(cmd: &mut Command, timeout: Duration, cancel: &Cancel) -> Result<String, String> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let read = |stream: Option<Box<dyn Read + Send>>| std::thread::spawn(move || {
        let mut text = vec![];
        if let Some(stream) = stream { let _ = stream.take(MAX_REPLY as u64).read_to_end(&mut text); }
        String::from_utf8_lossy(&text).into_owned()
    });
    let out = read(child.stdout.take().map(|s| Box::new(s) as _));
    let err = read(child.stderr.take().map(|s| Box::new(s) as _));
    let until = Instant::now() + timeout;
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if cancel.cancelled() || Instant::now() > until => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if cancel.cancelled() { STOPPED.into() } else { "it took too long".into() });
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    // `adb start-server` leaves the server holding the pipes: do not wait for them to close.
    let text = |t: std::thread::JoinHandle<String>| {
        let until = Instant::now() + Duration::from_millis(500);
        while !t.is_finished() && Instant::now() < until { std::thread::sleep(Duration::from_millis(5)); }
        if t.is_finished() { t.join().unwrap_or_default() } else { String::new() }
    };
    let (out, err) = (text(out), text(err));
    if status.success() { return Ok(out); }
    let last = |s: &str| s.lines().map(str::trim).rfind(|l| !l.is_empty()).map(str::to_owned);
    Err(last(&err).or_else(|| last(&out)).unwrap_or_else(|| "it failed".into()))
}

/// The first of `paths` that is a file.
pub fn first_file(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    paths.into_iter().find(|p| p.is_absolute() && Path::is_file(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(id: u8, data: &[u8]) -> Vec<u8> { [&[id][..], &(data.len() as u32).to_le_bytes(), data].concat() }

    #[test]
    fn shell_replies_split_output_and_exit_code() {
        let ok = [packet(1, b"one "), packet(2, b"noise"), packet(1, b"two"), packet(3, &[0])].concat();
        assert_eq!(shell_reply(&mut &ok[..], || Ok(())).unwrap(), Ok("one two".into()));
        let failed = [packet(1, b"out"), packet(2, b"no such app\n"), packet(3, &[1])].concat();
        assert_eq!(shell_reply(&mut &failed[..], || Ok(())).unwrap(), Err("no such app".into()));
        assert!(shell_reply(&mut &packet(1, b"cut")[..6], || Ok(())).is_err(), "a cut connection is not a result");
    }

    #[test]
    fn cancel_ends_a_running_request_and_refuses_the_next() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = Arc::new(TcpStream::connect(listener.local_addr().unwrap()).unwrap());
        let _phone = listener.accept().unwrap();
        let cancel = Cancel::default();
        cancel.watch(&socket).unwrap();
        let reader = { let socket = socket.clone(); std::thread::spawn(move || block(&mut &*socket)) };
        cancel.cancel();
        assert!(reader.join().unwrap().is_err());
        assert_eq!(cancel.watch(&socket).unwrap_err(), STOPPED);
        assert_eq!(said(io::ErrorKind::UnexpectedEof.into(), &cancel), STOPPED);
    }
}
