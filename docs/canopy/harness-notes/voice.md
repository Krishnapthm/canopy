# Voice in the harnesses

Whether Canopy could dictate through an installed CLI and its login instead of its own engines.
It cannot, checked 2026-12-25 on macOS.

- **Claude Code 2.1.358**: the headless JSON mode has a `dictate` request, but a public build
  answers it only for the VS Code extension.
- **Codex 0.177.3**: `codex app-server` has realtime conversations. Over a WebSocket they need an
  API key, and a transcription-only session is refused with a ChatGPT login.

So dictation uses macOS's own speech recognition, or a speech provider with the user's key.
