---
title: voice
description: Dictate into the orchestrator chat or a comment box with your own speech provider.
---

Canopy voice is dictation: you speak, and the words appear as text in the orchestrator chat (the AI chat beside the canvas) or a comment box. Nothing talks back.

## set up

Click the microphone button and fill in **Set up voice mode**:

- **Provider**: `openai`, `elevenlabs`, or `compatible` for another server that speaks OpenAI's API.
- **Base URL**: only for `compatible`. Plain `http` works for this Mac only.
- **Key**: kept in your system keychain, never in a file.

Telling the orchestrator "set up voice mode" opens the same form, and only you type the key. If you have an OpenAI [API brain](models) (the orchestrator running on your own API key) and pick no provider, voice uses that key.

## dictate

Click the microphone or press `Cmd+Shift+Space`, then say "start a Claude helper on the login test". Click again to stop. You can type while words arrive, and a word you edit stays yours.

- `Enter` sends the chat box as you see it, or saves the comment.
- `Esc` stops and keeps the text.
- `voice.send = "auto"` sends a chat message when you stop with the button or shortcut. Comments always wait.

`voice.model` and `voice.language` are in the [config reference](config-reference).

## how it works

While the button is on, Canopy streams your microphone to the speech provider you chose, over an encrypted connection unless the server is on your Mac. The provider sends back text, which Canopy writes into the box. The names of open panes, spaces and installed agents go along, so they are spelled right. Canopy never saves the audio.

## limits

- The orchestrator is more careful with dictated words, which may be misheard. It [asks first](actions-and-approvals#approvals) before anything destructive or a message to 3 or more agents.
- Dictation stops when you click away from the box.
- A `compatible` server without live transcription returns words at each pause.
- Live dictation ignores HTTP proxy settings.
- ElevenLabs may charge extra for the names Canopy sends.
