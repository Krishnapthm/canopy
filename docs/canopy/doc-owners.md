# Wiki map

Which page owns which facts, so each fact is stated in full in one place. Other
pages may restate a fact in a sentence to save the reader a click, using the
same values, and link here for the rest. The style is in
[doc-style.md](doc-style.md).

When you change a feature, update its owner page. When you add a feature, give
it an owner here and list the page in `docs/wiki/_Sidebar.md`.

## Get started

| Page | Type | Owns |
|---|---|---|
| Home | Landing | What Canopy is, who it is for, where to start. |
| Quick-Start | Tutorial | The first-run path: welcome, first space, an agent, teaching agents Canopy, a second agent, a wire, a quote. |
| Concepts | Concept | The mental model: spaces, canvas, panes, canvas mode, agent states, wires, quotes, helpers, herdr-core, layouts and mods. |

## Guides

| Page | Owns |
|---|---|
| Pair-Agents | Two agents working as writer and reviewer through a wire. |
| Point-Agents-at-Things | Quoting from every pane kind, end to end, and what the agent receives. |
| Let-Agents-Show-You | Agents opening, reading and photographing panes: dev servers, files, simulators. |
| Delegate-to-Helpers | Visible helpers (`canopy spawn`) and in-process sub-agents, as a workflow. |
| Parallel-Branches | Worktree spaces for agents working on separate branches. |

Guides tell the story and link to feature pages for each control.

## Using Canopy

| Page | Owns | Sources |
|---|---|---|
| Canvas | Pan, zoom, selection, moving, Arrange, tile view, focus fit, sync input, canvas settings. | `src/canvas.rs`, `src/canophy/`, `src/window/canvas_view*` |
| Spaces | Spaces, Home, the top strip, switching, worktree dialogs. | `defaults/mods/space-new`, `spaces`, `worktree` |
| Panes | Pane kinds, opening, closing rules, stacking, pane IDs, what `canvas.json` keeps. | `src/panes.rs` |
| Toolbar-and-Helper-Bar | Toolbar buttons and the shared helper bar. | `defaults/mods/toolbar`, `helper_bar.rs` |
| Quick-Commands | Saved commands, the top-right pill and dropdown, headless command terminals, quick-commands.json. | `defaults/mods/quick-commands`, `src/quick_command.rs` |
| Terminals | Terminal panes: expand, enter, rename, pop out, text zoom, restored shells. | `src/window/canvas_view*` |
| Agents | Starting agents, agent states and notifications, the status bar's agent chips, `programs.json`, which agents Canopy integrates with. | `defaults/programs.json`, `defaults/mods/workspace-status` |
| Notifications | Typed hook notifications, `canopy notify` notes, one-per-event rules, `[notify]` settings, desktop banners. | `src/notice.rs`, `defaults/programs.json` |
| Sub-Agents | Helper and in-process sub-agent panes, the spawn task sentence, clearing. | `src/wire.rs`, `src/subs.rs` |
| Wiring | Drawing and removing wires, `canopy wire`, `hc` messaging commands, the wire hook. | `src/wire.rs`, `wire_view.rs` |
| Memory | The orchestrator's memory folder, its caps, L0 and L1 loading, redaction, forgetting, helper scratch, tidy and review, the Memory tab, thread compaction, `canopy memory`, the `memory.*` and `thread.*` settings. | `src/memory.rs`, `src/memory/`, `defaults/mods/memory` |
| Quotes | The quote menu and quote formats. | `defaults/mods/quote`, `canvas_view.rs` `format_quote` |
| Comments | Typed anchors, comment persistence, revisions, message formatting and prompt delivery, including mod access. | `src/comments.rs`, `src/mods.rs`, `defaults/canopy.d.ts`, `src/window/canvas_view.rs` |
| Plan-Review | Automatic plan tabs, the review setting, approval and request changes. | `src/plan_review.rs`, `src/window/canvas_view.rs` |
| Brains | Which agent CLI runs the orchestrator, `[brain]` and `[brains.<name>]`, no-edit rules, approvals, thread files and session resume. | `src/brain/`, `src/thread.rs`, `defaults/programs.json` |
| File-and-Note-Panes, Images-and-PDFs, Browser-Pane, Simulator-Devices | Each pane kind: use, helper bar, limits. | their `canvas_view/*.rs` |
| Visuals | Agent drawings in `.canopy/visuals`: the visual pane, formats, last good render, comments and resume, versions, `canopy visual`, the visual hook, `[visuals]` settings. | `src/visual.rs`, `canvas_view/visual_pane.rs` |
| Files-Panel | The side panel: tree, previews, editing, the Changes pane, transcripts. | `defaults/mods/files`, `changes` |
| Go-To-and-Palette | Go to and the command palette. | `defaults/mods/picker`, `defaults/frame/palette` |
| Machines | Remote machine and mobile availability. | `src/hc.rs`, `src/window.rs` |
| Verification | `canopy spawn --device`, device leases and their rules, `canopy pane lease` and `release`, `canopy verify report`, the unverified rule, the low-memory warning, the `verify.*` settings. | `src/lease.rs`, `src/verify.rs`, `canvas_view/verify.rs` |
| Orchestrator | The orchestrator role, `canopy pane list`, groups, permission tiers, `canopy send`, `wait` and `read` checks, `config get/set`, `orchestrator.confirm`, the chat, its attachments and its model menu. | `src/tier.rs`, `src/runtime.rs`, `src/orch_cli.rs`, `canvas_view/orchestrator.rs`, `src/chat.rs`, `src/window/chat_view.rs`, `crates/ai-elements` |
| Orchestrator Instructions | The user's `rules.md` and instruction files: format, limits, what is loaded and when, and `orchestrator.instructions`. | `src/orchestrator/instructions.rs` |
| Traces-and-Evals | The local trace files, the `trace.*` settings, `scripts/trace-view`, the eval tasks and `scripts/orchestrator-eval.ts`. | `src/trace.rs`, `src/eval.rs`, `scripts/`, `docs/canopy/evals/` |
| Agent-Setup | The `canopy` skill, the launch note and `canopy --skill`. | `src/skill.rs` |
| Agent-Pane-Commands | `canopy pane` verbs and the envelope. | `src/panes.rs`, `pane_commands.rs` |

## Make it yours

| Page | Owns |
|---|---|
| Settings-and-Themes | The Settings window, themes, settings errors, quitting and the background Dock tile. |
| Config-Reference | `config.toml`: every setting with its section, default and meaning (generated from `settings::SPECS` by `config::reference`), the `[keys]` syntax, and the move from settings.json and keys.json. |
| Linux-Desktop | Main Menu, window controls, and launcher identity on Linux. |
| Keys-and-Mouse | Every default key and gesture, and changing keys in Settings or `[keys]`. |
| Layouts-and-Mods | Built-in layouts, changing a layout, writing mods, mod panes, `openMenu` and the menu tabs. |

## Reference and help

| Page | Owns |
|---|---|
| CLI | Every `canopy` subcommand. |
| Commands | Generated by `scripts/docs.ts`. Do not edit. |
| Files-and-Folders | The app home, its files, temp files, environment variables. |
| Labels | The `herdr.seen` and `herdr.pinned` label protocol for core clients. |
| Updating | The update notice, `canopy update`, `updates.check`, what the check sends, where a copy may update itself. |
| herdr-core | What the core is, installing, updating and checking it. |
| Glossary | One meaning per Canopy word. |
| Troubleshooting | Symptoms that span features, and how to report a bug. Feature-specific problems stay on the feature page. |
| Security-and-Privacy | Mod trust, the control socket, untrusted pane content, network rules, installer checks. |
| Build-from-Source | Building, testing and the isolated development window. |

README owns the install command and uninstall. Updating owns how updates are offered and installed. Link to them, never copy them.

## Developer pages

Pages in `docs/canopy/` for people changing Canopy itself.

| Page | Owns | Sources |
|---|---|---|
| canophy.md | The canvas laws, the canophy pieces, adding a pane kind or a law. | `src/canophy/`, `src/window/canvas_view/scaled.rs` |
| benchmarks.md | Benchmark method, comparable scenes and results. | `scripts/bench.py`, `scripts/bench_compare.py` |
