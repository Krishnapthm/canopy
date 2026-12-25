# Notify the person

Canopy already notifies the person when you ask a question, need a permission or finish a
turn: those notices come from your harness's hooks and cost nothing. When that is not enough,
send one short note (15 words or fewer, plain text):

```sh
canopy notify "Login fix done, tests pass, 2 screenshots in the pane"
```

Send it only when you finished a task the person is waiting on, or you are blocked on them.
Never for progress. A longer or empty note is refused; shorten it. Your note replaces the
templated "finished" for the same turn, so the person gets one notification, not two.
