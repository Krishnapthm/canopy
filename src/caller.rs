//! The Canopy terminal this process runs in, proven by its core rather than taken on trust.
//!
//! Every hook and CLI call that acts for "my terminal" asks here. `HC_TERMINAL_ID` alone can lie:
//! a Claude Code background session inherits the environment of the `claude` that started Claude's
//! daemon, which may have been another terminal, a closed dev window or a different core. So an id
//! counts only when the core named by `HC_TERMINAL_SOCKET` reports that terminal and its process
//! is an ancestor of this one. Copied variables cannot pass that: a daemon-hosted session descends
//! from the daemon, and a closed terminal's core no longer answers.
use std::ffi::{OsStr, OsString};
use std::sync::OnceLock;
use std::time::Duration;

pub struct Caller {
    pub id: String,
    /// The core that owns the terminal. `wire::hc` sends every later core call here.
    pub socket: Option<OsString>,
}

/// Who sent a request over the window's socket. The window works it out from the calling process,
/// as the system reports it, never from what the request says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The user: a shell they opened here (its terminal), or any process in a test home.
    User(Option<String>),
    /// An agent, by its terminal. A shell or process it started counts as the agent.
    Agent(String),
    /// A process Canopy cannot place: outside its terminals, or detached from them.
    Unknown,
}

impl Source {
    pub fn terminal(&self) -> Option<&str> {
        match self {
            Source::User(terminal) => terminal.as_deref(),
            Source::Agent(terminal) => Some(terminal),
            Source::Unknown => None,
        }
    }
}

/// The process at the other end of `stream` and its parents, nearest first; empty when the system
/// does not say. `None`: this platform cannot tell, and the request's own word is used.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn peer(stream: &std::os::unix::net::UnixStream) -> Option<Vec<u32>> {
    Some(peer_pid(stream).map_or_else(Vec::new, |pid| lineage(pid, parent)))
}

/// shortcut: Windows trusts the request's `caller`; ask its socket once Canopy ships there.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn peer<S>(_: &S) -> Option<Vec<u32>> { None }

#[cfg(target_os = "macos")]
fn peer_pid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut pid: libc::pid_t = 0;
    let mut size = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    // The kernel writes one pid_t into `pid`, which outlives the call.
    let ok = unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_LOCAL, libc::LOCAL_PEERPID, (&raw mut pid).cast(), &mut size) } == 0;
    u32::try_from(pid).ok().filter(|pid| ok && *pid > 1)
}

#[cfg(target_os = "linux")]
fn peer_pid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut peer = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // The kernel writes one ucred into `peer`, which outlives the call.
    let ok = unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut peer).cast(), &mut size) } == 0;
    u32::try_from(peer.pid).ok().filter(|pid| ok && *pid > 1)
}

/// Whether this window's home is a scratch one a script made (scripts/dev, sandbox, bench), where
/// any process may drive it. Read from the window's own environment, which no caller can change.
pub fn test_home() -> bool {
    static TEST: OnceLock<bool> = OnceLock::new();
    *TEST.get_or_init(|| std::env::var_os("CANOPY_TEST_HOME").is_some_and(|v| v == "1") && std::env::var_os("CANOPY_HOME").is_some_and(|h| !h.is_empty()))
}

static CALLER: OnceLock<Result<Caller, String>> = OnceLock::new();

/// This process's terminal, resolved once. The error is a sentence for the user.
pub fn current() -> Result<&'static Caller, &'static str> {
    CALLER.get_or_init(resolve).as_ref().map_err(String::as_str)
}

/// The caller, or None after saying on stderr why an inherited terminal id was not trusted.
/// Silent outside Canopy, where there is no id and nothing to explain.
pub fn trusted() -> Option<&'static Caller> {
    match current() {
        Ok(caller) => Some(caller),
        Err(reason) => {
            if std::env::var_os("HC_TERMINAL_ID").is_some_and(|id| !id.is_empty()) {
                eprintln!("canopy: {reason}");
            }
            None
        }
    }
}

/// The proven caller's core socket, without resolving one. The window process never resolves a
/// caller, so its core calls keep their own environment.
pub(crate) fn socket() -> Option<&'static OsStr> {
    CALLER.get()?.as_ref().ok()?.socket.as_deref()
}

/// Accepts hook identifiers safe to use as label keys and file basenames.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn resolve() -> Result<Caller, String> {
    let id = std::env::var("HC_TERMINAL_ID").ok().filter(|id| !id.is_empty())
        .ok_or("run this inside a Canopy terminal ($HC_TERMINAL_ID is not set)")?;
    if !valid_id(&id) {
        return Err(format!("{id} is not a terminal id"));
    }
    let socket = std::env::var_os("HC_TERMINAL_SOCKET").filter(|s| !s.is_empty());
    prove(&id, socket.as_deref())?;
    Ok(Caller { id, socket })
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn prove(id: &str, socket: Option<&OsStr>) -> Result<(), String> {
    let inherited = "its environment was inherited from another process (a Claude background session or a shell started elsewhere). Start the agent in its Canopy terminal";
    // `hc` starts a core where none listens, so only ask a core that is already running.
    let live = socket.is_some_and(|s| std::os::unix::net::UnixStream::connect(s).is_ok());
    if !live {
        return Err(format!("the core of terminal {id} is not running ($HC_TERMINAL_SOCKET), so {inherited}"));
    }
    let get = ["get".to_owned(), id.to_owned(), "--json".to_owned()];
    let record = match crate::wire::hc_at(socket, &get, Duration::from_millis(800)) {
        Ok((0, out, _)) => serde_json::from_str::<serde_json::Value>(&out).ok(),
        _ => None,
    };
    let pid = record.as_ref().and_then(|r| r["pid"].as_u64()).and_then(|p| u32::try_from(p).ok())
        .ok_or_else(|| format!("terminal {id} is not running in its core, so {inherited}"))?;
    if descends_from(std::process::id(), pid, parent) {
        Ok(())
    } else {
        Err(format!("this process is not running inside terminal {id}: {inherited}"))
    }
}

/// shortcut: other platforms trust the variables, as before; prove them once Windows gets hooks.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn prove(_: &str, _: Option<&OsStr>) -> Result<(), String> {
    Ok(())
}

/// Whether `ancestor` is `pid` or one of its parents, within 64 steps and above init.
fn descends_from(pid: u32, ancestor: u32, parent: impl Fn(u32) -> Option<u32>) -> bool {
    lineage(pid, parent).contains(&ancestor)
}

/// `pid` and its parents, nearest first.
fn lineage(pid: u32, parent: impl Fn(u32) -> Option<u32>) -> Vec<u32> {
    std::iter::successors(Some(pid), |&pid| parent(pid).filter(|&next| next > 1 && next != pid)).take(64).collect()
}

#[cfg(target_os = "macos")]
fn parent(pid: u32) -> Option<u32> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    // The kernel writes a fixed-size record; reject failed or partial reads.
    let read = unsafe { libc::proc_pidinfo(i32::try_from(pid).ok()?, libc::PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), size) };
    (read == size).then(|| unsafe { info.assume_init() }.pbi_ppid)
}

#[cfg(target_os = "linux")]
fn parent(pid: u32) -> Option<u32> {
    // `pid (comm) state ppid ...`; comm may hold spaces and parentheses, so split at the last `)`.
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_up_to_the_terminal_and_no_further() {
        // 50 -> 40 -> 30 -> 1 (init)
        let tree = |pid| match pid { 50 => Some(40), 40 => Some(30), 30 => Some(1), _ => None };
        assert!(descends_from(50, 50, tree));
        assert!(descends_from(50, 30, tree));
        assert!(!descends_from(50, 20, tree), "an unrelated terminal is not an ancestor");
        assert!(!descends_from(50, 1, tree), "the walk stops above init");
        assert!(!descends_from(7, 3, |pid| Some(pid)), "a self-parent ends the walk");
        assert!(!descends_from(1000, 900, |pid| Some(pid + 1)), "the walk is bounded");
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_child_descends_from_this_process_but_not_the_reverse() {
        let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        let (me, kid) = (std::process::id(), child.id());
        assert_eq!(parent(kid), Some(me));
        assert!(descends_from(kid, me, parent));
        assert!(!descends_from(me, kid, parent));
        let _ = child.kill();
        let _ = child.wait();
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn the_system_names_the_process_on_the_socket() {
        let (here, _there) = std::os::unix::net::UnixStream::pair().unwrap();
        assert_eq!(peer(&here).unwrap().first(), Some(&std::process::id()));
    }
}
