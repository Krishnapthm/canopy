//! Local Android tools. Opening a picker never starts adb or contacts a device.
use crate::settings::Person;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
#[cfg(target_os = "macos")]
pub mod stream;
pub mod tools;

pub const PICKER: &str = "android";
#[derive(Clone)]
pub struct Setup {
    pub adb: Option<PathBuf>,
    pub server: Option<(PathBuf, String)>,
    pub qr: bool,
    pub max_size: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub reconnect: bool,
}

fn locate(name: &str, override_path: &str) -> Option<PathBuf> {
    let mut paths = Vec::new();
    if override_path.is_empty() {
        if let Some(path) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&path).filter(|p| p.is_absolute()).map(|p| p.join(name)));
        }
        if name == "adb" {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            for root in [
                std::env::var_os("ANDROID_HOME").map(PathBuf::from),
                std::env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from),
                home.as_ref().map(|h| h.join("Library/Android/sdk")),
                home.map(|h| h.join("Android/Sdk")),
            ]
            .into_iter()
            .flatten()
            {
                paths.push(root.join("platform-tools/adb"));
            }
        }
        paths.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(|p| Path::new(p).join(name)));
    } else {
        paths.push(override_path.into());
    }
    paths.into_iter().find(|p| p.is_absolute() && p.is_file())
}

pub fn probe(p: &Person) -> Setup {
    let adb = locate("adb", &p.android_adb)
        .filter(|path| run(adb(path).arg("version"), None).is_ok_and(|s| s.contains("Android Debug Bridge")));
    let qr =
        adb.as_ref().is_some_and(|path| run(self::adb(path).arg("help"), None).is_ok_and(|s| s.contains("pair [--qr")));
    let server = locate("scrcpy", &p.android_scrcpy).and_then(|path| {
        let version = run(Command::new(&path).arg("--version"), None)
            .ok()?
            .lines()
            .next()?
            .strip_prefix("scrcpy ")?
            .split_whitespace()
            .next()?
            .to_owned();
        if !version.split('.').all(|v| v.parse::<u16>().is_ok())
            || !matches!(version.split('.').next(), Some("3" | "4" | "5"))
        {
            return None;
        }
        let exe = path.canonicalize().ok()?;
        let bin = exe.parent()?;
        let server = [
            bin.join("scrcpy-server"),
            bin.join("../share/scrcpy/scrcpy-server"),
            bin.join("../lib/scrcpy/scrcpy-server"),
        ]
        .into_iter()
        .find(|p| p.is_file())?;
        Some((server, version))
    });
    Setup {
        adb,
        server,
        qr,
        max_size: p.android_max_size,
        fps: p.android_max_fps,
        bitrate: p.android_mbps * 1_000_000,
        reconnect: p.android_reconnect,
    }
}

pub fn adb(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    cmd.args(["-P", "5037"]);
    cmd.env_remove("ADB_SERVER_SOCKET")
        .env_remove("ANDROID_ADB_SERVER_ADDRESS")
        .env_remove("ANDROID_ADB_SERVER_PORT")
        .env_remove("ANDROID_SERIAL")
        .env_remove("ADB_TRACE")
        .env("ADB_MDNS_AUTO_CONNECT", "0");
    cmd
}

fn run(cmd: &mut Command, secret: Option<&str>) -> Result<String, String> {
    let mut child = cmd
        .stdin(if secret.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = tx.send(stdout.take(4_194_305).read_to_string(&mut buf).map(|_| buf));
    });
    if let Some(code) = secret {
        let _ = writeln!(child.stdin.take().unwrap(), "{code}");
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => {
                return Err("Android command failed. Check the device and USB debugging authorization.".into());
            }
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Android command timed out".into());
            }
        }
    }
    let out =
        rx.recv_timeout(Duration::from_secs(1)).map_err(|_| "Android output timed out")?.map_err(|e| e.to_string())?;
    if out.len() > 4_194_304 {
        return Err("Android response too large".into());
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Phone {
    pub serial: String,
    pub model: String,
    pub transport: u64,
    pub state: State,
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ready,
    Unauthorized,
    Offline,
}
pub fn devices(path: &Path) -> Result<Vec<Phone>, String> {
    Ok(parse(&run(adb(path).args(["devices", "-l"]), None)?))
}
fn parse(list: &str) -> Vec<Phone> {
    list.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            if serial.starts_with("emulator-") || serial.len() > 256 || serial.chars().any(char::is_control) {
                return None;
            }
            let state = match parts.next()? {
                "device" => State::Ready,
                "unauthorized" => State::Unauthorized,
                "offline" => State::Offline,
                _ => return None,
            };
            let mut model = serial.to_owned();
            let mut transport = 0;
            for field in parts {
                if let Some(id) = field.strip_prefix("transport_id:") {
                    transport = id.parse().ok()?;
                }
                if let Some(name) = field.strip_prefix("model:") {
                    model = name.replace('_', " ");
                }
                if field.starts_with("product:sdk_gphone") || field.starts_with("device:emu") {
                    return None;
                }
            }
            if state == State::Ready && transport == 0 {
                return None;
            }
            Some(Phone { serial: serial.into(), model, transport, state })
        })
        .collect()
}

#[derive(Clone)]
pub struct Session {
    pub setup: Setup,
    pub phone: Phone,
}
impl Session {
    fn command(&self) -> Command {
        let mut cmd = adb(self.setup.adb.as_ref().unwrap());
        cmd.arg("-t").arg(self.phone.transport.to_string());
        cmd
    }
    fn verify(&self) -> Result<(), String> {
        if !devices(self.setup.adb.as_ref().unwrap())?.contains(&self.phone) {
            return Err("Device changed. Choose your phone again.".into());
        }
        Ok(())
    }
}

pub fn pair(path: &Path, address: &str, code: Option<&str>) -> Result<(), String> {
    let addr =
        address.parse::<std::net::SocketAddrV4>().map_err(|_| "Enter the phone's private IPv4 address and port")?;
    if !addr.ip().is_private() || addr.port() == 0 {
        return Err("Use a private network address and port".into());
    }
    if let Some(code) = code {
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Enter the six digits on the phone".into());
        }
        if run(adb(path).args(["pair", address]), Some(code))?.contains("Successfully paired") {
            return Ok(());
        }
        Err("Pairing failed. Request a new code on the phone.".into())
    } else {
        let out = run(adb(path).args(["connect", address]), None)?;
        if out.starts_with("connected to ") || out.starts_with("already connected to ") {
            Ok(())
        } else {
            Err("Could not connect. Use the wireless debugging port, not the pairing port.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_transports_only() {
        let phones = parse(
            "List of devices attached\nemulator-5554 device transport_id:4\na device model:Pixel_8 transport_id:7\nb unauthorized transport_id:8\nc offline\nd device transport_id:bad\ne device\n",
        );
        assert_eq!(phones.len(), 3);
        assert_eq!(phones[0].model, "Pixel 8");
        assert_eq!(phones[0].transport, 7);
        assert_eq!(phones[1].state, State::Unauthorized);
    }
    #[test]
    fn qr_is_pixels_only_with_white_quiet_zone() {
        let pixels = qr_pixels(&["▀▄              ".into()]).unwrap();
        assert_eq!(pixels.get_pixel(32, 32).0[0], 0);
        assert_eq!(pixels.get_pixel(32, 36).0[0], 255);
        assert_eq!(pixels.get_pixel(36, 36).0[0], 0);
        assert_eq!(pixels.get_pixel(0, 0).0[0], 255);
        assert!(qr_pixels(&["ignored terminal output".into()]).is_none());
    }
    #[test]
    fn reject_external_or_malformed_pairing() {
        for (addr, code) in [
            ("8.8.8.8:123", None),
            ("localhost:123", None),
            ("192.168.1.2:0", None),
            ("192.168.1.3:44", Some("1;test")),
        ] {
            assert!(pair(Path::new("/invalid"), addr, code).is_err())
        }
    }
}

/// ADB owns the one-use secret, discovery, timeout and pairing protocol. Only pixels reach GPUI.
pub fn qr(path: &Path, tx: async_channel::Sender<image::RgbaImage>) -> Result<(), String> {
    use std::io::{BufRead, BufReader};
    let mut child = adb(path)
        .args(["pair", "--qr"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().unwrap();
    let closed = tx.clone();
    let reader = std::thread::spawn(move || {
        let mut rows = vec![];
        let mut done = false;
        for line in BufReader::new(stdout.take(65536)).lines().map_while(Result::ok) {
            if line.contains("Successfully paired") {
                done = true
            }
            if line.contains("Waiting for device") || (!rows.is_empty() && line.trim().is_empty()) {
                if let Some(image) = qr_pixels(&rows) {
                    let _ = tx.try_send(image);
                }
                rows.clear();
            } else if line.contains(['█', '▀', '▄']) {
                rows.push(line)
            }
        }
        done
    });
    let end = std::time::Instant::now() + Duration::from_secs(90);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() && reader.join().unwrap_or(false) {
                    Ok(())
                } else {
                    Err("QR pairing failed. Try a new code.".into())
                };
            }
            Ok(None) if !closed.is_closed() && std::time::Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("QR pairing expired".into());
            }
        }
    }
}
fn qr_pixels(rows: &[String]) -> Option<image::RgbaImage> {
    let w = rows.iter().map(|s| s.chars().count()).max()?;
    if !(16..=512).contains(&w) || rows.len() > 256 {
        return None;
    }
    let h = rows.len() * 2;
    let mut img = image::RgbaImage::from_pixel((w + 16) as u32 * 4, (h + 16) as u32 * 4, image::Rgba([255; 4]));
    let inverse = rows[0].chars().all(|c| c == '█');
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            let pair = match c {
                '█' => [true, true],
                '▀' => [true, false],
                '▄' => [false, true],
                ' ' => [false, false],
                _ => return None,
            };
            for (dy, v) in pair.into_iter().enumerate() {
                if v != inverse {
                    for i in 0..4 {
                        for j in 0..4 {
                            img.put_pixel(
                                (x + 8) as u32 * 4 + i,
                                (y * 2 + dy + 8) as u32 * 4 + j,
                                image::Rgba([0, 0, 0, 255]),
                            )
                        }
                    }
                }
            }
        }
    }
    Some(img)
}
