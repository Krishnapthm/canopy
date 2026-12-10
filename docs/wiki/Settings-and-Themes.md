# Settings and Themes

Canopy has two places for preferences. The **Settings** window covers the common ones: appearance, themes, sounds and shortcuts. Everything else, such as canvas spacing or terminal sizes, lives in `settings.json` in your app home, which you (or an agent) can edit directly. Both apply changes immediately.

## Open settings

On macOS, choose **Settings** in the **Canopy** menu or press **Cmd+,**.
On Linux, choose **Settings** in the [Main Menu](Linux-Desktop) or press **Ctrl+,**.
On Windows, press **Ctrl+,**.
Changes save immediately.

![The Settings window](images/settings-and-themes-1.png)

Use **Settings** > **Shortcuts** to [change shortcuts](Keys-and-Mouse).

## Edit settings.json

1. Open `settings.json` in your [app home](Files-and-Folders).
2. Edit the JSON.
3. Save the file.

Changes apply live, except `core`, which takes effect at the next start.
Run this command for every setting, its default and its explanation:

```sh
canopy config
```

See [Canvas](Canvas) and [Terminals](Terminals) for their settings.

## Quit and Keep Terminals Running

terminals and agents run in [herdr-core](herdr-core), a separate process. quitting Canopy closes its windows and leaves that work running. open Canopy again to return to those terminals.

by default, Quit ends the app and nothing but the core stays running. to stop the core too, quit Canopy and run `hc server stop` from another terminal app using the same core session.

on macOS, you can turn on **Run in Background** in **Settings** > **Look** > **App**. after you quit with live terminals, the Dock tile shows how many are running. click the tile or choose **Open Canopy** from its menu to reopen your windows. the tile goes away when the last terminal stops or the core exits.

with **Run in Background** on, to stop the core and every terminal and agent in it, open the background tile's menu, choose **Quit Completely**, and confirm. the Dock's regular **Quit** removes the tile and leaves the core running.

while Canopy is open, **Run in Background** shows its menu bar icon. choose **Open Canopy** to bring the window forward or **Quit Canopy** to exit the app.

With **Run in Background** on, open the Canopy menu bar icon to see how much of each plan limit your installed agents have used. Each agent gets a section headed by its name, with a row per limit, such as **5-hour limit** and **Weekly limit**: the percentage used, how long until it resets (`36% · Resets 3h`) and a bar. **Refresh** below the limits rereads every agent's limits; macOS closes a menu when you pick an item, so Canopy opens it again with the new readings. On macOS 14 and later its tag says when the newest reading was taken (`Updated just now`). The Canvas [Usage button](Canvas#check-agent-usage) shows the same layout on all platforms.

Claude reports its limits only to its status line, so Canopy sets the status line in `~/.claude/settings.json` (or `settings.json` in the first directory in `CLAUDE_CONFIG_DIR`) when it starts. That covers every Claude session, inside Canopy or not. Canopy's status line saves the limits locally, then runs your previous status-line command with the same input, so your status line looks as before. Project status-line settings still take precedence. Limits appear after your next Claude reply, and only for subscription plans: an API key has none.

set `run_in_background` to `true` in `settings.json`, or turn on **Run in Background** in **Settings** > **Look** > **App**, to add the menu bar icon and keep the Dock tile after Quit. it is off by default.

## Alerts

Use **Settings** > **Alerts** to control how Canopy gets your attention while agents work. **Desktop notifications** is on by default in the macOS app. In `settings.json`, set `desktop_notifications` to `false` to turn it off. **Play sounds** controls Canopy's alert sounds independently.

Click **Notification style** to open macOS notification settings. Choose **Banners** for notifications that disappear automatically or **Alerts** for notifications that stay until you dismiss them.

To include an agent's message, enable terminal notifications in that agent's own settings. See [Agents](Agents#know-when-an-agent-needs-you) for when Canopy alerts you and where a click takes you.

## Browser

Open **Settings** > **Look** and scroll to **Browser**. The same settings are available in `settings.json`.

| Setting | Values |
|---|---|
| `browser_keep_cookies` | `until_quit` (default) clears cookies and site data at quit and on the next start. `forever` keeps them. |
| `browser_open_links` | `built_in` (initial setting) opens HTTP and HTTPS links clicked in terminals in a new browser tab. `default` opens them in the system browser. |

See [Cookies and site data](Browser-Pane#cookies-and-site-data) for data controls and [Links from terminals](Browser-Pane#links-from-terminals) for where new tabs open.

## Themes

1. Select **Look** in **Settings**.
2. Select **System**, **Light** or **Dark** under **Appearance**.
3. Click a theme under **Dark** or **Light**.

Each layout keeps its own light and dark theme. Terminal programs that support color scheme reports can follow the terminal background when the theme changes. Programs with a fixed theme keep their own choice.
**Canopy Vivid Dark** and **Canopy Vivid Light** are the defaults. They use stronger pane and wire colors, clearer focus rings, and more distinct colors for terminal output, code, diffs and plan review. To use the original Canopy colors, choose **Canopy Dark** or **Canopy Light**. Layouts with a saved theme keep that choice.

The other built-in presets are **graphite**, **paper**, **ink** and **moss**. The older names `herdr-dark` and `herdr-light` still select graphite and paper.

Canopy keeps personal theme files in `themes/` in the app home.

Code in the Source editor takes its colors from the theme. A theme file can set them in `colors` with `syntax-keyword`, `syntax-string`, `syntax-comment`, `syntax-function`, `syntax-type`, `syntax-number` and `syntax-constant`. Colors a theme leaves out follow its ANSI palette, so older themes keep their look.

The Changes pane uses `diff-added` and `diff-removed` for row backgrounds. If a theme leaves them out, Canopy makes translucent fills from ANSI green and red. Plan review uses `plan-selection` for selected text, `plan-comment` for saved comment highlights and `plan-underline` for their underlines.

The Files panel and its tabs in the top strip use `page`. A theme sets it in `colors` to give the panel its own shade, such as `"page": "#262626"` in Canopy Dark, a step lighter than its `#1E1E1E` canvas. Without it, the panel takes the lighter of `canvas` and `surface`. If either color is invalid, Canopy uses the palette's default for that color when choosing the page shade.

```json
{
  "colors": { "syntax-keyword": "#C792EA", "syntax-string": "#A5E075" }
}
```

## Errors in settings files

- **Invalid JSON:** A toast names the file, line and column. Canopy keeps the last good values for `settings.json`, `keys.json` and `programs.json`.
- **Invalid range:** A rejected value in `settings.json` raises an error toast. Canopy keeps the last good settings.
- **Unknown setting:** A warning toast names the key and may suggest a correction. The rest of `settings.json` still applies.
- **Retired setting:** Settings Canopy no longer reads load without a warning, so an older `settings.json` keeps working. `canvas_resize_terminals` is one: a terminal's grid now always refits when you resize its pane and never changes when you zoom (see [Terminals](Terminals)).

Errors appear in `settings.error`, `keys.error` or `programs.error` in the app home.
Correct the file and save it. A successful reload removes its `.error` file.
