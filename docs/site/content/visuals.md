---
title: drawings from agents
description: Ask for a mockup or diagram, mark it up, and watch it redraw.
---

A visual is anything an agent draws to show you, such as a screen mockup, a diagram, a chart, a 3D scene. It is a file in your project, shown in its own pane, and canopy keeps earlier versions so a redraw does not lose the last one.

## asking for a drawing

```text
Mock up the billing settings screen, with the failed-payment state.
```

canopy opens it in a pane wired to the agent, and redraws the pane when the file changes. If a new drawing fails to draw, the pane keeps the last good one and says why.

![A visual pane showing a mockup of a billing page, wired to the agent that drew it](shots/visual)

## commenting on a drawing

On an SVG or image, double-click to enter it, then drag a box and type a comment, or click **Comment on visual** for the whole drawing.

On an HTML visual, choose **Annotate** on its pane and annotate the live page like a [web page](browser#commenting-on-a-page). Double-click makes the page live so you can use it.

Send your comments and the agent redraws. If its terminal is closed, canopy resumes the session when it can, and keeps your comments until it has.

## going back to an earlier version

canopy keeps a version each time the agent finishes a turn, if the drawing changed. Right-click the pane and open **Versions** to look back. While an older one is shown, **Restore v3** (with its number) in the same menu brings it back, and your current one is kept first.

The menu lists the 12 newest. `canopy visual ls` lists every version that is kept.

So you can say "like v3, but with the sidebar on the right".

## where drawings are saved

Visuals are files in `.canopy/visuals/` inside your project. canopy adds a `.gitignore` there to keep them out of Git, unless one exists. **Open outside Canopy** opens one in your default app.

In its pane, an HTML visual can't reach the network, so scripts and textures need to sit beside the page.

To change when versions are kept and how many, see [config](#config).

## config

These settings are under `[visuals]` in `config.toml`.

<!-- settings: visuals -->

| Key | Default | What it does |
| --- | --- | --- |
| `version_on` | `"turn"` | When a visual's working file (index.svg, .png, .html and so on) is kept as a new version: turn (when an agent's turn ends, and before a restore) or save (on every saved change Canopy sees). |
| `keep` | `50` | Versions kept per visual; the oldest are deleted after each new one (0 keeps all). |
| `gitignore` | `true` | Write .canopy/visuals/.gitignore when Canopy first opens a project's visuals, so they stay out of git. An existing one is left alone. |
| `open_live` | `"pane"` | Where an HTML visual goes live when you enter it: pane (inside its pane; Linux has no embedded web view and uses the system browser) or external (the system browser). |
| `new_version_toast` | `"away"` | Toast a visual's new version: away (only when its pane is not on screen), always or off. |

<!-- /settings -->
