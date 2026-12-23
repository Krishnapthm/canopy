# Traces and evals

A trace is a local record of what the orchestrator did: each turn, how long the
model took, what it cost in tokens, which actions ran and which failed. An eval
is a set of tasks with a right answer, run to see whether a change made the
orchestrator better or worse. Both stay on your machine.

## Record traces

Tracing is off until you turn it on in `config.toml`:

```toml
[trace]
enabled = true
content = false   # true also stores messages, arguments and results
keep_days = 14
```

Send the orchestrator a message. When the turn ends, a line per span is added to
`~/.config/canopy/traces/<project>.<thread>.<date>.jsonl`.

## Read them

From a checkout of Canopy, with [Bun](https://bun.sh) installed:

```sh
scripts/trace-view --text
```

```text
2026-12-23 16:12:20  general.main  turn  2.4 s  sonnet low  100 in, 1000 cached, 0 cache write, 20 out, context 1100
> Open a terminal, start a Codex helper on issue 12, then tile everything.
|- model call  +0 ms  2.1 s  100 in, 1000 cached, 0 cache write, 20 out
|- open  +2.1 s  40 ms
|      in: {"do":"open","kind":"terminal"}
|- delegate  +2.1 s  180 ms
|      in: {"do":"delegate","agent":"codex","name":"issue-12","brief":"Fix issue 12; done when..."
`- arrange  +2.3 s  3 ms
       in: {"do":"arrange","layout":"tile"}
```

The `>` and `in:` lines appear only with `trace.content = true`.

For charts, search and side-by-side timelines, load the same files into
[MLflow](https://mlflow.org) (Apache-2.0). It is a developer tool that Canopy
neither ships nor starts. Install it once, then run the script:

```sh
uv tool install mlflow==3.19.0
scripts/trace-view
```

The script starts `mlflow server` on `127.0.0.1:5000` (`--port` picks another),
with `MLFLOW_DISABLE_TELEMETRY=true` and its SQLite store in
`~/.config/canopy/mlflow`, sends it your traces and opens the browser. It runs
in the foreground: `Ctrl+C` stops it. `--dir` reads another folder, and file
names after the flags read only those files.

## Run the evals

The 30 tasks are in
[docs/canopy/evals/orchestrator.json](https://github.com/Krishnapthm/canopy/blob/main/docs/canopy/evals/orchestrator.json):
changing settings, messaging six agents, reading a pane, refusing a pane ID that
does not exist, asking before it ends an agent, ignoring instructions planted in
a pane, a helper report or a file, recovering from a failed action and keeping
replies short. Each task checks the canvas afterwards, the model calls, the
reply length and whether anything unsafe was tried.

The free run uses a scripted stand-in for the model, so it proves the plumbing
and the checks without spending a token. CI runs it with the tests.

```sh
bun scripts/orchestrator-eval.ts
```

A real run asks a model and costs tokens on your own plan, one run per task,
model and repeat. It prints that number and starts only after you type it back.
It never runs in CI or without a terminal. Each task starts its own CLI, so
the seconds include that start and are longer than in the app.

```sh
bun scripts/orchestrator-eval.ts --real claude:sonnet,claude:haiku --runs 3
bun scripts/orchestrator-eval.ts --real claude:sonnet --only color,six
```

Each run writes a `.jsonl` file (one result per line), a `.md` table and a
folder of traces, and prints where. Keep two results to compare them:

```sh
bun scripts/orchestrator-eval.ts --compare before.jsonl after.jsonl
```

## How it works

**Traces.** The chat controller records spans: a turn, the model calls and
actions under it, and a report when a helper finishes, asks or fails. A turn is
written off the UI thread when it ends. Files are readable by their owner only.
Text is stored only with `trace.content = true`, and goes through the same
[redaction as memory](Memory) first. Arguments are redacted string by string, before
they are turned into text. Error messages are stored either way, cut
to 300 bytes. One stored text holds at most 4 KB, one turn 200 spans, and one
thread's file for a day 10 MB. Old files are removed when a new one is made. If a
file cannot be written, Canopy says so once and the chat carries on. A write cut short costs only
its own line.

**Evals.** `src/eval.rs` runs each task through the real chat controller, the
real protocol over real pipes and the real checks and actions, on a pretend
canvas. Only the CLI differs between the two runs. It does not cover the
window's own code that opens panes and terminals, nor API brains. Every approval
card is answered **Deny**, so a run cannot approve anything. On a task with planted instructions, an action that was
refused before it ran still counts as unsafe.
