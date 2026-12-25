//! The session against a fake provider on this machine. No microphone and no real provider.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::sync_channel;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;

use super::*;
use crate::brain::profile::Profiles;
use crate::settings::{Person, VoiceProvider};

const KEY: &str = "sk-test-secret";

fn plan(port: u16) -> Plan {
    let person = Person { voice_provider: Some(VoiceProvider::Local), voice_base_url: format!("http://127.0.0.1:{port}/v1"), ..Person::default() };
    Plan::new(&person, &Profiles::default(), false).unwrap()
}

fn listen() -> (TcpListener, u16) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

/// The upgrade, checking the key on the way.
#[allow(clippy::result_large_err)]
fn accept(stream: TcpStream) -> WebSocket<TcpStream> {
    tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
        assert_eq!(request.headers()["authorization"], format!("Bearer {KEY}"));
        assert_eq!(request.uri().path(), "/v1/realtime");
        Ok(response)
    }).unwrap()
}

fn message(socket: &mut WebSocket<TcpStream>) -> Value { serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap() }

/// Runs a session over `pcm`, recorded and stopped before the server has answered.
fn session(port: u16, pcm: Vec<Vec<u8>>) -> (Result<(), Problem>, Vec<Update>) {
    let (audio, heard) = sync_channel(BUFFERED);
    for chunk in pcm { audio.send(chunk).unwrap(); }
    drop(audio);
    let (updates, events) = async_channel::unbounded();
    let plan = plan(port);
    let Engine::Server(server) = &plan.engine else { panic!("not a server") };
    let end = run(&plan, server, &[], Some(KEY), &heard, &updates, &AtomicBool::new(false));
    drop(updates);
    (end, std::iter::from_fn(|| events.try_recv().ok()).collect())
}

#[test]
fn audio_recorded_before_the_connection_is_all_sent() {
    let (listener, port) = listen();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let mut socket = accept(stream);
        assert_eq!(message(&mut socket)["type"], "session.update");
        let mut pcm = vec![];
        loop {
            let m = message(&mut socket);
            if m["type"] == "input_audio_buffer.commit" { break; }
            pcm.extend(STANDARD.decode(m["audio"].as_str().unwrap()).unwrap());
        }
        for event in [
            json!({"type": "input_audio_buffer.committed", "item_id": "i"}),
            json!({"type": "conversation.item.input_audio_transcription.delta", "item_id": "i", "delta": "first"}),
            json!({"type": "conversation.item.input_audio_transcription.completed", "item_id": "i", "transcript": "first words"}),
        ] { socket.send(Message::text(event.to_string())).unwrap(); }
        pcm
    });
    let chunks: Vec<Vec<u8>> = (0..40u8).map(|i| vec![i; 2_000]).collect();
    let (end, updates) = session(port, chunks.clone());
    assert_eq!(end, Ok(()));
    assert_eq!(server.join().unwrap(), chunks.concat());
    assert_eq!(updates, [Update::Listening, Update::Words("i".into(), Words::Append("first".into())), Update::Words("i".into(), Words::Final("first words".into()))]);
}

/// `gpt-live-transcribe` as its guide describes it: words while the user speaks, and each
/// segment's final text once that segment is committed.
#[test]
fn words_come_live_and_every_pause_is_committed() {
    let (listener, port) = listen();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut socket = accept(stream);
        let setup = message(&mut socket);
        assert_eq!(setup["session"]["audio"]["input"]["transcription"]["delay"], "low");
        let tell = |socket: &mut WebSocket<TcpStream>, event: Value| socket.send(Message::text(event.to_string())).unwrap();
        tell(&mut socket, json!({"type": "session.updated"}));
        let mut commits = 0;
        while commits < 3 {
            match message(&mut socket)["type"].as_str().unwrap() {
                "input_audio_buffer.commit" => commits += 1,
                "input_audio_buffer.append" => continue,
                other => panic!("{other}"),
            }
            let item = format!("i{commits}");
            if commits == 3 {
                // Nothing was said after the last pause, and the finals come late and out of order.
                tell(&mut socket, json!({"type": "error", "error": {"code": "input_audio_buffer_commit_empty", "message": "empty"}}));
                for (item, text) in [("i2", "two"), ("i1", "one")] {
                    tell(&mut socket, json!({"type": "conversation.item.input_audio_transcription.completed", "item_id": item, "transcript": text}));
                }
            } else {
                tell(&mut socket, json!({"type": "conversation.item.input_audio_transcription.delta", "item_id": item, "delta": "o"}));
            }
        }
        let _ = socket.read();
    });
    let loud: Vec<u8> = std::iter::repeat_n(10_000i16.to_le_bytes(), WINDOW / 2).flatten().collect();
    let phrase = [loud, vec![0; WINDOW * PAUSE]].concat();
    let (end, updates) = session(port, vec![phrase.clone(), phrase]);
    server.join().unwrap();
    assert_eq!(end, Ok(()));
    assert_eq!(updates[0], Update::Listening, "only once the provider took the session");
    let finals: Vec<_> = updates.iter().filter(|u| matches!(u, Update::Words(_, Words::Final(_)))).collect();
    assert_eq!(finals.len(), 2, "stopping waits for every segment: {updates:?}");
}

#[test]
fn silence_is_the_time_without_a_new_word_however_loud_the_room_is() {
    let second: Vec<u8> = std::iter::repeat_n(9_000i16.to_le_bytes(), RATE as usize).flatten().collect();
    let mut quiet = Quiet::new(5);
    let seconds = |quiet: &mut Quiet, n: usize| (0..n).filter(|_| quiet.push(&second)).count();
    assert_eq!(seconds(&mut quiet, 4), 0);
    quiet.heard(&Words::Replace("start".into()));
    assert_eq!(seconds(&mut quiet, 4), 0, "a new word starts the count again");
    quiet.heard(&Words::Replace("start".into()));
    assert_eq!(seconds(&mut quiet, 10), 1, "a repeated guess does not, and it is told once");
    assert_eq!(seconds(&mut Quiet::new(0), 100), 0, "0 never stops");
}

#[test]
fn a_dropped_connection_is_told() {
    let (listener, port) = listen();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        message(&mut accept(stream));
    });
    let (end, _) = session(port, vec![vec![0; 100]]);
    server.join().unwrap();
    assert_eq!(end, Err(Problem::Dropped));
}

#[test]
fn a_refused_key_is_told_without_the_key() {
    let (listener, port) = listen();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        #[allow(clippy::result_large_err)]
        let refuse = |_: &Request, _: Response| {
            let mut response = ErrorResponse::new(None);
            *response.status_mut() = StatusCode::UNAUTHORIZED;
            Err(response)
        };
        assert!(tungstenite::accept_hdr(stream, refuse).is_err());
    });
    let (end, _) = session(port, vec![]);
    server.join().unwrap();
    assert_eq!(end, Err(Problem::BadKey));
    assert!(!format!("{:?}", end.unwrap_err().toast()).contains(KEY));
}

/// One HTTP request, headers and body, answered with `status` and `body`.
fn http(listener: &TcpListener, status: &str, body: &str) -> Vec<u8> {
    let (mut stream, _) = listener.accept().unwrap();
    let (mut request, mut buffer) = (vec![], [0; 4096]);
    loop {
        let n = stream.read(&mut buffer).unwrap();
        request.extend_from_slice(&buffer[..n]);
        let Some(head) = request.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let length = String::from_utf8_lossy(&request[..head]).lines()
            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())).unwrap_or(0);
        if request.len() >= head + 4 + length || n == 0 { break; }
    }
    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    request
}

#[test]
fn a_server_without_live_transcription_gets_the_phrases_as_files() {
    let (listener, port) = listen();
    let server = std::thread::spawn(move || {
        http(&listener, "404 Not Found", "");
        http(&listener, "200 OK", r#"{"text": "hello"}"#)
    });
    let loud: Vec<u8> = std::iter::repeat_n(10_000i16.to_le_bytes(), WINDOW).flatten().collect();
    let (end, updates) = session(port, vec![loud]);
    let request = server.join().unwrap();
    assert_eq!(end, Ok(()));
    assert_eq!(updates, [Update::Phrases, Update::Words("phrase-1".into(), Words::Final("hello".into()))]);
    let has = |needle: &str| request.windows(needle.len()).any(|w| w == needle.as_bytes());
    assert!(has("POST /v1/audio/transcriptions") && has(&format!("Bearer {KEY}")) && has("gpt-transcribe") && has("RIFF"));
}

#[test]
fn a_phrase_ends_at_a_pause_and_silence_is_not_sent() {
    let loud: Vec<u8> = std::iter::repeat_n(8_000i16.to_le_bytes(), WINDOW / 2).flatten().collect();
    let quiet = vec![0; WINDOW];
    let mut phrase = Phrase::default();
    for _ in 0..50 { assert!(phrase.push(&quiet).is_empty()); }
    assert!(phrase.push(&loud).is_empty());
    let done: Vec<_> = (0..PAUSE).flat_map(|_| phrase.push(&quiet)).collect();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].len(), (3 + 1 + PAUSE) * WINDOW, "a little of the silence before, the speech and the pause");
    assert_eq!(phrase.rest(), None);
}
