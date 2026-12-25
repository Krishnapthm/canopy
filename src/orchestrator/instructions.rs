//! The user's own instructions for the orchestrator: plain Markdown in the app home,
//! `orchestrator/rules.md` (always loaded) and `orchestrator/instructions/<name>.md` (only a
//! name and one line each are loaded; the rest is read when asked for). Nothing is read from a
//! repository or through a link. See docs/site/content/instructions.md.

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
pub fn dir() -> PathBuf { crate::mods::app_dir().join("orchestrator") }

fn valid_name(name: &str) -> bool { !name.is_empty() && name.len() <= NAME_CHARS && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') }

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
            let unread = rules.len() > RULES_BYTES * 4;
            let mut rules = uncommented(&rules);
            if rules.len() > RULES_BYTES {
                let mut at = RULES_BYTES;
                while !rules.is_char_boundary(at) { at -= 1; }
                at = rules[..at].rfind('\n').unwrap_or(at);
                rules.truncate(at);
                out.problems.push(format!("rules.md is over {RULES_BYTES} bytes: only its first part is loaded"));
            } else if unread {
                out.problems.push(format!("rules.md is over {} bytes, comments included: what follows that is not read", RULES_BYTES * 4));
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
            let valid = valid_name(&name);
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

// ---- changes to these files and to memory ----------------------------------------------

/// One file as a change leaves it, and as it was; `None`: not there. Undo is [`FileWrite::back`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileWrite {
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: Option<String>,
    /// One of the orchestrator's own files: never written through a link.
    pub own: bool,
}

/// Whether `path` is there and is not a plain file or folder of its own.
fn linked(path: &Path) -> bool { std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) }

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

impl FileWrite {
    pub fn back(&self) -> Self { Self { path: self.path.clone(), before: self.after.clone(), after: self.before.clone(), own: self.own } }

    /// The file's name, as a message says it.
    pub fn name(&self) -> String { self.path.file_name().unwrap_or_default().to_string_lossy().into_owned() }

    /// Writes `after`, atomically, when the file still reads `before`.
    pub fn apply(&self) -> Result<(), String> {
        let (path, name) = (&self.path, self.name());
        if self.own && (linked(path) || path.parent().is_some_and(linked)) { return Err(format!("{name} is behind a link: it is not changed")); }
        if read(path)? != self.before { return Err(format!("{name} changed since: it is left as it is")); }
        let failed = |e: std::io::Error| format!("cannot write {name}: {e}");
        match &self.after {
            Some(text) => {
                if let Some(folder) = path.parent() { std::fs::create_dir_all(folder).map_err(failed)?; }
                crate::persist::write_atomic(path, text).map_err(failed)
            }
            None => std::fs::remove_file(path).map_err(failed),
        }
    }
}

/// The byte ranges of `text` inside `<!-- -->`; one never closed runs to the end.
fn comments(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = vec![];
    let mut at = 0;
    while let Some(start) = text[at..].find("<!--").map(|i| at + i) {
        at = text[start..].find("-->").map_or(text.len(), |i| start + i + 3);
        out.push(start..at);
    }
    out
}

/// The change the `rules` action asks of the folder `root`: `file` is "rules" or an instruction
/// file's name. `old`, found once outside comments, becomes `new` (empty: removed). Without `old`,
/// `new` is added at the end, creating the file (an instruction file needs `description`); an
/// empty `new` then deletes an instruction file. Every other byte stays. Nothing is written here.
pub fn plan(root: &Path, file: &str, old: Option<&str>, new: &str, description: Option<&str>) -> Result<FileWrite, String> {
    let odd = |t: &str| t.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r')) || t.contains("<!--") || t.contains("-->");
    if odd(new) || old.is_some_and(odd) { return Err("rules and instructions are plain text, without comment marks or control characters".into()); }
    let name = file.trim().trim_start_matches("instructions/").trim_end_matches(".md");
    let rules = name == "rules";
    if !rules && !valid_name(name) { return Err(format!("\"{file}\" is not rules or an instruction file's name (a-z, 0-9 and -, up to {NAME_CHARS})")); }
    let folder = if rules { root.to_owned() } else { root.join("instructions") };
    let path = folder.join(format!("{name}.md"));
    if [root, &folder, &path].into_iter().any(linked) { return Err(format!("{name}.md is behind a link: it is not changed")); }
    if std::fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) { return Err(format!("{name}.md is not a file")); }
    let before = read(&path)?;
    let missing = || format!("there is no {name}.md");
    if description.is_some() && (rules || before.is_some()) { return Err("description is only for a new instruction file".into()); }
    let new = new.trim_matches(['\n', '\r']);
    let after = match (old, &before) {
        (Some(_), None) => return Err(missing()),
        (Some(old), Some(text)) => {
            let hidden = comments(text);
            let found: Vec<usize> = text.match_indices(old).map(|(at, _)| at).filter(|&at| !hidden.iter().any(|c| at < c.end && at + old.len() > c.start)).collect();
            let [at] = found[..] else {
                return Err(if found.is_empty() { format!("that old text is not in {name}.md: copy it exactly") } else { format!("that old text is in {name}.md {} times: give more of it", found.len()) });
            };
            let mut end = at + old.len();
            // Removing whole lines takes their line end with them.
            if new.is_empty() && (at == 0 || text[..at].ends_with('\n')) && !old.ends_with('\n') {
                end += ["\r\n", "\n"].into_iter().find(|n| text[end..].starts_with(n)).map_or(0, str::len);
            }
            Some(format!("{}{new}{}", &text[..at], &text[end..]))
        }
        (None, _) if new.trim().is_empty() => {
            if rules { return Err("to remove a rule, give old: the text to take out".into()); }
            if before.is_none() { return Err(missing()); }
            None
        }
        (None, Some(text)) => {
            let gap = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
            Some(format!("{text}{gap}{new}\n"))
        }
        (None, None) if rules => Some(format!("{new}\n")),
        (None, None) => {
            let description = description.map(str::trim).filter(|d| !d.is_empty()).ok_or("a new instruction file needs a description")?;
            if description.chars().count() > DESCRIPTION_CHARS || description.chars().any(char::is_control) { return Err(format!("a description is one line of up to {DESCRIPTION_CHARS} characters")); }
            if Instructions::load(root).files.len() >= FILES { return Err(format!("{FILES} instruction files are the most: delete one first")); }
            Some(format!("---\ndescription: {description}\n---\n{new}\n"))
        }
    };
    // Over a limit is refused, never cut.
    if let Some(text) = &after {
        if rules {
            let loaded = uncommented(text);
            if loaded.len() > RULES_BYTES || text.len() > RULES_BYTES * 4 { return Err(format!("that makes rules.md longer than the {RULES_BYTES} bytes that are loaded: shorten a rule first")); }
            if !loaded.contains(new.trim()) { return Err("that would land inside a comment of rules.md, where it is not loaded".into()); }
        } else {
            if text.len() > FILE_BYTES { return Err(format!("that makes {name}.md longer than {FILE_BYTES} bytes")); }
            if parts(text).is_none() { return Err(format!("that leaves {name}.md without its description: line")); }
        }
    }
    Ok(FileWrite { path, before, after, own: true })
}

/// Makes a memory change in `store` and returns what it wrote. A change that fails leaves every
/// file as it was.
pub fn change_memory(store: &crate::memory::Store, edit: &super::MemoryEdit) -> Result<Vec<FileWrite>, String> {
    let before = store.files();
    let result = match edit {
        super::MemoryEdit::Remember(text) => store.remember(None, text).map(drop),
        super::MemoryEdit::Revise { old, new } => store.revise(old, new, crate::memory::now()),
    };
    let after = store.files();
    let text = |files: &[(PathBuf, String)], path: &Path| files.iter().find(|f| f.0 == path).map(|f| f.1.clone());
    let writes: Vec<FileWrite> = after.iter().map(|f| &f.0).chain(before.iter().map(|f| &f.0).filter(|p| text(&after, p).is_none()))
        .map(|p| FileWrite { path: p.clone(), before: text(&before, p), after: text(&after, p), own: false })
        .filter(|w| w.before != w.after).collect();
    if let Err(e) = result {
        for write in &writes { if let Err(e) = write.back().apply() { tracing::warn!("memory: {e}"); } }
        return Err(e.to_string());
    }
    Ok(writes)
}

/// The lines a change took out and put in, apart from memory's tombstones and front matter.
pub fn changed_lines(writes: &[FileWrite]) -> (Vec<String>, Vec<String>) {
    let (mut removed, mut added) = (vec![], vec![]);
    for write in writes.iter().filter(|w| w.name() != "forgotten.md") {
        let lines = |text: &Option<String>| text.as_deref().unwrap_or_default().lines().map(str::to_owned).filter(|l| !l.trim().is_empty() && l != "---").collect::<Vec<_>>();
        let (mut before, mut after) = (lines(&write.before), lines(&write.after));
        before.retain(|line| match after.iter().position(|a| a == line) { Some(at) => { after.remove(at); false } None => true });
        removed.append(&mut before);
        added.append(&mut after);
    }
    (removed, added)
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

    #[test]
    fn a_rules_file_too_long_to_read_is_reported() {
        let root = std::env::temp_dir().join(format!("canopy-long-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let rules = format!("- Tile.\n<!--\n{}-->\n- Be brief.\n", "a note\n".repeat(RULES_BYTES));
        std::fs::write(root.join("rules.md"), rules).unwrap();
        let loaded = Instructions::load(&root);
        assert_eq!(loaded.rules, "- Tile.");
        assert!(matches!(loaded.problems.as_slice(), [p] if p.contains("not read")), "{:?}", loaded.problems);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_change_keeps_every_other_byte_and_refuses_what_it_cannot_do_exactly() {
        let root = std::env::temp_dir().join(format!("canopy-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let rules = "<!--\n- Tile.\n-->\n- Tile.\n- Be brief.\n";
        std::fs::write(root.join("rules.md"), rules).unwrap();
        let change = |old: Option<&str>, new: &str| plan(&root, "rules", old, new, None).map(|w| w.after.unwrap());
        assert_eq!(change(Some("- Tile."), "").unwrap(), "<!--\n- Tile.\n-->\n- Be brief.\n", "the one in the comment stays");
        assert_eq!(change(Some("brief"), "short").unwrap(), rules.replace("brief", "short"));
        for (old, new, why) in [(Some("nope"), "x", "not in"), (Some("- "), "x", "2 times"), (None, "<!-- x", "plain text"), (None, "", "give old")] {
            assert!(change(old, new).unwrap_err().contains(why), "{old:?} {new}");
        }
        assert!(change(None, &"a".repeat(RULES_BYTES)).unwrap_err().contains("longer"));
        for file in ["../rules", "a/b", "/etc/passwd", "Bad"] { assert!(plan(&root, file, None, "x", Some("d")).is_err(), "{file}"); }
        assert!(plan(&root, "new", None, "x", None).unwrap_err().contains("description"));
        plan(&root, "new", None, "Body.", Some("What it is")).unwrap().apply().unwrap();
        assert_eq!(Instructions::load(&root).body("new").unwrap(), "Body.");
        plan(&root, "new", None, "", None).unwrap().apply().unwrap();
        assert!(!root.join("instructions/new.md").exists());
        #[cfg(unix)]
        {
            std::fs::write(root.join("secret"), "x").unwrap();
            std::os::unix::fs::symlink(root.join("secret"), root.join("instructions/link.md")).unwrap();
            assert!(plan(&root, "link", None, "y", None).unwrap_err().contains("link"));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_memory_is_changed_or_forgotten_and_every_file_can_be_put_back() {
        let root = std::env::temp_dir().join(format!("canopy-revise-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = crate::memory::Store::new(&root, crate::memory::Limits::from_person(&crate::settings::Person::default()));
        for fact in ["Tests run before every push.", "Reviews go to Codex."] { store.remember(None, fact).unwrap(); }
        let before = store.files();
        let revise = |old: &str, new: &str| change_memory(&store, &super::super::MemoryEdit::Revise { old: old.into(), new: new.into() });
        assert!(revise("e", "x").unwrap_err().contains("two facts"));
        for (old, new) in [("Codex", "Reviews go to Claude."), ("before every push", "")] {
            let writes = revise(old, new).unwrap();
            assert!(!store.card_text(&crate::memory::Card::Profile).contains(old));
            assert_eq!(changed_lines(&writes).0.len(), 1);
            for write in &writes { write.back().apply().unwrap(); }
            assert_eq!(store.files(), before, "tombstones included");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
