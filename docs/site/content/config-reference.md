---
title: config reference
description: How config.toml works, and which page explains each section.
---

All settings live in one file, `~/.config/canopy/config.toml`. Canopy applies a change as soon as you save it, and the Settings window writes the same file.

A new install lists every setting, commented out at its default. Uncomment a line to change it.

```toml
[tile]
gap = 4
toolbar = "tucked"

[terminal]
font_size = 14
```

A mistake never loses your other settings. A broken file keeps the last good values and shows a toast with the line and column. An unknown key shows a warning that suggests the closest real one.

`canopy config` prints every setting with its default in a terminal.

## sections

Each section is explained on the page of the feature it changes.

| Section | Explained in |
| --- | --- |
| `[terminal]` | [terminals](terminals#config) |
| `[pane.header]` | [panes](panes#config) |
| `[pane.helper]` | [panes](panes#config) |
| `[pane.title]` | [panes](panes#config) |
| `[canvas]` | [canvas](canvas#config) |
| `[window]` | [layouts and mods](layouts-and-mods#config) |
| `[bar]` | [canvas](canvas#config) |
| `[changes]` | [files](files#config) |
| `[spaces]` | [spaces](spaces#config) |
| `[tile]` | [canvas](canvas#config) |
| `[simulator]` | [simulator](simulator#config) |
| `[simulator.ios]` | [simulator](simulator#config) |
| `[simulator.android]` | [simulator](simulator#config) |
| `[plan]` | [plan review](plan-review#config) |
| `[browser]` | [browser](browser#config) |
| `[visuals]` | [visuals](visuals#config) |
| `[agents]` | [teach agents](teach-agents#config) |
| `[app]` | [settings](settings#config) |
| `[quick_commands]` | [quick commands](quick-commands#config) |
| `[orchestrator]` | [orchestrator](orchestrator#config) |
| `[chat]` | [orchestrator](orchestrator#config) |
| `[trace]` | [traces and evals](traces-and-evals#config) |
| `[verify]` | [verification](verification#config) |
| `[updates]` | [updating](updating#config) |
| `[memory]` | [memory](memory#config) |
| `[thread]` | [models](models#config) |
| `[notify]` | [notifications](notifications#config) |
| `[run]` | [cli](cli#config) |
| `[theme]` | [settings](settings#config) |
| `[brain]` | [models](models#config) |
| `[voice]` | [voice](voice#config) |
| `[keys.<section>]` | [keys](keys#config) |
| `[brains.<name>]` | [models](models#profiles) |
