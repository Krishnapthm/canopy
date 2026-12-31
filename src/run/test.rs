//! `canopy test`: each file is a run file (a JSON list, or a `.js` script for checks) played
//! against a window on a test home. docs/site/content/build-from-source.md explains how to write one. The
//! headless test in src/window/canvas_view/ui_test.rs runs the same files through [`file`].

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const USAGE: &str = "usage: canopy test <file or folder>...
Each .json or .js run file runs against the window of this CANOPY_HOME, which must be a test
home (scripts/ui-test starts one). Exit 1 when a file failed.";

/// Runs one file, sending its requests with `send`. Err: the step that failed and why.
pub fn file(path: &Path, limit: Duration, mut send: impl FnMut(Value) -> Result<Value, String> + 'static) -> Result<(), String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("cannot read it: {e}"))?;
    // The window refuses a test run anywhere but on a test home.
    let mut send = move |mut request: Value| {
        request["test"] = json!(true);
        send(request)
    };
    if path.extension().is_some_and(|e| e == "js") {
        let report = super::js::run(&source, limit, send);
        return match report.code {
            0 => Ok(()),
            _ => Err(report.error.unwrap_or_else(|| "the script failed".into())),
        };
    }
    let mut list: Value = serde_json::from_str(&source).map_err(|e| format!("the steps are not JSON: {e}"))?;
    super::absolute_paths(&mut list);
    let reply = send(json!({"run": list}))?;
    if let Some(problems) = reply["problems"].as_array() {
        return Err(problems.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; "));
    }
    if let Some(error) = reply["error"].as_str() { return Err(error.to_owned()); }
    if reply["ok"] == true { return Ok(()); }
    let failed = reply["steps"].as_array().into_iter().flatten().enumerate().find(|(_, row)| !row["error"].is_null());
    Err(match failed {
        Some((i, row)) => format!("step {} ({}): {}", i + 1, row["do"].as_str().unwrap_or("?"), row["error"].as_str().unwrap_or("failed")),
        None => format!("unexpected reply: {reply}"),
    })
}

/// The run files named: a folder stands for the `.json` and `.js` files in it, by name.
fn files(args: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut out = vec![];
    for arg in args {
        let path = PathBuf::from(arg);
        if !path.is_dir() {
            out.push(path);
            continue;
        }
        let entries = std::fs::read_dir(&path).map_err(|e| format!("cannot read {arg}: {e}"))?;
        let mut found: Vec<PathBuf> = entries.filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "json" || e == "js")).collect();
        if found.is_empty() { return Err(format!("no .json or .js files in {arg}")); }
        found.sort();
        out.append(&mut found);
    }
    Ok(out)
}

/// `canopy test`: one line per file. 0 when all passed, 1 when one failed, 2 for usage or no test window.
pub fn cli(args: &[String]) -> i32 {
    if args.is_empty() || args.iter().any(|a| a.starts_with('-')) {
        eprintln!("{USAGE}");
        return 2;
    }
    let fail = |message: &str| { eprintln!("canopy test: {message}"); 2 };
    let files = match files(args) { Ok(files) => files, Err(e) => return fail(&e) };
    // Asked first: an older window would not know to refuse the run itself.
    match crate::control::call(&json!({"test_home": true})) {
        Ok(reply) if reply["test_home"] == true => {}
        Ok(_) => return fail("this window is not on a test home, so nothing was run; scripts/ui-test starts one"),
        Err(e) => return fail(&e),
    }
    let limit = Duration::from_secs(crate::settings::load_person().unwrap_or_default().run_timeout.into());
    let mut code = 0;
    for path in files {
        match file(&path, limit, |request| crate::control::run(&request)) {
            Ok(()) => println!("ok     {}", path.display()),
            Err(why) => {
                println!("failed {}: {why}", path.display());
                code = 1;
            }
        }
    }
    code
}
