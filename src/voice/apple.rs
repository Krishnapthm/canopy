//! Apple's on-device speech recognition, macOS 26 and later, through src/voice/apple.swift. The
//! audio stays on this machine. macOS keeps one speech model per language, which it downloads only
//! when the user asks ([`download`]).

use super::Problem;

/// What macOS has for a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// An older macOS, another system, or a language Apple does not have.
    Unsupported,
    NeedsDownload,
    Downloading,
    Ready,
}

#[cfg(target_os = "macos")]
pub use os::{download, status, supported};
#[cfg(target_os = "macos")]
pub(in crate::voice) use os::run;

#[cfg(target_os = "macos")]
mod os {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
    use std::time::{Duration, Instant};

    use super::super::session::{LAST_WORDS, Quiet, Update};
    use super::super::{Words, safe};
    use super::{Problem, Status};

    type Report = extern "C" fn(*mut c_void, i32, u32, *const c_char);

    unsafe extern "C" {
        fn canopy_speech_status(language: *const c_char, context: *mut c_void, report: Report);
        fn canopy_speech_download(language: *const c_char, context: *mut c_void, report: Report);
        fn canopy_speech_start(language: *const c_char, hints: *const c_char, context: *mut c_void, report: Report) -> *mut c_void;
        fn canopy_speech_push(dictation: *mut c_void, pcm: *const u8, count: isize);
        fn canopy_speech_finish(dictation: *mut c_void);
        fn canopy_speech_free(dictation: *mut c_void);
    }

    /// The kinds of `Kind` in apple.swift.
    #[derive(Debug)]
    enum Event {
        Words(u32, Words),
        Ready,
        Done,
        Failed(String),
        NeedsDownload,
    }

    fn event(kind: i32, segment: u32, text: String) -> Event {
        match kind {
            0 => Event::Words(segment, Words::Replace(text)),
            1 => Event::Words(segment, Words::Final(text)),
            2 => Event::Ready,
            3 => Event::Done,
            5 => Event::NeedsDownload,
            _ => Event::Failed(text),
        }
    }

    fn text(text: *const c_char) -> String {
        // SAFETY: apple.swift passes a NUL-terminated string that lives for the call.
        unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
    }

    /// Without NUL, which no language code or name holds.
    fn c(text: &str) -> CString { CString::new(text.replace('\0', "")).unwrap_or_default() }

    /// Whether this macOS has it.
    pub fn supported() -> bool {
        let v = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
        v.majorVersion >= 26
    }

    extern "C" fn once(context: *mut c_void, kind: i32, _: u32, message: *const c_char) {
        // SAFETY: `ask` leaked this box for the one report that comes.
        let reply = unsafe { Box::from_raw(context.cast::<Sender<(i32, String)>>()) };
        let _ = reply.send((kind, text(message)));
    }

    /// Calls a function that reports once and waits for it.
    fn ask(function: unsafe extern "C" fn(*const c_char, *mut c_void, Report), language: &str) -> Option<(i32, String)> {
        let (reply, answer) = std::sync::mpsc::channel();
        let context = Box::into_raw(Box::new(reply)).cast();
        // SAFETY: the function copies the language and reports exactly once with the context.
        unsafe { function(c(language).as_ptr(), context, once) };
        answer.recv().ok()
    }

    /// Asks macOS; call it off the UI thread.
    pub fn status(language: &str) -> Status {
        if !supported() { return Status::Unsupported; }
        match ask(canopy_speech_status, language) {
            Some((3, _)) => Status::Ready,
            Some((2, _)) => Status::Downloading,
            Some((1, _)) => Status::NeedsDownload,
            _ => Status::Unsupported,
        }
    }

    /// Has macOS download the language's speech model and waits for it; call it off the UI thread.
    pub fn download(language: &str) -> Result<(), String> {
        match ask(canopy_speech_download, language) {
            Some((3, _)) => Ok(()),
            Some((_, why)) => Err(safe(&why, None)),
            None => Err("macOS did not answer".into()),
        }
    }

    extern "C" fn heard(context: *mut c_void, kind: i32, segment: u32, words: *const c_char) {
        // SAFETY: `run` leaked this box; it stays valid until the last report, below.
        let events = unsafe { &*context.cast::<Sender<Event>>() };
        let event = event(kind, segment, text(words));
        let last = matches!(event, Event::Done | Event::Failed(_));
        let _ = events.send(event);
        // SAFETY: nothing is reported after `done` or `failed`.
        if last { drop(unsafe { Box::from_raw(context.cast::<Sender<Event>>()) }); }
    }

    /// Frees the dictation however [`run`] ends.
    struct Dictation(*mut c_void);
    impl Drop for Dictation {
        // SAFETY: the pointer came from `canopy_speech_start` and is freed once.
        fn drop(&mut self) { unsafe { canopy_speech_free(self.0) } }
    }

    /// The whole dictation of the audio that arrives on `audio`.
    pub(in crate::voice) fn run(language: &str, hints: &[String], mut quiet: Quiet, audio: &Receiver<Vec<u8>>, updates: &async_channel::Sender<Update>, cancel: &AtomicBool) -> Result<(), Problem> {
        if !supported() { return Err(Problem::Config("Apple dictation needs macOS 26 or later. Pick another provider in Settings, Voice.".into())); }
        let (reports, events) = std::sync::mpsc::channel();
        let context = Box::into_raw(Box::new(reports));
        // SAFETY: both strings are copied; the context lives until the last report.
        let dictation = unsafe { canopy_speech_start(c(language).as_ptr(), c(&hints.join("\n")).as_ptr(), context.cast(), heard) };
        if dictation.is_null() {
            // SAFETY: nothing is reported when it did not start.
            drop(unsafe { Box::from_raw(context) });
            return Err(Problem::Config("Apple dictation did not start".into()));
        }
        let dictation = Dictation(dictation);
        let mut deadline = None::<Instant>;
        loop {
            if cancel.load(Ordering::Relaxed) || deadline.is_some_and(|at| Instant::now() > at) { return Ok(()); }
            // Audio paces the loop; after its end, the reports do.
            if deadline.is_none() {
                match audio.recv_timeout(Duration::from_millis(100)) {
                    Ok(pcm) => {
                        if quiet.push(&pcm) { let _ = updates.try_send(Update::Quiet); }
                        // SAFETY: the samples are copied during the call.
                        unsafe { canopy_speech_push(dictation.0, pcm.as_ptr(), pcm.len() as isize) };
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => {
                        // SAFETY: the dictation lives until this function returns.
                        unsafe { canopy_speech_finish(dictation.0) };
                        deadline = Some(Instant::now() + LAST_WORDS);
                    }
                }
            }
            let wait = if deadline.is_some() { Duration::from_millis(50) } else { Duration::ZERO };
            while let Ok(event) = events.recv_timeout(wait) {
                match event {
                    Event::Words(segment, words) => { quiet.heard(&words); let _ = updates.try_send(Update::Words(format!("apple-{segment}"), words)); }
                    Event::Ready => { let _ = updates.try_send(Update::Listening); }
                    Event::Done => return Ok(()),
                    Event::NeedsDownload => return Err(Problem::NeedsDownload),
                    Event::Failed(why) => return Err(Problem::Apple(safe(&why, None))),
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_language_apple_does_not_have_is_unsupported() {
            // Reads what macOS has; nothing is downloaded.
            assert_eq!(status("xx"), Status::Unsupported);
        }

        #[test]
        fn a_dictation_that_never_starts_ends_and_frees_itself() {
            let (audio, heard) = std::sync::mpsc::channel::<Vec<u8>>();
            drop(audio);
            let (updates, _events) = async_channel::unbounded();
            let end = run("xx", &[], Quiet::new(0), &heard, &updates, &AtomicBool::new(false));
            assert!(matches!(end, Err(Problem::Apple(_) | Problem::Config(_))), "{end:?}");
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn supported() -> bool { false }
#[cfg(not(target_os = "macos"))]
pub fn status(_: &str) -> Status { Status::Unsupported }
#[cfg(not(target_os = "macos"))]
pub fn download(_: &str) -> Result<(), String> { Err("Apple dictation is only on macOS".into()) }
