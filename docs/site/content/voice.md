---
title: voice
description: Dictate messages and comments in canopy, with Apple speech or your own provider.
---

Voice in canopy is dictation: you speak, and your words appear as text while you talk. It works in the orchestrator chat (the AI chat beside the canvas) and in comment boxes. Nothing talks back.

## set up

Apple's on-device speech recognition is the default. It works only on macOS 26 or later, is free and needs no key. If your Mac does not have the speech model for your language yet, a message offers it: click **Download**.

On an older macOS, or to use another provider, open **Settings**, then **Voice**:

- **OpenAI** and **ElevenLabs** need an API key and charge for the time you speak. An OpenAI key also adds its chat models to the [model menu](models).
- **Local server** takes any OpenAI compatible URL, on your Mac or elsewhere. Give its address and model, and a key if it asks for one. An address outside your Mac must start with `https`.

## dictate

Click the microphone or press `Cmd+Shift+Space`, then say "start a Claude helper on the login test". Click again to stop. You can type while words arrive, and a word you edit stays yours.

- A rising sound means it is listening. A falling sound means it stopped.
- `Enter` sends the chat message, or saves the comment. `Esc` stops and keeps the text.
- After a minute without a new word, dictation stops by itself.
- Right-click the microphone in the chat to pick another one.

## how it works

A speech model turns sound into text, and only the text reaches your agent. With Apple, this happens on your Mac, through its [Speech framework](https://developer.apple.com/documentation/speech):

1. **Capture.** canopy records the microphone through [Core Audio](https://developer.apple.com/documentation/coreaudio) as 24 kHz mono, 16-bit PCM (raw sound samples).
2. **Bridge.** canopy is written in Rust and this API is Swift only, so a small Swift library in the app passes the sound on. [`AVAudioConverter`](https://developer.apple.com/documentation/avfaudio/avaudioconverter) changes it to the format the model asks for.
3. **Recognition.** [`SpeechAnalyzer`](https://developer.apple.com/documentation/speech/speechanalyzer) runs a [`DictationTranscriber`](https://developer.apple.com/documentation/speech/dictationtranscriber), the module made for dictation. The names of your open panes, spaces and agents go in as [`contextualStrings`](https://developer.apple.com/documentation/speech/analysiscontext/contextualstrings), so they are spelled right.
4. **Live words.** [Volatile results](https://developer.apple.com/documentation/speech/dictationtranscriber/reportingoption/volatileresults) are guesses that canopy replaces in place until the final text arrives.

macOS keeps one speech model per language. canopy checks and downloads it through [`AssetInventory`](https://developer.apple.com/documentation/speech/assetinventory).

OpenAI and ElevenLabs get the same recording and names over an encrypted WebSocket while dictation is on. canopy never saves the audio, and keys stay in your system keychain.

## limits

- Dictated words may be misheard, so the orchestrator [asks first](actions-and-approvals#approvals) before anything destructive or a message to 3 or more agents.
- Dictation stops when you click away from the box.
- A server without live transcription returns words at each pause.
- Live dictation with a provider ignores HTTP proxy settings.

## config

**Settings**, **Voice** has all of these. In `config.toml` they are under `[voice]`:

<!-- settings: voice -->

| Key | Default | What it does |
| --- | --- | --- |
| `provider` | unset | Who turns your speech into text: apple (on this Mac, macOS 26 or later, no key), openai, elevenlabs or local (any OpenAI compatible API at base_url). Unset: apple where it is supported, else dictation is off until you pick one in Settings, Voice. A key is in the system keychain, never here. |
| `model` | `""` | Speech to text model for openai, elevenlabs or local. Empty uses the provider's live model (gpt-live-transcribe, scribe_v3_live). |
| `base_url` | `""` | Address of any OpenAI compatible speech API, on this Mac or elsewhere, for provider = "local" only, such as http://localhost:8000/v1. Plain http works only for this machine. |
| `language` | `""` | Language you speak, as a code such as en or hi. Empty: apple uses the system language, the others detect it. |
| `microphone` | `""` | Id of the microphone to use, as Settings, Voice writes it. Empty follows the system's default input. |
| `delay` | `"low"` | How long OpenAI's live model listens before it writes a word: minimal, low, medium, high or xhigh. Lower shows words sooner, higher gets more of them right. Other providers ignore it. |
| `hints` | `true` | Give the speech model the names of open panes, spaces and agents, so they are spelled right. ElevenLabs charges extra for it. |
| `stop_after` | `60` | Seconds without a new word after which the microphone turns itself off (5..3600), the same as pressing stop. 0 never does. |
| `key_mode` | `"toggle"` | What the dictation shortcut does: toggle (press to start, press to stop) or hold (dictate while it is held). |
| `send` | `"review"` | What happens to a dictated message when you stop: review (it stays in the box until you send it) or auto (it is sent). Comments always wait for you. |
| `sounds` | `true` | Play a short sound when dictation starts listening and when it stops, whatever stopped it. |
| `button` | `true` | Show the microphone button. The shortcut works either way. |

<!-- /settings -->
