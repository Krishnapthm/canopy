---
title: voice
description: Dictate into the orchestrator chat or a comment box with your own speech provider.
---

Dictate into the orchestrator chat or a comment box. Speech becomes text in the box, and nothing talks back.

## set up

Click the microphone button and fill in **Set up voice mode**:

- **Provider**: `openai`, `elevenlabs`, or `compatible` for another server that speaks OpenAI's API.
- **Base URL**: only for `compatible`. Plain `http` works for this machine only.
- **Key**: kept in your system keychain, never in a file.

You can also tell the orchestrator "set up voice mode": it opens this form, and only you type the key.

An OpenAI [API brain](models) with a saved key already works, with nothing to fill in.

## dictate

Click the microphone, or press `Cmd+Shift+Space`, and speak. You can type while words arrive: a word you edit stays yours.

- `Enter` sends the box as you see it and stops. In a comment, it saves the comment.
- `Esc` stops and keeps the text.
- Set `voice.send = "auto"` to send the chat message when you stop.

A dictated message is treated with more care: the orchestrator asks before [actions](actions-and-approvals) that a typed request would allow.

## settings

`voice.provider`, `voice.model`, `voice.base_url`, `voice.language` and `voice.send` are in the [config reference](config-reference). A compatible server without live transcription gets each phrase at a pause instead, and the button's tooltip says so.

## what is sent

Audio goes only to the provider you set up, only while the microphone is on, and is never saved. The names of your open panes, spaces and agents go with it, so they are spelled right. ElevenLabs lists a 20% surcharge for sending such names.
