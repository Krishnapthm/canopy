---
title: browser previews
description: A web page beside your agents that you and they can read, mark up and comment on.
---

A browser pane is one web page that sits beside your agents, in a tab or on the canvas. Moving it between the two keeps the same page, and canopy saves its address with the [space](spaces).

## opening a page

Click **+** in the tab row, choose **Browser**, type `localhost:3000` and press `Enter`. The page opens as a tab. **Add to canvas** places it with your other panes, and **Open as tab** brings it back. [Tabs and side panels](tabs) covers moving panes between the two. `Cmd`-click a link in a terminal to open it in a browser pane too.

Each pane is one page. A link that asks for a new window opens next to it.

The header is the same in a tab, on the canvas and popped out. When it's narrow, the buttons that don't fit are in the **⋯** menu, which also has viewport sizes, **Copy link** and **Save screenshot**.

## using the page or resting it

In a tab, click the page to use it. On the canvas, double-click it. Click outside, or press `Cmd+Esc`, and a page on the canvas rests as a snapshot, which keeps the canvas fast. A resting page keeps running, and canopy tells you if it plays media where you can't see it.

## commenting on a page

After you click **Annotate**, these tools are available.

1. Click an element, or drag over an area, and type your note.
2. Check the number beside **Send all**. It's the pane number of the agent that gets your notes. Click it to pick another agent.
3. Click **Send all**.

Your agent gets the note, the address, the element and a marked-up picture. **Pen**, **Box** and **Text** let you draw on the page too. Scroll to move through the page, hold `Space` to click around in it, and press `Esc` to leave.

canopy stores your comments itself, by the page's address, not in the page or your project. They scroll with the page and are still there after you stop annotating or load it again. The **comments** button beside **Annotate** hides and shows them, along with the agent's number and **Send all**.

![A browser pane in annotate mode, with a comment being written on the Update card button and Send all below](shots/annotate-web)

## what agents can do with a page

An agent can open a page beside itself, then check its own work.

```sh
canopy pane new browser localhost:3000 --wire
canopy pane read p2   # title and text of the page
canopy pane shot p2   # a screenshot
```

To stop other agents from steering it, one agent can run `canopy pane lease p2`. You can always take it back with the lock button.

## what the pane keeps and blocks

- Downloads are blocked.
- Cookies are cleared when you quit. Choose **Forever** under **Keep cookies** in the **⋯** menu to stay signed in (macOS 14 or later).
- **Clear browsing data** in the same menu deletes cookies, storage and cache for every browser pane, after asking.
- Local HTML files open too. If styles or images are missing, choose **⋯** > **Allow folder assets…**.
- `Cmd+Option+I` opens Web Inspector.

## config

These settings are under `[browser]` in `config.toml`.

<!-- settings: browser -->

| Key | Default | What it does |
| --- | --- | --- |
| `keep_cookies` | `"until_quit"` | Browser pane cookies and site data: until_quit (deleted when Canopy quits or starts) or forever. |
| `open_links` | `"built_in"` | Where HTTP and HTTPS links clicked in terminals open: built_in (a new browser tab) or default (the system browser). |
| `show_comments` | `true` | Keep your comments drawn on a page after annotating stops. The comments button beside Annotate writes it. |

<!-- /settings -->
