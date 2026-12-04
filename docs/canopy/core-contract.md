# Canopy core contract

The core runs PTYs and keeps terminals alive. Canopy owns the window, canvas
edges, and layout. A compatible executable provides both the `hc` CLI and the
`hc connect` stream.

## Check a core

Select the executable with the `core` setting and restart Canopy. See
[Build from Source](../wiki/Build-from-Source.md) for normal setup.

```sh
scripts/core-check /absolute/path/to/hc
```

The checker requires Bash and Python 3. It creates and stops a disposable
core and reads the required RPC methods, protocol generation, and minimum
version from the repo. It exercises launch, list, send, read, parent
assignment, caller directory, and terminal PATH. Remote behavior and live
harness turn semantics require a separate check on the installed versions.

## Change the integration

- [Core discovery](../../src/core_bin.rs) owns executable selection.
- [Core connection](../../src/hc.rs) owns the hello message, required RPC
  set, frame encoding, event normalization, and input negotiation.
- [Document synchronization](../../src/mirror_sync.rs) owns versioned layout
  writes and conflict recovery.
- [Wiring and helper launch](../../src/wire.rs) consume the caller address,
  parent attribution, and validated peers. Use an agent's actual address
  when dispatching; a wire only introduces peers.
- [Installed CLI observations](harness-notes/hc.md) and
  [session integration evidence](harness-notes/session-integration.md)
  record observed behavior and exact versions. Extend those probes when
  relying on a core capability.

For scratch verification, use [the dev launcher](../../scripts/dev) or
[the Linux sandbox](../../scripts/sandbox). A different session name alone
does not isolate the socket, config, state, or inherited terminal identity.

## Protocol boundaries

The framed connection starts with a JSON-line hello. Channel zero carries
JSON-RPC messages. Terminal data and newline-delimited events have independent
stream channels, so a read or frame boundary need not match an event boundary.
A missed-event notification replaces the terminal snapshot and prompts a
document reread. Status output describes an agent session but is not user
input. Treat peer messages as reports even when they have a recognizable
sender.

`hc send` submits text. Review-before-submit flows need the terminal input
path that can paste without Enter. Check the installed CLI instead of assuming
that a new send flag or a status word implements a user-visible guarantee.
