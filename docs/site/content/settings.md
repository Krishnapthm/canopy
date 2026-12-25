---
title: settings
description: Change how Canopy looks, sounds and behaves.
---

Press `Cmd+,` to open **Settings**. Your changes save as you make them.

![The Settings window with the Look section open](shots/settings)

## themes

1. Open **Look**.
2. Choose **System**, **Light** or **Dark** under **Appearance**.
3. Click a theme under **Dark** or **Light**.

**Canopy Vivid Dark** and **Canopy Vivid Light** are the defaults. To remap keys, open **Shortcuts** or read [keys](keys).

## config.toml

Everything you can change lives in `~/.config/canopy/config.toml`. You can edit it yourself or ask an agent to.

```toml
[terminal]
font_size = 14
size = [120, 32]

[updates]
check = false
```

Save the file and Canopy applies it. `app.core` is the exception: it applies at the next start.

To open the file from the app, go to the **Config file** row at the end of **Look** and click **Open in Canopy**. See every setting in the [config reference](config-reference), or run `canopy config`.

## errors

A broken file keeps your last good settings and shows a toast with the line and column. An unknown key shows a warning that suggests the closest real one, and the rest still applies.

## background

Your terminals and agents keep running when you quit. To see them in the Dock too, turn on **Run in Background** under **Look** > **App**. The tile shows how many are running.

> **Careful:** **Quit Completely** in that tile's menu stops the core, along with every terminal and agent in it.

## usage

The Canopy icon in the menu bar shows how much of each plan limit your agents have used. To read Claude's limits, Canopy sets the status line in `~/.claude/settings.json`. Your previous status line still runs.
