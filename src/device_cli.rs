//! `canopy device ...`: agents' tools for the iOS simulator or Android phone wired to them.
//! Each verb is one typed `Operation` (src/device.rs) sent to the window as `canvas.sim_op`.
//! docs/site/content/simulator.md explains them.
use crate::device::{Operation, Spot};
use serde::Deserialize;
use serde_json::{Value, json};

const USAGE: &str = "usage: canopy device list | tools | see | apps | logs <app> | tap <text> | tap <x> <y> | swipe <x1> <y1> <x2> <y2> [ms] | type <text> | press <button> | open <url> | launch <app> | stop <app> | install <file>
Every verb acts on the device wired to you; add --pane <pane> when there are several. Points count from the top left of the screenshot that see saves. <app> is an id such as com.example.app.";

fn request(args: &[String]) -> Result<(&'static str, Value), String> {
    let mut words: Vec<_> = args.iter().map(String::as_str).collect();
    // Only right after the verb or at the end, so typed text may hold the flag's name.
    let at = if words.get(1) == Some(&"--pane") { Some(1) } else { words.len().checked_sub(2).filter(|i| *i > 0 && words[*i] == "--pane") };
    let pane = at.map(|i| words.drain(i..i + 2).nth(1).ok_or("--pane needs a pane")).transpose()?;
    let app = |app: &&str| (*app).to_owned();
    let op = match words.as_slice() {
        ["list" | "tools"] => return Ok(("canvas.sim_devices", json!({"pane": pane}))),
        ["see"] => Operation::See {},
        ["apps"] => Operation::Apps {},
        ["logs", a] => Operation::Logs { app: app(a) },
        ["tap", x, y] if x.parse::<f64>().is_ok() && y.parse::<f64>().is_ok() => Operation::Tap { at: Spot::At { x: number(x)?, y: number(y)? } },
        ["tap", text @ ..] if !text.is_empty() => Operation::Tap { at: Spot::Text { text: text.join(" ") } },
        ["swipe", x1, y1, x2, y2, ms @ ..] if ms.len() <= 1 => Operation::Swipe {
            x1: number(x1)?, y1: number(y1)?, x2: number(x2)?, y2: number(y2)?,
            ms: ms.first().map_or(Ok(300), |ms| ms.parse().map_err(|_| format!("{ms} is not a whole number of milliseconds")))?,
        },
        ["type", text @ ..] if !text.is_empty() => Operation::Type { text: text.join(" ") },
        ["press", button] => Operation::Press { button: app(button) },
        ["open", url] => Operation::Open { url: app(url) },
        ["launch", a] => Operation::Launch { app: app(a) },
        ["stop", a] => Operation::Stop { app: app(a) },
        ["install", path] => Operation::Install { path: std::path::absolute(path).map_err(|e| format!("cannot resolve path: {e}"))? },
        // Left out of the usage: they exist only when the user named them in config.toml.
        ["uninstall", a] => Operation::Uninstall { app: app(a) },
        ["clear", a] => Operation::Clear { app: app(a) },
        _ => return Err(USAGE.into()),
    };
    op.validate()?;
    let mut a = json!({"operation": op});
    if let Some(pane) = pane { a["pane"] = json!(pane); }
    Ok(("canvas.sim_op", a))
}

fn number(word: &str) -> Result<f64, String> {
    word.parse::<f64>().ok().filter(|n| n.is_finite()).ok_or_else(|| format!("{word} is not a number"))
}

#[derive(Deserialize)]
struct Listed { udid: String, name: String, runtime: String, state: String, kind: String, link: Option<String>, pane: Option<String>, agents: Option<String> }

#[derive(Deserialize)]
struct Yours { pane: String, platform: String, tools: Vec<ToolRow> }

#[derive(Deserialize)]
struct ToolRow { name: String, refused: Option<String> }

fn list(reply: &Value) -> String {
    let devices: Vec<Listed> = Vec::deserialize(&reply["devices"]).unwrap_or_default();
    if devices.is_empty() { return "No devices. Add a simulator in Xcode, or ask the user to connect a phone in a Simulator pane.".into(); }
    let rows = devices.iter().map(|d| {
        let kind = if d.kind == "phone" { format!("REAL PHONE{}", d.link.as_ref().map(|l| format!(" over {l}")).unwrap_or_default()) } else { "simulator".into() };
        let shown = match (&d.pane, &d.agents) { (Some(pane), Some(agents)) => format!("\t{pane}, agents may {agents}"), _ => String::new() };
        format!("{}\t{} ({})\t{}\t{kind}{shown}", d.udid, d.name, d.runtime, d.state)
    });
    rows.collect::<Vec<_>>().join("\n")
}

fn tools(reply: &Value) -> Result<String, String> {
    let Ok(yours) = Yours::deserialize(&reply["yours"]) else {
        return Err("no device is wired to you. Open a simulator with canopy pane new sim booted, or ask the user to open a Simulator pane, choose their phone and wire it to you".into());
    };
    let real = if yours.platform == "android" { "a real phone: it belongs to someone, so stay in the app you are working on" } else { "an iOS simulator" };
    let mut lines = vec![format!("{} is {real}.", yours.pane)];
    let (off, on): (Vec<_>, Vec<_>) = yours.tools.iter().partition(|t| t.refused.is_some());
    let names = |rows: &[&ToolRow]| rows.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ");
    if !on.is_empty() { lines.push(format!("You may use: {}", names(&on))); }
    let mut reasons: Vec<&str> = off.iter().filter_map(|t| t.refused.as_deref()).collect();
    reasons.dedup();
    for why in reasons {
        let these: Vec<_> = off.iter().copied().filter(|t| t.refused.as_deref() == Some(why)).collect();
        lines.push(format!("Not now: {} ({why})", names(&these)));
    }
    Ok(lines.join("\n"))
}

/// The exit code: 2 for usage or no window, 1 when the window refused, 0 after printing.
pub fn cli(args: &[String]) -> i32 {
    let fail = |message: &str, code| { eprintln!("canopy device: {message}"); code };
    let (name, a) = match request(args) { Ok(r) => r, Err(e) => return fail(&e, 2) };
    let reply = match crate::control::call(&json!({"do":name,"args":a})) { Ok(r) => r, Err(e) => return fail(&e, 2) };
    if let Some(e) = reply["error"].as_str() { return fail(e, 1); }
    // Not run yet: the user's answer comes later.
    if let Some(asked) = reply["asked"].as_str() {
        println!("{asked}");
        return 0;
    }
    let said = if name == "canvas.sim_op" { Ok(reply["text"].as_str().unwrap_or("ok").to_owned()) }
        else if args.first().is_some_and(|w| w == "tools") { tools(&reply) }
        else { Ok(list(&reply)) };
    match said { Ok(text) => { println!("{text}"); 0 } Err(e) => fail(&e, 1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_cli_sends_typed_operations() {
        let req = |args: &[&str]| request(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        let op = |args: &[&str]| req(args).unwrap().1["operation"].clone();
        assert_eq!(req(&["see", "--pane", "p3"]).unwrap(), ("canvas.sim_op", json!({"pane":"p3","operation":{"action":"see"}})));
        assert_eq!(op(&["tap", "Sign", "in"]), json!({"action":"tap","at":{"text":"Sign in"}}));
        assert_eq!(op(&["tap", "--pane", "p3", "20", "30.5"]), json!({"action":"tap","at":{"x":20.0,"y":30.5}}));
        assert_eq!(op(&["type", "use", "--pane", "here", "now"]), json!({"action":"type","text":"use --pane here now"}));
        assert!(req(&["launch", "com.a;id"]).is_err());
        assert!(req(&["shell", "id"]).unwrap_err().starts_with("usage"));
        assert!(!USAGE.contains("uninstall") && !USAGE.contains("clear"), "risky tools are not advertised");
    }

    #[test]
    fn device_cli_says_what_is_real_and_what_is_off() {
        let reply = json!({"devices":[{"udid":"android:R5","name":"Pixel 8","runtime":"Android","state":"ready","kind":"phone","link":"usb","pane":"p3","agents":"look"}],
            "yours":{"pane":"p3","platform":"android","tools":[{"name":"look","refused":null},{"name":"tap","refused":"acting is off"},{"name":"type","refused":"acting is off"}]}});
        assert_eq!(list(&reply), "android:R5\tPixel 8 (Android)\tready\tREAL PHONE over usb\tp3, agents may look");
        let said = tools(&reply).unwrap();
        assert!(said.contains("a real phone") && said.contains("You may use: look") && said.contains("Not now: tap, type (acting is off)"));
        assert!(tools(&json!({"devices":[],"yours":null})).unwrap_err().contains("ask the user"));
    }
}
