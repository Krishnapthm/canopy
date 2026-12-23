# Verifying on a device: leases and reports

You may have been started with `--device`: your first message then ends with "Your device: pane pN",
and you hold that pane's lease. Drive it only through Canopy, never `xcrun simctl` or another tool
that reaches the same device: Canopy's lease cannot see those.

```sh
canopy pane lease p4      # hold a simulator or browser pane (it must be wired to you)
canopy pane release p4    # give it back when you are done
```

- While you hold a pane, other agents are refused `tap`, `swipe`, `type`, `press`, `open` and a
  browser's page changes. `read` and `shot` are never refused.
- A pane nobody holds is free for anyone. Take a lease before a long run on a shared device.
- If you are refused, the error names the holder. Wait, open your own device
  (`canopy pane new sim --fresh`), or ask the orchestrator or the person to release it. Do not retry in a loop.
- A lease ends when you release it, when your terminal exits, or after `verify.lease_timeout`
  (default 300 s) without you driving the pane.

## Report with evidence

Save a screenshot of what you saw, then report each check. A report without a screenshot is no evidence.

```sh
canopy pane shot p4 /tmp/login-ok.png
canopy verify report --check "sign-in" --pass --shot /tmp/login-ok.png --steps "Open the app, tap Sign in, enter the test account"
canopy verify report --check "sign-out" --fail --shot /tmp/signout.png --steps "Tap Profile, Sign out: the app freezes"
```

`--pass` or `--fail` is required, `--shot` can repeat (absolute or relative path to a file that
exists), and `--steps` is how to reproduce, as plain text. The report goes to the orchestrator's chat.
If you finish without reporting, the chat shows "unverified: <you> finished without evidence".
Then message your parent with `canopy send` as usual.
