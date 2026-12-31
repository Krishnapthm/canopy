---
title: browser
description: See your app beside the agent building it, and point at what's wrong.
---

A browser pane keeps web pages right next to your agents. Put your dev server on the canvas and watch changes land.

## open

Click **+** in the tab row, choose **Browser**, type `localhost:3000` and press `Enter`. The page opens as a tab. **Add to canvas** places it with your other panes, and **Open as tab** brings it back. The page keeps running either way.

The header is the same in a tab, on the canvas and popped out. When it's narrow, the buttons that don't fit are in the **⋯** menu.

Each pane is one page. A link that asks for a new window opens next to it.

Double-click the page to use it. Click outside, or press `Cmd+Esc`, to rest it as a snapshot, which keeps the canvas fast. `Cmd`-click a link in a terminal to open it here.

## annotate

Click **Annotate**, then:

1. Click an element, or drag over an area, and type your note.
2. Check the number beside **Send all**. It's the pane number of the agent that gets your notes. Click it to pick another agent.
3. Click **Send all**.

Your agent gets the note, the address, the element and a marked-up picture. **Pen**, **Box** and **Text** let you draw on the page too. Scroll to move through the page, hold `Space` to click around in it, and press `Esc` to leave.

Comments stay where you put them. They scroll with the page and are still there after you stop annotating or load it again. The **comments** button beside **Annotate** hides and shows them, along with the agent's number and **Send all**.

![A browser pane in annotate mode with a comment on a button](shots/annotate-web)

## agents

An agent can open a page beside itself, then check its own work:

```sh
canopy pane new browser localhost:3000 --wire
canopy pane read p2   # title and text of the page
canopy pane shot p2   # a screenshot
```

To stop other agents from steering it, one agent can run `canopy pane lease p2`. You can always take it back with the lock button.

## limits

- Downloads are blocked.
- Cookies are cleared when you quit. Change **Keep cookies** to **Forever** in the **⋯** menu to stay signed in (macOS 14 or later).
- Local files open too. If styles or images are missing, choose **⋯** > **Allow folder assets…**.
- `Cmd+Option+I` opens Web Inspector.

## config

`[browser]` in `config.toml`:

<!-- settings: browser -->

| Key | Default | What it does |
| --- | --- | --- |
| `keep_cookies` | `"until_quit"` | Browser pane cookies and site data: until_quit (deleted when Canopy quits or starts) or forever. |
| `open_links` | `"built_in"` | Where HTTP and HTTPS links clicked in terminals open: built_in (a new browser tab) or default (the system browser). |
| `show_comments` | `true` | Keep your comments drawn on a page after annotating stops. The comments button beside Annotate writes it. |

<!-- /settings -->
