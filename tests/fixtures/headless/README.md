# Headless fixtures

Hand-built from the protocol schemas and the installed CLIs' help text and bundles
(see docs/canopy/harness-notes/headless.md). They are not recordings of paid sessions:
every line is shaped to the documented event, with made-up ids and text. Replace with real
recordings once a paid session is allowed.

- `claude-turn.jsonl`: `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages` stdout for one turn with a tool call.
- `claude-approval.jsonl`: a `can_use_tool` control request and its cancel.
- `claude-limit.jsonl`: a rate-limit warning, then a rejected turn.
- `codex-turn.jsonl`: `codex app-server` stdout for one turn (responses and notifications).
- `codex-approval.jsonl`: server requests for a command and a file change approval.
- `codex-models.json`: a `model/list` result.
