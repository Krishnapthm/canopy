// Modified for Canopy.
//! Finding herdr-core (`hc`) on this machine. The app doesn't carry one: it
//! uses the core people installed, or installs the core's own release.
//!
//! Where it looks, in order: `app.core` in config.toml; this process's PATH;
//! the person's login shell's PATH (an app opened from the Dock or a
//! launcher doesn't get it); then the usual install places. A candidate
//! counts only if `--version` says `hc …`: some window managers ship an
//! unrelated `hc`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

#[cfg(any(target_os = "macos", all(test, unix)))]
mod cli_link;

static BIN: Mutex<Option<PathBuf>> = Mutex::new(None);

#[cfg(target_os = "macos")]
pub fn install_cli_link() {
    if let Err(e) = std::thread::Builder::new().name("cli-link".into()).spawn(|| {
        let result = std::env::current_exe().and_then(|exe| cli_link::ensure(&crate::mods::home(), &exe));
        if let Err(e) = result {
            tracing::warn!("cannot install canopy CLI link: {e}");
        }
    }) {
        tracing::warn!("cannot start canopy CLI setup: {e}");
    }
}

/// The core the app runs (`hc` until one is found).
pub fn path() -> PathBuf {
    BIN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone().unwrap_or_else(|| PathBuf::from("hc"))
}

/// Uses this core from now on, and puts its folder first on PATH so mods'
/// `hc()` and anything the app runs find the same one.
pub fn use_core(bin: PathBuf) {
    if let Some(dir) = bin.parent() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs: Vec<PathBuf> = vec![dir.to_path_buf()];
        dirs.extend(std::env::split_paths(&path).filter(|d| d != dir));
        if let Ok(joined) = std::env::join_paths(dirs) {
            // SAFETY: set once at start, before other threads read the environment.
            unsafe { std::env::set_var("PATH", joined) };
        }
    }
    *BIN.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(bin);
}

/// Makes `canopy` reachable in every terminal, installed or not: `<app home>/bin/canopy` links to
/// this app, and that folder goes first on the app's PATH, which a core the app starts inherits and
/// `Core::run` passes to each local terminal. Agents call `canopy wire` and `canopy spawn` by name.
// shortcut: Unix only; Windows terminals still need the installer's PATH entry.
#[cfg(unix)]
pub fn put_cli_on_path() {
    let dir = crate::mods::app_dir().join("bin");
    let link = dir.join("canopy");
    if let Ok(exe) = std::env::current_exe()
        && std::fs::read_link(&link).ok() != Some(exe.clone())
    {
        let made = std::fs::create_dir_all(&dir).and_then(|()| {
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&exe, &link)
        });
        if let Err(e) = made {
            eprintln!("canopy: cannot link {}: {e}", link.display());
        }
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::iter::once(dir.clone()).chain(std::env::split_paths(&path).filter(|d| *d != dir));
    if let Ok(joined) = std::env::join_paths(dirs) {
        // SAFETY: called at startup, before other threads read the environment.
        unsafe { std::env::set_var("PATH", joined) };
    }
}

/// Hands a `canopy` found by name inside a core terminal to the app that owns
/// that terminal, `<app home>/bin/canopy` (see `put_cli_on_path`). A login
/// shell's profile can put another install (`~/.local/bin/canopy`) first on PATH,
/// and that one would read and rewrite this home with its own rules. Returns
/// only when this binary is the owner or there is none.
#[cfg(unix)]
pub fn hand_off_to_owner(args: &[String]) {
    use std::os::unix::process::CommandExt;
    // Only a hint for which install runs; commands that act for a terminal prove it (crate::caller).
    let in_terminal = std::env::var_os("HC_TERMINAL_ID").is_some_and(|t| !t.is_empty());
    let Some(owner) = owner(args.first().map(String::as_str), in_terminal, &crate::mods::app_dir()) else { return };
    let e = Command::new(&owner).args(&args[1..]).exec();
    eprintln!("canopy: cannot run {}: {e}", owner.display());
}

/// The owner to run instead of this binary, or None. A path in `argv0` was
/// chosen on purpose (hooks pass the absolute app), so only a bare name hands off.
#[cfg(unix)]
fn owner(argv0: Option<&str>, in_terminal: bool, app_dir: &Path) -> Option<PathBuf> {
    if !in_terminal || argv0.is_none_or(|a| a.contains('/')) {
        return None;
    }
    let link = app_dir.join("bin").join("canopy");
    let me = std::env::current_exe().and_then(|e| e.canonicalize()).ok()?;
    (link.canonicalize().ok()? != me).then_some(link)
}

/// Finder and Dock launches don't inherit the person's shell PATH.
#[cfg(target_os = "macos")]
pub fn fill_path() {
    if std::os::unix::process::parent_id() != 1 {
        return;
    }
    let home = crate::mods::home();
    let current = std::env::var_os("PATH").unwrap_or_default();
    let login = login_shell_env();
    if let Some(path) = merged_path(login.as_ref().map(|v| v[0].as_os_str()), &usual_dirs(&home)[..3], &current) {
        // SAFETY: called at startup, before other threads read the environment.
        unsafe { std::env::set_var("PATH", path) };
    }
    if let Some(values) = login {
        for (name, value) in ["VISUAL", "EDITOR"].into_iter().zip(&values[1..]) {
            if std::env::var_os(name).is_none() && !value.is_empty() {
                // SAFETY: startup precedes other environment readers.
                unsafe { std::env::set_var(name, value) };
            }
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn merged_path(login: Option<&std::ffi::OsStr>, usual: &[PathBuf], current: &std::ffi::OsStr) -> Option<std::ffi::OsString> {
    let mut dirs: Vec<PathBuf> = login.map(|path| dirs_on(path).collect()).unwrap_or_default();
    dirs.extend_from_slice(usual);
    dirs.extend(dirs_on(current));
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|dir| seen.insert(dir.clone()));
    std::env::join_paths(dirs).ok()
}

/// `hc X.Y.Z` if this binary is herdr-core and runs.
pub fn version(bin: &Path) -> Option<String> {
    let out = crate::spawn::command(bin).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && text.starts_with("hc ")).then_some(text)
}

/// The first herdr-core found, or None.
pub fn find(configured: Option<&str>) -> Option<PathBuf> {
    let home = crate::mods::home();
    let pick = |candidates: Vec<PathBuf>| candidates.into_iter().filter(|c| c.is_file()).find(|c| version(c).is_some());
    if let Some(found) = pick(configured.map(|c| vec![expand(c, &home)]).unwrap_or_default()) {
        return Some(found);
    }
    // Tests: HERDR_CORE_DIRS replaces every place Canopy would look.
    if let Some(dirs) = std::env::var_os("HERDR_CORE_DIRS") {
        return pick(std::env::split_paths(&dirs).flat_map(|d| names(&d)).collect());
    }
    // The quick places first; the login shell (slow) only if they have none.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let quick: Vec<PathBuf> = dirs_on(&path).chain(usual_dirs(&home)).flat_map(|d| names(&d)).collect();
    pick(quick).or_else(|| pick(dirs_on(&login_shell_path()?).flat_map(|d| names(&d)).collect()))
}

fn expand(p: &str, home: &Path) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(p),
    }
}

fn names(dir: &Path) -> [PathBuf; 2] {
    let exe = std::env::consts::EXE_SUFFIX;
    [dir.join(format!("herdr-core{exe}")), dir.join(format!("hc{exe}"))]
}

fn dirs_on(path: &std::ffi::OsStr) -> impl Iterator<Item = PathBuf> + '_ {
    std::env::split_paths(path)
}

/// Where herdr-core gets installed: its own installer and Canopy 1.x's
/// (~/.local/bin), Homebrew, mise, Nix, cargo.
fn usual_dirs(home: &Path) -> Vec<PathBuf> {
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData/Local"));
        return vec![local.join("Programs/herdr-core"), home.join(".cargo/bin")];
    }
    let mut dirs = vec![
        home.join(".local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join(".local/share/mise/shims"),
        home.join(".nix-profile/bin"),
        PathBuf::from("/run/current-system/sw/bin"),
        home.join(".cargo/bin"),
    ];
    if cfg!(target_os = "macos") {
        dirs.push(home.join(".local/share/herdr-core/current/Contents/MacOS"));
        // Older installers placed the bundle directly in herdr-core.
        dirs.push(home.join(".local/share/herdr-core/Herdr Core.app/Contents/MacOS"));
    }
    dirs
}

/// The PATH the person's login shell sets up, or None if it doesn't answer quickly.
fn login_shell_path() -> Option<std::ffi::OsString> {
    login_shell_env().map(|values| values[0].clone())
}

fn login_shell_env() -> Option<[std::ffi::OsString; 3]> {
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut child = Command::new(shell)
        .args(["-lc", "printf '%s\\0%s\\0%s' \"$PATH\" \"$VISUAL\" \"$EDITOR\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // A slow or interactive shell profile must not hold up the app.
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        if child.try_wait().ok()?.is_some() {
            break;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    let mut values = out.splitn(3, '\0');
    Some([values.next()?.into(), values.next()?.into(), values.next()?.into()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn the_independent_core_bundle_is_a_discovery_fallback() {
        let home = Path::new("/Users/test");
        let dir = home.join(".local/share/herdr-core/current/Contents/MacOS");
        let legacy = home.join(".local/share/herdr-core/Herdr Core.app/Contents/MacOS");
        let dirs = usual_dirs(home);
        assert_eq!(&dirs[dirs.len() - 2..], &[dir.clone(), legacy]);
        assert_eq!(names(&dir)[0], dir.join("herdr-core"));
    }

    #[cfg(unix)]
    #[test]
    fn setup_can_replace_an_unusable_core_before_reconnecting() {
        const CHILD: &str = "HERDR_TEST_RESELECT_CORE";
        if std::env::var_os(CHILD).is_none() {
            let output = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "core_bin::tests::setup_can_replace_an_unusable_core_before_reconnecting", "--nocapture"])
                .env(CHILD, "1").output().unwrap();
            assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
            return;
        }
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("herdr-core-reselect-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let bad = root.join("bad-hc");
        std::fs::write(&bad, "#!/bin/sh\nif [ \"$1\" = --version ]; then echo hc 0.1.18; exit; fi\nread hello\necho unusable >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
        for replacement in ["chosen", "installed"] {
            use_core(find(Some(bad.to_str().unwrap())).unwrap());
            assert!(crate::hc::Core::connect().is_err());
            let good = root.join(replacement);
            let hello = serde_json::json!({"result": {"selected": replacement}});
            std::fs::write(&good, format!("#!/bin/sh\nread hello\necho '{hello}'\n")).unwrap();
            std::fs::set_permissions(&good, std::fs::Permissions::from_mode(0o755)).unwrap();
            use_core(good.clone());
            let core = crate::hc::Core::connect().unwrap_or_else(|e| panic!("{replacement}: {e:#}"));
            assert_eq!(path(), good);
            assert_eq!(core.hello["selected"], replacement);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_canopy_found_by_name_hands_off_to_the_terminals_app() {
        let home = std::env::temp_dir().join(format!("canopy-owner-{}", std::process::id()));
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let link = bin.join("canopy");
        let _ = std::fs::remove_file(&link);
        assert_eq!(owner(Some("canopy"), true, &home), None, "no owner link");
        std::os::unix::fs::symlink("/bin/sh", &link).unwrap();
        assert_eq!(owner(Some("canopy"), true, &home), Some(link.clone()), "another install");
        assert_eq!(owner(Some("/x/canopy"), true, &home), None, "a path is kept");
        assert_eq!(owner(Some("canopy"), false, &home), None, "outside a terminal");
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &link).unwrap();
        assert_eq!(owner(Some("canopy"), true, &home), None, "already the owner");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn startup_path_keeps_shell_order_and_falls_back_to_usual_dirs() {
        let usual = [PathBuf::from("/home/test/.local/bin"), PathBuf::from("/opt/homebrew/bin")];
        let current = std::env::join_paths(["/usr/bin", "/bin"]).unwrap();
        let login = std::env::join_paths(["/custom/bin", "/opt/homebrew/bin", "/usr/bin"]).unwrap();
        let merged = merged_path(Some(&login), &usual, &current).unwrap();
        assert_eq!(std::env::split_paths(&merged).collect::<Vec<_>>(), ["/custom/bin", "/opt/homebrew/bin", "/usr/bin", "/home/test/.local/bin", "/bin"].map(PathBuf::from));
        let fallback = merged_path(None, &usual, &current).unwrap();
        assert_eq!(std::env::split_paths(&fallback).collect::<Vec<_>>(), ["/home/test/.local/bin", "/opt/homebrew/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    }

    // Fakes the binary with a shell script.
    #[cfg(unix)]
    #[test]
    fn only_a_binary_that_says_hc_counts() {
        // Runtime writes can leave a writer fd in a parallel fork, causing ETXTBSY.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/core-bin");
        assert_eq!(version(&dir.join("hc")), None);
        let real = dir.join("herdr-core");
        assert_eq!(version(&real).as_deref(), Some("hc 0.1.1"));
        assert_eq!(find(Some(real.to_str().unwrap())), Some(real));
    }
}
