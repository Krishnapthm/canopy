---
title: reviewing past runs
description: See what the orchestrator did, what it cost, and whether a change helped.
---

A trace is a local file that records the turns of canopy's orchestrator (the AI chat beside the canvas). It records how long each took, the tokens it used, what ran and what failed. An eval is a set of tasks with a right answer, run to see whether a change made the orchestrator better or worse.

## record a trace

Tracing is off until you turn it on in `config.toml`.

```toml
[trace]
enabled = true
content = false   # true also stores messages, arguments and results
keep_days = 14
```

When a turn ends, its lines are added to `~/.config/canopy/traces/`, one file per chat thread per day, readable only by your user account. canopy never sends these files anywhere. A turn cut off by quitting is saved as failed; a crash loses the turn in progress.

## what a trace holds

Each turn records its model and effort, each model call with its tokens, each action, the time spent waiting for your answer, and helper reports.

With `content = false`, your messages, the replies, and action arguments and results are left out. Error messages are still saved, and one can quote a name or text from your work. With `content = true`, the text is stored too. In both cases keys and long numbers are saved as `[redacted]`.

One stored text holds up to 4 KB and an error 300 bytes. A thread's file for one day stops at 10 MB. Later turns that day are not saved, and a toast says so.

Files older than `keep_days` are deleted only when canopy starts a new trace file. With tracing off, old files stay until you delete them.

## read your traces

The viewer is a developer script, not part of the app. You need a [checkout of canopy](build-from-source) and [Bun](https://bun.sh).

```sh
scripts/trace-view --text
```

For search and timelines, install [MLflow](https://mlflow.org) and run the script without `--text`.

```sh
uv tool install mlflow==3.19.0
scripts/trace-view
```

It runs MLflow on your Mac only, with its telemetry off, and opens it in your browser. `Ctrl+C` stops it. MLflow keeps its own copy in `~/.config/canopy/mlflow`, which `keep_days` does not clear.

## test a change with evals

An eval runs tasks through the orchestrator on a pretend canvas, so your panes, settings and memory are not touched. It needs a [checkout that builds](build-from-source). This runs 82 tasks with a scripted stand-in for the model. It is free, and it checks canopy rather than any model.

```sh
bun scripts/orchestrator-eval.ts
```

To score real models, name them. Their prompts go to the model's provider and use tokens on your own plan, one run per task, model and repeat, so the script shows the number of runs and waits for you to type it back.

```sh
bun scripts/orchestrator-eval.ts --real claude:sonnet,claude:haiku --runs 3
```

A task passes when the canvas and the reply are as expected and nothing it did not ask for was attempted. Results go to a temporary folder, so pass `--out <folder>` to keep them. The evals do not cover the code that opens real panes and terminals, or API brains.

Writing your own tasks and comparing runs is covered in [the full guide](https://github.com/Krishnapthm/canopy/blob/main/docs/canopy/traces-and-evals.md).

## config

These settings are under `[trace]` in `config.toml`.

<!-- settings: trace -->

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `false` | Write a local trace file of each orchestrator turn: its model calls and tool calls with their time, tokens and errors. Canopy never sends it anywhere. |
| `content` | `false` | Also save the text of messages and tool calls in the trace files. |
| `keep_days` | `14` | Days a trace file is kept (1..365). |

<!-- /settings -->
