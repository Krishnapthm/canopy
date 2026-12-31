# Notify the user

Hooks already report routine events. To send a typed notice on purpose, run:

```sh
canopy do notice.send --kind question --body "Which branch should I test?"
canopy do notice.send --kind finished
```

The kinds are `question`, `waiting`, `permission`, `finished`, `usage`, `failed` and `note`.
Canopy writes the heading. For a question, put the question in `--body`. Canopy keeps its
first 20 words. A note needs a short body, up to 15 words by default. The original note command
works too:

```sh
canopy notify "Login fix done, tests pass, 2 screenshots in the pane"
```

A click opens your terminal unless you name a pane with `--pane`. The typed command returns
`{"sent":false}` when Canopy suppresses the notice, for example because the kind is disabled
or the target was just notified. Send notices when the user needs to act or a task they are
waiting on finishes. A note can replace the finished notice for the same turn.
