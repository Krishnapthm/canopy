//! Read installed agents' local usage when a usage surface opens.
use crate::programs::{Usage, UsageFormat};
use chrono::{DateTime, FixedOffset, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct Reading {
    pub agent: String,
    pub name: String,
    pub five_hour: Option<Limit>,
    pub week: Option<Limit>,
    pub tokens_today: u64,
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

/// Local calendar-day totals and the latest available plan limits.
pub fn readings() -> Vec<Reading> {
    let now = Local::now();
    crate::programs::usage_programs()
        .into_iter()
        .map(|(agent, name, usage)| {
            let mut scan = Scan::new(agent, name, now.date_naive());
            let today = scan.today;
            for (modified, path) in files(&usage, now.into()) {
                let older = DateTime::<Local>::from(modified).date_naive() < today;
                if older
                    && (matches!(usage.format, UsageFormat::ClaudeJsonl)
                        || scan.reading.as_of.is_some_and(|as_of| modified < as_of))
                {
                    break;
                }
                let read = (|| {
                    let mut reader = BufReader::new(File::open(&path)?);
                    let mut line = Vec::new();
                    while reader.read_until(b'\n', &mut line)? != 0 {
                        scan.line(usage.format, &line);
                        line.clear();
                    }
                    Ok::<_, io::Error>(())
                })();
                if let Err(error) = read {
                    read_error(&path, &error);
                }
            }
            if matches!(usage.format, UsageFormat::ClaudeJsonl) {
                let path = crate::mods::app_dir().join("usage/claude.json");
                match fs::read(&path) {
                    Ok(bytes) => {
                        if let Ok(cache) = serde_json::from_slice::<Cache>(&bytes) {
                            scan.reading.as_of = epoch(cache.as_of);
                            scan.reading.five_hour = cache.limits.five_hour.and_then(Window::limit);
                            scan.reading.week = cache.limits.seven_day.and_then(Window::limit);
                        }
                    }
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        read_error(&path, &error)
                    }
                    Err(_) => {}
                }
            }
            scan.reading
        })
        .collect()
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Tokens {
    #[serde(deserialize_with = "token_number")]
    input_tokens: u64,
    #[serde(deserialize_with = "token_number")]
    output_tokens: u64,
    #[serde(deserialize_with = "token_number")]
    cache_creation_input_tokens: u64,
    #[serde(deserialize_with = "token_number")]
    cache_read_input_tokens: u64,
    #[serde(deserialize_with = "token_number")]
    total_tokens: u64,
}

fn token_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    Ok(serde_json::Value::deserialize(d)?
        .as_u64()
        .unwrap_or_default())
}

impl Tokens {
    fn sum(&self) -> u64 {
        [
            self.input_tokens,
            self.output_tokens,
            self.cache_creation_input_tokens,
            self.cache_read_input_tokens,
        ]
        .into_iter()
        .fold(0, u64::saturating_add)
    }
}

#[derive(Deserialize)]
struct Assistant {
    #[serde(rename = "type")]
    kind: String,
    timestamp: DateTime<FixedOffset>,
    #[serde(rename = "requestId")]
    request: String,
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    id: String,
    usage: Tokens,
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
    info: Option<TokenInfo>,
    rate_limits: Option<CodexLimits>,
}

#[derive(Deserialize)]
struct TokenInfo {
    last_token_usage: Option<Tokens>,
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

struct Scan {
    reading: Reading,
    today: NaiveDate,
    claude: HashMap<(String, String), u64>,
}

impl Scan {
    fn new(agent: String, name: String, today: NaiveDate) -> Self {
        Self {
            reading: Reading {
                agent,
                name,
                five_hour: None,
                week: None,
                tokens_today: 0,
                as_of: None,
            },
            today,
            claude: HashMap::new(),
        }
    }

    fn line(&mut self, format: UsageFormat, bytes: &[u8]) {
        match format {
            UsageFormat::ClaudeJsonl => {
                let Ok(line) = serde_json::from_slice::<Assistant>(bytes) else {
                    return;
                };
                if line.kind != "assistant"
                    || line.timestamp.with_timezone(&Local).date_naive() != self.today
                {
                    return;
                }
                // Repeated snapshots can carry a later, larger output count for the same response.
                let count = line.message.usage.sum();
                let previous = self
                    .claude
                    .entry((line.message.id, line.request))
                    .or_default();
                self.reading.tokens_today = self
                    .reading
                    .tokens_today
                    .saturating_add(count.saturating_sub(*previous));
                *previous = (*previous).max(count);
            }
            UsageFormat::CodexRollout => {
                let Ok(line) = serde_json::from_slice::<Rollout>(bytes) else {
                    return;
                };
                if line.payload.kind != "token_count" {
                    return;
                }
                if line.timestamp.with_timezone(&Local).date_naive() == self.today
                    && let Some(last) = line.payload.info.and_then(|info| info.last_token_usage)
                {
                    // Per-event usage avoids importing yesterday's cumulative session total.
                    self.reading.tokens_today =
                        self.reading
                            .tokens_today
                            .saturating_add(if last.total_tokens > 0 {
                                last.total_tokens
                            } else {
                                last.sum()
                            });
                }
                let timestamp = line.timestamp.into();
                if self.reading.as_of.is_none_or(|latest| timestamp >= latest) {
                    self.reading.as_of = Some(timestamp);
                    let (primary, secondary) = line
                        .payload
                        .rate_limits
                        .map_or((None, None), |limits| (limits.primary, limits.secondary));
                    self.reading.five_hour = primary.and_then(Window::limit);
                    self.reading.week = secondary.and_then(Window::limit);
                }
            }
        }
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
        let mut configs: Vec<_> = environment_paths("CLAUDE_CONFIG_DIR")
            .map(|path| home_path(&path))
            .collect();
        if configs.is_empty() {
            configs.push(home_path("~/.claude"));
        }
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
    let settings = cwd
        .iter()
        .flat_map(|cwd| {
            [
                cwd.join(".claude/settings.local.json"),
                cwd.join(".claude/settings.json"),
            ]
        })
        .chain(configs.iter().map(|dir| dir.join("settings.json")));
    for path in settings {
        let settings_bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(anyhow::anyhow!("{}: {error}", path.display())),
        };
        let settings: Settings = serde_json::from_slice(&settings_bytes)
            .map_err(|error| anyhow::anyhow!("{}: {error}", path.display()))?;
        let Some(status) = settings.status_line else {
            continue;
        };
        if status.kind != "command" {
            continue;
        }
        if status
            .command
            .trim()
            .strip_suffix(" hook status")
            .is_some_and(|exe| {
                let exe = exe.trim().trim_matches(['\'', '"']);
                Path::new(exe)
                    .file_stem()
                    .is_some_and(|name| name == "canopy")
            })
        {
            break;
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
    pub fn summary(&self) -> String {
        let now = SystemTime::now();
        if let Some(limit) = [&self.five_hour, &self.week]
            .into_iter()
            .flatten()
            .find(|limit| limit.resets_at > now)
        {
            format!(
                "resets {}",
                DateTime::<Local>::from(limit.resets_at).format("%H:%M")
            )
        } else if let Some(as_of) = self
            .as_of
            .filter(|_| self.five_hour.is_some() || self.week.is_some())
        {
            format!(
                "as of {}",
                DateTime::<Local>::from(as_of).format("%b %-d, %H:%M")
            )
        } else {
            "tokens only".into()
        }
    }

    pub fn limit_label(&self, limit: &Limit) -> String {
        let percent = format!("{:.0}%", limit.used_percent);
        if limit.resets_at > SystemTime::now() {
            return percent;
        }
        match self.as_of {
            Some(time) => format!(
                "{percent} as of {}",
                DateTime::<Local>::from(time).format("%b %-d, %H:%M")
            ),
            None => percent,
        }
    }

    pub fn tokens(&self) -> String {
        match self.tokens_today {
            n @ 0..=999 => n.to_string(),
            n @ 1000..=999_499 => format!("{:.0}K", n as f64 / 1000.),
            n => format!("{:.1}M", n as f64 / 1_000_000.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn fixture(text: &str, format: UsageFormat) -> Scan {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let timestamp = |day: NaiveDate, hour, minute, second| {
            Local
                .from_local_datetime(&day.and_hms_opt(hour, minute, second).unwrap())
                .earliest()
                .unwrap()
                .to_rfc3339()
        };
        let text = text
            .replace(
                "YESTERDAY",
                &timestamp(today.pred_opt().unwrap(), 23, 59, 59),
            )
            .replace("TODAY", &timestamp(today, 0, 0, 0))
            .replace("LATER", &timestamp(today, 12, 0, 0));
        let mut scan = Scan::new("fixture".into(), "Fixture".into(), today);
        for line in text.lines() {
            scan.line(format, line.as_bytes());
        }
        scan
    }

    #[test]
    fn claude_counts_unique_responses_since_local_midnight() {
        let scan = fixture(
            include_str!("../tests/fixtures/usage/claude.jsonl"),
            UsageFormat::ClaudeJsonl,
        );
        assert_eq!(scan.reading.tokens_today, 33);
    }

    #[test]
    fn codex_counts_incremental_usage_and_reads_latest_windows() {
        let scan = fixture(
            include_str!("../tests/fixtures/usage/codex.jsonl"),
            UsageFormat::CodexRollout,
        );
        assert_eq!(scan.reading.tokens_today, 175);
        let short = scan.reading.five_hour.unwrap();
        assert_eq!(short.used_percent, 34.);
        assert_eq!(
            short.resets_at,
            UNIX_EPOCH + Duration::from_secs(1780000000)
        );
        assert_eq!(scan.reading.week.unwrap().used_percent, 61.);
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
