# Brains

A brain is the agent CLI that thinks for the orchestrator, the chat in Canopy
that starts helpers and watches them. You pick it in `config.toml`, and you
can switch it at any time. Canopy runs the real `claude` or `codex` you
already use, in its headless JSON mode, so your own login and your plan
apply and Canopy's hooks still run. Canopy never sees or stores a credential
of those CLIs. A brain can also be a model endpoint you configure, see [API brains](#api-brains).

## Pick a brain

You can also pick in the chat pane's header: the brain, model and effort pickers show only brains whose agent is installed. A pick applies from the next turn. A profile that names an agent without a `headless` entry in `programs.json` is reported with a warning toast as soon as `config.toml` or `programs.json` loads, not only when it first runs.

```toml
[brain]
active = "claude"
fallback = ["codex"]
switch = "ask"
```

`active` is the brain a chat starts with. `fallback` lists the brains to
offer, in order, when the active one fails or reaches its usage limit.
`switch` says what Canopy does then: `ask` shows a toast with the fallback,
`auto` switches to the first fallback and tells you, `off` only reports the
problem. A change applies on the next turn, with no restart.

Only agents that can run headless are brains: `claude` and `codex`. Each
shows its own models and effort names, taken from the CLI itself where it
can list them (Codex) and from `programs.json` where it cannot (Claude).

## Profiles

A name without a table runs that agent with its defaults. To pin a model or
effort, or to keep two setups of one agent, add a `[brains.<name>]` table:

```toml
[brain]
active = "fast"

[brains.fast]
program = "claude"
model = "sonnet"
effort = "low"
```

`program` defaults to the profile's name, and an empty `model` or `effort`
means the CLI's own default. A mistake, such as a misspelled key, is an
error toast that names the profile, and Canopy keeps your last good
settings. Every key is in the [Config Reference](Config-Reference#brain-profiles).

## API brains

A brain does not have to be an agent CLI. A profile with `kind = "api"` points
Canopy at a model over HTTP, and Canopy runs its own loop on it: it sends your
message, runs the tools the model asks for, sends the results back and repeats
until the model answers. It is for a model you run yourself, or for a provider
you pay by API key instead of through a CLI plan.

An `api` profile has two keys, `base_url` and `model`. The same `base_url`
field takes a cloud URL or one on this machine, so a local model works exactly
like a hosted one:

```toml
# Anthropic
[brains.sonnet-api]
kind = "api"
base_url = "https://api.anthropic.com"
model = "claude-sonnet-4-5"

# OpenAI
[brains.gpt]
kind = "api"
base_url = "https://api.openai.com"
model = "gpt-4.1"

# Ollama, running on this machine
[brains.qwen]
kind = "api"
base_url = "http://localhost:11434/v1"
model = "qwen3-coder:30b"
```

Canopy picks the wire format from the URL. A host that ends in
`anthropic.com` gets Anthropic Messages (`/v1/messages`). Any other URL gets
OpenAI chat completions, at `/v1/chat/completions` when the URL has no path
and at `/chat/completions` after the path you gave (so `http://localhost:11434/v1`
and `http://localhost:1234` both work). An API brain shows in the brain menu
without any CLI installed.

### The API key

A key is optional. A server on this machine needs none. A cloud URL does, and
without one the toast says **No API key set** with a **Set API key** button. To
set or replace it, open the chat pane's brain menu and choose **Set API key...**
with the API brain selected; the prompt hides what you type. **Remove API key**
deletes it. The key goes to your system keychain (macOS Keychain, or the Secret
Service on Linux, which GNOME Keyring and KWallet provide) under the service
`canopy` and the profile's name. It is never in `config.toml`, a command line,
a log or a file Canopy writes. Windows has no keychain support yet, so use a
local endpoint there. If the endpoint answers 401 or 403, the toast says **The
API key was refused** and offers the same button.

### What the model can do

The model gets ten tools, built from the same command list as `canopy commands`:

| Tool | What it does |
| --- | --- |
| `pane_list` | List the panes with their status and each terminal's recent output. |
| `pane_read` | Read one pane's text. |
| `spawn` | Start a helper agent in a new tab (`tab.new`). |
| `send` | Type a message into a helper's terminal. |
| `wait` | Wait up to a minute for a helper's turn to end. |
| `memory_search`, `memory_read`, `memory_remember` | Use the [memory](Memory) files. |
| `help` | Explain any other command: its arguments and an example. |
| `run` | Run any other command by name. |

Like every orchestrator it cannot edit a file: it starts a helper for that.
Its commands pass the same [tier and confirmation rules](Orchestrator) as an
orchestrator terminal, so closing or stopping asks you first
(`orchestrator.confirm`), and commands that are only yours are refused. A turn
ends after 25 rounds of tool calls with a message saying so; tell it to
continue. **Stop** ends the request in flight at once.

The model sees the memory boot packet, the thread's summary and the latest
turns on every start. The window size is assumed (200,000 tokens for
Anthropic, 128,000 for the rest). A thread that fills `thread.compact_at` of it (70% by default) has its older
turns folded into the summary, like any brain, and if the provider says the thread no
longer fits, Canopy folds it and sends your message once more.

Canopy makes requests with the system `curl`, one per model call, and only
while a turn runs. It must be on the PATH (macOS and most Linux systems have
it).

## No editing

The orchestrator never changes a file. Claude runs with its edit tools
denied (`Edit`, `Write`, `NotebookEdit`, `MultiEdit`) and with only
read-only tools and `canopy` and `hc` commands allowed without asking. Codex
runs in a read-only sandbox. When it needs a file changed, it starts a
helper, which is a real terminal pane you can watch.

Anything else the brain wants to run asks you first, in the chat pane. Your
answer reaches the CLI as it asked: Claude over the same pipe it writes to,
Codex as its approval request. "Always" lasts until the brain's process ends.

One limit: Claude's rules work by tool name, so a shell command you approve
can still write a file. Read what you approve.

## Threads and sessions

Each project, meaning a space's folder, has its own thread, and one general
thread covers work with no folder. A thread keeps its transcript, a running
summary and the CLI's session id for each agent, in `memory/threads/` in the
Canopy home folder:

```text
threads/<project>-<hash>/main.jsonl        what was said and done
threads/<project>-<hash>/main.summary.md   the running summary
threads/<project>-<hash>/main.meta.json    session ids and the brain last used
```

Which thread the chat shows follows your active space, unless you turned `orchestrator.follow_space` off or pinned a project in the pane (see [Orchestrator](Orchestrator#the-chat-pane)). The transcript is written from the brain's own events as they arrive, one line per message, tool call and approval. **Open in terminal** in the chat pane starts the agent's own resume command on the thread's saved session id.

Quit and reopen Canopy and a thread resumes by its session id. A brain's
process runs only while a turn is in flight or a session is open, and
nothing runs while a thread is idle.

## Limits

When a brain reports its usage limit, Canopy shows when it resets and offers
the fallback, following `[brain] switch`. The facts about each CLI's headless
mode, with the versions they were checked against, are in
`docs/canopy/harness-notes/headless.md`.
