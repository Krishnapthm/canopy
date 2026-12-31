//! Verification helpers: the pure parts. `canopy spawn --device` picks a device pane
//! ([`DeviceSpec`]), a helper reports a check with evidence (`canopy verify report`, [`Report`]),
//! a helper that finishes without reporting is flagged ([`Helpers`]), and a new simulator is
//! preceded by a free-memory look ([`free_memory`]). The window glue is in
//! src/window/canvas_view/verify.rs. See docs/site/content/verification.md.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

/// Below this much available memory a new simulator warns first (and an agent's `--device sim`
/// spawn is refused): a booted simulator takes well over a gigabyte with its app.
pub const LOW_MEMORY: u64 = 1536 << 20;

/// The core label naming the device pane a helper was started with.
pub const DEVICE_LABEL: &str = "canopy.device";

/// What `canopy spawn --device` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceSpec {
    /// A simulator pane, on this device when given (a UDID or "booted").
    Sim(Option<String>),
    /// A browser pane, opened on this address when given.
    Browser(Option<String>),
}

impl DeviceSpec {
    /// `sim`, `sim:<udid>`, `browser` or `browser:<url>`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let (kind, rest) = text.split_once(':').map_or((text, None), |(k, r)| (k, Some(r.to_owned()).filter(|r| !r.is_empty())));
        match kind {
            "sim" => Ok(Self::Sim(rest)),
            "browser" => Ok(Self::Browser(rest)),
            _ => Err(format!("--device is sim[:<udid>] or browser[:<url>], not {text:?}")),
        }
    }

    /// The `canvas.pane_new` arguments that open it beside `caller` for the helper named `helper`,
    /// which it is held for. `shared` reuses a wired device nobody holds; otherwise the pane is
    /// a fresh one.
    pub fn pane_args(&self, caller: &str, helper: &str, shared: bool) -> Value {
        let mut a = match self {
            Self::Sim(_) => json!({"kind": "sim"}),
            Self::Browser(_) => json!({"kind": "browser"}),
        };
        match self {
            Self::Sim(Some(udid)) => a["udid"] = json!(udid),
            Self::Browser(Some(url)) => a["url"] = json!(url),
            Self::Sim(None) | Self::Browser(None) => {}
        }
        a["wire"] = json!(caller);
        a["place"] = json!("canvas");
        a["device"] = json!(helper);
        a["reuse"] = json!(shared);
        a
    }
}

/// The line added to a helper's first message.
pub fn device_line(pane: &str) -> String {
    format!("Your device: pane {pane}. Drive it with canopy pane tap|swipe|type|press|open {pane} ...; you hold its lease. Use only Canopy for it, never xcrun simctl. Finish with: canopy verify report --check <name> --pass|--fail --shot <png> --steps \"<repro>\"")
}

/// A helper's first message with its device line added.
pub fn start_message(prompt: Option<&str>, pane: &str) -> String {
    match prompt {
        Some(p) => format!("{p}\n\n{}", device_line(pane)),
        None => device_line(pane),
    }
}

/// A helper's report of one check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub check: String,
    pub pass: bool,
    pub shots: Vec<String>,
    pub steps: Option<String>,
}

impl Report {
    /// From the `verify.report` arguments: a check name, `pass`, absolute paths of screenshots
    /// that exist, and optional steps.
    pub fn parse(a: &Value) -> Result<Self, String> {
        let check = a["check"].as_str().map(str::trim).filter(|c| !c.is_empty()).ok_or("verify.report needs check: a short name for what was checked")?;
        if check.chars().count() > 120 || check.contains('\n') { return Err("check is one line of at most 120 characters".into()); }
        let pass = a["pass"].as_bool().ok_or("verify.report needs pass: true or false")?;
        let mut shots = vec![];
        for shot in a["shots"].as_array().into_iter().flatten() {
            let path = shot.as_str().ok_or("shots are paths")?;
            if !Path::new(path).is_absolute() || !Path::new(path).is_file() { return Err(format!("screenshot {path} is not a file: save one with canopy pane shot <pane> <file.png> first")); }
            shots.push(path.to_owned());
        }
        let steps = a["steps"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        Ok(Self { check: check.to_owned(), pass, shots, steps })
    }
}

/// Helpers started with `--device`, and whether each has reported by the time it finishes.
#[derive(Default)]
pub struct Helpers { seen: HashMap<String, State>, ever: std::collections::HashSet<String> }

#[derive(Default)]
struct State { turn: Turn, reported: bool }

#[derive(Default, PartialEq, Eq)]
enum Turn {
    /// Nothing done yet.
    #[default]
    Starting,
    Working,
    /// The last turn was judged, and no new work has followed.
    Judged,
}

impl Helpers {
    /// Starts watching a helper; false when it was already added once.
    pub fn add(&mut self, terminal: &str) -> bool {
        let new = self.ever.insert(terminal.to_owned());
        if new { self.seen.insert(terminal.to_owned(), State::default()); }
        new
    }

    /// Knows a helper that had already ended when first seen: nothing is left to watch.
    pub fn skip(&mut self, terminal: &str) { self.ever.insert(terminal.to_owned()); }

    /// Whether `add` or `skip` has seen this terminal (a finished helper stays known).
    pub fn knows(&self, terminal: &str) -> bool { self.ever.contains(terminal) }

    pub fn reported(&mut self, terminal: &str) {
        if let Some(s) = self.seen.get_mut(terminal) { s.reported = true; }
    }

    /// One look at a helper. `word` is its status ("working", "blocked", "idle", "done") or None
    /// once its terminal ended. True once, when it finished without a report. A helper that has
    /// not worked yet is just starting, so idle then is not finished. A finished turn is judged
    /// once: ending the terminal afterwards, with no new work, adds nothing.
    pub fn observe(&mut self, terminal: &str, word: Option<&str>) -> bool {
        let Some(s) = self.seen.get_mut(terminal) else { return false };
        match word {
            Some("working" | "blocked") => { s.turn = Turn::Working; false }
            Some(_) if s.turn != Turn::Working => false,
            // A later turn of the same terminal starts over.
            Some(_) => !std::mem::replace(s, State { turn: Turn::Judged, reported: false }).reported,
            None => {
                let flagged = s.turn != Turn::Judged && !s.reported;
                self.seen.remove(terminal);
                flagged
            }
        }
    }

    pub fn terminals(&self) -> Vec<String> { self.seen.keys().cloned().collect() }
}

/// Available memory in bytes, or None where it cannot be read.
pub fn free_memory() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: host_statistics64 fills the zeroed vm_statistics64 it is given, `count` in units of integer_t.
        let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
        let mut count = libc::HOST_VM_INFO64_COUNT;
        #[allow(deprecated)]
        let host = unsafe { libc::mach_host_self() };
        let status = unsafe { libc::host_statistics64(host, libc::HOST_VM_INFO64, (&mut stats as *mut libc::vm_statistics64).cast(), &mut count) };
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        // Free and inactive pages are what a new process can take without paging others out.
        (status == 0 && page > 0).then(|| (u64::from(stats.free_count) + u64::from(stats.inactive_count)) * page as u64)
    }
    #[cfg(target_os = "linux")]
    { meminfo_available(&std::fs::read_to_string("/proc/meminfo").ok()?) }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    None
}

/// `MemAvailable` of a /proc/meminfo, in bytes.
#[cfg(any(target_os = "linux", test))]
fn meminfo_available(text: &str) -> Option<u64> {
    text.lines().find_map(|l| l.strip_prefix("MemAvailable:")?.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()).map(|kb| kb * 1024)
}

// shortcut: memory is looked at once before a simulator boots, not watched. The event-driven
// signals (macOS DISPATCH_SOURCE_TYPE_MEMORYPRESSURE, a Linux PSI trigger polled for POLLPRI)
// need dispatch bindings this crate does not depend on directly; add them when a warning while
// idle matters more than a new dependency.

const USAGE: &str = "usage: canopy verify report --check <name> --pass|--fail [--shot <file.png>]... [--steps \"<how to reproduce>\"]";

/// The `verify.report` arguments for `canopy verify report ...`.
pub fn report_request(args: &[String]) -> Result<Value, String> {
    let [verb, rest @ ..] = args else { return Err(USAGE.into()) };
    if verb != "report" { return Err(USAGE.into()); }
    let (mut check, mut pass, mut steps, mut shots) = (None, None, None, vec![]);
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--check" => check = Some(value()?),
            "--steps" => steps = Some(value()?),
            "--shot" => {
                let path = std::path::absolute(value()?).map_err(|e| format!("cannot resolve the screenshot path: {e}"))?;
                shots.push(path.to_string_lossy().into_owned());
            }
            "--pass" | "--fail" if pass.is_some() => return Err("give --pass or --fail, once".into()),
            "--pass" => pass = Some(true),
            "--fail" => pass = Some(false),
            other => return Err(format!("unexpected {other}\n{USAGE}")),
        }
    }
    let (Some(check), Some(pass)) = (check, pass) else { return Err(USAGE.into()) };
    Ok(json!({"check": check, "pass": pass, "shots": shots, "steps": steps}))
}

/// `canopy verify ...` from a shell; the exit code: 2 for usage or no window, 1 when refused.
pub fn cli(args: &[String]) -> i32 {
    let fail = |message: &str, code| { eprintln!("canopy verify: {message}"); code };
    let a = match report_request(args) { Ok(a) => a, Err(e) => return fail(&e, 2) };
    let reply = match crate::control::call(&json!({"do": "verify.report", "args": a})) { Ok(r) => r, Err(e) => return fail(&e, 2) };
    if let Some(e) = reply["error"].as_str() { return fail(e, 1); }
    if let Some(asked) = reply["asked"].as_str() {
        println!("{asked}");
        return 0;
    }
    println!("reported {} ({})", a["check"].as_str().unwrap_or_default(), if a["pass"] == true { "pass" } else { "fail" });
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_specs_parse_and_ask_for_a_fresh_or_shared_pane() {
        assert_eq!(DeviceSpec::parse("sim").unwrap(), DeviceSpec::Sim(None));
        assert_eq!(DeviceSpec::parse("sim:ABC-1").unwrap(), DeviceSpec::Sim(Some("ABC-1".into())));
        assert_eq!(DeviceSpec::parse("browser:http://localhost:3000/a").unwrap(), DeviceSpec::Browser(Some("http://localhost:3000/a".into())));
        assert_eq!(DeviceSpec::parse("browser:").unwrap(), DeviceSpec::Browser(None));
        assert!(DeviceSpec::parse("phone").unwrap_err().contains("sim[:<udid>]"));
        let fresh = DeviceSpec::Sim(Some("booted".into())).pane_args("t1", "check", false);
        assert_eq!(fresh, json!({"kind":"sim","udid":"booted","wire":"t1","place":"canvas","device":"check","reuse":false}));
        assert_eq!(DeviceSpec::Browser(None).pane_args("t1", "check", true)["reuse"], true);
        assert!(start_message(Some("check login"), "p4").starts_with("check login\n\nYour device: pane p4."));
        assert!(start_message(None, "p4").contains("you hold its lease") && start_message(None, "p4").contains("never xcrun simctl"));
    }

    #[test]
    fn a_report_needs_a_name_a_verdict_and_real_screenshots() {
        let shot = std::env::temp_dir().join(format!("canopy-verify-{}.png", std::process::id()));
        std::fs::write(&shot, b"x").unwrap();
        let shot = shot.to_string_lossy().into_owned();
        let ok = Report::parse(&json!({"check":" login ","pass":false,"shots":[shot],"steps":"open, tap"})).unwrap();
        assert_eq!((ok.check.as_str(), ok.pass, ok.shots.len(), ok.steps.as_deref()), ("login", false, 1, Some("open, tap")));
        assert!(Report::parse(&json!({"pass":true})).is_err());
        assert!(Report::parse(&json!({"check":"a"})).unwrap_err().contains("pass"));
        assert!(Report::parse(&json!({"check":"a\nb","pass":true})).is_err());
        assert!(Report::parse(&json!({"check":"a","pass":true,"shots":["rel.png"]})).unwrap_err().contains("not a file"));
        std::fs::remove_file(&shot).unwrap();
    }

    #[test]
    fn the_report_flags_parse_into_arguments() {
        let words = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let a = report_request(&words("report --check login --fail --steps x")).unwrap();
        assert_eq!((a["check"].as_str(), a["pass"].as_bool(), a["steps"].as_str()), (Some("login"), Some(false), Some("x")));
        assert!(report_request(&words("report --check login")).is_err());
        assert!(report_request(&words("report --check a --pass --fail")).is_err());
        assert!(report_request(&words("done")).is_err());
    }

    #[test]
    fn a_helper_that_finishes_without_a_report_is_flagged_once() {
        let mut h = Helpers::default();
        assert!(h.add("t5") && !h.add("t5"));
        assert!(!h.observe("t5", Some("idle")), "idle before any work is just starting");
        assert!(!h.observe("t5", Some("working")));
        assert!(h.observe("t5", Some("done")));
        assert!(!h.observe("t5", Some("idle")), "judged once");
        // Reported before finishing: not flagged. Exiting without work or report counts as finished.
        h.add("t6");
        h.observe("t6", Some("working"));
        h.reported("t6");
        assert!(!h.observe("t6", Some("done")));
        assert!(!h.observe("t6", None), "closing a helper that reported does not flag it");
        h.add("t8");
        h.observe("t8", Some("working"));
        assert!(h.observe("t8", Some("done")));
        assert!(!h.observe("t8", None), "one flag for one turn");
        h.add("t7");
        assert!(h.observe("t7", None));
        assert!(!h.observe("t9", None), "not a device helper");
    }

    #[test]
    fn meminfo_gives_available_bytes() {
        assert_eq!(meminfo_available("MemTotal: 100 kB\nMemAvailable:    2048 kB\n"), Some(2048 * 1024));
        assert_eq!(meminfo_available("MemTotal: 100 kB\n"), None);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn free_memory_reads_this_machine() {
        assert!(free_memory().is_some_and(|b| b > 1 << 20));
    }
}
