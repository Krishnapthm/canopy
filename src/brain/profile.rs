//! `[brains.<name>]` profiles in config.toml. `[brain]` (active, fallback, switch) is flat and
//! lives in `settings::SPECS`; the profile tables are a map, so they have their own reader here,
//! checked when config.toml is read so a mistake is a toast that names the profile.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::programs::{self, ProgramKey};
use crate::settings::Person;

/// The wire format of an `api` profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApiWire {
    /// OpenAI-compatible chat completions (Ollama, LM Studio, llama.cpp, vLLM, OpenRouter).
    Openai,
    /// Anthropic Messages.
    Anthropic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliProfile {
    pub program: ProgramKey,
    /// Empty: the CLI's default.
    pub model: String,
    /// Empty: the CLI's default.
    pub effort: String,
}

/// Read and checked; no loop runs it yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiProfile {
    pub wire: ApiWire,
    pub base_url: String,
    pub model: String,
    pub context: Option<u32>,
    /// The environment variable that holds the key.
    pub key_env: String,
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
    api: Option<ApiWire>,
    base_url: Option<String>,
    context: Option<u32>,
    key_env: Option<String>,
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
            if raw.api.is_some() || raw.base_url.is_some() || raw.context.is_some() || raw.key_env.is_some() {
                return Err(at("api, base_url, context and key_env belong to kind = \"api\""));
            }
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
            let wire = raw.api.ok_or_else(|| at("api is required: \"openai\" or \"anthropic\""))?;
            let base_url = raw.base_url.filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                .ok_or_else(|| at("base_url must be an http:// or https:// URL"))?;
            let model = raw.model.filter(|m| !m.is_empty()).ok_or_else(|| at("model is required"))?;
            let key_env = raw.key_env.unwrap_or_default();
            let env_name = key_env.bytes().enumerate().all(|(i, c)| c.is_ascii_uppercase() || c == b'_' || (i > 0 && c.is_ascii_digit()));
            if !key_env.is_empty() && (!env_name || key_env.len() > 64) {
                return Err(at("key_env is the NAME of an environment variable such as OPENAI_API_KEY, never the key itself"));
            }
            if raw.context == Some(0) { return Err(at("context must be above 0")); }
            Ok(Profile::Api(ApiProfile { wire, base_url, model, context: raw.context, key_env }))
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

    /// The named profile: its table, else the agent of that name run with its defaults.
    pub fn get(&self, name: &str) -> Profile {
        self.0.get(name).cloned().unwrap_or_else(|| Profile::Cli(CliProfile {
            program: ProgramKey(name.to_owned()), model: String::new(), effort: String::new(),
        }))
    }

    /// Names with a table of their own, in order.
    pub fn defined(&self) -> impl Iterator<Item = &str> { self.0.keys().map(String::as_str) }

    /// `[brain]` against the profiles: the fallback list holds no repeat and not the active one.
    pub fn check(&self, person: &Person) -> Result<(), String> {
        let fallback = &person.brain_fallback;
        for (i, name) in fallback.iter().enumerate() {
            if !valid_name(name) { return Err(format!("config.toml: brain.fallback: `{name}` is not a profile name")); }
            if *name == person.brain_active {
                return Err(format!("config.toml: brain.fallback: `{name}` is the active brain"));
            }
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
                    [brains.qwen]\nkind = \"api\"\napi = \"openai\"\nbase_url = \"http://localhost:11434/v1\"\nmodel = \"qwen3-coder:30b\"\ncontext = 32768\nkey_env = \"OPENAI_API_KEY\"\n";
        let all = profiles(text).unwrap();
        assert_eq!(all.defined().collect::<Vec<_>>(), ["claude", "fast", "qwen"]);
        assert_eq!(all.get("fast"), Profile::Cli(CliProfile { program: ProgramKey("claude".into()), model: "sonnet".into(), effort: "low".into() }));
        assert_eq!(all.get("claude"), Profile::Cli(CliProfile { program: ProgramKey("claude".into()), model: String::new(), effort: String::new() }));
        assert!(matches!(all.get("qwen"), Profile::Api(ApiProfile { wire: ApiWire::Openai, context: Some(32768), .. })));
    }

    #[test]
    fn mistakes_name_the_profile() {
        for (text, needle) in [
            ("[brains.x]\nmodle = \"a\"\n", "brains.x: unknown field `modle`"),
            ("[brains.x]\nkind = \"web\"\n", "brains.x"),
            ("[brains.x]\napi = \"openai\"\n", "brains.x: api, base_url"),
            ("[brains.x]\nkind = \"api\"\nprogram = \"claude\"\n", "brains.x: program and effort belong"),
            ("[brains.x]\nkind = \"api\"\napi = \"openai\"\nmodel = \"m\"\n", "base_url must be"),
            ("[brains.x]\nkind = \"api\"\napi = \"openai\"\nbase_url = \"http://h\"\n", "model is required"),
            ("[brains.x]\nkind = \"api\"\napi = \"openai\"\nbase_url = \"http://h\"\nmodel = \"m\"\nkey_env = \"sk-abc123\"\n", "never the key itself"),
            ("[brains.\"a b\"]\n", "letters, digits"),
            ("brains = 3\n", "`brains` must hold"),
        ] {
            let err = profiles(text).unwrap_err();
            assert!(err.starts_with("config.toml: ") && err.contains(needle), "{text:?} -> {err}");
        }
    }

    #[test]
    fn the_brain_table_is_checked_against_the_profiles() {
        let mut person = Person::default();
        assert_eq!((person.brain_active.as_str(), person.brain_fallback.as_slice()), ("claude", ["codex".to_owned()].as_slice()));
        assert!(profiles("").unwrap().check(&person).is_ok());
        person.brain_fallback = vec!["claude".into()];
        assert!(profiles("").unwrap().check(&person).unwrap_err().contains("is the active brain"));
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
