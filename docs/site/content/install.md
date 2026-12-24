---
title: install
description: One command installs Canopy on your Mac.
---

These docs cover macOS on Apple silicon only. Linux builds exist, but they are not tested yet.

## install

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

It puts Canopy in `~/Applications` and adds the `canopy` command to `~/.local/bin`. If you don't have it yet, it also installs [herdr-core](concepts#herdr-core), the background program that runs your terminals.

## open

Open Canopy from your apps, or run `canopy`. If your shell can't find the command, add `~/.local/bin` to your `PATH`.

You also need at least one coding agent CLI, such as Claude Code or Codex, installed and signed in. Then take the [quick start](quick-start).

To get newer versions, see [updating](updating).

## uninstall

1. Delete `~/Applications/Canopy.app` and `~/.local/bin/canopy`.
2. Delete your settings and canvases in `~/.config/canopy`.

herdr-core also runs herdr, so keep it if you use herdr. To remove it too, run `hc server stop`, then delete `~/.local/bin/herdr-core`, `~/.local/bin/hc`, `~/.config/herdr-core`, `~/.local/state/herdr-core` and `~/.local/share/herdr-core`.

> **Careful:** `hc server stop` ends every terminal still running in herdr-core.

<!-- gap: uninstall does not say how to restore the Claude Code status line that Canopy sets in ~/.claude/settings.json -->
