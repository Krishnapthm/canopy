//! Canopy Visuals: anything an agent draws to show the user (a mockup, diagram, chart, 3D scene),
//! kept with every version in `<project>/.canopy/visuals/<name>/`. Canopy only provides the drawing
//! board: agents draw with their own skills and write one working file, `index.<ext>`. SVG and
//! images render natively in a visual pane; HTML (three.js, live demos) shows a still and goes live
//! when entered. `v<n>.<ext>` are versions Canopy keeps when an agent's turn ends (or on every save,
//! `[visuals] version_on = "save"`). `drawn-by.json` names the agent session that drew it, so
//! comments can reach it after that session ends. docs/site/content/visuals.md explains it.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::json;

/// Where a project keeps its visuals, relative to the project folder.
pub const DIR: &str = ".canopy/visuals";
/// The agent session that last drew a visual: a [`crate::canvas::SavedAgent`] as JSON.
pub const DRAWN_BY: &str = "drawn-by.json";

const USAGE: &str = "usage: canopy visual ls [<name>] | show <name> [<version>] | check <name> | restore <name> <version>";

/// How a visual pane draws a working file. Its extension decides; the bytes are checked on load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Drawn natively; marked regions map to element ids.
    Svg,
    /// PNG, JPEG, WebP or GIF, drawn natively.
    Raster,
    /// A page: a still on the canvas, live (scripts, WebGL) once entered.
    Html,
}

/// The extensions a working file may have, in the order `canopy visual` prefers them.
pub const EXTENSIONS: &[&str] = &["svg", "png", "jpg", "jpeg", "webp", "gif", "html"];

impl Format {
    pub fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "svg" => Some(Self::Svg),
            "png" | "jpg" | "jpeg" | "webp" | "gif" => Some(Self::Raster),
            "html" => Some(Self::Html),
            _ => None,
        }
    }
}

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

/// Which file of a visual: the working copy or a numbered version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    Working,
    Snapshot(u32),
}

impl Version {
    /// `index.<ext>` or `v<n>.<ext>` with n written plainly (no sign, no leading zero), for a known extension.
    fn parse(file: &str) -> Option<Self> {
        let (stem, ext) = file.rsplit_once('.')?;
        if !EXTENSIONS.contains(&ext) { return None; }
        if stem == "index" { return Some(Version::Working); }
        let digits = stem.strip_prefix('v')?;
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

    /// `latest`, `v4` or `4`.
    pub fn parse_label(label: &str) -> Option<Self> {
        if label == "latest" { return Some(Version::Working); }
        let n: u32 = label.strip_prefix('v').unwrap_or(label).parse().ok()?;
        (n > 0).then_some(Version::Snapshot(n))
    }
}

/// One visual file, recognized from its path: `<…>/.canopy/visuals/<name>/<index|v<n>>.<ext>`.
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

    /// The file showing version `at`, if it exists.
    pub fn file(&self, at: Version) -> Option<PathBuf> { version_file(&self.dir(), at) }
}

/// The file of version `at` of the visual in `dir`, if it exists.
pub fn version_file(dir: &Path, at: Version) -> Option<PathBuf> {
    match at {
        Version::Working => working(dir),
        Version::Snapshot(n) => snapshots(dir).ok()?.into_iter().find(|s| s.n == n).map(|s| s.path),
    }
}

/// The working file: the most recently written `index.<ext>`, so switching format just works.
pub fn working(dir: &Path) -> Option<PathBuf> {
    EXTENSIONS.iter().map(|ext| dir.join(format!("index.{ext}")))
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .max_by_key(|(at, _)| *at).map(|(_, path)| path)
}

/// One kept version of a visual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub n: u32,
    pub path: PathBuf,
    pub at: SystemTime,
}

/// A visual's versions, oldest first.
pub fn snapshots(dir: &Path) -> std::io::Result<Vec<Snapshot>> {
    let mut list = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if let Some(Version::Snapshot(n)) = entry.file_name().to_str().and_then(Version::parse) {
            list.push(Snapshot { n, path: entry.path(), at: entry.metadata()?.modified()? });
        }
    }
    list.sort_by_key(|s| s.n);
    Ok(list)
}

fn extension(path: &Path) -> &str { path.extension().and_then(|e| e.to_str()).unwrap_or_default() }

/// Saves the working file as the next version when it differs from the newest one, then keeps
/// only the newest `keep` versions (0 keeps all). Returns the new version's number, if one was taken.
pub fn snapshot(dir: &Path, keep: u32) -> std::io::Result<Option<u32>> {
    let Some(index) = working(dir) else { return Ok(None) };
    let bytes = std::fs::read(&index)?;
    let list = snapshots(dir)?;
    if let Some(last) = list.last() && extension(&last.path) == extension(&index) && std::fs::read(&last.path)? == bytes {
        return Ok(None);
    }
    let next = list.last().map_or(1, |s| s.n + 1);
    crate::persist::write_atomic(&dir.join(format!("v{next}.{}", extension(&index))), &bytes)?;
    if keep > 0 {
        let excess = (list.len() + 1).saturating_sub(keep as usize);
        for old in &list[..excess.min(list.len())] {
            std::fs::remove_file(&old.path)?;
        }
    }
    Ok(Some(next))
}

/// Versions every visual under a `.canopy/visuals` folder. Returns the new versions as
/// (visual folder, number) and one message per failure.
pub fn snapshot_all(root: &Path, keep: u32) -> (Vec<(PathBuf, u32)>, Vec<String>) {
    let (mut taken, mut errors) = (Vec::new(), Vec::new());
    for dir in visual_dirs(root) {
        match snapshot(&dir, keep) {
            Ok(Some(n)) => taken.push((dir, n)),
            Ok(None) => {}
            Err(e) => errors.push(format!("{}: {e}", dir.display())),
        }
    }
    (taken, errors)
}

/// The folders of the visuals under a `.canopy/visuals` folder that have a working file.
pub fn visual_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    entries.flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| Name::parse(n).is_ok()))
        .map(|e| e.path()).filter(|dir| working(dir).is_some())
        .collect()
}

/// Written by [`restore`] after the working file, so that file is not taken for a new drawing.
const RESTORED: &str = "restored";

/// Whether the working file written at `modified` came from [`restore`]: no agent drew it.
pub fn is_restore(dir: &Path, modified: SystemTime) -> bool {
    dir.join(RESTORED).metadata().and_then(|m| m.modified()).is_ok_and(|at| at >= modified)
}

/// Makes version `n` the working file again. The working file is saved first and the restored
/// one becomes the newest version, so history only grows. Returns that version's number.
pub fn restore(dir: &Path, n: u32, keep: u32) -> std::io::Result<Option<u32>> {
    let from = snapshots(dir)?.into_iter().find(|s| s.n == n)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no v{n}")))?;
    let bytes = std::fs::read(&from.path)?;
    snapshot(dir, keep)?;
    // Another format's working file would win by date otherwise; it is saved as a version above.
    for ext in EXTENSIONS.iter().filter(|ext| **ext != extension(&from.path)) {
        match std::fs::remove_file(dir.join(format!("index.{ext}"))) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    crate::persist::write_atomic(&dir.join(format!("index.{}", extension(&from.path))), &bytes)?;
    crate::persist::write_atomic(&dir.join(RESTORED), b"")?;
    snapshot(dir, keep)
}

/// The nearest `.canopy/visuals` folder at or above `dir`, if there is one.
pub fn existing_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().map(|a| a.join(DIR)).find(|root| root.is_dir())
}

/// Visuals changed after `since` under the `.canopy/visuals` folder nearest `cwd`, newest first.
pub fn changed_since(cwd: &Path, since: SystemTime) -> Vec<PathBuf> {
    let Some(root) = existing_root(cwd) else { return Vec::new() };
    let mut changed: Vec<(SystemTime, PathBuf)> = visual_dirs(&root).into_iter()
        .filter_map(|dir| Some((working(&dir)?.metadata().ok()?.modified().ok()?, dir)))
        .filter(|(at, _)| *at > since).collect();
    changed.sort_by_key(|a| std::cmp::Reverse(a.0));
    changed.into_iter().map(|(_, dir)| dir).collect()
}

/// The agent session that last drew the visual in `dir`.
pub fn drawn_by(dir: &Path) -> Option<crate::canvas::SavedAgent> {
    serde_json::from_slice(&std::fs::read(dir.join(DRAWN_BY)).ok()?).ok()
}

/// Records the agent session drawing the visual in `dir`, when it changed.
pub fn set_drawn_by(dir: &Path, agent: &crate::canvas::SavedAgent) -> std::io::Result<()> {
    if drawn_by(dir).as_ref() == Some(agent) { return Ok(()); }
    crate::persist::write_atomic(&dir.join(DRAWN_BY), serde_json::to_vec(agent).expect("agents serialize"))
}

/// Whether a working file is safe to show: an SVG parses, an image decodes its size. A page
/// always is; the pane catches its script errors when it loads. The error says what to fix.
pub fn check(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    match Format::of(path) {
        Some(Format::Svg) => svg_tree(&bytes).map(|_| ()),
        Some(Format::Raster) => image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format()
            .map_err(|e| e.to_string())?.into_dimensions().map(|_| ())
            .map_err(|e| format!("not a readable image: {e}")),
        Some(Format::Html) => Ok(()),
        None => Err(format!("{} is not a visual file: use one of {}", path.display(), EXTENSIONS.join(", "))),
    }
}

/// Parses an SVG the way the pane draws it (fonts are not needed to find shapes).
pub fn svg_tree(bytes: &[u8]) -> Result<usvg::Tree, String> {
    usvg::Tree::from_data(bytes, &usvg::Options::default()).map_err(|e| format!("the SVG does not parse: {e}"))
}

/// An SVG's drawn size in pixels.
pub fn svg_size(bytes: &[u8]) -> Result<(u32, u32), String> {
    let size = svg_tree(bytes)?.size();
    Ok((size.width().ceil() as u32, size.height().ceil() as u32))
}

/// The ids of the innermost named SVG elements a region (x, y, w, h in SVG pixels) covers
/// most of, at most `max`: what a comment on that region is about, without a screenshot.
pub fn svg_ids_in(tree: &usvg::Tree, [x, y, w, h]: [f32; 4], max: usize) -> Vec<String> {
    /// Pushes marked named elements; true when a marked shape has no name yet, so the nearest
    /// named group above it stands for it.
    fn walk(group: &usvg::Group, region: [f32; 4], out: &mut Vec<(f32, String)>) -> bool {
        let mut unnamed = false;
        for node in group.children() {
            let b = node.abs_bounding_box();
            let [x, y, w, h] = region;
            let ix = (b.right().min(x + w) - b.left().max(x)).max(0.);
            let iy = (b.bottom().min(y + h) - b.top().max(y)).max(0.);
            let area = b.width() * b.height();
            // Half the element inside the region: it is what was marked, not something it brushes.
            let inside = area > 0. && ix * iy >= area / 2.;
            let before = out.len();
            let marked = match node {
                usvg::Node::Group(g) => walk(g, region, out) || (inside && out.len() == before),
                _ => inside,
            };
            if marked {
                if node.id().is_empty() { unnamed = true } else { out.push((area, node.id().to_owned())) }
            }
        }
        unnamed
    }
    let mut found = Vec::new();
    walk(tree.root(), [x, y, w, h], &mut found);
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().take(max).map(|(_, id)| id).collect()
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

/// `canopy hook visual`, after each tool an agent uses: when its folder has `.canopy/visuals`,
/// tells the window, which opens what changed in a pane wired to that agent. Silent and quick
/// otherwise, and never fails the tool: it reads only the payload's `cwd`, so every harness's
/// payload works.
pub fn hook() {
    use std::io::Read;
    let mut payload = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut payload);
    let cwd = serde_json::from_str::<serde_json::Value>(&payload).ok()
        .and_then(|v| v["cwd"].as_str().map(PathBuf::from))
        .or_else(|| std::env::current_dir().ok());
    let Some(cwd) = cwd.filter(|cwd| existing_root(cwd).is_some()) else { return };
    let Some(caller) = crate::caller::trusted() else { return };
    let _ = crate::control::call(&json!({"do":"canvas.visual_seen","args":{"cwd":cwd,"terminal":caller.id}}));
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
        ["ls"] => list(&cwd),
        ["ls", name] => versions(&cwd, name),
        ["show", name] => show(&cwd, name, "latest"),
        ["show", name, version] => show(&cwd, name, version),
        ["check", name] => check_cli(&cwd, name),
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
    let root = existing_root(cwd).ok_or_else(|| (format!("no {DIR} folder in {} or above: write {DIR}/<name>/index.svg (or .png, .html) to make one", cwd.display()), 2))?;
    let visual = Visual { root, name, at: Version::Working };
    if working(&visual.dir()).is_none() {
        return Err((format!("no visual {} in {}: canopy visual ls lists them", visual.name.as_str(), visual.root.display()), 2));
    }
    Ok(visual)
}

fn list(cwd: &Path) -> Cli {
    let Some(root) = existing_root(cwd) else { return Ok(format!("no visuals: no {DIR} folder in {} or above", cwd.display())) };
    let now = SystemTime::now();
    let mut rows: Vec<(SystemTime, String)> = Vec::new();
    for dir in visual_dirs(&root) {
        let Some(index) = working(&dir) else { continue };
        let changed = index.metadata().and_then(|m| m.modified()).unwrap_or(now);
        let latest = snapshots(&dir).ok().and_then(|l| l.last().map(|s| s.n)).map_or("no versions".into(), |n| format!("v{n}"));
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        rows.push((changed, format!("{name}\t{latest}\t{}\t{}", ago(changed, now), index.display())));
    }
    if rows.is_empty() { return Ok(format!("no visuals in {}", root.display())); }
    rows.sort_by_key(|a| std::cmp::Reverse(a.0));
    Ok(rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>().join("\n"))
}

fn versions(cwd: &Path, name: &str) -> Cli {
    let visual = find(cwd, name)?;
    let dir = visual.dir();
    let list = snapshots(&dir).map_err(|e| (format!("cannot read {}: {e}", dir.display()), 1))?;
    let now = SystemTime::now();
    let mut rows: Vec<String> = list.iter().rev().map(|s| format!("v{}\t{}\t{}", s.n, ago(s.at, now), s.path.display())).collect();
    let index = working(&dir).expect("find checked the working file");
    let newest = list.last().and_then(|s| (extension(&s.path) == extension(&index)).then(|| std::fs::read(&s.path).ok()).flatten());
    if newest != std::fs::read(&index).ok() {
        rows.insert(0, format!("latest\tchanged since the last version\t{}", index.display()));
    }
    Ok(rows.join("\n"))
}

/// Opens (or reuses) the pane showing a visual, wired to the calling agent's terminal.
fn show(cwd: &Path, name: &str, version: &str) -> Cli {
    let visual = find(cwd, name)?;
    let at = Version::parse_label(version).ok_or_else(|| (format!("{version} is not a version: use latest, v3 or 3"), 2))?;
    let path = visual.file(at).ok_or_else(|| (format!("{} has no {}: canopy visual ls {} lists its versions", visual.name.as_str(), at.label(), visual.name.as_str()), 2))?;
    let mut args = json!({"kind": "file", "path": path});
    if let Some(caller) = crate::caller::trusted() { args["wire"] = json!(caller.id); }
    let reply = crate::control::call(&json!({"do":"canvas.pane_new","args":args})).map_err(|e| (format!("Canopy is not reachable ({e})"), 1))?;
    if let Some(error) = reply["error"].as_str() { return Err((error.to_owned(), 1)); }
    if let Some(asked) = reply["asked"].as_str() { return Ok(asked.to_owned()); }
    let pane = reply["pane"].as_str().unwrap_or_default();
    Ok(format!("{} {}: in {pane}{}", visual.name.as_str(), at.label(), if reply["wired"] == true { ", wired to you" } else { "" }))
}

fn check_cli(cwd: &Path, name: &str) -> Cli {
    let visual = find(cwd, name)?;
    let index = working(&visual.dir()).expect("find checked the working file");
    check(&index).map_err(|e| (e, 1))?;
    Ok(format!("{}: no problems", visual.name.as_str()))
}

fn restore_cli(cwd: &Path, name: &str, version: &str) -> Cli {
    let visual = find(cwd, name)?;
    let Some(Version::Snapshot(n)) = Version::parse_label(version) else { return Err((format!("{version} is not a version: use v3 or 3"), 2)) };
    if visual.file(Version::Snapshot(n)).is_none() { return Err((format!("{} has no v{n}: canopy visual ls {} lists its versions", visual.name.as_str(), visual.name.as_str()), 2)); }
    let saved = restore(&visual.dir(), n, settings().visuals_keep).map_err(|e| (format!("cannot restore v{n}: {e}"), 1))?;
    Ok(match saved {
        Some(m) => format!("{}: v{n} is the working copy again, saved as v{m}", visual.name.as_str()),
        None => format!("{}: v{n} is already the working copy", visual.name.as_str()),
    })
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

    /// Writes a file with a modified time `secs` after the epoch, so "newest" is deterministic.
    fn write_at(path: &Path, body: &str, secs: u64) {
        std::fs::write(path, body).unwrap();
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
    }

    #[test]
    fn parses_visual_paths_and_rejects_others() {
        let v = Visual::parse(Path::new("/w/app/.canopy/visuals/pricing-page/v12.svg")).unwrap();
        assert_eq!((v.root.as_path(), v.name.as_str(), v.at), (Path::new("/w/app/.canopy/visuals"), "pricing-page", Version::Snapshot(12)));
        assert_eq!(Visual::parse(Path::new("/w/.canopy/visuals/a/index.html")).unwrap().at, Version::Working);
        for bad in ["/w/.canopy/visuals/a/v0.svg", "/w/.canopy/visuals/a/v01.png", "/w/.canopy/visuals/a/other.svg", "/w/.canopy/visuals/a/index.txt",
                    "/w/visuals/a/index.svg", "/w/.canopy/visuals/Bad/index.svg", "/w/.canopy/visuals/a--b/index.svg", "/w/.canopy/visuals/index.svg"] {
            assert_eq!(Visual::parse(Path::new(bad)), None, "{bad}");
        }
        assert_eq!([Version::parse_label("latest"), Version::parse_label("v3"), Version::parse_label("3"), Version::parse_label("v0")],
                   [Some(Version::Working), Some(Version::Snapshot(3)), Some(Version::Snapshot(3)), None]);
    }

    #[test]
    fn versions_follow_the_newest_working_file_across_formats() {
        let dir = Temp::new();
        let d = dir.0.as_path();
        assert_eq!(snapshot(d, 0).unwrap(), None, "no working file yet");
        write_at(&d.join("index.svg"), "one", 10);
        assert_eq!(snapshot(d, 0).unwrap(), Some(1));
        assert_eq!(snapshot(d, 0).unwrap(), None, "unchanged");
        write_at(&d.join("index.html"), "two", 20);
        assert_eq!(working(d), Some(d.join("index.html")), "the newest index wins");
        assert_eq!(snapshot(d, 0).unwrap(), Some(2));
        assert_eq!(std::fs::read_to_string(d.join("v2.html")).unwrap(), "two");
        write_at(&d.join("index.html"), "three", 30);
        assert_eq!(snapshot(d, 2).unwrap(), Some(3));
        assert_eq!(snapshots(d).unwrap().iter().map(|s| s.n).collect::<Vec<_>>(), [2, 3], "keep 2 prunes the oldest");
        // Restoring the HTML v2 keeps it the working file even though index.svg is still on disk.
        assert_eq!(restore(d, 2, 0).unwrap(), Some(4));
        assert_eq!(std::fs::read_to_string(working(d).unwrap()).unwrap(), "two");
        assert!(restore(d, 1, 0).is_err(), "pruned versions are gone");
    }

    #[test]
    fn changed_since_lists_only_newer_visuals() {
        let dir = Temp::new();
        let root = dir.0.join(DIR);
        for (name, secs) in [("old", 10), ("new", 30)] {
            std::fs::create_dir_all(root.join(name)).unwrap();
            write_at(&root.join(name).join("index.svg"), "<svg/>", secs);
        }
        let since = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(20);
        assert_eq!(changed_since(&dir.0.join("deeper/folder"), since), [root.join("new")]);
    }

    #[test]
    fn drawn_by_round_trips() {
        let dir = Temp::new();
        let agent = crate::canvas::SavedAgent { program: crate::programs::ProgramKey("codex".into()), session: Some(crate::programs::SessionId("s1".into())) };
        assert_eq!(drawn_by(&dir.0), None);
        set_drawn_by(&dir.0, &agent).unwrap();
        assert_eq!(drawn_by(&dir.0), Some(agent));
    }

    #[test]
    fn svg_checks_sizes_and_finds_marked_ids() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
            <g id="card"><rect id="cta" x="10" y="10" width="40" height="20" fill="#000"/><rect x="100" y="10" width="40" height="20" fill="#000"/></g>
            <rect id="footer" x="0" y="80" width="200" height="20" fill="#000"/></svg>"##;
        assert_eq!(svg_size(svg).unwrap(), (200, 100));
        let tree = svg_tree(svg).unwrap();
        assert_eq!(svg_ids_in(&tree, [0., 0., 60., 40.], 3), ["cta"], "the innermost named element, not its group");
        assert_eq!(svg_ids_in(&tree, [90., 0., 60., 40.], 3), ["card"], "an unnamed shape falls back to its named group");
        assert!(svg_ids_in(&tree, [0., 0., 200., 100.], 3).contains(&"footer".to_owned()));
        assert!(svg_tree(b"<svg").is_err());
    }

    #[test]
    fn ago_reads_plainly() {
        let now = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let at = |s| now - std::time::Duration::from_secs(s);
        assert_eq!([ago(at(5), now), ago(at(300), now), ago(at(7200), now), ago(at(200_000), now)], ["just now", "5 min ago", "2 h ago", "2 d ago"]);
    }
}
