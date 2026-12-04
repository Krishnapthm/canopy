# Claim dispositions

Line numbers refer to the inventory revision, 066d283. R marks a statement that
repeats a source of truth. M marks a property a check can enforce. J marks a
judgment, procedure requiring consent, or external observation that code cannot
establish. A row groups related claims when they share an authority or meaning.
Published instructions for people and raw external evidence have readers beyond
the coding context.

## Root instructions

| Lines | Class | Claim and authority |
|---|---|---|
| 1, 7 | J | Personal instructions and local overrides belong to their owner. |
| 5–6 | R / J | Project summary is in README. Reading a historical source map before unrelated work is routing guidance. |
| 11–17 | J / M | Daily app ownership and launch authorization depend on the person. Scratch environment, socket selection and bounded cleanup are observable in the launchers. |
| 18–19 | J | The networking boundary and release authorization depend on intent and ownership. |
| 20–21 | M / J | Wiki punctuation is linted. Commit spelling and attribution could be linted, while imperative phrasing requires judgment. |
| 22–27 | J | Paid sessions, harness configuration, installed CLI verification and review cadence depend on authorization and observed results. |
| 28–32 | J | Shared capabilities, agent neutrality, allowed integration channels and compatibility are design and product decisions. |
| 33–34 | R / J | Installed declarations own the mod interface. Deciding when agent help needs to change requires review. |
| 35–36 | J | Preserve release history and legal notices. Whether a feature needs a docs change requires review. |
| 37 | M | The wiki sidebar must list new pages. The docs checker now enforces one entry per page. |
| 38–44 | J / R | Order, audience and ownership require review. The wiki workflow owns publication timing. |
| 48–51 | J / M | Priorities are judgment. Event-driven idle behavior can be tested per subsystem, but no blanket timer ban captures it. |
| 52–55 | M / J | The shared wheel and pinch routers have placement tests. Native equivalence still needs platform checks. |
| 56–59 | M / J | Envelope encoding, installed filtering and operation-specific errors can be tested. When new behavior needs a toast depends on where users see it. |
| 60–63 | J | Evidence provenance and dependency tradeoffs require verification and review. |
| 67–73 | J | Platform boundaries, which desktops to verify and platform visual expectations require judgment. |
| 77–87 | R / M / J | `src/skill.rs` installs only its files and tests discovery metadata and ownership. Confirm discovery with the installed CLI. |
| 88–99 | M / J | Project-target selection, marker idempotence and removal are tested in `scripts/project-setup.test.ts`. Consent, ownership and copy/paste are user decisions. |
| 103–105 | R / M / J | `src/canophy` owns geometry. The exhaustive traits match forces new kinds to opt in. Start there when changing geometry. |
| 107–117 | J / M | Naming, hover placement and appropriate helpers are product decisions. The shared mod API carries actions and the app renders them. |
| 121–134 | J / M | Review where enums or newtypes clarify invariants. Specific parsing boundaries and exhaustive enum matches can be checked in code. No generic lint can identify a domain enum or decide when a shared abstraction pays off. |
| 138–148 | J / M | User visibility decides whether to toast. Test action, deduplication and errors on a concrete path. |
| 152–155 | J | Core ownership and scope require product judgment. |
| 159–162 | R / M | Shipped assets and byte-identical key migration are implemented in `src/mods.rs` and `src/keys.rs`. Runtime migration tests exercise pristine and edited snapshots. |
| 162–163 | M | The PR check now requires a loader snapshot of the old default when either platform's file changes. |
| 167–170 | J | Shared targets, worktree lifecycle and build flags depend on the current workspace. |
| 171–181 | R / J | Requirements in Build from Source, recipes in justfile, matrix in CI. Test native behavior on the actual platform. |
| 182–204 | J / R | Local install and dev lifecycle require authorization. The scripts and Build from Source explain how to run them. |
| 206–210 | J | Project marker tells agents when the app-control skill applies. |

`CLAUDE.md` forwards the same root to Claude Code. Removing the pointer would
change which harness gets the instructions, so it is an integration input.

## Shipped guide and skill

| File and section | Class | Claim and authority |
|---|---|---|
| defaults/AGENTS.md 1–66 | R / M / J | App home, startup and ping are implemented in app control. Generated declarations own the runtime surface. Live reload and first-render validation can be tested. Choose a personal copy and look at the effect in the window. |
| 66–95 | R / M | Screenshot syntax and failure behavior are in CLI and pixel tests. File ownership and shared-state recovery are in app-home initialization and persistence code. |
| 96–172 | R / M | Workspace hierarchy, labels, statuses, adoption, reordering and restore are model and core contracts. See `herdr.d.ts`, `src/model.rs` and workspace tests. |
| 173–313 | R / J | Layout structure and defaults come from shipped JSON and `src/layout.rs`. Keep safe clone and clicked-target advice. |
| 314–445 | R / J | Style inheritance and float structure are code and JSON. Keep orientation advice for drawers. |
| 446–499 | J / R | Inspect third-party code and ask before overwriting. Layout and mod placement comes from examples. Recipe publishing is a separate workflow. |
| 500–550 | R / M | Bindings and reset semantics are in `src/keys.rs`, shipped JSON, shortcut tests and Keys and Mouse. |
| 551–672 | R / M | Command catalog, argument names and required parameters come from `canopy commands`, checked against the generated wiki reference. Target behavior belongs to its handlers and tests. |
| 673–807 | R / M | Settings and defaults come from `canopy config`; agent flags, notes and availability originate in `programs.json`, `src/programs.rs` and agent tests. |
| 808–951 | R / M / J | Shipped mod manifests and examples own structure and eager render checks. Keep edit, reload and render-state advice. |
| 952–1087 | R / J | GPUI and herdr calls are in their type declarations. Trust boundary and tool choice require judgment. |
| 1088–1180 | R / M / J | Canvas and editor behavior, draft safety and key routing have code, tests and feature pages. A view's task lifetime and notification context matter when writing mods. |
| 1181–1406 | R / M / J | Helper, wire, pane, plan and setup commands are in their CLI and wiki pages. When to delegate, how to treat messages and which edits need consent are judgment. |
| 1407–end | R / M | Canvas command, key and view details have a registry, shared geometry code, tests and reference pages. |
| SKILL.md frontmatter and Ground rules | J / M | Skill routing, trust and cleanup are agent choices. Reachability, IDs and outcomes are explicit command contracts. |
| SKILL.md Show and check; site walkthrough | J / R | Tool preference and device choice need context. The CLI owns supported verbs and exit codes. A realistic workflow explains the sequence. |
| SKILL.md Plans and comments; files | R / M | Plan comments, anchors and pane envelopes are code, tests and user workflow. |
| SKILL.md Helpers; peers | J / R | Delegation and approval provenance need guidance. The CLI and `hc` own arguments and wait behavior. |
| SKILL.md Change a mod; failures | J / R | Routing to examples and deciding how to check UI need judgment. Error contracts come from command and lint output. |
| browser.md | R / M / J | Tabs, screenshots, input and annotation commands are CLI and wiki contracts. Inspector choice and limitations after observing a pane require judgment. |
| customize.md | R / M / J | File map, keys, settings and program fields are exact runtime inputs. Recovery and setup have tests. Copying and consent depend on the request. |
| mods.md | R / M / J | Manifest fields and host calls are represented in declarations and the shipped examples. The mod checker validates eager elements. Recipes, idle work, and the difference between a headless check and seeing the result teach application. |
| panes-and-canvas.md | R / M / J | Pane kinds, placement, wire queries, quote and file commands come from CLI and app rules. When to wire, quote, or inspect comes from the task. |
| simulator.md | R / M / J | Device enumeration, boot/open/stop calls and supported input come from the CLI. Choosing a device and respecting who booted it require judgment. |

## Architecture, plans and evidence

| File or section | Class | Claim and authority |
|---|---|---|
| canophy.md Laws 1, 2, 4–8 and 10 | M | Scale, intent, open and entry behavior, fit, grid stability, raster selection and wheel/pinch routing have tests in `src/canophy` and rendering tests. End-to-end routing still depends on native views. |
| canophy.md Laws 3 and 9 | M | Files panel reveal and last browser tab close are behavioral assertions. Their primary code is in the window and browser modules. |
| canophy.md Why, Pieces, Add a pane kind or law, Testing | J / R | The product rationale and where to extend the model help maintainers. Source and tests own exact signatures, constants, trace counts and invocation. |
| core-contract.md Use and version choice | M / R | Core selection and compatibility are executable in `src/core_bin.rs`, `src/hc.rs` and `scripts/core-check`. |
| core-contract.md Frames, RPCs, events, CLI, status | R / M / J | App consumers own wire parsing, RPCs and argument literals. The disposable core probe tests the supported compatibility subset. Observations about external core behavior still need versioned evidence. |
| doc-owners.md | J / M | Feature ownership requires editorial judgment. Sidebar coverage now has an executable check. |
| doc-style.md | J / M | Audience, ordering and examples take editorial judgment. Title, punctuation, filler, markup, link shape and alt presence have a lint. |
| herdr-map.md Layout through Inspection, Network inventory, and Isolation | R / M | These are historical source observations. Current paths, explicit environment isolation and app networking come from the code and launchers. The map describes networking modules that no longer exist. |
| herdr-map.md Plan corrections and verification limits | J | Dated provenance, failed assumptions and unverified operations are historical evidence. |
| releasing.md | R / J | Release automation and preflight own the mechanics. Publishing needs authorization. |
| agent-integration.md; canvas-items-proposal.md; canvas-items-plan.md; wire-lean-plan.md | J / R / M | Proposed tradeoffs and open design questions are historical judgment. Claims about implementation belong in current source and tests. Approval, idempotence, wire behavior, install ownership and sizing are concrete checks. |
| plans/agent-reach/00-orchestrator.md; plans/session-integration/00-orchestrator.md | J / R / M | Agent handoffs and design tradeoffs are dated workflow. Registry, CLI, model and hook contracts are code; tested decisions should live with the implementation. |
| plans/canophy/plan.md | J / R / M | Rationale and historic rollout are judgment/evidence. Adopted geometry laws live in canophy and its tests. |
| plans/ui-round/00-orchestrator.md; p1 through p9 | J / R / M | Phase ownership, acceptance screenshots and decisions are history. Input routing, pane metadata, simulator lifecycle, annotation, docking, window chrome and notifications are current source or native checks. The repeated shared rules duplicate the root. |
| harness-notes/*-evidence.md | J / R | Dated installed-binary observations are evidence. Copied upstream source and help repeat an external authority, and can age independently of Canopy. |
| harness-notes/browser-choice.md, plan-hooks.md, session-integration.md, shim-experiment.md | J / M | Tool choice, compatibility observations and unrun experiments require evidence. Hook fixtures and ownership probes can cover specific behaviors. |
| harness-notes/claude-code*.md, codex*.md, hc*.md, local-usage.md, terminal-appearance.md, xcode-simctl.md | J / M | A CLI version and an observation are provenance. Paste, label, event and usage handling can be regression-tested with representative captures. Live native integration still needs the actual installed harness. |

## Embedded instructions

| Claim | Class | Authority |
|---|---|---|
| Launch note CLI examples | R | The `canopy` and `hc` CLIs describe their commands. The launch note is also a fallback for agents that have no discoverable skill. |
| Launch note trust, delegation and tool choice | J | Peer messages, user approval and when to launch a visible helper require agent judgment. |
| Project marker | M / J | Project-file selection and idempotence have tests. Approval and how the marker routes a harness belong to setup. |
| Helper suffix | J / M | Whether and where to report is a workflow decision. The parent terminal and exact argument encoding can be tested at launch without paying for a session. |
