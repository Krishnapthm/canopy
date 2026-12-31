# Notify the user

Canopy already notifies the user when you ask a question, need a permission or finish a
turn: those notices come from your harness's hooks and cost nothing. When that is not enough,
send one yourself. Pick a kind; Canopy writes the heading, your text is the body:

```sh
canopy notify "Login fix done, tests pass, 2 screenshots in the pane"   # a note
canopy notify --kind question "Keep the old database columns or drop them?"
canopy notify --kind failed "Migration stopped on a missing key"
cargo test || canopy notify --kind failed                              # any command
```

Kinds: `question`, `permission`, `finished`, `usage`, `failed`, `note` (default). Text is
plain, at most 15 words (a question: 20); summarize, since longer text is refused. Only a note
needs text.

Send one only when you finished a task the user is waiting on, or you are blocked on them.
Never for progress. A note replaces the templated "finished" for the same turn, so the user
gets one notification, not two. Nothing shows while the user is looking at your pane.

A mod pane does the same with `run("pane.notify", { pane: props().pane, kind: "finished" })`.
