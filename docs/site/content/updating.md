---
title: updating
description: Install a new release when you choose to.
---

Canopy checks for a newer release once, when it opens. If there is one, a toast offers **Update now**. Nothing installs unless you ask.

After an update, quit and reopen Canopy. Your terminals and agents keep running while you do.

## terminal

```sh
canopy update --check   # is there a newer release?
canopy update           # install it
hc update               # update herdr-core
```

You can also choose **Help** > **Check for Updates**.

## turn off

```toml
[updates]
check = false
```

Canopy then asks only when you do. A source build doesn't update itself: pull and [rebuild](build-from-source).

## config

`[updates]` in `config.toml`:

<!-- settings: updates -->

| Key | Default | What it does |
| --- | --- | --- |
| `check` | `true` | Once at start, ask github.com whether a newer Canopy release exists and offer it in a toast: one request, no timer, nothing sent but the request. Check for Updates in the Help menu works either way. |

<!-- /settings -->
