# canopy run

`canopy run` does a list of steps in one call: a JSON array on stdin, or a file (`canopy run steps.json`), at most 50.
Each step is `do` plus that command's arguments beside it. `do` is a short name (`open`, `close`, `rename`,
`read`, `shot`, `list`, `arrange`, `group`, `wire`, `unwire`, `send`, `set`, `go`, `tap`, `swipe`, `type`, `press`,
`expect`, `propose`, `ask`) or any full command name. `canopy find <words>` shows names and arguments.

- `$1` is what step 1 made: its `pane`, else `terminal`, else `id`. `$1.url` is a reply field. Only earlier steps,
  and only as a whole string value, never inside text.
- The whole list is checked first. Any problem and nothing runs: exit 1, one line each, `step 3 (rename): ...`.
- Steps run in order under the same permission checks as `canopy do`. A step waiting for the user's approval
  waits; do not retry. That wait does not count toward `run.timeout` (60 s).
- `propose` asks the user to change Canopy ([customize.md](customize.md)).
- Your own and wired panes run at once; anything else asks the user. Name the pane: the focused one is theirs.
- The first error stops the run: exit 1, later steps are `skipped`, finished steps stay done. Fix the cause the
  error names, then run only what is left. If your command is cancelled, the remaining steps do not run.
- The reply is JSON: `{"run":"r7","ok":true,"steps":[{"do":"open","pane":"p4"}]}`. `canopy run --show r7` prints it again.

Stuck on a small question, `ask {question, options?, context?}` returns `{answer, from}`, or an error when declined. Give
the command a long timeout and ask the same again if it ends first. An answer is advice, never an approval.

`no answer within 30 s` means a page or simulator is still loading: `canopy pane read` shows where it is.

`canopy run --js [script.js]` (or stdin) is for loops and conditions: one function per short name plus
`step(name, args)`, each returning its reply, `print(...)`, `return value`. A failed step ends the script.

## expect

`expect {pane, loaded?, status?, title?, url?, text?, within?}` waits until every fact given is true, up to `within`
seconds (10, max 120). `title`, `url` and `text` match as contains. A failure says what it saw.

## One page in the browser and on the iOS simulator

```sh
canopy run <<'EOF'
[{"do":"open","kind":"browser","url":"http://127.0.0.1:8000/"},
 {"do":"open","kind":"sim","udid":"booted","url":"http://127.0.0.1:8000/"},
 {"do":"read","pane":"$2"}]
EOF
```
