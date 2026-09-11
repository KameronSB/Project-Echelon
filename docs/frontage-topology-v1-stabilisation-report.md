# Frontage Topology V1 stabilisation

## Findings and corrections

The reported sequence was a Corps offensive, territorial captures, pocket/salient
formation, further changes, then paused inspection. Deterministic tests cover that
sequence through the existing sustained combat/offensive fixture and local pocket
transitions for both owning factions. No missing authoritative **eligible** edge
was reproduced. This does not identify every unrecorded native stretch: exact
screen/hex evidence was unavailable, so remaining native gaps must be classified
with the new selected-front audit rather than assumed to be occlusion.

| Apparent gap / cause | Finding |
| --- | --- |
| Continuing faction contact beyond a responsibility endpoint | Legitimate. Local search contacts are broader than authored responsibility. The ordinary fixture owns 14 of 30 examined contacts; 16 are outside its primary span. |
| Missing authoritative edge within accepted responsibility | None reproduced across capture, split, reduction, merge, disappearance, routing, defeat, zero staffing and sustained offensive execution. Ownership/lineage algorithms were not changed. |
| Raised-terrain endpoint gap | Confirmed presentation bug. A rail join used only the two edge-tile heights; the third tile sharing an open endpoint could bury part of the wide join. Heights now include all three incident tiles. No edge was added. |
| Incomplete converter result accepted as a complete component | Confirmed defensive-check gap with fault injection. The cache accepted `Some(segments)` without checking count/degeneracy/joins. It now rejects the whole replacement if any component lacks an edge, contains non-finite/collapsed geometry, or has mismatched shared joins. This was not reproduced as the cause of the native observation. |
| Closed-cycle canonical seam | No authoritative seam loss reproduced. Exact corner-degree and world-join tests cover the closing edge. ID, orientation and seam-retention rules remain unchanged. |
| Containment capacity / unit roles | Not a geometry filter. Removing every participating formation, routing the cohort or defeating it retains the same complete components. Assignment shortfalls remain separate. |
| Combat labels | Label backing was 94% opaque and can cover valid rails while retaining geometry and hits. During frontline inspection, idle backing is now 62% opaque; text, hover/selection emphasis and pointer regions remain unchanged. |
| Unit counters / camera occlusion | Dense-unit state does not delete mesh or hit edges. Actual screen occlusion still depends on camera and counter placement; it has not been claimed as the explanation for every reported native gap. F3 offset witnesses help trace contact around presentation clutter. |

No defensive AI, supply/isolation mechanics, pocket reduction, counterattacks,
offensive policy, combat resolution, allocation policy or formation creation was added.

## Contact responsibility and audit

One stable authored order still owns the effective topology. A local candidate
contact is an owning-faction cell adjacent to a present non-owner cell, including
neutral control, in the existing four-cell discovery neighbourhood of current
primary/prior components. This is not a global claim over faction contact.

Responsibility contains the primary projected endpoint-to-endpoint span, retained
secondary open spans between their first/last previous-overlap edges, and complete
locally related closed cycles admitted by the existing lineage rules. The audit
records `OutsidePrimarySpan`, `OutsideRetainedSpan`, `NoLocalLineage`,
`InvalidLocalGraph` and `UnresolvedTopology` separately. No omission reason depends
on Battalion count, Organisation, routing, reserve withholding or offensive roles.

`FrontContactAudit` is a disposable per-order observation captured from boundary
enumeration and eligibility decisions already performed by reconciliation. It is
excluded from authoritative equality and does not participate in serialization,
identity allocation, planning or retry decisions. A cleared observation is
unavailable; querying it never reconstructs topology or scans the map.

Select the frontage and press **F3**. The readout compares local contacts, eligible
edges, committed component edges, actual base-rail submissions and cached hit
segments, with component IDs/types and generation labels. The map uses offset
**dashes** for local contact, **bars** for committed ownership and **crosses** for
omissions. These debug meshes do not participate in ordinary picking. **F4** prints
exact edge coordinates/physical IDs, component ID/type, omission reason, render/hit
membership and historical-only presentation edges to the terminal.

Pending snapshots are explicitly historical. A conversion failure retains the
entire old batch and is distinguished from a missing edge in the same generation.
Unresolved topology retains the established authored-warning semantics. Display
history never unblocks simulation execution.

## Edge counts and work

The audit itself leaves authoritative edge counts unchanged. Representative
simulation observations below list local / eligible / committed / omitted edges:

| Deterministic state | Local | Eligible | Committed | Omitted |
| --- | ---: | ---: | ---: | ---: |
| Ordinary open line | 30 | 14 | 14 | 16 |
| First penetration shoulder | 32 | 16 | 16 | 16 |
| Two-cell pocket closed | 44 | 28 | 28 | 16 |
| Two closed components | 52 | 35 | 35 | 17 |
| One-cell reduction | 48 | 31 | 31 | 17 |
| Reconnection / merge | 46 | 29 | 29 | 17 |
| Remaining pocket removed | 40 | 23 | 23 | 17 |
| Sustained offensive, first audited generation | 33 | 30 | 30 | 3 |
| Sustained offensive, settled generation | 77 | 75 | 75 | 2 |

Separate app tests compare the actual ownership mesh vertex array and exact
render/hit edge sets to committed components throughout both-faction transitions.
Closed components have exactly matching final/first world joins. In the terrain
regression, buried join vertices fell from **4 to 0**, with the same single
authoritative/render/hit edge. In the injected partial-conversion regression, a
30-edge replacement with one missing cycle edge previously published 29 segments;
it now retains the complete prior 28-edge generation and reports the failure.

The sustained V3 open-front workload retains all baseline counters: **35,130**
boundary-edge examinations, **22** topology rebuilds, **24** component discoveries,
**26** lineage comparisons, one split, 133 planner revisions, 145 ordinary and
19 exploitation paths, 79 intent writes, eight combats and four reserve commitments.
The final **200 ticks perform zero measured work**, including topology.

V2 Cautious/Balanced retain **6,318 / 14,346** boundary examinations and **5 / 11**
topology rebuilds, with unchanged planner/path/intent counts. Diagnostic reads,
paused inspection and local highlighting perform zero authoritative topology work.
Audit storage adds bounded observation/allocation work only when an affected order
reconciles. F3 mesh construction is revision-driven; terrain/complete-conversion
checks run only when converting a presentation generation. There are no new
per-tick full-map scans. Work counts do not claim zero additional CPU cost or native
FPS equivalence.

## Verification

**817 tests passed**: 330 app, 443 simulation, 43 core and one mapgen CLI test.
Stabilisation adds **11 tests**: five simulation, five frontline presentation and
one battle-label readability regression. Existing milestone tests remain in place.

| Exact command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check $taskIncludedFiles` | All 16 literal include files passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 817 passed |
| `cargo test --workspace contact_audit -- --nocapture` | 10 focused tests passed |
| `cargo test -p ech_sim topology_` | 21 passed |
| `cargo test -p ech_sim frontline::` | 79 passed |
| `cargo test -p ech_app --bin ech_app frontline::tests` | 59 passed |
| `cargo test -p ech_sim v2_sustained_corps_workload_measurement -- --nocapture` | Both postures passed |
| `cargo test -p ech_sim v3_sustained -- --nocapture` | Both sustained regressions passed |
| `cargo run -p ech_mapgen` | Expected GIS-placeholder output, exit 0 |
| `cargo run -p ech_app` | Built; responding titled window; app and cargo closed |
| `git diff --check` | Passed |
| `git diff --cached --name-only` | Empty |

The tests exercise exact open/closed coverage, two cycles, seam loss detection,
split/merge/reduction/disappearance, empty containment, routed/defeated units,
matching rendered/hit generations, both factions, pending/paused retention, dense
unit state, disposable audit removal, clone-equivalent progression and settled work.
The terrain and injected partial-conversion regressions were run failing before
their fixes, then passing afterwards. Intermediate fixture compile errors were
corrected; they are not counted as successful verification.

Commands reused the existing temporary V3 build directory with process-local
settings, without changing manifests, dependencies, lockfiles or build configuration:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'ech-v3-stabilisation-target'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
```

Direct include-file checks used the same `rg`/`include!` enumeration documented in
the V1 report. Final logs: `%TEMP%/ech-topology-stab-final-*.log`. Native smoke logs:
`%TEMP%/ech-topology-stab-native-{stdout,stderr}.log` and `-result.json`.

Native startup/close verification reached a responding **Project Echelon** window
after the final build. The initial helper reported its first observed application
closed while cargo remained active, so that attempt was recorded as incomplete.
A follow-up read confirmed the still-running application PID 30056 was the child
of this task's cargo PID 13736. `CloseMainWindow` returned true; both processes then
exited. The confirmed result is in `ech-topology-stab-native-confirmed-result.json`.
No panic was logged. No native executable exit-code value is claimed. This is not
a claim of native gap, pointer, F3/F4, label readability or FPS acceptance.

## Repository safety and changed files

Initial HEAD was `006db5f`; the V1 implementation was already dirty: **18 modified
tracked files and four untracked files**, with `git diff --stat` reporting 868
insertions / 19 deletions in tracked files. The initial status, diff statistics and
byte copies of all 22 dirty files were preserved under
`%TEMP%/ech-topology-stabilisation-start-zxqey9qt` for change attribution.

This stabilisation changes these existing files:

- `AGENTS.md`
- `README.md`
- `docs/architecture.md`
- `docs/prototype-scope.md`
- `crates/ech_app/src/combat.rs`
- `crates/ech_app/src/diagnostics.rs`
- `crates/ech_app/src/frontline.rs`
- `crates/ech_app/src/frontline_integrity_tests.rs`
- `crates/ech_sim/src/frontline.rs`
- `crates/ech_sim/src/frontline/topology.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/frontage_topology.rs`
- `crates/ech_sim/src/state/frontage_topology_tests.rs`

New stabilisation files:

- `crates/ech_app/src/frontline/contact_audit.rs`
- `crates/ech_sim/src/frontline/contact_audit.rs`
- `docs/frontage-topology-v1-stabilisation-report.md`

AGENTS.md now requires staffing-independent geometry, complete non-degenerate
closed render/hit cycles, whole-batch rejection on conversion failure, and passive
coverage observations that cannot become authoritative inputs. These are durable
engineering invariants rather than milestone history.

All nine other initially dirty files remain byte-for-byte unchanged, including
the V1 report, offensive execution/planner/breakthrough changes, simulation work
counters, operational inspector/toolbar and rules documentation. No existing
milestone work was discarded. Component IDs, serialized lineage, seams and
capability/effective-membership ownership remain intact; the additions contain no
Corps-specific authority branch, networking or ad-hoc formation creation.

Final scope is **19 modified tracked files and seven untracked files**, all
unstaged. Final tracked `git diff --stat`: **1,504 insertions / 37 deletions**;
untracked files are excluded from those statistics. Nothing was reset, reverted,
cleaned, stashed, staged or committed.

Final `git status --short --untracked-files=all`:

```text
 M AGENTS.md
 M README.md
 M assets/rules/README.md
 M crates/ech_app/src/combat.rs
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
?? crates/ech_app/src/frontline/contact_audit.rs
?? crates/ech_sim/src/frontline/contact_audit.rs
?? crates/ech_sim/src/frontline/topology.rs
?? crates/ech_sim/src/state/frontage_topology.rs
?? crates/ech_sim/src/state/frontage_topology_tests.rs
?? docs/frontage-topology-v1-report.md
?? docs/frontage-topology-v1-stabilisation-report.md
```

## Outstanding native checks

Repeat the reported Corps sequence, pause after further captures, select the line
and enable F3. Check upper/central pockets and both shoulders against the audit;
F4 records the exact edge IDs needed to distinguish responsibility clipping,
authoritative omission, conversion mismatch and visual occlusion. Confirm complete
closed seams, hover/click alignment, historical retention, label readability and
debug-layer visibility at supported camera/zoom/UI scales. Measure dense-scene FPS
separately. Unit-counter/camera occlusion and the exact original unrecorded gaps
remain native acceptance work, not presumed solved by a startup smoke.
