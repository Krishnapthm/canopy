# Browser choice in agent harnesses

Checked 2026-11-29 against Claude Code 2.1.332 and Codex CLI 0.172.0. This
records the browser and MCP surfaces documented by the installed CLIs so the
Canopy skill can tell agents which browser to use when they work in a Canopy
terminal.

## Claude Code

`claude --help` documents `--chrome` and `--no-chrome` to turn Claude in Chrome
on or off. The help output does not describe a general browser tool or enumerate
the Chrome integration's actions. `claude mcp --help` documents MCP management;
`claude mcp list --help` says `claude mcp list` lists configured servers and
health-checks approved servers unless disabled for the project.

## Codex CLI

`codex --help` documents MCP management and live web search, which makes the
Responses `web_search` tool available. It does not document a general browser
tool. `codex mcp --help` documents external MCP management, and
`codex mcp list --help` documents `codex mcp list` with optional `--json` output.

## Choice for Canopy

When an agent is running in Canopy, use a browser pane to show and check pages
on the shared canvas. Use `canopy pane read` for page text and `canopy pane shot`
for a screenshot. This lets the person see the same page and lets the agent
inspect the result. Use Chrome or DevTools MCP only when the person asks or when
the pane lacks the required capability, such as performance traces or heap
inspection.

No harness session or MCP server was started for this check. The help describes
how to list registered servers, but Claude's list command may health-check
approved servers, so registration listing was not run. The CLIs do not document
how to enumerate their model's complete browser-tool inventory from the shell;
tool availability beyond the help output remains unverified.
