//! ElevenLabs' live transcription: `input_audio_chunk` messages out, replaceable
//! `partial_transcript` and then `committed_transcript` back.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use reqwest::Url;
use serde_json::{Value, json};

use super::{Problem, RATE, Wire, Words, safe};

/// The session is set up in the address.
pub fn url(mut url: Url, model: &str, language: &str, keywords: &[String]) -> Url {
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("model_id", model).append_pair("audio_format", &format!("pcm_{RATE}")).append_pair("commit_strategy", "manual");
        if !language.is_empty() { query.append_pair("language_code", language); }
        for word in keywords { query.append_pair("keyterms", word); }
    }
    url
}

pub fn chunk(pcm: &[u8], commit: bool) -> Value {
    json!({"message_type": "input_audio_chunk", "audio_base_64": STANDARD.encode(pcm), "commit": commit, "sample_rate": RATE})
}

/// Segments have no id of their own here: `segment` counts the committed ones.
pub fn parse(event: &Value, segment: &mut u32, key: Option<&str>) -> Wire {
    let text = || event["text"].as_str().unwrap_or_default().to_owned();
    match event["message_type"].as_str().unwrap_or_default() {
        "session_started" => Wire::Started,
        "partial_transcript" => Wire::Words(segment.to_string(), Words::Replace(text())),
        "committed_transcript" => {
            let wire = Wire::Words(segment.to_string(), Words::Final(text()));
            *segment += 1;
            wire
        }
        "auth_error" => Wire::Problem(Problem::BadKey),
        "quota_exceeded" | "rate_limited" | "commit_throttled" | "queue_overflow" | "resource_exhausted" => Wire::Problem(Problem::RateLimit),
        "insufficient_audio_activity" => Wire::Nothing,
        "error" | "unaccepted_terms" | "session_time_limit_exceeded" | "input_error" | "invalid_request" | "chunk_size_exceeded" | "transcriber_error" => {
            Wire::Problem(Problem::Provider(safe(event["error"].as_str().unwrap_or_default(), key)))
        }
        _ => Wire::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partials_replace_until_committed() {
        let mut segment = 0;
        let mut read = |v: Value| parse(&v, &mut segment, None);
        assert_eq!(read(json!({"message_type": "session_started", "session_id": "s", "config": {}})), Wire::Started);
        assert_eq!(read(json!({"message_type": "partial_transcript", "text": "hel"})), Wire::Words("0".into(), Words::Replace("hel".into())));
        assert_eq!(read(json!({"message_type": "committed_transcript", "text": "Hello."})), Wire::Words("0".into(), Words::Final("Hello.".into())));
        assert_eq!(read(json!({"message_type": "partial_transcript", "text": "and"})), Wire::Words("1".into(), Words::Replace("and".into())));
        assert_eq!(read(json!({"message_type": "auth_error", "error": "nope"})), Wire::Problem(Problem::BadKey));
        assert_eq!(read(json!({"message_type": "quota_exceeded", "error": "q"})), Wire::Problem(Problem::RateLimit));
    }

    #[test]
    fn the_address_carries_the_session() {
        let url = url(Url::parse("wss://api.elevenlabs.io/v1/speech-to-text/realtime").unwrap(), "scribe_v2_realtime", "en", &["Atlas docs".into()]);
        assert_eq!(url.query(), Some("model_id=scribe_v2_realtime&audio_format=pcm_24000&commit_strategy=manual&language_code=en&keyterms=Atlas+docs"));
        assert_eq!(chunk(&[], true)["commit"], true);
    }
}
