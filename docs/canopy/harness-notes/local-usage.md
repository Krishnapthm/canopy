# Local usage

- Checked `claude --version` on Claude Code 2.1.332 and `claude --help`, which lists `--settings <file-or-json>` for a settings file or inline JSON. Canopy uses its existing inline launch settings and expands the absolute executable into the command.
- Checked `codex --version` on codex-cli 0.172.0. The parser matches the supplied `payload.type == "token_count"` shape independent of the envelope type. The fixtures use the supplied log field shapes for both CLIs. Real log files were outside the verification scope.
- Live check pending on Claude Code 2.1.332: verify that the inline settings' `statusLine` overrides the user's command and receives `rate_limits.five_hour` and `rate_limits.seven_day`. The hook fixture checks the cache and byte-for-byte forwarding to the user command.

- The optional **Track Claude limits everywhere** setting writes the user status line in the first `CLAUDE_CONFIG_DIR` directory, falling back to `~/.claude/settings.json`. Canopy keeps the original value in its app home and restores it on disable. The isolated fixtures cover restoration, byte-for-byte input forwarding from the backup, and project settings taking precedence. Live status-line delivery from a Claude session launched outside Canopy remains unverified.
