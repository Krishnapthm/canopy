# Plan hook support

Checked local CLI help on 2026-11-29: Claude Code 2.1.332 and Codex CLI 0.172.0.

Claude Code's help lists `--permission-mode plan`, `--settings` for hooks and
`--include-hook-events` for stream JSON output. It does not document a hook
event that supplies the plan file or plan text. Codex's help documents config
overrides and developer instructions, but no hook that receives a proposed
plan. The `<proposed_plan>` wrapper appears in a Codex output fixture, not as a
CLI hook contract.

Canopy therefore opens plans through the agent-facing skill and does not add a
vendor-specific hook or `programs.json` flag.
