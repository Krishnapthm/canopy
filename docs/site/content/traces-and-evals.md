---
title: reviewing past runs
description: See what the orchestrator did, what it cost, and whether a change helped.
---

A trace records each turn of canopy's orchestrator (the AI chat beside the canvas): how long it took, the tokens it used, what ran and what failed. An eval is a set of tasks with a right answer. Both stay on your Mac.

## record

Tracing is off until you turn it on in `config.toml`:

```toml
[trace]
enabled = true
content = false   # true also stores messages and results
keep_days = 14
```

Traces land in `~/.config/canopy/traces/`, one line per step.

## read

You need a [checkout of canopy](build-from-source) and [Bun](https://bun.sh).

```sh
scripts/trace-view --text
```

For search and timelines, install [MLflow](https://mlflow.org) and run the script without `--text`. It opens in your browser and stays on your Mac.

```sh
uv tool install mlflow==3.19.0
scripts/trace-view
```

## evals

This runs 82 tasks with a stand-in for the model. It is free, and it checks canopy rather than any model.

```sh
bun scripts/orchestrator-eval.ts
```

To score real models, name them. It uses tokens on your own plan, so it shows the number of runs and waits for you to type it back.

```sh
bun scripts/orchestrator-eval.ts --real claude:sonnet,claude:haiku --runs 3
```

Writing your own tasks and comparing runs is covered in [the full guide](https://github.com/Krishnapthm/canopy/blob/main/docs/canopy/traces-and-evals.md).

## config

`[trace]` in `config.toml`:

<!-- settings: trace -->

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `false` | Write a local trace file of each orchestrator turn: its model calls and tool calls with their time, tokens and errors. Canopy never sends it anywhere. |
| `content` | `false` | Also save the text of messages and tool calls in the trace files. |
| `keep_days` | `14` | Days a trace file is kept (1..365). |

<!-- /settings -->
