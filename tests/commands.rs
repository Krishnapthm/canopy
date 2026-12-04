// Modified for Canopy.
use std::process::Command;

#[test]
#[ignore = "requires a native desktop; run cargo test --test commands check_keeps_shared_state_transient -- --ignored"]
fn check_keeps_shared_state_transient() {
    let root = std::env::temp_dir().join(format!("canopy-check-shared-{}", std::process::id()));
    let home = root.join("home");
    let module = root.join("mod");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("main.js"), r#"
import { View, div } from "gpui-kit";
import { shared, setShared } from "canopy";
export default class Probe extends View {
  init() {
    if (shared("sentinel") !== null) throw new Error("read desktop state");
    setShared("probe", "x".repeat(1000000));
    if (shared("probe").length !== 1000000) throw new Error("shared round trip failed");
  }
  render() { return div(); }
}
"#).unwrap();
    let path = home.join("shared.json");
    for original in [Some("{\"sentinel\":true}"), Some("broken json"), None] {
        if let Some(text) = original { std::fs::write(&path, text).unwrap(); }
        let output = Command::new(env!("CARGO_BIN_EXE_canopy"))
            .arg("check").arg(&module)
            .env("CANOPY_HOME", &home)
            .env("HC_SESSION", format!("check-shared-{}", std::process::id()))
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_STATE_HOME", root.join("state"))
            .env("APPDATA", root.join("appdata"))
            .env_remove("HC_TERMINAL_ID").env_remove("HC_TERMINAL_SOCKET").env_remove("HC_SCOPE")
            .output().unwrap();
        assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), original);
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), usize::from(original.is_some()));
        if original.is_some() { std::fs::remove_file(&path).unwrap(); }
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn commands_need_no_window_or_app_home() {
    let home = std::env::temp_dir().join(format!(
        "canopy-commands-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_canopy"))
        .arg("commands")
        .env("CANOPY_HOME", &home)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let commands: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let commands = commands.as_array().unwrap();
    assert!(!commands.is_empty());
    assert!(commands.iter().any(|c| c["name"] == "pane.split"));
    for command in commands {
        assert!(command["name"].is_string());
        assert!(command["about"].is_string());
        assert!(command["args"].is_array());
    }
    assert!(!home.exists(), "listing commands must not initialize an app home");
}

#[test]
fn the_old_home_variable_still_picks_the_app_home() {
    let home = std::env::temp_dir().join(format!("canopy-old-home-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_canopy"))
        .arg("ls")
        .env_remove("CANOPY_HOME")
        .env("HERDR_APP_HOME", &home)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "no window serves this home: {stderr}");
    assert!(stderr.contains(&home.join("canopy.sock").display().to_string()), "{stderr}");
}
