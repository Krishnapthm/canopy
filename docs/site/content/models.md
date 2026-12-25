---
title: models
description: Choose what thinks for your orchestrator, and change it any time.
---

The orchestrator's brain is either an agent CLI you have installed, Claude Code or Codex, or a model endpoint you add. With a CLI, your existing sign-in and plan apply, and Canopy never stores its credentials.

![The model menu under the chat input, with models and effort levels](shots/model-menu)

## pick

Click the model name under the chat input. Choose a model, then **Effort** to set how hard it thinks. The menu shows only the levels that model has, with a tick on the one in use.

If the menu says **Sign-in not confirmed**, the agent's own sign-in check failed. You can still pick it: a custom provider or a key in the environment fails that check and works. If it really is signed out, the first message says so. Sign in with its own CLI and click **Check again**.

## switch

Pick another any time. The new model gets your memory, a summary, recent turns and any open work, so you carry on. A switch during a turn waits for it to end, or click **Apply now**.

## add

For OpenAI, save your key in **Settings**, **Voice**, and its chat models join the menu. The same key works for [dictation](voice).

Set defaults and add other endpoints in `config.toml`. An endpoint on your Mac, such as Ollama, needs no key.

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

A local server often holds less than Canopy assumes. Add `context_window = 8192` (the number of tokens it was started with) to its table, so older turns are folded in time.

For a paid endpoint, select it, then click **+** and **Set API key…**. The key is kept in your macOS Keychain.

What each one can read is under [attachments](attachments#brains).

## limits

When a brain hits its limit, Canopy offers the next one in `fallback`, skipping the active brain if the list names it. Set `switch` to `"auto"` to move over without asking, or `"off"` to only be told.
