//! Claude's plan permission hook and the typed request it sends to the window.
use crate::comments::{AgentAddr, Revision};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) const WAIT: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReviewId(pub(crate) u64);

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct SessionId(String);

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Request {
    pub(crate) terminal: AgentAddr,
    pub(crate) session_id: SessionId,
    pub(crate) path: PathBuf,
    pub(crate) sha256: Revision,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct EditRequest {
    pub(crate) terminal: AgentAddr,
    pub(crate) path: PathBuf,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub(crate) enum Decision {
    Approve { plan: String },
    Changes { message: String },
    Cancel,
}

/// Only intercept Claude's interactive ExitPlanMode permission request. Unknown hook events
/// remain untouched so installing this command cannot change other Claude behavior.
pub(crate) fn claude_request(payload: &Value, terminal: &str) -> Result<Option<Request>, String> {
    if payload["hook_event_name"].as_str() != Some("PermissionRequest")
        || payload["tool_name"].as_str() != Some("ExitPlanMode")
    {
        return Ok(None);
    }
    if !crate::subs::valid_id(terminal) {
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
        .filter(|id| crate::subs::valid_id(id))
        .ok_or("ExitPlanMode has no valid session_id")?;
    let plan = payload["tool_input"]["plan"]
        .as_str()
        .ok_or("ExitPlanMode has no plan")?;
    Ok(Some(Request {
        terminal: AgentAddr(terminal.to_owned()),
        session_id: SessionId(session_id.to_owned()),
        path,
        sha256: Revision::from_bytes(plan.as_bytes()),
    }))
}

pub(crate) fn claude_reply(decision: Decision, mut tool_input: Value) -> Value {
    match decision {
        Decision::Approve { plan } => {
            tool_input["plan"] = json!(plan);
            json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow","updatedInput":tool_input}}})
        }
        Decision::Changes { message } => {
            json!({"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":message}}})
        }
        Decision::Cancel => Value::Null,
    }
}

/// Runs from Claude's PermissionRequest hook. Errors and window loss intentionally produce no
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
    let Ok(terminal) = std::env::var("HC_TERMINAL_ID") else {
        return;
    };
    let Ok(Some(request)) = claude_request(&payload, &terminal) else {
        return;
    };
    let tool_input = payload["tool_input"].clone();
    let call = crate::control::call_timeout(
        &json!({"do":"plan.review","args":request}),
        WAIT + Duration::from_secs(5),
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

/// Acts as a waiting editor only for the calling terminal's current plan.
#[cfg(unix)]
pub(crate) fn edit_cli(args: &[String]) -> i32 {
    use std::os::unix::process::CommandExt;
    let Some(path) = args.first() else {
        return 2;
    };
    if let Ok(terminal) = std::env::var("HC_TERMINAL_ID")
        && let Ok(path) = Path::new(path).canonicalize()
        && let Ok(reply) = crate::control::call_timeout(
            &json!({"do":"plan.edit","args":EditRequest { terminal: AgentAddr(terminal), path }}),
            WAIT + Duration::from_secs(5),
        )
    {
        match reply["edit"].as_str() {
            Some("saved") => return 0,
            Some("cancel") => return 1,
            _ => {}
        }
    }
    let configured = ["CANOPY_USER_VISUAL", "CANOPY_USER_EDITOR"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.trim().is_empty());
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
    let editor = match configured.as_deref() {
        Some("code") => "code -w",
        Some("subl") => "subl --wait",
        Some(editor) => editor,
        None if available("code") => "code -w",
        None if available("vi") => "vi",
        None => "nano",
    };
    let error = std::process::Command::new("/bin/sh")
        .args(["-c", &format!("exec {editor} \"$@\""), "canopy-editor"])
        .args(args)
        .exec();
    eprintln!("canopy edit: {error}");
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exit_plan_mode_permission_requests_are_claimed() {
        let unknown = json!({"hook_event_name":"PreToolUse","tool_name":"ExitPlanMode"});
        assert_eq!(claude_request(&unknown, "t1").unwrap(), None);
        let wrong_tool = json!({"hook_event_name":"PermissionRequest","tool_name":"Read"});
        assert_eq!(claude_request(&wrong_tool, "t1").unwrap(), None);
    }

    #[test]
    fn decisions_use_permission_request_wire_shape() {
        let input = json!({"plan":"abc","planFilePath":"/tmp/plan.md"});
        let allow = claude_reply(Decision::Approve { plan: "abc".into() }, input.clone());
        assert_eq!(allow["hookSpecificOutput"]["decision"]["behavior"], "allow");
        assert_eq!(
            allow["hookSpecificOutput"]["decision"]["updatedInput"],
            input
        );
        let edited = claude_reply(
            Decision::Approve {
                plan: "saved edit".into(),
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
}
