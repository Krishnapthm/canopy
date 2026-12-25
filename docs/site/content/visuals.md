---
title: visuals
description: Ask for a mockup or diagram, mark it up, and watch it redraw.
---

A visual is anything an agent draws to show you: a screen mockup, a diagram, a chart, a 3D scene. Just ask.

```text
Mock up the billing settings screen, with the failed-payment state.
```

It opens in its own pane beside the agent, and updates each time the agent saves.

![A visual pane showing a mockup beside the agent that drew it](shots/visual)

## comment

On an SVG or image, drag a box and type a comment, or click **Comment on visual** for the whole drawing.

An HTML visual depends on your system. On macOS, click **Annotate** in its helper bar and annotate the live page like a [web page](browser#annotate). On Linux and Windows, comment on its picture the same way as on an image. The picture needs Chromium, Chrome or Firefox installed. Double-click opens the live page in your browser.

Send your comments and the agent redraws. If its terminal is closed, Canopy resumes the session when it can, and keeps your comments until it has.

## versions

Canopy keeps a version each time the agent finishes a turn. Open **Versions** in the helper bar to look back, and click **Restore** to bring one back. Your current one is kept first.

So you can say "like v3, but with the sidebar on the right".

## files

Visuals are files in `.canopy/visuals/` inside your project, kept out of Git. **Open outside Canopy** opens one in your default app.

HTML visuals can't reach the network, so scripts and textures need to sit beside the page.

To change when versions are kept and how many, see the [config reference](config-reference).
