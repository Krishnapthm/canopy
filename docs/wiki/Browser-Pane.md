# Browser Pane

A browser pane keeps web pages in tabs on the canvas, right next to the agent working on it. Its main use is your own app: put the dev server beside the agent, watch changes land, and when something looks wrong, select the element and leave a comment for the agent. Browser panes run on macOS only.

Linux developers can build the opt-in [CEF browser prototype](https://github.com/Krishnapthm/canopy/tree/main/prototypes/cef-browser) to try the same live fixture on the canvas and in the Files panel. The prototype supports basic page input, including hover without entering the pane, and stays outside the standard Linux release. It renders at the window's device scale for sharper output on HiDPI displays.

## Open a page

1. Click **Browser** at the top right of the window. A **New tab** page opens in the [files panel](Files-Panel) with the address field focused.
2. Type an address such as `localhost:3000` and press Enter.

The browser opens docked in the files panel, as a tab. Choose **Move to canvas** from **⋯** to put it on the canvas with your other panes. On the canvas, **Open in panel** docks it again, and **Pin to screen** pins it to the top right corner of the window, where it stays while you pan and zoom (**Unpin** puts it back).

A bare local address like `localhost:3000` gets `http://`, and other bare hosts get `https://`.

Agents can open a browser pane too, usually wired to themselves. A pane an agent opens lands on the canvas beside it:

```sh
canopy pane new browser localhost:3000 --wire
canopy pane new browser localhost:3000 --place panel  # a tab in the files panel instead
canopy pane open p2 http://localhost:3000/pricing  # point an existing pane at another page
```

Both commands wait until the page has loaded and print its address and title. If you navigate the same tab again while an open is waiting, Canopy cancels the earlier reply. A failed load returns WebKit's error, or a timeout after 15 seconds.

`canopy pane open` also makes the new address the pane's **Home**.

## Open a local file

Enter an absolute path such as `/work/demo/index.html` or a local `file:` URL in
the address field. To pick HTML in a new tab, choose **⋯** > **Open HTML file…**.
You can also right-click a file in the [Files panel](Files-Panel) and choose
**Open in Canopy browser**. Unsupported schemes and file formats show a toast.

WebKit can read only the opened file by default. If styles, scripts or images
are missing, choose **⋯** > **Allow folder assets…** and pick a folder containing
both the file and its assets. This grant lasts for the current file in that tab
until you close the tab, navigate to a different address or quit. Local pages
load their assets from disk and block network resources. The blocking rules are
in place before the file loads. Canopy compiles them once into
`<app home>/browser/content-rules` and reuses them for every local page after that.
To follow a link to another page, enter its address yourself.

The browser opens any file WebKit can display, including HTML, SVG, text, PDF
and images. If WebKit cannot display a format, Canopy shows a toast and blocks
the download. The native picker shows only HTML files. Commands also take local
targets:

```sh
canopy pane new browser ./dist/index.html
canopy pane open p2 file:///work/demo/index.html
```


## Tabs

Click **New tab** (the plus button) in the browser pane's header to open an empty
tab and focus its address field. Click a tab to switch to it, click its
**Close tab** button (shown on the selected tab and when you hover another) or
middle-click it to close it. Right-click a tab for **Open in** your browser and
**Close tab**. `Cmd+W` also closes the active tab of the selected browser pane,
the one in the Files panel when you last clicked there, or the browser in the focused pop-out.

Browser tabs look like the Files panel tabs, in the panel, on the canvas and in a
pop-out window. As in Chrome, tabs sit a little below the top of their strip with
small gaps between them, and the active tab shares its color with the row below
it, so it flows into the address row. Tabs are up to 180 px wide
and shrink evenly, to 96 px, as more open. When more tabs are open than fit, scroll the
strip sideways (a plain mouse wheel works too) and a new or selected tab scrolls into view. On the canvas, a pane you have not entered passes a vertical wheel to the canvas, so enter the pane first; horizontal scrolling always works. Each shows a
globe and its title: Canopy never loads a page's own icon, because that would be a
request outside the page.

Closing the active tab selects the tab to its left, or the next tab when the
first tab closes. Closing the last tab closes the browser pane wherever it is open.
Each tab keeps its own address and page history while its view is open.

## Links from terminals

Hold `Cmd` and click an HTTP or HTTPS link in a terminal. With **Open links**
set to **Built-in browser** (`built_in`), the link opens in a new tab in the
browser pane you used last in the current place. If that pane is unavailable, Canopy opens a browser pane
beside the terminal, or centers it when the terminal is off the canvas.
Choose **Default browser** (`default`) to open links in your system browser.
See [Settings and Themes](Settings-and-Themes#browser).

## Use the page

A browser pane is either resting or live:

- **Resting**, it shows a snapshot of the page. This keeps the canvas fast when you have several browsers open.
- **Click the page** to make it live. Scroll, click and type as in any browser. The page stays live while you pan, zoom or resize the pane. The canvas clips the page at its edges, and panes, helper bars and menus in front of the page remain visible and clickable.
- **Pinch the page** to magnify it while you're working in it on the canvas, in the Files panel or in a pop-out. An unentered browser pane passes the pinch to the [canvas](Canvas).
- **Click outside the pane** to rest the page and take a fresh snapshot.

A canvas browser in **Responsive** mode uses the pane's width and height at 100% canvas zoom as its CSS viewport. With a fixed **Viewport** preset, it uses the preset's size. On macOS, canvas zoom scales the frame around the viewport, so line breaks and responsive breakpoints stay put while you zoom. Resizing the pane can change a responsive layout.

A resting page scales its snapshot during zoom and refreshes it after a zoom-in of more than 5%. Choosing another **Viewport** refits the page and refreshes its snapshot. The Linux CEF prototype still resizes its page with the canvas.

## The header

A browser pane's header has two rows. The pop-out window draws the same header.

**Row 1** holds the tabs and window controls, left to right:

- The tab list and **New tab**.
- **Connect**, which starts a wire, and **⋯**, the menu below.
- **Pop out**, **Expand** and **Close** (see below). In the pop-out, **Close** brings the page back, and **Pop out** and **Expand** are not shown. Its menu has no Viewport rows: the page fills the window.

**Row 2** holds navigation:

- **Back**, **Forward** and **Reload**.
- The **address field**. Type an address and press Enter to open it (`localhost:3000` gets `http://`); this also sets the pane's **Home**. Press Escape to put the current address back. While you are not typing, the field follows the page.
- **Annotate** (`canvas.browser_annotate`), a button with its label that starts annotating the page.

Drag the pane by the empty part of row 1. A docked browser shows its web tabs along the top of the Files panel, with the address field and **Annotate** below. Click **Close** in the header or choose **Close browser pane** from **⋯** to close the whole pane. Choose **Expand panel** to fill the window.

### The ⋯ menu

The menu is as tall as its rows, up to the window. In a short window it scrolls instead of cutting rows off, and it stays over the page while you scroll it. A click outside it, Escape, resizing the window or panning or zooming the canvas closes it, even when the click lands on the page.

| Item | What it does |
|---|---|
| **Open in** *your browser* | Opens the current address in your system browser (the app that opens `https` links, or **Open in default browser** if Canopy cannot tell). |
| **Copy link** | Copies the address and shows a toast. |
| **Save screenshot** | Saves the page to `<temp>/canopy/<pane>.png` and shows the path in a toast. |
| **Open HTML file…** | Opens a native picker for an `.html` or `.htm` file and opens it in a new tab. |
| **Allow folder assets…** | For an open local file, asks you to pick a folder whose assets the page can load. |
| **Home** | Goes to the pane’s first address or the one last set with `canopy pane open`. |
| **Move to canvas**, **Open in panel** | Moves the pane between the Files panel and the canvas. |
| **Pin to screen**, **Unpin** | Holds a canvas pane at the top right of the window or returns it to the canvas. |
| **Viewport** | Choose **Responsive**, **1280 × 800**, **1024 × 768**, **Mobile 375 × 812**, or **Tablet 768 × 1024**. A check marks the saved choice. Responsive pages reflow as the pane resizes. Each fixed size sets the page's CSS viewport and scales it to fit, centered in the pane. A page that loads for the first time on a fixed size starts at that size, with no reflow once it is laid out. |
| **Links** | **Open links in built-in browser**: checked, links clicked in terminals open in a browser tab; unchecked, in your system browser. The same as the **Open links** setting. |
| **Keep cookies** | Choose **Until quit** or **Forever**. A check marks the current choice. |
| **Clear browsing data** | After a confirmation, deletes the cookies, storage and cache of every browser pane. In a pop-out, the confirmation is a sheet on that window, on every platform. |

### Expand

**Expand** makes the page live and fills the whole canvas area with it, at 100% zoom. The top strip gets a tab for it, right after its space's tab (after Home for a pane on Home), with the page title and a close button. Nothing else on the canvas is drawn meanwhile. **Collapse** with the tab's close button, the same command again, Escape (when the canvas has the keyboard, not the page), a click on any space tab or Home, or by closing the pane. The page then rests in its pane as usual.

### Pop out

**Pop out** moves the whole pane into its own window: every tab, not just the active one. The window has the same header and a title bar drawn around the traffic lights; drag it by the empty part of row 1. Its size is the pane's size at 100% zoom, at least 640 × 480. The pane shows "Popped out" and a **Bring back** button.

Tabs, Back, Forward, Reload, the address field, the ⋯ menu and the Web Inspector all work on the window's pages. The ⋯ menu opens over the page, which stays visible around it. Sign-ins carry over, because the pane and the window share one website data store. The window annotates the same way the pane does.

**Bring back** (the pane's button, the window's **Close**, or its red traffic light) destroys the window's pages and puts the pane back with the same tabs and addresses. Pages load again when you click them. Closing the last tab closes both the pane and its window.

## Cookies and site data

Browser panes and pop-outs share a website data store on disk for this Canopy home, and local files use it too, so their storage follows **Keep cookies** like any site. Persistent cookies need macOS 14 or later. Before macOS 14, web pages use a private store that keeps nothing, and local files use WebKit's default store for Canopy.

- **Keep cookies: Until quit** (default) deletes the store when Canopy quits and again on the next start, including after a crash. A start skips that second deletion when no browser pane has opened since the last one succeeded, so Canopy doesn't load WebKit until you open a browser pane.
- **Keep cookies: Forever** keeps the store across restarts.
- **Clear browsing data** clears cookies, site storage and cache now, including in pop-outs. Sites will ask you to sign in again.

Change **Keep cookies** from a browser pane's **⋯** menu or under **Browser** in **Settings** > **Look**.

## Web Inspector

Select a browser pane and press `Ctrl+Shift+I` or `Cmd+Option+I` to open Web Inspector in its own window. Canopy grows the pane to a usable size and centers it at 100% zoom, or zooms out enough to fit a smaller canvas. Pinned panes stay where they are. On a popped-out pane it opens beside the window, which does not move.

If this version of WebKit cannot detach the inspector, it stays docked.

## Closing a page

Closing a pane, or the space it lives in, stops its page: media is paused and the page is unloaded.

A page you rested keeps running out of sight, so a video can keep playing. When a resting page that is off screen (panned away, or in another space) still has audio or video playing, Canopy shows a toast, "*page* is still playing", with a jump action that goes to the pane. It shows once, until you click the page again.

## Annotate

Use **Annotate** when a layout bug is easier to point at than describe. Canopy freezes a still of the page while you select an element, mark a region or draw on the page. The same control is available in the Files panel and in a popped-out browser window.

The bar sits at the bottom of the still:

| Tool | What it does |
|---|---|
| **Select** | Hover to see the element under the pointer. Click it to open a shared comment card, drag across text to select a text region, or drag elsewhere to comment on an area. |
| **Pen** | Draws freehand on the still. |
| **Box** | Draws a rectangle. |
| **Text** | Click, type a label, then press `Enter`. The label is drawn into the still Canopy attaches, in the same color. |

Choose a page element or region to open the shared comment card. Type a note and press `Enter` to add it. The card's buttons delete the comment or send it by itself. Click **Choose agent** in the bar to pick a running agent from a menu, then **Send all** to send the saved comments. Each agent shows its own icon, in the menu and on the button once chosen. Agents wired to the pane come first under **Wired**, then other running agents; when exactly one agent is available, it uses that agent automatically. Comments survive closing the still and reopening **Annotate**.

The page remains available while you work. Hold `Space` to temporarily interact with it, then release to capture an updated still. The annotation bar sits inside the pane, over its bottom edge. Click the **Pen**, **Box** or **Text** icon to select it. Click the selected icon again or right-click it to open its options. The menu shows color swatches and, for Pen and Box, samples of each stroke width. `Cmd+Z` and `Shift+Cmd+Z` undo and redo those marks. Press `Esc` or click the close control to leave annotation mode. The comments remain with the pane until sent or deleted.

When you send a comment, Canopy attaches the annotated still and formats its URL and element or region anchor with your note. See [Comments](Comments) for the message shape and delivery behavior.

Run `canvas.browser_pick` to start annotating with **Select** already on. It is the same tool, so there is no separate picker.

### Element anchors

An element comment records the page URL, its selector and its rectangle in the page. The annotated still gives the agent the visual context. Canopy renders page content as untrusted text and does not treat it as markup or commands.

## What agents can do with a browser pane

An agent wired to a browser pane can check its own work without asking you to look:

```sh
canopy pane read p2   # the URL, title and text of the page
canopy pane shot p2   # a PNG screenshot of the page
```

Reading an empty pane returns `New tab`. When the pane has a URL, both commands wait for the current load for up to 15 seconds and work even when the pane is off screen. See [Let Agents Show You](Let-Agents-Show-You#show-me-the-running-app).

## Privacy

Browser panes are built for local development, and they keep to themselves:

- New tab is drawn by Canopy. The browser loads a page when you or an agent opens an address.
- Downloads are blocked. Website content cannot open files on your disk. Local files open with [scoped read access](#open-a-local-file).
- Links that ask for a new window open in the same pane.
- Annotate reads each element's React source through a bundled copy of an open-source tool. Canopy initializes it when you first select an element, with its telemetry and its own toolbar turned off, and its version check, open-file link and web font import removed.
- Canopy keeps the last snapshot of each tab in `<app home>/browser/<pane>-<tab>.png` so the canvas can draw it after a restart. Closing the tab or pane deletes the snapshot.

See [Security and Privacy](Security-and-Privacy) for the app as a whole.

## Lease a browser to one agent

An agent can hold a browser pane with `canopy pane lease p2`. While it does, other agents are refused the commands that change the page (`canopy pane open`, new, closed and selected tabs, back, forward, reload, home and viewport changes); `read` and `shot` still work, and you and the orchestrator are never refused. Click the lock button (`Held by <name>: Release`) on the pane's helper bar to take it back. `canopy spawn --device browser[:<url>]` gives a helper its own browser, already leased to it. See [Verification](Verification).

## Troubleshooting

- **The page is blank or did not load.** Check that the server is running, then click **Reload**.
- **The agent needs component source details.** A browser comment records the element selector and attaches the annotated still. Include the component path in your note when the selector is not enough.

## See also

- [Point Agents at Things](Point-Agents-at-Things#a-complete-loop-fix-a-ui-bug): the full fix-a-UI-bug loop.
- [Agent Pane Commands](Agent-Pane-Commands): every `canopy pane` verb.
