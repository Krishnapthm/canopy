use super::*;

fn home() -> Home {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("canopy-propose-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("themes")).unwrap();
    Home { config: dir.join("config.toml"), dir }
}

fn theme(background: &str) -> String {
    let ansi = vec!["\"#000000\""; 16].join(",");
    format!("{{\"background\":\"{background}\",\"foreground\":\"#ffffff\",\"selection\":\"#333333\",\"ansi\":[{ansi}]}}\n")
}

fn proposal(home: &Home, changes: Value) -> Result<Proposal, Vec<String>> {
    parse(&json!({"title": "t", "why": "w", "changes": changes}), &home.dir.join("mods"))
}

fn prepared(home: &Home, changes: Value) -> Prepared { proposal(home, changes).unwrap().prepare(home).unwrap() }

fn at(home: &Home, path: &str) -> Option<String> { std::fs::read_to_string(home.dir.join(path)).ok() }

const CONFIG: &str = "# mine\n[canvas]\ngap = 8.0 # tight\n";

#[test]
fn what_was_shown_is_written_and_undo_restores_the_bytes() {
    let home = home();
    std::fs::write(&home.config, CONFIG).unwrap();
    std::fs::write(home.dir.join("themes/old.json"), theme("#111111")).unwrap();
    std::fs::write(home.dir.join("themes/gone.json"), theme("#222222")).unwrap();
    // No newline at the end and a tab: the bytes are the text's.
    let code = "export default\tclass {}";
    let ready = prepared(&home, json!([
        {"set": "canvas.gap", "value": 30},
        {"key": "Ctrl+Alt+J", "command": "tab.new"},
        {"file": "themes/old.json", "text": theme("#444444")},
        {"file": "themes/gone.json", "delete": true},
        {"file": "mods/hello/main.js", "text": code},
    ]));
    let rows = ready.rows();
    assert_eq!(rows[0]["note"], "8 \u{2192} 30", "{rows:?}");
    assert!(rows[2]["diff"].as_str().unwrap().contains("+{\"background\":\"#444444\""), "{rows:?}");
    assert!(ready.has_mod());
    let (steps, config) = ready.apply(&home).unwrap();
    assert_eq!(at(&home, "mods/hello/main.js").as_deref(), Some(code));
    assert_eq!(at(&home, "themes/old.json"), Some(theme("#444444")));
    assert_eq!(at(&home, "themes/gone.json"), None);
    let written = at(&home, "config.toml").unwrap();
    assert!(written.contains("gap = 30 # tight") && written.contains("\"ctrl-alt-j\" = \"tab.new\"") || written.contains("ctrl-alt-j = \"tab.new\""), "{written}");
    let record = Record { id: Record::new_id(&home), agent: None, title: "t".into(), steps, config };
    record.save(&home).unwrap();
    Record::load(&home, &record.id).unwrap().undo(&home).unwrap();
    assert_eq!(at(&home, "config.toml").as_deref(), Some(CONFIG));
    assert_eq!(at(&home, "themes/old.json"), Some(theme("#111111")));
    assert_eq!(at(&home, "themes/gone.json"), Some(theme("#222222")));
    assert!(!home.dir.join("mods/hello").exists(), "the folder it made goes too");
    assert!(Record::load(&home, &record.id).is_err(), "undone once");
    std::fs::remove_dir_all(&home.dir).unwrap();
}

#[test]
fn a_change_meanwhile_writes_nothing_and_stops_undo() {
    let home = home();
    std::fs::write(home.dir.join("themes/a.json"), theme("#111111")).unwrap();
    let changes = json!([{"set": "canvas.gap", "value": 30}, {"file": "themes/a.json", "text": theme("#444444")}]);
    let ready = prepared(&home, changes.clone());
    std::fs::write(home.dir.join("themes/a.json"), theme("#555555")).unwrap();
    assert!(ready.apply(&home).unwrap_err().contains("themes/a.json changed"));
    assert_eq!(at(&home, "config.toml"), None, "nothing else is written either");

    let ready = prepared(&home, changes);
    std::fs::write(&home.config, "[canvas]\ngap = 3.0\n").unwrap();
    assert!(ready.apply(&home).unwrap_err().contains("canvas.gap changed"));
    assert_eq!(at(&home, "themes/a.json"), Some(theme("#555555")));

    // Another setting may change meanwhile: it is kept, by the apply and by the undo.
    let ready = prepared(&home, json!([{"set": "canvas.gap", "value": 30}]));
    std::fs::write(&home.config, "[canvas]\ngap = 3.0\n[tile]\ngap = 2.0\n").unwrap();
    let (steps, config) = ready.apply(&home).unwrap();
    let record = Record { id: "1".into(), agent: None, title: "t".into(), steps, config };
    record.save(&home).unwrap();
    std::fs::write(&home.config, at(&home, "config.toml").unwrap().replace("2.0", "4.0")).unwrap();
    record.undo(&home).unwrap();
    assert_eq!(at(&home, "config.toml").as_deref(), Some("[canvas]\ngap = 3.0\n[tile]\ngap = 4.0\n"));

    let ready = prepared(&home, json!([{"file": "themes/a.json", "text": theme("#444444")}]));
    let (steps, config) = ready.apply(&home).unwrap();
    let record = Record { id: "2".into(), agent: None, title: "t".into(), steps, config };
    record.save(&home).unwrap();
    std::fs::write(home.dir.join("themes/a.json"), theme("#666666")).unwrap();
    assert!(record.undo(&home).unwrap_err().contains("since it was applied"));
    assert_eq!(at(&home, "themes/a.json"), Some(theme("#666666")));
    std::fs::remove_dir_all(&home.dir).unwrap();
}

#[test]
fn only_the_three_folders_can_be_written() {
    let home = home();
    for path in ["config.toml", "keys.json", "themes/../config.toml", "/etc/passwd", "themes/.x.json", "themes/a.toml", "themes/sub/a.json", "mods/x", "mods/../x/y", "sessions/a.json",
        "proposals/1.json", "mods/confirm/main.js", "mods/Confirm/main.js", "mods/x/gpui-shell.json", "themes/graphite.json", "layouts/default.json", "themes\\a.json"] {
        let refused = proposal(&home, json!([{"file": path, "text": "{}"}]));
        assert!(refused.is_err(), "{path}");
    }
    #[cfg(unix)]
    {
        let outside = home.dir.join("outside.json");
        std::fs::write(&outside, "mine").unwrap();
        std::os::unix::fs::symlink(&outside, home.dir.join("themes/link.json")).unwrap();
        std::fs::create_dir(home.dir.join("elsewhere")).unwrap();
        std::fs::create_dir(home.dir.join("mods")).unwrap();
        std::os::unix::fs::symlink(home.dir.join("elsewhere"), home.dir.join("mods/linked")).unwrap();
        for path in ["themes/link.json", "mods/linked/main.js"] {
            let problems = proposal(&home, json!([{"file": path, "text": if path.ends_with("js") { "x".to_owned() } else { theme("#111111") }}])).unwrap().prepare(&home).err().unwrap();
            assert!(problems[0].contains("symlink"), "{problems:?}");
        }
        // Planted after the question: still refused.
        let ready = prepared(&home, json!([{"file": "themes/new.json", "text": theme("#111111")}]));
        std::os::unix::fs::symlink(&outside, home.dir.join("themes/new.json")).unwrap();
        assert!(ready.apply(&home).unwrap_err().contains("symlink"));
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "mine");
    }
    std::fs::remove_dir_all(&home.dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_failed_write_puts_back_what_was_written() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = home();
    std::fs::write(&home.config, CONFIG).unwrap();
    std::fs::write(home.dir.join("themes/a.json"), theme("#111111")).unwrap();
    let locked = home.dir.join("mods/locked");
    std::fs::create_dir_all(&locked).unwrap();
    let ready = prepared(&home, json!([{"set": "canvas.gap", "value": 30}, {"file": "themes/a.json", "text": theme("#444444")}, {"file": "mods/locked/main.js", "text": "x"}]));
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let error = ready.apply(&home).unwrap_err();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(error.ends_with("nothing was changed"), "{error}");
    assert_eq!(at(&home, "config.toml").as_deref(), Some(CONFIG));
    assert_eq!(at(&home, "themes/a.json"), Some(theme("#111111")));
    std::fs::remove_dir_all(&home.dir).unwrap();
}

#[test]
fn every_problem_comes_back_at_once() {
    let home = home();
    let problems = proposal(&home, json!([
        {"set": "canvas.gap", "value": "wide"},
        {"set": "agents.allow", "value": []},
        {"key": "cmd-nothing", "command": "tab.new"},
        {"key": "ctrl-alt-j", "command": "no.such"},
        {"key": "ctrl-alt-j", "command": "orchestrator.run"},
        {"file": "themes/a.json", "text": "{}"},
        {"file": "layouts/a.json", "text": "[]"},
        {"file": "mods/a/main.js", "text": "a\u{202e}b"},
    ])).unwrap_err();
    assert_eq!(problems.len(), 8, "{problems:?}");
    // What `canopy check` says, for a mod written whole beside the user's own.
    let broken = proposal(&home, json!([{"file": "mods/a/main.js", "text": "BROKEN"}, {"file": "mods/b/other.js", "text": "x"}])).unwrap();
    let problems = broken.check_mods(&home, &|dir| Err(std::fs::read_to_string(dir.join("main.js")).unwrap())).unwrap_err();
    assert_eq!(problems, ["mods/a: BROKEN", "mods/b: a mod needs main.js"]);
    assert!(!home.dir.join("mods").exists() && !home.dir.join("proposals/check/0").exists());
    std::fs::remove_dir_all(&home.dir).unwrap();
}

#[test]
fn always_allow_never_covers_mods_guarded_settings_or_the_users_keys() {
    let home = home();
    std::fs::write(&home.config, "[keys.global]\n\"ctrl-alt-u\" = \"tab.close\"\n").unwrap();
    let allowable = |changes: Value| prepared(&home, changes).allowable();
    assert_eq!(allowable(json!([{"set": "canvas.gap", "value": 30}, {"key": "Ctrl+Alt+J", "command": "tab.new"}, {"file": "themes/a.json", "text": theme("#111111")}])),
        Some(vec!["canvas.gap".into(), "keys.global.ctrl-alt-j=\"tab.new\"".into(), "themes/a.json".into()]));
    assert_eq!(allowable(json!([{"file": "mods/a/main.js", "text": "x"}])), None);
    assert_eq!(allowable(json!([{"set": "updates.check", "value": false}])), None);
    assert_eq!(allowable(json!([{"key": "ctrl-alt-u", "command": "tab.new"}])), None);
    std::fs::remove_dir_all(&home.dir).unwrap();
}

#[test]
fn keys_and_diffs_read_as_config_writes_them() {
    assert_eq!(stroke("Ctrl+B C").unwrap(), "ctrl-b c");
    assert_eq!(stroke("shift-ctrl-J").unwrap(), "ctrl-shift-j");
    assert!(stroke("ctrl-alt-shift-escape").is_err());
    assert!(stroke("ctrl-").is_err() && stroke("").is_err());
    let old: String = (1..=20).map(|i| format!("{i}\n")).collect();
    let new = old.replace("10\n", "ten\n");
    assert_eq!(unified(&old, &new).0, "@@ -7,7 +7,7 @@\n 7\n 8\n 9\n-10\n+ten\n 11\n 12\n 13\n");
}
