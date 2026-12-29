---
title: drawings from agents
description: Ask for a mockup or diagram, mark it up, and watch it redraw.
---

A visual is anything an agent draws to show you: a screen mockup, a diagram, a chart, a 3D scene. Just ask.

```text
Mock up the billing settings screen, with the failed-payment state.
```

It opens in its own pane beside the agent, and updates each time the agent saves.

![A visual pane showing a mockup beside the agent that drew it](shots/visual)

## comment

On an SVG or image, double-click to enter it, then drag a box and type a comment, or click **Comment on visual** for the whole drawing.

An HTML visual depends on your system. On macOS, right-click its pane, choose **Annotate** and annotate the live page like a [web page](browser#annotate). On Linux and Windows, comment on its picture the same way as on an image. The picture needs Chromium, Chrome or Firefox installed. Double-click opens the live page in your browser.

Send your comments and the agent redraws. If its terminal is closed, canopy resumes the session when it can, and keeps your comments until it has.

## versions

canopy keeps a version each time the agent finishes a turn. Right-click the pane and open **Versions** to look back, and click **Restore** to bring one back. Your current one is kept first.

So you can say "like v3, but with the sidebar on the right".

## files

Visuals are files in `.canopy/visuals/` inside your project, kept out of Git. **Open outside Canopy** opens one in your default app.

HTML visuals can't reach the network, so scripts and textures need to sit beside the page.

To change when versions are kept and how many, see [config](#config).

## config

`[visuals]` in `config.toml`:

<!-- settings: visuals -->

| Key | Default | What it does |
| --- | --- | --- |
| `version_on` | `"turn"` | When a visual's working file (index.svg, .png, .html and so on) is kept as a new version: turn (when an agent's turn ends, and before a restore) or save (on every saved change Canopy sees). |
| `keep` | `50` | Versions kept per visual; the oldest are deleted after each new one (0 keeps all). |
| `gitignore` | `true` | Write .canopy/visuals/.gitignore when Canopy first opens a project's visuals, so they stay out of git. An existing one is left alone. |
| `open_live` | `"pane"` | Where an HTML visual goes live when you enter it: pane (inside its pane; Linux has no embedded web view and uses the system browser) or external (the system browser). |
| `new_version_toast` | `"away"` | Toast a visual's new version: away (only when its pane is not on screen), always or off. |

<!-- /settings -->
