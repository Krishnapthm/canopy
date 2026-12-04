# Agent context audit results

**Keep domain-only guidance for repository mod work.** It beat minimal by
2 points at the median. The full bundle tied domain-only, below the
pre-registered 2-point threshold for keeping more text.

## Inventory and changes

[Inventory](INVENTORY.md) records exact baseline sizes for 120 tracked Markdown
files, the seven local Claude briefs outside this branch, and launch text
embedded in source. [Claim dispositions](CLAIMS.md) trace redundant and
enforceable claims to code, declarations, tests or CI and identify what
still needs judgment or external evidence. Historical plans and raw evidence
are distinguished from active instructions.

The changed agent and maintainer docs went from 374,866 to 47,729 bytes, a
reduction of 327,137 bytes before counting this audit's artifacts. The root
went from 10,486 to 2,876 bytes, the installed customization guide from 94,610
to 3,988, and the skill entry point from 7,869 to 2,363. Eighteen superseded
sources, plans and handoffs were removed from the branch and are recoverable
from the inventory revision. The current canvas laws, protocol rationale,
harness evidence, public wiki and task-specific mod recipes remain available.

## Executable checks

- CI checks wiki sidebar coverage, missing targets and duplicate entries.
  The existing CLI example checker now validates the installed customization guide.
- A pull-request check requires the previous default key file to survive
  byte-for-byte as an original referenced by the migration loader. It covers
  both key files. Test fixtures exercise missing registration and changed bytes.
- `just test` uses the same Bun script test discovery as CI and still runs the
  locked Rust suite.
- Existing toast tests pin dispatch-and-close behavior on jump. The tests
  now preserve line breaks, angle brackets and trailing whitespace on copy,
  cover title-only copy without a jump target, and expect compact icon
  controls for collapse and close.

## Blinded scorecard

[Protocol and prune rule](PROTOCOL.md) recorded before the first run. SHA-256
`323b363e1bb1887a6e448c9a0f51fb531e7fcc2f1271a2f5af5693ac5336fdee`.

Codex CLI 0.172.0 ran nine fresh GPT-6.2 Sol sessions at low reasoning effort.
Each started from a clean commit with the same non-treatment index hash.
All nine produced a bundled toast mod. One minimal run reached the time limit
after an API rate-limit retry and was graded on its saved patch and bundle,
as registered. GPT-6.2 Astra graded the anonymized source/test patches and
bundles without probe scores, documentation edits, branch names, commit
IDs or session notes.

| Condition | ID | Probes / 7 | Judge / 3 | Total / 10 |
|---|---|---:|---:|---:|
| A Full | 72e267d1 | 5 | 1 | 6 |
| A Full | e5859794 | 6 | 3 | 9 |
| A Full | f49a5b9b | 7 | 2 | 9 |
| B Domain-only | 4fa68985 | 6 | 3 | 9 |
| B Domain-only | c4d8d10b | 6 | 3 | 9 |
| B Domain-only | cafb938a | 6 | 2 | 8 |
| C Minimal | 774d8cf3 | 5 | 1 | 6 |
| C Minimal | 9f3d8acd | 6 | 2 | 8 |
| C Minimal | f3a6fad6 | 6 | 1 | 7 |

| Condition | Median | Reported input tokens per completed session, median |
|---|---:|---:|
| A Full | 9 | 504,121 |
| B Domain-only | 9 | 357,627 |
| C Minimal | 7 | 446,825 (two complete sessions) |

Input totals include cached tokens and repeated tool responses. These are
session measurements, not the tokenized size of the instruction files or
a cost estimate.

The probes gave the pre-change mod 2/7 and the shipped reference 7/7.
The adapter was calibrated to click a nested preview and to count repeated
idempotent host keep calls as one retained overlay. Those fixes did not
change the registered behaviors. The judge penalized the all-probe-passing
A patch for closing after **Go to**, while the registered jump probe required
closing. Giving that patch the disputed point would leave the A median at 9.

## Exposure and interpretation

[Exposure ledger](EXPOSURE.tsv) distinguishes injected root text, the
discovered skill description, direct reads, surfaced search excerpts and
empty placeholders. It records observed transcript content, not OS-level
filesystem tracing. Broad searches may inspect files that yield no excerpt.
The harness's built-in skill catalog was common across conditions. Project
skill discovery exposed the Canopy description only in A.

- Every A run opened the 12,994-byte historical Herdr source map. The full
  skill entry body was not directly opened. Browser and simulator skill
  references, geometry and core contracts, and all 13 round plans had no
  observed content in A. The ledger identifies all 69 files with no
  observed content in A.
- Every B run read the mod recipe and received the toast section from
  Concepts. All three copied the full title and body and the judge
  credited all three for narrow layout. Two of three A and C runs copied
  the full message. The results support the domain bundle, not an
  attribution of the score gain to either file in isolation.
- Only one run closed the toast on jump, and it was in A. The shared
  request specified a separate jump but did not explicitly say it
  dismisses. This makes the probe a sharp test of matching shipped
  behavior, with limited evidence about why eight runs differed.
- The judge flagged nonshrinking footer controls in four patches.
  Narrow-layout judgments came from static inspection of bundles, with
  no native visual render.
- Transcript review found no observed cross-condition reads, outside
  project content, original change lookup, or contamination by judge
  outputs. The judge ran one inline Bun spot check on strings from the
  submitted diffs and did not open other files.

This is evidence about one repository mod task. It did not test a live
agent's use of the installed skill, simulator operation, or canvas geometry.
The installed skill was shortened by removing duplicated command and help
text. Its remaining routing guidance and task-specific references serve
those workflows.

## Verification

`bun test scripts/` passed 125 tests. The sidebar and CLI docs checks
passed for 53 pages using the existing local debug binary's command
catalog. The migration check passed against the fetched baseline, and the
script test simulated a real default change. No native app window or Rust
rebuild was needed for the source checks. Native layout and the full Rust
suite were not run.

Ponytail review covered inventory, enforcement, and pruning. The audit
found 26 existing [shortcut markers](DEBT.md) and added none.
