//! Agent plan hooks and the typed request they send to the window.
use crate::comments::{AgentAddr, Revision};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a plan editor, and a Codex review, is held.
pub(crate) const WAIT: Duration = Duration::from_secs(300);

/// Where the lines `new` changed are: the byte offset of the first difference and the
/// ranges of the lines `old` did not have (none when lines were only removed). `None` when
/// nothing differs. Moved lines are not marked.
pub(crate) fn changed_lines(old: &str, new: &str) -> Option<(usize, Vec<std::ops::Range<usize>>)> {
    let mut left = std::collections::HashMap::<&str, usize>::new();
    for line in old.lines() {
        *left.entry(line.trim_end()).or_default() += 1;
    }
    let (mut marks, mut moved, mut at) = (Vec::new(), None, 0);
    let mut before = old.lines();
    for raw in new.split_inclusive('\n') {
        let line = raw.trim_end();
        if before.next().map(str::trim_end) != Some(line) {
            moved.get_or_insert(at);
        }
        match left.get_mut(line) {
            Some(count) if *count > 0 => *count -= 1,
            _ if !line.is_empty() => marks.push(at..at + line.len()),
            _ => {}
        }
        at += raw.len();
    }
    if before.next().is_some() {
        moved.get_or_insert(at);
    }
    let first = marks.first().map(|mark: &std::ops::Range<usize>| mark.start).or(moved)?;
    Some((first, marks))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ReviewId(pub(crate) u64);

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct SessionId(String);

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Harness {
    #[default]
    Claude,
    Codex,
}

impl Harness {
    /// How long a review waits for the user. Claude shows its own chooser meanwhile and says when
    /// that answered (`plan.answered`), so its review lasts as long as the hook may run: the
    /// `timeout` in programs.json. Codex shows its chooser only once its hook ends.
    pub(crate) fn wait(self) -> Duration {
        match self {
            Self::Claude => Duration::from_secs(345_600),
            Self::Codex => WAIT,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Request {
    #[serde(default)]
    pub(crate) harness: Harness,
    /// The proven terminal the agent runs in. None for a Claude background session: Claude's
    /// daemon hosts it, so no terminal owns it. Its decision still returns through the hook.
    pub(crate) terminal: Option<AgentAddr>,
    /// The session's folder, which picks the space when there is no terminal.
    pub(crate) folder: Option<PathBuf>,
    pub(crate) session_id: SessionId,
    pub(crate) path: PathBuf,
    pub(crate) sha256: Revision,
}

#[derive(Deserialize, Serialize)]
pub struct EditRequest {
    /// An existing Markdown file outside the temp folder: any agent's plan. Other files, such as a
    /// commit message or an agent's temporary prompt draft, stay in the person's own editor.
    #[serde(default, alias = "claude_plan")]
    pub(crate) plan: bool,
    pub(crate) terminal: AgentAddr,
    pub(crate) path: PathBuf,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub(crate) enum Decision {
    Approve {
        plan: String,
        /// Older windows send no mode; manual matches Claude's safest approve option.
        #[serde(default)]
        mode: crate::settings::PlanApprove,
    },
    Changes { message: String },
    Cancel,
}

/// Only intercept Claude's interactive ExitPlanMode permission request. Unknown hook events
/// remain untouched so installing this command cannot change other Claude behavior.
pub(crate) fn claude_request(payload: &Value, terminal: Option<&str>) -> Result<Option<Request>, String> {
    if payload["hook_event_name"].as_str() != Some("PermissionRequest")
        || payload["tool_name"].as_str() != Some("ExitPlanMode")
    {
        return Ok(None);
    }
    if terminal.is_some_and(|id| !crate::caller::valid_id(id)) {
        return Err("HC_TERMINAL_ID is missing or invalid".into());
    }
    let path = payload["tool_input"]["planFilePath"]
        .as_str()
        .filter(|p| Path::new(p).is_absolute())
        .ok_or("ExitPlanMode has no absolute planFilePath")?;
    let path = Path::new(path)
        .canonicalize()
        .map_err(|e| format!("cannot open plan file: {e}"))?;
    let session_id = payload["session_id"]
        .as_str()
        .filter(|id| crate::caller::valid_id(id))
        .ok_or("ExitPlanMode has no valid session_id")?;
    let plan = payload["tool_input"]["plan"]
        .as_str()
        .ok_or("ExitPlanMode has no plan")?;
    let bytes = std::fs::read(&path).unwrap_or_else(|_| plan.as_bytes().to_vec());
    Ok(Some(Request {
        harness: Harness::Claude,
        terminal: terminal.map(|id| AgentAddr(id.to_owned())),
        folder: payload["cwd"].as_str().map(PathBuf::from),
        session_id: SessionId(session_id.to_owned()),
        path,
        sha256: Revision::from_bytes(&bytes),
    }))
}

const CODEX_TRANSCRIPT_LIMIT: u64 = 64 * 1024 * 1024;

/// Reads only assistant proposals after this turn's task_started marker. Codex's visible
/// `last_assistant_message` is null in Plan Mode, so the transcript is the source of truth.
fn codex_proposal(payload: &Value) -> Result<Option<(SessionId, String)>, String> {
    if let Some(message) = payload["last_assistant_message"].as_str()
        && !message.contains("<proposed_plan>")
    {
        return Ok(None);
    }
    let session = payload["session_id"].as_str().filter(|id| crate::caller::valid_id(id))
        .ok_or("Stop has no valid session_id")?;
    let turn = payload["turn_id"].as_str().filter(|id| crate::caller::valid_id(id))
        .ok_or("Stop has no valid turn_id")?;
    let transcript = payload["transcript_path"].as_str().filter(|p| Path::new(p).is_absolute())
        .ok_or("Stop has no absolute transcript_path")?;
    let transcript = Path::new(transcript).canonicalize().map_err(|e| format!("cannot open Codex transcript: {e}"))?;
    let metadata = std::fs::metadata(&transcript).map_err(|e| format!("cannot read Codex transcript: {e}"))?;
    if !metadata.is_file() || metadata.len() > CODEX_TRANSCRIPT_LIMIT {
        return Err("Codex transcript is not a supported file size".into());
    }
    let mut text = String::new();
    std::fs::File::open(transcript).map_err(|e| format!("cannot read Codex transcript: {e}"))?
        .take(CODEX_TRANSCRIPT_LIMIT + 1).read_to_string(&mut text)
        .map_err(|e| format!("cannot read Codex transcript: {e}"))?;
    let mut in_turn = false;
    let mut proposal = None;
    for line in text.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else { continue };
        let event = record.get("payload").unwrap_or(&record);
        if record["type"] == "event_msg" && event["type"] == "task_started" {
            in_turn = event["turn_id"].as_str() == Some(turn);
            continue;
        }
        if !in_turn || record["type"] != "response_item" { continue; }
        let item = record.get("payload").unwrap_or(&record);
        if item["type"] != "message" || item["role"] != "assistant" { continue; }
        let body = item["content"].as_array().into_iter().flatten()
            .filter(|part| part["type"] == "output_text" || part["type"] == "text")
            .filter_map(|part| part["text"].as_str()).collect::<String>();
        if let Some(start) = body.rfind("<proposed_plan>") {
            if let Some(end) = body[start..].find("</proposed_plan>") {
                let plan = body[start + "<proposed_plan>".len()..start + end].trim();
                if !plan.is_empty() { proposal = Some(plan.to_owned()); }
            }
        }
    }
    Ok(proposal.map(|plan| (SessionId(session.to_owned()), plan)))
}

/// Stores an app-owned review copy with private permissions. Its content hash in the name
/// makes repeated Stop events for the same proposal idempotent while edited proposals get a new path.
#[cfg(unix)]
fn codex_snapshot_at(root: &Path, terminal: &str, session: &SessionId, turn: &str, plan: &str) -> Result<Option<PathBuf>, String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::io::Write;
    let dir = root.join("plans").join(terminal);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create plan folder: {e}"))?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| format!("cannot secure plan folder: {e}"))?;
    let revision = format!("{:x}", sha2::Sha256::digest(plan.as_bytes()));
    let path = dir.join(format!("{}-{turn}-{revision}.md", session.0));
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => return Err("plan snapshot path is not a regular file".into()),
        Ok(_) if std::fs::read_to_string(&path).is_ok_and(|old| old == plan) => return Ok(None),
        Ok(_) => return Err("plan snapshot already exists with different content".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot inspect plan snapshot: {e}")),
    }
    let temp = dir.join(format!(".{}.{}.tmp", std::process::id(), turn));
    let result: std::io::Result<()> = (|| {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp)?;
        file.write_all(plan.as_bytes())?;
        drop(file);
        std::fs::hard_link(&temp, &path)?;
        let _ = std::fs::remove_file(&temp);
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
        if std::fs::read_to_string(&path).is_ok_and(|old| old == plan) { return Ok(None); }
    }
    result.map_err(|e| format!("cannot write plan snapshot: {e}"))?;
    path.canonicalize().map(Some).map_err(|e| format!("cannot open plan snapshot: {e}"))
}

#[cfg(unix)]
fn codex_snapshot(terminal: &str, session: &SessionId, turn: &str, plan: &str) -> Result<Option<PathBuf>, String> {
    codex_snapshot_at(&crate::mods::app_dir(), terminal, session, turn, plan)
}

#[cfg(not(unix))]
fn codex_snapshot(_: &str, _: &SessionId, _: &str, _: &str) -> Result<Option<PathBuf>, String> {
    Err("Codex plan review snapshots are not supported on this platform".into())
}

/// Builds the shared review request from Codex's Stop event and current-turn transcript.
fn codex_request(payload: &Value, terminal: &str) -> Result<Option<Request>, String> {
    if payload["hook_event_name"].as_str() != Some("Stop") { return Ok(None); }
    if !crate::caller::valid_id(terminal) { return Err("HC_TERMINAL_ID is missing or invalid".into()); }
    let turn = payload["turn_id"].as_str().filter(|id| crate::caller::valid_id(id)).ok_or("Stop has no valid turn_id")?;
    let Some((session_id, plan)) = codex_proposal(payload)? else { return Ok(None) };
    let Some(path) = codex_snapshot(terminal, &session_id, turn, &plan)? else { return Ok(None) };
    Ok(Some(Request { harness: Harness::Codex, terminal: Some(AgentAddr(terminal.into())), folder: None, session_id, path, sha256: Revision::from_bytes(plan.as_bytes()) }))
}

fn codex_reply(decision: Decision) -> Value {
    match decision {
        Decision::Changes { message } => json!({"decision":"block","reason":message}),
        Decision::Approve { .. } | Decision::Cancel => Value::Null,
    }
}

/// A Claude `/plan open` call has no pending ExitPlanMode review to bind against. Only
/// route it into Canopy when its Markdown file is inside a configured Claude plan directory.
fn is_plan_path(path: &Path) -> bool {
    is_plan_path_in(path, &[std::env::temp_dir(), "/tmp".into()])
}

fn is_plan_path_in(path: &Path, temp: &[PathBuf]) -> bool {
    path.is_file() && path.extension().is_some_and(|ext| ext == "md")
        && !temp.iter().filter_map(|dir| dir.canonicalize().ok()).any(|dir| path.starts_with(dir))
}

/// Codex's Stop hook has no approval action. Changes block in Plan Mode; Continue and Cancel
/// let Codex show its own chooser.
pub(crate) fn hook_codex() {
    let mut bytes = Vec::new();
    if std::io::stdin().take(512 * 1024).read_to_end(&mut bytes).is_err() { return; }
    let Ok(payload) = serde_json::from_slice::<Value>(&bytes) else { return };
    let Some(terminal) = calling_terminal() else { return };
    let Ok(Some(request)) = codex_request(&payload, &terminal) else { return };
    let call = crate::control::call_timeout(&json!({"do":"plan.review","args":request}), WAIT + Duration::from_secs(5));
    let Ok(response) = call else { return };
    if response.get("error").is_some() { return; }
    let Ok(decision) = serde_json::from_value::<Decision>(response) else { return };
    let reply = codex_reply(decision);
    if !reply.is_null() { println!("{reply}"); }
}

/// The approved plan with the user's comments at its end. Claude hands the approved text to the
/// model as is, so the comments arrive with the approval.
pub(crate) fn with_comments(plan: &str, comments: &str) -> String {
    format!("{}\n\n## Comments from the user\n\nThe user approved this plan with these comments. Follow them where they differ from the plan.\n\n{comments}\n", plan.trim_end())
}

pub(crate) fn claude_reply(decision: Decision, mut tool_input: Value) -> Value {
    match decision {
        Decision::Approve { plan, mode } => {
            use crate::settings::PlanApprove;
            tool_input["plan"] = json!(plan);
            // Claude's names for its permission modes; "default" is the one its UI calls Manual.
            let mode = match mode { PlanApprove::Manual => "default", PlanApprove::AcceptEdits => "acceptEdits", PlanApprove::Auto => "auto" };
            json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow","updatedInput":tool_input,
                "updatedPermissions":[{"type":"setMode","mode":mode,"destination":"session"}]}}})
        }
        Decision::Changes { message } => {
            json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":message}}})
        }
        Decision::Cancel => Value::Null,
    }
}

/// Runs from Claude's PermissionRequest hook, and after ExitPlanMode has run (PostToolUse). Errors and window loss intentionally produce no
/// hook response, leaving Claude's own permission chooser in control.
pub(crate) fn hook_claude() {
    let mut bytes = Vec::new();
    if std::io::stdin()
        .take(512 * 1024)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return;
    }
    let Ok(payload) = serde_json::from_slice::<Value>(&bytes) else {
        return;
    };
    // Claude leaves a held review hook running when its own chooser approves the plan.
    if payload["hook_event_name"] == "PostToolUse" {
        let _ = crate::control::call_timeout(&json!({"do":"plan.answered","args":payload["session_id"]}), Duration::from_secs(5));
        return;
    }
    // An unproven caller is a background session: its inherited terminal id names someone else's.
    let terminal = crate::caller::current().ok().map(|caller| caller.id.as_str());
    let Ok(Some(request)) = claude_request(&payload, terminal) else {
        return;
    };
    let tool_input = payload["tool_input"].clone();
    let call = crate::control::call_timeout(
        &json!({"do":"plan.review","args":request}),
        Harness::Claude.wait() + Duration::from_secs(5),
    );
    let Ok(response) = call else { return };
    if response.get("error").is_some() {
        return;
    }
    let Ok(decision) = serde_json::from_value::<Decision>(response) else {
        return;
    };
    let reply = claude_reply(decision, tool_input);
    if !reply.is_null() {
        println!("{reply}");
    }
}

/// The terminal a hook or editor call came from, proven by its core (`crate::caller`). A Claude
/// background session inherits another terminal's id from its daemon and gets None.
fn calling_terminal() -> Option<String> {
    crate::caller::trusted().map(|caller| caller.id.clone())
}

/// Acts as a waiting editor only for the calling terminal's current plan.
#[cfg(unix)]
pub(crate) fn edit_cli(args: &[String]) -> i32 {
    use std::os::unix::process::CommandExt;
    let Some(path) = args.first() else {
        return 2;
    };
    if let Some(terminal) = calling_terminal()
        && let Ok(path) = Path::new(path).canonicalize()
        && is_plan_path(&path)
    {
        // Claude shows its alternate screen while this waits; say what it is waiting for.
        eprintln!("Editing in Canopy: press Done in the plan panel to return (Preview cancels).");
        let request = json!({"do":"plan.edit","args":EditRequest { plan: true, terminal: AgentAddr(terminal), path }});
        if let Ok(reply) = crate::control::call_timeout(&request, WAIT + Duration::from_secs(5)) {
            match reply["edit"].as_str() {
                Some("saved") => return 0,
                Some("cancel") => return 1,
                _ => {}
            }
        }
    }
    let available = |name: &str| {
        use std::os::unix::fs::PermissionsExt;
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|dir| {
                dir.join(name).metadata().is_ok_and(|metadata| {
                    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
                })
            })
        })
    };
    // The person's own choice: VISUAL from before Canopy set it, then EDITOR (Canopy never sets it;
    // CANOPY_USER_EDITOR is what releases before 0.1.11 saved).
    let visual = std::env::var("CANOPY_USER_VISUAL").ok();
    let editor = std::env::var("EDITOR").ok().or_else(|| std::env::var("CANOPY_USER_EDITOR").ok());
    let Some(editor) = choose_editor(visual.as_deref(), editor.as_deref(), available) else {
        eprintln!("canopy edit: no editor found");
        return 1;
    };
    let error = std::process::Command::new("/bin/sh")
        .args(["-c", &format!("exec {editor} \"$@\""), "canopy-editor"])
        .args(args)
        .exec();
    eprintln!("canopy edit: {error}");
    1
}

/// The editor `canopy edit` runs: $VISUAL, $EDITOR, then vi, then nano.
/// GUI editors that return at once get their wait flag so the caller blocks until the file closes.
fn choose_editor<'a>(visual: Option<&'a str>, editor: Option<&'a str>, has: impl Fn(&str) -> bool) -> Option<&'a str> {
    let usable = |s: &&str| !s.trim().is_empty() && !s.trim_start().starts_with("canopy edit");
    let chosen = visual.filter(usable).or_else(|| editor.filter(usable))
        .or_else(|| has("vi").then_some("vi"))
        .or_else(|| has("nano").then_some("nano"))?;
    Some(match chosen {
        "code" => "code -w",
        "subl" => "subl --wait",
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_fallback_order() {
        assert_eq!(choose_editor(Some("visual"), Some("editor"), |_| true), Some("visual"));
        assert_eq!(choose_editor(Some(""), Some("editor"), |_| true), Some("editor"));
        assert_eq!(choose_editor(None, None, |_| true), Some("vi"));
        assert_eq!(choose_editor(None, None, |s| s == "nano"), Some("nano"));
        assert_eq!(choose_editor(None, None, |_| false), None);
        assert_eq!(choose_editor(Some("canopy edit"), Some("nano"), |_| true), Some("nano"), "never itself again");
        assert_eq!(choose_editor(Some("code"), None, |_| true), Some("code -w"), "a person's own code waits");
    }

    #[test]
    fn only_exit_plan_mode_permission_requests_are_claimed() {
        let unknown = json!({"hook_event_name":"PreToolUse","tool_name":"ExitPlanMode"});
        assert_eq!(claude_request(&unknown, Some("t1")).unwrap(), None);
        let wrong_tool = json!({"hook_event_name":"PermissionRequest","tool_name":"Read"});
        assert_eq!(claude_request(&wrong_tool, Some("t1")).unwrap(), None);
    }

    #[test]
    fn claude_review_hashes_file_bytes() {
        let path = std::env::temp_dir().join(format!("canopy-plan-hash-{}.md", std::process::id()));
        std::fs::write(&path, "plan\n").unwrap();
        let payload = json!({"hook_event_name":"PermissionRequest", "tool_name":"ExitPlanMode", "session_id":"s1", "tool_input":{"plan":"plan", "planFilePath":path}});
        let request = claude_request(&payload, Some("t1")).unwrap().unwrap();
        assert_eq!(request.sha256, Revision::from_bytes(b"plan\n"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn decisions_use_permission_request_wire_shape() {
        let input = json!({"plan":"abc","planFilePath":"/tmp/plan.md"});
        let allow = claude_reply(Decision::Approve { plan: "abc".into(), mode: Default::default() }, input.clone());
        assert_eq!(allow["hookSpecificOutput"]["decision"]["behavior"], "allow");
        assert_eq!(allow["hookSpecificOutput"]["decision"]["updatedPermissions"], json!([{"type":"setMode","mode":"default","destination":"session"}]));
        let auto = claude_reply(Decision::Approve { plan: "abc".into(), mode: crate::settings::PlanApprove::Auto }, input.clone());
        assert_eq!(auto["hookSpecificOutput"]["decision"]["updatedPermissions"][0]["mode"], "auto");
        assert_eq!(
            allow["hookSpecificOutput"]["decision"]["updatedInput"],
            input
        );
        let edited = claude_reply(
            Decision::Approve {
                plan: "saved edit".into(),
                mode: Default::default(),
            },
            input.clone(),
        );
        assert_eq!(
            edited["hookSpecificOutput"]["decision"]["updatedInput"]["plan"],
            "saved edit"
        );
        assert_eq!(
            claude_reply(
                Decision::Changes {
                    message: "Fix it".into()
                },
                input.clone()
            )["hookSpecificOutput"]["decision"]["message"],
            "Fix it"
        );
        assert_eq!(claude_reply(Decision::Cancel, input), Value::Null);
    }

    #[cfg(unix)]
    #[test]
    fn codex_reads_only_the_current_turn_and_dedupes_private_snapshots() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("canopy-codex-plan-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&root).unwrap();
        let transcript = root.join("rollout.jsonl");
        let records = [
            json!({"type":"event_msg","payload":{"type":"task_started","turn_id":"old-turn"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"<proposed_plan>stale</proposed_plan>"}]}}),
            json!({"type":"event_msg","payload":{"type":"task_started","turn_id":"current-turn"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"<proposed_plan>\nCurrent proposal\n</proposed_plan>"}]}}),
        ];
        std::fs::write(&transcript, records.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")).unwrap();
        let event = json!({"hook_event_name":"Stop","session_id":"fixture-session","turn_id":"current-turn",
            "transcript_path":transcript,"last_assistant_message":null});
        assert_eq!(codex_proposal(&json!({"last_assistant_message":"ordinary completed response"})).unwrap(), None);
        let (session, plan) = codex_proposal(&event).unwrap().unwrap();
        assert_eq!(plan, "Current proposal");
        let path = codex_snapshot_at(&root, "t1", &session, "current-turn", &plan).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), plan);
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        assert!(codex_snapshot_at(&root, "t1", &session, "current-turn", &plan).unwrap().is_none());
        assert_eq!(codex_reply(Decision::Changes { message: "Fix this".into() }), json!({"decision":"block","reason":"Fix this"}));
        assert_eq!(codex_reply(Decision::Approve { plan: plan.clone(), mode: Default::default() }), Value::Null);
        assert_eq!(codex_reply(Decision::Cancel), Value::Null);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn editor_takes_any_agents_markdown_but_not_temporary_drafts() {
        let root = std::env::temp_dir().join(format!("canopy-plan-path-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let (project, temp) = (root.join("project"), root.join("temp"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        let [plan, notes, draft] = [project.join("plan.md"), project.join("COMMIT_EDITMSG"), temp.join("prompt.md")];
        for file in [&plan, &notes, &draft] { std::fs::write(file, "text").unwrap(); }
        let temps = [temp.clone()];
        let plan = plan.canonicalize().unwrap();
        assert!(is_plan_path_in(&plan, &temps), "any agent's Markdown plan opens in Canopy");
        assert!(!is_plan_path_in(&notes.canonicalize().unwrap(), &temps), "a commit message stays in the person's editor");
        assert!(!is_plan_path_in(&draft.canonicalize().unwrap(), &temps), "a temporary prompt draft stays in the person's editor");
        assert!(!is_plan_path_in(&project.join("missing.md"), &temps));
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod changed_lines_tests {
    use super::changed_lines;

    fn marked(old: &str, new: &str) -> Vec<String> {
        changed_lines(old, new).map_or_else(Vec::new, |(_, marks)| marks.into_iter().map(|m| new[m].to_owned()).collect())
    }

    #[test]
    fn a_revision_marks_new_lines_and_starts_at_the_first_difference() {
        let old = "# Plan\n\n1. read\n2. write\n";
        assert_eq!(changed_lines(old, old), None);
        let new = "# Plan\n\n1. read\n2. test é\n3. write\n";
        assert_eq!(marked(old, new), ["2. test é", "3. write"]);
        assert_eq!(changed_lines(old, new).unwrap().0, new.find("2. test").unwrap());
        // Only removed lines: nothing to mark, but the view still goes there.
        assert_eq!(changed_lines(old, "# Plan\n\n2. write\n"), Some((8, vec![])));
        assert_eq!(changed_lines(old, "# Plan\n\n1. read\n"), Some((16, vec![])));
        // A repeated line is new the second time.
        assert_eq!(marked("a\n", "a\na\n"), ["a"]);
    }
}
