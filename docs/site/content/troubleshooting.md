---
title: when something breaks
description: Common problems, the way out of each, and how to report a bug.
---

Find the symptom that matches yours. `canopy status` prints what the open window shows and any errors it has.

## what to do when canopy asks for herdr-core

[herdr-core](https://herdr.dev/core) runs your terminals. If canopy cannot find it, run the install command it shows, or click **I have it somewhere** to point at `hc`. If it asks for a newer one, run `hc update`, which keeps your terminals running, and click **Retry**. If it says canopy is the older one, [update canopy](updating).

## when canopy does not open

Run `canopy` in a terminal and read the error.

## when a canopy command fails

Commands such as `canopy ls` and `canopy do` talk to the running window, so open canopy first.

## why typing does nothing or scrolling moves the canvas

The terminal is selected, not entered. Double-click it, or press `Enter`. Until then, scrolling moves the canvas.

## why `Esc` does not leave a terminal

`Esc` belongs to the program in the terminal. To leave, press `Cmd+Esc` or click empty canvas.

## getting the default layout and shortcuts back

Press `Ctrl+Option+Shift+Esc`. canopy switches to the default layout and keeps the old layout file as a `*.reset-<time>` backup. Shortcuts you set under `[keys]` in `config.toml` stay, so remove them there.

## why an agent is missing from the menu

canopy lists only the CLIs your shell can run. A shell alias does not count.

## when an agent knows nothing about panes or wires

Tell it to run `canopy --skill`. See [asking agents for panes](teach-agents).

## why two panes do not wire, or a message does not arrive

- Both panes have to be in the same space, and one end has to be a terminal or an agent. Run `canopy wire` in an agent's terminal to see its peers.
- A message is refused while the other agent waits on a permission prompt. Answer the prompt first.
- A message waits while you are typing in the other terminal. Send or clear your half-written prompt.

## why no notification appeared

canopy shows none for the agent you are looking at. Otherwise check [which events notify you](notifications#which-events-notify-you).

## when the simulator, a page or a PDF does not show

- For a simulator, install Xcode and open it once. For an Android phone, install [adb and scrcpy](simulator#opening-a-device).
- For a blank page, check that your server is running, then click **Reload**.
- For a PDF, note that password-protected files are not supported.

## what exit 127 means

The shell could not find the command. Check that it is on your `PATH`.

## reporting a bug

1. Keep canopy open and run `canopy status`.
2. Open a [bug report](https://github.com/Krishnapthm/canopy/issues/new?template=bug.yml).
3. Include that output, your steps, what you expected, your layout's name, `canopy --version` and your macOS version. Remove secrets and personal data first.

If canopy does not open, include the error instead.
