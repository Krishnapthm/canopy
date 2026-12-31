// Modified for Canopy.
//! What runs in a terminal, as people see it: a name, an icon and a tile.
//! One table for every mod: `defaults/programs.json` (built in), with the
//! person's `programs.json` in the home folder on top (entry by entry). The
//! shipped icons are written to `icons/` in the home folder (the app's;
//! rewritten when they change). Mods read the result as `program` on
//! panes, agents and terminals.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::settings::{HelperMode, Inherit};

const BUILT_IN: &str = include_str!("../defaults/programs.json");
include!(concat!(env!("OUT_DIR"), "/default_icons.rs"));

/// A stable key in programs.json.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct ProgramKey(pub String);

/// The harness's identifier for a saved conversation.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct SessionId(pub String);

impl SessionId {
    /// A session ID must be safe to pass as a single CLI operand.
    pub fn is_operand(&self) -> bool {
        !self.0.is_empty() && !self.0.starts_with('-') && !self.0.chars().any(char::is_control)
    }
}

#[derive(Deserialize, Default)]
struct Table {
    #[serde(default)]
    shells: Vec<String>,
    #[serde(default)]
    interpreters: Vec<String>,
    #[serde(default)]
    programs: BTreeMap<String, Entry>,
    note: Option<String>,
    #[serde(default)]
    mobile: Mobile,
}

/// How to tell that a folder holds a mobile app, so its agents hear about device tools.
#[derive(Default, Deserialize)]
struct Mobile {
    /// File or folder names; `*.ext` matches an ending.
    files: Vec<String>,
    /// Packages package.json depends on.
    packages: Vec<String>,
}

impl Mobile {
    fn found(&self, folder: &std::path::Path) -> bool {
        let named = std::fs::read_dir(folder).is_ok_and(|entries| entries.flatten().any(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            self.files.iter().any(|f| f.strip_prefix('*').map_or(*f == *name, |end| name.ends_with(end)))
        }));
        named || std::fs::read_to_string(folder.join("package.json")).is_ok_and(|text| self.packages.iter().any(|p| text.contains(&format!("\"{p}\":"))))
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UsageFormat {
    ClaudeJsonl,
    CodexRollout,
}

/// How a harness receives Canopy's hooks: the only per-harness code in the integration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookFormat {
    /// Written to the session bundle's `hooks/hooks.json`, loaded through `terminal_env`.
    ClaudePlugin,
    /// One `-c hooks.<Event>=<TOML>` per event on sessions Canopy starts.
    CodexConfig,
}

/// config.toml's `[agents]` choices about putting Canopy into agent sessions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Integration {
    pub off: bool,
    pub off_for: Vec<String>,
    pub bypass_trust: bool,
}

static INTEGRATION: std::sync::RwLock<Integration> = std::sync::RwLock::new(Integration { off: false, off_for: Vec::new(), bypass_trust: false });

/// Called by whoever loaded config.toml: the window on each reload, a CLI before it launches an agent.
pub fn set_integration(integration: Integration) {
    *INTEGRATION.write().unwrap_or_else(|e| e.into_inner()) = integration;
}

fn integration() -> Integration { INTEGRATION.read().unwrap_or_else(|e| e.into_inner()).clone() }

/// For an integrated agent whose sessions report through Canopy's hooks: what the person can do
/// when they did not ("" when the entry has no `hooks_hint`). None for agents without hooks.
pub fn hooks_expected(key: &str) -> Option<String> {
    if !integration().allows(key) { return None; }
    TABLE.with(|t| t.borrow().programs.get(key).filter(|e| e.hooks.is_some()).map(|e| e.hooks_hint.clone().unwrap_or_default()))
}

/// Whether programs.json has this key.
pub fn is_program(key: &str) -> bool { TABLE.with(|t| t.borrow().programs.contains_key(key)) }

impl Integration {
    /// Whether Canopy puts its skill and hooks into this programs.json entry's sessions.
    fn allows(&self, key: &str) -> bool { !self.off && !self.off_for.iter().any(|k| k == key) }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Usage {
    /// Log globs to read limits from; Claude has none, its status line reports them.
    #[serde(default)]
    pub logs: Vec<String>,
    pub format: UsageFormat,
}

fn usage_config<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Usage>, D::Error> {
    let value = Option::<Value>::deserialize(d)?;
    Ok(value.and_then(|value| match serde_json::from_value(value) {
        Ok(usage) => Some(usage),
        Err(error) => {
            // shortcut: Claude and Codex formats only, add Gemini/OpenCode when installed to verify.
            tracing::warn!("Ignoring program usage configuration: {error}");
            None
        }
    }))
}

pub fn usage_programs() -> Vec<(String, String, Usage)> {
    TABLE.with(|table| table.borrow().programs.iter().filter_map(|(key, entry)| {
        let usage = entry.usage.as_ref()?;
        if !usage_cli_installed(entry.run.first()?) { return None; }
        Some((key.clone(), entry.name.clone().unwrap_or_else(|| key.clone()), usage.clone()))
    }).collect())
}

fn usage_cli_installed(command: &str) -> bool {
    use std::path::Path;
    let executable = |path: &Path| {
        path.is_absolute() && path.metadata().is_ok_and(|metadata| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            metadata.is_file()
        })
    };
    let path = Path::new(command);
    if path.is_absolute() { return executable(path); }
    if path.components().count() != 1 { return false; }
    std::env::var_os("PATH").is_some_and(|search| std::env::split_paths(&search).any(|dir| {
        let candidate = dir.join(path);
        executable(&candidate) || (cfg!(windows) && ["exe", "cmd", "bat"].iter()
            .any(|extension| path.extension().is_none() && executable(&candidate.with_extension(extension))))
    }))
}

#[derive(Deserialize, Serialize, Default, Clone)]
struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// A path in the home folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    /// A one-color glyph, drawn in `color` (or the text color); else a picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tint: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    /// Other process names (or agents' 7501 app names) for this entry.
    #[serde(default, rename = "match", skip_serializing_if = "Vec::is_empty")]
    also: Vec<String>,
    /// How to start it, for an agent people can start from a menu (`knownAgents()`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    run: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    resume: Vec<String>,
    #[serde(default, rename = "continue", skip_serializing_if = "Vec::is_empty")]
    continue_session: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    open: Vec<String>,
    /// The agent's global skills folder (`~/` = home), where Canopy installs its skill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skills: Option<String>,
    /// Arguments Canopy adds to sessions it starts itself (menu, `canopy spawn`, resume), never to
    /// a command typed in a terminal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    flags: Vec<String>,
    /// Arguments added only to a helper started with `canopy spawn --device`, so it can drive and
    /// report on its device without permission prompts (sessions you start keep asking).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    device_flags: Vec<String>,
    /// How the interactive command line takes a model; `{model}` is replaced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    model: Vec<String>,
    /// Added to a helper the orchestrator starts, per `orchestrator.helper_mode`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    helper_mode: Option<HelperModes>,
    /// Released programs.json files declared Claude's hooks as `{"hooks": …}` here; read as `hooks`
    /// with the `claude-plugin` format.
    #[serde(default, skip_serializing)]
    session_plugin: Option<Value>,
    /// Settings JSON for `--settings`, on sessions Canopy starts itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    launch_settings: Option<Value>,
    /// Environment every local Canopy terminal gets while this agent's integration is on, so the
    /// agent finds Canopy however it is started. `{plugin}` is the session bundle, `{env:NAME}`
    /// the inherited value; empty `:` separators are dropped.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    terminal_env: BTreeMap<String, String>,
    /// Canopy's hooks in the shared shape `{Event: [{matcher?, hooks: [{type, command, timeout?}]}]}`;
    /// `{canopy}` is the app home's CLI link. `hook_format` says how this harness receives them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hooks: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hook_format: Option<HookFormat>,
    /// Arguments that run the hooks without the harness's own trust review, added to sessions
    /// Canopy starts when `[agents] hook_trust = "bypass"`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    trust_bypass: Vec<String>,
    /// What to do when this agent starts without Canopy's hooks, for the warning toast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hooks_hint: Option<String>,
    #[serde(default, deserialize_with = "usage_config", skip_serializing_if = "Option::is_none")]
    usage: Option<Usage>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    app: Option<String>,
    /// How the orchestrator's chat pane drives this agent without a terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    headless: Option<Headless>,
}

/// The wire format a headless agent speaks: one parser per format in `src/brain/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EventFormat {
    /// `claude -p --output-format stream-json`: one JSON object per line.
    ClaudeStreamJson,
    /// `codex app-server`: JSON-RPC over stdio.
    CodexAppServer,
}

/// How a headless agent asks the person for approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalTransport {
    /// `can_use_tool` control requests on the same stdio pipes.
    ControlStdio,
    /// JSON-RPC requests from the server, answered by id.
    ServerRequests,
}

/// One model the picker offers.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct ModelChoice {
    pub id: String,
    pub name: String,
}

/// Where the model list comes from.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "source", rename_all = "kebab-case")]
pub enum ModelSource {
    /// The list below, for a CLI that cannot list its own models.
    Static { list: Vec<ModelChoice> },
    /// Ask the agent (Codex `model/list`, Claude Code's `initialize`), started with `args` added
    /// so that the question runs no hooks and leaves no session.
    Rpc { #[serde(default)] args: Vec<String> },
}

/// A sandbox the agent enforces itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sandbox {
    ReadOnly,
}

/// What keeps a headless agent to Canopy's two tools: arguments for one that restricts on its
/// command line, a sandbox mode for one that sandboxes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Restrict {
    /// Added for the orchestrator: its tools and nothing else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orchestrator: Vec<String>,
    /// Added for a memory job, which gets no tools at all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub job: Vec<String>,
    /// What keeps the user's own setup out, by `orchestrator.inherit`. A job always uses `none`.
    #[serde(default)]
    pub inherit: Inherited,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<Sandbox>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Inherited {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub none: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub all: Vec<String>,
}

/// What a headless process is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// The orchestrator chat, with how much of the user's setup it loads.
    Chat(Inherit),
    /// A summary or a memory tidy: text in, text out.
    #[default]
    Job,
}

/// An agent's permission-mode arguments, by `orchestrator.helper_mode`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct HelperModes {
    #[serde(default)]
    pub auto: Vec<String>,
    #[serde(default)]
    pub ask: Vec<String>,
    #[serde(default)]
    pub bypass: Vec<String>,
}

/// How much a [`Note`] asks for attention, which also picks its icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    #[default] Plain,
    Info,
    Warning,
}

/// What the model menu says beside a model or an effort, where the CLI's own list does not.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub text: String,
    #[serde(default)]
    pub tone: Tone,
}

/// An agent's headless contract, parsed once from programs.json.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Headless {
    pub format: EventFormat,
    /// The command that starts the long-lived process.
    pub argv: Vec<String>,
    /// A command that exits 0 when the agent is signed in and costs nothing. Empty: assume it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auth: Vec<String>,
    /// Added when a model is chosen; `{model}` is replaced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model: Vec<String>,
    /// Added when an effort is chosen; `{effort}` is replaced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effort: Vec<String>,
    /// Added when a saved session is resumed; `{session}` is replaced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resume: Vec<String>,
    /// Added when extra instructions are given; `{instructions}` is replaced. Empty for an agent
    /// that takes them over its protocol.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instructions: Vec<String>,
    pub approval: ApprovalTransport,
    pub models: ModelSource,
    /// The effort names the picker lists; empty when the agent reports them per model.
    #[serde(default)]
    pub efforts: Vec<String>,
    /// Notes beside models: each is shown by a model whose id or name contains its key, in any case.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_notes: BTreeMap<String, Note>,
    /// Notes beside effort names.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub effort_notes: BTreeMap<String, Note>,
    #[serde(default)]
    pub restrict: Restrict,
    /// The model when the user picked none. Empty: the CLI's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default_model: String,
}

/// What one headless process is started with. Empty text and `None` add nothing.
#[derive(Clone, Debug, Default)]
pub struct Launch<'a> {
    pub model: &'a str,
    pub effort: &'a str,
    pub session: Option<&'a SessionId>,
    /// Extra system prompt for the agent; goes in as one operand, never through a shell.
    pub instructions: &'a str,
    pub mode: Mode,
}

impl Headless {
    /// The command line for one process. Values reach the agent as single operands, so a model,
    /// effort or session that starts with `-` or holds a control character is refused.
    pub fn command(&self, launch: &Launch) -> Result<Vec<String>, String> {
        let operand = |name: &str, value: &str| {
            if value.starts_with('-') || value.chars().any(char::is_control) {
                Err(format!("{name} `{value}` is not a valid value"))
            } else { Ok(()) }
        };
        let mut argv = self.argv.clone();
        for (name, value, template) in [("model", launch.model, &self.model), ("effort", launch.effort, &self.effort)] {
            if value.is_empty() { continue; }
            operand(name, value)?;
            argv.extend(template.iter().map(|arg| arg.replace(&format!("{{{name}}}"), value)));
        }
        if let Some(id) = launch.session {
            if !id.is_operand() { return Err(format!("session `{}` is not a valid value", id.0)); }
            argv.extend(self.resume.iter().map(|arg| arg.replace("{session}", &id.0)));
        }
        if !launch.instructions.is_empty() {
            argv.extend(self.instructions.iter().map(|arg| arg.replace("{instructions}", launch.instructions)));
        }
        let r = &self.restrict;
        let (tools, inherit) = match launch.mode {
            Mode::Chat(inherit) => (&r.orchestrator, match inherit { Inherit::None => &r.inherit.none, Inherit::Project => &r.inherit.project, Inherit::All => &r.inherit.all }),
            Mode::Job => (&r.job, &r.inherit.none),
        };
        argv.extend(tools.iter().chain(inherit).cloned());
        Ok(argv)
    }
}

/// The arguments that start `key`'s interactive command line on `model`. Err: why it cannot,
/// for an agent with no `model` in programs.json or a name that is not one.
pub fn model_args(key: &ProgramKey, model: &str) -> Result<Vec<String>, String> {
    // It goes into argv: nothing but what model names are written with, and never a flag.
    if model.is_empty() || model.starts_with('-') || !model.chars().all(|c| c.is_ascii_alphanumeric() || ".-_/[]:".contains(c)) {
        return Err(format!("\"{model}\" is not a model name"));
    }
    let template = TABLE.with(|t| t.borrow().programs.get(&key.0).map(|e| e.model.clone())).unwrap_or_default();
    if template.is_empty() { return Err(format!("{} takes no model: leave model out (programs.json has no model for it)", key.0)); }
    Ok(template.iter().map(|arg| arg.replace("{model}", model)).collect())
}

/// The command that starts a helper of `key` in `mode`, on `model` when one is given: its `run`,
/// the mode's arguments and the model's.
pub fn helper_argv(key: &ProgramKey, mode: HelperMode, model: Option<&str>) -> Result<Vec<String>, String> {
    let model = model.map(|m| model_args(key, m)).transpose()?.unwrap_or_default();
    TABLE.with(|t| {
        let table = t.borrow();
        let entry = table.programs.get(&key.0).filter(|e| !e.run.is_empty()).ok_or_else(|| format!("{} cannot be started", key.0))?;
        let flags = entry.helper_mode.as_ref().map(|m| match mode { HelperMode::Auto => &m.auto, HelperMode::Ask => &m.ask, HelperMode::Bypass => &m.bypass });
        Ok(entry.run.iter().chain(flags.into_iter().flatten()).cloned().chain(model).collect())
    })
}

/// The headless contract of an agent, when its programs.json entry has one.
pub fn headless(key: &ProgramKey) -> Option<Headless> {
    TABLE.with(|t| t.borrow().programs.get(&key.0).and_then(|e| e.headless.clone()))
}

/// Agents that have a headless contract, by display name: the chat favors no agent. The person's
/// `brain.active`, fallbacks and `[brains.*]` come before these (`chat::brain_list`).
pub fn headless_programs() -> Vec<ProgramKey> {
    TABLE.with(|t| {
        let table = t.borrow();
        let mut keys: Vec<(&String, &Entry)> = table.programs.iter().filter(|(_, e)| e.headless.is_some()).collect();
        keys.sort_by_cached_key(|(k, e)| (e.name.as_deref().unwrap_or(k).to_lowercase(), (*k).clone()));
        keys.into_iter().map(|(k, _)| ProgramKey(k.clone())).collect()
    })
}

impl Entry {
    fn over(&mut self, mine: Entry) {
        self.name = mine.name.or(self.name.take());
        self.icon = mine.icon.or(self.icon.take());
        self.tint = mine.tint.or(self.tint);
        self.tile = mine.tile.or(self.tile.take());
        self.color = mine.color.or(self.color.take());
        if !mine.also.is_empty() {
            self.also = mine.also;
        }
        if !mine.resume.is_empty() { self.resume = mine.resume; }
        if !mine.continue_session.is_empty() { self.continue_session = mine.continue_session; }
        if !mine.flags.is_empty() { self.flags = mine.flags; }
        if !mine.device_flags.is_empty() { self.device_flags = mine.device_flags; }
        if !mine.model.is_empty() { self.model = mine.model; }
        self.helper_mode = mine.helper_mode.or(self.helper_mode.take());
        if let Some(hooks) = mine.hooks.or_else(|| mine.session_plugin.as_ref().and_then(|p| p.get("hooks").cloned())) {
            self.hook_format = mine.hook_format.or(mine.session_plugin.is_some().then_some(HookFormat::ClaudePlugin)).or(self.hook_format);
            self.hooks = Some(hooks);
        }
        self.launch_settings = mine.launch_settings.or(self.launch_settings.take());
        if !mine.terminal_env.is_empty() { self.terminal_env = mine.terminal_env; }
        if !mine.trust_bypass.is_empty() { self.trust_bypass = mine.trust_bypass; }
        self.hooks_hint = mine.hooks_hint.or(self.hooks_hint.take());
        self.usage = mine.usage.or(self.usage.take());
        if !mine.env.is_empty() { self.env = mine.env; }
        self.app = mine.app.or(self.app.take());
        self.headless = mine.headless.or(self.headless.take());
        self.skills = mine.skills.or(self.skills.take());
        if !mine.open.is_empty() {
            self.open = mine.open;
        }
        if !mine.run.is_empty() {
            self.run = mine.run;
        }
    }
}

/// The agents people pick most, first in menus; the rest follow by name.
const AGENTS_FIRST: &[&str] = &["claude", "codex", "pi", "opencode", "cursor", "copilot", "amp", "gemini", "grok"];

/// Every agent the table can start (entries with `run`), most picked first:
/// `{ key, name, icon, tint, tile, color, run, device_flags }`.
pub fn startable() -> Vec<Value> {
    TABLE.with(|t| {
        let t = t.borrow();
        let mut keys: Vec<&String> = t.programs.iter().filter(|(_, e)| !e.run.is_empty()).map(|(k, _)| k).collect();
        keys.sort_by_key(|k| (AGENTS_FIRST.iter().position(|f| f == k).unwrap_or(AGENTS_FIRST.len()), k.to_string()));
        keys.into_iter()
            .map(|k| {
                let e = &t.programs[k];
                let mut v = shown(k, e, None, false, true);
                v["run"] = json!(e.run);
                v["device_flags"] = json!(e.device_flags);
                v["model"] = json!(e.model);
                v
            })
            .collect()
    })
}

/// What `~/` means in a skills folder: `$CANOPY_SKILL_HOME` when set, else home.
fn skill_home() -> std::path::PathBuf {
    std::env::var_os("CANOPY_SKILL_HOME").map(std::path::PathBuf::from).unwrap_or_else(crate::mods::home)
}

/// Each startable agent's command (`run[0]`) and its skills folder, `~/` expanded against
/// `$CANOPY_SKILL_HOME` when set (scripts/dev keeps the install in its scratch folder), else home.
/// The bool says Canopy's skill does not belong there: integration is off for that agent, or the
/// agent gets the skill from the session bundle instead (`claude-plugin` hooks).
pub fn skill_folders() -> Vec<(String, std::path::PathBuf, bool)> {
    let home = skill_home();
    let integration = integration();
    TABLE.with(|t| t.borrow().programs.iter().filter_map(|(key, e)| {
        let command = e.run.first()?;
        let folder = e.skills.as_ref()?;
        let path = folder.strip_prefix("~/").map_or_else(|| std::path::PathBuf::from(folder), |rest| home.join(rest));
        Some((command.clone(), path, !integration.allows(key) || e.hook_format == Some(HookFormat::ClaudePlugin)))
    }).collect())
}

pub fn agent_program(program: &Value) -> bool {
    program["agent"] == true || TABLE.with(|t| program["key"].as_str()
        .and_then(|key| t.borrow().programs.get(key).map(|e| !e.run.is_empty())).unwrap_or(false))
}

/// Resolve the saved session's command, or the folder's latest-session command.
pub fn resume_argv(key: &ProgramKey, session: Option<&SessionId>) -> Option<Vec<String>> {
    TABLE.with(|t| {
        let table = t.borrow();
        let entry = table.programs.get(&key.0)?;
        let argv = match session {
            Some(id) if !id.is_operand() => return None,
            Some(id) => entry.resume.iter()
                .map(|arg| arg.replace("{session}", &id.0)).collect(),
            None => entry.continue_session.clone(),
        };
        (!argv.is_empty()).then_some(argv)
    })
}

pub fn saved_program(key: &ProgramKey) -> Value {
    TABLE.with(|t| {
        let table = t.borrow();
        shown(&key.0, table.programs.get(&key.0).unwrap_or(&Entry::default()), None, false, true)
    })
}

/// The hooks for the session bundle's `hooks/hooks.json`, from the `claude-plugin` entry.
#[cfg_attr(test, allow(dead_code))]
pub fn plugin_hooks() -> Option<Value> {
    TABLE.with(|t| t.borrow().programs.values()
        .find(|e| e.hook_format == Some(HookFormat::ClaudePlugin))
        .and_then(|e| e.hooks.as_ref().map(with_link)))
}

/// Hooks run the app home's CLI link: it survives updates, so a harness that trusts hooks by
/// their text (Codex) keeps trusting them, and it always reaches this app (harness note G15).
fn with_link(hooks: &Value) -> Value {
    let link = shell_quote(&crate::mods::app_dir().join("bin/canopy").to_string_lossy(), false);
    match hooks {
        Value::String(s) => Value::String(s.replace("{canopy}", &link)),
        Value::Array(a) => Value::Array(a.iter().map(with_link).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), with_link(v))).collect()),
        other => other.clone(),
    }
}

/// The harness's form of an entry's hooks as launch arguments; empty for formats that load otherwise.
fn hook_args(e: &Entry) -> Vec<String> {
    let Some(events) = e.hooks.as_ref().map(with_link) else { return Vec::new() };
    match e.hook_format {
        Some(HookFormat::CodexConfig) => events.as_object().into_iter().flatten()
            .flat_map(|(event, hooks)| ["-c".to_owned(), format!("hooks.{event}={}", toml_inline(hooks))]).collect(),
        Some(HookFormat::ClaudePlugin) | None => Vec::new(),
    }
}

/// A JSON value as a TOML inline value, for `-c key=value`.
fn toml_inline(value: &Value) -> String {
    let join = |items: Vec<String>| items.join(",");
    match value {
        Value::Object(o) => format!("{{{}}}", join(o.iter().map(|(k, v)| {
            let bare = !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            format!("{}={}", if bare { k.clone() } else { json!(k).to_string() }, toml_inline(v))
        }).collect())),
        Value::Array(a) => format!("[{}]", join(a.iter().map(toml_inline).collect())),
        // A JSON string's escapes are valid in a TOML basic string.
        Value::String(_) | Value::Number(_) | Value::Bool(_) => value.to_string(),
        Value::Null => "\"\"".into(),
    }
}

/// What every local Canopy terminal adds to its environment: `VISUAL` (an agent's plan editor opens
/// in Canopy's dock; other files fall back to the user's editor) and each integrated agent's
/// `terminal_env`. Nothing with `[agents] integration = "off"`.
pub fn terminal_env() -> Vec<(String, String)> { terminal_env_with(&integration()) }

fn terminal_env_with(integration: &Integration) -> Vec<(String, String)> {
    if integration.off { return Vec::new(); }
    let mut env = vec![("VISUAL".to_owned(), "canopy edit".to_owned())];
    if let Ok(visual) = std::env::var("VISUAL") && !visual.trim().is_empty() && !visual.starts_with("canopy edit") {
        env.push(("CANOPY_USER_VISUAL".into(), visual));
    }
    let plugin = crate::skill::session_bundle().to_string_lossy().into_owned();
    TABLE.with(|t| for (key, e) in &t.borrow().programs {
        if !integration.allows(key) { continue; }
        env.extend(e.terminal_env.iter().map(|(name, value)| (name.clone(), env_value(value, &plugin))));
    });
    env
}

/// `{plugin}` and `{env:NAME}` in a `terminal_env` value; `:` around an empty inherited value goes.
fn env_value(value: &str, plugin: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find('}').map_or(rest.len(), |e| e + 1);
        let token = &rest[..end];
        if token == "{plugin}" { out.push_str(plugin); }
        else if let Some(name) = env_source(token) { out.push_str(&std::env::var(name).unwrap_or_default()); }
        else { out.push_str(token); }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out.split(':').filter(|part| !part.is_empty()).collect::<Vec<_>>().join(":")
}

/// What `program` hears when its session starts in `folder`: the note, unless its launch flags
/// already carry it (`{note_json}`).
pub fn session_note(program: Option<&str>, folder: Option<&std::path::Path>) -> String {
    let mut note = TABLE.with(|t| {
        let t = t.borrow();
        let launched_with_it = program.and_then(|p| t.programs.get(p)).is_some_and(|e| e.flags.iter().any(|f| f.contains("{note")));
        if launched_with_it { String::new() } else { t.note.clone().unwrap_or_default() }
    });
    if folder.is_some_and(|f| TABLE.with(|t| t.borrow().mobile.found(f))) {
        note.push_str(" This is a mobile project, and Canopy has device tools for it: `canopy device list` shows the iOS simulators and Android phones, `canopy device tools` what you may use now, and `canopy device see`, `tap`, `type`, `launch`, `install` and `logs` run and test the app. Use them to check your work instead of calling adb or simctl.");
    }
    note
}

/// Ordinary defaults are suppressed by their first switch. Config-based agents use the final
/// Canopy config value instead, so an unrelated caller `-c` does not suppress hook registration.
fn flag_marker(flags: &[String]) -> Option<&String> {
    match flags.first().map(String::as_str) {
        Some("-c" | "--config") => flags.last(),
        _ => flags.first(),
    }
}

pub fn env_argv(mut argv: Vec<String>, env: Vec<(String, String)>) -> Vec<String> {
    if cfg!(windows) || env.is_empty() { return argv; }
    let mut wrapped = vec!["env".into()];
    wrapped.extend(env.into_iter().map(|(key, value)| format!("{key}={value}")));
    wrapped.append(&mut argv);
    wrapped
}

/// For a session Canopy starts itself: adds the program's launch arguments (`flags`, argv-form
/// hooks, `launch_settings`, the trust bypass when chosen) and returns the environment to start it
/// with: `terminal_env()` (so it holds even where the core does not add it) and the entry's `env`.
/// Never used on what a person types: that keeps every subcommand (`claude rc`) working as is.
pub fn session_launch(argv: &mut Vec<String>, exe: &str) -> Vec<(String, String)> {
    session_launch_with(argv, exe, &integration())
}

fn session_launch_with(argv: &mut Vec<String>, exe: &str, integration: &Integration) -> Vec<(String, String)> {
    let program = of(None, argv);
    let mut env = terminal_env_with(integration);
    TABLE.with(|t| {
        let t = t.borrow();
        let entry = t.programs.iter().filter(|(_, e)| !e.run.is_empty() && argv.starts_with(&e.run))
            .max_by_key(|(_, e)| e.run.len())
            .or_else(|| program["key"].as_str().and_then(|key| t.programs.get_key_value(key)));
        let Some((key, e)) = entry else { return };
        if !integration.allows(key) { return; }
        let note = t.note.as_deref().unwrap_or_default();
        let at = if argv.starts_with(&e.run) { e.run.len() } else { usize::from(!argv.is_empty()) };
        let mut flags: Vec<_> = e.flags.iter().map(|arg| expand_flag(arg, exe, note)).collect();
        flags.extend(hook_args(e));
        if flag_marker(&flags).is_some_and(|marker| !argv.contains(marker)) {
            argv.splice(at..at, flags);
        }
        if integration.bypass_trust && e.trust_bypass.first().is_some_and(|first| !argv.contains(first)) {
            argv.splice(at..at, e.trust_bypass.iter().cloned());
        }
        if let Some(settings) = &e.launch_settings && !argv.iter().any(|arg| arg == "--settings" || arg.starts_with("--settings=")) {
            argv.extend(["--settings".into(), expand_flag(&settings.to_string(), exe, note)]);
        }
        env.extend(e.env.iter().map(|(key, value)| {
            let value = env_source(value).map_or_else(|| expand_flag(value, exe, note), |source| std::env::var(source).unwrap_or_default());
            (key.clone(), value)
        }));
    });
    env
}

pub fn shell_quote(word: &str, fish: bool) -> String {
    let word = if fish { word.replace('\\', "\\\\").replace('\'', "\\'") } else { word.replace('\'', "'\\''") };
    format!("'{word}'")
}

/// An environment mapping can preserve an inherited variable before another mapping replaces it.
fn env_source(value: &str) -> Option<&str> {
    let name = value.strip_prefix("{env:")?.strip_suffix('}')?;
    let mut bytes = name.bytes();
    let first = bytes.next()?;
    (first.is_ascii_alphabetic() || first == b'_')
        .then_some(name).filter(|_| bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
}

fn expand_flag(arg: &str, exe: &str, note: &str) -> String {
    fn text(s: &str, exe: &str, note: &str) -> String {
        // Replace in one pass so note text cannot introduce executable placeholders.
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            out.push_str(&rest[..i]);
            rest = &rest[i..];
            if let Some(tail) = rest.strip_prefix("{canopy}") { out.push_str(&shell_quote(exe, false)); rest = tail; }
            else if let Some(tail) = rest.strip_prefix("{note_json}") { out.push_str(&json!(note).to_string()); rest = tail; }
            else if let Some(tail) = rest.strip_prefix("{note}") { out.push_str(note); rest = tail; }
            else { out.push('{'); rest = &rest[1..]; }
        }
        out.push_str(rest);
        out
    }
    fn expand(value: &mut Value, exe: &str, note: &str) {
        match value {
            Value::String(s) => *s = text(s, exe, note),
            Value::Array(a) => a.iter_mut().for_each(|v| expand(v, exe, note)),
            Value::Object(o) => o.values_mut().for_each(|v| expand(v, exe, note)),
            _ => {}
        }
    }
    if let Ok(mut value) = serde_json::from_str::<Value>(arg) {
        expand(&mut value, exe, note);
        value.to_string()
    } else { text(arg, exe, note) }
}

#[derive(Clone)]
pub struct Editor {
    pub key: String,
    pub name: String,
    pub icon: String,
    pub tint: bool,
    pub argv: Vec<String>,
    app: Option<String>,
}

pub fn editors() -> Vec<Editor> {
    TABLE.with(|t| t.borrow().programs.iter().filter(|(_, e)| !e.open.is_empty() || e.app.is_some()).map(|(key, e)| Editor {
        key: key.clone(), name: e.name.clone().unwrap_or_else(|| key.clone()),
        icon: e.icon.clone().unwrap_or_else(|| "icons/program.svg".into()), tint: e.tint.unwrap_or(true), argv: e.open.clone(), app: e.app.clone(),
    }).collect())
}

fn editor_argv(open: &[String], app: Option<&str>, cli: bool, app_found: bool) -> Option<Vec<String>> {
    if cli && !open.is_empty() { Some(open.to_vec()) }
    else { app.filter(|_| app_found).map(|app| vec!["/usr/bin/open".into(), "-a".into(), app.into()]) }
}

pub(crate) fn installed_apps(apps: &[String], _: Option<&str>) -> Result<Vec<String>, String> {
    // Tests see no apps: asking macOS about each one is slow, and the answer differs by machine.
    Ok(apps.iter().filter(|app| cfg!(all(target_os = "macos", not(test))) && crate::spawn::command("/usr/bin/open")
        .args(["-Ra", app]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .status().is_ok_and(|s| s.success())).cloned().collect())
}

/// The installed macOS app's own icon as a PNG in the home folder's icons/ (made once).
fn app_icon(key: &str, app: &str) -> Option<String> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
    let bundle = [std::path::PathBuf::from("/Applications"), home.join("Applications")].into_iter().map(|d| d.join(format!("{app}.app"))).find(|b| b.exists())?;
    let name = format!("icons/editor-{key}.png");
    let out = crate::mods::app_dir().join(&name);
    if !out.exists() {
        let plist = bundle.join("Contents/Info.plist");
        let read = crate::spawn::command("/usr/bin/plutil").args(["-extract", "CFBundleIconFile", "raw", "-o", "-"]).arg(&plist).output().ok()?;
        let file = String::from_utf8(read.stdout).ok()?.trim().to_owned();
        // A plain name with no folder: the plist is the app's own, but keep it inside Resources.
        if file.is_empty() || file.contains('/') { return None; }
        let file = if file.ends_with(".icns") { file } else { format!("{file}.icns") };
        let made = crate::spawn::command("/usr/bin/sips").args(["-s", "format", "png", "-Z", "64"]).arg(bundle.join("Contents/Resources").join(file))
            .arg("--out").arg(&out).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().ok()?;
        if !made.success() { return None; }
    }
    Some(name)
}

pub fn installed_editors(mut editors: Vec<Editor>) -> Result<Vec<Editor>, String> {
    let commands = editors.iter().filter_map(|e| e.argv.first().cloned()).collect();
    let found = crate::mods::installed_cached(None, commands, installed)?;
    let have_apps = crate::mods::installed_cached(None, editors.iter().filter_map(|e| e.app.clone()).collect(), installed_apps)?;
    editors.retain_mut(|e| {
        let app = e.app.as_deref();
        let app_found = app.is_some_and(|a| have_apps.iter().any(|s| s == a));
        if let Some(argv) = editor_argv(&e.argv, app, e.argv.first().is_some_and(|c| found.contains(c)), app_found) {
            e.argv = argv;
            if let Some(icon) = app.filter(|_| app_found).and_then(|a| app_icon(&e.key, a)) {
                (e.icon, e.tint) = (icon, false);
            }
            true
        } else { false }
    });
    Ok(editors)
}

/// Which of `commands` this machine can start, asked of the shell agents start
/// in (so an app opened from the Dock finds what the person's terminal finds).
/// On another machine (`on`): its login/interactive shell, as remote agents start.
pub fn installed(commands: &[String], on: Option<&str>) -> Result<Vec<String>, String> {
    if commands.is_empty() {
        return Ok(Vec::new());
    }
    // Each found one as a marked line: an interactive shell may print its own
    // things (a prompt's escapes, a greeting) around the answer.
    let result = match on {
        Some(m) => {
            let argv = crate::remote_shell::check(commands);
            let result = match crate::mods::run_remote(m, &argv[0], &argv[1..], None) {
                Err(e) if e.contains("cannot start sh: program not found") => {
                    crate::mods::run_remote(m, "powershell.exe", &installed_powershell(commands), None)
                }
                r => r,
            };
            result.map(|(code, out, err)| (code, String::from_utf8_lossy(&out).into_owned(), String::from_utf8_lossy(&err).into_owned()))
        }
        None if cfg!(windows) => {
            // The core refreshes user/system PATH; the app may have inherited only the system PATH.
            let mut args = vec!["exec".into(), "--".into(), crate::window::shell()];
            args.extend(installed_powershell(commands));
            crate::mods::run_blocking(&crate::core_bin::path().to_string_lossy(), &args, None, std::time::Duration::from_secs(30))
        }
        None => {
            let shell = crate::window::shell();
            let line = installed_line(commands, base(&shell) == "fish");
            let mode = if cfg!(target_os = "macos") { "-lic" } else { "-ic" };
            crate::mods::run_blocking(&shell, &[mode.into(), line], None, std::time::Duration::from_secs(30))
        }
    };
    installed_result(commands, result)
}

fn installed_result(commands: &[String], result: Result<(i32, String, String), String>) -> Result<Vec<String>, String> {
    let (code, out, err) = result?;
    if code != 0 || !out.lines().any(|line| line == "herdr-check-complete") {
        return Err(format!("could not check installed agents (exit {code}): {}", err.trim()));
    }
    let found: std::collections::HashSet<&str> = out.split("herdr-has:").skip(1).filter_map(|s| s.split_whitespace().next()).collect();
    Ok(commands.iter().filter(|c| found.contains(c.as_str())).cloned().collect())
}

fn installed_powershell(commands: &[String]) -> Vec<String> {
    let list = commands.iter().map(|c| powershell_quote(c)).collect::<Vec<_>>().join(",");
    let script = format!(
        "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); foreach($c in @({list})){{ if(Get-Command $c -ErrorAction SilentlyContinue){{ \"herdr-has:$c\" }} }}; \"herdr-check-complete\""
    );
    vec!["-NoLogo".into(), "-Command".into(), script]
}

/// Check in the shell itself for functions, but not aliases (`"$@"` cannot run them).
fn installed_line(commands: &[String], fish: bool) -> String {
    let checks = commands
        .iter()
        .map(|c| {
            let word = format!("'{}'", c.replace('\'', "'\\''"));
            let unalias = if fish { String::new() } else { format!("unalias -- {word} 2>/dev/null; ") };
            format!("{unalias}command -v {word} >/dev/null 2>&1 && printf 'herdr-has:%s\\n' {word};")
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!("{checks} printf '\\nherdr-check-complete\\n'")
}

thread_local! {
    static TABLE: RefCell<Table> = RefCell::new(serde_json::from_str(BUILT_IN).expect("defaults/programs.json"));
}

pub fn path() -> std::path::PathBuf {
    crate::mods::app_dir().join("programs.json")
}

/// Writes the shipped icons into the home folder.
pub fn install_icons() {
    let dir = crate::mods::app_dir().join("icons");
    let _ = std::fs::create_dir_all(&dir);
    for (name, bytes) in DEFAULT_ICONS {
        let file = dir.join(name);
        if std::fs::read(&file).ok().as_deref() != Some(*bytes) {
            let _ = crate::persist::write_atomic(&file, bytes);
        }
    }
}

/// Reads the person's table on top of the built-in one. Err: what's wrong with their file, which
/// is then not applied. Ok(Some): it is applied, apart from what this says.
pub fn load() -> Result<Option<String>, String> {
    let mut table: Table = serde_json::from_str(BUILT_IN).expect("defaults/programs.json");
    let ignored = match std::fs::read_to_string(path()) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("programs.json: {e}")),
        Ok(text) => {
            let (mine, ignored) = parse(&text)?;
            table.note = mine.note.or(table.note);
            table.shells.extend(mine.shells);
            table.interpreters.extend(mine.interpreters);
            for (key, entry) in mine.programs {
                table.programs.entry(key).or_default().over(entry);
            }
            ignored
        }
    };
    // Releases before 0.1.11 wrapped agent commands in generated zsh/fish startup files here.
    // Terminals now carry the integration in their environment; nothing reads this folder.
    let _ = std::fs::remove_dir_all(crate::mods::app_dir().join("shell"));
    TABLE.with(|t| *t.borrow_mut() = table);
    Ok(ignored)
}

/// The person's file, and what of it was left out. `model` was an unknown key, so ignored, before
/// it took a list of arguments: a file with another shape there keeps everything else. One
/// argument written as a string is taken as the list of it.
fn parse(text: &str) -> Result<(Table, Option<String>), String> {
    let error = match serde_json::from_str::<Table>(text) {
        Ok(table) => return Ok((table, None)),
        Err(e) => crate::settings::json_error("programs.json", e),
    };
    let Ok(mut value) = serde_json::from_str::<Value>(text) else { return Err(error) };
    let mut ignored = vec![];
    for (key, entry) in value.get_mut("programs").and_then(Value::as_object_mut).into_iter().flatten() {
        let Some(entry) = entry.as_object_mut() else { continue };
        let Some(model) = entry.get("model") else { continue };
        if model.as_array().is_some_and(|args| args.iter().all(Value::is_string)) { continue; }
        match model.as_str().filter(|arg| arg.contains("{model}") && !arg.contains(char::is_whitespace)).map(str::to_owned) {
            Some(arg) => { entry.insert("model".into(), json!([arg])); }
            None => if entry.remove("model").is_some_and(|m| !m.is_null()) { ignored.push(format!("programs.{key}.model")); }
        }
    }
    let Ok(table) = serde_json::from_value::<Table>(value) else { return Err(error) };
    let ignored = (!ignored.is_empty()).then(|| format!("programs.json: {} ignored. `model` is a list of arguments, such as [\"--model\", \"{{model}}\"]. The rest of the file is applied.", ignored.join(", ")));
    Ok((table, ignored))
}

/// How a terminal shows: from the agent's own report (`app`), else the
/// program it runs (`argv`). `{ key, name, icon, tint, tile, color, shell, agent }`.
pub fn of(app: Option<&str>, argv: &[String]) -> Value {
    TABLE.with(|t| resolve(&t.borrow(), app, argv))
}

/// How the app calls an agent ("Kiro finished"), from its 7501 `app`: the
/// name `of` shows for it (the person's `programs.json` included), else the `app`.
pub fn name(app: &str) -> String {
    TABLE.with(|t| find(&t.borrow(), app).map(|(key, e)| e.name.clone().unwrap_or_else(|| key.to_owned()))).unwrap_or_else(|| app.to_owned())
}

fn base(s: &str) -> &str {
    let s = s.rsplit(['/', '\\']).next().unwrap_or(s);
    let s = s.trim_start_matches('-');
    // Windows: `pwsh.exe` is `pwsh`.
    match s.len().checked_sub(4) {
        Some(i) if s.is_char_boundary(i) && s[i..].eq_ignore_ascii_case(".exe") => &s[..i],
        _ => s,
    }
}

fn shell_name<'a>(table: &Table, command: &'a str) -> Option<&'a str> {
    let name = base(command);
    table.shells.iter().any(|shell| shell.eq_ignore_ascii_case(name)).then_some(name)
}

/// Whether an executable is a shell in the program table, including user entries.
pub(crate) fn is_shell(command: &str) -> bool {
    TABLE.with(|table| shell_name(&table.borrow(), command).is_some())
}

/// PowerShell's single quotes, which include the curly ones.
const PS_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

/// `& 'prog' 'arg 1'`: a command for PowerShell's `-Command`, each word quoted.
pub fn powershell_line(cmd: &[String]) -> String {
    format!("& {}", cmd.iter().map(|w| powershell_quote(w)).collect::<Vec<_>>().join(" "))
}

fn powershell_quote(word: &str) -> String {
    let mut s = String::from("'");
    for ch in word.chars() {
        if PS_QUOTES.contains(&ch) {
            s.push(ch);
        }
        s.push(ch);
    }
    s + "'"
}

/// The words back from `powershell_line`.
fn powershell_words(line: &str) -> Option<Vec<String>> {
    let mut chars = line.strip_prefix("& ")?.chars().peekable();
    let mut words = Vec::new();
    while let Some(c) = chars.next() {
        if c == ' ' {
            continue;
        }
        if !PS_QUOTES.contains(&c) {
            return None;
        }
        let mut w = String::new();
        while let Some(ch) = chars.next() {
            if PS_QUOTES.contains(&ch) {
                if chars.peek().is_some_and(|n| PS_QUOTES.contains(n)) {
                    w.push(chars.next().unwrap_or(ch));
                    continue;
                }
                break;
            }
            w.push(ch);
        }
        words.push(w);
    }
    Some(words)
}

fn find<'a>(t: &'a Table, name: &str) -> Option<(&'a str, &'a Entry)> {
    let lower = name.to_lowercase();
    t.programs
        .iter()
        .find(|(k, _)| k.as_str() == name || k.to_lowercase() == lower)
        .or_else(|| t.programs.iter().find(|(_, e)| e.also.iter().any(|a| a == name || a.to_lowercase() == lower)))
        .map(|(k, e)| (k.as_str(), e))
}

fn resolve(t: &Table, app: Option<&str>, argv: &[String]) -> Value {
    if let Some(app) = app.filter(|a| !a.is_empty()) {
        return match find(t, app) {
            Some((key, e)) => shown(key, e, None, false, true),
            None => shown("agent", t.programs.get("agent").unwrap_or(&Entry::default()), Some(app), false, true),
        };
    }
    // The app starts commands in the person's shell: `zsh -ic '"$@"; exec "$0" -i' zsh <cmd>...`.
    if argv.len() > 4
        && shell_name(t, &argv[0]).is_some()
        && argv[1].starts_with('-')
        && argv[1].ends_with('c')
        && (argv[2].contains("\"$@\"") || argv[2] == "command $argv[2..]; exec $argv[1] -i")
    {
        return resolve(t, None, &argv[4..]);
    }
    // On Windows: `pwsh -NoExit -Command "& 'codex' ..."`.
    if argv.len() == 4
        && shell_name(t, &argv[0]).is_some()
        && argv[1] == "-NoExit"
        && argv[2] == "-Command"
        && let Some(words) = powershell_words(&argv[3])
    {
        return resolve(t, None, &words);
    }
    let Some(command) = argv.first() else {
        return shown("shell", t.programs.get("shell").unwrap_or(&Entry::default()), None, true, false);
    };
    let first = base(command);
    // `node .../vite.js dev`, `npx vite`, `uv run pytest`: the program they run, when it's known.
    if t.interpreters.iter().any(|i| i == first) {
        // `env PATH=... claude`: an assignment is not the program.
        for arg in argv[1..].iter().filter(|a| !a.starts_with('-') && !a.contains('=')) {
            // A script's name without its extension (`vite.js`), never a module path (`http.server`).
            let name = base(arg);
            let stem = [".js", ".mjs", ".cjs", ".ts", ".py", ".rb"].iter().find_map(|x| name.strip_suffix(x)).unwrap_or(name);
            if let Some((key, e)) = find(t, stem).filter(|(k, _)| !t.interpreters.iter().any(|i| i == k)) {
                return shown(key, e, None, false, false);
            }
        }
    }
    if let Some((key, e)) = find(t, first) {
        return shown(key, e, None, false, false);
    }
    if let Some(shell) = shell_name(t, command) {
        return shown("shell", t.programs.get("shell").unwrap_or(&Entry::default()), Some(&shell.to_ascii_lowercase()), true, false);
    }
    let mut e = t.programs.get("program").cloned().unwrap_or_default();
    e.tile = Some(hash_color(first).into());
    e.color = Some("#ffffff".into());
    shown("program", &e, Some(first), false, false)
}

fn shown(key: &str, e: &Entry, name: Option<&str>, shell: bool, agent: bool) -> Value {
    json!({
        "key": key,
        "name": name.map(str::to_owned).or_else(|| e.name.clone()).unwrap_or_else(|| key.to_owned()),
        "icon": e.icon,
        "tint": e.tint.unwrap_or(true),
        "tile": e.tile,
        "color": e.color,
        "shell": shell,
        "agent": agent,
    })
}

/// A color for a program nobody listed, the same every time.
fn hash_color(s: &str) -> &'static str {
    const PALETTE: [&str; 8] = ["#6d5bd0", "#2f80ed", "#0f9d8a", "#d9822b", "#c2417d", "#3a7d44", "#8a5a44", "#4e5d94"];
    let h = s.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    PALETTE[(h % PALETTE.len() as u32) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> Table {
        serde_json::from_str(BUILT_IN).unwrap()
    }

    #[test]
    fn a_wrong_shaped_model_leaves_out_only_itself() {
        let (table, ignored) = parse(r#"{"shells":["myshell"],"programs":{
            "claude":{"name":"Mine","model":"opus"},
            "one":{"run":["one"],"model":"--model={model}"},
            "two":{"model":{"flag":"-m"}},
            "three":{"model":null}}}"#).unwrap();
        assert_eq!(table.shells, ["myshell"]);
        assert_eq!(table.programs["claude"].name.as_deref(), Some("Mine"));
        assert!(table.programs["claude"].model.is_empty(), "the shipped one stays");
        assert_eq!(table.programs["one"].model, ["--model={model}"]);
        assert_eq!(table.programs["one"].run, ["one"]);
        let ignored = ignored.unwrap();
        assert!(ignored.contains("programs.claude.model, programs.two.model ignored") && !ignored.contains("three"), "{ignored}");
        // Another mistake is still the whole file's, with its place.
        assert!(parse("{\"programs\":{\"x\":{\"model\":\"opus\",\"run\":1}}}").err().unwrap().starts_with("programs.json:1:"));
    }
    fn key(app: Option<&str>, argv: &[&str]) -> String {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        resolve(&t(), app, &argv)["key"].as_str().unwrap().to_owned()
    }

    #[test]
    fn resume_argv_uses_saved_session_and_continue_templates() {
        let session = SessionId("saved-session".into());
        for (key, resume, fallback) in [
            ("claude", ["claude", "--resume", "saved-session"].as_slice(), ["claude", "--continue"].as_slice()),
            ("codex", ["codex", "resume", "saved-session"].as_slice(), ["codex", "resume", "--last"].as_slice()),
        ] {
            let key = ProgramKey(key.into());
            assert_eq!(resume_argv(&key, Some(&session)).unwrap(), resume);
            assert_eq!(resume_argv(&key, None).unwrap(), fallback);
            assert!(resume_argv(&key, Some(&SessionId("--help".into()))).is_none());
        }
        let other = ProgramKey("pi".into());
        assert!(resume_argv(&other, Some(&session)).is_none());
        assert!(resume_argv(&other, None).is_none());
    }

    #[test]
    fn the_chats_agents_come_in_the_order_of_their_names() {
        assert_eq!(headless_programs().iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["claude", "codex"], "Claude Code, Codex");
        TABLE.with(|t| t.borrow_mut().programs.get_mut("codex").unwrap().name = Some("a codex".into()));
        assert_eq!(headless_programs().iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["codex", "claude"], "no agent is favored");
    }

    #[test]
    fn headless_data_parses_and_builds_commands() {
        let table = t();
        let claude = table.programs["claude"].headless.clone().unwrap();
        assert_eq!(claude.format, EventFormat::ClaudeStreamJson);
        assert_eq!(claude.approval, ApprovalTransport::ControlStdio);
        let argv = claude.command(&Launch { model: "opus", effort: "high", session: Some(&SessionId("abc".into())), instructions: "be brief", mode: Mode::Chat(Inherit::None) }).unwrap();
        let at = |flag: &str| argv.iter().position(|a| a == flag).map(|i| argv[i + 1].as_str());
        assert_eq!((at("--model"), at("--effort"), at("--resume")), (Some("opus"), Some("high"), Some("abc")));
        assert_eq!(at("--permission-prompt-tool"), Some("stdio"));
        assert_eq!(at("--system-prompt"), Some("be brief"));
        // The chat: its own tools, nothing of the user's, and never `--bare`, which skips their login.
        assert_eq!((at("--tools"), at("--allowedTools"), at("--setting-sources")), (Some("AskUserQuestion"), Some("mcp__canopy"), Some("")));
        assert!(at("--mcp-config").unwrap().contains("\"type\":\"sdk\"") && argv.contains(&"--strict-mcp-config".to_owned()) && !argv.contains(&"--bare".to_owned()));
        let all = claude.command(&Launch { mode: Mode::Chat(Inherit::All), ..Launch::default() }).unwrap();
        assert!(!all.contains(&"--strict-mcp-config".to_owned()) && !all.contains(&"--setting-sources".to_owned()));
        let job = claude.command(&Launch::default()).unwrap();
        assert!(job.windows(2).any(|w| w == ["--tools", ""]) && !job.contains(&"--mcp-config".to_owned()));
        let bare = claude.command(&Launch::default()).unwrap();
        assert!(!bare.contains(&"--model".to_owned()) && !bare.contains(&"--resume".to_owned()));
        assert!(claude.command(&Launch { model: "--dangerously-skip-permissions", ..Launch::default() }).is_err());
        assert!(claude.command(&Launch { session: Some(&SessionId("-x".into())), ..Launch::default() }).is_err());
        let codex = table.programs["codex"].headless.clone().unwrap();
        assert_eq!(codex.format, EventFormat::CodexAppServer);
        assert_eq!(codex.models, ModelSource::Rpc { args: vec![] });
        assert_eq!(codex.restrict.sandbox, Some(Sandbox::ReadOnly));
        let chat = codex.command(&Launch { mode: Mode::Chat(Inherit::None), ..Launch::default() }).unwrap();
        assert_eq!(chat[..2], ["codex", "app-server"]);
        assert!(chat.contains(&"features.shell_tool=false".to_owned()) && chat.contains(&"project_doc_max_bytes=0".to_owned()));
        assert_eq!(helper_argv(&ProgramKey("claude".into()), HelperMode::Auto, None).unwrap(), ["claude", "--permission-mode", "auto"]);
        assert_eq!(helper_argv(&ProgramKey("claude".into()), HelperMode::Auto, Some("opus[1m]")).unwrap()[3..], ["--model", "opus[1m]"]);
        for bad in ["--dangerously-skip-permissions", "a b", "", "x;y"] { assert!(model_args(&ProgramKey("codex".into()), bad).is_err(), "{bad}"); }
        assert!(helper_argv(&ProgramKey("pi".into()), HelperMode::Auto, Some("x")).unwrap_err().contains("takes no model"));
        assert_eq!(helper_argv(&ProgramKey("codex".into()), HelperMode::Bypass, None).unwrap().last().unwrap(), "--dangerously-bypass-approvals-and-sandbox");
        assert_eq!(helper_argv(&ProgramKey("pi".into()), HelperMode::Auto, None).unwrap(), ["pi"], "no flag of its own: left alone");
        assert!(table.programs["pi"].headless.is_none());
    }

    #[test]
    fn skill_folders_follow_startable_entries_and_overrides() {
        let mut table = t();
        assert_eq!(table.programs["claude"].skills.as_deref(), Some("~/.claude/skills"));
        assert_eq!(table.programs["codex"].skills.as_deref(), Some("~/.agents/skills"));
        let entry = table.programs.get_mut("claude").unwrap();
        entry.over(serde_json::from_str(r#"{"skills":"/custom/skills"}"#).unwrap());
        entry.over(Entry::default());
        assert_eq!(entry.skills.as_deref(), Some("/custom/skills"));
        let table = serde_json::from_str(r#"{"programs":{
            "a":{"run":["agent-a"],"skills":"~/skills"},
            "b":{"run":["agent-b"],"skills":"/custom/skills"},
            "c":{"skills":"/not-startable"},
            "d":{"run":["agent-d"]}
        }}"#).unwrap();
        let original = TABLE.with(|t| t.replace(table));
        let folders = skill_folders();
        TABLE.with(|t| t.replace(original));
        // skill_home, not home: agent terminals inside a dev window set CANOPY_SKILL_HOME.
        assert_eq!(folders, vec![("agent-a".into(), skill_home().join("skills"), false), ("agent-b".into(), "/custom/skills".into(), false)]);
    }

    #[test]
    fn mobile_projects_are_known_by_their_files() {
        let mobile = t().mobile;
        let folder = std::env::temp_dir().join(format!("canopy-mobile-{}", std::process::id()));
        for (name, text, is) in [("main.rs", "", false), ("package.json", r#"{"dependencies":{"react":"1"}}"#, false), ("package.json", r#"{"dependencies":{"expo":"1"}}"#, true),
            ("pubspec.yaml", "", true), ("gradlew", "", true), ("App.xcodeproj", "", true)] {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(name), text).unwrap();
            assert_eq!(mobile.found(&folder), is, "{name} {text}");
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }

    #[test]
    fn wire_is_data_the_note_and_the_hooks() {
        let table = t();
        let note = table.note.as_deref().unwrap();
        assert!(note.contains("canopy spawn <program>") && note.contains("never your user's approval") && !note.contains("tell|ask"));
        assert_eq!(table.programs["claude"].hook_format, Some(HookFormat::ClaudePlugin));
        let hooks = table.programs["claude"].hooks.as_ref().unwrap();
        assert!(hooks["UserPromptSubmit"].to_string().contains("hook wire"));
        assert_eq!(hooks["PreToolUse"][0]["matcher"], "Bash");
        assert!(hooks["PreToolUse"].to_string().contains("hook work"));
        // A helper must never be stopped by a permission prompt for the commands it is told to use.
        let allowed = table.programs["claude"].launch_settings.as_ref().unwrap().to_string();
        assert!(allowed.contains("Bash(canopy wire:*)") && allowed.contains("Bash(canopy device:*)") && !allowed.contains("canopy pane"), "only device helpers skip prompts for pane and verify");
        assert!(["pane", "verify"].iter().all(|verb| table.programs["claude"].device_flags.join(" ").contains(&format!("Bash(canopy {verb}:*)"))));
        assert!(!hooks.to_string().contains("hook idle"), "children report with canopy send, not a Stop hook");
        assert!(note.contains("canopy send") && !note.contains("hc send") && note.contains("hc wait --children any") && note.contains("use `canopy spawn`"));
        assert!(note.len() <= 2200, "it is added to every session: {} bytes", note.len());
        let codex = &table.programs["codex"];
        assert_eq!(codex.hook_format, Some(HookFormat::CodexConfig));
        assert!(codex.flags.join(" ").contains("developer_instructions={note_json}"));
        let codex_hooks = hook_args(codex).join(" ");
        assert!(codex_hooks.contains("hooks.Stop=") && codex_hooks.contains("hook plan codex"));
        assert!(codex_hooks.contains("hooks.SessionStart=") && codex_hooks.contains("hooks.UserPromptSubmit="));
        assert!(codex_hooks.contains("hooks.PreToolUse=") && codex_hooks.contains("hook work"));
        // Notifications ride a second Stop entry and Codex's PermissionRequest; the plan hook stays.
        assert!(codex_hooks.contains("hook notify finished") && codex_hooks.contains("hook plan codex"));
        assert!(codex_hooks.contains("hooks.PermissionRequest=") && codex_hooks.contains("hook notify permission"));
        assert_eq!(hooks["Notification"][0]["hooks"][0]["command"], "{canopy} hook notify claude-notification");
        assert_eq!(hooks["PreToolUse"][1]["matcher"], "AskUserQuestion");
        assert_eq!(hooks["PreToolUse"][1]["hooks"][0]["command"], "{canopy} hook notify claude-question");
        assert!(hooks["Stop"].to_string().contains("hook notify finished"));
        assert!(hooks["StopFailure"].to_string().contains("hook notify claude-failure"));
        for entry in [&table.programs["claude"], codex] {
            assert!(!entry.hooks.as_ref().unwrap().to_string().contains("\"canopy "), "hooks run the app home's CLI link, never a bare PATH lookup");
        }
    }

    #[test]
    fn flag_placeholders_preserve_quotes_newlines_and_literal_placeholders() {
        let note = "Say \"hi\"\nwith 'quotes' \\ and {canopy} {note}";
        let encoded = json!(note).to_string();
        assert_eq!(expand_flag("developer_instructions={note_json}", "/a'b", note), format!("developer_instructions={encoded}"));
        assert_eq!(expand_flag("{note}", "/a'b", note), note);
        let arg = json!({"plain":"{note}", "encoded":["{note_json}"], "command":"{canopy} hook"}).to_string();
        let expanded: Value = serde_json::from_str(&expand_flag(&arg, "/a'b", note)).unwrap();
        assert_eq!(expanded["plain"], note);
        assert_eq!(expanded["encoded"][0], encoded);
        assert_eq!(expanded["command"], "'/a'\\''b' hook");
        let mut argv = vec!["claude".into(), "--settings".into(), "mine.json".into()];
        session_launch_with(&mut argv, "/canopy", &Integration::default());
        assert!(!argv.contains(&"--plugin-dir".into()), "the plugin travels in the environment");
        assert_eq!(argv.iter().filter(|s| *s == "--settings").count(), 1);
        let with_session = argv.clone();
        session_launch(&mut argv, "/canopy");
        assert_eq!(argv, with_session);
    }

    #[test]
    fn flag_argv_expands_inside_json_and_merges_like_run() {
        let mut entry: Entry = serde_json::from_value(json!({"run":["agent"],"flags":["--one"]})).unwrap();
        entry.over(serde_json::from_value(json!({"name":"Renamed"})).unwrap());
        assert_eq!(entry.flags, ["--one"]);
        entry.over(serde_json::from_value(json!({"run":["new"],"flags":["--two"]})).unwrap());
        assert_eq!(entry.run, ["new"]);
        assert_eq!(entry.flags, ["--two"]);
        TABLE.with(|t| t.borrow_mut().programs.insert("test-hook".into(), entry));
        let mut custom = vec!["new".into()];
        session_launch(&mut custom, "/tmp/canopy");
        assert_eq!(custom, ["new", "--two"]);
        TABLE.with(|t| t.borrow_mut().programs.insert("multi".into(), serde_json::from_value(json!({"run":["npx","agent"],"flags":["--flag","value"]})).unwrap()));
        let mut multi = vec!["npx".into(), "agent".into(), "rest".into()];
        session_launch(&mut multi, "/tmp/canopy");
        assert_eq!(multi, ["npx", "agent", "--flag", "value", "rest"]);
        TABLE.with(|t| { let mut t = t.borrow_mut(); t.programs.remove("test-hook"); t.programs.remove("multi"); });
        let mut argv = vec!["claude".into()];
        let env = session_launch(&mut argv, "/tmp/a'b \"app\"");
        assert!(env.iter().any(|(key, value)| key == "VISUAL" && value == "canopy edit"));
        let bundle = crate::skill::session_bundle().display().to_string();
        // The list is ':' separated and `canopy edit` is unix only, so a Windows drive letter is out of scope here.
        #[cfg(unix)]
        assert!(env.iter().any(|(key, value)| key == "CLAUDE_CODE_PLUGIN_DIRS" && value.split(':').next() == Some(bundle.as_str())));
        #[cfg(not(unix))]
        let _ = bundle;
        assert_eq!(argv[1], "--settings");
        let settings: Value = serde_json::from_str(argv.iter().skip_while(|arg| *arg != "--settings").nth(1).unwrap()).unwrap();
        assert_eq!(settings["statusLine"]["command"], format!("{} hook status", shell_quote("/tmp/a'b \"app\"", false)));
        let mut argv = vec!["codex".into()];
        session_launch(&mut argv, "/tmp/canopy");
        assert_eq!(argv[1], "-c");
        assert!(argv[2].starts_with("developer_instructions=\"You are running inside Canopy"));
        assert!(argv.iter().any(|arg| arg.contains("hooks.Stop=") && arg.contains("hook plan codex")));
        let once = argv.clone();
        session_launch(&mut argv, "/tmp/canopy");
        assert_eq!(argv, once, "Canopy hook args are idempotent");

        let mut with_user_override = vec!["codex".into(), "-c".into(), "model=fixture".into(), "-c".into(), "hooks.Stop=[{hooks=[]}]".into()];
        session_launch(&mut with_user_override, "/tmp/canopy");
        assert!(with_user_override.iter().any(|arg| arg.contains("hooks.Stop=") && arg.contains("hook plan codex")));
        assert!(with_user_override.iter().any(|arg| arg == "hooks.Stop=[{hooks=[]}]"));
    }

    #[test]
    fn integration_switches_and_the_trust_bypass() {
        let off = Integration { off: true, ..Integration::default() };
        let mut argv = vec!["codex".into()];
        assert!(session_launch_with(&mut argv, "/c", &off).is_empty());
        assert_eq!(argv, ["codex"], "integration off leaves the session alone");
        let codex_off = Integration { off_for: vec!["codex".into()], ..Integration::default() };
        session_launch_with(&mut argv, "/c", &codex_off);
        assert_eq!(argv, ["codex"]);
        assert!(!terminal_env_with(&Integration { off_for: vec!["claude".into()], ..Integration::default() }).iter().any(|(k, _)| k == "CLAUDE_CODE_PLUGIN_DIRS"));
        let bypass = Integration { bypass_trust: true, ..Integration::default() };
        let mut argv = vec!["codex".into(), "resume".into(), "abc".into()];
        session_launch_with(&mut argv, "/c", &bypass);
        session_launch_with(&mut argv, "/c", &bypass);
        assert_eq!(argv[1], "--dangerously-bypass-hook-trust", "global flags go before the subcommand");
        assert_eq!(argv.iter().filter(|a| *a == "--dangerously-bypass-hook-trust").count(), 1);
        assert_eq!(&argv[argv.len() - 2..], ["resume", "abc"]);
        let mut claude = vec!["claude".into()];
        session_launch_with(&mut claude, "/c", &bypass);
        assert!(!claude.contains(&"--dangerously-bypass-hook-trust".into()), "only agents that declare a bypass get one");
    }

    #[test]
    fn codex_hooks_render_as_toml_and_env_values_expand() {
        let hooks = json!({"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"'/a b/canopy' hook \"x\"","timeout":600}]}]});
        let text = format!("hooks = {}", toml_inline(&hooks["PreToolUse"]));
        let parsed: toml::Value = toml::from_str(&text).unwrap();
        assert_eq!(parsed["hooks"][0]["matcher"].as_str(), Some("Bash"));
        assert_eq!(parsed["hooks"][0]["hooks"][0]["command"].as_str(), Some("'/a b/canopy' hook \"x\""));
        assert_eq!(parsed["hooks"][0]["hooks"][0]["timeout"].as_integer(), Some(600));
        assert_eq!(env_value("{plugin}:{env:CANOPY_TEST_UNSET_VARIABLE}", "/p"), "/p");
        assert_eq!(env_value("{plugin}:{env:HOME}", "/p"), format!("/p:{}", std::env::var("HOME").unwrap()));
        assert_eq!(env_value("{other}", "/p"), "{other}");
    }

    #[test]
    fn editor_fields_merge_and_launch_prefers_cli() {
        let mut e: Entry = serde_json::from_value(json!({"open":["code"],"app":"Code","name":"Code"})).unwrap();
        e.over(serde_json::from_value(json!({"name":"Mine"})).unwrap());
        assert_eq!(e.open, ["code"]);
        assert_eq!(e.app.as_deref(), Some("Code"));
        e.over(serde_json::from_value(json!({"open":["custom","--reuse"],"app":"Custom"})).unwrap());
        assert_eq!(editor_argv(&e.open, e.app.as_deref(), true, true), Some(vec!["custom".into(), "--reuse".into()]));
        assert_eq!(editor_argv(&e.open, e.app.as_deref(), false, true), Some(vec!["/usr/bin/open".into(), "-a".into(), "Custom".into()]));
        assert_eq!(editor_argv(&e.open, e.app.as_deref(), false, false), None);
        assert_eq!(editor_argv(&[], None, false, true), None);
    }

    #[test]
    fn powershell_words_survive_quotes() {
        let words: Vec<String> = ["pi", "it's \u{2019}fine\u{2019}", "", "a  b"].map(String::from).to_vec();
        let line = powershell_line(&words);
        assert_eq!(line, "& 'pi' 'it''s \u{2019}\u{2019}fine\u{2019}\u{2019}' '' 'a  b'");
        assert_eq!(powershell_words(&line), Some(words));
    }

    #[test]
    fn powershell_checks_keep_command_names_literal() {
        let argv = installed_powershell(&["claude".into(), "missing'command; $x".into(), "O’Brien".into()]);
        assert_eq!(argv[..2], ["-NoLogo", "-Command"]);
        assert!(argv[2].contains("@('claude','missing''command; $x','O’’Brien')"));
        assert!(argv[2].contains("[Console]::OutputEncoding"));
    }

    #[cfg(windows)]
    #[test]
    fn powershell_finds_installed_commands() {
        let commands = ["cmd.exe".into(), "herdr_missing_agent_440".into()];
        let result = crate::mods::run_blocking("powershell.exe", &installed_powershell(&commands), None, std::time::Duration::from_secs(30));
        assert_eq!(installed_result(&commands, result).unwrap(), ["cmd.exe"]);
    }

    #[test]
    fn shell_names_use_the_executable_basename() {
        for (executable, name) in [
            ("zsh", "zsh"), ("-zsh", "zsh"), ("/bin/bash", "bash"),
            ("pwsh.exe", "pwsh"), ("cmd.exe", "cmd"), (r"C:\Windows\CMD.EXE", "cmd"), ("nu", "nu"),
        ] {
            let record = of(None, &[executable.into()]);
            assert_eq!(record["shell"], true, "{executable}");
            assert_eq!(record["name"], name, "{executable}");
            assert!(is_shell(executable), "{executable}");
        }
    }

    #[test]
    fn agents_shells_tools_and_what_interpreters_run() {
        assert_eq!(key(Some("claude-code"), &["/bin/zsh"]), "claude");
        assert_eq!(key(Some("grok-build"), &["/bin/zsh"]), "grok");
        assert_eq!(key(Some("dsh-tui"), &["/bin/zsh"]), "dsh-tui");
        assert_eq!(key(None, &["dsh-tui"]), "dsh-tui");
        assert_eq!(key(Some("newagent"), &[]), "agent");
        assert_eq!(key(None, &["/bin/zsh"]), "shell");
        assert_eq!(key(None, &["-zsh"]), "shell");
        assert_eq!(key(None, &["nvim", "x.rs"]), "nvim");
        assert_eq!(key(None, &["vi"]), "vim");
        assert_eq!(key(None, &["node", "/x/node_modules/.bin/vite", "dev"]), "vite");
        assert_eq!(key(None, &["npx", "vitest"]), "vitest");
        assert_eq!(key(None, &["node", "server.js"]), "node");
        assert_eq!(key(None, &["python3", "-m", "http.server", "8799"]), "python");
        assert_eq!(key(None, &["uv", "run", "pytest"]), "pytest");
        assert_eq!(key(None, &["env", "PATH=/home/me/Library/pnpm:/usr/bin", "claude"]), "claude");
        assert_eq!(key(None, &["mytool"]), "program");
        assert_eq!(key(None, &["/bin/zsh", "-ic", "\"$@\"; exec \"$0\" -i", "/bin/zsh", "vi", "x"]), "vim");
        assert_eq!(key(None, &["/usr/bin/fish", "-ic", "command $argv[2..]; exec $argv[1] -i", "/usr/bin/fish", "vi", "x"]), "vim");
        let line = powershell_line(&["codex".into(), "fix it".into()]);
        assert_eq!(key(None, &["pwsh.exe", "-NoExit", "-Command", &line]), "codex");
        assert_eq!(key(None, &[r"C:\Windows\powershell.exe"]), "shell");
    }

    #[cfg(unix)]
    #[test]
    fn installed_checks_functions_and_quoted_names_but_not_aliases() {
        let commands = ["issue57_function", "issue57_alias", "printf", "missing'command; false"].map(String::from);
        let line = installed_line(&commands, false);
        let out = std::process::Command::new("sh")
            .args(["-c", &format!("issue57_function() {{ :; }}; alias issue57_alias='printf alias'; {line}")])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(installed_result(&commands, Ok((0, String::from_utf8(out.stdout).unwrap(), String::new()))).unwrap(), ["issue57_function", "printf"]);
    }

    #[test]
    fn installed_check_failures_are_not_missing_agents() {
        let commands = ["claude".into()];
        assert_eq!(installed_result(&commands, Ok((0, "\nherdr-check-complete\n".into(), String::new()))).unwrap(), Vec::<String>::new());
        assert!(installed_result(&commands, Err("machine offline".into())).unwrap_err().contains("machine offline"));
        for (code, output) in [(1, "herdr-check-complete\n"), (0, ""), (0, "herdr-has:claude\n")] {
            assert!(installed_result(&commands, Ok((code, output.into(), "shell failed".into()))).is_err());
        }
    }

    #[test]
    fn every_entry_has_its_icon() {
        for (k, e) in t().programs {
            let icon = e.icon.unwrap_or_else(|| panic!("{k} has no icon"));
            let file = icon.strip_prefix("icons/").unwrap();
            assert!(DEFAULT_ICONS.iter().any(|(n, _)| *n == file), "{k}: {icon} not shipped");
        }
    }
}
