// Modified for Canopy.
use std::process::Command;

#[test]
fn skill_prints_the_window_manual() {
    let output = Command::new(env!("CARGO_BIN_EXE_canopy")).arg("--skill").output().unwrap();
    assert!(output.status.success());
    let skill = String::from_utf8(output.stdout).unwrap();
    assert!(skill.starts_with(include_str!("../src/skill/SKILL.md").trim_end()));
    // The loaded part stays short; references hold the depth.
    assert!(include_str!("../src/skill/SKILL.md").lines().count() < 200, "SKILL.md must stay under 200 lines");
    assert!(skill.starts_with("---\nname: canopy\n"));
    for trigger in ["open a page", "check a UI", "screenshot", "localhost", "devtools", "browser"] {
        assert!(skill.lines().nth(2).unwrap().contains(trigger), "{trigger}");
    }
    assert!(skill.contains("## Show and check things in Canopy"));
    assert!(skill.contains("instead of opening an external Chrome window or a Chrome DevTools"));
    assert!(skill.contains("`--no-wire` to opt out"));
    assert!(skill.contains("hc --skill"));
    for reference in ["simulator", "browser", "panes-and-canvas", "mods", "customize"] {
        assert!(skill.contains(&format!("<!-- references/{reference}.md -->")), "{reference}");
    }
}
