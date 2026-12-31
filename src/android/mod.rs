//! Android phones through the adb and scrcpy already on this computer: finding, pairing, reading
//! and driving them. Blocking calls; run them off the UI thread. adb.rs speaks to the adb server
//! and stream.rs mirrors the screen. See docs/site/content/simulator.md and
//! docs/canopy/harness-notes/android-adb.md.
pub mod adb;
#[cfg(target_os = "macos")]
pub mod stream;

use crate::device::{Id, Kill, Operation, Rotation, Spot};
use crate::settings::Person;
pub use adb::{Adb, Cancel};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const QUICK: Duration = Duration::from_secs(8);
/// What adb advertises for a phone whose wireless debugging is on, and for one waiting to pair.
const CONNECT: &str = "_adb-tls-connect._tcp";
const PAIRING: &str = "_adb-tls-pairing._tcp";

/// scrcpy's server file and the version it must be started with.
#[derive(Clone, Debug, PartialEq)]
pub struct Scrcpy { pub server: PathBuf, pub version: String, pub major: u32 }

/// What this computer has. Each error says how to get the missing one.
#[derive(Clone, Debug, PartialEq)]
pub struct Tools { pub adb: Result<Adb, String>, pub scrcpy: Result<Scrcpy, String> }

fn find(name: &str, chosen: &str) -> Option<PathBuf> {
    if !chosen.is_empty() { return adb::first_file([chosen.into()]); }
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let sdk = [var("ANDROID_HOME"), var("ANDROID_SDK_ROOT"), var("HOME").map(|h| h.join("Library/Android/sdk")), var("HOME").map(|h| h.join("Android/Sdk"))];
    let path: Vec<_> = std::env::var_os("PATH").iter().flat_map(std::env::split_paths).map(|p| p.join(name)).collect();
    let sdk = sdk.into_iter().flatten().filter(|_| name == "adb").map(|p| p.join("platform-tools/adb"));
    // An app opened from the Dock has a short PATH.
    adb::first_file(path.into_iter().chain(sdk).chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(|p| Path::new(p).join(name))))
}

impl Tools {
    pub fn adb(p: &Person) -> Result<Adb, String> {
        find("adb", &p.simulator_android_adb).map(|path| Adb { path })
            .ok_or_else(|| if cfg!(target_os = "macos") { "Phones need adb: brew install android-platform-tools" } else { "Phones need adb: install your system's adb package" }.to_owned())
    }

    pub fn find(p: &Person) -> Self {
        let adb = Self::adb(p);
        let scrcpy = find("scrcpy", &p.simulator_android_scrcpy)
            .ok_or_else(|| if cfg!(target_os = "macos") { "Showing a phone needs scrcpy: brew install scrcpy" } else { "Showing a phone needs scrcpy: install your system's scrcpy package" }.to_owned())
            .and_then(|path| Scrcpy::at(&path));
        Self { adb, scrcpy }
    }
}

impl Scrcpy {
    fn at(path: &Path) -> Result<Self, String> {
        let text = adb::run(Command::new(path).arg("--version"), QUICK, &Cancel::default()).map_err(|e| format!("scrcpy did not start: {e}"))?;
        let (version, major) = version(&text).ok_or("Canopy could not read scrcpy's version")?;
        if !(3..=5).contains(&major) { return Err(format!("scrcpy {version} is not supported: use version 3, 4 or 5")); }
        let exe = path.canonicalize().map_err(|e| e.to_string())?;
        let bin = exe.parent().ok_or("scrcpy has no folder")?;
        let server = adb::first_file(["scrcpy-server", "../share/scrcpy/scrcpy-server", "../lib/scrcpy/scrcpy-server"].map(|p| bin.join(p)))
            .ok_or("scrcpy is installed without its server file: reinstall it")?;
        Ok(Self { server, version, major })
    }
}

/// "scrcpy 5.2 <https://...>" as ("5.2", 5). The version reaches a shell: digits and dots only.
fn version(text: &str) -> Option<(String, u32)> {
    let version = text.lines().next()?.strip_prefix("scrcpy ")?.split_whitespace().next()?;
    if !version.split('.').all(|part| part.parse::<u16>().is_ok()) { return None; }
    Some((version.to_owned(), version.split('.').next()?.parse().ok()?))
}

// ---- Phones ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link { Usb, Wifi }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Ready,
    /// The phone is asking whether to trust this computer.
    Unauthorized,
    Offline,
    /// Linux: the user may not open the USB device.
    Forbidden,
    /// Connected over the network without TLS, which Canopy does not use.
    Unencrypted,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Phone {
    /// The hardware serial: the same over USB and Wi-Fi.
    pub serial: String,
    pub name: String,
    pub link: Link,
    pub state: State,
    /// adb's own name for the connection, and its number while connected.
    #[serde(skip)] pub address: String,
    #[serde(skip)] pub transport: u64,
}

/// A phone Canopy showed before (shared.json, `phones`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known { pub serial: String, pub name: String, pub link: Link, /** Unix seconds. */ pub last_used: u64 }

/// A phone advertising itself on the local network.
#[derive(Clone, Debug, PartialEq)]
pub struct Nearby { pub instance: String, pub address: String, pub pairing: bool }

impl Nearby {
    pub fn serial(&self) -> Option<&str> { guid_serial(&self.instance) }
}

/// `adb-<serial>-<random>`, optionally with its service name, as the serial.
fn guid_serial(name: &str) -> Option<&str> {
    name.split("._").next()?.strip_prefix("adb-")?.rsplit_once('-').map(|(serial, _)| serial).filter(|s| !s.is_empty())
}

/// `host:devices-l` lines. Emulators are left out until Canopy supports them.
fn parse(list: &str) -> Vec<Phone> {
    list.lines().filter_map(|line| {
        let (address, rest) = line.split_once(char::is_whitespace)?;
        let rest = rest.trim();
        if address.starts_with("emulator-") || rest.contains("product:sdk_gphone") || address.len() > 256 || address.chars().any(char::is_control) { return None; }
        let state = match rest.split_whitespace().next()? {
            "device" => State::Ready,
            "unauthorized" | "authorizing" => State::Unauthorized,
            "offline" | "connecting" => State::Offline,
            "no" => State::Forbidden,
            _ => return None,
        };
        let field = |name: &str| rest.split_whitespace().find_map(|f| f.strip_prefix(name));
        let link = if address.contains("._") || address.contains(':') { Link::Wifi } else { Link::Usb };
        let transport = field("transport_id:").and_then(|id| id.parse().ok()).unwrap_or(0);
        if state == State::Ready && transport == 0 { return None; }
        let serial = guid_serial(address).unwrap_or(address).to_owned();
        Some(Phone { name: field("model:").map_or_else(|| serial.clone(), |m| m.replace('_', " ")), serial, link, state, address: address.to_owned(), transport })
    }).collect()
}

/// Names phones connected by plain address and marks the unencrypted ones. A phone connected both
/// ways is listed once, by USB.
fn settle(adb: &Adb, list: &str, cancel: &Cancel) -> Vec<Phone> {
    let mut phones = parse(list);
    for phone in phones.iter_mut().filter(|p| p.state == State::Ready && p.link == Link::Wifi && !p.address.contains("._")) {
        match adb.shell(phone.transport, "getprop ro.serialno; getprop service.adb.tls.port", QUICK, cancel) {
            Ok(text) => {
                let mut lines = text.lines().map(str::trim);
                if let Some(serial) = lines.next().filter(|s| !s.is_empty()) { phone.serial = serial.to_owned(); }
                if !encrypted(&phone.address, lines.next().unwrap_or_default()) { phone.state = State::Unencrypted; }
            }
            Err(_) => phone.state = State::Offline,
        }
    }
    phones.sort_by_key(|p| (p.serial.clone(), p.state != State::Ready, p.link == Link::Wifi));
    phones.dedup_by(|b, a| a.serial == b.serial);
    phones
}

/// The phone's TLS port only ever speaks TLS; any other port is the old plain `adb tcpip`.
fn encrypted(address: &str, tls_port: &str) -> bool {
    !tls_port.is_empty() && tls_port != "0" && address.rsplit(':').next() == Some(tls_port)
}

fn nearby(list: &str) -> Vec<Nearby> {
    list.lines().filter_map(|line| {
        let mut parts = line.split('\t');
        let (instance, service, address) = (parts.next()?, parts.next()?, parts.next()?);
        let pairing = match service.trim_end_matches('.') { PAIRING => true, CONNECT => false, _ => return None };
        Some(Nearby { instance: instance.to_owned(), address: address.trim().to_owned(), pairing })
    }).collect()
}

/// What changed around this computer.
pub enum Seen { Phones(Vec<Phone>), Nearby(Vec<Nearby>) }

/// Reports phones as adb pushes changes, until `cancel` or the receiver goes away. Nothing polls.
pub fn watch(adb: Adb, tx: async_channel::Sender<Seen>, cancel: Cancel) {
    let (wifi, wifi_tx, wifi_cancel) = (adb.clone(), tx.clone(), cancel.clone());
    std::thread::spawn(move || {
        let look = |wifi: &Adb| wifi.host("host:mdns:services", QUICK, &wifi_cancel).map(|list| wifi_tx.send_blocking(Seen::Nearby(nearby(&list))).is_ok()).unwrap_or(false);
        // The push only says that something changed; the list is asked for in its stable format.
        // An older adb has no push: it is asked once.
        if wifi.track("host:track-mdns-services", &wifi_cancel, |_| look(&wifi)).is_err() { look(&wifi); }
    });
    std::thread::spawn(move || {
        let _ = adb.track("host:track-devices-l", &cancel, |list| tx.send_blocking(Seen::Phones(settle(&adb, &list, &cancel))).is_ok());
    });
}

pub fn phones(adb: &Adb, cancel: &Cancel) -> Result<Vec<Phone>, String> {
    Ok(settle(adb, &adb.host("host:devices-l", QUICK, cancel)?, cancel))
}

// ---- Connecting ----

/// Connects to a paired phone: one advertising TLS, or an address whose port turns out to be its
/// TLS port. Anything else is disconnected again.
pub fn connect(adb: &Adb, address: &str, cancel: &Cancel) -> Result<Phone, String> {
    let advertised = guid_serial(address).is_some();
    if !advertised { private(address)?; }
    let said = adb.host(&format!("host:connect:{address}"), Duration::from_secs(12), cancel)?;
    if !said.starts_with("connected to ") && !said.starts_with("already connected to ") {
        return Err("The phone did not answer. Check that Wireless debugging is on, both are on the same Wi-Fi, and that it is paired.".into());
    }
    let serial = guid_serial(address);
    let found = phones(adb, cancel)?.into_iter().find(|p| p.address == address || Some(p.serial.as_str()) == serial);
    match found {
        Some(phone) if phone.state == State::Ready => Ok(phone),
        Some(phone) if phone.state == State::Unencrypted => { let _ = disconnect(adb, &phone.address); Err(UNENCRYPTED.into()) }
        Some(_) => Err("The phone has not accepted this computer. Pair it first.".into()),
        None => Err("The phone connected and went away again. Try once more.".into()),
    }
}

pub const UNENCRYPTED: &str = "This phone is on adb's old unencrypted port. Turn on Wireless debugging on the phone and pair it, or use USB.";

pub fn disconnect(adb: &Adb, address: &str) -> Result<(), String> {
    adb.host(&format!("host:disconnect:{address}"), QUICK, &Cancel::default()).map(drop)
}

/// An IPv4 address and port on a private network.
fn private(address: &str) -> Result<(), String> {
    let parsed: std::net::SocketAddrV4 = address.parse().map_err(|_| "Type the address as the phone shows it, such as 192.168.1.20:37123")?;
    if !(parsed.ip().is_private() || parsed.ip().is_link_local()) || parsed.port() == 0 { return Err("Use the phone's address on your own network".into()); }
    Ok(())
}

/// Pairs with the six digits the phone shows, and returns its serial. The code goes to the local
/// adb server over loopback: never to a command line, a log or disk.
pub fn pair(adb: &Adb, address: &str, code: &str, cancel: &Cancel) -> Result<Option<String>, String> {
    private(address)?;
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) { return Err("Type the six digits the phone shows".into()); }
    let said = adb.host(&format!("host:pair:{code}:{address}"), Duration::from_secs(20), cancel)?;
    paired(&said).ok_or_else(|| "The phone did not accept the code. Ask it for a new one.".into())
}

/// adb's "Successfully paired to 1.2.3.4:5 [guid=adb-SERIAL-x]", with the serial when it names one.
fn paired(said: &str) -> Option<Option<String>> {
    said.contains("Successfully paired").then(|| said.split("[guid=").nth(1).and_then(guid_serial).map(str::to_owned))
}

/// Waits for the phone to connect after pairing: adb does it by itself, else its advertised name.
pub fn after_pairing(adb: &Adb, serial: Option<&str>, cancel: &Cancel) -> Result<Phone, String> {
    let until = Instant::now() + Duration::from_secs(12);
    while Instant::now() < until && !cancel.cancelled() {
        let found = phones(adb, cancel)?.into_iter().find(|p| p.state == State::Ready && p.link == Link::Wifi && serial.is_none_or(|s| s == p.serial));
        if let Some(phone) = found { return Ok(phone); }
        let advertised = nearby(&adb.host("host:mdns:services", QUICK, cancel)?).into_iter().find(|n| !n.pairing && serial.is_none_or(|s| n.serial() == Some(s)));
        if let Some(phone) = advertised.and_then(|n| connect(adb, &format!("{}.{CONNECT}", n.instance), cancel).ok()) { return Ok(phone); }
        std::thread::sleep(Duration::from_millis(400));
    }
    Err("Paired. The phone has not connected yet: type the address from its Wireless debugging screen.".into())
}

/// Connects a phone seen before, if it is advertising itself now.
pub fn reconnect(adb: &Adb, serial: &str, cancel: &Cancel) -> Result<Phone, String> {
    let list = nearby(&adb.host("host:mdns:services", QUICK, cancel)?);
    let near = list.iter().find(|n| !n.pairing && n.serial() == Some(serial)).ok_or("not nearby")?;
    connect(adb, &format!("{}.{CONNECT}", near.instance), cancel)
}

/// The phones Canopy may show now, for the orchestrator.
pub fn ready_phones(p: &Person) -> Result<Vec<crate::orchestrator::ReadyPhone>, String> {
    let adb = Tools::adb(p)?;
    Ok(phones(&adb, &Cancel::default())?.into_iter()
        .filter(|phone| phone.state == State::Ready && (phone.link == Link::Usb || p.simulator_android_wireless))
        .map(|phone| crate::orchestrator::ReadyPhone { id: Id::android(&phone.serial), name: phone.name }).collect())
}

/// How long one code is shown, and how long a new one replaces it while nobody scans.
const CODE: Duration = Duration::from_secs(120);
const CODES: Duration = Duration::from_secs(15 * 60);
const EXPIRED: &str = "The code expired. Try again.";

/// Shows a code to scan, and a fresh one each time it runs out, for up to 15 minutes. `show` gets
/// each as a picture. Returns the paired phone's serial.
pub fn pair_qr(adb: &Adb, show: impl Fn(image::RgbaImage) + Clone + Send + 'static, cancel: &Cancel) -> Result<Option<String>, String> {
    let until = Instant::now() + CODES;
    loop {
        let started = Instant::now();
        let paired = one_code(adb, show.clone(), cancel);
        // One that ended early failed for another reason: a new one would too.
        let ran_out = paired.as_ref().is_err_and(|e| e == EXPIRED) && started.elapsed() >= CODE;
        if !ran_out || Instant::now() > until { return paired; }
    }
}

/// `adb pair --qr`: adb makes the one-time secret, finds the phone and pairs.
fn one_code(adb: &Adb, show: impl FnOnce(image::RgbaImage) + Send + 'static, cancel: &Cancel) -> Result<Option<String>, String> {
    let mut child = adb.command().args(["pair", "--qr"]).spawn().map_err(|e| e.to_string())?;
    let out = child.stdout.take().ok_or("adb has no output")?;
    let reader = std::thread::spawn(move || {
        let (mut rows, mut show, mut text) = (vec![], Some(show), String::new());
        for line in BufReader::new(std::io::Read::take(out, 65536)).lines().map_while(Result::ok) {
            match qr_row(&line) {
                Some(row) => rows.push(row),
                None => {
                    if let Some(picture) = qr_picture(&rows) && let Some(show) = show.take() { show(picture); }
                    text.push_str(&line);
                }
            }
        }
        text
    });
    let until = Instant::now() + CODE;
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(_) => return paired(&reader.join().unwrap_or_default()).ok_or_else(|| EXPIRED.into()),
            None if cancel.cancelled() || Instant::now() > until => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if cancel.cancelled() { adb::STOPPED } else { EXPIRED }.into());
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// One printed line of adb's code as two rows of modules, true where it is light. adb colours
/// each line with escape codes.
fn qr_row(line: &str) -> Option<[Vec<bool>; 2]> {
    let mut text = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('\u{1b}') {
        text.push_str(before);
        rest = after.split_once('m')?.1;
    }
    text.push_str(rest);
    if text.chars().count() < 21 { return None; }
    let halves = text.chars().map(|c| match c { '█' => Some((true, true)), '▀' => Some((true, false)), '▄' => Some((false, true)), ' ' => Some((false, false)), _ => None }).collect::<Option<Vec<_>>>()?;
    Some([halves.iter().map(|h| h.0).collect(), halves.iter().map(|h| h.1).collect()])
}

/// The code as dark modules on white, with the white border it came with.
fn qr_picture(rows: &[[Vec<bool>; 2]]) -> Option<image::RgbaImage> {
    const MODULE: usize = 6;
    let modules: Vec<&Vec<bool>> = rows.iter().flatten().collect();
    // Each line holds two rows, and the last half row is padding.
    let side = modules.first()?.len();
    if modules.len() < side || modules.iter().any(|r| r.len() != side) { return None; }
    Some(image::RgbaImage::from_fn((side * MODULE) as u32, (side * MODULE) as u32, |x, y| {
        let light = modules[y as usize / MODULE][x as usize / MODULE];
        image::Rgba(if light { [255; 4] } else { [0, 0, 0, 255] })
    }))
}

// ---- One phone ----

/// How the picture is made. Read when mirroring starts.
#[derive(Clone, Debug, PartialEq)]
pub struct Mirror { pub max_size: u32, pub max_fps: u32, pub mbps: u32, pub rotation: Rotation, pub keep_awake: bool, pub screen_off: bool, pub show_touches: bool }

impl Mirror {
    pub fn of(p: &Person) -> Self {
        Self {
            max_size: p.simulator_android_max_size, max_fps: p.simulator_android_max_fps, mbps: p.simulator_android_mbps, rotation: p.simulator_android_rotation,
            keep_awake: p.simulator_android_keep_awake, screen_off: p.simulator_android_screen_off, show_touches: p.simulator_android_show_touches,
        }
    }
}

/// A connected phone. Clones share one `cancel`, which Kill and closing the pane pull.
#[derive(Clone)]
pub struct Session {
    pub adb: Adb,
    pub scrcpy: Scrcpy,
    pub phone: Phone,
    pub mirror: Mirror,
    /// "Android 16".
    pub release: String,
    /// The display's longer side in pixels, and its pixels per point.
    pub long_side: f32,
    pub density: f32,
    pub cancel: Cancel,
}

impl std::ops::Deref for Session {
    type Target = Phone;
    fn deref(&self) -> &Phone { &self.phone }
}

impl Session {
    /// Finds `serial` among the connected phones, reconnecting it over Wi-Fi if it is near.
    pub fn open(p: &Person, serial: &str) -> Result<Self, String> {
        let tools = Tools::find(p);
        let (adb, scrcpy) = (tools.adb?, tools.scrcpy?);
        let cancel = Cancel::default();
        let phone = match phones(&adb, &cancel)?.into_iter().find(|p| p.serial == serial) {
            Some(phone) => phone,
            None => reconnect(&adb, serial, &cancel).map_err(|_| "This phone is not connected. Plug it in, or turn on Wireless debugging near this computer.".to_owned())?,
        };
        if phone.link == Link::Wifi && !p.simulator_android_wireless { return Err("Wi-Fi phones are turned off in Settings > Simulator".into()); }
        match phone.state {
            State::Ready => {}
            State::Unauthorized => return Err("Unlock the phone and tap Allow to trust this computer.".into()),
            State::Offline => return Err("The phone is connected but not answering. Unplug it and plug it in again.".into()),
            State::Forbidden => return Err("This computer may not open the phone over USB: add adb's udev rules.".into()),
            State::Unencrypted => return Err(UNENCRYPTED.into()),
        }
        let facts = adb.shell(phone.transport, "getprop ro.build.version.release; wm size; wm density", QUICK, &cancel)?;
        let (release, long_side, density) = metrics(&facts).ok_or("The phone did not say how big its screen is")?;
        Ok(Self { adb, scrcpy, phone, mirror: Mirror::of(p), release: format!("Android {release}"), long_side, density, cancel })
    }

    /// Video pixels per point, for a frame whose longer side is `side`.
    pub fn scale(&self, side: f32) -> f32 { side / self.long_side * self.density }

    fn shell(&self, script: &str, timeout: Duration) -> Result<String, String> { self.adb.shell(self.transport, script, timeout, &self.cancel) }

    /// What is on the screen, top to bottom, in points.
    pub fn elements(&self) -> Result<Vec<Element>, String> {
        let file = "/data/local/tmp/canopy-ui.xml";
        let xml = self.shell(&format!("uiautomator dump {file} >/dev/null && cat {file}; rm -f {file}"), Duration::from_secs(20))?;
        elements(&xml, self.density)
    }

    /// Runs an operation that needs no live screen, and returns what to tell the agent.
    pub fn run(&self, op: &Operation) -> Result<String, String> {
        op.validate()?;
        match op {
            Operation::Apps {} => {
                let list = self.shell("pm list packages -3", QUICK)?;
                let mut apps: Vec<_> = list.lines().filter_map(|l| l.strip_prefix("package:")).collect();
                apps.sort_unstable();
                Ok(apps.join("\n"))
            }
            Operation::Logs { app } => {
                let pid = self.shell(&format!("pidof -s {app} || true"), QUICK)?;
                let pid: u32 = pid.trim().parse().map_err(|_| format!("{app} is not running: launch it first"))?;
                self.shell(&format!("logcat -d -v time -t 300 --pid={pid}"), QUICK)
            }
            Operation::Open { url } => {
                let url = crate::sim::Url::parse(url)?;
                let url = url.as_str();
                if url.contains(['\'', '\\']) || url.chars().any(|c| c.is_control() || c.is_whitespace()) { return Err("write spaces and quotes in the address as %20 and %27".into()); }
                let local = local_port(url);
                if let Some(port) = local { self.adb.reverse(self.transport, port, &self.cancel)?; }
                let said = self.shell(&format!("am start -a android.intent.action.VIEW -d '{url}'"), QUICK)?;
                if said.contains("Error") { return Err("nothing on the phone opens that address".into()); }
                Ok(match local { Some(port) => format!("opened {url} (the phone reaches this computer's port {port})"), None => format!("opened {url}") })
            }
            Operation::Launch { app } => {
                let said = self.shell(&format!("monkey -p {app} -c android.intent.category.LAUNCHER 1 2>&1"), QUICK);
                if said.is_err() || said.is_ok_and(|s| s.contains("aborted")) { return Err(format!("{app} is not installed or has nothing to launch")); }
                Ok(format!("launched {app}"))
            }
            Operation::Stop { app } => self.shell(&format!("am force-stop {app}"), QUICK).map(|_| format!("stopped {app}")),
            Operation::Clear { app } => self.success(self.shell(&format!("pm clear {app}"), QUICK)?, format!("cleared {app}'s data")),
            Operation::Uninstall { app } => self.success(self.shell(&format!("pm uninstall {app}"), Duration::from_secs(60))?, format!("uninstalled {app}")),
            Operation::Install { path } => {
                if path.extension().is_none_or(|e| e != "apk") || !path.is_file() { return Err(format!("{} is not an .apk file", path.display())); }
                adb::run(self.adb.command().args(["-t", &self.transport.to_string(), "install", "-r"]).arg(path), Duration::from_secs(170), &self.cancel)
                    .map(|_| format!("installed {}", path.display()))
            }
            Operation::See {} | Operation::Tap { .. } | Operation::Swipe { .. } | Operation::Type { .. } | Operation::Press { .. } => Err("this needs the live screen".into()),
        }
    }

    fn success(&self, said: String, done: String) -> Result<String, String> {
        if said.contains("Success") { Ok(done) } else { Err(format!("the phone refused: {}", said.trim())) }
    }

    /// Cuts the phone off. Everything of Canopy's ends first, whatever the phone then says.
    pub fn kill(&self, how: Kill) -> Result<(), String> {
        self.cancel.cancel();
        // The cancelled token refuses requests; these last ones need their own.
        let last = Cancel::default();
        if how == Kill::Phone {
            // This connection's own switch goes last: the phone drops the connection as it obeys.
            let [first, last_one] = match self.link { Link::Usb => ["adb_wifi_enabled", "adb_enabled"], Link::Wifi => ["adb_enabled", "adb_wifi_enabled"] };
            let _ = self.adb.shell(self.transport, &format!("settings put global {first} 0; settings put global {last_one} 0"), Duration::from_secs(4), &last);
        }
        // Only a phone that leaves by itself has turned debugging off, so look before disconnecting it.
        let gone = || phones(&self.adb, &last).is_ok_and(|list| !list.iter().any(|p| p.serial == self.serial && p.state == State::Ready));
        let left = how == Kill::Phone && (0..10).any(|_| gone() || { std::thread::sleep(Duration::from_millis(300)); false });
        if self.link == Link::Wifi { let _ = disconnect(&self.adb, &self.address); }
        if left || how == Kill::Connection { return Ok(()); }
        Err("The phone kept debugging on, so other programs can still reach it. Unplug it, or turn off USB or wireless debugging on the phone.".into())
    }
}

/// The version, the longer side in pixels and the pixels per point. An override wins.
fn metrics(facts: &str) -> Option<(String, f32, f32)> {
    let last = |name: &str| facts.lines().filter(|l| l.contains(name)).filter_map(|l| l.rsplit(": ").next()).next_back().map(str::trim);
    let (w, h) = last("size:")?.split_once('x')?;
    let density = last("density:")?.parse::<f32>().ok()?;
    let long = w.parse::<f32>().ok()?.max(h.parse().ok()?);
    let release = facts.lines().next()?.trim();
    (long > 0. && density > 0.).then(|| (release.to_owned(), long, density / 160.))
}

/// The port of an address that means this computer.
fn local_port(url: &str) -> Option<u16> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let (host, port) = host.split_once(':').map_or((host, None), |(h, p)| (h, p.parse().ok()));
    matches!(host, "localhost" | "127.0.0.1").then(|| port.unwrap_or(if scheme == "https" { 443 } else { 80 }))
}

/// Something on the screen an agent can name or tap, by its middle in points.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Element { pub kind: String, pub text: String, pub id: String, pub x: f32, pub y: f32, pub notes: Vec<&'static str> }

impl std::fmt::Display for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:.0},{:.0} {}", self.x, self.y, self.kind)?;
        if !self.text.is_empty() { write!(f, " {:?}", self.text)?; }
        if !self.id.is_empty() { write!(f, " #{}", self.id)?; }
        if !self.notes.is_empty() { write!(f, " ({})", self.notes.join(", "))?; }
        Ok(())
    }
}

fn elements(xml: &str, density: f32) -> Result<Vec<Element>, String> {
    let start = xml.find("<?xml").ok_or("the phone could not read its screen: it may be animating or protected. Use the screenshot")?;
    let end = xml.rfind("</hierarchy>").ok_or("the phone sent half a screen")? + "</hierarchy>".len();
    let options = roxmltree::ParsingOptions { nodes_limit: 20_000, ..Default::default() };
    let tree = roxmltree::Document::parse_with_options(&xml[start..end], options).map_err(|e| format!("the phone's screen could not be read: {e}"))?;
    let mut found: Vec<Element> = tree.descendants().filter(|n| n.has_tag_name("node")).filter_map(|n| {
        let get = |name| n.attribute(name).unwrap_or_default();
        let on = |name| n.attribute(name) == Some("true");
        let password = on("password");
        let text = [get("text"), get("content-desc")].into_iter().map(str::trim).find(|s| !s.is_empty()).unwrap_or_default();
        let id = get("resource-id").rsplit('/').next().unwrap_or_default();
        if text.is_empty() && !password && !on("clickable") { return None; }
        let [x1, y1, x2, y2] = bounds(get("bounds"))?;
        if x2 <= x1 || y2 <= y1 { return None; }
        let notes = [("tappable", on("clickable")), ("password, hidden", password), ("focused", on("focused")), ("checked", on("checked")), ("disabled", !on("enabled"))];
        Some(Element {
            kind: get("class").rsplit('.').next().unwrap_or_default().to_owned(),
            text: if password { String::new() } else { text.chars().take(200).collect() },
            id: id.to_owned(), x: (x1 + x2) / 2. / density, y: (y1 + y2) / 2. / density,
            notes: notes.into_iter().filter(|n| n.1).map(|n| n.0).collect(),
        })
    }).collect();
    found.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    Ok(found)
}

/// "[0,100][1080,200]"
fn bounds(text: &str) -> Option<[f32; 4]> {
    let numbers: Vec<f32> = text.split(['[', ']', ',']).filter(|s| !s.is_empty()).map(|s| s.parse().ok()).collect::<Option<_>>()?;
    numbers.try_into().ok()
}

/// The one element `spot` names. An exact match wins over a partial one, and two equally good
/// ones are the agent's to choose between.
pub fn locate(spot: &Spot, elements: impl FnOnce() -> Result<Vec<Element>, String>) -> Result<[f64; 2], String> {
    let wanted = match spot { Spot::At { x, y } => return Ok([*x, *y]), Spot::Text { text } => text.trim().to_lowercase() };
    let all = elements()?;
    let exact: Vec<_> = all.iter().filter(|e| e.text.to_lowercase() == wanted || e.id.to_lowercase() == wanted.trim_start_matches('#')).collect();
    let found = if exact.is_empty() { all.iter().filter(|e| e.text.to_lowercase().contains(&wanted)).collect() } else { exact };
    // A label inside its button sits at the same place: that is one target.
    let same = |e: &&Element| (e.x - found[0].x).abs() < 8. && (e.y - found[0].y).abs() < 8.;
    match found.as_slice() {
        [] => Err(format!("nothing on the screen says {wanted:?}: see what is there with canopy device see")),
        found if found.iter().all(same) => Ok([found[0].x.into(), found[0].y.into()]),
        found => Err(format!("{} things say {wanted:?}; tap one by its point:\n{}", found.len(), found.iter().take(8).map(|e| e.to_string()).collect::<Vec<_>>().join("\n"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_phone_has_one_serial_over_usb_and_wifi() {
        let list = "List\nemulator-5554 device transport_id:4\nR5CT device usb:1 model:Pixel_8 transport_id:7\nadb-R5CT-a1b2c3._adb-tls-connect._tcp device model:Pixel_8 transport_id:9\nabc unauthorized transport_id:8\nxyz no permissions (udev)\nnew device\n";
        let phones = parse(list);
        assert_eq!(phones.iter().map(|p| (p.serial.as_str(), p.link, p.state)).collect::<Vec<_>>(),
            [("R5CT", Link::Usb, State::Ready), ("R5CT", Link::Wifi, State::Ready), ("abc", Link::Usb, State::Unauthorized), ("xyz", Link::Usb, State::Forbidden)]);
        assert_eq!((phones[0].name.as_str(), phones[0].transport), ("Pixel 8", 7));
        let near = nearby("adb-R5-CT-a1\t_adb-tls-connect._tcp\t192.168.1.4:3000\nadb-Z-b\t_adb-tls-pairing._tcp.\t192.168.1.5:3001\nold\t_adb._tcp\t192.168.1.6:5555\n");
        assert_eq!(near.iter().map(|n| (n.serial().unwrap(), n.pairing)).collect::<Vec<_>>(), [("R5-CT", false), ("Z", true)]);
    }

    #[test]
    fn only_the_tls_port_counts_as_encrypted() {
        assert!(encrypted("192.168.1.4:37123", "37123"));
        for (address, port) in [("192.168.1.4:5555", "37123"), ("192.168.1.4:5555", ""), ("192.168.1.4:0", "0")] { assert!(!encrypted(address, port), "{address} {port}"); }
        for address in ["8.8.8.8:5555", "localhost:1", "192.168.1.4:0", "192.168.1.4", "192.168.1.4:5;id"] { assert!(private(address).is_err(), "{address}"); }
        assert!(pair(&Adb { path: "/none".into() }, "192.168.1.4:3000", "12345x", &Cancel::default()).is_err());
        assert_eq!(paired("Successfully paired to 192.168.1.4:3 [guid=adb-R5CT-x9]"), Some(Some("R5CT".into())));
        assert_eq!(paired("Failed: Wrong password or connection was dropped."), None);
    }

    #[test]
    fn versions_are_plain_numbers() {
        assert_eq!(version("scrcpy 5.2 <https://github.com/Genymobile/scrcpy>\n"), Some(("5.2".into(), 5)));
        assert_eq!(version("scrcpy 5.2;id"), None);
    }

    #[test]
    fn adb_qr_lines_become_a_picture() {
        // adb 37.0.3 colours every line; the code is 21 modules or more.
        let line = |s: &str| format!("\u{1b}[97;40m{s}\u{1b}[0m");
        let full = "█".repeat(24);
        let mixed = format!("████▀▄ {}", "█".repeat(17));
        let mut rows: Vec<_> = (0..12).map(|_| qr_row(&line(&full)).unwrap()).collect();
        rows[2] = qr_row(&line(&mixed)).unwrap();
        let picture = qr_picture(&rows).unwrap();
        let at = |x: u32, y: u32| picture.get_pixel(x * 6 + 1, y * 6 + 1).0[0];
        assert_eq!((picture.width(), at(0, 0)), (24 * 6, 255));
        assert_eq!([at(4, 4), at(4, 5), at(5, 4), at(5, 5), at(6, 4)], [255, 0, 0, 255, 0]);
        assert!(qr_row("Waiting for device to scan QR code...").is_none() && qr_row("").is_none());
    }

    const SCREEN: &str = r#"<?xml version='1.0'?><hierarchy rotation="0">
        <node class="android.widget.FrameLayout" bounds="[0,0][1080,2400]" enabled="true">
          <node class="android.widget.Button" text="Sign in" resource-id="com.a:id/go" clickable="true" enabled="true" bounds="[300,600][780,720]"/>
          <node class="android.widget.EditText" text="hunter2" password="true" clickable="true" enabled="true" bounds="[0,300][1080,400]"/>
          <node class="android.widget.TextView" text="Sign in with email" enabled="true" bounds="[0,900][1080,960]"/>
          <node class="android.view.View" bounds="[0,0][10,10]" enabled="true"/>
        </node></hierarchy>"#;

    #[test]
    fn the_screen_reads_in_points_without_passwords() {
        let found = elements(SCREEN, 3.).unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(found[1].to_string(), "180,220 Button \"Sign in\" #go (tappable)");
        assert!(!serde_json::to_string(&found).unwrap().contains("hunter2"));
        assert!(elements("ERROR: could not get idle state.", 3.).unwrap_err().contains("screenshot"));
    }

    #[test]
    fn a_tap_by_text_needs_one_target() {
        let tap = |text: &str| locate(&Spot::Text { text: text.into() }, || elements(SCREEN, 3.));
        assert_eq!(tap("sign in").unwrap(), [180., 220.], "an exact match wins");
        assert!(tap("sign").unwrap_err().starts_with("2 things say"));
        assert!(tap("Log out").unwrap_err().contains("nothing on the screen"));
        assert_eq!(locate(&Spot::At { x: 1., y: 2. }, || Err("not read".into())).unwrap(), [1., 2.]);
    }

    #[test]
    fn screen_facts_use_the_override() {
        let (release, long, density) = metrics("16\nPhysical size: 1080x2400\nOverride size: 720x1600\nPhysical density: 480\nOverride density: 320\n").unwrap();
        assert_eq!((release.as_str(), long, density), ("16", 1600., 2.));
        assert!(metrics("16\nerror").is_none());
        assert_eq!([local_port("http://localhost:3000/a"), local_port("http://127.0.0.1"), local_port("https://example.com:3000")], [Some(3000), Some(80), None]);
    }
}
