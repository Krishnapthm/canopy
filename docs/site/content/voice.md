---
title: voice
description: Speak instead of typing in the orchestrator chat or a comment box.
---

Canopy voice is dictation: you speak, and the words appear as you say them in the orchestrator chat (the AI chat beside the canvas) or a comment box. Nothing talks back.

## set up

On macOS 26 or later, Apple's own speech recognition is ready to use. Click the microphone button. If your Mac does not have the speech model for your language yet, a message offers it: click **Download**. It is free, and your voice stays on your Mac.

To use another provider, open **Settings**, then **Voice**:

- **OpenAI** and **ElevenLabs** need an API key, which costs money by the minute. An OpenAI key also adds its chat models to the [model menu](models).
- **Local server** is your own server that speaks OpenAI's API. Give its address and model. Plain `http` works for this Mac only.

Keys are kept in your system keychain, never in a file.

## dictate

Click the microphone or press `Cmd+Shift+Space`, then say "start a Claude helper on the login test". Click again to stop. You can type while words arrive, and a word you edit stays yours.

- `Enter` sends the chat box as you see it, or saves the comment.
- `Esc` stops and keeps the text.
- A rising sound means it is listening, a falling one that it stopped, whatever stopped it.
- Right-click the microphone to pick which one to use.
- After a minute without a new word, the microphone turns itself off. Change the time in Settings.

## make it yours

Settings, **Voice** also has your language, holding the shortcut while you speak, sending the message when you stop, and hiding the button. The same options are under `[voice]` in the [config reference](config-reference).

## what is sent

With Apple, nothing leaves your Mac. With another provider, Canopy streams your microphone to it only while the button is on. The names of open panes, spaces and agents go along, so they are spelled right. Turn that off with **Name hints**. Canopy never saves the audio.

## limits

- The orchestrator is more careful with dictated words, which may be misheard. It [asks first](actions-and-approvals#approvals) before anything destructive or a message to 3 or more agents.
- Dictation stops when you click away from the box.
- A local server without live transcription returns words at each pause.
- Live dictation with a provider ignores HTTP proxy settings.
