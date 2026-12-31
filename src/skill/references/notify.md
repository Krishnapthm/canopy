# Notify the user

Canopy's hooks report questions, permission requests and finished turns when the harness
supports them. Send an explicit notice when you finished a task the user is waiting on
or are blocked on them. Use the same command from any agent in a Canopy terminal.

```sh
canopy do pane.notify --kind question --body "Which branch should I use?"
canopy do pane.notify --kind finished
```

Kinds are `question`, `waiting`, `permission`, `finished`, `usage`, `failed` and `note`.
Canopy writes the heading. Only questions and notes accept a body. Canopy shows the first
20 words of a question, within 200 characters. A note needs a nonempty body within
`notify.max_words` (15 by default). `canopy notify "Login fix done, tests pass"` is the
short form for a note. A note can replace the automatic finished notice for the same turn.

A click opens your terminal. For a pane, add `--pane <id>` with an ID from `canopy ls`.
Mods can use `run("pane.notify", {kind: "finished", pane: id})`. Send one notice per event.
The manual interval is 30 seconds by default, and `sent: false` means Canopy skipped delivery.
