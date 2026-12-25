# hc (herdr core) notes

## Labels, 2026-11-13 (hc 0.1.20, scratch core)

- `hc label <t> k1=v1 k2=v2` sets several labels at once; `hc label <t> k=` removes `k`
  and leaves the others - verified live.
- `hc get <t> --json` returns the terminal record with a `labels` object - verified live.
  The `SessionEnd` hook uses both to clear `canopy.sub.*` on its own terminal.

## Children and send, 2026-11-13 (hc 0.1.20, scratch core)

- `hc run` gives the child the core's environment (PATH included), not the caller's -
  verified: a PATH set on the calling `hc run` did not reach the child.
- `hc send` run inside a terminal wraps the text as `<hc from="t1">...</hc>` - verified;
  without `HC_TERMINAL_ID` it types the text as is.
- When a child exits, hc types `<hc>t4 luna exited (exit 129). Read: hc read t4</hc>` into
  an agent parent (`--no-notify` turns it off) - verified. A plain shell parent gets nothing.

## Parent lifetime, 2026-12-04 (hc 0.1.23, scratch core)

- When a parent's program ends (`hc kill`), the core ends its children and their
  children too - verified with `sleep` terminals: parent, child and grandchild all went
  to `finished`.
- A child started with `--outlive-parent` keeps running - verified.
- `hc get --json` has `die_with_parent` (true for a plain child, false with
  `--outlive-parent`); `hc ls --json` omits it.
- No method changes it on a running child: `terminal.run` is the only place
  `outlive_parent` is set, and `parent` is "set once at start" (`hc schema`).
  So Canopy cannot keep a plain child running once its parent closes; its close dialog
  says so instead (`src/window/canvas_view/wired_close.rs`).

## Core contract, 2026-11-16 (hc 0.1.20)

`scripts/core-check ~/.local/bin/hc` passed in full against a scratch core:

- Help for every subcommand and flag in `docs/canopy/core-contract.md`.
- Hello: generation 1, version 0.1.20, every `USES` method. Features:
  framed, attach, events, status, shell, resize_notifications,
  automatic_input, restart_environment.
- `run --bg --name --label --cwd`, then `ls --json` lists it and
  `get --json` has its labels (`ls --json` omits labels).
- `send` text reaches a plain `sh` reader; `read --lines` shows its answer.
- `run --parent <t>` shows up as `parent` in `ls --json`.
- `hc` is on PATH inside a terminal started by `hc run`. An `hc run` from
  inside a core terminal, with no `--parent` or `--cwd`, gets the caller as
  parent and the caller's cwd.

Not covered: `<hc from>` tagging and `hc wait --children any` need both ends
to report status (OSC 7501), so they need a live agent.

## Agent status words, 2026-11-27 (hc 0.1.22, Claude Code 2.1.332, Codex 0.172.0)

Checked in the dev window against its scratch core, with `hc ls --json`:

- Claude Code reports a status word in all three ways it can start: as the terminal's
  program (`terminal.open` with `argv: ["claude"]`), typed into a shell, and through
  `canopy spawn claude`, which adds its own `--settings` hooks. The trust prompt on a new
  folder shows as `blocked`, and the empty prompt after it as `idle`.
- Codex shows `working` while it starts and `idle` at its prompt.
- After an agent exits, its terminal's `agent` field goes back to the shell (`zsh`) and
  `status` disappears, so the bottom strip drops it.

## Send into a shell with a draft, 2026-12-10 (hc 0.1.23, scratch core)

Checked on a scratch core (own `HC_SESSION` and `HC_SOCKET`) with a bare `zsh -f`
terminal and an attached client typing through `hc attach`:

- With `echo DRAFT` typed at the prompt and no Enter, `hc send t1 'echo SAVED'` blocks
  and leaves the line as it is. It does not paste into the draft or submit it.
- Once the client presses Enter, the draft runs as its own line, then the waiting send
  lands and submits `echo SAVED` on the next prompt.

So Quick commands' rerun (`hc send` into the idle shell) never joins a half-typed line;
it waits for it.

## send argument form, 2026-12-21 (hc 0.1.23)

- `hc send [OPTIONS] <TERMINAL> <TEXT>`; options are `--force`, `--json`, `--if idle|working`, `--wait`, `--timeout`. No `--` is needed.
- `hc send t1 -- <text>` and `hc send -- t1 <text>` both parse (checked against a missing terminal: not_found, not a usage error), and text starting with `-` only parses after `--`. Canopy keeps the `--` so a message like `-v is wrong` is not read as a flag.

## `hc interrupt`, 2026-12-25 (hc 0.1.23, from `hc schema`)

Presses the stop key (esc for a program that reports status, else ctrl+c), watches for `--timeout`
seconds (default 10) and never escalates. It returns `{"outcome", "key"}`; `outcome` is `stopped`,
`exited`, `still_working` or `unknown` (the program reports no status). The orchestrator's
`interrupt` succeeds only on `stopped`. Not run against a live agent.
