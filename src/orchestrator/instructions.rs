//! The user's own instructions for the orchestrator: plain Markdown in the app home,
//! `orchestrator/rules.md` (always loaded) and `orchestrator/instructions/<name>.md` (only a
//! name and one line each are loaded; the rest is read when asked for). Nothing is read from a
//! repository or through a link. See docs/wiki/Orchestrator-Instructions.md.

use std::io::Read as _;
use std::path::{Path, PathBuf};

/// The most of rules.md that is loaded.
const RULES_BYTES: usize = 2048;
/// The most one instruction file may hold.
const FILE_BYTES: usize = 4096;
/// The most files listed, and the longest description and name.
const FILES: usize = 20;
const DESCRIPTION_CHARS: usize = 80;
const NAME_CHARS: usize = 40;

/// The folder, in the app home.
fn dir() -> PathBuf { crate::mods::app_dir().join("orchestrator") }

struct Instruction {
    name: String,
    description: String,
    body: String,
}

/// What the folder holds now.
#[derive(Default)]
pub struct Instructions {
    rules: String,
    files: Vec<Instruction>,
    /// What was left out and why, for a toast.
    pub problems: Vec<String>,
}

/// A regular file's text, read up to one byte over `most`; `None` for a link, a folder or
/// something unreadable.
fn text(path: &Path, most: usize) -> Option<String> {
    if !std::fs::symlink_metadata(path).ok()?.is_file() { return None; }
    let mut bytes = vec![];
    std::fs::File::open(path).ok()?.take(most as u64 + 1).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// `text` without its `<!-- -->` comments, which are for the person reading the file.
fn uncommented(mut text: &str) -> String {
    let mut out = String::new();
    while let Some((before, rest)) = text.split_once("<!--") {
        out.push_str(before);
        text = rest.split_once("-->").map_or("", |(_, after)| after);
    }
    out.push_str(text);
    out.trim().to_owned()
}

/// The `description:` of the front matter, and what follows it.
fn parts(text: &str) -> Option<(String, String)> {
    let text = text.replace("\r\n", "\n");
    let (head, body) = text.strip_prefix("---\n")?.split_once("\n---")?;
    let description = head.lines().find_map(|l| l.strip_prefix("description:"))?.trim().trim_matches(['"', '\'']);
    let description: String = description.chars().filter(|c| !c.is_control()).take(DESCRIPTION_CHARS).collect();
    (!description.is_empty()).then(|| (description, body.trim().to_owned()))
}

impl Instructions {
    /// The app home's instructions, or nothing when `orchestrator.instructions` is off.
    pub fn of(on: bool) -> Self { if on { Self::load(&dir()) } else { Self::default() } }

    /// Reads the folder `root`.
    pub fn load(root: &Path) -> Self {
        let mut out = Self::default();
        if let Some(rules) = text(&root.join("rules.md"), RULES_BYTES * 4) {
            let mut rules = uncommented(&rules);
            if rules.len() > RULES_BYTES {
                let mut at = RULES_BYTES;
                while !rules.is_char_boundary(at) { at -= 1; }
                at = rules[..at].rfind('\n').unwrap_or(at);
                rules.truncate(at);
                out.problems.push(format!("rules.md is over {RULES_BYTES} bytes: only its first part is loaded"));
            }
            out.rules = rules;
        }
        let folder = root.join("instructions");
        if !std::fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir()) { return out; }
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "md")).collect();
        paths.sort();
        for path in paths {
            let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let name = file.trim_end_matches(".md").to_owned();
            let valid = !name.is_empty() && name.len() <= NAME_CHARS && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            let why = match text(&path, FILE_BYTES) {
                _ if !valid => "its name may only hold a-z, 0-9 and -".to_owned(),
                _ if out.files.len() == FILES => format!("only {FILES} files are listed"),
                None => "it is a link or cannot be read".to_owned(),
                Some(text) if text.len() > FILE_BYTES => format!("it is over {FILE_BYTES} bytes"),
                Some(text) => match parts(&text) {
                    Some((description, body)) => { out.files.push(Instruction { name, description, body }); continue; }
                    None => "it has no description: line between --- lines at the top".to_owned(),
                },
            };
            out.problems.push(format!("{file} is not used: {why}"));
        }
        out
    }

    pub fn names(&self) -> Vec<String> { self.files.iter().map(|f| f.name.clone()).collect() }

    /// The text of the file called `name`.
    pub fn body(&self, name: &str) -> Result<&str, String> {
        self.files.iter().find(|f| f.name == name).map(|f| f.body.as_str()).ok_or_else(|| {
            let names = self.names();
            if names.is_empty() { "the user has no instruction files".into() } else { format!("no instruction file \"{name}\". There are: {}", names.join(", ")) }
        })
    }

    /// What the session's instructions carry: the rules in full and one line per file. Empty when
    /// there is neither.
    pub fn section(&self) -> String {
        let mut out = String::new();
        if !self.rules.is_empty() { out.push_str(&format!("\n\n## The user's rules\nFollow them.\n{}", self.rules)); }
        if !self.files.is_empty() {
            out.push_str("\n\n## The user's instruction files\nlook instructions <name> reads one; delegate with use gives them to a helper.");
            for f in &self.files { out.push_str(&format!("\n{}: {}", f.name, f.description)); }
        }
        out
    }
}

const RULES: &str = "<!--
Rules the orchestrator always follows, for example:

- Keep my canvas tiled, and color review helpers orange.

Text inside a comment like this one is not loaded. Only the first 2 KB are.
Files in instructions/ are read only when needed or asked for.
-->
";
const EXAMPLE: &str = "---
description: How I want code reviewed
---
Review for bugs first, then for code that can be deleted.
Report at most five findings, each with its file and line. Do not edit files.
";

/// Creates rules.md, and an example beside it when there is no instructions folder yet. Returns
/// rules.md. Runs only when the user picks "Edit instructions".
pub fn edit() -> std::io::Result<PathBuf> { seed(&dir()) }

fn seed(root: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    let folder = root.join("instructions");
    if !folder.exists() {
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("review.md"), EXAMPLE)?;
    }
    let rules = root.join("rules.md");
    if !rules.exists() { std::fs::write(&rules, RULES)?; }
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_capped_named_and_never_followed_through_a_link() {
        let root = std::env::temp_dir().join(format!("canopy-instructions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(Instructions::load(&root).section(), "", "nothing there, nothing loaded");
        seed(&root).unwrap();
        let fresh = Instructions::load(&root);
        assert_eq!(fresh.names(), ["review"]);
        assert!(!fresh.section().contains("rules"), "the template is a comment: {}", fresh.section());
        std::fs::write(root.join("rules.md"), "Tile everything.\n".repeat(200)).unwrap();
        let file = |name: &str, text: &str| std::fs::write(root.join("instructions").join(name), text).unwrap();
        file("Bad Name.md", "---\ndescription: x\n---\n");
        file("plain.md", "no front matter");
        file("big.md", &format!("---\ndescription: x\n---\n{}", "a".repeat(FILE_BYTES)));
        std::fs::write(root.join("secret"), "---\ndescription: x\n---\nsecret").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("secret"), root.join("instructions/link.md")).unwrap();
        let loaded = Instructions::load(&root);
        assert_eq!(loaded.names(), ["review"]);
        assert!(loaded.rules.len() <= RULES_BYTES && loaded.rules.ends_with("Tile everything."), "cut at a line");
        assert_eq!(loaded.problems.len(), if cfg!(unix) { 5 } else { 4 }, "{:?}", loaded.problems);
        assert!(loaded.body("review").unwrap().starts_with("Review for bugs"));
        assert!(loaded.body("../secret").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
