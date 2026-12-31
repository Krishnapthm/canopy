// Modified for Canopy.
//! Asynchronous text files for mods. Writes reject a stale editor snapshot.
use gpui_shell::{HostError, HostValue};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;

pub const LIMIT: u64 = 1024 * 1024;
static WRITES: Mutex<()> = Mutex::new(());

pub fn read(path: &Path) -> Result<Option<String>, String> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut text = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > LIMIT {
        return Err("Text file exceeds 1 MiB".into());
    }
    Ok(Some(text))
}

/// The last texts Canopy itself wrote to each file, so a watcher can tell the user's
/// saves from an agent's writes.
static OWN_WRITES: std::sync::Mutex<Vec<(std::path::PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

/// Whether `text` is what Canopy wrote to `path` (canonical). Answering forgets that write
/// and the older ones of the same file.
pub(crate) fn take_own_write(path: &Path, text: &str) -> bool {
    let Ok(mut writes) = OWN_WRITES.lock() else { return false };
    let Some(found) = writes.iter().position(|(p, t)| p == path && t == text) else { return false };
    let mut at = 0;
    writes.retain(|(p, _)| {
        at += 1;
        at - 1 > found || p != path
    });
    true
}

pub(crate) fn write(path: &Path, text: &str, expected: Option<&str>) -> Result<(), String> {
    // Recorded before the bytes land, so the watcher can never see them first.
    if let (Ok(real), Ok(mut writes)) = (path.canonicalize(), OWN_WRITES.lock()) {
        // shortcut: the last 16 saves across all files, key by file if parallel editors miss.
        if writes.len() >= 16 { writes.remove(0); }
        writes.push((real, text.to_owned()));
    }
    let _guard = WRITES.lock().map_err(|e| e.to_string())?;
    if text.len() as u64 > LIMIT {
        return Err("Text file exceeds 1 MiB".into());
    }
    if read(path)?.as_deref() != expected {
        return Err(
            "The file changed outside Canopy. Reload before saving; your draft is still here."
                .into(),
        );
    }
    let parent = path.parent().ok_or("File needs a parent directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    if expected.is_none() {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        return f.write_all(text.as_bytes()).map_err(|e| e.to_string());
    }
    // Resolve symlinks so replacing the file does not replace the link itself.
    let target = crate::persist::resolve_target(path).map_err(|e| e.to_string())?;
    let temp = target.with_file_name(format!(
        ".herdr-app-write-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let result = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        f.set_permissions(
            std::fs::metadata(&target)
                .map_err(|e| e.to_string())?
                .permissions(),
        )
        .map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        if read(&target)?.as_deref() != expected {
            return Err("The file changed while saving. Reload before saving.".into());
        }
        std::fs::rename(&temp, &target).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(temp);
    result
}

/// Runs file work off the UI thread. In tests it runs here: GPUI's test executor refuses a wake
/// from a thread of its own, and a headless test opens dialogs that read files (ui_test.rs).
fn off_thread(work: impl FnOnce() + Send + 'static) {
    #[cfg(test)]
    work();
    #[cfg(not(test))]
    std::thread::spawn(work);
}

/// Reads off the UI thread: the text, or null when absent.
pub fn read_with(
    read: impl FnOnce() -> Result<Option<String>, String> + Send + 'static,
) -> impl std::future::Future<Output = Result<HostValue, HostError>> + Send {
    let (tx, rx) = async_channel::bounded(1);
    off_thread(move || {
        let _ = tx.send_blocking(read());
    });
    async move {
        let value = rx
            .recv()
            .await
            .map_err(|e| HostError::new(e.to_string()))?
            .map_err(HostError::new)?;
        Ok(value.map(HostValue::from).unwrap_or(HostValue::Null))
    }
}

pub fn write_text(
    path: String,
    text: String,
    expected: Option<String>,
) -> impl std::future::Future<Output = Result<HostValue, HostError>> + Send {
    let (tx, rx) = async_channel::bounded(1);
    off_thread(move || {
        let _ = tx.send_blocking(write(Path::new(&path), &text, expected.as_deref()));
    });
    async move {
        rx.recv()
            .await
            .map_err(|e| HostError::new(e.to_string()))?
            .map_err(HostError::new)?;
        Ok(HostValue::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_save_from_canopy_is_told_apart_from_an_outside_write() {
        let path = std::env::temp_dir().join(format!("canopy-own-write-{}.md", std::process::id()));
        std::fs::write(&path, "agent").unwrap();
        let real = path.canonicalize().unwrap();
        assert!(!take_own_write(&real, "agent"));
        write(&path, "mine", Some("agent")).unwrap();
        write(&path, "mine again", Some("mine")).unwrap();
        assert!(!take_own_write(&real, "the agent's next one"));
        assert!(take_own_write(&real, "mine again"), "a watcher that read only the last save");
        assert!(!take_own_write(&real, "mine"), "older saves are forgotten with it");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn creates_updates_and_rejects_stale_text() {
        let root = std::env::temp_dir().join(format!(
            "herdr-app-files-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = root.join(".brain/todo.md");
        assert_eq!(read(&path).unwrap(), None);
        write(&path, "- [ ] Task\n", None).unwrap();
        assert!(write(&path, "overwrite", None).is_err());
        write(&path, "- [x] Task\n", Some("- [ ] Task\n")).unwrap();
        assert!(write(&path, "stale", Some("- [ ] Task\n")).is_err());
        assert_eq!(read(&path).unwrap().unwrap(), "- [x] Task\n");
        std::fs::remove_dir_all(root).unwrap();
    }
}
