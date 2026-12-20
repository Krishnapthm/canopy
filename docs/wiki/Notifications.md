# Notifications

An agent that needs you or has finished should say why in the banner, not just that something happened. With several agents running you want to read "Codex wants your approval in api / main" without switching to the pane. Notifications do that.

There are two kinds. Both are shown as plain text, one per event, and both land where the older alerts did: a toast in front, a desktop banner when Canopy is in the background. The banner needs `app.desktop_notifications` on.

## Automatic notifications

Claude Code and Codex already run hooks (small commands) at fixed moments. When you start them from Canopy's agent menu, Canopy adds hooks that report those moments. Nothing is sent to a model, so they cost no tokens, and the words are Canopy's own, never text the agent wrote.

| Event | Message | Claude Code hook | Codex hook |
|---|---|---|---|
| A question for you | "Claude Code has a question" | `Notification` (idle or question) | none |
| Permission needed | "Codex wants your approval" | `Notification` (permission) | `PermissionRequest` |
| A turn finished | "Codex finished" | `Stop` | `Stop` |
| Usage limit reached | "Claude Code hit its usage limit" | `StopFailure` (rate limit) | none |
| It stopped with an error | "Claude Code stopped with an error" | `StopFailure` (other) | none |

The body names where the pane is, such as `api / main`. Clicking a banner, or the toast's action, jumps to the pane. Looking at the pane clears it, as for any alert.

Codex has to trust Canopy's hooks once (run `/hooks`, or set `agents.hook_trust = "bypass"`); see [Agent Setup](Agent-Setup).

## Notes from agents

Any agent on the canvas can send a short note when the automatic message is not enough:

```sh
canopy notify "Login fix done, tests pass, 2 screenshots in the pane"
```

A note is for a finished task you are waiting on, or being blocked on you. It is not for progress. The limit is 15 words, about what fits a banner. A longer note is refused with a message naming the limit, so the agent shortens it. An empty note is refused too, and control characters are stripped.

A note replaces the automatic "finished" for the same turn, in either order, so you get one banner.

## One notification per event

- A typed notification replaces the generic "needs you" or "done" alert for the same pane and turn.
- The same event never shows twice.
- A turn that stopped for a reason (a question, a permission request, a limit, an error) does not also say "finished".
- A pane's finished notifications and notes wait `notify.min_interval` seconds (30 by default) after the previous one. Something that needs you is never held back.
- Nothing shows while you are looking at that agent in the foreground.

## How it works

The hook, or `canopy notify`, writes one core label on its terminal, `canopy.notice` (see [Labels](Labels)). Canopy sees the label change, decides once whether it is news, and words it from the kind and the program's name in `programs.json`. There is no polling and no timer; the rate limit compares timestamps when an event arrives.

On Linux a background banner is sent with `notify-send`. Without it, Canopy shows the toast instead. A Linux banner does not jump to the pane when clicked.

## Settings

In `config.toml`, section `[notify]` (see [Config Reference](Config-Reference#notify)):

- `templated` and `written` turn each kind off.
- `question`, `permission`, `finished`, `usage` and `failed` turn single automatic events off.
- `max_words` (default 15) is the note limit.
- `min_interval` (default 30) is the seconds between a pane's quiet notifications.
