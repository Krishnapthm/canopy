//! One dictation from the microphone to words: its own thread connects while the microphone already
//! records into a bounded buffer, so the first word is not lost. Dropping [`Session`] closes the
//! microphone and the connection; [`Session::stop`] closes the microphone and waits a few seconds
//! for the last words.
//!
//! macOS does all of it on this machine when the plan says so ([`super::apple`]). A user's own server without live transcription gets each phrase, cut at a pause, as a file.

use std::io::ErrorKind;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use reqwest::Url;
use serde_json::Value;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{HandshakeError, Message, WebSocket};

use super::{Engine, Plan, Problem, RATE, Server, Wire, Words, capture, elevenlabs, openai, safe};

/// Capture callbacks held while the connection opens: about a minute.
const BUFFERED: usize = 6_000;
/// The most audio in one message.
const MESSAGE: usize = 32_000;
const CONNECT: Duration = Duration::from_secs(10);
/// How long a stopped session waits for the last words.
pub(super) const LAST_WORDS: Duration = Duration::from_secs(5);
/// How long a read waits before the next audio is sent. Only while a session runs.
const TICK: Duration = Duration::from_millis(20);

#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    /// The provider took the session and hears the microphone.
    Listening,
    /// The server has no live transcription: words arrive at each pause.
    Phrases,
    Words(String, Words),
    MicSilent,
    /// The chosen microphone is not there: the system's default records.
    MicFallback,
    /// Nothing was said for `voice.stop_after`.
    Quiet,
    Failed(Problem),
    Done,
}

pub struct Session {
    stop: Option<Sender<()>>,
    cancel: Arc<AtomicBool>,
}

impl Session {
    pub fn start(plan: Plan, keywords: Vec<String>) -> (Self, async_channel::Receiver<Update>) {
        let (stop, stopped) = std::sync::mpsc::channel();
        let (audio, heard) = std::sync::mpsc::sync_channel(BUFFERED);
        let (updates, events) = async_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        capture::start(plan.microphone.clone(), audio, stopped, updates.clone(), cancel.clone());
        let canceled = cancel.clone();
        std::thread::spawn(move || {
            // The WebSocket library traces whole requests and messages, so this thread logs nothing:
            // neither the key nor the audio can reach a log.
            tracing::subscriber::with_default(tracing::subscriber::NoSubscriber::default(), || {
                let keywords = if plan.hints { keywords } else { vec![] };
                let end = match &plan.engine {
                    #[cfg(target_os = "macos")]
                    Engine::Apple => super::apple::run(&plan.language, &keywords, Quiet::new(plan.stop_after), &heard, &updates, &canceled),
                    #[cfg(not(target_os = "macos"))]
                    Engine::Apple => Err(Problem::Config("Apple dictation is only on macOS. Pick another provider in Settings, Voice.".into())),
                    Engine::Server(server) => server.key(crate::secret::get)
                        .and_then(|key| run(&plan, server, &keywords, key.as_deref(), &heard, &updates, &canceled)),
                };
                if !canceled.load(Ordering::Relaxed) {
                    let _ = updates.try_send(end.map_or_else(Update::Failed, |()| Update::Done));
                }
            });
        });
        (Self { stop: Some(stop), cancel }, events)
    }

    /// Closes the microphone now; the words still on their way arrive, then [`Update::Done`].
    pub fn stop(&mut self) { self.stop = None; }
}

impl Drop for Session {
    fn drop(&mut self) { self.cancel.store(true, Ordering::Relaxed); }
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

enum Refusal {
    /// The server answered the upgrade with this status.
    Status(u16),
    Problem(Problem),
}

fn connect(url: &Url, header: Option<(&'static str, String)>, key: Option<&str>) -> Result<(Socket, TcpStream), Refusal> {
    let network = |e: &dyn std::fmt::Display| Refusal::Problem(Problem::Network(safe(&e.to_string(), key)));
    // shortcut: connects directly, without HTTP_PROXY; tunnel through it when a user needs that.
    let addresses = url.socket_addrs(|| None).map_err(|e| network(&e))?;
    let mut failed = std::io::Error::from(ErrorKind::AddrNotAvailable);
    let tcp = addresses.iter().find_map(|a| TcpStream::connect_timeout(a, CONNECT).map_err(|e| failed = e).ok());
    let Some(tcp) = tcp else { return Err(network(&failed)) };
    tcp.set_read_timeout(Some(CONNECT)).and_then(|()| tcp.set_write_timeout(Some(CONNECT))).map_err(|e| network(&e))?;
    let control = tcp.try_clone().map_err(|e| network(&e))?;
    let mut request = url.as_str().into_client_request().map_err(|e| network(&e))?;
    if let Some((name, value)) = header {
        let mut value = HeaderValue::from_str(&value).map_err(|_| Refusal::Problem(Problem::BadKey))?;
        value.set_sensitive(true);
        request.headers_mut().insert(name, value);
    }
    match tungstenite::client_tls(request, tcp) {
        Ok((socket, _)) => Ok((socket, control)),
        Err(HandshakeError::Failure(tungstenite::Error::Http(response))) => Err(Refusal::Status(response.status().as_u16())),
        Err(HandshakeError::Failure(e)) => Err(network(&e)),
        Err(HandshakeError::Interrupted(_)) => Err(network(&"the server did not answer in time")),
    }
}

fn refused(status: u16) -> Problem {
    match status {
        401 | 403 => Problem::BadKey,
        429 => Problem::RateLimit,
        other => Problem::Provider(format!("HTTP {other}")),
    }
}

/// The whole exchange with the provider for the audio that arrives on `audio`.
fn run(plan: &Plan, server: &Server, keywords: &[String], key: Option<&str>, audio: &Receiver<Vec<u8>>, updates: &async_channel::Sender<Update>, cancel: &AtomicBool) -> Result<(), Problem> {
    let eleven = server.eleven;
    let (url, header) = if eleven {
        (elevenlabs::url(server.live.clone(), &server.model, &plan.language, keywords), key.map(|k| ("xi-api-key", k.to_owned())))
    } else {
        (server.live.clone(), key.map(|k| ("authorization", format!("Bearer {k}"))))
    };
    let (mut socket, control) = match connect(&url, header, key) {
        Ok(open) => open,
        // Not a key or load problem: a compatible server that only takes files.
        Err(Refusal::Status(status)) if server.file.is_some() && !matches!(status, 401 | 403 | 429) && (status < 500 || status == 501) => {
            return phrases(plan, server, key, audio, updates, cancel);
        }
        Err(Refusal::Status(status)) => return Err(refused(status)),
        Err(Refusal::Problem(problem)) => return Err(problem),
    };
    if cancel.load(Ordering::Relaxed) { return Ok(()); }
    let send = |socket: &mut Socket, message: Value| socket.send(Message::text(message.to_string())).map_err(|_| Problem::Dropped);
    if !eleven { send(&mut socket, openai::setup(&server.model, &plan.language, keywords, server.delay))?; }
    control.set_read_timeout(Some(TICK)).map_err(|_| Problem::Dropped)?;
    let (mut deadline, mut segment, mut started) = (None::<Instant>, 0, false);
    let (mut quiet, mut pauses) = (Quiet::new(plan.stop_after), Pauses::default());
    // Commits whose segment has not had its last word yet.
    let mut open = 0u32;
    let begin = |started: &mut bool| if !std::mem::replace(started, true) { let _ = updates.try_send(Update::Listening); };
    loop {
        if cancel.load(Ordering::Relaxed) { break; }
        if deadline.is_none() {
            let (mut pcm, mut ended) = (vec![], false);
            while pcm.len() < MESSAGE {
                match audio.try_recv() {
                    Ok(more) => pcm.extend(more),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => { ended = true; break; }
                }
            }
            if !pcm.is_empty() {
                if quiet.push(&pcm) { let _ = updates.try_send(Update::Quiet); }
                send(&mut socket, if eleven { elevenlabs::chunk(&pcm, false) } else { openai::append(&pcm) })?;
                // OpenAI writes a segment's final text only once it is committed.
                if !eleven && pauses.push(&pcm) && !ended {
                    send(&mut socket, openai::commit())?;
                    open += 1;
                }
            }
            if ended {
                send(&mut socket, if eleven { elevenlabs::chunk(&[], true) } else { openai::commit() })?;
                open += 1;
                deadline = Some(Instant::now() + LAST_WORDS);
            }
        }
        if deadline.is_some_and(|at| Instant::now() > at) { break; }
        let text = match socket.read() {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) => return Err(Problem::Dropped),
            Ok(_) => continue,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(_) => return Err(Problem::Dropped),
        };
        let Ok(event) = serde_json::from_str::<Value>(&text) else { continue };
        match if eleven { elevenlabs::parse(&event, &mut segment, key) } else { openai::parse(&event, key) } {
            Wire::Started => begin(&mut started),
            Wire::Words(id, words) => {
                // A server that never says it took the session is heard at the latest now.
                begin(&mut started);
                quiet.heard(&words);
                if matches!(words, Words::Final(_)) { open = open.saturating_sub(1); }
                let _ = updates.try_send(Update::Words(id, words));
            }
            Wire::Nothing => open = open.saturating_sub(1),
            Wire::Problem(problem) => return Err(problem),
            Wire::Ignore => {}
        }
        if deadline.is_some() && open == 0 { break; }
    }
    let _ = socket.close(None);
    let _ = socket.flush();
    Ok(())
}

/// Whether 100 ms of samples are loud enough for speech.
fn loud(window: &[u8]) -> bool {
    let power: f64 = window.chunks_exact(2).map(|s| f64::from(i16::from_le_bytes([s[0], s[1]])).powi(2)).sum();
    (power / (window.len() / 2).max(1) as f64).sqrt() >= LOUD
}

/// Cuts audio of any chunk size into measured windows.
#[derive(Default)]
struct Windows(Vec<u8>);

impl Windows {
    /// Whether each window that `more` completed was loud.
    fn push(&mut self, more: &[u8]) -> Vec<bool> {
        self.0.extend_from_slice(more);
        let whole = self.0.len() / WINDOW * WINDOW;
        self.0.drain(..whole).as_slice().chunks_exact(WINDOW).map(loud).collect()
    }
}

/// Notices that no new word came for `voice.stop_after`. Loudness would not do: music or a fan
/// is loud too.
pub(super) struct Quiet {
    /// Bytes of audio since the last new word.
    since: usize,
    /// Too many of them; 0 for never.
    limit: usize,
    last: String,
}

impl Quiet {
    pub(super) fn new(seconds: u32) -> Self { Self { since: 0, limit: seconds as usize * RATE as usize * 2, last: String::new() } }

    /// Words came. Engines repeat a guess while nobody speaks, so only new text counts.
    pub(super) fn heard(&mut self, words: &Words) {
        let (Words::Append(text) | Words::Replace(text) | Words::Final(text)) = words;
        if !text.is_empty() && *text != self.last { (self.since, self.last) = (0, text.clone()); }
    }

    /// Whether `more` reached the limit. True once per silence.
    pub(super) fn push(&mut self, more: &[u8]) -> bool {
        let before = self.since;
        self.since += more.len();
        self.limit > 0 && before < self.limit && self.since >= self.limit
    }
}

/// Notices the pause after speech, where a segment is committed.
#[derive(Default)]
struct Pauses {
    windows: Windows,
    speech: bool,
    quiet: usize,
}

impl Pauses {
    fn push(&mut self, more: &[u8]) -> bool {
        let mut pause = false;
        for loud in self.windows.push(more) {
            if loud { (self.speech, self.quiet) = (true, 0) } else { self.quiet += 1 }
            if self.speech && self.quiet == PAUSE { (self.speech, pause) = (false, true) }
        }
        pause
    }
}

/// Audio gathered until a pause.
#[derive(Default)]
struct Phrase {
    pcm: Vec<u8>,
    /// Bytes of `pcm` already measured.
    measured: usize,
    speech: bool,
    quiet: usize,
}

/// 100 ms of audio.
const WINDOW: usize = RATE as usize / 10 * 2;
/// A pause: this many quiet windows.
const PAUSE: usize = 7;
/// A phrase is cut here also without a pause.
const LONGEST: usize = WINDOW * 300;
// shortcut: a fixed loudness for speech (about -36 dB); measure the room's noise if users report
// words cut off or phrases that never end.
const LOUD: f64 = 500.;

impl Phrase {
    /// The phrases that `more` completed.
    fn push(&mut self, more: &[u8]) -> Vec<Vec<u8>> {
        self.pcm.extend_from_slice(more);
        let mut done = vec![];
        while self.pcm.len() >= self.measured + WINDOW {
            let window = &self.pcm[self.measured..self.measured + WINDOW];
            let loud = loud(window);
            self.measured += WINDOW;
            if loud { (self.speech, self.quiet) = (true, 0) } else { self.quiet += 1 }
            if self.speech && (self.quiet >= PAUSE || self.measured >= LONGEST) {
                let rest = self.pcm.split_off(self.measured);
                done.push(std::mem::replace(&mut self.pcm, rest));
                (self.measured, self.speech, self.quiet) = (0, false, 0);
            } else if !self.speech && self.measured > 3 * WINDOW {
                // Silence before speech is not sent, but its end is kept for the first sound.
                self.pcm.drain(..WINDOW);
                self.measured -= WINDOW;
            }
        }
        done
    }

    /// What was said since the last pause, if anything.
    fn rest(self) -> Option<Vec<u8>> { self.speech.then_some(self.pcm) }
}

/// The samples as a WAV file in memory.
fn wav(pcm: &[u8]) -> Vec<u8> {
    let len = pcm.len() as u32;
    let mut out = Vec::with_capacity(pcm.len() + 44);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(len + 36).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

fn phrases(plan: &Plan, server: &Server, key: Option<&str>, audio: &Receiver<Vec<u8>>, updates: &async_channel::Sender<Update>, cancel: &AtomicBool) -> Result<(), Problem> {
    let Some(url) = server.file.clone() else { return Ok(()) };
    let network = |e: reqwest::Error| Problem::Network(safe(&e.to_string(), key));
    let mut client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::none());
    // A plain request to this machine must not leave it through a proxy.
    if url.scheme() == "http" { client = client.no_proxy(); }
    let client = client.build().map_err(network)?;
    let mut sent = 0;
    let mut post = |pcm: Vec<u8>| -> Result<(), Problem> {
        let part = reqwest::blocking::multipart::Part::bytes(wav(&pcm)).file_name("audio.wav").mime_str("audio/wav").map_err(network)?;
        let mut form = reqwest::blocking::multipart::Form::new().text("model", server.file_model.clone()).part("file", part);
        if !plan.language.is_empty() { form = form.text("language", plan.language.clone()); }
        let mut request = client.post(url.clone()).multipart(form);
        if let Some(key) = key { request = request.bearer_auth(key); }
        let reply = request.send().map_err(network)?;
        if !reply.status().is_success() { return Err(refused(reply.status().as_u16())); }
        let reply: Value = serde_json::from_str(&reply.text().map_err(network)?).map_err(|_| Problem::Provider("its reply was not JSON".into()))?;
        sent += 1;
        let text = reply["text"].as_str().ok_or_else(|| Problem::Provider("its reply had no text".into()))?;
        let _ = updates.try_send(Update::Words(format!("phrase-{sent}"), Words::Final(text.to_owned())));
        Ok(())
    };
    let _ = updates.try_send(Update::Phrases);
    let (mut phrase, mut quiet) = (Phrase::default(), Quiet::new(plan.stop_after));
    // The sender goes when the microphone closes, on stop and on cancel.
    while let Ok(more) = audio.recv() {
        let done = phrase.push(&more);
        // Words come only after the pause here, so speech itself counts.
        if phrase.speech || !done.is_empty() { quiet.since = 0; }
        if quiet.push(&more) { let _ = updates.try_send(Update::Quiet); }
        for done in done {
            if cancel.load(Ordering::Relaxed) { return Ok(()); }
            post(done)?;
        }
    }
    match phrase.rest() {
        Some(last) if !cancel.load(Ordering::Relaxed) => post(last),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
