//! Dictation: speech to text into a Canopy text field, never spoken replies.
//!
//! [`Plan`] is where the audio goes, from `[voice]` and the API brains. [`session`] records and
//! streams it, one file per provider protocol, and [`Reducer`] turns what comes back into edits of
//! the field. [`Dictation`] attaches all of it to one textarea; the chat and the comment box share it.
//!
//! Audio goes only to the planned server, only while a session runs, and is never written to disk or
//! logged. A key is in the system keychain under the server it was saved for ([`account`]), so it is
//! sent nowhere else.

mod capture;
mod dictation;
mod elevenlabs;
mod openai;
mod reducer;
mod session;

pub use dictation::{Active, Dictation, DictationEvent, State};
pub use reducer::Reducer;

use reqwest::Url;

use crate::brain::profile::{Profile, Profiles};
use crate::settings::{Person, VoiceProvider};

/// Samples per second of the mono 16-bit audio every provider is sent.
pub const RATE: u32 = 24_000;

const OPENAI_LIVE: &str = "wss://api.openai.com/v1/realtime?intent=transcription";
const ELEVENLABS_LIVE: &str = "wss://api.elevenlabs.io/v1/speech-to-text/realtime";

/// What a provider said about one segment of speech.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Words {
    /// More text after what it said before.
    Append(String),
    /// All of it again, so far.
    Replace(String),
    /// Its last word on the segment.
    Final(String),
}

/// One message of a live connection, as either protocol reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wire {
    /// About the segment with this id.
    Words(String, Words),
    /// The audio up to the commit is the segment with this id.
    Committed(String),
    /// The commit had no speech to add.
    Nothing,
    Problem(Problem),
    Ignore,
}

/// Why dictation cannot start or stopped. Each becomes a toast that says the fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No provider with a key: the setup form opens instead of a toast.
    NotSetUp,
    MicDenied,
    MicMissing(String),
    /// Only zeros arrive, which is how macOS refuses a microphone.
    MicSilent,
    BadKey,
    Network(String),
    Dropped,
    RateLimit,
    Config(String),
    Provider(String),
}

impl Problem {
    pub fn toast(&self) -> (&'static str, String) {
        match self {
            Problem::NotSetUp => ("Voice mode is not set up", "Press the microphone button to choose a provider and add its key.".into()),
            Problem::MicDenied => ("Microphone not allowed", "Allow Canopy (or the terminal that started it) to use the microphone in your system's privacy settings, then try again.".into()),
            Problem::MicMissing(why) => ("The microphone did not open", format!("Connect one or pick an input in your system's sound settings, then try again. ({why})")),
            Problem::MicSilent => ("The microphone is silent", "Allow it in your system's privacy settings (System Settings, Privacy & Security, Microphone on macOS), or check that it is not muted.".into()),
            Problem::BadKey => ("The voice key was refused", "Open voice setup and paste a current key for this provider.".into()),
            Problem::Network(why) => ("Cannot reach the speech provider", format!("Check your connection and voice.base_url, then try again. ({why})")),
            Problem::Dropped => ("Dictation disconnected", "The words already in the box are kept. Press the microphone to go on.".into()),
            Problem::RateLimit => ("Speech provider limit reached", "Wait a moment, or check your plan and billing with the provider.".into()),
            Problem::Config(why) => ("Voice is not set up right", why.clone()),
            Problem::Provider(why) => ("The speech provider reported a problem", format!("Try again, or check voice.model. ({why})")),
        }
    }

    /// Whether the setup form is where this is fixed.
    pub fn fixed_in_setup(&self) -> bool { matches!(self, Problem::NotSetUp | Problem::BadKey | Problem::Config(_)) }
}

/// A provider's or library's text for a toast: one short line without the key.
fn safe(text: &str, key: Option<&str>) -> String {
    let text = match key { Some(key) if !key.is_empty() => text.replace(key, "[key]"), _ => text.to_owned() };
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(160).collect()
}

/// A `voice.base_url` as a URL. Plain http would send the key and the audio in the clear, so it is
/// for this machine only.
pub fn server(base_url: &str) -> Result<Url, String> {
    let url = Url::parse(base_url.trim()).map_err(|_| "voice.base_url must be a URL such as https://host/v1".to_owned())?;
    let host = url.host_str().ok_or("voice.base_url has no host")?;
    let local = host == "localhost" || host.ends_with(".localhost")
        || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
    if !url.username().is_empty() || url.password().is_some() { return Err("voice.base_url must not hold a user name or password".into()); }
    match url.scheme() {
        "https" => Ok(url),
        "http" if local => Ok(url),
        "http" => Err("voice.base_url may use http only for this machine (localhost): use https".into()),
        _ => Err("voice.base_url must start with http:// or https://".into()),
    }
}

/// The keychain name of the key for the server at `url`. Brain profile names cannot hold `:`, so
/// they never collide, and a changed server finds no key.
pub fn account(url: &Url) -> String {
    let port = url.port().map_or_else(String::new, |p| format!(":{p}"));
    format!("voice:{}{port}", url.host_str().unwrap_or_default())
}

/// Where one dictation goes and as what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub provider: VoiceProvider,
    /// The WebSocket of live transcription, before the provider's own query.
    pub live: Url,
    /// Where phrases are posted when a compatible server has no live transcription.
    pub file: Option<Url>,
    pub model: String,
    pub file_model: String,
    pub language: String,
    /// Keychain names that may hold the key, the one the setup form writes first.
    pub accounts: Vec<String>,
    needs_key: bool,
}

impl Plan {
    pub fn new(person: &Person, profiles: &Profiles) -> Result<Plan, Problem> {
        let provider = person.voice_provider.unwrap_or(VoiceProvider::Openai);
        let url = |text: &str| Url::parse(text).map_err(|e| Problem::Config(e.to_string()));
        let or = |default: &str| if person.voice_model.is_empty() { default.to_owned() } else { person.voice_model.clone() };
        let (live, file, accounts, needs_key, model, file_model) = match provider {
            VoiceProvider::Openai => {
                let live = url(OPENAI_LIVE)?;
                let mut accounts = vec![account(&live)];
                // An OpenAI API brain's key was saved for this same host.
                accounts.extend(profiles.defined().filter(|name| matches!(profiles.get(name), Profile::Api(api)
                    if api.host() == "api.openai.com" && api.base_url.starts_with("https://"))).map(str::to_owned));
                (live, None, accounts, true, or("gpt-live-transcribe"), String::new())
            }
            VoiceProvider::Elevenlabs => {
                let live = url(ELEVENLABS_LIVE)?;
                let accounts = vec![account(&live)];
                (live, None, accounts, true, or("scribe_v2_realtime"), String::new())
            }
            VoiceProvider::Compatible => {
                let mut root = server(&person.voice_base_url).map_err(Problem::Config)?;
                let accounts = vec![account(&root)];
                root.set_query(None);
                root.set_fragment(None);
                let path = match root.path().trim_end_matches('/') { "" => "/v1", p => p }.to_owned();
                let (mut live, mut file) = (root.clone(), root);
                let scheme = if live.scheme() == "http" { "ws" } else { "wss" };
                live.set_scheme(scheme).map_err(|()| Problem::Config("voice.base_url cannot be used".into()))?;
                live.set_path(&format!("{path}/realtime"));
                live.set_query(Some("intent=transcription"));
                file.set_path(&format!("{path}/audio/transcriptions"));
                (live, Some(file), accounts, false, or("gpt-live-transcribe"), or("gpt-transcribe"))
            }
        };
        Ok(Plan { provider, live, file, model, file_model, language: person.voice_language.clone(), accounts, needs_key })
    }

    /// The key to send, read with `get` (the keychain).
    pub fn key(&self, get: impl Fn(&str) -> Result<Option<String>, String>) -> Result<Option<String>, Problem> {
        for name in &self.accounts {
            match get(name) {
                Ok(Some(key)) => return Ok(Some(key)),
                Ok(None) => {}
                // A local server needs no key, also where there is no keychain.
                Err(e) if self.needs_key => return Err(Problem::Config(e)),
                Err(_) => {}
            }
        }
        if self.needs_key { Err(Problem::NotSetUp) } else { Ok(None) }
    }
}

/// Names the speech model should know, cleaned to what the providers accept: one line, none of
/// `<>{}[]\`, at most 50 characters and 5 words, 100 of them (ElevenLabs bills more above 100).
pub fn keywords(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for name in names {
        let clean: String = name.chars().filter(|c| !"<>{}[]\\".contains(*c)).map(|c| if c.is_control() { ' ' } else { c }).collect();
        let short: String = clean.split_whitespace().take(5).collect::<Vec<_>>().join(" ").chars().take(50).collect();
        let short = short.trim().to_owned();
        if !short.is_empty() && !out.contains(&short) { out.push(short); }
        if out.len() == 100 { break; }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn person(provider: Option<VoiceProvider>, base_url: &str) -> Person {
        Person { voice_provider: provider, voice_base_url: base_url.into(), ..Person::default() }
    }

    fn brains(base_url: &str) -> Profiles {
        Profiles::from_root(&json!({"brains": {"gpt": {"kind": "api", "base_url": base_url, "model": "m"}}})).unwrap()
    }

    #[test]
    fn an_openai_brain_key_is_used_only_for_openai_itself() {
        let kept = |name: &str| Ok((name == "gpt").then(|| "sk-brain".to_owned()));
        for url in ["https://api.openai.com/v1", "https://API.openai.com"] {
            assert_eq!(Plan::new(&person(None, ""), &brains(url)).unwrap().key(kept), Ok(Some("sk-brain".into())), "{url}");
        }
        for url in ["https://api.openai.com.evil.test/v1", "https://api.openai.com@evil.test/v1", "http://api.openai.com/v1", "https://openrouter.ai/api/v1"] {
            assert_eq!(Plan::new(&person(None, ""), &brains(url)).unwrap().key(kept), Err(Problem::NotSetUp), "{url}");
        }
        // It never goes to another provider.
        let eleven = Plan::new(&person(Some(VoiceProvider::Elevenlabs), ""), &brains("https://api.openai.com/v1")).unwrap();
        assert_eq!((eleven.accounts.clone(), eleven.key(kept)), (vec!["voice:api.elevenlabs.io".to_owned()], Err(Problem::NotSetUp)));
        let other = Plan::new(&person(Some(VoiceProvider::Compatible), "https://example.test/v1"), &brains("https://api.openai.com/v1")).unwrap();
        assert_eq!((other.accounts.clone(), other.key(kept)), (vec!["voice:example.test".to_owned()], Ok(None)));
    }

    #[test]
    fn plain_http_is_for_this_machine_only() {
        for good in ["http://localhost:8000/v1", "http://127.0.0.1:1234", "http://[::1]:80/v1", "https://speech.example.test"] {
            assert!(server(good).is_ok(), "{good}");
        }
        for bad in ["http://example.test/v1", "http://localhost.example.test", "http://localhost@example.test", "https://me:pw@example.test", "ftp://localhost", "localhost:8000"] {
            assert!(server(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_compatible_server_gets_both_endpoints_and_its_own_key_name() {
        let plan = Plan::new(&person(Some(VoiceProvider::Compatible), "http://localhost:8000"), &Profiles::default()).unwrap();
        assert_eq!(plan.live.as_str(), "ws://localhost:8000/v1/realtime?intent=transcription");
        assert_eq!(plan.file.unwrap().as_str(), "http://localhost:8000/v1/audio/transcriptions");
        assert_eq!(plan.accounts, ["voice:localhost:8000"]);
        assert!(matches!(Plan::new(&person(Some(VoiceProvider::Compatible), ""), &Profiles::default()), Err(Problem::Config(_))));
    }

    #[test]
    fn keywords_are_cleaned_and_capped() {
        let names = vec!["a\nb <c>".to_owned(), "a b c".to_owned(), "one two three four five six".to_owned(), "x".repeat(60), " ".to_owned()];
        assert_eq!(keywords(&names), ["a b c".to_owned(), "one two three four five".to_owned(), "x".repeat(50)]);
        assert_eq!(keywords(&(0..200).map(|i| i.to_string()).collect::<Vec<_>>()).len(), 100);
    }
}
