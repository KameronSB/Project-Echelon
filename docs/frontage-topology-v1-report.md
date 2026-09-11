# Frontage Topology V1

Implemented against committed V3 checkpoint `006db5f`. No files were staged or
committed. Initial `git status --short` and `git diff --stat` were both empty.

## Result

| Area | Implemented behavior |
| --- | --- |
| Architecture | One authored `FrontLineOrder` retains player intent. Separate pure-Rust `EffectiveFrontageTopology` holds a complete derived contact component set. The existing effective-result API remains the primary-source view. |
| Identity and lineage | Monotonic order-scoped `FrontComponentId`, checked allocation, authoritative continuation history and birth parents. Overlap, kind continuity, local distance, stable ID and deterministic candidate order resolve matching. |
| Open / closed | Exact ordered edges and corner vertices. Open chains have endpoints; closed cycles return no endpoints and repeat only their first vertex at the seam. Validators check unique physical edges, connectivity, current control and references. |
| Interior side | Integer polygon orientation identifies friendly, hostile, neutral or mixed **local interior-side control**. It is not supply isolation or an inventory of every enclosed cell. |
| Split / merge | Strongest-continuity child keeps the old ID. New children receive fresh IDs. Unambiguous main continuation wins a merge; other merges use overlap ranking and retire losing IDs. Disappearance releases associated responsibility and geometry. |
| Cycle stability | Retain the first surviving edge in previous cyclic order and its orientation. A local two-cell-to-one-cell pocket reduction preserves ID, seam and cohort. Canonical exact-corner ordering is the fallback. |
| Sectors / Battalions | Keep primary ranges and legal assignments. Allocate bounded nearby available defensive cohorts to secondary components, then integer-weighted contiguous subordinate sectors from each component's seam. Membership changes update a separate responsibility revision without reconverting geometry. |
| Offensive interaction | Plans retain their primary component binding. Secondary contact cells are excluded from automatic routes and breakthrough steps. Newly conflicting automatic actions withdraw with engagement cleanup; manual queues, failed-contact history, controller identity and breach depth remain intact. Invalid primary continuation suspends. |
| HQ responsibility | Owning HQ remains tied to the main component. Subordinate responsibility can follow a pocket when its effective cohort is mainly there. Existing friendly-only movement and hysteresis remain in force. |
| Presentation | Convert all components before publishing a complete batch. Render, hit geometry, sector marks and highlighting share that batch. Pending/paused state and a failed component conversion retain the whole previous batch. Committed primary failure publishes authored warning geometry. Closed rails have shared seam joins, without artificial endpoint markers. |
| Observability | Inspector lists IDs, kind, main/interior role, edge and Battalion counts, generation and uncovered components. Bracket keys cycle client-local highlights. F3 adds parents, seam, sectors, last transitions and passive work counters. |
| Determinism / multiplayer | Geometry, IDs, allocator, lineage, seam, responsibility, policy version and offensive exclusions use serializable pure-Rust state. Ordered containers and integer rules decide outcomes. No networking, replay or save/load was introduced. |
| Future ad-hoc compatibility | New ownership/cohort logic uses FormationId, effective operational membership, stable UnitIds and responsibility. It adds no Corps-specific topology branch and no ad-hoc creation command. |
| AGENTS.md | Added a durable requirement for authoritative component history, bounded discovery, complete publication and primary-only offensive ownership. This protects future work from identity/cache and objective-transfer regressions. |

The authored frontline expresses **player intent**. Effective frontage topology
expresses **derived contact geometry and responsibility**. Encirclement, supply
isolation, penalties, surrender and automated pocket reduction remain future
systems. None is inferred from a closed cycle or its disappearance.

## Work and scenario evidence

Runtime primary projection enumerates a conservative eight-cell neighbourhood,
then applies the unchanged exact projection filter/scoring. Topology discovery
uses four-cell neighbourhoods around the current primary and prior components.
New children need prior boundary overlap; closed continuation has a one-cell
local fallback. Secondary open spans are clipped to prior responsibility.
No runtime topology discovery uses a repeated whole-world scan.

The deterministic headless command scenario starts with one ordinary open line.
An actual unit receives five `ReplaceMovementPlan` commands: four successive
destinations penetrate and close a hostile territorial pocket, then the fifth
captures its remaining cell. Movement invokes the ordinary authoritative entry
and control transition path. The scenario observes open-plus-closed topology,
stable defensive assignments across a settled interval, and clean disappearance.
It never manufactures the final topology or calls direct coordinate-entry helpers.
Clone equality and combat-index validation are checked during progression. This
fixture exercises unoccupied hostile-territory manoeuvre; sustained V3 fixtures
continue to cover actual combat, coordinated attacks, reserves and exploitation.

| Deterministic work | Command scenario, including setup | V3 open-front active interval | V3 settled 200 ticks |
| --- | ---: | ---: | ---: |
| Boundary edges examined, primary plus topology enumeration | 7,488 | 35,130 | 0 |
| Topology rebuilds | 6 | 22 | 0 |
| Connected component discoveries | 7 | 24 | 0 |
| Lineage component-pair comparisons | 7 | 26 | 0 |
| Split / merge operations | 1 / 0 | 1 / 0 | 0 / 0 |
| Component responsibility writes | 8 | 1 | 0 |

The reconnecting-pocket regression separately exercises a real merge. The local
change test performs exactly four topology rebuilds while the unrelated frontage
retains its entire topology and projection revision. Headless presentation cycles
highlights for 120 paused/pending frames with one geometry conversion and zero
authoritative work. A membership-only presentation test updates responsibility
metadata with zero additional geometry conversions.

The sustained V3 open-front workload preserves its baseline values: 133 planner
revisions, 145 ordinary and 19 exploitation path requests, 79 intent writes,
106,355 geometric comparisons, 22 primary projections, four HQ solves/one HQ
route, eight combats, six secured combat breaches, four reserve commitments and
two participants reaching depth two. All pre-existing work fields match the
baseline; every measured field is zero over the final 200 ticks.

V2 Cautious/Balanced likewise preserve 24/88 planner revisions, 128/141 offensive
paths, 29/67 intent writes and 4,668/15,806 geometric comparisons. Their new boundary
enumeration counts are 6,318/14,346 and topology rebuild counts are 5/11. These
are work measurements, not native FPS or machine-specific timing guarantees.

## Verification

Final workspace total: **806 passing tests**, none failed or ignored: 324 app,
43 core, 438 simulation and one map-generator CLI test. Added **25 tests**:
21 simulation topology tests and four app topology tests. The existing accumulated
frontline presentation regression now validates the entire component set while
retaining its primary-chain assertions.

| Exact command | Final result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check <all 16 literal include! files>` | Passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 806 passed |
| `cargo test -p ech_sim topology_normal_manoeuvre -- --nocapture` | 1 passed; command scenario and work output |
| `cargo test -p ech_sim frontline::` | 79 passed |
| `cargo test -p ech_sim offensive` | 10 passed |
| `cargo test -p ech_sim headquarters` | 17 passed |
| `cargo test -p ech_sim topology_` | 21 passed |
| `cargo test -p ech_sim v2_sustained_corps_workload_measurement -- --nocapture` | 1 passed; both postures |
| `cargo test -p ech_sim v3_sustained -- --nocapture` | 2 passed; both V3 workloads |
| `cargo test -p ech_app --bin ech_app frontline::tests` | 54 passed |
| `cargo test -p ech_app --bin ech_app offensive::` | 15 passed |
| `cargo run -p ech_mapgen` | Passed; expected GIS-placeholder output |
| `cargo run -p ech_app` | Startup/close result recorded below |
| `cargo build -p ech_app` | Passed; final binary startup/close repeated |
| `git diff --check` | Passed |
| `git diff --cached --name-only` | Empty |

Verification reused the existing temporary target from V3 stabilisation, avoiding
the previously documented E: build-space problem. Process-local settings were:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'ech-v3-stabilisation-target'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
```

No dependency, lockfile, manifest or repository build-setting changes were made.
Direct includes were discovered with the existing AGENTS.md workflow:

```powershell
$taskIncludedFiles = @(rg --files crates -g '*.rs' | ForEach-Object {
    $taskSource = $_
    Select-String -LiteralPath $taskSource -Pattern 'include!\("([^"]+)"\)' -AllMatches |
        ForEach-Object {
            foreach ($taskMatch in $_.Matches) {
                Join-Path (Split-Path $taskSource) $taskMatch.Groups[1].Value
            }
        }
})
rustfmt --edition 2024 --check $taskIncludedFiles
```

Final command logs are `%TEMP%/ech-topology-final-*.log`. Intermediate runs caught
and corrected lineage loss during unresolved recovery, old single-chain expected
geometry, an inspector text-budget overflow, test fixture/compile errors and stale
component metadata. Those intermediate failures are not reported as passing runs.

Native startup/close smoke reached a responding **Project Echelon** window;
`CloseMainWindow` returned true and the task's application process exited within
the wait period. The `cargo run` child was confirmed through its process-parent
chain before closing. After the last source changes, `cargo build -p ech_app`
passed and the final executable was launched directly with `Start-Process
-WindowStyle Hidden`, using the repository working directory. The returned
process handle confirmed another responding window and successful close.
Final logs are `%TEMP%/ech-topology-final-native-stdout.log`, `-stderr.log` and
`-result.json`; the earlier cargo smoke has `ech-topology-native-*` logs and
`ech-topology-native-confirmed-result.json`. No panic was logged. No native
executable exit-code value is claimed. Startup does not prove rendering, pointer
alignment, readability, flicker behavior or FPS.

## Changed files and repository safety

Initial status/diff: empty at `006db5f`. Final scope is **18 modified tracked files
and four new files**, all unstaged. No user-owned dirty changes were present at
startup. No reset, clean, checkout/revert, stash, stage or commit was performed.
Existing V2/V3 reports and the app linker workaround were preserved.

```text
 M AGENTS.md
 M README.md
 M assets/rules/README.md
 M crates/ech_app/src/diagnostics.rs
 M crates/ech_app/src/frontline.rs
 M crates/ech_app/src/frontline_integrity_tests.rs
 M crates/ech_app/src/operational_ui.rs
 M crates/ech_app/src/toolbar.rs
 M crates/ech_sim/src/diagnostics.rs
 M crates/ech_sim/src/frontline.rs
 M crates/ech_sim/src/lib.rs
 M crates/ech_sim/src/offensive.rs
 M crates/ech_sim/src/state.rs
 M crates/ech_sim/src/state/offensive_breakthrough.rs
 M crates/ech_sim/src/state/offensive_execution.rs
 M crates/ech_sim/src/state/offensive_planner.rs
 M docs/architecture.md
 M docs/prototype-scope.md
?? crates/ech_sim/src/frontline/topology.rs
?? crates/ech_sim/src/state/frontage_topology.rs
?? crates/ech_sim/src/state/frontage_topology_tests.rs
?? docs/frontage-topology-v1-report.md
```

The list expands the directory entry that plain `git status --short` prints for
the new `frontline/` directory. Tracked diff statistics exclude new files until
they are tracked; nothing was staged to obtain statistics. Final `git diff --stat`
reported 18 tracked files changed, 868 insertions and 19 deletions, plus the four
untracked files listed above.

## Limits and next-milestone considerations

- V1 requires a safe open primary continuation for operational execution. Losing
  that continuation suspends safely, even if closed contacts remain. Historical
  presentation/lineage cannot unblock execution.
- Containment is bounded defensive responsibility, not guaranteed continuous
  physical occupation. The quarter-roster budget, minimum-one rule for multi-unit
  formations, readiness, capacity, friendly routes and existing order ownership
  can leave thin or uncovered components. Active offensive/reserve cohorts are not
  automatically converted into pocket-reduction forces.
- Secondary open spans use conservative prior-overlap clipping. Complete loss of
  their overlap retires the component instead of guessing a replacement sector.
- Control invalidation remains the repository's event-driven per-order corridor
  check; it does not yet have a global spatial index of formations. Reconciliation
  rebuilds the affected order's bounded topology, not an incremental edge patch.
  Explicit oversized diagnostic projection policies retain their legacy full-map
  boundary query. None of these scans runs for settled frontages or UI highlights.
- Native playtesting remains: render/hover/click every component across split,
  merge, disappearance and pause; cycle highlights; inspect closed seams, sector
  marks, labels and warning rails at supported zoom/UI scales; measure sustained
  FPS with many formations. The automated geometry/continuity tests and startup
  smoke do not substitute for those checks.
- Supply, isolation penalties, surrender, pocket-reduction AI, counterattack or
  breakout AI, new offensive behavior, new combat/retreat resolution, strategic AI,
  logistics, networking, save/load/replay and ad-hoc creation remain excluded.
