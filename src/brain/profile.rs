//! `[brains.<name>]` profiles in config.toml. `[brain]` (active, fallback, switch) is flat and
//! lives in `settings::SPECS`; the profile tables are a map, so they have their own reader here,
//! checked when config.toml is read so a mistake is a toast that names the profile.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::programs::{self, ProgramKey};
use crate::settings::Person;

/// The wire format of an `api` profile. Never configured: it follows from the URL
/// ([`ApiProfile::wire`]), so one field takes Anthropic, OpenAI and a local server alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiWire {
    /// OpenAI-compatible chat completions (OpenAI, Ollama, LM Studio, llama.cpp, vLLM, OpenRouter).
    Openai,
    /// Anthropic Messages.
    Anthropic,
}

/// The keychain name of the one OpenAI key that chat and dictation share. A brain name holds no
/// `:`, so the two never collide.
pub const OPENAI_KEY: &str = "provider:openai";
/// The brain that is there without a table: OpenAI's own API, with a model picked in the chat.
pub const OPENAI: &str = "openai";

/// The context windows a profile may state: below the first the prompt alone does not fit.
const WINDOWS: std::ops::RangeInclusive<u64> = 1_000..=10_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliProfile {
    pub program: ProgramKey,
    /// Empty: the CLI's default.
    pub model: String,
    /// Empty: the CLI's default.
    pub effort: String,
}

/// One model endpoint: `[brains.<name>] kind = "api"`, `base_url`, `model`. The key, when the
/// endpoint wants one, lives in the system keychain under the profile's name (src/secret.rs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiProfile {
    pub base_url: String,
    pub model: String,
    /// The model's context window in tokens, when the person wrote it.
    pub context_window: Option<u64>,
}

impl ApiProfile {
    /// The host of `base_url`, lowercase, without port or credentials.
    pub(crate) fn host(&self) -> String {
        let rest = self.base_url.split_once("://").map_or(self.base_url.as_str(), |(_, r)| r);
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = authority.rsplit('@').next().unwrap_or_default();
        let host = match host.strip_prefix('[') { Some(v6) => v6.split(']').next().unwrap_or_default(), None => host.split(':').next().unwrap_or_default() };
        host.to_ascii_lowercase()
    }

    /// Anthropic's own host speaks Messages; every other URL speaks OpenAI chat completions.
    pub fn wire(&self) -> ApiWire {
        let host = self.host();
        if host == "anthropic.com" || host.ends_with(".anthropic.com") { ApiWire::Anthropic } else { ApiWire::Openai }
    }

    /// Whether it is OpenAI's own API over TLS, the only place [`OPENAI_KEY`] may go.
    pub fn is_openai(&self) -> bool { self.base_url.starts_with("https://") && self.host() == "api.openai.com" }

    /// The key saved for this brain, named `name`: its own, else the shared one of its provider.
    pub fn key(&self, name: &str, get: impl Fn(&str) -> Result<Option<String>, String>) -> Result<Option<String>, String> {
        match get(name)? {
            None if self.is_openai() => get(OPENAI_KEY),
            own => Ok(own),
        }
    }

    /// The path after the host, without a trailing slash.
    fn path(&self) -> &str {
        let rest = self.base_url.split_once("://").map_or(self.base_url.as_str(), |(_, r)| r);
        let from = rest.find('/').map_or("", |i| &rest[i..]);
        from.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/')
    }

    /// The endpoint a request goes to. A base without a path gets `/v1`; one with a path (an
    /// Ollama `/v1`, an OpenRouter `/api/v1`) is taken as the API root.
    pub fn url(&self) -> String {
        self.endpoint(match self.wire() { ApiWire::Anthropic => "messages", ApiWire::Openai => "chat/completions" })
    }

    /// The endpoint that lists the models. Anthropic pages its list, so ask for all of it.
    pub fn models_url(&self) -> String {
        let url = self.endpoint("models");
        match self.wire() { ApiWire::Anthropic => format!("{url}?limit=1000"), ApiWire::Openai => url }
    }

    fn endpoint(&self, tail: &str) -> String {
        let root = self.base_url.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
        let versioned = match self.wire() {
            ApiWire::Anthropic => self.path().ends_with("/v1"),
            ApiWire::Openai => !self.path().is_empty(),
        };
        if versioned { format!("{root}/{tail}") } else { format!("{root}/v1/{tail}") }
    }

    /// Whether the endpoint is on this machine, where no key is needed.
    pub fn is_local(&self) -> bool {
        let host = self.host();
        host == "localhost" || host.ends_with(".localhost") || host == "::1" || host == "0.0.0.0" || host.starts_with("127.")
    }

    /// The model's context window in tokens: `context_window`, else one assumed size per wire,
    /// because /v1/chat/completions does not report it and local models differ.
    pub fn window(&self) -> u64 {
        self.context_window.unwrap_or(match self.wire() { ApiWire::Anthropic => 200_000, ApiWire::Openai => 128_000 })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Profile {
    Cli(CliProfile),
    Api(ApiProfile),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    #[default]
    Cli,
    Api,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    kind: Kind,
    program: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    base_url: Option<String>,
    context_window: Option<u64>,
}

/// Every `[brains.<name>]` table, validated.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profiles(BTreeMap<String, Profile>);

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn profile(name: &str, raw: Raw) -> Result<Profile, String> {
    let at = |problem: &str| format!("config.toml: brains.{name}: {problem}");
    match raw.kind {
        Kind::Cli => {
            if raw.base_url.is_some() || raw.context_window.is_some() { return Err(at("base_url and context_window belong to kind = \"api\"")); }
            Ok(Profile::Cli(CliProfile {
                program: ProgramKey(raw.program.filter(|p| !p.is_empty()).unwrap_or_else(|| name.to_owned())),
                model: raw.model.unwrap_or_default(),
                effort: raw.effort.unwrap_or_default(),
            }))
        }
        Kind::Api => {
            if raw.program.is_some() || raw.effort.is_some() {
                return Err(at("program and effort belong to kind = \"cli\""));
            }
            let base_url = raw.base_url.filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                .ok_or_else(|| at("base_url must be an http:// or https:// URL"))?;
            let model = raw.model.filter(|m| !m.is_empty()).ok_or_else(|| at("model is required"))?;
            if raw.context_window.is_some_and(|w| !WINDOWS.contains(&w)) {
                return Err(at(&format!("context_window is a number of tokens from {} to {}", WINDOWS.start(), WINDOWS.end())));
            }
            Ok(Profile::Api(ApiProfile { base_url, model, context_window: raw.context_window }))
        }
    }
}

impl Profiles {
    /// The `[brains]` tables of a parsed config.toml. Err: what is wrong, with the profile's name.
    pub fn from_root(root: &Value) -> Result<Self, String> {
        let Some(brains) = root.get("brains") else { return Ok(Self::default()) };
        let tables = brains.as_object().ok_or("config.toml: `brains` must hold [brains.<name>] tables")?;
        let mut map = BTreeMap::new();
        for (name, table) in tables {
            if !valid_name(name) {
                return Err(format!("config.toml: brains.{name}: a profile name uses letters, digits, - and _"));
            }
            let raw: Raw = serde_json::from_value(table.clone())
                .map_err(|e| format!("config.toml: brains.{name}: {e}"))?;
            map.insert(name.clone(), profile(name, raw)?);
        }
        Ok(Self(map))
    }

    /// The `[brains]` tables of config.toml on disk. No file: no profiles.
    pub fn load() -> Result<Self, String> {
        let Ok(text) = std::fs::read_to_string(crate::config::path()) else { return Ok(Self::default()) };
        Self::from_root(&crate::config::parse(&text)?)
    }

    /// The named profile: its table, else OpenAI's API for [`OPENAI`], else the agent of that name
    /// run with its defaults.
    pub fn get(&self, name: &str) -> Profile {
        self.0.get(name).cloned().unwrap_or_else(|| if name == OPENAI {
            Profile::Api(ApiProfile { base_url: "https://api.openai.com/v1".into(), model: String::new(), context_window: None })
        } else {
            Profile::Cli(CliProfile { program: ProgramKey(name.to_owned()), model: String::new(), effort: String::new() })
        })
    }

    /// [`OPENAI`], unless a table already names OpenAI's API or takes the name.
    pub fn built_in(&self) -> Option<&'static str> {
        let taken = self.0.contains_key(OPENAI) || self.0.values().any(|p| matches!(p, Profile::Api(api) if api.is_openai()));
        (!taken).then_some(OPENAI)
    }

    /// Names with a table of their own, in order.
    pub fn defined(&self) -> impl Iterator<Item = &str> { self.0.keys().map(String::as_str) }

    /// `[brain]` against the profiles: valid names, and no name listed twice in the fallback list.
    pub fn check(&self, person: &Person) -> Result<(), String> {
        let fallback = &person.brain_fallback;
        for (i, name) in fallback.iter().enumerate() {
            if !valid_name(name) { return Err(format!("config.toml: brain.fallback: `{name}` is not a profile name")); }
            if fallback[..i].contains(name) { return Err(format!("config.toml: brain.fallback: `{name}` is listed twice")); }
        }
        if !valid_name(&person.brain_active) {
            return Err(format!("config.toml: brain.active: `{}` is not a profile name", person.brain_active));
        }
        Ok(())
    }

    /// Problems that need the programs.json table: a profile whose program cannot run headless,
    /// or an effort its agent does not list. Warnings for the settings toast, not load errors,
    /// because programs.json loads separately and a person's own entry may add the agent.
    pub fn program_problems(&self, person: &Person) -> Vec<String> {
        let mut names: Vec<&String> = std::iter::once(&person.brain_active).chain(&person.brain_fallback).collect();
        let defined: Vec<&String> = self.0.keys().filter(|k| !names.contains(k)).collect();
        names.extend(defined);
        let mut problems = vec![];
        for name in names {
            let Profile::Cli(cli) = self.get(name) else { continue };
            let Some(headless) = programs::headless(&cli.program) else {
                problems.push(format!("brains.{name}: `{}` has no headless support in programs.json", cli.program.0));
                continue;
            };
            if !cli.effort.is_empty() && !headless.efforts.is_empty() && !headless.efforts.contains(&cli.effort) {
                problems.push(format!("brains.{name}: effort `{}` is not one of {}", cli.effort, headless.efforts.join(", ")));
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profiles(text: &str) -> Result<Profiles, String> {
        Profiles::from_root(&crate::config::parse(text).unwrap())
    }

    #[test]
    fn no_tables_means_every_agent_is_a_default_profile() {
        let none = profiles("").unwrap();
        assert_eq!(none.defined().count(), 0);
        assert_eq!(none.get("codex"), Profile::Cli(CliProfile { program: ProgramKey("codex".into()), model: String::new(), effort: String::new() }));
    }

    #[test]
    fn cli_and_api_profiles_parse() {
        let text = "[brains.fast]\nprogram = \"claude\"\nmodel = \"sonnet\"\neffort = \"low\"\n\
                    [brains.claude]\n\
                    [brains.qwen]\nkind = \"api\"\nbase_url = \"http://localhost:11434/v1\"\nmodel = \"qwen3-coder:30b\"\n";
        let all = profiles(text).unwrap();
        assert_eq!(all.defined().collect::<Vec<_>>(), ["claude", "fast", "qwen"]);
        assert_eq!(all.get("fast"), Profile::Cli(CliProfile { program: ProgramKey("claude".into()), model: "sonnet".into(), effort: "low".into() }));
        assert_eq!(all.get("claude"), Profile::Cli(CliProfile { program: ProgramKey("claude".into()), model: String::new(), effort: String::new() }));
        assert_eq!(all.get("qwen"), Profile::Api(ApiProfile { base_url: "http://localhost:11434/v1".into(), model: "qwen3-coder:30b".into(), context_window: None }));
    }

    #[test]
    fn mistakes_name_the_profile() {
        for (text, needle) in [
            ("[brains.x]\nmodle = \"a\"\n", "brains.x: unknown field `modle`"),
            ("[brains.x]\nkind = \"web\"\n", "brains.x"),
            ("[brains.x]\nbase_url = \"http://h\"\n", "brains.x: base_url and context_window belong"),
            ("[brains.x]\ncontext_window = 8192\n", "base_url and context_window belong"),
            ("[brains.x]\nkind = \"api\"\nbase_url = \"http://h\"\nmodel = \"m\"\ncontext_window = 8\n", "brains.x: context_window is a number of tokens"),
            ("[brains.x]\nkind = \"api\"\nbase_url = \"http://h\"\nmodel = \"m\"\ncontext_window = \"8k\"\n", "brains.x: invalid type"),
            ("[brains.x]\nkind = \"api\"\nkey_env = \"K\"\n", "unknown field `key_env`"),
            ("[brains.x]\nkind = \"api\"\nprogram = \"claude\"\n", "brains.x: program and effort belong"),
            ("[brains.x]\nkind = \"api\"\nmodel = \"m\"\n", "base_url must be"),
            ("[brains.x]\nkind = \"api\"\nbase_url = \"http://h\"\n", "model is required"),
            ("[brains.\"a b\"]\n", "letters, digits"),
            ("brains = 3\n", "`brains` must hold"),
        ] {
            let err = profiles(text).unwrap_err();
            assert!(err.starts_with("config.toml: ") && err.contains(needle), "{text:?} -> {err}");
        }
    }

    #[test]
    fn the_shared_openai_key_goes_only_to_openai() {
        let kept = |name: &str| Ok((name == OPENAI_KEY).then(|| "sk".to_owned()));
        assert_eq!(api("https://api.openai.com/v1").key("gpt", kept), Ok(Some("sk".into())));
        for url in ["http://api.openai.com/v1", "https://api.openai.com.evil.test/v1", "https://api.openai.com@evil.test/v1", "https://openrouter.ai/api/v1", "http://localhost:1/v1"] {
            assert_eq!(api(url).key("openai", kept), Ok(None), "{url}");
        }
        // A brain's own key wins.
        assert_eq!(api("https://api.openai.com/v1").key("gpt", |name| Ok(Some(name.to_owned()))), Ok(Some("gpt".into())));
    }

    #[test]
    fn openai_is_there_without_a_table_until_one_names_it() {
        assert_eq!(profiles("").unwrap().built_in(), Some(OPENAI));
        assert!(matches!(profiles("").unwrap().get(OPENAI), Profile::Api(api) if api.is_openai()));
        let own = profiles("[brains.gpt]\nkind = \"api\"\nbase_url = \"https://api.openai.com/v1\"\nmodel = \"m\"\n").unwrap();
        assert_eq!(own.built_in(), None);
        let other = profiles("[brains.openai]\nkind = \"api\"\nbase_url = \"http://localhost:1/v1\"\nmodel = \"m\"\n").unwrap();
        assert_eq!(other.built_in(), None);
        assert!(matches!(other.get(OPENAI), Profile::Api(api) if !api.is_openai()), "the user's table wins");
    }

    fn api(url: &str) -> ApiProfile { ApiProfile { base_url: url.into(), model: "m".into(), context_window: None } }

    #[test]
    fn the_wire_and_url_follow_from_the_base_url() {
        for (base, wire, url) in [
            ("https://api.anthropic.com", ApiWire::Anthropic, "https://api.anthropic.com/v1/messages"),
            ("https://api.anthropic.com/", ApiWire::Anthropic, "https://api.anthropic.com/v1/messages"),
            ("https://api.anthropic.com/v1", ApiWire::Anthropic, "https://api.anthropic.com/v1/messages"),
            ("https://API.Anthropic.com:443/v1/", ApiWire::Anthropic, "https://API.Anthropic.com:443/v1/messages"),
            ("https://api.openai.com", ApiWire::Openai, "https://api.openai.com/v1/chat/completions"),
            ("https://api.openai.com/v1", ApiWire::Openai, "https://api.openai.com/v1/chat/completions"),
            ("http://localhost:11434/v1", ApiWire::Openai, "http://localhost:11434/v1/chat/completions"),
            ("http://localhost:11434/v1/", ApiWire::Openai, "http://localhost:11434/v1/chat/completions"),
            ("http://localhost:1234", ApiWire::Openai, "http://localhost:1234/v1/chat/completions"),
            ("http://127.0.0.1:8080/", ApiWire::Openai, "http://127.0.0.1:8080/v1/chat/completions"),
            ("https://openrouter.ai/api/v1", ApiWire::Openai, "https://openrouter.ai/api/v1/chat/completions"),
            // A host that only contains the name is not Anthropic.
            ("https://anthropic.com.example.org/v1", ApiWire::Openai, "https://anthropic.com.example.org/v1/chat/completions"),
            ("http://notanthropic.com", ApiWire::Openai, "http://notanthropic.com/v1/chat/completions"),
        ] {
            let p = api(base);
            assert_eq!((p.wire(), p.url().as_str()), (wire, url), "{base}");
        }
    }

    #[test]
    fn local_endpoints_need_no_key_and_each_wire_has_a_window() {
        for local in ["http://localhost:11434/v1", "http://127.0.0.1:1234", "http://[::1]:8080/v1", "http://user:pw@localhost/v1"] {
            assert!(api(local).is_local(), "{local}");
        }
        for cloud in ["https://api.openai.com", "https://api.anthropic.com", "http://192.168.1.5:8000/v1", "https://localhost.example.com"] {
            assert!(!api(cloud).is_local(), "{cloud}");
        }
        assert_eq!((api("https://api.anthropic.com").window(), api("http://localhost:11434/v1").window()), (200_000, 128_000));
        let small = profiles("[brains.q]\nkind = \"api\"\nbase_url = \"http://localhost:1234\"\nmodel = \"m\"\ncontext_window = 8192\n").unwrap();
        assert!(matches!(small.get("q"), Profile::Api(p) if p.window() == 8192));
    }

    #[test]
    fn the_brain_table_is_checked_against_the_profiles() {
        let mut person = Person::default();
        assert_eq!((person.brain_active.as_str(), person.brain_fallback.as_slice()), ("claude", ["codex".to_owned()].as_slice()));
        assert!(profiles("").unwrap().check(&person).is_ok());
        person.brain_fallback = vec!["codex".into(), "codex".into()];
        assert!(profiles("").unwrap().check(&person).unwrap_err().contains("listed twice"));
    }

    #[test]
    fn programs_without_headless_support_are_reported_once_programs_load() {
        let person = Person { brain_active: "pi".into(), ..Person::default() };
        let all = profiles("[brains.claude]\neffort = \"extreme\"\n").unwrap();
        let problems = all.program_problems(&person);
        assert!(problems.iter().any(|p| p.contains("brains.pi") && p.contains("no headless support")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("brains.claude") && p.contains("effort `extreme`")), "{problems:?}");
        assert!(profiles("").unwrap().program_problems(&Person::default()).is_empty());
    }
}
