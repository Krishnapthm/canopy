# Canopy

Canopy is a native Rust/GPUI control room for agents and terminals. Read
`AGENTS.local.md` if it exists.

## Protect the daily app

- Leave the daily app, core, config, harness config and user data alone. Leave
  processes you did not start alone. Use an isolated app home and core socket.
- Use the shared `CARGO_TARGET_DIR` for worktree builds. For visible changes,
  build with `cargo build --locked`, then open the isolated `scripts/dev`
  window for Krishna. The user closes it. Ask before using `scripts/dev-stop`
  on a reserved core. Source-only changes do not need a window.
- Use `scripts/sandbox` for Linux UI checks and stop the sandbox you start.
  Check native UI on macOS and GNOME Wayland, and check X11 for window or
  launcher changes. Keep Windows shared code usable.
- Ask before paid agent sessions, pushing, creating repos, installing,
  publishing or releasing. Do not edit the changelog or license notices.
  Use lowercase imperative `type(scope): description` commits without
  agent attribution.

## Product decisions

- Preserve released data and public APIs. Prioritize correct agent control,
  then smoothness, then simplicity. Keep idle work event-driven.
- Keep new behavior in mods when they can own it. Ask before growing the
  core. Use program manifests and local CLI integration across harnesses.
  Verify against installed CLIs and record their versions in
  `docs/canopy/harness-notes/`. Avoid app-owned requests and vendor APIs.
- Render agent output as plain text. Report user-visible errors, activity
  that needs attention out of sight and actions whose results land elsewhere
  in a toast. Give a related toast a jump action. Show routine results in
  place. Require consent before changing project instructions and leave
  global instructions alone.
- Use `docs/canopy/canophy.md` for pane geometry and input changes. Call them
  panes and put their actions on the shared helper bar. Share desktop
  behavior across platforms and keep native integration at the boundary.
  For mod changes, use the declarations in `defaults/` and the [mod recipes](src/skill/references/mods.md).
- Update the affected wiki page and doc comments. Use
  `docs/canopy/doc-owners.md` to find the page and update the installed agent
  guide or skill when its workflow changes. Describe the purpose, use, and
  behavior in that order.
- Use Ponytail full. Use `ponytail-review` each phase and fix findings. Report
  `ponytail-debt` and use `ponytail-audit` after phase 2. Before adding a dependency, describe what
  it replaces, its size and its license.

After verification, let Krishna choose the next step.

<!-- canopy:begin -->
## Canopy

This project is open in Canopy, a canvas of terminals, agents and panes (files, notes). When the person mentions panes, the canvas, wiring, quotes or peers, use the `canopy` skill.
<!-- canopy:end -->
