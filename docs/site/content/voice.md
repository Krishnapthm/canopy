---
title: voice
description: Dictate messages and comments in Canopy, with Apple speech or your own provider.
---

Voice in Canopy is dictation: you speak, and your words appear as text while you talk. It works in the orchestrator chat (the AI chat beside the canvas) and in comment boxes. Nothing talks back.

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

1. **Capture.** Canopy records the microphone through [Core Audio](https://developer.apple.com/documentation/coreaudio) as 24 kHz mono, 16-bit PCM (raw sound samples).
2. **Bridge.** Canopy is written in Rust and this API is Swift only, so a small Swift library in the app passes the sound on. [`AVAudioConverter`](https://developer.apple.com/documentation/avfaudio/avaudioconverter) changes it to the format the model asks for.
3. **Recognition.** [`SpeechAnalyzer`](https://developer.apple.com/documentation/speech/speechanalyzer) runs a [`DictationTranscriber`](https://developer.apple.com/documentation/speech/dictationtranscriber), the module made for dictation. The names of your open panes, spaces and agents go in as [`contextualStrings`](https://developer.apple.com/documentation/speech/analysiscontext/contextualstrings), so they are spelled right.
4. **Live words.** [Volatile results](https://developer.apple.com/documentation/speech/dictationtranscriber/reportingoption/volatileresults) are guesses that Canopy replaces in place until the final text arrives.

macOS keeps one speech model per language. Canopy checks and downloads it through [`AssetInventory`](https://developer.apple.com/documentation/speech/assetinventory).

OpenAI and ElevenLabs get the same recording and names over an encrypted WebSocket while dictation is on. Canopy never saves the audio, and keys stay in your system keychain.

## config

**Settings**, **Voice** has the language, silence limit, sounds, hold to talk, and sending a chat message when dictation stops. The same options are under `[voice]` in the [config reference](config-reference).

## limits

- Dictated words may be misheard, so the orchestrator [asks first](actions-and-approvals#approvals) before anything destructive or a message to 3 or more agents.
- Dictation stops when you click away from the box.
- A server without live transcription returns words at each pause.
- Live dictation with a provider ignores HTTP proxy settings.
