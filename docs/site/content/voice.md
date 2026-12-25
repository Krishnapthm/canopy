---
title: voice
description: Dictate messages and comments in Canopy, with Apple speech or your own provider.
---

Voice in Canopy is dictation: you speak, and your words appear as text while you talk. It works in the orchestrator chat (the AI chat beside the canvas) and in comment boxes. Nothing talks back.

## set up

On macOS 26 or later there is nothing to set up. Canopy uses Apple's own speech recognition, which is free and needs no key. If your Mac does not have the speech model for your language yet, a message offers it: click **Download**.

To use another provider, open **Settings**, then **Voice**:

- **OpenAI** and **ElevenLabs** need an API key and charge for the time you speak. An OpenAI key also adds its chat models to the [model menu](models).
- **Local server** takes any OpenAI compatible URL, on your Mac or elsewhere. Give its address and model, and a key if it asks for one. An address outside your Mac must start with `https`.

## dictate

Click the microphone or press `Cmd+Shift+Space`, then say "start a Claude helper on the login test". Click again to stop. You can type while words arrive, and a word you edit stays yours.

- A rising sound means it is listening. A falling sound means it stopped.
- `Enter` sends the chat message, or saves the comment. `Esc` stops and keeps the text.
- After a minute without a new word, dictation stops by itself.
- Right-click the microphone in the chat to pick another one.

## how it works

A speech model turns sound into text, and only the text reaches your agent. Apple's model runs on your Mac, so your voice never leaves it. Any other provider receives your microphone while dictation is on.

The names of your open panes, spaces and agents go along, so they are spelled right. Canopy never saves the audio, and keys stay in your system keychain.

## config

**Settings**, **Voice** has the language, the silence limit, the sounds, holding the shortcut while you speak, and sending a chat message as soon as dictation stops. The same options are under `[voice]` in the [config reference](config-reference).

## limits

- Dictated words may be misheard, so the orchestrator [asks first](actions-and-approvals#approvals) before anything destructive or a message to 3 or more agents.
- Dictation stops when you click away from the box.
- A server without live transcription returns words at each pause.
- Live dictation with a provider ignores HTTP proxy settings.
