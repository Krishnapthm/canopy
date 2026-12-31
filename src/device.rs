//! What a Simulator pane shows and what an agent may do with it. Pure rules, shared by iOS
//! simulators and Android phones: the pane UI is src/window/canvas_view/sim.rs, the Android side
//! src/android/, the `canopy device` command src/device_cli.rs. See docs/site/content/simulator.md.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The device a pane's saved id names. Android ids carry a prefix; every other id is a
/// simulator's udid, as canvases saved before Android have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id<'a> {
    /// Nothing picked yet: the pane lists devices.
    Unset,
    Ios(&'a str),
    /// A phone by its hardware serial, the same over USB and Wi-Fi.
    Android(&'a str),
}

const ANDROID: &str = "android:";

impl<'a> Id<'a> {
    pub fn parse(saved: &'a str) -> Self {
        match saved.strip_prefix(ANDROID) {
            Some("") => Id::Unset,
            Some(serial) => Id::Android(serial),
            None if saved.is_empty() => Id::Unset,
            None => Id::Ios(saved),
        }
    }
    pub fn android(serial: &str) -> String { format!("{ANDROID}{serial}") }
    pub fn platform(self) -> Option<Platform> {
        match self { Id::Unset => None, Id::Ios(_) => Some(Platform::Ios), Id::Android(_) => Some(Platform::Android) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform { Ios, Android }

/// Whether agents may act on a pane's device. The user is never limited by it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Control {
    /// Agents see the device and change nothing.
    #[default]
    Look,
    /// Agents may use every enabled tool.
    Act,
    /// The user cut the device off. Only the user brings it back.
    Killed,
}

/// Where the switch starts (`simulator.ios.agents`, `simulator.android.agents`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Start { Look, Act }

impl From<Start> for Control {
    fn from(start: Start) -> Self { match start { Start::Look => Control::Look, Start::Act => Control::Act } }
}

/// How far Kill goes on a phone (`simulator.android.kill`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kill {
    /// Cut Canopy off and turn debugging off on the phone, which stops every other adb user too.
    Phone,
    /// Cut only Canopy's connection.
    Connection,
}

/// Whether the picture follows the phone as it turns (`simulator.android.rotation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rotation { Follow, Locked }

/// A tool that acts, which settings can turn off one by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool { Tap, Swipe, Type, Press, Open, Launch, Stop, Install }

/// Tools that cannot be undone. Off unless config.toml names them, and never shown in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risky { Uninstall, Clear }

pub const TOOLS: [Tool; 8] = [Tool::Tap, Tool::Swipe, Tool::Type, Tool::Press, Tool::Open, Tool::Launch, Tool::Stop, Tool::Install];

/// What an operation needs before it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need { Look, Act(Tool), Risk(Risky) }

/// Where to tap: a point on the screen, or something on it by its text.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Spot { At { x: f64, y: f64 }, Text { text: String } }

/// One thing an agent asks of a device. Coordinates are device points from the top left.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase", tag = "action", deny_unknown_fields)]
pub enum Operation {
    See {},
    Apps {},
    Logs { app: String },
    Tap { at: Spot },
    Swipe { x1: f64, y1: f64, x2: f64, y2: f64, #[serde(default = "swipe_ms")] ms: u64 },
    Type { text: String },
    Press { button: String },
    Open { url: String },
    Launch { app: String },
    Stop { app: String },
    Install { path: PathBuf },
    Uninstall { app: String },
    Clear { app: String },
}

fn swipe_ms() -> u64 { 300 }

/// Characters one `type` call takes.
const MAX_TEXT: usize = 500;

impl Operation {
    pub fn need(&self) -> Need {
        match self {
            Self::See {} | Self::Apps {} | Self::Logs { .. } => Need::Look,
            Self::Tap { .. } => Need::Act(Tool::Tap),
            Self::Swipe { .. } => Need::Act(Tool::Swipe),
            Self::Type { .. } => Need::Act(Tool::Type),
            Self::Press { .. } => Need::Act(Tool::Press),
            Self::Open { .. } => Need::Act(Tool::Open),
            Self::Launch { .. } => Need::Act(Tool::Launch),
            Self::Stop { .. } => Need::Act(Tool::Stop),
            Self::Install { .. } => Need::Act(Tool::Install),
            Self::Uninstall { .. } => Need::Risk(Risky::Uninstall),
            Self::Clear { .. } => Need::Risk(Risky::Clear),
        }
    }

    /// Checks what reaches a shell or the screen. No raw shell, intent or flag gets past here.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Logs { app } | Self::Launch { app } | Self::Stop { app } | Self::Uninstall { app } | Self::Clear { app } => {
                let part = |s: &str| s.starts_with(|c: char| c.is_ascii_alphanumeric()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
                if app.len() > 255 || !app.contains('.') || !app.split('.').all(part) {
                    return Err(format!("{app:?} is not an app id such as com.example.app"));
                }
            }
            Self::Install { path } => {
                if !path.is_absolute() || path.to_str().is_none_or(|s| s.chars().any(char::is_control)) {
                    return Err("give the app's absolute path".into());
                }
            }
            Self::Type { text } if text.is_empty() => return Err("type needs text".into()),
            Self::Type { text } if text.chars().count() > MAX_TEXT => return Err(format!("type at most {MAX_TEXT} characters at once")),
            Self::Swipe { ms, .. } if !(50..=5000).contains(ms) => return Err("a swipe takes 50 to 5000 ms".into()),
            Self::Tap { at: Spot::Text { text } } if text.trim().is_empty() => return Err("tap needs a point or the text to tap".into()),
            Self::See {} | Self::Apps {} | Self::Tap { .. } | Self::Swipe { .. } | Self::Type { .. } | Self::Press { .. } | Self::Open { .. } => {}
        }
        Ok(())
    }
}

/// What the settings allow on one platform.
#[derive(Clone, Copy, Debug)]
pub struct Allowed<'a> { pub tools: &'a [Tool], pub risky: &'a [Risky] }

/// Whether an agent may do something that needs `need` on `pane` now, or what to do instead.
pub fn check(pane: &str, control: Control, need: Need, allowed: Allowed) -> Result<(), String> {
    match (control, need) {
        (Control::Killed, _) => return Err(format!("the user cut off {pane}. Stop using this device; only the user can unlock it, in the pane")),
        // Whether a risky tool exists is said first: turning the switch on would not help.
        (_, Need::Risk(tool)) if !allowed.risky.contains(&tool) => return Err(format!("{} is off. Only the user can turn it on, in config.toml (simulator.risky_tools)", name(&tool))),
        (_, Need::Act(tool)) if !allowed.tools.contains(&tool) => return Err(format!("the user turned the {} tool off in Settings > Simulator", name(&tool))),
        (Control::Look, Need::Act(_) | Need::Risk(_)) => return Err(format!("acting is off for {pane}: you may look, not touch. Ask the user to switch {pane} to Act in its header, then try again")),
        (Control::Look | Control::Act, Need::Look) | (Control::Act, Need::Act(_) | Need::Risk(_)) => {}
    }
    Ok(())
}

/// A unit variant's config name.
pub fn name(value: &impl Serialize) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// Paces agents' actions on one device and holds them back while the user touches it.
#[derive(Debug, Default)]
pub struct Pace { next: Option<Instant> }

/// How long after the user's last touch agents wait.
const USER_FIRST: Duration = Duration::from_secs(2);

impl Pace {
    /// How long from `now` until an action may run.
    pub fn wait(&self, now: Instant) -> Duration { self.next.map_or(Duration::ZERO, |next| next.saturating_duration_since(now)) }
    pub fn acted(&mut self, now: Instant, per_second: u32) { self.hold(now + Duration::from_secs(1) / per_second.max(1)); }
    pub fn user_touched(&mut self, now: Instant) { self.hold(now + USER_FIRST); }
    fn hold(&mut self, until: Instant) { self.next = Some(self.next.map_or(until, |next| next.max(until))); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ALL: Allowed = Allowed { tools: &TOOLS, risky: &[] };

    #[test]
    fn saved_ids_name_their_platform() {
        assert_eq!(Id::parse(""), Id::Unset);
        assert_eq!(Id::parse("DF89B1A5-6B1A-4A2E-9C60-1B7C2E2B9F11"), Id::Ios("DF89B1A5-6B1A-4A2E-9C60-1B7C2E2B9F11"));
        assert_eq!(Id::parse(&Id::android("R5CT 1")), Id::Android("R5CT 1"));
        assert_eq!(Id::parse("android:"), Id::Unset);
    }

    #[test]
    fn look_never_acts_and_killed_never_looks() {
        for tool in TOOLS {
            assert!(check("p3", Control::Look, Need::Act(tool), ALL).unwrap_err().contains("Ask the user to switch p3 to Act"));
            assert!(check("p3", Control::Act, Need::Act(tool), ALL).is_ok());
            assert!(check("p3", Control::Killed, Need::Act(tool), ALL).is_err());
        }
        assert!(check("p3", Control::Look, Need::Look, ALL).is_ok());
        assert!(check("p3", Control::Killed, Need::Look, ALL).unwrap_err().contains("only the user can unlock"));
    }

    #[test]
    fn risky_and_disabled_tools_are_refused_even_in_act() {
        for risk in [Risky::Uninstall, Risky::Clear] {
            assert!(check("p3", Control::Act, Need::Risk(risk), ALL).unwrap_err().contains("config.toml"));
            assert!(check("p3", Control::Act, Need::Risk(risk), Allowed { risky: &[risk], ..ALL }).is_ok());
            assert!(check("p3", Control::Look, Need::Risk(risk), Allowed { risky: &[risk], ..ALL }).is_err());
        }
        assert!(check("p3", Control::Act, Need::Act(Tool::Type), Allowed { tools: &[Tool::Tap], risky: &[] }).unwrap_err().contains("Settings"));
    }

    #[test]
    fn operations_refuse_what_could_reach_a_shell() {
        let parse = |v| serde_json::from_value::<Operation>(v);
        assert_eq!(parse(json!({"action":"tap","at":{"text":"Sign in"}})).unwrap(), Operation::Tap { at: Spot::Text { text: "Sign in".into() } });
        assert!(parse(json!({"action":"shell","text":"id"})).is_err());
        assert!(parse(json!({"action":"launch","app":"com.a.b","flags":"-n"})).is_err());
        for app in ["com.a;id", "$(id).a", "com", "com..a", "-n.a", "com.a b"] { assert!(Operation::Launch { app: app.into() }.validate().is_err(), "{app}"); }
        assert!(Operation::Launch { app: "com.example.my_app".into() }.validate().is_ok());
        assert!(Operation::Install { path: "app.apk".into() }.validate().is_err());
        assert!(Operation::Type { text: "x".repeat(MAX_TEXT + 1) }.validate().is_err());
    }

    #[test]
    fn agents_are_paced_and_give_way_to_the_user() {
        let now = Instant::now();
        let mut pace = Pace::default();
        assert_eq!(pace.wait(now), Duration::ZERO);
        pace.acted(now, 5);
        assert_eq!(pace.wait(now), Duration::from_millis(200));
        pace.user_touched(now);
        pace.acted(now, 5);
        assert_eq!(pace.wait(now), USER_FIRST, "an action does not shorten the user's turn");
        assert_eq!(pace.wait(now + USER_FIRST), Duration::ZERO);
    }
}
