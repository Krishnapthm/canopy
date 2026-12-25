//! One dictation from the microphone to words: its own thread connects while the microphone already
//! records into a bounded buffer, so the first word is not lost. Dropping [`Session`] closes the
//! microphone and the connection; [`Session::stop`] closes the microphone and waits a few seconds
//! for the last words.
//!
//! A compatible server without live transcription gets each phrase, cut at a pause, as a file.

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

use super::{Plan, Problem, RATE, Wire, Words, capture, elevenlabs, openai, safe};
use crate::settings::VoiceProvider;

/// Capture callbacks held while the connection opens: about a minute.
const BUFFERED: usize = 6_000;
/// The most audio in one message.
const MESSAGE: usize = 32_000;
const CONNECT: Duration = Duration::from_secs(10);
/// How long a stopped session waits for the last words.
const LAST_WORDS: Duration = Duration::from_secs(5);
/// How long a read waits before the next audio is sent. Only while a session runs.
const TICK: Duration = Duration::from_millis(20);

#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    /// The provider is connected.
    Listening,
    /// The server has no live transcription: words arrive at each pause.
    Phrases,
    Words(String, Words),
    MicSilent,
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
        capture::start(audio, stopped, updates.clone(), cancel.clone());
        let canceled = cancel.clone();
        std::thread::spawn(move || {
            // The WebSocket library traces whole requests and messages, so this thread logs nothing:
            // neither the key nor the audio can reach a log.
            tracing::subscriber::with_default(tracing::subscriber::NoSubscriber::default(), || {
                let end = plan.key(crate::secret::get)
                    .and_then(|key| run(&plan, &keywords, key.as_deref(), &heard, &updates, &canceled));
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
fn run(plan: &Plan, keywords: &[String], key: Option<&str>, audio: &Receiver<Vec<u8>>, updates: &async_channel::Sender<Update>, cancel: &AtomicBool) -> Result<(), Problem> {
    let eleven = plan.provider == VoiceProvider::Elevenlabs;
    let (url, header) = if eleven {
        (elevenlabs::url(plan.live.clone(), &plan.model, &plan.language, keywords), key.map(|k| ("xi-api-key", k.to_owned())))
    } else {
        (plan.live.clone(), key.map(|k| ("authorization", format!("Bearer {k}"))))
    };
    let (mut socket, control) = match connect(&url, header, key) {
        Ok(open) => open,
        // Not a key or load problem: a compatible server that only takes files.
        Err(Refusal::Status(status)) if plan.file.is_some() && !matches!(status, 401 | 403 | 429) && (status < 500 || status == 501) => {
            return phrases(plan, key, audio, updates, cancel);
        }
        Err(Refusal::Status(status)) => return Err(refused(status)),
        Err(Refusal::Problem(problem)) => return Err(problem),
    };
    if cancel.load(Ordering::Relaxed) { return Ok(()); }
    let send = |socket: &mut Socket, message: Value| socket.send(Message::text(message.to_string())).map_err(|_| Problem::Dropped);
    if !eleven { send(&mut socket, openai::setup(&plan.model, &plan.language, keywords))?; }
    let _ = updates.try_send(Update::Listening);
    control.set_read_timeout(Some(TICK)).map_err(|_| Problem::Dropped)?;
    let (mut deadline, mut item, mut segment) = (None::<Instant>, None::<String>, 0);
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
            if !pcm.is_empty() { send(&mut socket, if eleven { elevenlabs::chunk(&pcm, false) } else { openai::append(&pcm) })?; }
            if ended {
                send(&mut socket, if eleven { elevenlabs::chunk(&[], true) } else { openai::commit() })?;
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
            Wire::Words(id, words) => {
                // OpenAI names the committed item; ElevenLabs' next final answers the commit.
                let last = deadline.is_some() && matches!(words, Words::Final(_)) && (eleven || item.as_ref() == Some(&id));
                let _ = updates.try_send(Update::Words(id, words));
                if last { break; }
            }
            Wire::Committed(id) => if deadline.is_some() { item = Some(id) },
            Wire::Nothing => if deadline.is_some() { break },
            Wire::Problem(problem) => return Err(problem),
            Wire::Ignore => {}
        }
    }
    let _ = socket.close(None);
    let _ = socket.flush();
    Ok(())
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
            let power: f64 = window.chunks_exact(2).map(|s| f64::from(i16::from_le_bytes([s[0], s[1]])).powi(2)).sum();
            self.measured += WINDOW;
            if (power / (WINDOW / 2) as f64).sqrt() >= LOUD { (self.speech, self.quiet) = (true, 0) } else { self.quiet += 1 }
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

fn phrases(plan: &Plan, key: Option<&str>, audio: &Receiver<Vec<u8>>, updates: &async_channel::Sender<Update>, cancel: &AtomicBool) -> Result<(), Problem> {
    let Some(url) = plan.file.clone() else { return Ok(()) };
    let network = |e: reqwest::Error| Problem::Network(safe(&e.to_string(), key));
    let mut client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::none());
    // A plain request to this machine must not leave it through a proxy.
    if url.scheme() == "http" { client = client.no_proxy(); }
    let client = client.build().map_err(network)?;
    let mut sent = 0;
    let mut post = |pcm: Vec<u8>| -> Result<(), Problem> {
        let part = reqwest::blocking::multipart::Part::bytes(wav(&pcm)).file_name("audio.wav").mime_str("audio/wav").map_err(network)?;
        let mut form = reqwest::blocking::multipart::Form::new().text("model", plan.file_model.clone()).part("file", part);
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
    let mut phrase = Phrase::default();
    // The sender goes when the microphone closes, on stop and on cancel.
    while let Ok(more) = audio.recv() {
        for done in phrase.push(&more) {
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
