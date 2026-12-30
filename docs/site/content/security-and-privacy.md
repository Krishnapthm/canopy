---
title: security and privacy
description: What canopy can access, stores and sends.
---

canopy sends no telemetry and uploads no feedback. Your agents, mods and programs can still use the network.

## mods

A mod can read files, fetch URLs and run programs as you, without asking. Treat it like a shell script: read it first, including any mod a layout loads.

## local data

Settings, mod data, comments, memory and [traces](traces-and-evals) sit in the [app home](files-and-folders), unencrypted.

Browser cookies and site data are deleted when canopy quits, unless you set `browser.keep_cookies` to `forever`.

A local control socket in the app home lets agents drive the window. canopy checks which program is calling and [what it may do](actions-and-approvals#permissions). That stops an agent's mistakes. It does not stop a program running as you that sets out to get around it: that program can also read your files, type into terminals through herdr-core or edit `config.toml`.

## network

- **Update check.** One request to github.com when the app opens, with nothing but the request. Turn it off with `updates.check = false`.
- **API brains.** If you set one up, the orchestrator sends your messages, attached files, memory, thread context and tool output, including pane text, to the `base_url` you wrote. It also asks that address for its model list, unless `brain.list_models` is `false`. The key stays in your system keychain.
- **Dictation.** With Apple, your voice stays on your Mac. With another [speech provider](voice), your audio and the names of open panes, spaces and installed agents go to it while the microphone button is on. canopy never saves the audio, and the key stays in your system keychain.

## pane content

A web page or file can contain text written to steer an agent. `canopy pane read` marks what it returns as data, not a request from you. That is a label, not a guarantee.

A click in a dialog runs as you, so agents cannot open canopy's own dialogs with a command of their choosing.

## installer

The installer checks each download against the release's SHA-256 checksum. That catches a damaged file, but it is not an independent signature. Builds without a Developer ID are ad hoc signed.
