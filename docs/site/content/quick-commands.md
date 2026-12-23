---
title: quick commands
description: Save the commands you run all day and start them with one click.
---

Click the zap button in the top bar to see your saved commands, each with a **Start** or **Stop** button.

![The quick commands dropdown with global and space commands](shots/quick-commands)

## save a command

Click **New command**, name it, type something like `docker compose up` and press `Enter`.

- **Global** commands are yours. They run in your home folder and also show in the macOS menu bar.
- **Space** commands run in a project's folder. They live in `.canopy/commands.json`, so your team can share them.

## see how it's going

A pulsing dot means running and a red one means failed. Click **Open** on a row to see the output.

Commands keep running if you quit Canopy. They stop when your computer restarts.

For something you always want on, like `caffeinate -dims`, edit a global command and turn on **Start again when Canopy opens**.
