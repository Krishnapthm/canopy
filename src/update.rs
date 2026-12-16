//! Knowing a newer Canopy exists, and installing it.
//!
//! The newest version is the tag GitHub's `releases/latest` redirects to: one `curl -I`
//! (curl is already needed by `install.sh`), no API, no token, no body. Installing runs the
//! release's own `install.sh`, the same script as the README's one-liner, so there is one
//! updater. Nothing here runs unless the user asks (`canopy update`, Check for Updates) or
//! `updates.check` is on, and then once at start: no timer.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};

const REPO: &str = "https://github.com/Krishnapthm/canopy";

/// A release version, `major.minor.patch`. Pre-release tags do not parse: they are never offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl FromStr for Version {
    type Err = String;
    /// `0.1.10` or `v0.1.10`.
    fn from_str(text: &str) -> Result<Self, String> {
        let parts: Vec<_> = text.trim().trim_start_matches('v').split('.').collect();
        let [a, b, c] = parts[..] else { return Err(format!("{text:?} is not a version like 0.1.10")) };
        let number = |part: &str| part.parse::<u32>().map_err(|_| format!("{text:?} is not a version like 0.1.10"));
        Ok(Self(number(a)?, number(b)?, number(c)?))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The running app's version.
pub fn current() -> Version {
    env!("CARGO_PKG_VERSION").parse().expect("Cargo.toml version is major.minor.patch")
}

/// The page for one release, or the newest when no version is given.
pub fn release_url(version: Option<Version>) -> String {
    match version {
        Some(v) => format!("{REPO}/releases/tag/v{v}"),
        None => format!("{REPO}/releases/latest"),
    }
}

/// The version in the `Location` header of a `releases/latest` redirect.
fn version_from_headers(headers: &str) -> Option<Version> {
    let value = headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("location").then_some(value)
    })?;
    value.trim().rsplit_once("/tag/")?.1.parse().ok()
}

/// The newest release, from GitHub: one request, not followed past the redirect.
pub fn latest() -> Result<Version, String> {
    let output = Command::new("curl")
        .args(["-fsSI", "-m", "8", &release_url(None)])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("cannot run curl: {error}"))?;
    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr);
        return Err(format!("cannot reach github.com: {}", why.trim()));
    }
    version_from_headers(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| "GitHub did not name a newest release".into())
}

/// The release archive this build's system has, as `install.sh` names it. None: no build exists
/// (Windows, Intel Macs), so there is nothing to install.
fn target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-aarch64"),
        ("macos", "aarch64") => Some("macos-aarch64"),
        _ => None,
    }
}

/// Whether `exe` is where `install.sh` puts the app: the bundle in `home/Applications`, or the
/// folder under `data` (`~/.local/share`). Both already resolved of links.
fn installed_in(exe: &Path, home: &Path, data: &Path) -> bool {
    exe.starts_with(home.join("Applications/Canopy.app")) || exe.starts_with(data.join("canopy"))
}

/// Why this copy cannot update itself, or `Ok` if `install.sh` made it.
pub fn can_update() -> Result<(), String> {
    if target().is_none() {
        return Err("there is no build for this system".into());
    }
    if crate::mods::app_env("HOME").is_some() {
        return Err("this is a Canopy run with its own home, not an installed app".into());
    }
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
        .unwrap_or_else(|| crate::mods::home().join(".local/share"));
    let exe = std::env::current_exe().and_then(|exe| exe.canonicalize()).map_err(|error| error.to_string())?;
    let resolve = |path: PathBuf| path.canonicalize().unwrap_or(path);
    if installed_in(&exe, &resolve(crate::mods::home()), &resolve(data)) {
        Ok(())
    } else {
        Err("this copy was not installed by install.sh (a source build, a package or another folder)".into())
    }
}

static INSTALLING: AtomicBool = AtomicBool::new(false);

/// Claims the one install that may run at a time; false if one already runs.
pub fn begin() -> bool {
    !INSTALLING.swap(true, Ordering::AcqRel)
}

pub fn finish() {
    INSTALLING.store(false, Ordering::Release);
}

/// Removes its folder when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Downloads the release's `install.sh` and runs it: the README's one-liner, saved to a file
/// first so a failed download is never mistaken for a success. `show` lets its progress print
/// (the CLI); otherwise the failure carries its last line. `CANOPY_RELEASES_URL` serves a mirror.
pub fn install(show: bool) -> Result<(), String> {
    let base = std::env::var("CANOPY_RELEASES_URL").unwrap_or_else(|_| format!("{REPO}/releases/latest/download"));
    let made = Command::new("mktemp").arg("-d").stdin(Stdio::null()).output().map_err(|error| format!("cannot run mktemp: {error}"))?;
    if !made.status.success() {
        return Err("cannot make a temporary folder".into());
    }
    let scratch = Scratch(PathBuf::from(String::from_utf8_lossy(&made.stdout).trim()));
    let script = scratch.0.join("install.sh");
    let fetched = Command::new("curl")
        .args(["-fsSL", "-m", "60", "-o"]).arg(&script).arg(format!("{base}/install.sh"))
        .stdin(Stdio::null()).output().map_err(|error| format!("cannot run curl: {error}"))?;
    if !fetched.status.success() {
        return Err(format!("cannot download install.sh: {}", last_line(&fetched.stderr)));
    }
    let mut run = Command::new("sh");
    run.arg(&script).stdin(Stdio::null());
    if show {
        return match run.status() {
            Ok(status) if status.success() => Ok(()),
            Ok(_) => Err("the installer failed".into()),
            Err(error) => Err(format!("cannot run sh: {error}")),
        };
    }
    let output = run.output().map_err(|error| format!("cannot run sh: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(last_line(&output.stderr))
    }
}

fn last_line(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("failed").trim().to_owned()
}

/// `canopy update [--check]`: the exit code. 0 whether or not a newer version exists; 1 when
/// the check or install failed, or this copy cannot update itself; 2 for bad arguments.
pub fn cli(args: &[String]) -> i32 {
    let check_only = match args {
        [] => false,
        [flag] if flag == "--check" => true,
        _ => {
            eprintln!("usage: canopy update [--check]");
            return 2;
        }
    };
    let have = current();
    let latest = match latest() {
        Ok(version) => version,
        Err(error) => {
            eprintln!("canopy update: {error}");
            return 1;
        }
    };
    if latest <= have {
        println!("canopy {have} is up to date");
        return 0;
    }
    println!("canopy {latest} is available (you have {have})");
    if check_only {
        return 0;
    }
    if let Err(why) = can_update() {
        eprintln!("canopy update: {why}\nSee {}", release_url(Some(latest)));
        return 1;
    }
    match install(true) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("canopy update: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_order_numerically() {
        let v = |text: &str| text.parse::<Version>().unwrap();
        assert_eq!(v("v0.1.10").to_string(), "0.1.10");
        assert!(v("0.1.10") > v("0.1.9"));
        assert!(v("0.2.0") > v("0.1.99"));
        for bad in ["", "1.2", "1.2.3.4", "0.2.0-rc1", "v1.x.3"] {
            assert!(bad.parse::<Version>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn newest_is_the_tag_in_the_redirect() {
        let headers = "HTTP/2 302 \r\ndate: now\r\nLocation: https://github.com/Krishnapthm/canopy/releases/tag/v0.1.10\r\n\r\n";
        assert_eq!(version_from_headers(headers), Some(Version(0, 1, 10)));
        assert_eq!(version_from_headers("HTTP/2 200\r\n\r\n"), None);
        assert_eq!(version_from_headers("location: https://github.com/x/y/releases/tag/v1.0.0-rc1"), None);
    }

    #[test]
    fn only_install_sh_locations_update() {
        let (home, data) = (Path::new("/Users/a"), Path::new("/Users/a/.local/share"));
        assert!(installed_in(Path::new("/Users/a/Applications/Canopy.app/Contents/MacOS/Canopy"), home, data));
        assert!(installed_in(Path::new("/Users/a/.local/share/canopy/canopy"), home, data));
        assert!(!installed_in(Path::new("/Applications/Canopy.app/Contents/MacOS/Canopy"), home, data));
        assert!(!installed_in(Path::new("/Users/a/Applications/Canopy.app.bak/Contents/MacOS/Canopy"), home, data));
        assert!(!installed_in(Path::new("/Users/a/projects/canopy/target/debug/canopy"), home, data));
    }
}
