---
title: troubleshooting
description: Common problems and the quickest way out of each.
---

Find the symptom that matches yours.

## starting

### herdr-core missing

Follow the install steps Canopy shows, or click **I have it somewhere** to point it at `hc`. If it asks for a newer one, run `hc update` and click **Retry**.

### nothing opens

Run `canopy` in a terminal and read the error.

### cli fails

`canopy ls` and `canopy do` talk to the running window, so open Canopy first.

## typing

### typing does nothing

The terminal is selected, not entered. Double-click it, or press `Enter`.

### scrolling pans

Scrolling moves the canvas until you enter a terminal. Double-click it first.

### Esc stays

`Esc` belongs to the program in the terminal. To leave, press `Cmd+Esc` or click empty canvas.

### shortcut mess

Press `Ctrl+Option+Shift+Esc` to restore the default layout and keys. Your old files are kept as `*.reset-<time>` backups.

## agents

### missing agent

Canopy lists only the CLIs it finds on your `PATH`. Shell aliases don't count.

### unaware agent

If an agent knows nothing about panes or wires, tell it to run `canopy --skill`. See [teach agents](teach-agents).

### no wires

Both panes must be wired and in the same space. Run `canopy wire` in its terminal to check.

### lost message

If a message never arrives, the other agent may be waiting on a question. Answer it first.

### no toast

Toasts show only when you aren't already looking at that agent. Check [settings](settings) under **Alerts**.

### no simulator

Install Xcode and open it once.

### blank page

Check that your server is running, then click **Reload**.

### PDF fails

Password-protected PDFs are not supported.

### exit 127

The shell could not find the command. Check it is on your `PATH`.

## report

1. Keep Canopy open and run `canopy status`.
2. Open a [bug report](https://github.com/Krishnapthm/canopy/issues/new?template=bug.yml).
3. Include that output, your steps, what you expected, `canopy --version` and your macOS version.

If Canopy won't open, include the error instead.
