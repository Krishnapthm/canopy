//! Route development services to a wired terminal through the harness's normal tool flow.
use serde::{Deserialize, Serialize};
use std::io::Read;

#[derive(Deserialize, Serialize)]
enum Event { PreToolUse }

#[derive(Deserialize)]
struct Hook {
    hook_event_name: Event,
    tool_name: String,
    tool_input: ShellInput,
}

#[derive(Deserialize)]
struct ShellInput { command: String }

#[derive(PartialEq, Eq)]
enum Launch { Server, Compose }

/// Find literal launches in common shell command sequences. This only advises the
/// agent. The hook never evaluates or copies shell source into a new command.
fn launch(command: &str) -> Option<Launch> {
    // shortcut: recognize literal commands and separators, extend the launch patterns for project runners as needed.
    let mut quote = None;
    let mut escaped = false;
    let mut start = 0;
    let mut comment = false;
    for (at, ch) in command.char_indices() {
        if comment {
            if ch == '\n' {
                comment = false;
                start = at + 1;
            }
        } else if escaped {
            escaped = false;
        } else if ch == '\\' && quote != Some('\'') {
            escaped = true;
        } else if let Some(delimiter) = quote {
            if ch == delimiter { quote = None; }
        } else if matches!(ch, '\'' | '"' | '`') {
            quote = Some(ch);
        } else if ch == '#' && (at == start || command[..at].ends_with(char::is_whitespace)) {
            if let Some(found) = literal_launch(&command[start..at]) { return Some(found); }
            comment = true;
        } else if ch == '<' && command[at..].starts_with("<<") {
            return literal_launch(&command[start..at]);
        } else if matches!(ch, ';' | '&' | '|' | '\n') {
            if let Some(found) = literal_launch(&command[start..at]) { return Some(found); }
            start = at + ch.len_utf8();
        }
    }
    if comment { None } else { literal_launch(&command[start..]) }
}

fn literal_launch(command: &str) -> Option<Launch> {
    let mut words = command.split_whitespace().peekable();
    while words.peek().is_some_and(|word| {
        matches!(*word, "env" | "nohup" | "command" | "exec" | "(") ||
            word.split_once('=').is_some_and(|(key, _)| !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    }) { words.next(); }
    let program = words.next()?.trim_start_matches('(').rsplit('/').next()?;
    let args: Vec<_> = words.collect();
    let args = args.as_slice();
    if args.iter().any(|word| matches!(*word, "--help" | "-h" | "--version" | "--dry-run")) { return None; }
    let compose = match (program, args) {
        ("docker", ["compose", rest @ ..]) | ("docker-compose", rest) => Some(rest),
        _ => None,
    };
    if let Some(args) = compose {
        // Compose accepts options with values before its subcommand, such as -f.
        let mut words = args.iter().copied();
        while let Some(arg) = words.next() {
            match arg {
                "up" | "watch" => return Some(Launch::Compose),
                "-f" | "--file" | "-p" | "--project-name" | "--project-directory" | "--env-file" | "--profile" | "--parallel" | "--ansi" | "--progress" => { words.next(); }
                _ if arg.starts_with('-') => {}
                _ => break,
            }
        }
    }
    match (program, args) {
        ("npm" | "pnpm" | "yarn" | "bun", ["run", "dev" | "start" | "serve" | "preview", ..] | ["dev" | "start" | "serve" | "preview", ..])
        | ("npx" | "bunx", ["vite" | "serve" | "http-server" | "live-server", ..])
        | ("npx" | "bunx" | "pnpm", ["next" | "nuxt", "dev" | "start", ..] | ["expo", "start", ..])
        | ("python" | "python3", ["-m", "http.server" | "uvicorn", ..] | ["manage.py", "runserver", ..])
        | ("uvicorn" | "gunicorn", _)
        | ("flask" | "fastapi", ["run" | "dev", ..])
        | ("uv", ["run", "uvicorn" | "gunicorn", ..] | ["run", "fastapi" | "flask", "run" | "dev", ..])
        | ("vite" | "astro", [] | ["dev" | "serve" | "preview", ..])
        | ("next" | "nuxt", ["dev" | "start", ..])
        | ("expo", ["start", ..])
        | ("rails", ["server" | "s", ..])
        | ("php", ["-S", ..])
        | ("dotnet", ["run" | "watch", ..])
        | ("just" | "make", ["dev" | "serve" | "server", ..]) => Some(Launch::Server),
        _ => None,
    }
}

fn reply(input: Hook) -> Option<serde_json::Value> {
    if !matches!(input.tool_name.as_str(), "Bash" | "exec_command" | "shell_command" | "bash" | "shell") { return None; }
    let advice = match launch(&input.tool_input.command)? {
        Launch::Server => "Keep the server in the foreground inside its own terminal.",
        Launch::Compose => "Keep Compose attached in its terminal. Use docker compose up without -d or --detach.",
    };
    let reason = format!("Start this service in a separate wired Canopy terminal using hc run --bg --cwd \"$PWD\" -- <program> <args>. {advice} Retry only the launch through hc and keep its working directory and arguments. Read the returned terminal with hc read.");
    Some(serde_json::json!({"hookSpecificOutput": {
        "hookEventName": input.hook_event_name,
        "permissionDecision": "deny",
        "permissionDecisionReason": reason,
    }}))
}

/// Called only for harness shell tools. No permission is granted here. The terminal is proven
/// (one core call) only for a service launch, so ordinary commands cost nothing extra.
pub(crate) fn run() {
    let mut input = Vec::new();
    if std::io::stdin().take(512 * 1024).read_to_end(&mut input).is_err() { return; }
    if let Ok(input) = serde_json::from_slice(&input) && let Some(response) = reply(input)
        && crate::caller::trusted().is_some()
    {
        println!("{response}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_launches_request_a_wired_terminal_without_touching_other_commands() {
        for command in ["npm run dev &", "cd ./app && nohup pnpm dev >/tmp/dev.log &", "python3 -m http.server 8000"] {
            assert!(launch(command) == Some(Launch::Server), "{command}");
        }
        for command in ["docker compose up -d", "docker compose -f dev.yml --profile web up", "docker-compose up web"] {
            assert!(launch(command) == Some(Launch::Compose), "{command}");
        }
        for command in ["docker compose logs", "npm run build", "npm run dev --help", "echo 'text; npm run dev'", "echo sample # && npm run dev",
            "cat <<'EOF' >run.sh\nnpm run dev\nEOF", "docker compose --dry-run up", "hc run --bg -- npm run dev"] {
            assert!(launch(command).is_none(), "{command}");
        }
        let input = serde_json::from_value(serde_json::json!({
            "hook_event_name":"PreToolUse", "tool_name":"Bash", "tool_input":{"command":"docker compose up -d"}
        })).unwrap();
        let response = reply(input).unwrap();
        assert_eq!(response["hookSpecificOutput"]["permissionDecision"], "deny");
        assert!(response["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().contains("without -d"));
    }
}
