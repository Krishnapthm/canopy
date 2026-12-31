# Notify the user

Canopy already notifies the user when you ask a question, need a permission or finish a
turn: those notices come from your harness's hooks and cost nothing. When that is not enough,
send one short note (15 words or fewer, plain text):

```sh
canopy notify "Login fix done, tests pass, 2 screenshots in the pane"
```

Send it only when you finished a task the user is waiting on, or you are blocked on them.
Never for progress. A longer or empty note is refused; shorten it. Your note replaces the
templated "finished" for the same turn, so the user gets one notification, not two.

Say what it is with `--kind`: `question`, `permission`, `finished`, `usage`, `failed` or `note`
(the default). Canopy writes the banner's heading from the kind and your name; your text is the
body. A question longer than 20 words is cut, so summarize it yourself. Any command in a
terminal can do this:

```sh
canopy notify --kind question "Keep the old config key or rename it?"
just test || canopy notify --kind failed "Tests failed"
```
