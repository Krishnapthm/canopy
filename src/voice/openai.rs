//! OpenAI's live transcription protocol, which a compatible server speaks too: a WebSocket session
//! of type `transcription`, PCM16 as base64 and a manual commit at the end.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use super::{Problem, RATE, Wire, Words, safe};
use crate::settings::VoiceDelay;

/// The first message: the audio format, the model and what it should expect to hear.
pub fn setup(model: &str, language: &str, keywords: &[String], delay: VoiceDelay) -> Value {
    let mut transcription = json!({"model": model});
    // Keywords and `languages` belong to the newer models; the others take `language`.
    let newer = model.starts_with("gpt-live") || model.starts_with("gpt-transcribe");
    if model.starts_with("gpt-live") { transcription["delay"] = json!(delay); }
    if newer && !keywords.is_empty() { transcription["keywords"] = json!(keywords); }
    if !language.is_empty() {
        if newer { transcription["languages"] = json!([language]); } else { transcription["language"] = json!(language); }
    }
    json!({"type": "session.update", "session": {"type": "transcription", "audio": {"input": {
        "format": {"type": "audio/pcm", "rate": RATE}, "transcription": transcription, "turn_detection": null}}}})
}

pub fn append(pcm: &[u8]) -> Value { json!({"type": "input_audio_buffer.append", "audio": STANDARD.encode(pcm)}) }

pub fn commit() -> Value { json!({"type": "input_audio_buffer.commit"}) }

pub fn parse(event: &Value, key: Option<&str>) -> Wire {
    let text = |k: &str| event[k].as_str().unwrap_or_default().to_owned();
    let words = |w: Words| Wire::Words(text("item_id"), w);
    match event["type"].as_str().unwrap_or_default() {
        "conversation.item.input_audio_transcription.delta" => words(Words::Append(text("delta"))),
        "conversation.item.input_audio_transcription.completed" => words(Words::Final(text("transcript"))),
        // The second name is the one older servers of this protocol use.
        "session.updated" | "transcription_session.updated" => Wire::Started,
        "conversation.item.input_audio_transcription.failed" | "error" => {
            let error = &event["error"];
            let code = error["code"].as_str().or_else(|| error["type"].as_str()).unwrap_or_default();
            match code {
                "input_audio_buffer_commit_empty" => Wire::Nothing,
                "invalid_api_key" => Wire::Problem(Problem::BadKey),
                "rate_limit_exceeded" | "insufficient_quota" => Wire::Problem(Problem::RateLimit),
                _ => Wire::Problem(Problem::Provider(safe(error["message"].as_str().unwrap_or(code), key))),
            }
        }
        _ => Wire::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_from_the_docs_parse() {
        let delta = json!({"type": "conversation.item.input_audio_transcription.delta", "item_id": "item_003", "content_index": 0, "delta": "Hello,"});
        assert_eq!(parse(&delta, None), Wire::Words("item_003".into(), Words::Append("Hello,".into())));
        let done = json!({"type": "conversation.item.input_audio_transcription.completed", "item_id": "item_003", "content_index": 0, "transcript": "Hello, how are you?"});
        assert_eq!(parse(&done, None), Wire::Words("item_003".into(), Words::Final("Hello, how are you?".into())));
        assert_eq!(parse(&json!({"type": "session.updated"}), None), Wire::Started);
        let failed = json!({"type": "error", "error": {"message": "bad sk-1\nmodel", "code": "x"}});
        assert_eq!(parse(&failed, Some("sk-1")), Wire::Problem(Problem::Provider("bad [key] model".into())));
    }

    #[test]
    fn language_and_languages_are_never_both_sent() {
        for model in ["gpt-live-transcribe", "whisper-1"] {
            let t = setup(model, "en", &["Atlas".into()], VoiceDelay::Low)["session"]["audio"]["input"]["transcription"].clone();
            assert_eq!(t.get("language").is_some(), t.get("languages").is_none(), "{model}");
            assert_eq!(t.get("delay"), model.starts_with("gpt-live").then_some(&json!("low")), "{model}");
        }
    }
}
