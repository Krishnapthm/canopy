//! What the chat's model menu offers: one group per brain, with the models it can be picked with.
//! An agent CLI is offered and lists its models when installed. The `auth` command of its
//! programs.json entry only adds a note, as it fails for some setups that work (a custom provider,
//! a key in the environment). An API profile lists models when its endpoint is on this machine or
//! a key for it is in the keychain.
//!
//! [`find`] does the slow part (processes, the keychain, one request) off the UI thread; it gets
//! everything from programs.json in its [`Probe`], because that table is read per thread.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::profile::{ApiProfile, Profile, Profiles};
use super::{ModelInfo, api};
use crate::programs::{self, Headless, Note};

/// Whether a brain can be used as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Ready,
    /// The sign-in check said no. It can be wrong, so the brain can still be picked and its first
    /// turn reports what is wrong.
    SignedOut,
    NeedsKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Cli,
    Api,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// The one picked when the brain is picked without a model.
    pub default: bool,
    /// `brain.models_last` names it: listed below every other model.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub last: bool,
    /// What the menu says beside it, from the agent's programs.json entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<Note>,
    /// The effort the CLI runs it at when none is picked, when it says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelGroup {
    /// The profile name, which `chat.brain` takes.
    pub brain: String,
    pub label: String,
    pub kind: Kind,
    pub icon: Option<String>,
    pub tint: bool,
    pub access: Access,
    pub models: Vec<Model>,
}

/// One brain to look into.
#[derive(Clone, Debug)]
pub enum Probe {
    /// `command` starts the agent, for the install check.
    Cli { command: String, headless: Box<Headless> },
    Api(ApiProfile),
}

/// What a probe found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub access: Access,
    pub models: Vec<ModelInfo>,
}

impl Found {
    fn without_models(access: Access) -> Self { Self { access, models: vec![] } }
}

/// How long a sign-in check may take.
const AUTH_LIMIT: Duration = Duration::from_secs(10);
/// The most models one endpoint adds to the menu.
const MAX_MODELS: usize = 500;

/// Looks into the brain `name`. `list` is `brain.list_models`.
pub fn find(name: &str, probe: &Probe, list: bool, cwd: &Path) -> Found {
    match probe {
        Probe::Cli { headless, .. } => {
            let access = match headless.auth.split_first() {
                None => Access::Ready,
                Some((program, args)) => cli_access(crate::mods::run_blocking(program, args, Some(cwd.to_string_lossy().into_owned()), AUTH_LIMIT)
                    .map(|(code, _, _)| code)),
            };
            let models = super::models(headless, cwd).unwrap_or_else(|e| { tracing::warn!("no model list for {name}: {e}"); vec![] });
            Found { access, models }
        }
        Probe::Api(profile) => {
            let key = if profile.is_local() {
                // A local server needs none, but one that was saved is sent, as for a request.
                profile.key(name, crate::secret::get).unwrap_or_default()
            } else {
                match profile.key(name, crate::secret::get) {
                    Ok(Some(key)) => Some(key),
                    Ok(None) => return Found::without_models(Access::NeedsKey),
                    Err(e) => { tracing::warn!("no API key for {name}: {e}"); return Found::without_models(Access::NeedsKey); }
                }
            };
            api_models(name, profile, list, || api::get_models(profile, key.as_deref()))
        }
    }
}

/// Exit 0 is signed in and any other exit is not confirmed. A check that could not run or was
/// killed says nothing.
fn cli_access(exit: Result<i32, String>) -> Access {
    match exit {
        Ok(1..) => Access::SignedOut,
        Ok(..=0) => Access::Ready,
        Err(e) => { tracing::warn!("sign-in check: {e}"); Access::Ready }
    }
}

/// A Ready API brain's models: the configured one first, then what the endpoint lists.
fn api_models(name: &str, profile: &ApiProfile, list: bool, fetch: impl FnOnce() -> Result<String, String>) -> Found {
    let listed = if list {
        fetch().and_then(|body| parse_models(&body, profile.host() == "api.openai.com"))
            .unwrap_or_else(|e| { tracing::warn!("no model list for {name}: {e}"); vec![] })
    } else { vec![] };
    let info = |id: String, name: String| ModelInfo { id, name, efforts: vec![], default_effort: None, is_default: false, text_only: false };
    let configured = listed.iter().find(|(id, _)| *id == profile.model).map_or_else(|| profile.model.clone(), |(_, name)| name.clone());
    // The built-in brain has no model until one is picked.
    let mut models = if profile.model.is_empty() { vec![] } else { vec![info(profile.model.clone(), configured)] };
    for (id, name) in listed {
        if models.len() >= MAX_MODELS { break; }
        if !models.iter().any(|m| m.id == id) { models.push(info(id, name)); }
    }
    Found { access: Access::Ready, models }
}

/// `{data: [{id, display_name?}]}`, as OpenAI and Anthropic answer, into (id, name). The text is
/// the server's: an id with a control character or too long to be one is dropped.
fn parse_models(body: &str, openai: bool) -> Result<Vec<(String, String)>, String> {
    #[derive(Deserialize)]
    struct Reply { data: Vec<Item> }
    #[derive(Deserialize)]
    struct Item { id: String, display_name: Option<String> }
    let reply: Reply = serde_json::from_str(body).map_err(|e| format!("not a model list: {e}"))?;
    let clean = |s: &str| !s.is_empty() && s.len() <= 200 && !s.chars().any(char::is_control);
    Ok(reply.data.into_iter()
        .filter(|m| clean(&m.id) && (!openai || openai_chat(&m.id)))
        .map(|m| { let name = m.display_name.filter(|n| clean(n)).unwrap_or_else(|| m.id.clone()); (m.id, name) })
        .collect())
}

/// OpenAI lists every model it has; the chat takes only those that chat in text.
fn openai_chat(id: &str) -> bool {
    let chat = id.starts_with("gpt-") || id.starts_with("chatgpt")
        || id.strip_prefix('o').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    chat && !["audio", "realtime", "-live", "image", "tts", "transcribe", "embedding", "moderation", "instruct", "search"].iter().any(|w| id.contains(w))
}

/// Whether OpenAI's model `id` transcribes speech while it is spoken. `gpt-transcribe` and the
/// older ones write nothing before the end of a recording.
pub fn openai_dictates(id: &str) -> bool { id.starts_with("gpt-live-transcribe") || id.starts_with("gpt-realtime-whisper") }

/// The live dictation models that OpenAI lists for `key`. One request.
pub fn openai_live_models(key: &str) -> Result<Vec<String>, String> {
    let Profile::Api(openai) = Profiles::default().get(super::profile::OPENAI) else { return Ok(vec![]) };
    let models = parse_models(&api::get_models(&openai, Some(key))?, false)?;
    Ok(models.into_iter().map(|(id, _)| id).filter(|id| openai_dictates(id)).collect())
}

/// Marks the models that `last` names (`brain.models_last`) and moves them below the others, each
/// part in its own order. The mark lets a list of several groups put them below all of them.
pub fn put_last(models: &mut [Model], last: &[String]) {
    let last: Vec<String> = last.iter().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
    for m in models.iter_mut() { m.last = last.iter().any(|w| holds(&m.id, &m.name, w)); }
    models.sort_by_key(|m| m.last);
}

/// Whether a model's id or name contains `word`, in any case.
fn holds(id: &str, name: &str, word: &str) -> bool {
    format!("{id} {name}").to_lowercase().contains(&word.trim().to_lowercase())
}

/// The group the menu lists for the brain `name`.
pub fn group(name: &str, profiles: &Profiles, found: &Found) -> ModelGroup {
    let (kind, label, icon, tint, configured) = match profiles.get(name) {
        Profile::Cli(cli) => {
            let saved = programs::saved_program(&cli.program);
            (Kind::Cli, crate::chat::brain_label(name, profiles), saved["icon"].as_str().map(str::to_owned), saved["tint"] == true, cli.model)
        }
        Profile::Api(api) => {
            // The two cloud APIs share their maker's mark with its agent CLI.
            let (label, agent) = match api.host().as_str() {
                "api.anthropic.com" => ("Claude API", "claude"),
                "api.openai.com" => ("OpenAI API", "codex"),
                _ => (name, ""),
            };
            let saved = programs::saved_program(&programs::ProgramKey(agent.into()));
            (Kind::Api, label.to_owned(), saved["icon"].as_str().map(str::to_owned), saved["tint"] == true, api.model)
        }
    };
    // An API profile is not an agent, so nothing is said about its models.
    let notes = match profiles.get(name) {
        Profile::Cli(cli) => programs::headless(&cli.program).map(|h| h.model_notes).unwrap_or_default(),
        Profile::Api(_) => Default::default(),
    };
    let models = found.models.iter().map(|m| Model {
        id: m.id.clone(), name: m.name.clone(),
        default: if configured.is_empty() { m.is_default } else { m.id == configured },
        last: false,
        effort: m.default_effort.clone(),
        note: notes.iter().find(|(word, _)| holds(&m.id, &m.name, word)).map(|(_, note)| note.clone()),
    }).collect();
    ModelGroup { brain: name.to_owned(), label, kind, icon, tint, access: found.access, models }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(url: &str, model: &str) -> ApiProfile { ApiProfile { base_url: url.into(), model: model.into(), context_window: None } }
    fn ids(found: &Found) -> Vec<&str> { found.models.iter().map(|m| m.id.as_str()).collect() }

    #[test]
    fn a_sign_in_check_is_ready_unless_it_exits_with_a_failure() {
        assert_eq!(cli_access(Ok(0)), Access::Ready);
        assert_eq!(cli_access(Ok(1)), Access::SignedOut);
        assert_eq!(cli_access(Ok(-1)), Access::Ready, "killed by a signal");
        assert_eq!(cli_access(Err("claude took longer than 10 s".into())), Access::Ready);
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_sign_in_check_still_lists_the_models() {
        let mut headless = programs::headless(&programs::ProgramKey("claude".into())).unwrap();
        headless.auth = vec!["false".into()];
        headless.models = programs::ModelSource::Static { list: vec![serde_json::from_value(serde_json::json!({"id": "m1", "name": "M1"})).unwrap()] };
        let probe = Probe::Cli { command: "claude".into(), headless: Box::new(headless) };
        let found = find("claude", &probe, false, &std::env::temp_dir());
        assert_eq!((found.access, ids(&found)), (Access::SignedOut, vec!["m1"]));
    }

    #[test]
    fn named_models_go_last_and_the_rest_keep_their_order() {
        let order = |last: &[&str]| {
            let mut models: Vec<Model> = [("opus", "Opus 5.6"), ("claude-fable-5-2", "Claude Fable 5.2"), ("sonnet", "Sonnet 5.6")]
                .map(|(id, name)| Model { id: id.into(), name: name.into(), default: false, last: false, note: None, effort: None }).into();
            put_last(&mut models, &last.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
            models.into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        assert_eq!(order(&["Fable"]), ["opus", "sonnet", "claude-fable-5-2"]);
        assert_eq!(order(&[]), ["opus", "claude-fable-5-2", "sonnet"]);
        assert_eq!(order(&[" "]), ["opus", "claude-fable-5-2", "sonnet"]);
    }

    #[test]
    fn notes_come_from_the_agents_entry_and_an_api_has_none() {
        let profiles = Profiles::from_root(&crate::config::parse("[brains.a]\nkind = \"api\"\nbase_url = \"https://api.anthropic.com\"\nmodel = \"m\"\n").unwrap()).unwrap();
        let model = |id: &str| ModelInfo { id: id.into(), name: id.into(), efforts: vec![], default_effort: None, is_default: false, text_only: false };
        let found = Found { access: Access::Ready, models: vec![model("claude-fable-5-2"), model("opus")] };
        let notes = |brain: &str| group(brain, &profiles, &found).models.into_iter().map(|m| m.note.map(|n| n.text)).collect::<Vec<_>>();
        assert_eq!(notes("claude"), [Some("Requires usage credits".to_owned()), None]);
        assert_eq!(notes("a"), [None, None]);
        assert_eq!(notes("codex"), [None, None]);
    }

    #[test]
    fn model_lists_of_both_providers_parse_and_openai_keeps_chat_models() {
        let anthropic = r#"{"data":[{"type":"model","id":"claude-sonnet-4-5","display_name":"Claude Sonnet 4.5"}],"has_more":false}"#;
        assert_eq!(parse_models(anthropic, false).unwrap(), [("claude-sonnet-4-5".to_owned(), "Claude Sonnet 4.5".to_owned())]);
        let openai: Vec<String> = ["gpt-4.1", "o3-mini", "o1", "chatgpt-4o-latest", "gpt-4o-audio-preview", "gpt-4o-realtime-preview", "gpt-image-1",
            "gpt-4o-mini-tts", "gpt-4o-transcribe", "text-embedding-3-small", "omni-moderation-latest", "gpt-3.5-turbo-instruct", "gpt-4o-search-preview", "dall-e-3", "whisper-1", "gpt-live-1.2", "gpt-live-transcribe"]
            .iter().map(|id| format!(r#"{{"id":"{id}","object":"model"}}"#)).collect();
        let body = format!(r#"{{"object":"list","data":[{}]}}"#, openai.join(","));
        let kept: Vec<String> = parse_models(&body, true).unwrap().into_iter().map(|m| m.0).collect();
        assert_eq!(kept, ["gpt-4.1", "o3-mini", "o1", "chatgpt-4o-latest"]);
        assert_eq!(parse_models(&body, false).unwrap().len(), 17, "other endpoints name models as they like");
        assert!(openai_dictates("gpt-live-transcribe") && !openai_dictates("gpt-transcribe") && !openai_dictates("gpt-live-1.2") && !openai_dictates("whisper-1"));
        assert!(parse_models(r#"{"data":[{"id":""},{"id":"a\nb"}]}"#, false).unwrap().is_empty());
        assert!(parse_models("<html>", false).is_err() && parse_models(r#"{"error":"no"}"#, false).is_err());
    }

    #[test]
    fn an_api_brain_lists_its_model_first_and_alone_when_the_list_fails_or_is_off() {
        let p = profile("https://api.openai.com", "gpt-4.1");
        let body = r#"{"data":[{"id":"gpt-5"},{"id":"gpt-4.1"},{"id":"whisper-1"}]}"#;
        let found = api_models("gpt", &p, true, || Ok(body.into()));
        assert_eq!((found.access, ids(&found)), (Access::Ready, vec!["gpt-4.1", "gpt-5"]));
        assert_eq!(ids(&api_models("gpt", &p, true, || Err("offline".into()))), ["gpt-4.1"]);
        assert_eq!(ids(&api_models("gpt", &p, false, || panic!("no request when off"))), ["gpt-4.1"]);
    }

    #[test]
    fn groups_are_labelled_by_agent_and_provider_and_carry_their_access() {
        let text = "[brains.fast]\nprogram = \"claude\"\nmodel = \"sonnet\"\n\
                    [brains.a]\nkind = \"api\"\nbase_url = \"https://api.anthropic.com\"\nmodel = \"m\"\n\
                    [brains.o]\nkind = \"api\"\nbase_url = \"https://api.openai.com/v1\"\nmodel = \"m\"\n\
                    [brains.local]\nkind = \"api\"\nbase_url = \"http://localhost:1234\"\nmodel = \"m\"\n";
        let profiles = Profiles::from_root(&crate::config::parse(text).unwrap()).unwrap();
        let empty = Found::without_models(Access::SignedOut);
        let labels: Vec<String> = ["claude", "codex", "a", "o", "local"].iter().map(|n| group(n, &profiles, &empty).label).collect();
        assert_eq!(labels, ["Claude Code", "Codex", "Claude API", "OpenAI API", "local"]);
        let model = |id: &str| ModelInfo { id: id.into(), name: id.to_uppercase(), efforts: vec![], default_effort: None, is_default: false, text_only: false };
        let found = Found { access: Access::Ready, models: vec![model("opus"), model("sonnet")] };
        assert_eq!(serde_json::to_value(group("fast", &profiles, &found)).unwrap(), serde_json::json!({
            "brain": "fast", "label": "fast", "kind": "cli", "icon": "icons/claude.svg", "tint": false, "access": "ready",
            "models": [{"id": "opus", "name": "OPUS", "default": false}, {"id": "sonnet", "name": "SONNET", "default": true}] }));
        let needs = serde_json::to_value(group("a", &profiles, &Found::without_models(Access::NeedsKey))).unwrap();
        assert_eq!((&needs["access"], &needs["kind"], &needs["models"]), (&serde_json::json!("needs_key"), &serde_json::json!("api"), &serde_json::json!([])));
        assert_eq!(serde_json::to_value(group("codex", &profiles, &empty)).unwrap()["access"], "signed_out");
    }
}
