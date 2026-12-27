//! Read installed agents' local usage when a usage surface opens.
use crate::programs::{Usage, UsageFormat};
use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Width of a usage surface: the menu bar dropdown and the in-app popup match.
pub const WIDTH: f32 = 262.;

pub struct Reading {
    pub agent: String,
    pub name: String,
    pub five_hour: Option<Limit>,
    pub week: Option<Limit>,
    pub as_of: Option<SystemTime>,
}

pub struct Limit {
    pub used_percent: f32,
    pub resets_at: SystemTime,
}

fn home_path(path: &str) -> PathBuf {
    path.strip_prefix("~/").map_or_else(
        || PathBuf::from(path),
        |tail| crate::mods::home().join(tail),
    )
}

fn environment_paths(name: &str) -> impl Iterator<Item = String> {
    std::env::var(name).ok().into_iter().flat_map(|value| {
        value
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    })
}

// Manifest globs accept a leading ${ENV} or ${ENV:-fallback}, and ~/.
fn patterns(pattern: &str) -> Vec<String> {
    let Some((variable, suffix)) = pattern.strip_prefix("${").and_then(|p| p.split_once('}'))
    else {
        return vec![pattern.strip_prefix("~/").map_or_else(
            || pattern.to_owned(),
            |suffix| {
                format!(
                    "{}/{suffix}",
                    glob::Pattern::escape(&crate::mods::home().to_string_lossy())
                )
            },
        )];
    };
    let (name, fallback) = variable.split_once(":-").unwrap_or((variable, ""));
    let mut roots: Vec<_> = environment_paths(name).collect();
    if roots.is_empty() && !fallback.is_empty() {
        roots.push(fallback.into());
    }
    roots
        .into_iter()
        .map(|root| {
            let root = home_path(&root);
            format!("{}{suffix}", glob::Pattern::escape(&root.to_string_lossy()))
        })
        .collect()
}

fn files(usage: &Usage, now: SystemTime) -> Vec<(SystemTime, PathBuf)> {
    let cutoff = now - Duration::from_secs(7 * 24 * 60 * 60);
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for pattern in usage.logs.iter().flat_map(|pattern| patterns(pattern)) {
        let paths = match glob::glob(&pattern) {
            Ok(paths) => paths,
            Err(error) => {
                tracing::warn!("Invalid usage glob {pattern}: {error}");
                continue;
            }
        };
        for entry in paths {
            let path = match entry {
                Ok(path) => path,
                Err(error) => {
                    read_error(error.path(), error.error());
                    continue;
                }
            };
            match path
                .metadata()
                .and_then(|meta| Ok((meta.is_file(), meta.modified()?)))
            {
                Ok((true, modified)) if modified >= cutoff => {
                    let identity = path.canonicalize().unwrap_or_else(|_| path.clone());
                    if seen.insert(identity) {
                        files.push((modified, path));
                    }
                }
                Err(error) if error.kind() != io::ErrorKind::NotFound => read_error(&path, &error),
                _ => {}
            }
        }
    }
    files.sort_unstable_by(|a, b| b.cmp(a));
    files
}

fn read_error(path: &Path, error: &io::Error) {
    crate::mods::request(crate::mods::Request::OpenOverlay {
        id: crate::mods::new_overlay_id(),
        spec: serde_json::json!({"kind":"toast","notification":{
            "title":"Could not read usage log","body":format!("{}: {error}", path.display()),"level":"error",
            "action":{"name":"preview.open","args":{"path":path.to_string_lossy()}}
        }}),
    });
}

/// The latest plan limits each installed agent left on disk.
pub fn readings() -> Vec<Reading> { readings_of(crate::programs::usage_programs()) }

/// `readings` for programs found earlier, so that it can run off the UI thread, whose programs
/// table no other thread has.
pub fn readings_of(programs: Vec<(String, String, Usage)>) -> Vec<Reading> {
    programs
        .into_iter()
        .map(|(agent, name, usage)| {
            let mut reading = Reading { agent, name, five_hour: None, week: None, as_of: None };
            match usage.format {
                UsageFormat::ClaudeJsonl => read_claude_cache(&mut reading),
                UsageFormat::CodexRollout => read_codex_logs(&mut reading, &usage),
            }
            reading
        })
        .collect()
}

// Claude reports limits only to its status line, which `hook_status` saves here.
fn read_claude_cache(reading: &mut Reading) {
    let path = crate::mods::app_dir().join("usage/claude.json");
    match fs::read(&path) {
        Ok(bytes) => {
            if let Ok(cache) = serde_json::from_slice::<Cache>(&bytes) {
                reading.as_of = epoch(cache.as_of);
                reading.five_hour = cache.limits.five_hour.and_then(Window::limit);
                reading.week = cache.limits.seven_day.and_then(Window::limit);
            }
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => read_error(&path, &error),
        Err(_) => {}
    }
}

// Newest files first; stop once a file is older than the newest limits found.
fn read_codex_logs(reading: &mut Reading, usage: &Usage) {
    for (modified, path) in files(usage, SystemTime::now()) {
        if reading.as_of.is_some_and(|as_of| modified < as_of) {
            break;
        }
        let read = (|| {
            let mut reader = BufReader::new(File::open(&path)?);
            let mut line = Vec::new();
            while reader.read_until(b'\n', &mut line)? != 0 {
                codex_line(reading, &line);
                line.clear();
            }
            Ok::<_, io::Error>(())
        })();
        if let Err(error) = read {
            read_error(&path, &error);
        }
    }
}

fn codex_line(reading: &mut Reading, bytes: &[u8]) {
    let Ok(line) = serde_json::from_slice::<Rollout>(bytes) else {
        return;
    };
    let Some(limits) = line.payload.rate_limits.filter(|_| line.payload.kind == "token_count") else {
        return;
    };
    let timestamp = line.timestamp.into();
    if reading.as_of.is_none_or(|latest| timestamp >= latest) {
        reading.as_of = Some(timestamp);
        reading.five_hour = limits.primary.and_then(Window::limit);
        reading.week = limits.secondary.and_then(Window::limit);
    }
}

#[derive(Deserialize)]
struct Rollout {
    timestamp: DateTime<FixedOffset>,
    payload: Event,
}

#[derive(Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    rate_limits: Option<CodexLimits>,
}

#[derive(Deserialize)]
struct CodexLimits {
    primary: Option<Window>,
    secondary: Option<Window>,
}

#[derive(Deserialize, Serialize)]
struct Window {
    #[serde(rename = "used_percentage", alias = "used_percent")]
    used: Option<f32>,
    resets_at: Option<u64>,
}

fn epoch(seconds: u64) -> Option<SystemTime> {
    Some(DateTime::from_timestamp(i64::try_from(seconds).ok()?, 0)?.into())
}

impl Window {
    fn limit(self) -> Option<Limit> {
        Some(Limit {
            used_percent: self.used?.clamp(0., 100.),
            resets_at: epoch(self.resets_at?)?,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct ClaudeLimits {
    five_hour: Option<Window>,
    seven_day: Option<Window>,
}

#[derive(Deserialize, Serialize)]
struct Cache {
    #[serde(flatten)]
    limits: ClaudeLimits,
    as_of: u64,
}

#[derive(Deserialize)]
struct Status {
    workspace: Option<Workspace>,
    cwd: Option<PathBuf>,
    rate_limits: Option<ClaudeLimits>,
}

#[derive(Deserialize)]
struct Workspace {
    current_dir: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Settings {
    #[serde(rename = "statusLine")]
    status_line: Option<StatusCommand>,
}

#[derive(Deserialize)]
struct StatusCommand {
    #[serde(rename = "type")]
    kind: String,
    command: String,
}

impl StatusCommand {
    fn is_canopy(&self) -> bool {
        self.kind == "command"
            && self
                .command
                .trim()
                .strip_suffix(" hook status")
                .is_some_and(|exe| {
                    Path::new(exe.trim().trim_matches(['\'', '"']))
                        .file_stem()
                        .is_some_and(|name| name.eq_ignore_ascii_case("canopy"))
                })
    }
}

#[derive(Deserialize, Serialize)]
struct StatusLineBackup {
    original: Value,
}

fn claude_configs() -> impl Iterator<Item = PathBuf> {
    let mut configs = environment_paths("CLAUDE_CONFIG_DIR").peekable();
    let fallback = configs.peek().is_none().then(|| "~/.claude".to_owned());
    configs.chain(fallback).map(|path| home_path(&path))
}

fn statusline_backup(app_dir: &Path) -> PathBuf {
    app_dir.join("usage/claude-statusline.json")
}

fn claude_settings(path: &Path) -> anyhow::Result<Map<String, Value>> {
    let read = || -> anyhow::Result<_> {
        match fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Map::new()),
            Err(error) => Err(error.into()),
        }
    };
    read().map_err(|error| anyhow::anyhow!("{}: {error}", path.display()))
}

fn canopy_status_line(settings: &Map<String, Value>) -> bool {
    settings
        .get("statusLine")
        .and_then(|value| StatusCommand::deserialize(value).ok())
        .is_some_and(|status| status.is_canopy())
}

/// Point Claude's user status line at Canopy so every Claude session reports its plan limits.
/// Runs at startup. An isolated app home (tests, the dev window) leaves the person's Claude settings alone.
#[cfg_attr(test, allow(dead_code))] // only the app build uses it
pub fn track_claude_limits() -> anyhow::Result<()> {
    let claude = crate::programs::usage_programs()
        .iter()
        .any(|(_, _, usage)| matches!(usage.format, UsageFormat::ClaudeJsonl));
    if !claude || crate::mods::app_env("HOME").is_some() {
        return Ok(());
    }
    let path = claude_configs()
        .next()
        .expect("Claude config fallback")
        .join("settings.json");
    let exe = std::env::current_exe()?;
    let exe = exe
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("Canopy's executable path is not UTF-8"))?;
    install_status_line(&path, &crate::mods::app_dir(), exe)
}

// The person's own status line is kept in the backup, and `hook_status` still runs it.
fn install_status_line(path: &Path, app_dir: &Path, exe: &str) -> anyhow::Result<()> {
    let mut settings = claude_settings(path)?;
    let command = format!("{} hook status", crate::programs::shell_quote(exe, false));
    if canopy_status_line(&settings) {
        let status = &mut settings["statusLine"];
        if status["command"] == command.as_str() {
            return Ok(());
        }
        // Canopy moved or was reinstalled: follow it, keeping the person's backup.
        status["command"] = command.into();
    } else {
        let original = settings.get("statusLine").cloned().unwrap_or(Value::Null);
        let mut status = json!({"type": "command", "command": command});
        if let Some(padding) = original.get("padding") {
            status["padding"] = padding.clone();
        }
        settings.insert("statusLine".into(), status);
        let backup = statusline_backup(app_dir);
        fs::create_dir_all(backup.parent().expect("usage directory"))?;
        crate::persist::write_atomic(&backup, serde_json::to_vec(&StatusLineBackup { original })?)
            .map_err(|error| anyhow::anyhow!("{}: {error}", backup.display()))?;
    }
    fs::create_dir_all(path.parent().expect("settings directory"))?;
    crate::persist::write_atomic(path, serde_json::to_vec_pretty(&settings)?)
        .map_err(|error| anyhow::anyhow!("{}: {error}", path.display()))
}

fn read_statusline_backup(path: &Path) -> anyhow::Result<Option<StatusLineBackup>> {
    let read = || -> anyhow::Result<_> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    };
    read().map_err(|error| anyhow::anyhow!("{}: {error}", path.display()))
}

/// Save the limits Claude supplied, then forward its original input to the user's status line.
pub fn hook_status() {
    const MAX_INPUT: u64 = 512 * 1024;
    if std::env::var_os("CANOPY_STATUS_CHAIN").is_some() {
        return;
    }
    let result = (|| -> anyhow::Result<()> {
        let mut bytes = Vec::new();
        io::stdin().take(MAX_INPUT + 1).read_to_end(&mut bytes)?;
        anyhow::ensure!(
            bytes.len() as u64 <= MAX_INPUT,
            "status input exceeds 512 KiB"
        );
        let configs: Vec<_> = claude_configs().collect();
        forward_status(&bytes, &crate::mods::app_dir(), &configs, &mut io::stdout())
    })();
    if let Err(error) = result {
        eprintln!("Canopy status hook: {error}");
    }
}

fn forward_status(
    bytes: &[u8],
    app_dir: &Path,
    configs: &[PathBuf],
    output: &mut impl Write,
) -> anyhow::Result<()> {
    let payload: Status = serde_json::from_slice(bytes)?;
    let saved = if let Some(limits) = payload.rate_limits {
        let cache = Cache {
            limits,
            as_of: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        };
        let dir = app_dir.join("usage");
        fs::create_dir_all(&dir).and_then(|_| {
            crate::persist::write_atomic(&dir.join("claude.json"), serde_json::to_vec(&cache)?)
        })
    } else {
        Ok(())
    };
    let cwd = payload
        .workspace
        .and_then(|workspace| workspace.current_dir)
        .or(payload.cwd);
    let project_settings = cwd
        .iter()
        .flat_map(|cwd| {
            [
                cwd.join(".claude/settings.local.json"),
                cwd.join(".claude/settings.json"),
            ]
        })
        .map(|path| (path, false));
    let user_settings = configs.iter().map(|dir| (dir.join("settings.json"), true));
    for (path, user) in project_settings.chain(user_settings) {
        let settings_bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(anyhow::anyhow!("{}: {error}", path.display())),
        };
        let settings: Settings = serde_json::from_slice(&settings_bytes)
            .map_err(|error| anyhow::anyhow!("{}: {error}", path.display()))?;
        let Some(mut status) = settings.status_line else {
            continue;
        };
        if status.is_canopy() {
            if !user {
                break;
            }
            let Some(backup) = read_statusline_backup(&statusline_backup(app_dir))? else {
                break;
            };
            let Ok(original) = StatusCommand::deserialize(&backup.original) else {
                break;
            };
            if original.is_canopy() {
                break;
            }
            status = original;
        }
        if status.kind != "command" {
            continue;
        }
        let mut command = crate::spawn::command("sh");
        command
            .args(["-c", &status.command])
            .env("CANOPY_STATUS_CHAIN", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let Some(cwd) = &cwd {
            command.current_dir(cwd);
        }
        let mut child = command.spawn()?;
        // Write concurrently so a command that writes before consuming stdin cannot deadlock.
        std::thread::scope(|scope| -> anyhow::Result<()> {
            let mut stdin = child.stdin.take().expect("piped status stdin");
            let writer = scope.spawn(move || stdin.write_all(bytes));
            let result = child.wait_with_output()?;
            match writer.join().expect("status stdin writer") {
                Err(error) if error.kind() != io::ErrorKind::BrokenPipe => return Err(error.into()),
                _ => {}
            }
            output.write_all(&result.stdout)?;
            anyhow::ensure!(
                result.status.success(),
                "status line from {} exited with {}",
                path.display(),
                result.status
            );
            Ok(())
        })?;
        break;
    }
    Ok(saved?)
}

impl Reading {
    /// Whether the 5-hour or the weekly limit is used up and has not reset yet (a reading keeps
    /// its last value after the reset, so a past reset says nothing).
    pub fn exhausted(&self, now: SystemTime) -> bool {
        [&self.five_hour, &self.week].into_iter().flatten().any(|l| l.used_percent >= 100. && l.resets_at > now)
    }
}

/// Whether `agent`'s plan limit is used up, from what its CLI left on disk. Reads files: call it
/// off the UI thread, and only when a turn ends, never on a timer.
pub fn agent_exhausted(agent: &str) -> bool {
    let now = SystemTime::now();
    readings().iter().any(|r| r.agent == agent && r.exhausted(now))
}

/// One limit as both usage surfaces show it: `5-hour limit`, `Resets 3h`, `33%`.
pub struct LimitRow {
    pub title: &'static str,
    pub percent: f32,
    pub value: String,
    pub reset: String,
}

impl Reading {
    /// What to say while no limits are known yet.
    pub fn hint(&self) -> Option<String> {
        (self.five_hour.is_none() && self.week.is_none())
            .then(|| format!("Limits appear after your next {} reply", self.name))
    }

    /// The limit nearest to its end, in percent.
    pub fn most_used(&self) -> Option<f32> {
        [&self.five_hour, &self.week].into_iter().flatten().map(|limit| limit.used_percent).reduce(f32::max)
    }

    pub fn limits(&self) -> Vec<LimitRow> {
        let now = SystemTime::now();
        [("5-hour limit", &self.five_hour), ("Weekly limit", &self.week)]
            .into_iter()
            .filter_map(|(title, limit)| {
                let limit = limit.as_ref()?;
                Some(LimitRow {
                    title,
                    percent: limit.used_percent,
                    value: format!("{:.0}%", limit.used_percent),
                    reset: reset_text(limit.resets_at, now),
                })
            })
            .collect()
    }
}

// Short like the macOS menu bar: `Resets 25m`, `Resets 3h`, `Resets 4d`. A past reset keeps its last reading.
fn reset_text(at: SystemTime, now: SystemTime) -> String {
    match at.duration_since(now) {
        Ok(ahead) => format!("Resets {}", span(ahead)),
        Err(_) => "Reset".into(),
    }
}

/// When the newest reading was taken, for the Refresh row's tag: `Updated just now`, `Updated 3h ago`.
pub fn updated_text(readings: &[Reading]) -> Option<String> {
    let newest = readings.iter().filter_map(|reading| reading.as_of).max()?;
    let ago = SystemTime::now().duration_since(newest).unwrap_or_default();
    Some(if ago < Duration::from_secs(60) { "Updated just now".into() } else { format!("Updated {} ago", span(ago)) })
}

// The largest whole unit, at least a minute: `25m`, `3h`, `4d`.
fn span(duration: Duration) -> String {
    let minutes = (duration.as_secs() / 60).max(1);
    match minutes {
        ..60 => format!("{minutes}m"),
        ..1440 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};
    use serde_json::json;

    fn codex_fixture(text: &str) -> Reading {
        let mut reading = Reading { agent: "codex".into(), name: "Codex".into(), five_hour: None, week: None, as_of: None };
        let at = |hour| Local.with_ymd_and_hms(2026, 11, 18, hour, 0, 0).unwrap().to_rfc3339();
        let text = text.replace("YESTERDAY", &at(0)).replace("TODAY", &at(1)).replace("LATER", &at(12));
        for line in text.lines() {
            codex_line(&mut reading, line.as_bytes());
        }
        reading
    }

    #[test]
    fn a_limit_is_used_up_only_until_it_resets() {
        let now = SystemTime::now();
        let hour = Duration::from_secs(3600);
        let limit = |used_percent, resets_at| Some(Limit { used_percent, resets_at });
        let reading = |five_hour, week| Reading { agent: "claude".into(), name: "Claude".into(), five_hour, week, as_of: None };
        assert!(reading(limit(100., now + hour), None).exhausted(now));
        assert!(reading(limit(40., now + hour), limit(120., now + hour)).exhausted(now));
        assert!(!reading(limit(99., now + hour), None).exhausted(now));
        assert!(!reading(limit(100., now - hour), None).exhausted(now), "the reset has passed");
        assert!(!reading(None, None).exhausted(now));
    }

    #[test]
    fn codex_reads_the_latest_windows() {
        let reading = codex_fixture(include_str!("../tests/fixtures/usage/codex.jsonl"));
        let short = reading.five_hour.unwrap();
        assert_eq!(short.used_percent, 34.);
        assert_eq!(short.resets_at, UNIX_EPOCH + Duration::from_secs(1780000000));
        assert_eq!(reading.week.unwrap().used_percent, 61.);
    }

    #[test]
    fn reset_text_says_the_largest_whole_unit() {
        let now = SystemTime::now();
        let at = |secs| now + Duration::from_secs(secs);
        assert_eq!(reset_text(at(25 * 60 + 30), now), "Resets 25m");
        assert_eq!(reset_text(at(3 * 3600 + 40 * 60), now), "Resets 3h");
        assert_eq!(reset_text(at(4 * 86400 + 20 * 3600), now), "Resets 4d");
        assert_eq!(reset_text(at(10), now), "Resets 1m");
        assert_eq!(reset_text(now - Duration::from_secs(60), now), "Reset");
    }

    fn with_claude_settings(f: impl FnOnce(&Path, &Path)) {
        let dir = std::env::temp_dir().join(format!(
            "canopy-claude-settings-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        fs::create_dir(&dir).unwrap();
        f(&dir.join("settings.json"), &dir.join("app"));
        fs::remove_dir_all(dir).unwrap();
    }

    const CANOPY_EXE: &str = "/tmp/Canopy's app/Canopy";

    #[test]
    fn install_keeps_the_original_and_follows_a_moved_app() {
        for original in [
            Some(br#"{"z":true,"statusLine":{"type":"command","command":"cat","padding":2},"a":1}"#.as_slice()),
            None,
        ] {
            with_claude_settings(|path, app| {
                if let Some(original) = original {
                    fs::write(path, original).unwrap();
                }
                let before = claude_settings(path).unwrap();
                install_status_line(path, app, CANOPY_EXE).unwrap();
                let installed = claude_settings(path).unwrap();
                assert!(canopy_status_line(&installed));
                if original.is_some() {
                    assert_eq!(installed.keys().map(String::as_str).collect::<Vec<_>>(), ["z", "statusLine", "a"]);
                    assert_eq!(installed["statusLine"]["padding"], 2);
                }
                let backup = || read_statusline_backup(&statusline_backup(app)).unwrap().unwrap().original;
                assert_eq!(backup(), before.get("statusLine").cloned().unwrap_or(Value::Null));

                install_status_line(path, app, "/Applications/Canopy.app/Contents/MacOS/Canopy").unwrap();
                let moved = claude_settings(path).unwrap();
                assert!(moved["statusLine"]["command"].as_str().unwrap().contains("/Applications/Canopy.app/"));
                assert_eq!(backup(), before.get("statusLine").cloned().unwrap_or(Value::Null));
            });
        }
    }

    #[test]
    fn install_refuses_invalid_json() {
        with_claude_settings(|path, app| {
            fs::write(path, b"{").unwrap();
            let error = install_status_line(path, app, CANOPY_EXE).unwrap_err();
            assert!(error.to_string().contains(&path.display().to_string()));
            assert_eq!(fs::read(path).unwrap(), b"{");
            assert!(!statusline_backup(app).exists());
        });
    }

    #[test]
    #[cfg(unix)]
    fn status_forwards_backed_up_user_command_after_project_settings() {
        with_claude_settings(|path, app| {
            fs::write(
                path,
                br#"{"statusLine":{"type":"command","command":"cat"}}"#,
            )
            .unwrap();
            install_status_line(path, app, CANOPY_EXE).unwrap();
            let user_dir = path.parent().unwrap();
            let configs = [user_dir.to_path_buf()];
            let mut output = Vec::new();
            forward_status(b" {}\n", app, &configs, &mut output).unwrap();
            assert_eq!(output, b" {}\n");

            fs::create_dir(user_dir.join(".claude")).unwrap();
            fs::write(
                user_dir.join(".claude/settings.json"),
                br#"{"statusLine":{"type":"command","command":"printf project"}}"#,
            )
            .unwrap();
            let bytes = serde_json::to_vec(&json!({"cwd": user_dir})).unwrap();
            output.clear();
            forward_status(&bytes, app, &configs, &mut output).unwrap();
            assert_eq!(output, b"project");
        });
    }

    #[test]
    fn empty_readings_say_when_limits_appear() {
        let reading = codex_fixture("");
        assert_eq!(reading.hint().as_deref(), Some("Limits appear after your next Codex reply"));
        assert!(reading.limits().is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn status_writes_cache_and_forwards_identical_input() {
        let dir = std::env::temp_dir().join(format!("canopy-usage-hook-{}", std::process::id()));
        let workspace = dir.join("workspace");
        fs::create_dir_all(workspace.join(".claude")).unwrap();
        fs::write(
            workspace.join(".claude/settings.local.json"),
            br#"{"statusLine":{"type":"command","command":"cat"}}"#,
        )
        .unwrap();
        let app = dir.join("app");
        let payload = json!({
            "workspace": {"current_dir": workspace},
            "rate_limits": {"five_hour":{"used_percentage":12.5,"resets_at":1780000000}}
        });
        let bytes = format!(" \n{}\n", serde_json::to_string_pretty(&payload).unwrap());
        let mut output = Vec::new();
        forward_status(bytes.as_bytes(), &app, &[], &mut output).unwrap();
        let cache: Cache =
            serde_json::from_slice(&fs::read(app.join("usage/claude.json")).unwrap()).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(output, bytes.as_bytes());
        assert!(cache.as_of > 0);
        assert_eq!(cache.limits.five_hour.unwrap().used, Some(12.5));
    }
}
