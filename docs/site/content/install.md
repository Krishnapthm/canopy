---
title: install canopy
description: One command installs canopy on your Mac, and how to remove it again.
---

One command installs canopy for your user account. It adds the app, the `canopy` command and, if you have none, [herdr-core](https://herdr.dev/core), the background program that runs your terminals.

These docs cover macOS on Apple silicon only. Intel Macs are not supported by the installer. Linux builds exist, but they are not tested yet.

## installing

Run this in a terminal.

```sh
curl -fsSL https://github.com/Krishnapthm/canopy/releases/latest/download/install.sh | sh
```

The app goes to `~/Applications/Canopy.app` and the command to `~/.local/bin/canopy`. herdr-core is installed with its own installer into the same folder. One you already have is left alone. If herdr-core cannot be installed, canopy shows you how when it opens.

Open canopy from your apps, or run `canopy`. If your shell cannot find the command, add `~/.local/bin` to your `PATH`.

You also need at least one coding agent CLI, such as Claude Code or Codex, installed and signed in. Then start [your first two agents](quick-start). Running the install command again updates canopy. See [updating canopy](updating).

## uninstalling canopy

1. Quit canopy.
2. Run `canopy skill remove` to delete the skill canopy gave your agents.
3. Give Claude Code its status line back. canopy points `statusLine` in `~/.claude/settings.json` at itself to read your plan limits, and saved yours in `~/.config/canopy/usage/claude-statusline.json`. Copy the `original` value from that file back into `statusLine`. If `original` is `null`, delete `statusLine`.
4. Delete `~/Applications/Canopy.app` and `~/.local/bin/canopy`.
5. Delete `~/.config/canopy`, which holds your settings, canvases, memory and the rest of [canopy's data](files-and-folders).

> **Careful:** do step 3 before step 5, or your old status line is lost.

herdr-core also runs herdr, so keep it if you use herdr. To remove it too, run `hc server stop`, which ends every terminal still running in it. Then delete `~/.local/bin/herdr-core`, `~/.local/bin/hc`, `~/.config/herdr-core`, `~/.local/state/herdr-core` and `~/.local/share/herdr-core`.
