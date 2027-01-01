---
title: dictating with your voice
description: Dictate messages and comments in canopy, with Apple speech or your own provider.
---

Voice in canopy is dictation. You speak, and your words appear as text in the orchestrator chat (the AI chat beside the canvas) or in a comment box. Audio goes only to the speech engine you use, only while the microphone is on, and canopy never saves or logs it.

## choose who turns speech into text

On macOS 26 or later the default is Apple's on-device speech recognition, which is free and needs no key. If your Mac does not have the speech model for your language yet, a message offers it. Click **Download**.

On an older macOS dictation is off until you pick a provider. To pick one, open **Settings**, then **Voice**.

- **OpenAI** and **ElevenLabs** need an API key and bill your account with them. An OpenAI key also adds its chat models to the [model menu](models).
- **Local server** takes any OpenAI compatible URL, on your Mac or elsewhere. Give its address and model, and a key if it asks for one. An address outside your Mac must start with `https`.

Keys are stored in your system keychain.

## where your audio goes

| Engine | Where the audio goes |
| --- | --- |
| Apple | Nowhere. macOS turns it into text on your Mac. |
| OpenAI | To OpenAI, over an encrypted WebSocket. |
| ElevenLabs | To ElevenLabs, over an encrypted WebSocket. |
| Local server | To the address you gave, which is another machine if the address is. |

With **Name hints** on (the default), the names of your open panes, spaces and installed agents go to the engine too, so it spells them right. With OpenAI or a local server, only models named `gpt-live...` or `gpt-transcribe...` get them, and a server without live transcription gets none. The text itself reaches the model you chat with only when you send it.

With Apple, canopy records the microphone through [Core Audio](https://developer.apple.com/documentation/coreaudio) as 24 kHz mono, 16-bit PCM (raw sound samples). The [Speech framework](https://developer.apple.com/documentation/speech) is Swift only, so a small Swift library in the app passes the sound to it, and [`AVAudioConverter`](https://developer.apple.com/documentation/avfaudio/avaudioconverter) changes it to the format the model asks for. [`SpeechAnalyzer`](https://developer.apple.com/documentation/speech/speechanalyzer) runs a [`DictationTranscriber`](https://developer.apple.com/documentation/speech/dictationtranscriber), with your names as [`contextualStrings`](https://developer.apple.com/documentation/speech/analysiscontext/contextualstrings). Its [volatile results](https://developer.apple.com/documentation/speech/dictationtranscriber/reportingoption/volatileresults) are guesses that canopy replaces in place until the final text arrives. macOS keeps one speech model per language, which canopy checks and downloads through [`AssetInventory`](https://developer.apple.com/documentation/speech/assetinventory).

## dictate a message or a comment

Click the microphone or press `Cmd+Shift+Space`, then say "start a Claude helper on the login test". The shortcut dictates into the comment box you are typing in, or else into the orchestrator chat. You can type while words arrive, and a word you edit stays yours. Right-click the microphone in the chat to pick another one. If the one you picked is not connected, canopy records with the system default and says so.

Dictated words may be misheard. So for a message with dictated words, the orchestrator [asks first](actions-and-approvals#when-it-asks-first) before anything destructive, any `/` or `!` text or a message to 3 or more agents.

## what stops dictation

A short sound plays when canopy starts listening and when it stops.

| You | What happens to the text |
| --- | --- |
| Press the microphone or the shortcut again | It stays in the box. |
| Say no new word for a minute (`voice.stop_after`) | It stays in the box. |
| Press `Esc` or click away from the box | It stays in the box. |
| Press `Enter` | The chat message is sent, or the comment saved. |

With `voice.send = "auto"`, stopping with the microphone, the shortcut or silence also sends a chat message. `Esc` and clicking away never do, and stopping never sends a comment. With `voice.key_mode = "hold"`, you dictate only while the shortcut is held.

If the connection drops or the provider refuses, a toast says why and the words already in the box stay. A server without live transcription returns words at each pause. Live dictation with a provider ignores HTTP proxy settings.

## config

**Settings**, **Voice** has all of these. In `config.toml` they are under `[voice]`.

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
