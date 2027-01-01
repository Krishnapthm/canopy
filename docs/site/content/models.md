---
title: choosing a model
description: Choose what thinks for your orchestrator, and what carries over when you change it.
---

The orchestrator's brain is either an agent CLI you have installed, Claude Code or Codex, or a model endpoint you add. With a CLI, your existing sign-in and plan apply, and canopy never stores its credentials. With an endpoint, your messages, files and pane text go to [that address](security-and-privacy), and its key is kept in your macOS Keychain.

## picking a model and effort

Click the model name under the chat input and choose a model, then **Effort** to set how hard it thinks. The menu shows only the levels that model has, and API models have none. Your pick lasts until you quit. `[brain] active` is what the chat starts with.

![The model menu under the chat input, with models and effort levels](shots/model-menu)

**Sign-in not confirmed** means the agent's own sign-in check failed. The check can be wrong, for example with a custom provider or with Codex given only a key in the environment, so you can still pick the brain. If it really is signed out, sending a message says so. Sign in with its own CLI and click **Check again**.

## what a switch carries over

A new brain gets your memory, a summary of the thread, recent turns and open work such as running helpers, so you carry on. A new model or effort of the same brain restarts it. Claude Code resumes its session, while Codex and API brains get the summary and recent turns. [Attached files](orchestrator#attach-files) may need to be sent again.

A switch during a turn waits for the turn to end. **Apply now** on the toast stops the turn and switches at once.

## adding an API endpoint

For OpenAI, save your key in **Settings**, **Voice**, or click **Set API key** on the **OpenAI API** row of the model menu. A key saved under **Voice** is used for [dictation](voice) too.

Add other endpoints in `config.toml`. An endpoint on your Mac, such as Ollama, needs no key.

```toml
[brain]
active = "claude"
fallback = ["codex"]
switch = "ask"

[brains.qwen]
kind = "api"
base_url = "http://localhost:11434/v1"
model = "qwen3-coder:30b"
```

A local server often holds less than canopy assumes. Add `context_window = 8192` (the number of tokens it was started with) to its table, so older turns are folded in time.

Any other endpoint needs a key. Select it, then click **+** in the chat input and **Set API key…**. **Remove API key** is in the same menu.

## when a brain fails or hits its limit

canopy offers the next installed brain in `fallback`, skipping the one in use. Click the toast to switch, then send your message again, because it is not resent for you. Set `switch` to `"auto"` to move over without asking, or `"off"` to only be told. A refused key, a wrong endpoint or a thread that is too long has its own fix on the toast instead.

## config

These settings are under `[brain]` in `config.toml`.

<!-- settings: brain -->

| Key | Default | What it does |
| --- | --- | --- |
| `active` | `"claude"` | The brain the orchestrator chat starts with: a profile defined under [brains], or an agent key from programs.json (claude, codex) that can run headless. A change applies on the next turn. |
| `fallback` | `["codex"]` | Brains offered, in order, when the active one fails or hits its limit. The active brain is skipped if listed. |
| `switch` | `"ask"` | When the active brain fails or hits its limit: ask (offer the fallback), auto (switch to the first fallback and say so) or off (only report it). |
| `models_last` | `["fable"]` | Models listed at the bottom of the chat's model menu, below every brain's: any whose id or name contains one of these words. The default keeps Fable last, as it runs on usage credits only. [] keeps the lists' own order. |
| `list_models` | `true` | Ask each API brain's endpoint (the base_url you configured) for its models when the chat opens, when the brain changes and after a key is saved or removed. Off lists only the profile's model. |

<!-- /settings -->

`[thread]` in `config.toml` controls how long conversations are kept short enough.

<!-- settings: thread -->

| Key | Default | What it does |
| --- | --- | --- |
| `compact_at` | `0.7` | Share of the brain's context a thread may fill before older turns are folded into the running summary (0.1..0.95). Read by the orchestrator chat. |
| `keep_turns` | `20` | Most recent turns kept word for word when a thread is compacted (1..1000). Read by the orchestrator chat. |

<!-- /settings -->

## profiles

`[brain]` names the active brain. Each `[brains.<name>]` table defines a profile that `active` and `fallback` can name. A name without a table is an agent from `programs.json` that can run headless, which means `claude` and `codex`.

```toml
[brain]
active = "fast"
fallback = ["claude", "codex"]

[brains.fast]
kind = "cli"
program = "claude"
model = "sonnet"
effort = "low"
```

| Key | Values | What it does |
| --- | --- | --- |
| `kind` | `"cli"` (default), `"api"` | `cli` runs an installed agent CLI in its headless mode. `api` talks to a model endpoint over HTTP with canopy's own loop. |
| `program` | a `programs.json` key | The agent a `cli` profile runs. Defaults to the profile's name. |
| `model` | text | The model. For `cli`, empty uses the CLI's default and the chat header lists the CLI's own models. For `api`, the model name the endpoint expects (required). |
| `effort` | text | The effort. Empty uses the CLI's default. The chat header lists the CLI's own effort names. |
| `context_window` | tokens, 1000 to 10000000 | For `api` profiles only, how much the model can hold, so older turns are folded in time. Unset assumes 128000, or 200000 for Anthropic. Set it to what a local server was started with. |
| `base_url` | URL | For `api` profiles only, the endpoint, cloud or on this machine. A host ending in `anthropic.com` speaks Anthropic Messages; any other URL speaks OpenAI chat completions. |

An `api` profile has no key in config.toml. If the endpoint wants one, set it from the + menu in the chat's input. It goes to your system keychain.

A mistake in a profile shows an error toast with the profile's name and keeps the last good settings.
