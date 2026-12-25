# Headless brains: Claude Code and Codex

What the chat pane (issue #168) relies on to drive the real CLIs without a
terminal. No paid session was run. Every fact names its source. "Help" is the
CLI's `--help` text, "bundle" is a string search of the installed binary, and
"schema" is the JSON Schema that `codex app-server generate-json-schema` wrote.
Anything marked **unverified** is shaped from the public SDK convention or the
schema and has to be checked with a recorded session before it is trusted.

Versions: Claude Code 2.1.353, Codex CLI 0.179.0 (`@openai/codex` from npm).
Fixtures built from this page: `tests/fixtures/headless/`.

## Claude Code 2.1.353

### One long-lived process (verified)

- `--print` with `--input-format stream-json` is "realtime streaming input"
  (help). It takes newline-delimited user messages on stdin and keeps the process
  alive between turns. Each message is one JSON line (bundle: "Each stream-json
  message must be a single newline-terminated JSON line"). Canopy therefore starts
  one process per active thread, not one per turn.
- `--output-format stream-json` needs `--verbose` (the issue's command line has
  it; unverified here, as running it is a paid call) and
  `--include-partial-messages` adds `stream_event` partial chunks (help).
- `--replay-user-messages` re-emits stdin messages on stdout for
  acknowledgment (help). Canopy does not need it: the chat pane already shows what
  the user typed.
- `--resume <session-id>` resumes a conversation (help). `--session-id <uuid>`
  fixes the id of a new one (help). `--no-session-persistence` would stop resume,
  so Canopy never passes it.
  A `--resume` of a session the CLI does not have says `No conversation found with
  session ID: <id>` (the string is in the installed 2.1 binary; whether stream-json
  puts it in a `result` line or only on stderr was not observed, so Canopy reads
  both). Canopy then forgets the thread's saved session.
- `--model <alias|full name>`; aliases named in help: `fable`, `opus`, `sonnet`.
- `--effort <level>`: `low`, `medium`, `high`, `xhigh`, `max` (help).
- `--fallback-model`, `--max-budget-usd` exist (help). Canopy does not use them.

### Input line shape (unverified, SDK convention)

```json
{"type":"user","message":{"role":"user","content":"text"}}
```

A second line sent while a turn runs is queued as the next turn. This is how
`Steer` is sent. Unverified: whether it is merged into the running turn or
queued behind it.

### Output events

| Line | Used for | Status |
|---|---|---|
| `{"type":"system","subtype":"init","session_id":...}` | `SessionStarted` | field names unverified; `session_id` appears in 95 places of the bundle |
| `{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":...}}}` | `TextDelta` | bundle has `content_block_delta`, `text_delta`, `input_json_delta`, `thinking_delta` |
| `{"type":"assistant","message":{"content":[{"type":"text"},{"type":"tool_use","id","name","input"}]}}` | `Text`, `ToolCall` | content block types unverified |
| `thinking_delta` in a `content_block_delta`; a `thinking` block in an `assistant` message | `ReasoningDelta`, `Reasoning` | whether the CLI sends thinking text in this mode is unverified; empty thinking is skipped |
| a `TodoWrite` `tool_use` | `Plan`, `ToolCall` | shape unverified |
| `assistant` with a `parent_tool_use_id` | `Progress` of that call | a sub-agent's messages; its text and results are not shown as the orchestrator's |
| `{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id","content","is_error"}]}}` | `ToolResult` | bundle has `tool_use_id`, `is_error` |
| `{"type":"result","subtype","is_error","session_id","total_cost_usd","usage":{...},"num_turns","duration_ms"}` | `TurnDone`, errors | bundle has `total_cost_usd`, `permission_denials`, `num_turns`, `duration_ms`; subtypes `error_max_turns`, `error_during_execution`, `error_max_budget_usd` |
| `{"type":"rate_limit_event","rate_limit_info":{"status","resetsAt","rateLimitType"}}` | `LimitHit` | bundle has `rate_limit_event`, `rate_limit_info`, `resetsAt`, `allowed_warning`, `five_hour`, `seven_day`; the exact field set is unverified |
| `{"type":"control_request","request_id","request":{"subtype":"can_use_tool",...}}` | `ApprovalRequest` | see below |

The parser reads only fields it needs and ignores the rest, so an added field does
not break it.

### Approvals: answered on the same stdio, no MCP tool (verified in the bundle)

`--permission-prompt-tool <tool>` is documented as "MCP tool to use for permission
prompts (only works with --print)" (bundle). `--permission-prompts <host|none>`
says who answers prompts with `--print`: "host" is "the SDK host or
--permission-prompt-tool"; "none" denies anything that would prompt (help).

The bundle also builds the argument `--permission-prompt-tool=stdio` and says
"An ask reaches the host as a can_use_tool control request". It rejects combining
a `canUseTool` callback with a `permissionPromptToolName`. So the host (Canopy)
answers over the same pipes, and no `canopy brain-approve` MCP server is needed.
This replaces the plan's MCP design. The reply shape is documented in the bundle
as `{behavior: 'allow', updatedInput?: object}` or `{behavior: 'deny', message: string}`.

Request (stdout, one line):

```json
{"type":"control_request","request_id":"req_1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"git push"},"tool_use_id":"toolu_09"}}
```

Answer (stdin, one line):

```json
{"type":"control_response","response":{"subtype":"success","request_id":"req_1","response":{"behavior":"allow","updatedInput":{"command":"git push"}}}}
```

A deny is `{"behavior":"deny","message":"The person declined."}`. The CLI can
withdraw a pending request with `{"type":"control_cancel_request","request_id"}`
(bundle has `control_cancel_request`); Canopy then removes the approval card.
**Unverified:** the `control_request` envelope field names beyond `subtype`,
`tool_name`, `input` and `tool_use_id`, and whether `permission_suggestions`
(present in the bundle) is what "always allow" should echo back as
`updatedPermissions`. Until recorded, "always" is kept by Canopy: it remembers the
tool name and detail for the session and answers the repeat itself.

### Questions (documented, not run)

`AskUserQuestion` arrives as a `can_use_tool` request with `input.questions[]` (`question`, `header`,
`options[].label` and `.description`, `multiSelect`). The answer is an allow whose `updatedInput` has the
same `questions` plus `answers`, keyed by the question's text, with several choices joined by `, `
([Agent SDK: user input](https://code.claude.com/docs/en/agent-sdk/user-input)).

### Interrupt (partly verified)

`{"type":"control_request","request_id":"..","request":{"subtype":"interrupt"}}`
on stdin ends the current turn without killing the process. The `interrupt`
subtype string is in the bundle. If the process does not answer, Canopy kills it
and the next turn resumes by session id.

### Model list (verified, Claude Code 2.1.356)

`{"type":"control_request","request_id":"..","request":{"subtype":"initialize"}}`
as the first line is answered within a second and without a turn. The
answer's `response.models` lists `value` (what `--model` takes), `resolvedModel`,
`displayName` (the family, "Opus"), `description` (starts with the full name:
"Opus 5.6 · For complex work ..") and `supportedEffortLevels`. The entry
`default` repeats another model. A `SessionStart` hook runs even for this
question; `--settings '{"disableAllHooks":true}'` prevents it. No session file
was written. A recorded answer: `tests/fixtures/headless/claude-models.json`.

### The effort in use (verified, Claude Code 2.1.357)

The model list names each model's `supportedEffortLevels` but no default. A
`{"subtype":"get_settings"}` control request after `initialize`, with no user
message and so no turn, answers `response.applied.model` and
`response.applied.effort`: the level that process runs at. It follows the
setting sources: with `--setting-sources ""` (`orchestrator.inherit = "none"`) or
`project,local` every model answered `medium`; with the user's settings loaded
one model answered `high`. So the chat's own process is asked once, as it
starts, which also covers the thread's folder, and the answer is only shown. A
model or effort change starts a new process, which is asked again. `set_model`
is never sent. Not verified: the reply of a CLI that does not know the request
(an error or no reply both leave the effort unknown).

The chat's notes beside efforts ("Recommended" on medium, "5× or more usage" on max) and
"Requires usage credits" on Fable are not from the CLI: its model list says none of it. They
come from the Claude app's own model menu as the maintainer showed it, and live in the `claude`
entry of `defaults/programs.json` (`effort_notes`, `model_notes`). Check them when the app or
the CLI changes.

### No edit tools

- `--disallowedTools` takes "comma or space-separated tool names to deny" with
  patterns such as `Bash(git *)` (help). Canopy passes `Edit Write NotebookEdit
  MultiEdit`.
- `--allowedTools` takes the same pattern syntax (help) and lets tools run without
  a prompt. Canopy allows `Read Grep Glob`, `Bash(canopy:*)`, `Bash(hc:*)` and a few read-only
  git and listing commands. Anything else that would run asks through
  `can_use_tool`, so the chat pane shows an approval.
- `Bash(...)` rules cannot stop `sed -i` through an approved shell command, so
  the approval card is the guard for any shell command outside the allow-list.
  The orchestrator's prompt tells it to delegate edits. **Limit:** this is
  restriction by tool name, not a sandbox.
- Hooks: `--bare` skips hooks and plugins (help), so Canopy never passes it.

## Codex CLI 0.179.0

Source: `codex app-server --help` and `codex app-server generate-json-schema`
(both from the installed 0.179.0). The command is marked "[experimental]".

### Transport (verified)

- `codex app-server` serves JSON-RPC over stdio by default (`--listen stdio://`).
  Messages are newline-delimited JSON. Requests have `id` and `method`; the
  schema has no `jsonrpc` member (schema: `JSONRPCRequest.json` requires only `id`
  and `method`), so Canopy omits it.
- First `initialize` with `clientInfo {name, version, title?}`, answered with
  `{userAgent, codexHome, platformFamily, platformOs}`, then the notification
  `initialized` (schema: `ClientNotification.json`).

### Client requests Canopy sends (schema)

| Method | Params used | Result used |
|---|---|---|
| `initialize` | `clientInfo` | |
| `thread/start` | `cwd`, `model`, `sandbox: "read-only"`, `approvalPolicy: "on-request"`, `developerInstructions` | `thread.id` |
| `thread/resume` | `threadId` (required), `cwd`, `model`, `sandbox`, `approvalPolicy` | `thread.id` |
| `turn/start` | `threadId`, `input: [{"type":"text","text":..}]`, `model`, `effort` | `turn.id` |
| `turn/steer` | `threadId`, `expectedTurnId`, `input` | |
| `turn/interrupt` | `threadId`, `turnId` | |
| `model/list` | `limit`, `cursor`, `includeHidden` | `data[]` with `id`, `model`, `displayName`, `hidden`, `isDefault`, `defaultReasoningEffort`, `supportedReasoningEfforts[].reasoningEffort` |

Sandbox values (schema `SandboxMode`): `read-only`, `workspace-write`,
`danger-full-access`. Approval policy (`AskForApproval`): `untrusted`,
`on-request`, `never`, or a granular object. `ReasoningEffort` is a free
non-empty string advertised per model, so the effort picker for Codex reads
`supportedReasoningEfforts` from `model/list`, not a fixed list.

### Server notifications Canopy reads (schema `ServerNotification.json`)

`thread/started`, `turn/started`, `item/agentMessage/delta` (`delta`, `itemId`),
`item/started` and `item/completed` (`item.type` among `agentMessage`,
`commandExecution`, `fileChange`, `mcpToolCall`, `webSearch`, ...),
`thread/tokenUsage/updated` (`tokenUsage.last`, `.total`, with `inputTokens`,
`outputTokens`, `cachedInputTokens`), `turn/completed` (`turn.status` is
`completed`, `interrupted`, `failed` or `inProgress`; `turn.error`), `error`
(`error.message`, `error.codexErrorInfo`, `willRetry`), `account/rateLimits/updated`
(`RateLimitSnapshot` with `primary` and `secondary` windows: `usedPercent`,
`resetsAt`, `windowDurationMins`). `codexErrorInfo` values that mean a limit:
`usageLimitExceeded`, `rateLimitExceeded` and the `*SpendLimitExceeded` family.

### Approvals: server requests (schema `ServerRequest.json`)

| Server request | Params | Answer |
|---|---|---|
| `item/commandExecution/requestApproval` | `command`, `cwd`, `reason`, `itemId` | `{"decision": "accept" \| "acceptForSession" \| "decline" \| "cancel"}` |
| `item/fileChange/requestApproval` | `reason`, `grantRoot`, `itemId` | same four decisions |
| `item/permissions/requestApproval` | `permissions`, `reason`, `cwd` | `{"permissions": {...}, "scope"}`; Canopy denies with an empty grant (unverified) |
| `item/tool/requestUserInput` | `questions[]` with `id`, `question`, `options[].label`, `isSecret` | `{"answers": {"<id>": {"answers": [...]}}}` (schema of 0.177.3). Canopy asks in the chat; the person's next message is the answer. A secret is not asked, because the chat saves what you type |
| `mcpServer/elicitation/request`, `item/tool/call` | | Canopy declines or cancels; unverified shapes |

The response goes back with the request's own `id`. `serverRequest/resolved`
tells the client a request no longer needs an answer. `acceptForSession` is
"Always"; `decline` lets the agent continue, `cancel` also interrupts the turn.

### `codex exec --json` is not used

It runs one prompt to the end and has no approval channel for the client (the
plan's reason). `codex app-server` has one.

## The orchestrator's two tools (Claude Code 2.1.357, codex-cli 0.177.3)

Checked with handshakes that send no user message.

- Claude: `--mcp-config '{"mcpServers":{"canopy":{"type":"sdk","name":"canopy"}}}'`
  makes the CLI send `control_request` `mcp_message` for `initialize`,
  `notifications/initialized` and `tools/list`, each answered with `mcp_response`.
  `initialize` with `hooks.PostToolUse` is accepted.
- `--tools AskUserQuestion` is accepted. `get_context_usage` then reports 1843
  tokens of system tools for it, and 0 with `--tools ""`. Canopy sets
  `ENABLE_TOOL_SEARCH=false` so the two MCP tools are not put behind a search tool.
  Not verified: `get_context_usage` reports them `isLoaded: false` with 0 tokens before
  a first turn, with or without that variable.
- Codex: `thread/start` with `experimentalApi`, `dynamicTools`, `environments: []`
  and `baseInstructions` is accepted. `-c mcp_servers={}` does **not** remove the
  user's MCP servers; a thread `config` of `mcp_servers.<name>.enabled = false`
  (names from `config/read`) does: their tool counts drop to 0.
- `thread/resume` has no `dynamicTools` (schema), so the orchestrator always starts a
  new Codex thread.
- Not verified (needs a paid run): `item/tool/call` round trips, whether
  `turn/interrupt` after the completed item costs no further model call, and whether
  `environments: []` leaves any built-in tool.

## Sign-in checks

The `auth` command of a `headless` entry. Verified with Claude Code 2.1.356 and codex-cli 0.180.0 on Linux,
with a throwaway `HOME`, `CLAUDE_CONFIG_DIR` and `CODEX_HOME`; neither command sends a model request.

- `claude auth status` prints JSON (`loggedIn`, `authMethod`, ...). Signed out: exit 1,
  `"loggedIn": false`, `"authMethod": "none"`. With `ANTHROPIC_API_KEY` set (a dummy value): exit 0,
  `"authMethod": "api_key"`, so the key is not checked against the server.
- `codex login status` prints `Not logged in` and exits 1 when signed out. After
  `codex login --with-api-key` (a dummy key) it prints `API key configured` and exits 0, again without
  checking the key. `OPENAI_API_KEY` or `CODEX_API_KEY` in the environment alone does not count: exit 1.

## Context window and one-shot turns (memory phase)

- Codex's `thread/tokenUsage/updated` carries `modelContextWindow` and `inputTokens` that already includes
  `cachedInputTokens` (fixture `codex-turn.jsonl`). Canopy subtracts the cached part from `input`.
- Memory jobs (tidy, thread summaries) run `brain::oneshot`: the same headless command with the read-only
  restrictions, a fresh session, no role and none of Canopy's hook env, one `SendUser`, every approval denied.

## Attached files (Claude Code 2.1.357, codex-cli 0.177.3)

The orchestrator runs without file tools (`--tools AskUserQuestion` for Claude; no shell and `environments: []`
for Codex), so a path in the text is all it would get. Canopy sends the contents instead (`src/brain/files.rs`).

Verified with the installed CLIs against a fake endpoint on localhost, in an isolated `HOME`, `CLAUDE_CONFIG_DIR`
and `CODEX_HOME`, with outbound network denied except to localhost. No model ran.

- Claude: a stream-json user line whose `content` is `image`, `document` (`application/pdf`, with `title`) and
  `text` blocks reaches `/v1/messages` with all three blocks in that order.
- Codex: `turn/start` input `{"type":"localImage","path"}` becomes an `input_image` data URL, scaled to 2048 px
  (3000x200 arrived as 2048x137), with the path in the text around it. `{"type":"image","url":"data:..."}` also
  arrives as `input_image`.
- Codex has no document or file input: `UserInput` in the generated schema is `text`, `image`, `localImage`,
  `audio`, `localAudio`, `skill` and `mention`. A PDF is refused before sending.
- `model/list` gives `inputModalities`; a model without `image` takes no pictures (schema).

Limits, from the documentation (not tested against the services):

- Claude API: JPEG, PNG, GIF and WebP; 10 MB base64 per image and 8000 px a side; a stricter side limit above
  20 images; PDFs up to 600 pages, 100 when the context window is under 1M tokens
  (platform.claude.com/docs/en/build-with-claude/vision and pdf-support).
- OpenAI chat completions: `file` parts take PDFs only, under 50 MB
  (developers.openai.com/api/docs/guides/file-inputs). Canopy sends them to `api.openai.com` only.

Canopy's own limits are below these: 2000 px and 3.75 MB per picture, 100 pages and 20 MB per PDF, 100 KB per
text file, 24 MB and 20 files per message.

**Unverified:** that a model reads what it is sent, that a real OpenAI-compatible server accepts these parts,
and how a model without vision behind such a server answers a picture.

## What is not verified

- Exact Claude `system/init`, `assistant`, `rate_limit_event` and `control_request`
  field names. The parser tolerates missing fields.
- Whether mid-turn user lines are merged or queued.
- `permission_suggestions` echo-back for "always allow".
- Codex permission-profile approval grants and user-input replies.
- Codex `thread/resume` when the rollout file moved.
- Live behaviour of `--permission-prompt-tool stdio` on 2.1.353.
- That Claude's `result` event carries `modelUsage.<model>.contextWindow` (read for compaction; missing
  means Canopy assumes 200,000 tokens).
- That each `assistant` line carries its own call's `message.usage`. Canopy reads the context size from
  the last one, because `result.usage` is the sum of every model call in the turn; without it the sum
  is used.

Re-record the fixtures from a paid session when the maintainer allows one.
