# Verification

Verification helpers are agents that check your app on a real device, one device each, and bring back evidence. The orchestrator starts them with `canopy spawn --device`, each one drives its own simulator or browser pane, and each reports a check with screenshots that show up in the chat pane. Reach for them when you want "does the login flow still work?" answered by something that tapped through it, not by a guess.

Two agents tapping the same simulator corrupt each other's run, so a device has at most one holder at a time. That hold is a lease.

## Start a helper with a device

```sh
canopy spawn claude --name login-check --device sim -- Check that sign-in works on the booted app
canopy spawn codex --name docs-check --device browser:http://localhost:3000 -- Check the pricing page
```

`--device` is `sim` or `sim:<udid>` for a simulator pane (macOS with Xcode), and `browser` or `browser:<url>` for a browser pane. Canopy opens the pane beside the agent that ran `canopy spawn`, wires it to the new helper and leases it to the helper. The helper's first message ends with one line naming its device, for example "Your device: pane p4. Drive it with canopy pane tap|swipe|type|press|open p4 ...; you hold its lease."

`verify.devices` in `config.toml` decides how the device is found:

| Value | What happens |
|---|---|
| `per-helper` (default) | Every helper gets a fresh pane. |
| `shared` | A pane wired to the spawning agent that nobody holds is reused. Otherwise a new one opens. |

## Leases

A simulator or browser pane has at most one holder, a terminal. A lease is in memory only: restarting Canopy frees every device.

- **Driving needs the lease.** Simulator `tap`, `swipe`, `type`, `press`, `open`, Home and shut down, and a browser's `open`, tabs, back, forward, reload, home and viewport changes are refused for any other agent while a pane is leased. `read` and `shot` never need it.
- **An unleased pane is free.** Anyone may drive it, as before leases existed.
- **The person and the orchestrator are never refused**, and either may release any lease.
- **An agent takes and gives back a lease** with `canopy pane lease <pane>` (the pane must be wired to it) and `canopy pane release <pane>`.

A refusal names the holder and the fix:

```text
p4 is leased by t5: only t5 may drive it. Wait for t5 to finish, open your own device
(canopy pane new sim --fresh), or ask the orchestrator or the person to release it (canopy pane release p4)
```

A lease ends when its holder releases it, when the holder's terminal exits, or after `verify.lease_timeout` seconds (default 300) without the holder driving the pane. A single timer runs only while at least one lease exists. A leased pane's helper bar shows a lock button (`Held by <name>: Release`); click it to take the device back. `canopy pane list` shows the holder as `lease=`.

## Reports and evidence

A helper ends its work with:

```sh
canopy pane shot p4 /tmp/login.png
canopy verify report --check "sign-in" --pass --shot /tmp/login.png --steps "Open the app, tap Sign in, enter the test account"
```

`--pass` or `--fail` is required, `--shot` can repeat, and every shot must be a saved file. The report becomes an entry in the project's [chat](Brains) thread: the check name, PASS or FAIL, each screenshot path (click one to open it in an image pane) and the steps as plain text. A failing report also raises a toast.

A helper started with `--device` that finishes, or whose terminal exits, without reporting adds the line `unverified: <helper> finished without evidence` to the thread and raises a toast. Canopy does not start a fixer on a failure: the orchestrator brain does, from the report.

## Memory

A booted simulator takes well over a gigabyte. With `verify.memory_warning` on (the default), Canopy looks at free memory before it opens a new simulator pane. Under 1.5 GB it shows the toast "Memory is getting full: N simulators running" with **Show devices** and **Share devices instead** (sets `verify.devices = "shared"`). While memory is low, an agent's `--device sim` spawn is refused with that reason. Canopy looks once, before a simulator opens: it does not watch memory in the background.

## Settings

| Key | Default | Meaning |
|---|---|---|
| `verify.devices` | `per-helper` | `per-helper` or `shared`. |
| `verify.lease_timeout` | `300` | Seconds without driving before a lease ends (30..86400). |
| `verify.memory_warning` | `true` | Warn, and refuse an agent's `--device sim` spawn, when free memory is low. |

## Limits

- A Claude Code helper started with `canopy spawn --device` has `canopy pane` and `canopy verify` pre-allowed, so a permission prompt does not stop it. Claude sessions you start yourself still ask. Codex has no flag for that: its helpers may ask you first.
- Leases and the tier rules guard agents from their own mistakes, not from hostile ones: raw `xcrun simctl` ignores both, which is why the helper's message says to use only Canopy for the device.
- Browser panes have no click, type or eval verb yet, so a browser device is driven by loading pages.

## See also

- [Simulator Devices](Simulator-Devices) and [Browser Pane](Browser-Pane): the panes a device is.
- [Orchestrator](Orchestrator): the role and the permission tiers.
- [Delegate to Helpers](Delegate-to-Helpers): helpers in general.
