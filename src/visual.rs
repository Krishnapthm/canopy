//! Canopy Visuals: HTML pages agents draw (mockups, diagrams, charts, explainers), kept with
//! every version in `<project>/.canopy/visuals/<name>/`. `index.html` is the working copy agents
//! edit with their own file tools; `v<n>.html` are snapshots Canopy takes when an agent's turn
//! ends (or on every save, `[visuals] version_on = "save"`). An open visual is an ordinary HTML
//! file pane: the browser pane gives it live reload, Source editing and Annotate.
//! `canopy visual new|ls|check|restore` is the agents' side. docs/wiki/Visuals.md explains it.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};

/// Where a project keeps its visuals, relative to the project folder.
pub const DIR: &str = ".canopy/visuals";
/// The shared style sheet every starter links. Canopy owns it and rewrites it.
pub const KIT: &str = include_str!("../defaults/visuals/kit.css");
const KIT_LINK: &str = r#"<link rel="stylesheet" href="../kit.css">"#;
/// Starting pages for `canopy visual new --from <starter>`, in the order the skill lists them.
pub const STARTERS: &[(&str, &str)] = &[
    ("screen", include_str!("../defaults/visuals/starters/screen.html")),
    ("flow", include_str!("../defaults/visuals/starters/flow.html")),
    ("chart", include_str!("../defaults/visuals/starters/chart.html")),
    ("compare", include_str!("../defaults/visuals/starters/compare.html")),
    ("explainer", include_str!("../defaults/visuals/starters/explainer.html")),
    ("blank", include_str!("../defaults/visuals/starters/blank.html")),
];

const USAGE: &str = "usage: canopy visual new <name> [--from screen|flow|chart|compare|explainer|blank] [--no-open] | ls [<name>] | check <name> | restore <name> <version>";

/// A visual's folder name: lowercase letters and digits in words joined by single dashes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name(String);

impl Name {
    pub fn parse(name: &str) -> Result<Self, String> {
        let words = name.split('-');
        let ok = name.len() <= 64 && words.clone().count() > 0
            && words.into_iter().all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()));
        if ok { Ok(Self(name.to_owned())) } else { Err(format!("{name:?} is not a visual name: use lowercase words joined by dashes, like pricing-page")) }
    }

    pub fn as_str(&self) -> &str { &self.0 }
}

/// Which file of a visual: the working copy or a numbered snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    Working,
    Snapshot(u32),
}

impl Version {
    pub fn file_name(self) -> String {
        match self {
            Version::Working => "index.html".into(),
            Version::Snapshot(n) => format!("v{n}.html"),
        }
    }

    /// `index.html` or `v<n>.html` with n written plainly (no sign, no leading zero).
    fn parse(file: &str) -> Option<Self> {
        if file == "index.html" { return Some(Version::Working); }
        let digits = file.strip_prefix('v')?.strip_suffix(".html")?;
        let n: u32 = digits.parse().ok()?;
        (n > 0 && n.to_string() == digits).then_some(Version::Snapshot(n))
    }

    /// `v4`, or `latest` for the working copy: how people and agents name versions.
    pub fn label(self) -> String {
        match self {
            Version::Working => "latest".into(),
            Version::Snapshot(n) => format!("v{n}"),
        }
    }
}

/// One visual file, recognized from its path: `<…>/.canopy/visuals/<name>/<index.html|v<n>.html>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visual {
    /// The `.canopy/visuals` folder.
    pub root: PathBuf,
    pub name: Name,
    pub at: Version,
}

impl Visual {
    pub fn parse(path: &Path) -> Option<Self> {
        let at = Version::parse(path.file_name()?.to_str()?)?;
        let dir = path.parent()?;
        let name = Name::parse(dir.file_name()?.to_str()?).ok()?;
        let root = dir.parent()?;
        root.ends_with(DIR).then(|| Self { root: root.to_owned(), name, at })
    }

    pub fn dir(&self) -> PathBuf { self.root.join(self.name.as_str()) }

    pub fn file(&self, at: Version) -> PathBuf { self.dir().join(at.file_name()) }
}

/// A visual's snapshots, oldest first, with when each was taken.
pub fn snapshots(dir: &Path) -> std::io::Result<Vec<(u32, SystemTime)>> {
    let mut list = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if let Some(Version::Snapshot(n)) = entry.file_name().to_str().and_then(Version::parse) {
            list.push((n, entry.metadata()?.modified()?));
        }
    }
    list.sort_by_key(|(n, _)| *n);
    Ok(list)
}

/// Saves the working copy as the next snapshot when it differs from the newest one, then keeps
/// only the newest `keep` snapshots (0 keeps all). Returns the new snapshot's number, if one was taken.
pub fn snapshot(dir: &Path, keep: u32) -> std::io::Result<Option<u32>> {
    let working = match std::fs::read(dir.join("index.html")) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let list = snapshots(dir)?;
    let last = list.last().map(|(n, _)| *n);
    if let Some(n) = last && std::fs::read(dir.join(Version::Snapshot(n).file_name()))? == working {
        return Ok(None);
    }
    let next = last.map_or(1, |n| n + 1);
    crate::persist::write_atomic(&dir.join(Version::Snapshot(next).file_name()), &working)?;
    if keep > 0 {
        let excess = (list.len() + 1).saturating_sub(keep as usize);
        for (n, _) in &list[..excess.min(list.len())] {
            std::fs::remove_file(dir.join(Version::Snapshot(*n).file_name()))?;
        }
    }
    Ok(Some(next))
}

/// Snapshots every visual under a `.canopy/visuals` folder. Returns one message per failure.
pub fn snapshot_all(root: &Path, keep: u32) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    entries.flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| Name::parse(n).is_ok()) && e.path().join("index.html").is_file())
        .filter_map(|e| snapshot(&e.path(), keep).err().map(|err| format!("{}: {err}", e.path().display())))
        .collect()
}

/// Makes snapshot `n` the working copy again. The working copy is saved first and the restored
/// page becomes the newest snapshot, so history only grows. Returns that snapshot's number.
pub fn restore(dir: &Path, n: u32, keep: u32) -> std::io::Result<Option<u32>> {
    let bytes = std::fs::read(dir.join(Version::Snapshot(n).file_name()))?;
    snapshot(dir, keep)?;
    crate::persist::write_atomic(&dir.join("index.html"), &bytes)?;
    snapshot(dir, keep)
}

/// The nearest `.canopy/visuals` folder at or above `dir`, if there is one.
pub fn existing_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().map(|a| a.join(DIR)).find(|root| root.is_dir())
}

/// Where `new` puts visuals for `dir`: the nearest existing folder, else the git checkout's, else `dir`'s.
fn root_for(dir: &Path) -> PathBuf {
    existing_root(dir)
        .or_else(|| dir.ancestors().find(|a| a.join(".git").exists()).map(|a| a.join(DIR)))
        .unwrap_or_else(|| dir.join(DIR))
}

/// Writes kit.css when it is missing or differs from this Canopy's.
fn write_kit(root: &Path) -> std::io::Result<()> {
    let path = root.join("kit.css");
    if std::fs::read(&path).is_ok_and(|old| old == KIT.as_bytes()) { return Ok(()); }
    crate::persist::write_atomic(&path, KIT.as_bytes())
}

/// A starter's page: linking the kit, or with the kit inlined when `[visuals] kit = "off"`.
fn starter_page(body: &str, kit: bool) -> String {
    if kit { body.to_owned() } else { body.replacen(KIT_LINK, &format!("<style>\n{KIT}</style>"), 1) }
}

/// "just now", "5 min ago", "3 h ago", "2 d ago".
pub fn ago(when: SystemTime, now: SystemTime) -> String {
    let s = now.duration_since(when).unwrap_or_default().as_secs();
    match s {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86400 => format!("{} h ago", s / 3600),
        _ => format!("{} d ago", s / 86400),
    }
}

/// The text of a page's `<title>`, if it has one.
pub fn title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open = start + lower[start..].find('>')? + 1;
    let close = open + lower[open..].find("</title")?;
    Some(html[open..close].trim().to_owned()).filter(|t| !t.is_empty())
}

/// Problems a reader of the file can see without rendering it, each with its fix. `kit` is
/// `[visuals] kit`: kit-specific advice is left out when it is off.
pub fn check_static(html: &str, kit: bool) -> Vec<String> {
    let mut out = Vec::new();
    // Comments are notes to the author (the starters explain their slots in one), not the page.
    let html = &without_comments(html);
    let lower = html.to_ascii_lowercase();
    // A page's own scripts may hold arrays like [[0, 1]]; slots live in its markup and JSON data.
    let markup = without_scripts(html);
    let slots: Vec<&str> = markup.match_indices("[[").filter_map(|(i, _)| markup[i..].find("]]").map(|end| &markup[i..i + end + 2])).collect();
    if let Some(first) = slots.first() {
        out.push(format!("{} unfilled slot{} left, first {first}: replace every [[...]] with real content", slots.len(), if slots.len() == 1 { "" } else { "s" }));
    }
    if lower.contains("lorem ipsum") || html.contains("TODO") || html.contains("TBD") {
        out.push("placeholder text (lorem ipsum, TODO or TBD): write the real content, or ask the user for it".into());
    }
    let mut blocked: Vec<String> = Vec::new();
    for (i, _) in lower.match_indices("http") {
        let rest = &lower[i..];
        if !(rest.starts_with("http://") || rest.starts_with("https://")) { continue; }
        // What the URL is the value of: `src="`, `url(`, `@import "`, `fetch('`, `from "`.
        let before = lower[..i].trim_end_matches(['"', '\'', ' ']);
        let tag = lower[..i].rfind('<').map(|b| &lower[b + 1..]).map(|t| t.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default()).unwrap_or_default();
        // `from` and `@import` load only a quoted URL: "Logo from https://…" in prose loads nothing.
        let quoted = lower[..i].ends_with(['"', '\'']);
        let loads = ["src=", "url(", "fetch("].iter().any(|p| before.ends_with(p))
            || (quoted && ["@import", "from"].iter().any(|p| before.ends_with(p)))
            || (tag == "link" && before.ends_with("href="));
        if loads {
            let url: String = html[i..].chars().take_while(|c| !matches!(c, '"' | '\'' | ')' | ' ' | '>' | '\n')).collect();
            if !blocked.contains(&url) { blocked.push(url); }
        }
    }
    for url in blocked.iter().take(3) {
        out.push(format!("loads {url}: Canopy blocks network requests, so save the file beside index.html and use a relative path, or inline it"));
    }
    if title(html).is_none() { out.push("no <title>: add one, it names the visual in Canopy".into()); }
    if kit && !html.contains("../kit.css") {
        out.push(format!("does not link the kit: add {KIT_LINK} in <head>, or set [visuals] kit = \"off\""));
    }
    let h1 = lower.matches("<h1").count();
    if h1 > 1 { out.push(format!("{h1} <h1> headings: keep one, the visual's single main point")); }
    if kit && lower.contains("font-family") {
        out.push("sets font-family: the kit's type scale already pairs var(--sans), var(--serif) and var(--mono); drop the override".into());
    }
    // Pictographs and the color dingbats (✅ ❌ ✨), not typographic marks such as ✓ and ✕.
    if let Some(emoji) = html.chars().find(|c| matches!(*c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x26FF | 0x2705 | 0x274C | 0x2728)) {
        out.push(format!("uses emoji ({emoji}) as decoration or icons: use a word or a small inline SVG"));
    }
    let colors = hard_coded_colors(&lower);
    if kit && colors > 8 {
        out.push(format!("{colors} hard-coded colors: use kit tokens such as var(--accent), var(--muted), var(--series-1) so light and dark both work"));
    }
    out
}

/// The page with its `<!-- -->` comments taken out.
fn without_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        rest = rest[start..].find("-->").map_or("", |end| &rest[start + end + 3..]);
    }
    out.push_str(rest);
    out
}

/// The page without its scripts, keeping JSON data blocks (the chart starter's slots live there).
fn without_scripts(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    while let Some(start) = lower[at..].find("<script").map(|s| s + at) {
        let open_end = lower[start..].find('>').map_or(lower.len(), |e| start + e + 1);
        let end = lower[open_end..].find("</script").map_or(lower.len(), |e| open_end + e);
        let data = lower[start..open_end].contains("application/json");
        out.push_str(&html[at..if data { end } else { start }]);
        at = end;
    }
    out.push_str(&html[at..]);
    out
}

/// Counts `#rgb`/`#rrggbb`/`#rrggbbaa` literals and rgb()/hsl() calls.
fn hard_coded_colors(lower: &str) -> usize {
    let hex = lower.match_indices('#').filter(|(i, _)| {
        let run = lower[i + 1..].bytes().take_while(u8::is_ascii_hexdigit).count();
        let after = lower.as_bytes().get(i + 1 + run).copied().unwrap_or(b' ');
        matches!(run, 3 | 6 | 8) && !after.is_ascii_alphanumeric() && after != b'-' && after != b'_'
    }).count();
    hex + lower.matches("rgb(").count() + lower.matches("rgba(").count() + lower.matches("hsl(").count()
}

/// The `[visuals]` settings, or their defaults when config.toml can't be read (the window
/// toasts that problem itself).
fn settings() -> crate::settings::Person {
    // No config.toml yet means the defaults, not a problem.
    if !crate::settings::path().exists() { return crate::settings::Person::default(); }
    crate::settings::load_person().unwrap_or_else(|e| {
        eprintln!("canopy visual: {e}; using default [visuals] settings");
        crate::settings::Person::default()
    })
}

/// `canopy visual ...` from a shell; the exit code: 0 done, 1 problems found or the action
/// failed, 2 usage or a missing visual.
pub fn cli(args: &[String]) -> i32 {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(e) => { eprintln!("canopy visual: cannot read the current folder: {e}"); return 2; }
    };
    let result = match words.as_slice() {
        ["new", name, rest @ ..] => new(&cwd, name, rest),
        ["ls"] => list(&cwd),
        ["ls", name] => versions(&cwd, name),
        ["check", name] => return check(&cwd, name),
        ["restore", name, version] => restore_cli(&cwd, name, version),
        _ => Err((USAGE.to_owned(), 2)),
    };
    match result {
        Ok(text) => { println!("{text}"); 0 }
        Err((e, code)) => { eprintln!("canopy visual: {e}"); code }
    }
}

type Cli = Result<String, (String, i32)>;

/// The visual named `name` under the nearest `.canopy/visuals`.
fn find(cwd: &Path, name: &str) -> Result<Visual, (String, i32)> {
    let name = Name::parse(name).map_err(|e| (e, 2))?;
    let root = existing_root(cwd).ok_or_else(|| (format!("no {DIR} folder in {} or above: make one with canopy visual new <name>", cwd.display()), 2))?;
    let visual = Visual { root, name, at: Version::Working };
    if !visual.file(Version::Working).is_file() {
        return Err((format!("no visual {} in {}: canopy visual ls lists them", visual.name.as_str(), visual.root.display()), 2));
    }
    Ok(visual)
}

fn new(cwd: &Path, name: &str, rest: &[&str]) -> Cli {
    let mut from = "blank";
    let mut open = true;
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--from" => from = rest.next().ok_or(("--from needs a starter".to_owned(), 2))?,
            "--no-open" => open = false,
            other => return Err((format!("unknown option {other}\n{USAGE}"), 2)),
        }
    }
    let starter = STARTERS.iter().find(|(n, _)| *n == from).map(|(_, body)| *body)
        .ok_or_else(|| (format!("no starter {from}: choose {}", STARTERS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")), 2))?;
    let name = Name::parse(name).map_err(|e| (e, 2))?;
    let person = settings();
    let visual = Visual { root: root_for(cwd), name, at: Version::Working };
    let index = visual.file(Version::Working);
    if index.exists() {
        return Err((format!("{} already exists: edit {} or pick another name", visual.name.as_str(), index.display()), 1));
    }
    let io = |e: std::io::Error| (format!("cannot write {}: {e}", visual.dir().display()), 1);
    std::fs::create_dir_all(visual.dir()).map_err(io)?;
    let ignore = visual.root.join(".gitignore");
    if person.visuals_gitignore && !ignore.exists() { crate::persist::write_atomic(&ignore, b"*\n").map_err(io)?; }
    let kit = person.visuals_kit == crate::settings::VisualKit::On;
    if kit { write_kit(&visual.root).map_err(io)?; }
    crate::persist::write_atomic(&index, starter_page(starter, kit).as_bytes()).map_err(io)?;
    snapshot(&visual.dir(), person.visuals_keep).map_err(io)?;
    let mut out = format!("{}: {} (v1, from {from})", visual.name.as_str(), index.display());
    if open {
        let mut args = json!({"kind":"file","path":index});
        if let Ok(caller) = std::env::var("HC_TERMINAL_ID") && !caller.is_empty() { args["wire"] = json!(caller); }
        match crate::control::call(&json!({"do":"canvas.pane_new","args":args})) {
            Ok(reply) if reply["error"].is_null() => {
                let pane = reply["pane"].as_str().unwrap_or_default();
                out.push_str(&format!(", open in {pane}{}", if reply["wired"] == true { ", wired to you" } else { "" }));
            }
            Ok(reply) => out.push_str(&format!(". Not opened: {}", reply["error"].as_str().unwrap_or("the window refused"))),
            Err(e) => out.push_str(&format!(". Not opened ({e}): canopy pane new file {}", index.display())),
        }
    }
    out.push_str(&format!(".\nFill every [[slot]], then run canopy visual check {}", visual.name.as_str()));
    Ok(out)
}

fn list(cwd: &Path) -> Cli {
    let Some(root) = existing_root(cwd) else { return Ok(format!("no visuals: no {DIR} folder in {} or above", cwd.display())) };
    let now = SystemTime::now();
    let mut rows: Vec<(SystemTime, String)> = Vec::new();
    for entry in std::fs::read_dir(&root).map_err(|e| (format!("cannot read {}: {e}", root.display()), 1))?.flatten() {
        let Some(name) = entry.file_name().to_str().and_then(|n| Name::parse(n).ok()) else { continue };
        let index = entry.path().join("index.html");
        let Ok(meta) = index.metadata() else { continue };
        let changed = meta.modified().unwrap_or(now);
        let latest = snapshots(&entry.path()).ok().and_then(|l| l.last().map(|(n, _)| *n)).map_or("no versions".into(), |n| format!("v{n}"));
        let title = std::fs::read_to_string(&index).ok().and_then(|h| title(&h)).unwrap_or_default();
        rows.push((changed, format!("{}\t{latest}\t{}\t{title}", name.as_str(), ago(changed, now))));
    }
    if rows.is_empty() { return Ok(format!("no visuals in {}", root.display())); }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>().join("\n"))
}

fn versions(cwd: &Path, name: &str) -> Cli {
    let visual = find(cwd, name)?;
    let dir = visual.dir();
    let list = snapshots(&dir).map_err(|e| (format!("cannot read {}: {e}", dir.display()), 1))?;
    let now = SystemTime::now();
    let mut rows: Vec<String> = list.iter().rev().map(|(n, at)| format!("v{n}\t{}\t{}", ago(*at, now), dir.join(Version::Snapshot(*n).file_name()).display())).collect();
    let newest = list.last().and_then(|(n, _)| std::fs::read(dir.join(Version::Snapshot(*n).file_name())).ok());
    if newest != std::fs::read(visual.file(Version::Working)).ok() {
        rows.insert(0, format!("latest\tchanged since the last version\t{}", visual.file(Version::Working).display()));
    }
    Ok(rows.join("\n"))
}

fn restore_cli(cwd: &Path, name: &str, version: &str) -> Cli {
    let visual = find(cwd, name)?;
    let n: u32 = version.trim_start_matches('v').parse().map_err(|_| (format!("{version} is not a version: use v3 or 3"), 2))?;
    let dir = visual.dir();
    if !dir.join(Version::Snapshot(n).file_name()).is_file() { return Err((format!("{} has no v{n}: canopy visual ls {} lists its versions", visual.name.as_str(), visual.name.as_str()), 2)); }
    let saved = restore(&dir, n, settings().visuals_keep).map_err(|e| (format!("cannot restore v{n}: {e}"), 1))?;
    Ok(match saved {
        Some(m) => format!("{}: v{n} is the working copy again, saved as v{m}", visual.name.as_str()),
        None => format!("{}: v{n} is already the working copy", visual.name.as_str()),
    })
}

fn check(cwd: &Path, name: &str) -> i32 {
    let visual = match find(cwd, name) { Ok(v) => v, Err((e, code)) => { eprintln!("canopy visual: {e}"); return code; } };
    let index = visual.file(Version::Working);
    let html = match std::fs::read_to_string(&index) { Ok(h) => h, Err(e) => { eprintln!("canopy visual: cannot read {}: {e}", index.display()); return 1; } };
    let kit = settings().visuals_kit == crate::settings::VisualKit::On;
    if kit && let Err(e) = write_kit(&visual.root) { eprintln!("canopy visual: cannot refresh kit.css: {e}"); }
    let mut problems = check_static(&html, kit);
    let rendered = match crate::control::call(&json!({"do":"canvas.visual_check","args":{"path":index}})) {
        Ok(reply) => match (&reply["problems"], &reply["skipped"], &reply["error"]) {
            (Value::Array(list), _, _) => { problems.extend(list.iter().filter_map(Value::as_str).map(str::to_owned)); None }
            (_, Value::String(why), _) | (_, _, Value::String(why)) => Some(why.clone()),
            _ => Some("the window gave no answer".into()),
        },
        Err(e) => Some(e),
    };
    if problems.is_empty() { println!("{}: no problems", visual.name.as_str()); }
    for (i, p) in problems.iter().enumerate() { println!("{}. {p}", i + 1); }
    if let Some(why) = rendered { println!("Rendered checks skipped: {why}. Open it with canopy pane new file {} and check again.", index.display()); }
    i32::from(!problems.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!("canopy-visual-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn parses_visual_paths_and_rejects_others() {
        let v = Visual::parse(Path::new("/w/app/.canopy/visuals/pricing-page/v12.html")).unwrap();
        assert_eq!((v.root.as_path(), v.name.as_str(), v.at), (Path::new("/w/app/.canopy/visuals"), "pricing-page", Version::Snapshot(12)));
        assert_eq!(v.file(Version::Working), Path::new("/w/app/.canopy/visuals/pricing-page/index.html"));
        assert_eq!(Visual::parse(Path::new("/w/.canopy/visuals/a/index.html")).unwrap().at, Version::Working);
        for bad in ["/w/.canopy/visuals/a/v0.html", "/w/.canopy/visuals/a/v01.html", "/w/.canopy/visuals/a/other.html",
                    "/w/visuals/a/index.html", "/w/.canopy/visuals/Bad/index.html", "/w/.canopy/visuals/a--b/index.html", "/w/.canopy/visuals/index.html"] {
            assert_eq!(Visual::parse(Path::new(bad)), None, "{bad}");
        }
        assert!(Name::parse("q3-revenue").is_ok() && Name::parse("-a").is_err() && Name::parse("").is_err() && Name::parse("a b").is_err());
    }

    #[test]
    fn snapshots_only_changes_numbers_them_and_prunes() {
        let dir = Temp::new();
        let d = dir.0.as_path();
        assert_eq!(snapshot(d, 0).unwrap(), None, "no working copy yet");
        std::fs::write(d.join("index.html"), "one").unwrap();
        assert_eq!(snapshot(d, 0).unwrap(), Some(1));
        assert_eq!(snapshot(d, 0).unwrap(), None, "unchanged");
        std::fs::write(d.join("index.html"), "two").unwrap();
        assert_eq!(snapshot(d, 0).unwrap(), Some(2));
        std::fs::write(d.join("index.html"), "three").unwrap();
        assert_eq!(snapshot(d, 2).unwrap(), Some(3));
        let kept: Vec<u32> = snapshots(d).unwrap().into_iter().map(|(n, _)| n).collect();
        assert_eq!(kept, [2, 3], "keep 2 prunes the oldest");
        assert_eq!(restore(d, 2, 0).unwrap(), Some(4));
        assert_eq!(std::fs::read_to_string(d.join("index.html")).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(d.join("v4.html")).unwrap(), "two");
        std::fs::write(d.join("index.html"), "unsaved").unwrap();
        assert_eq!(restore(d, 3, 0).unwrap(), Some(6), "the unsaved working copy becomes v5 first");
        assert_eq!(std::fs::read_to_string(d.join("v5.html")).unwrap(), "unsaved");
    }

    #[test]
    fn new_writes_kit_starter_ignore_and_first_version() {
        let dir = Temp::new();
        std::fs::create_dir(dir.0.join(".git")).unwrap();
        let sub = dir.0.join("src/deep");
        std::fs::create_dir_all(&sub).unwrap();
        let out = new(&sub, "flow-map", &["--from", "flow", "--no-open"]).unwrap();
        let root = dir.0.join(DIR);
        assert!(out.starts_with("flow-map: "), "{out}");
        assert_eq!(std::fs::read_to_string(root.join("kit.css")).unwrap(), KIT);
        assert_eq!(std::fs::read_to_string(root.join(".gitignore")).unwrap(), "*\n");
        assert_eq!(std::fs::read(root.join("flow-map/v1.html")).unwrap(), std::fs::read(root.join("flow-map/index.html")).unwrap());
        assert!(new(&sub, "flow-map", &["--no-open"]).unwrap_err().0.contains("already exists"));
        assert!(new(&sub, "x", &["--from", "nope", "--no-open"]).unwrap_err().0.starts_with("no starter nope"));
        assert_eq!(existing_root(&sub), Some(root));
    }

    #[test]
    fn every_starter_links_the_kit_and_fails_check_until_filled() {
        for (name, body) in STARTERS {
            assert!(body.contains(KIT_LINK), "{name} links ../kit.css");
            let problems = check_static(body, true);
            assert!(problems[0].contains("unfilled slot"), "{name}: {problems:?}");
            assert_eq!(problems.len(), 1, "{name} has only slot problems: {problems:?}");
            assert!(!starter_page(body, false).contains(KIT_LINK) && starter_page(body, false).contains("--series-1"));
            // Filled in, a starter passes: its own comments and scripts trip nothing.
            let mut filled = without_comments(body);
            while let Some(start) = filled.find("[[") { let end = filled[start..].find("]]").unwrap() + start + 2; filled.replace_range(start..end, "Real"); }
            assert_eq!(check_static(&filled, true), Vec::<String>::new(), "{name} filled in");
            assert!(check_static(&starter_page(&filled, false), false).is_empty(), "{name} filled in, kit off");
        }
    }

    #[test]
    fn static_check_names_each_problem() {
        let page = r#"<html><head><link rel="stylesheet" href="https://cdn.example/x.css"><script src="https://cdn.example/y.js"></script>
            <style>body{font-family:Inter}</style></head><body><h1>A</h1><h1>B</h1><p>lorem ipsum 🚀</p>
            <a href="https://example.com">fine: a link, not a load</a><svg xmlns="http://www.w3.org/2000/svg"></svg></body></html>"#;
        let problems = check_static(page, true).join("\n");
        for expected in ["loads https://cdn.example/x.css", "loads https://cdn.example/y.js", "no <title>", "does not link the kit",
                         "2 <h1>", "font-family", "emoji (🚀)", "placeholder text"] {
            assert!(problems.contains(expected), "missing {expected:?} in\n{problems}");
        }
        assert!(!problems.contains("example.com") && !problems.contains("w3.org"), "{problems}");
        let kit_off = check_static(page, false).join("\n");
        assert!(!kit_off.contains("kit") && !kit_off.contains("font-family"), "{kit_off}");
        let colors = "<title>t</title><link rel=\"stylesheet\" href=\"../kit.css\"><style>a{color:#fff}b{color:#123456}i{color:#abc}u{color:#000}s{color:#111}q{color:#222}em{color:#333}dl{color:#444}dt{color:#555}#face-off{}</style>";
        assert!(check_static(colors, true).join("\n").contains("9 hard-coded colors"));
    }

    #[test]
    fn mentions_marks_and_script_arrays_are_not_problems() {
        let page = r#"<title>t</title><link rel="stylesheet" href="../kit.css"><img src="logo.png" alt="Logo from https://acme.com">
            <td>✓</td><td>✕</td><script>const grid = [[0, 1], [1, 0]];</script><script type="application/json">{"a": "[[Jan]]"}</script>"#;
        assert_eq!(check_static(page, true), ["1 unfilled slot left, first [[Jan]]: replace every [[...]] with real content"]);
        assert!(check_static("<title>t</title><p>✅ done</p>", false)[0].contains("emoji (✅)"));
        assert!(check_static("<title>t</title><style>@import url('https://fonts.example/a.css');</style>", false)[0].contains("loads https://fonts.example/a.css"));
        assert!(check_static(r#"<title>t</title><script type="module">import x from "https://esm.example/x.js";</script>"#, false)[0].contains("loads https://esm.example/x.js"));
    }

    #[test]
    fn comments_do_not_count() {
        assert_eq!(without_comments("a<!-- [[x]] -->b<!--c-->d<!-- open"), "abd");
        assert!(check_static("<title>t</title><link rel=\"stylesheet\" href=\"../kit.css\"><!-- fill every [[...]] -->", true).is_empty());
    }

    #[test]
    fn ago_and_title() {
        let now = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let at = |s| now - std::time::Duration::from_secs(s);
        assert_eq!([ago(at(5), now), ago(at(300), now), ago(at(7200), now), ago(at(200_000), now)], ["just now", "5 min ago", "2 h ago", "2 d ago"]);
        assert_eq!(title("<TITLE> Pricing </title>").as_deref(), Some("Pricing"));
        assert_eq!(title("<title></title>"), None);
    }
}
