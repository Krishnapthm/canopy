# Brains

A brain is the agent CLI that thinks for the orchestrator, the chat in Canopy
that starts helpers and watches them. You pick it in `config.toml`, and you
can switch it at any time. Canopy runs the real `claude` or `codex` you
already use, in its headless JSON mode, so your own login and your plan
apply and Canopy's hooks still run. Canopy never sees or stores a credential
of those CLIs. A brain can also be a model endpoint you configure, see [API brains](#api-brains).

## Pick a brain

You can also pick from the model button under the chat's input. Its menu lists the models of every brain that can be used in one list, then the selected brain's efforts (see [the model menu](Orchestrator#the-model-menu)). A pick applies from the next turn. A profile that names an agent without a `headless` entry in `programs.json` is reported with a warning toast as soon as `config.toml` or `programs.json` loads, not only when it first runs.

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

## The model menu's list

The chat's [model menu](Orchestrator#the-model-menu) offers only what you can
use, so picking a model never ends in a sign-in or key error you could have
seen coming. It lists the models of every brain in one list, and picking a
model of another brain switches the brain and the model in one go.

| Brain | Its models are listed when | Otherwise |
| --- | --- | --- |
| An agent, such as **Claude Code** or **Codex** | it is installed and signed in | not installed: not shown. Signed out: a row below the models says so |
| **Claude API**, **OpenAI API** or another [API brain](#api-brains) | its endpoint is on this machine, or a key for it is saved | a row below the models asks for a key |

Canopy learns whether an agent is signed in from the free command in the
`auth` list of its `headless` entry in `programs.json` (`claude auth status`,
`codex login status`): exit 0 means signed in. An agent without `auth`, or a
check that cannot run or takes over 10 seconds, counts as signed in, and its
first turn reports any problem.

For an API brain Canopy asks the endpoint itself (`GET <base_url>/models`,
with your key, 10 seconds at most). The profile's `model` comes first. For
`api.openai.com` only text chat models are kept. If the request fails, the
menu lists the profile's `model` alone. Set `brain.list_models = false` to
make no such request.

An agent CLI is asked for its own list, so the names carry the version it runs
(Opus 5.6, Sonnet 5.6). The question starts no turn, runs none of your hooks
and costs no tokens. Fable is always last, because it runs on usage credits
only. `brain.models_last` holds the words that send a model to the bottom of
the whole list: `["fable"]` by default, `[]` to keep the lists' own order.

Both checks run when the chat opens, when the brain changes and after a key
is saved or removed. Nothing polls, so after signing in or out in a terminal,
reopen the chat.

## Switch brains mid-thread

You can change the brain in the middle of a conversation, for example when
the first one hits its limit. The thread stays: the new brain is not a stranger.
The first time a thread's next turn runs on a different brain than the turn
before, Canopy gives the new brain a handoff packet as its first instructions
and the thread shows one line, "Handed over from claude to codex". The packet
holds, in this order:

1. Canopy's memory for the project, the same short boot packet a brain
   always starts with (see [Memory](Memory)).
2. The thread's running summary.
3. The last turns word for word. As many as fit in a quarter of the new brain's
   context window are kept, and the oldest are dropped first.
4. The open work: helpers the orchestrator started that still run (name,
   terminal, state), the device leases they hold, and approvals the old brain
   was waiting on. A section with nothing in it is left out.
5. The line "You are taking over this thread from Claude. Continue; do not
   restart finished work."

The helpers listed are the ones started through the chat's own `spawn` tool, which is
how an API brain starts them. A helper a CLI brain starts from its own shell is
not tracked, so it is not in the list.

### Switching during a turn

A brain, model or effort change made while a turn runs does not interrupt it. It
waits, and a toast says "Switching to codex after this turn". It applies when
the turn ends. Choose **Apply now** on the toast to stop the turn and switch at
once. If you ask for another change before the turn ends, the new one replaces
the waiting one.

Only agents that can run headless are brains: `claude` and `codex`. Each
shows its own models and effort names, taken from the CLI itself where it
can list them (Codex) and from `programs.json` where it cannot (Claude). No
agent is favored: apart from `brain.active`, `brain.fallback` and your
`[brains]` tables, agents are offered in the order of their names.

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
and `http://localhost:1234` both work). An API brain shows in the model menu
without any CLI installed.

### The API key

A key is optional. A server on this machine needs none. A cloud URL does, and
without one the toast says **No API key set** with a **Set API key** button. To
set or replace it, pick the API brain in the chat, open the **+** menu in the input and
choose **Set API key...**; the prompt hides what you type. **Remove API key**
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

Canopy makes requests with the system `curl`, one per model call while a turn
runs, and one for the [model list](#the-model-selector). It must be on the PATH (macOS and most Linux systems have
it).

## No editing

The orchestrator never changes a file. Claude runs with its edit tools
denied (`Edit`, `Write`, `NotebookEdit`, `MultiEdit`) and with only
read-only tools and `canopy` and `hc` commands allowed without asking. Codex
runs in a read-only sandbox. When it needs a file changed, it starts a
helper, which is a real terminal pane you can watch.

Anything else the brain wants to run asks you first, in the chat. Your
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

Which thread the chat shows follows your active space, unless you turned `orchestrator.follow_space` off or pinned a project in the chat (see [Orchestrator](Orchestrator#the-chat)). The transcript is written from the brain's own events as they arrive, one line per message, tool call and approval. **Open in terminal** under the chat header's **More** button starts the agent's own resume command on the thread's saved session id.

Quit and reopen Canopy and a thread resumes by its session id. A brain's
process runs only while a turn is in flight or a session is open, and
nothing runs while a thread is idle.

## Limits

Canopy notices a used-up plan in two ways. A turn can fail with the CLI's own
limit message (or a quota error from an API brain), and when a turn ends
cleanly Canopy also reads the usage files the agent already keeps on disk. If
the 5-hour or weekly limit is at 100% and has not reset, that counts as a
limit too. The check runs only when a turn ends, writes nothing, and says
so once per brain, so it does not repeat.

Either way, Canopy shows when the limit resets and follows `[brain] switch`:
`ask` offers the next fallback in a toast, `auto` switches to it (after the
turn, like any switch) and tells you, `off` only reports. With no other brain
installed, it only reports. The facts about each CLI's headless mode, with the
versions they were checked against, are in `docs/canopy/harness-notes/headless.md`.
