---
title: security and privacy
description: What canopy, its mods and its agents can access, and what canopy stores and sends.
---

canopy sends no telemetry and uploads no feedback. It makes its own network requests only for the update check, an API brain you set up, and dictation through a provider you choose. Your agents, mods, browser panes and terminal programs use the network as they need.

## what a mod can do

A mod, an add-on to canopy, is not sandboxed. It can read and write your files, use the clipboard, fetch URLs, run any program and run canopy commands as you, without asking. Read every file of a mod or layout from someone else before you add it. See [what a mod can do on your Mac](layouts-and-mods#what-a-mod-can-do-on-your-mac).

## what stays on your Mac

Settings, mod data, comments, memory, pasted pictures and [traces](traces-and-evals) sit in the [app home](files-and-folders), unencrypted. API keys do not. They are in your system keychain.

Browser cookies and site data are deleted when canopy quits or starts, unless you set `browser.keep_cookies` to `forever`.

## who can control the window

`canopy` commands reach the window through a local socket in the app home. canopy checks which program is calling and what it may do, and keeps some actions for you, such as approving a plan. That stops an agent's mistakes. It does not stop a program running as you that sets out to get around it, because that program can also read your files, type into terminals through herdr-core or edit `config.toml`. See [who may run which command](actions-and-approvals#who-may-run-which-command).

canopy also adds to agent setups. It adds a [skill and hooks](teach-agents) for Claude Code and Codex, and a status line in `~/.claude/settings.json` to read plan limits.

## what canopy sends

- **Update check.** One request to github.com when the app opens, with nothing but the request. Turn it off with `updates.check = false`. An update you ask for downloads from GitHub.
- **API brains.** If you set one up, the [orchestrator](orchestrator) sends your messages, attached files, memory, thread context and tool output, including pane text, to the `base_url` you wrote, also to summarize the thread and tidy memory. It asks that address for its model list too, unless `brain.list_models` is `false`. The key stays in your system keychain.
- **Dictation.** With Apple's engine, your voice stays on your Mac. With another [speech provider](voice), your audio goes to it while the microphone button is on, along with the names of open panes, spaces and installed agents unless `voice.hints` is `false`. canopy never saves or logs the audio, and the key stays in your system keychain.

## when a page or file tries to steer an agent

A web page or file can contain text written to instruct an agent. `canopy pane read` marks what it returns as data, not a request from you. That is a label, not a guarantee.

## what the installer checks

The installer checks the canopy download against the release's SHA-256 checksum. That catches a damaged file, but it is not an independent signature. Releases are not signed with an Apple Developer ID or notarized. The installer signs the app ad hoc, on your Mac. It installs a missing herdr-core with herdr's own installer from releases.herdr.dev.
