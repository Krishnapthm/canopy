---
title: config reference
description: Every setting in config.toml, with its default.
---

All settings live in one file, `~/.config/canopy/config.toml`. Canopy applies a change as soon as you save it, and the Settings window writes the same file.

A fresh install lists every setting, commented out at its default. Uncomment a line to change it.

```toml
[tile]
gap = 4
corner_radius = 0

[terminal]
font_size = 14
```

A mistake never loses your other settings. A broken file keeps the last good values and shows a toast with the line and column. An unknown key shows a warning that suggests the closest real one.

`canopy config` prints this list in a terminal.

## [terminal]

| Key | Default | What it does |
| --- | --- | --- |
| `confirm_close` | unset | Ask before closing a plain terminal cell. |
| `copy_on_select` | `true` | Copy the selection when you finish dragging over text. |
| `select_modifier` | `"shift"` | Select in a mouse-reporting program with shift, alt or none (no modifier required). |
| `cursor_color` | `"cursor"` | Caret color as a theme token or #rrggbb[aa]. "cursor" follows the theme. |
| `trim_trailing_spaces` | `true` | Trim trailing spaces from copied terminal text. |
| `size` | `[100, 30]` | New expanded terminal columns and rows (20..500, 5..200). |
| `font` | unset | Terminal font where the layout leaves it unset. |
| `font_size` | unset | Terminal font size where the layout leaves it unset. |
| `font_ligatures` | `false` | Enable programming ligatures. |
| `line_height` | `1.0` | Terminal row height multiplier (0.8..2). |
| `scroll_speed` | `1.0` | Terminal scroll multiplier (0.1..5). |
| `clipboard_write` | unset | Allow terminal programs to copy text locally. |
| `scrollbars` | unset | Show terminal scrollback thumbs. |
| `minimum_contrast` | `1.0` | Terminal text contrast threshold (1..21). |

## [pane.header]

| Key | Default | What it does |
| --- | --- | --- |
| `position` | `"top"` | Expanded terminal pane header edge: top, bottom or hidden. |
| `buttons` | `"hover"` | Header controls: hover (or selected), always or never. |
| `button_list` | `["split_right", "split_down", "zoom", "close"]` | Header buttons in order: split_right, split_down, zoom, close. |
| `show_grip` | `true` | Show the grip for moving a pane or swapping tiled panes. |
| `show_status` | `true` | Show agent activity in the header. |
| `height` | `36.0` | Header height at 100% canvas zoom (20..48 px). |

## [pane.helper]

| Key | Default | What it does |
| --- | --- | --- |
| `position` | `"top"` | Preferred helper bar edge: top or bottom. |

## [pane.title]

| Key | Default | What it does |
| --- | --- | --- |
| `format` | `"{name}"` | Header name template; tokens: {name}, {program}, {title}, {cwd}, {branch}, {agent}, {status}. |
| `detail` | `"{cwd} · {branch}"` | Header detail template; accepts the same tokens as format. |

## [canvas]

| Key | Default | What it does |
| --- | --- | --- |
| `color` | unset | Canvas background; unset follows the theme. |
| `gap` | `24.0` | Cell and space gap in world pixels (0..1024). |
| `focus_border_color` | `"tint-gray"` | Selected or entered pane border color on the free canvas, as a theme token or #rrggbb[aa]. |
| `random_pane_colors` | `false` | Give each new space a random unused color, which its panes inherit. Off: new spaces are gray and panes have no color until you pick one. |
| `animate_layout` | `true` | Glide panes to their new places (tile view, splits, expanding) instead of jumping. |
| `corner_radius` | `8.0` | Pane corner radius on the free canvas in px (0..32). |
| `zoom_on_enter` | unset | Zoom the canvas to a pane when you enter it, then restore the previous view when you leave. |
| `push` | `"live"` | Move neighbours live, only on drop, or never so cells overlap (live, drop, off). |
| `space_fill` | `0.04` | Space card tint on Home (0..1). |

## [tile]

| Key | Default | What it does |
| --- | --- | --- |
| `arrangement` | `"grid"` | Initial split arrangement: grid, columns (side by side), or rows (stacked). |
| `close_dock` | `true` | Hide the Files panel when entering tile view. |
| `restore_dock` | `true` | Reopen the Files panel tab hidden on entry when leaving tile view. |
| `hide_toolbar` | `true` | Hide the floating canvas toolbar in tile view. |
| `above_status` | `true` | Stop tiled panes above the bottom status strip. |
| `corner_radius` | `0.0` | Pane corner radius in tile view in px (0..32). |
| `divider_width` | `1.0` | Divider line width in px at zero gap (0..32). |
| `divider_color` | `"border"` | Divider line color as a theme token or #rrggbb[aa]. |
| `focus_border_color` | `"tint-gray"` | Selected pane border color as a theme token or #rrggbb[aa]. |
| `animate_drop` | `true` | Slide the drop preview from one target to the next instead of jumping. |
| `drop_color` | `"#3b82f6"` | Preview color while dragging a pane over another, as a theme token or #rrggbb[aa]. |
| `dim_inactive` | `1.0` | Opacity of unselected tiled panes (0.3..1). |
| `min_pane` | `80.0` | Minimum split size when resizing in px (1..1024). |
| `split_ratio` | `0.5` | Share given to a new split pane (0.05..0.95). |
| `new_pane_cwd` | `"follow"` | Directory for a split terminal: follow the source pane or start at home. |
| `resize_step` | `40.0` | Distance moved by a pane resize shortcut in px (1..1024). |
| `focus_follows_mouse` | `false` | Select and focus a tiled pane when the pointer enters it. |
| `gap` | `0.0` | Gap between cells in tile view in world pixels (0..1024). |
| `focus_grows` | `false` | Give the selected pane more room when entering tile view with the grid arrangement. |

## [status]

| Key | Default | What it does |
| --- | --- | --- |
| `background` | `"fade"` | Status strip background on the free canvas: fade or opaque. |
| `tile_background` | `"opaque"` | Status strip background in tile view: fade or opaque. |

## [browser]

| Key | Default | What it does |
| --- | --- | --- |
| `keep_cookies` | unset | Browser pane cookies and site data: until_quit (deleted when Canopy quits or starts) or forever. |
| `open_links` | unset | Where HTTP and HTTPS links clicked in terminals open: built_in (a new browser tab) or default (the system browser). |

## [visuals]

| Key | Default | What it does |
| --- | --- | --- |
| `version_on` | `"turn"` | When a visual's working file (index.svg, .png, .html and so on) is kept as a new version: turn (when an agent's turn ends, and before a restore) or save (on every saved change Canopy sees). |
| `keep` | `50` | Versions kept per visual; the oldest are deleted after each new one (0 keeps all). |
| `gitignore` | `true` | Write .canopy/visuals/.gitignore when Canopy first opens a project's visuals, so they stay out of git. An existing one is left alone. |
| `open_live` | `"pane"` | Where an HTML visual goes live when you enter it: pane (inside its pane; Linux has no embedded web view and uses the system browser) or external (the system browser). |
| `new_version_toast` | `"away"` | Toast a visual's new version: away (only when its pane is not on screen), always or off. |

## [agents]

| Key | Default | What it does |
| --- | --- | --- |
| `open_plans` | `true` | Open supported agents' plan reviews in Canopy. |
| `plan_approve` | `"manual"` | Mode Claude continues in after Approve in a Canopy plan review: manual, accept_edits or auto. Codex keeps its own chooser. |
| `plan_revision` | `"show"` | When an agent revises an open plan: show (bring its tab forward at the first change and mark what changed), toast (a toast with a jump, changes marked) or off (only reload the text). |
| `integration` | `"auto"` | Put Canopy's skill and hooks into agent sessions started in Canopy terminals: auto or off. |
| `integration_off_for` | `[]` | Agents (programs.json keys such as "codex") that get no Canopy skill or hooks while integration is auto. |
| `missing_integration_toast` | `true` | Warn when an agent starts in a Canopy terminal without Canopy's hooks. |
| `hook_trust` | `"review"` | review: the agent asks you to trust Canopy's hooks (Codex: /hooks). bypass: Canopy passes the agent's trust-bypass flag to sessions it starts, for Codex --dangerously-bypass-hook-trust, so Codex runs Canopy's hooks without asking. |

## [app]

| Key | Default | What it does |
| --- | --- | --- |
| `zoom` | `1.0` | Whole app scale (0.5..3). |
| `run_in_background` | unset | On macOS, keep a Canopy Dock tile after Quit while terminals run. The menu bar icon shows whenever Canopy is open. |
| `desktop_notifications` | `true` | Show desktop notifications (macOS, and Linux through notify-send) for agent alerts when Canopy is in the background. |
| `sounds` | `{ enabled = true }` | Attention sounds: enabled, done and blocked file overrides. |
| `core` | unset | Core binary override, read at startup. |
| `ui_font` | unset | Panel font where the layout leaves it unset. |
| `option_as_alt` | unset | macOS Option behavior: auto, off, on, left, right. |

## [quick_commands]

| Key | Default | What it does |
| --- | --- | --- |
| `menu_bar` | `"auto"` | macOS menu bar list of global commands: auto (a section up to submenu_after commands, a submenu above), section, submenu or off. |
| `submenu_after` | `2` | With menu_bar auto, the most commands listed directly in the menu before they move into a submenu (0..20). |
| `running_dot` | `"both"` | Where a small dot shows while any command runs: both (the top bar button and the macOS menu bar icon), top_bar, menu_bar or off. A red dot for a failed run always shows. |
| `pulse` | `true` | Slowly pulse the dot of a running command in the dropdown and the menu bar. |
| `finish_toast` | `true` | Show a toast when a command finishes cleanly while its output is out of view. A failure always toasts. |

## [orchestrator]

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `true` | Let an orchestrator agent control the canvas: the orchestrator role, pane list and the permission tiers. Off: agents run commands unchecked, except the ones only you can run, and the role cannot be set. |
| `confirm` | `"destructive"` | When the orchestrator's actions ask you first: destructive (close, stop and exit), always (every change) or never, which covers ending agents and terminals. Guarded settings (the orchestrator, agents, brain, memory, updates, trace, routing, connectors and voice sections, and browser.keep_cookies) and writes to rules, instructions and memory always ask. |
| `allow` | `[]` | Kinds of thing the orchestrator does without asking, added by Always allow: command names such as "agent.stop", chat actions such as "stop", or one setting's changes such as "config.set:canvas.gap". Remove an entry to be asked again. |
| `ask_wait` | `90` | Seconds the command of an agent that asked you something waits for your answer (0..600). After that the answer is typed into its terminal. Keep it under the agent's own command timeout. |
| `recent_lines` | `20` | Lines of recent output `canopy pane list` shows for each terminal (0..200). |
| `max_helpers` | `4` | Most helper agents the orchestrator may keep running at once (1..32). |
| `agent_messages` | `"wake"` | What a message an agent sends to the orchestrator does: wake (it answers now), queue (it is read with your next message) or off (refused). |
| `agent_turns` | `10` | Most turns agents and follow-ups may start in a row with no message from you (1..50). Later ones wait for you, so agents cannot keep each other busy. |
| `follow_space` | `true` | The orchestrator chat follows the active space's project thread. Off: it stays on the project you pick. |
| `side` | `"right"` | The window edge the orchestrator stands at: right or left. |
| `width` | `420.0` | Width of the orchestrator in pixels until you drag its edge (320..900). |
| `notify` | `"away"` | When the orchestrator notifies you that it finished, asks something, needs your approval or failed: away (only while you are not looking at it), always or never. |
| `after_action` | `"quiet"` | What happens after the orchestrator changes the canvas: quiet (the turn ends and the chat shows one line) or reply (the model says something too, which costs one more model call). It always replies when something failed. |
| `warm` | `"chat"` | When the orchestrator's agent process runs: chat (from the time the chat opens until a few minutes after it closes), app (as long as Canopy runs) or message (started by your first message). No tokens are used before you write. |
| `helper_mode` | `"auto"` | How helpers the orchestrator starts handle permissions: auto (the agent's own automatic mode), ask (it asks in its terminal) or bypass (it never asks). Agents without such a flag in programs.json keep their own default. |
| `instructions` | `true` | Give the orchestrator your own instructions from the orchestrator folder in Canopy's home: rules.md, and the files in instructions/. Off: it reads neither. |
| `inherit` | `"none"` | What the orchestrator's agent loads besides Canopy's own tools: none, project (the project's instructions and settings) or all (your personal MCP servers, plugins and skills too). More of it makes every step slower and use more tokens. |

## [chat]

| Key | Default | What it does |
| --- | --- | --- |
| `trace` | `"collapsed"` | The steps of a turn in the orchestrator chat: collapsed (one line you can open), expanded or hidden. Failures and approvals always show. |
| `reasoning` | `"collapsed"` | The model's reasoning in the orchestrator chat: collapsed, expanded or hidden. |
| `markdown` | `true` | Draw the agent's markdown formatting in the orchestrator chat. Off shows the plain text. |

## [trace]

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `false` | Write a local trace file of each orchestrator turn: its model calls and tool calls with their time, tokens and errors. Canopy never sends it anywhere. |
| `content` | `false` | Also save the text of messages and tool calls in the trace files. |
| `keep_days` | `14` | Days a trace file is kept (1..365). |

## [routing]

| Key | Default | What it does |
| --- | --- | --- |
| `ask` | `"deep"` | When starting a helper asks you first because of its model: deep (only for the deep list), always or never. A model you name yourself never asks. |
| `light` | `[]` | Model ids for quick work such as lookups and small edits, best first. Write only the id: Canopy finds which installed agent or API brain has it. Canopy adds the models of your installed agents. |
| `standard` | `[]` | Model ids for normal work, best first, as in light. |
| `deep` | `[]` | Model ids for hard design and debugging, best first, as in light. |
| `light_words` | `["haiku", "luna"]` | A new model whose id holds one of these words as a whole part joins the light list. |
| `standard_words` | `["sonnet", "terra"]` | Words that put a new model in the standard list, as in light_words. |
| `deep_words` | `["opus", "sol"]` | Words that put a new model in the deep list, as in light_words. |
| `find_models` | `true` | Ask an installed agent for its models when its version changed, add new ones to the lists and say so. Costs no tokens. An id you removed is not added again. |

## [connectors]

| Key | Default | What it does |
| --- | --- | --- |
| `max_age` | `24` | Hours the list of each agent's connectors (MCP servers and apps) is used before it is read again when the orchestrator opens (1..168). |
| `hide` | `[]` | Connector names the orchestrator never sees or picks an agent for. |

## [voice]

| Key | Default | What it does |
| --- | --- | --- |
| `provider` | unset | Who turns your speech into text: openai, compatible (your own base_url) or elevenlabs. Unset: an OpenAI API brain's key is used when there is one, else the microphone button offers to set voice up. The key is in the system keychain, never here. |
| `model` | `""` | Speech to text model. Empty uses the provider's own default for live dictation. |
| `base_url` | `""` | Address of an OpenAI compatible speech server, for provider = "compatible", such as http://localhost:8000/v1. |
| `language` | `""` | Language you speak, as a code such as en or ta. Empty lets the provider detect it. |
| `send` | `"review"` | What happens to a dictated message when you stop: review (it stays in the box until you send it) or auto (it is sent). Comments always wait for you. |

## [verify]

| Key | Default | What it does |
| --- | --- | --- |
| `devices` | `"per-helper"` | How `canopy spawn --device` gets a helper its device: per-helper (a fresh simulator or browser pane each) or shared (reuse a wired one nobody holds, else open one). |
| `lease_timeout` | `300` | Seconds a helper may hold a simulator or browser pane without driving it before the lease ends (30..86400). |
| `memory_warning` | `true` | Before a new simulator boots, warn when free memory is low (under 1.5 GB) with a way to share devices instead. While low, an agent's `--device sim` spawn is refused. |

## [updates]

| Key | Default | What it does |
| --- | --- | --- |
| `check` | `true` | Once at start, ask github.com whether a newer Canopy release exists and offer it in a toast: one request, no timer, nothing sent but the request. Check for Updates in the Help menu works either way. |

## [memory]

| Key | Default | What it does |
| --- | --- | --- |
| `enabled` | `true` | Keep the orchestrator's local memory (profile, project cards, notes, journal) and load a short summary of it at session start. Off: nothing is read or written. |
| `boot_budget` | `1500` | Most tokens (estimated as characters / 4) of memory loaded at every session start (100..20000). Lowest priority parts are trimmed first. |
| `boot` | `"index"` | What the orchestrator reads of its memory at session start: index (the profile and one line per note; it looks up the rest when needed) or full (the project card and the latest journal too). |
| `review` | `"ask"` | What happens to memory changes the tidy or a helper proposes: ask (list them in review.md for you to accept or reject), auto (apply and log them) or off (drop them). |
| `tidy_model` | `""` | Model for the memory tidy. Empty uses the active brain's model; a cheaper model of the same provider is allowed. |
| `profile_cap` | `2000` | Most characters in profile.md (200..20000). A longer write is refused: condense first. |
| `project_cap` | `3000` | Most characters in one project card (200..20000). A longer write is refused: condense first. |

## [thread]

| Key | Default | What it does |
| --- | --- | --- |
| `compact_at` | `0.7` | Share of the brain's context a thread may fill before older turns are folded into the running summary (0.1..0.95). Read by the orchestrator chat. |
| `keep_turns` | `20` | Most recent turns kept word for word when a thread is compacted (1..1000). Read by the orchestrator chat. |

## [notify]

| Key | Default | What it does |
| --- | --- | --- |
| `templated` | `true` | Show the fixed, typed notifications fired by agents' own hooks (a question, a permission request, a finished turn, a usage limit, a failure). They cost no tokens. |
| `written` | `true` | Show the short notes agents send with canopy notify. |
| `max_words` | `15` | Most words a canopy notify note may have (1..50); a longer one is refused. |
| `min_interval` | `30` | Seconds a pane must wait between two notifications (0..3600); one for the same event never repeats. |
| `question` | `true` | Notify when an agent has a question for you, or sits idle waiting for you. |
| `permission` | `true` | Notify when an agent asks for your permission. |
| `finished` | `true` | Notify when an agent finishes a turn while you are elsewhere. |
| `usage` | `true` | Notify when an agent hits its usage limit. |
| `failed` | `true` | Notify when an agent stops with an error. |
| `command` | `[]` | A program and its arguments that Canopy runs for each notification, with the event as one line of JSON on its standard input. No shell, 10 seconds. Only you can set it. |

## [theme]

| Key | Default | What it does |
| --- | --- | --- |
| `appearance` | unset | Follow system appearance, or force light or dark. |
| `name` | unset | Theme name or light/dark names; unset follows the layout. |
| `colors` | unset | Theme color overrides by name. |

## [brain]

| Key | Default | What it does |
| --- | --- | --- |
| `active` | `"claude"` | The brain the orchestrator chat starts with: a profile defined under [brains], or an agent key from programs.json (claude, codex) that can run headless. A change applies on the next turn. |
| `fallback` | `["codex"]` | Brains offered, in order, when the active one fails or hits its limit. The active brain is skipped if listed. |
| `switch` | `"ask"` | When the active brain fails or hits its limit: ask (offer the fallback), auto (switch to the first fallback and say so) or off (only report it). |
| `models_last` | `["fable"]` | Models listed at the bottom of the chat's model menu, below every brain's: any whose id or name contains one of these words. The default keeps Fable last, as it runs on usage credits only. [] keeps the lists' own order. |
| `list_models` | `true` | Ask each API brain's endpoint (the base_url you configured) for its models when the chat opens, when the brain changes and after a key is saved or removed. Off lists only the profile's model. |

## keys

Shortcuts live in `[keys.<section>]` tables. Each table changes only the keys you name and keeps every other shipped binding, so an update can still add new shortcuts for you. The default keys are listed on the [keys](keys) page, and Settings > Shortcuts edits this part of the file for you.

```toml
[keys.global]
"cmd-d" = "pane.split:right"        # bind a key to a command
"cmd-shift-d" = ""                  # unbind a shipped key
"cmd-alt-r" = { command = "layout.resize", args = { id = "sidebar", px = 240 } }

[keys.terminal]
"ctrl-left" = "send:\u001bb"        # type text into the terminal
"cmd-k" = "terminal"                # let the program have the key
```

| Section | Where its keys apply |
| --- | --- |
| `global` | the whole window |
| `terminal` | a focused terminal |
| `canvas-mode` | the canvas when no pane is entered, single keys only (no sequences) |
| `"layout:<name>"` | while that layout is shown, for example `"layout:main"` |
| `"mod:<name>"` | while that mod has focus |

An action is a command with its first argument after a colon (`pane.split:right`), a table with `command` and `args`, `send:<text>`, a mod command (`<mod>.<command>`), or `terminal`. Run `canopy commands` to list every command.

## brain profiles

`[brain]` (above) names the active brain. Each `[brains.<name>]` table defines a profile that `active` and `fallback` can name. A name without a table is an agent from `programs.json` that can run headless: `claude` and `codex`.

```toml
[brain]
active = "fast"
fallback = ["claude", "codex"]

[brains.fast]
kind = "cli"
program = "claude"
model = "sonnet"
effort = "low"
```

| Key | Values | What it does |
| --- | --- | --- |
| `kind` | `"cli"` (default), `"api"` | `cli` runs an installed agent CLI in its headless mode. `api` talks to a model endpoint over HTTP with Canopy's own loop. |
| `program` | a `programs.json` key | The agent a `cli` profile runs. Defaults to the profile's name. |
| `model` | text | The model. For `cli`, empty uses the CLI's default and the chat header lists the CLI's own models. For `api`, the model name the endpoint expects (required). |
| `effort` | text | The effort. Empty uses the CLI's default. The chat header lists the CLI's own effort names. |
| `context_window` | tokens, 1000 to 10000000 | `api` profiles only: how much the model can hold, so older turns are folded in time. Unset assumes 128000, or 200000 for Anthropic. Set it to what a local server was started with. |
| `base_url` | URL | `api` profiles only: the endpoint, cloud or on this machine. A host ending in `anthropic.com` speaks Anthropic Messages; any other URL speaks OpenAI chat completions. See [models](models#add). |

An `api` profile has no key in config.toml. If the endpoint wants one, set it from the + menu in the chat's input: it goes to your system keychain.

A mistake in a profile shows an error toast with the profile's name and keeps the last good settings. See [models](models).
