//! Canopy's skill, its references, and the session plugin used by supported agents.
//! The plugin lives in the app home. Other supported agents load the skill from
//! their global skills folder. See docs/wiki/Agent-Setup.md.

use std::path::{Path, PathBuf};

/// Canopy's skills: each a folder name and its files, by path inside `<skills>/<name>/`.
/// SKILL.md comes first: its mark says the folder is Canopy's. A harness loads SKILL.md by its
/// description, and the agent opens a reference when SKILL.md sends it there.
const SKILLS: &[(&str, &[(&str, &str)])] = &[
    ("canopy", &[
        ("SKILL.md", include_str!("skill/SKILL.md")),
        ("references/simulator.md", include_str!("skill/references/simulator.md")),
        ("references/browser.md", include_str!("skill/references/browser.md")),
        ("references/panes-and-canvas.md", include_str!("skill/references/panes-and-canvas.md")),
        ("references/mods.md", include_str!("skill/references/mods.md")),
        ("references/customize.md", include_str!("skill/references/customize.md")),
    ]),
    // Its own folder and description, so harnesses load it for "mock this up" or "draw the flow".
    ("canopy-visuals", &[
        ("SKILL.md", include_str!("skill/visuals/SKILL.md")),
        ("references/kit.md", include_str!("skill/visuals/references/kit.md")),
        ("references/charts.md", include_str!("skill/visuals/references/charts.md")),
        ("references/diagrams.md", include_str!("skill/visuals/references/diagrams.md")),
    ]),
];
/// Identifies each file Canopy installed.
const MARK: &str = "<!-- Installed by Canopy, rewritten on start. `canopy skill remove` deletes it. -->";

fn text(body: &str) -> String { format!("{}\n\n{MARK}\n", body.trim_end()) }

/// `canopy --skill`: each skill's SKILL.md, then its references under their paths, for harnesses without skills.
pub fn printed() -> String {
    let mut out = String::new();
    for (name, files) in SKILLS {
        for (path, body) in *files {
            // The first skill reads as it always has; later ones are named by their folder.
            let label = if *name == SKILLS[0].0 { (*path).to_owned() } else { format!("{name}/{path}") };
            if !out.is_empty() { out.push_str(&format!("\n\n<!-- {label} -->\n\n")); }
            out.push_str(body.trim_end());
        }
    }
    out.push('\n');
    out
}

enum File {
    Missing,
    Foreign,
    Owned(Vec<u8>),
}

fn installed_file(path: &Path) -> std::io::Result<File> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => Ok(File::Foreign),
        Ok(_) => {
            let bytes = std::fs::read(path)?;
            if bytes.split(|&b| b == b'\n').any(|line| line == MARK.as_bytes()) {
                Ok(File::Owned(bytes))
            } else {
                Ok(File::Foreign)
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(File::Missing),
        Err(e) => Err(e),
    }
}

/// Accepts a missing directory or a real directory. A link belongs to its creator.
fn skill_directory(path: &Path) -> std::io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

/// Installs every Canopy skill into a skills folder; whether any file was written.
pub fn install(dir: &Path) -> std::io::Result<bool> {
    let mut wrote = false;
    for (name, files) in SKILLS { wrote |= install_skill(&dir.join(name), files)?; }
    Ok(wrote)
}

/// Removes every Canopy skill from a skills folder; whether any was removed.
pub fn remove(dir: &Path) -> std::io::Result<bool> {
    let mut removed = false;
    for (name, files) in SKILLS { removed |= remove_skill(&dir.join(name), files)?; }
    Ok(removed)
}

/// Installs missing files and updates marked files. A foreign SKILL.md reserves the folder.
fn install_skill(dir: &Path, files: &[(&str, &str)]) -> std::io::Result<bool> {
    if !skill_directory(&dir)? { return Ok(false); }
    let (main, references) = files.split_first().unwrap();
    let skill = installed_file(&dir.join(main.0))?;
    if matches!(skill, File::Foreign) { return Ok(false); }
    let mut wrote = false;
    let mut write = |path: &Path, body, existing| -> std::io::Result<()> {
        let text = text(body);
        if matches!(existing, File::Foreign) || matches!(existing, File::Owned(old) if old == text.as_bytes()) {
            return Ok(());
        }
        std::fs::create_dir_all(path.parent().unwrap())?;
        crate::persist::write_atomic(path, text.as_bytes())?;
        wrote = true;
        Ok(())
    };
    if skill_directory(&dir.join("references"))? {
        for (path, body) in references {
            let path = dir.join(path);
            write(&path, body, installed_file(&path)?)?;
        }
    }
    // Publish the entry point after its references so a later start can finish an interrupted install.
    write(&dir.join(main.0), main.1, skill)?;
    Ok(wrote)
}

/// Removes marked files, leaving SKILL.md until last so cleanup can be retried.
fn remove_skill(dir: &Path, files: &[(&str, &str)]) -> std::io::Result<bool> {
    let (main, references) = files.split_first().unwrap();
    let skill = dir.join(main.0);
    if !skill_directory(&dir)? || !matches!(installed_file(&skill)?, File::Owned(_)) {
        return Ok(false);
    }
    let reference_dir = dir.join("references");
    if skill_directory(&reference_dir)? {
        for (path, _) in references {
            let path = dir.join(path);
            if matches!(installed_file(&path)?, File::Owned(_)) { std::fs::remove_file(path)?; }
        }
        let _ = std::fs::remove_dir(reference_dir);
    }
    std::fs::remove_file(skill)?;
    let _ = std::fs::remove_dir(dir);
    Ok(true)
}

/// The launch flag points at this directory. Surviving agents keep the same path
/// when the window restarts.
pub fn session_bundle() -> PathBuf {
    crate::mods::app_dir().join("agents/canopy")
}

fn install_bundle(dir: &Path, hooks: &serde_json::Value) -> std::io::Result<()> {
    install(&dir.join("skills"))?;
    let manifest = serde_json::json!({
        "name": "canopy",
        "description": "Canopy panes, terminal wiring, and session hooks",
    });
    for (path, contents) in [
        ("hooks/hooks.json", serde_json::json!({ "hooks": hooks })),
        (".claude-plugin/plugin.json", manifest),
    ] {
        let path = dir.join(path);
        let contents = contents.to_string();
        if std::fs::read(&path).is_ok_and(|old| old == contents.as_bytes()) { continue; }
        std::fs::create_dir_all(path.parent().unwrap())?;
        crate::persist::write_atomic(&path, contents.as_bytes())?;
    }
    Ok(())
}

fn remove_bundle_files(dir: &Path) -> std::io::Result<bool> {
    let mut removed = false;
    for name in ["hooks/hooks.json", ".claude-plugin/plugin.json"] {
        let path = dir.join(name);
        match std::fs::remove_file(&path) {
            Ok(()) => removed = true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
            Err(e) => return Err(e),
        }
        let _ = std::fs::remove_dir(path.parent().unwrap());
    }
    Ok(removed)
}

/// On the window thread: installs for every installed agent with a skills folder, off-thread. Best effort, logged.
#[cfg(not(test))]
pub fn install_for_installed() -> std::io::Result<()> {
    if let Some(hooks) = crate::programs::plugin_hooks() { install_bundle(&session_bundle(), &hooks)?; }
    let folders = crate::programs::skill_folders();
    let list = crate::programs::startable();
    std::thread::spawn(move || {
        let commands: Vec<String> = list.iter().filter_map(|a| a["run"][0].as_str().map(str::to_owned)).collect();
        let found = match crate::mods::installed_cached(None, commands, crate::programs::installed) {
            Ok(found) => found,
            Err(e) => { tracing::warn!("Canopy skill: {e}"); return; }
        };
        let mut seen = std::collections::HashSet::new();
        for (command, dir, not_here) in folders {
            if !found.contains(&command) || !seen.insert(dir.clone()) { continue; }
            let update = if not_here { remove(&dir) } else { install(&dir) };
            match update {
                Ok(true) => tracing::info!("updated Canopy skills in {}", dir.display()),
                Ok(false) => {}
                Err(e) => tracing::warn!("Canopy skill: {}: {e}", dir.display()),
            }
        }
    });
    Ok(())
}

/// `canopy skill remove`; the exit code.
pub fn cli(args: &[String]) -> i32 {
    if args != ["remove"] {
        eprintln!("usage: canopy skill remove");
        return 2;
    }
    let _ = crate::programs::load();
    let mut seen = std::collections::HashSet::new();
    let mut removed = false;
    let mut failed = false;
    let folders = crate::programs::skill_folders().into_iter().map(|(_, dir, _)| dir)
        .chain(std::iter::once(session_bundle().join("skills")));
    for dir in folders {
        if !seen.insert(dir.clone()) { continue; }
        for (name, files) in SKILLS {
            let path = dir.join(name).join("SKILL.md");
            match remove_skill(&dir.join(name), files) {
                Ok(true) => { println!("removed {}", path.display()); removed = true; }
                Ok(false) => {}
                Err(e) => { eprintln!("canopy skill: {}: {e}", path.display()); failed = true; }
            }
        }
    }
    match remove_bundle_files(&session_bundle()) {
        Ok(was_removed) => removed |= was_removed,
        Err(e) => { eprintln!("canopy skill: {e}"); failed = true; }
    }
    if !removed { println!("no Canopy skill installed"); }
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canopy skill's files.
    const FILES: &[(&str, &str)] = SKILLS[0].1;

    struct Temp(std::path::PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            Self(std::env::temp_dir().join(format!("canopy-skill-{}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))))
        }
        fn path(&self) -> std::path::PathBuf { self.0.join("canopy/SKILL.md") }
    }
    impl Drop for Temp {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn install_is_idempotent() {
        let dir = Temp::new();
        assert!(install(&dir.0).unwrap());
        let first = std::fs::read(dir.path()).unwrap();
        assert_eq!(first, text(FILES[0].1).as_bytes());
        for (name, files) in SKILLS {
            for (path, body) in *files { assert_eq!(std::fs::read_to_string(dir.0.join(name).join(path)).unwrap(), text(body)); }
        }
        assert!(!install(&dir.0).unwrap());
        assert_eq!(std::fs::read(dir.path()).unwrap(), first);
    }

    #[test]
    fn session_bundle_contains_the_skill_and_declared_hooks() {
        let dir = Temp::new();
        let hooks = serde_json::json!({ "SessionStart": [] });
        install_bundle(&dir.0, &hooks).unwrap();
        assert!(dir.0.join("skills/canopy/SKILL.md").is_file() && dir.0.join("skills/canopy-visuals/SKILL.md").is_file());
        let read = |path| serde_json::from_slice::<serde_json::Value>(&std::fs::read(dir.0.join(path)).unwrap()).unwrap();
        assert_eq!(read(".claude-plugin/plugin.json")["name"], "canopy");
        assert_eq!(read("hooks/hooks.json")["hooks"], hooks);
        std::fs::write(dir.0.join("hooks/other"), "keep").unwrap();
        assert!(remove(&dir.0.join("skills")).unwrap());
        assert!(remove_bundle_files(&dir.0).unwrap());
        assert!(dir.0.join("hooks/other").exists());
        assert!(!dir.0.join("hooks/hooks.json").exists());
        assert!(!dir.0.join(".claude-plugin").exists());
    }

    #[test]
    fn install_updates_canopys_text() {
        let dir = Temp::new();
        std::fs::create_dir_all(dir.0.join("canopy")).unwrap();
        std::fs::write(dir.path(), format!("old\n{MARK}")).unwrap();
        assert!(install(&dir.0).unwrap());
        assert_eq!(std::fs::read_to_string(dir.path()).unwrap(), text(FILES[0].1));
    }

    #[test]
    fn foreign_skill_stays_untouched() {
        let dir = Temp::new();
        std::fs::create_dir_all(dir.0.join("canopy")).unwrap();
        std::fs::write(dir.path(), "someone else's skill\n").unwrap();
        assert!(install(&dir.0).unwrap(), "the other skills still install");
        assert!(!dir.0.join("canopy/references").exists());
        assert!(dir.0.join("canopy-visuals/SKILL.md").is_file());
        assert!(remove(&dir.0).unwrap());
        assert_eq!(std::fs::read(dir.path()).unwrap(), b"someone else's skill\n");
    }

    #[test]
    fn remove_keeps_other_files() {
        let dir = Temp::new();
        assert!(!remove(&dir.0).unwrap());
        install(&dir.0).unwrap();
        assert!(remove(&dir.0).unwrap());
        assert!(!dir.0.join("canopy").exists() && !dir.0.join("canopy-visuals").exists(), "references/ and the skill folders go too");
        install(&dir.0).unwrap();
        let extra = dir.0.join("canopy/extra");
        std::fs::write(&extra, "keep").unwrap();
        assert!(remove(&dir.0).unwrap());
        assert!(!dir.path().exists());
        assert_eq!(std::fs::read_to_string(extra).unwrap(), "keep");
    }

    #[test]
    fn install_and_remove_preserve_unmarked_references() {
        let dir = Temp::new();
        let foreign = dir.0.join("canopy/references/browser.md");
        std::fs::create_dir_all(foreign.parent().unwrap()).unwrap();
        // Foreign files can also be binary or predate the main skill.
        std::fs::write(&foreign, b"custom\xff").unwrap();
        assert!(install(&dir.0).unwrap());
        let owned = dir.0.join("canopy/references/simulator.md");
        assert!(owned.exists());
        assert_eq!(std::fs::read(&foreign).unwrap(), b"custom\xff");
        std::fs::write(&owned, format!("older\n{MARK}\n")).unwrap();
        assert!(install(&dir.0).unwrap());
        assert_eq!(std::fs::read_to_string(&owned).unwrap(), text(FILES[1].1));
        assert!(remove(&dir.0).unwrap());
        assert!(!owned.exists());
        assert_eq!(std::fs::read(&foreign).unwrap(), b"custom\xff");
    }

    #[test]
    fn skill_has_discoverable_frontmatter_and_links_every_reference() {
        for (name, files) in SKILLS {
            let skill = files[0].1;
            assert!(skill.starts_with(&format!("---\nname: {name}\ndescription: ")), "{name}");
            // A reference SKILL.md never names is one no agent opens; mods.md links customize.md itself.
            for (path, _) in &files[1..] { assert!(skill.contains(&format!("]({path})")), "{name}/SKILL.md links {path}"); }
        }
    }
}
