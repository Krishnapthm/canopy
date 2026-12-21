# Brains

A brain is the agent CLI that thinks for the orchestrator, the chat in Canopy
that starts helpers and watches them. You pick it in `config.toml`, and you
can switch it at any time. Canopy runs the real `claude` or `codex` you
already use, in its headless JSON mode, so your own login and your plan
apply and Canopy's hooks still run. Canopy never sees or stores a credential.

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

`kind = "api"` profiles are read and checked, but Canopy has no loop that
runs them. `key_env` names the environment variable that holds a key, never
the key itself.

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
