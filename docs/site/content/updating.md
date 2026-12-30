---
title: updating canopy
description: How canopy tells you about a new release, and installing it when you choose to.
---

canopy installs a new release only when you ask. When it opens, it asks github.com once whether there is one, and a toast offers it.

## installing a release

Click **Update now** on the toast, or run this.

```sh
canopy update --check   # is there a newer release?
canopy update           # install it
```

You can also choose **Help** > **Check for Updates**. Each way runs the same installer as [installing canopy](install). Then quit and reopen canopy. herdr-core keeps your terminals and agents running meanwhile, as long as you do not choose **Quit Completely**. An orchestrator turn in progress ends.

The installer does not replace a herdr-core you already have. To update it, run `hc update`.

## copies that cannot update themselves

Only a copy made by the installer updates itself. A source build, a copy in another folder or one running with `CANOPY_HOME` set does not. The toast offers **View release** instead. For a source build, pull and [rebuild](build-from-source).

## turning the check off

```toml
[updates]
check = false
```

canopy then asks github.com only when you run an update or a check yourself.

## config

These settings are under `[updates]` in `config.toml`.

<!-- settings: updates -->

| Key | Default | What it does |
| --- | --- | --- |
| `check` | `true` | Once at start, ask github.com whether a newer Canopy release exists and offer it in a toast: one request, no timer, nothing sent but the request. Check for Updates in the Help menu works either way. |

<!-- /settings -->
