# Frontage Topology V1 completion

This completes the existing topology milestone. It adds no offensive behaviour,
defensive AI, supply/isolation effects, pocket reduction, surrender, combat or
retreat rules, networking, save/load, or formation creation.

## Reproduced causes

Both failures were reproduced headlessly before changing the rules, using normal
`ReplaceMovementPlan` commands and the common authoritative territorial-entry path.
The final topology was not constructed directly.

| Failure | Earliest authoritative loss | Correction |
| --- | --- | --- |
| Boundary cutoff | The old secondary-open admission clipped contact between its first and last surviving old edges. The final real edge from friendly `(2,3)` to opposing `(1,3)` was `OutsideRetainedSpan`; adjacent primary-span clipping also omitted inherited contact. The map boundary was absent from endpoint semantics. | Exact map-boundary anchors and authoritative local contact replacement retain complete inherited open contact. No external boundary edge becomes frontage. |
| Large encirclement | With a 14-edge authored reference, the 84-edge maximum first clipped the growing main at movement step 18, `(7,3)`. Omissions increased as the ring grew. At step 24, capture `(1,3)`, the single-chain projector selected an arc of the now-closed remnant. The topology's open-to-closed guard then published `NoConnectedBoundaryPath`, clearing primary and secondaries together. | Compare continuity with all inherited descendants, preserve the safe open source, and allow proven accumulated contact beyond the authored-length limit. The main survives while the pocket receives a separate ID. |

The boundary scenario used a playable map ending at `r=3` and a roster Battalion
moving through `(1,1)`, `(2,1)`, `(2,2)`, `(2,3)`. Before correction it ended with
16 primary edges and seven secondary-open edges. It now has 18 primary edges and
eight complete secondary edges, with both secondary endpoints anchored.

The large scenario used a roster Battalion moving along `(1..10,-3)`, then
`(10,-2..3)`, then `(9..1,3)`. The main now grows to 106 edges and closes the
encirclement into a 52-edge open main plus a 52-edge closed component. A second
scenario variant creates the opposing faction's ordinary frontage too, partitions
the enclosure into two secondary components, reduces it, and merges the pockets
through an opposing Battalion's normal movement. Both primary IDs survive.

These are reproduced causes of the reported failure classes. The screenshots do
not contain an F4 edge/rejection dump, so the precise rejection in those native
frames cannot be independently recovered from the images. Their zero conversion
failures and absence of pending retention are consistent with committed
authoritative unresolved geometry, rather than a failed rail conversion.

## Responsibility, continuation and boundaries

`FrontBoundaryAnchor` uses `FrontSealingBoundary::PlayableMap`, an exact integer
corner, canonical external physical-edge identity, present inside coordinate and
outward direction. It proves actual map absence, including coordinate-domain
limits. A present untraversable tile is not this boundary type. Only the current
map-domain boundary is implemented; future sealing types require actual domain
data. Anchor identity is deterministic and serializable.

Components remain either open contact chains or closed contact cycles. An open
secondary can be boundary anchored without becoming a closed cycle. Ordinary
open, closed inland, and boundary-anchored open components can coexist. Anchors
prove endpoint termination; they do not assert logistical isolation.

Each ordered control change compares the six incident contacts before and after
the change. New contact inherits component parents only when every removed
contact belonged to that order. Unchanged neighbouring contact is never acquired
by this operation. A partial ownership replacement invalidates that continuation
attempt and leaves the existing bounded projector to determine safe responsibility.
This works for both factions and requires no nominal echelon or captor-role rule.
The neighbouring-formation regression confirms that a Corps member's movement
inside another formation's span does not grant that span to the Corps.

Pending contact replacements are authoritative state separate from the committed
topology snapshot. They preserve ordered intermediate changes, clone equality and
serde, while historical presentation remains unchanged. Successful publication
rebases lineage onto the committed component IDs. Explicit source edits retain
the primary source ID using the new authored geometry, and clear old secondary
and pending geometry; they cannot reacquire old pockets from stale history.

The existing four-cell local continuity bound is retained. Its symmetric test
compares the previous primary with **all** its inherited descendants through a
split. The original authored length, endpoint affinity and leash still govern
cold/legacy projection, but do not permanently clip proven accumulated contact.
A safe projected open continuation takes priority; otherwise exact endpoint
continuity and inherited source contact determine the open primary. A closed
remnant cannot win merely by owning more old edges. Ambiguity remains unsafe.

Local discovery follows the current owned frontier and retained components rather
than remaining tied to the original authored coordinates. No radius constant was
enlarged. No full-map or full-unit scan runs per frontage per tick. Control-change
admission retains the existing per-order model, with exact incident-edge checks;
a global spatial index of formations is still outside this milestone.

## Failure scope and consumers

| Scope | Behaviour |
| --- | --- |
| Independent secondary candidate | Invalid geometry, contact, endpoint anchor or duplicated accepted contact rejects the **whole candidate**. Valid primary and independent siblings may publish together. Rejected candidates do not retain live assignments. |
| Continuation attempt / generation | Inconsistent frontier, incomplete responsibility replacement, excessive local change, or ambiguous/no open source rejects continuation. The existing projector may still supply a valid complete result. |
| Whole order | Invalid owner/reference/policy, identity exhaustion, invalid primary, or failure of both safe continuation and projection commits unresolved state and releases live deployment. Historical data cannot unblock execution. |
| Presentation replacement | Every accepted component must convert completely. Pending authority or a failed conversion retains the entire previous presentation batch. A committed unresolved result uses authored warning geometry. |

The compatibility primary result and complete topology publish in the same
authoritative reconciliation. Rendering and hit testing consume exactly the
committed contact edges, including closed seams. Boundary witnesses are never
render or hit edges; ordinary open caps remain sufficient.

Geometry remains independent of staffing, routing, readiness and offensive roles.
Boundary containment uses the existing bounded defensive cohort/sector allocator;
the quarter-roster budget and friendly-only deployment are unchanged. Existing
valid main assignments are retained. Owning HQ responsibility remains primary;
subordinate cohorts can use secondary responsibility through the existing generic
rules. HQ hysteresis and friendly-only routes are unchanged.

Offensives remain bound to their primary component. A focused regression also
protects the case where a short rear-facing open child and a forward open child
each retain one old endpoint: the safe projected forward source wins, so the
secondary exclusion cannot incorrectly block an existing offensive step. No
secondary pocket inherits an objective, reserve exploitation, or new offensive.

F3/F4 now expose boundary witnesses, continuation outcome/rejection, original
projection rejection and component-local rejection. F4 also prints an unresolved
result with zero contact rows. These observations and work counters remain
disposable; they never drive eligibility, retries, identity or reconciliation.

## Measured work

Counts include setup where the original fixture did. A slash separates before
and after. These measure deterministic work, not native FPS or zero CPU overhead.

| Work | Boundary A | Large single-side B | V2 Cautious | V2 Balanced | V3 sustained open |
| --- | ---: | ---: | ---: | ---: | ---: |
| Boundary edges examined | 4,260 / 4,260 | 34,986 / 35,652 | 6,318 / 6,312 | 14,346 / 14,340 | 35,130 / 35,130 |
| Topology rebuilds | 5 / 5 | 26 / 26 | 5 / 5 | 11 / 11 | 22 / 22 |
| Discoveries | 6 / 6 | 27 / 27 | 5 / 5 | 11 / 11 | 24 / 24 |
| Lineage comparisons | 5 / 5 | 24 / 26 | 5 / 5 | 11 / 11 | 26 / 26 |
| Splits / merges, after | 1 / 0 | 1 / 0 | 0 / 0 | 0 / 0 | 1 / 0 |
| Responsibility/sector reassignments | 7 / 7 | 6 / 7 | 0 / 0 | 0 / 0 | 1 / 1 |

The added B lineage/assignment work is the now-valid secondary component. V2
boundary enumeration is six edge checks lower; its planner/path/intent/deviation
counts and all gameplay expectations are unchanged.
V3 retains **every pre-existing measured counter**, including 133 planner
revisions, 145 ordinary paths, 19 exploitation paths, 79 intent writes, 106,355
projection-distance comparisons, eight combats, six secured combat breaches,
four commitments and two participants reaching depth two.

New work is counted separately:

| Scenario | Incident control-edge checks | Frontier entry writes | Symmetric continuation comparisons |
| --- | ---: | ---: | ---: |
| Boundary A | 48 | 22 | 1,648 |
| Large single-side B | 300 | 146 | 101,980 |
| Both factions through two pockets, reduction and merge | 768 | 376 | 243,482 |
| V2 Cautious / Balanced | 72 / 156 | 36 / 74 | 1,448 / 5,370 |
| V3 sustained open | 312 | 152 | 67,523 |

The full two-sided scenario records 111,456 boundary examinations, 67 rebuilds,
87 discoveries, 127 lineage comparisons, four splits, two merges and seven
responsibility reassignments. Adding 1,000 distant map cells leaves the measured
local topology work unchanged. Each new scenario settles for 200 ticks and then
measures another 200: **every work counter is zero**. Passive audits, selection
and pending presentation perform no authoritative topology work.

## Verification

**836 tests pass**, none failed or ignored: 334 app, 43 core, 458 simulation and
one mapgen CLI test. Added **19 regressions**: three boundary-anchor tests, five
component-admission tests, seven completion/scenario tests and four app tests.
The added regressions cover boundary anchors and integer limits, primary and
secondary failure scope, both movement scenarios, source identity, neighbouring
ownership, serialized pending history, assignments/HQ, exact render/hit edges,
pending-generation retention, and settled/focused work.

| Exact command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check $taskIncludedFiles` | All 17 literal `include!` files passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 836 passed, repeated successfully after the final diagnostic change |
| `cargo test --workspace contact_audit -- --nocapture` | 11 passed: six app, five simulation |
| `cargo test -p ech_sim topology_` | 28 passed |
| `cargo test -p ech_sim topology_completion_ -- --nocapture` | Seven passed, including both command scenarios |
| `cargo test -p ech_sim headquarters` | 17 passed |
| `cargo test -p ech_sim v2_sustained_corps_workload_measurement -- --nocapture` | Passed both postures, before and after |
| `cargo test -p ech_sim v3_sustained -- --nocapture` | Both passed, before and after |
| `cargo test -p ech_app --bin ech_app topology_ -- --nocapture` | Seven passed |
| `cargo test -p ech_app --bin ech_app` | 334 passed |
| `cargo run -p ech_mapgen` | Passed; expected GIS-placeholder output |
| `cargo run -p ech_app` | Built, opened a responding titled window, then closed successfully |
| `git diff --check` | Passed |
| `git diff --cached --name-only` | Empty |

Include paths were enumerated with `rg --files crates -g '*.rs'` and each literal
`include!("...")` resolved relative to its source directory, following AGENTS.md.
Final command logs are `%TEMP%/ech-completion-final-*.log`; before/after scenario
and sustained logs are `%TEMP%/ech-completion-{scenarios-baseline,scenarios-final,
v2-baseline,v2-after,v3-baseline,v3-after}.log`. Intermediate failures identified
incomplete-frontier handling, rear-child source selection, explicit-edit source
identity and fixture issues; those attempts are not reported as successful runs.

Native smoke launched `cargo run -p ech_app` with `Start-Process -WindowStyle Hidden`
and the repository working directory. The uniquely matching executable, started
after that launch, exposed a responding **Project Echelon** window. Its
`CloseMainWindow()` returned true; both app and cargo exited within the waits.
WMI parent inspection was unavailable, so identification used the exact executable
path, recorded launch time and unique titled process. Logs and observed booleans
are `%TEMP%/ech-completion-native-{stdout,stderr}.log` and `-result.json`.
No panic was logged. Startup does **not** verify native topology appearance,
pointer alignment, F3/F4 readability, occlusion, flicker or FPS.

No dependencies, pinned versions, manifests, lockfiles or repository build
settings changed. Commands reuse the pre-existing temporary build directory:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'ech-v3-stabilisation-target'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
```

## Repository safety and files

Initial status was **19 modified tracked files and seven untracked files**, all
unstaged. Initial tracked diff: **1,504 insertions / 37 deletions**. Byte copies
and initial status were preserved under `target/frontage-completion-baseline`.
The existing V1 implementation and stabilisation hunks were preserved.

This task changes these 17 existing files:

```text
AGENTS.md
README.md
assets/rules/README.md
crates/ech_app/src/diagnostics.rs
crates/ech_app/src/frontline.rs
crates/ech_app/src/frontline/contact_audit.rs
crates/ech_app/src/frontline_integrity_tests.rs
crates/ech_app/src/operational_ui.rs
crates/ech_sim/src/diagnostics.rs
crates/ech_sim/src/frontline.rs
crates/ech_sim/src/frontline/contact_audit.rs
crates/ech_sim/src/frontline/topology.rs
crates/ech_sim/src/lib.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/frontage_topology.rs
docs/architecture.md
docs/prototype-scope.md
```

New files:

```text
crates/ech_sim/src/frontline/boundary_anchor.rs
crates/ech_sim/src/frontline/component_validation.rs
crates/ech_sim/src/frontline/continuation.rs
crates/ech_sim/src/state/frontage_completion_tests.rs
docs/frontage-topology-v1-completion-report.md
```

All nine other initially dirty files remain byte-for-byte unchanged:
`combat.rs`, `toolbar.rs`, simulation `offensive.rs`, the three offensive
state implementation files, `frontage_topology_tests.rs`, and the two prior
topology reports. AGENTS.md gains one durable invariant covering open anchored
containment, authoritative pending contact history, source continuity and whole
secondary-candidate rejection; it is not a milestone changelog.

Pure Rust, ordered stable IDs, exact integer geometry and retained serializable
history preserve the future multiplayer boundary. No presentation identity enters
authority. New ownership and allocation use `FormationId`, effective membership
and stable UnitIds, so future capable ad-hoc formations need no topology redesign.

Nothing was reset, reverted, checked out, cleaned, stashed, staged or committed.
Native visual/pointer/F3/F4/occlusion and sustained FPS checks remain separate from
automated tests and startup/close smoke.

Final status is **19 modified tracked files and 12 untracked files**, all unstaged.
Tracked `git diff --stat`: **1,995 insertions / 52 deletions**; those totals include
the pre-existing milestone changes and exclude untracked files. The 22-file task
list above is the comparison against the preserved session baseline.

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
?? crates/ech_sim/src/frontline/boundary_anchor.rs
?? crates/ech_sim/src/frontline/component_validation.rs
?? crates/ech_sim/src/frontline/contact_audit.rs
?? crates/ech_sim/src/frontline/continuation.rs
?? crates/ech_sim/src/frontline/topology.rs
?? crates/ech_sim/src/state/frontage_completion_tests.rs
?? crates/ech_sim/src/state/frontage_topology.rs
?? crates/ech_sim/src/state/frontage_topology_tests.rs
?? docs/frontage-topology-v1-completion-report.md
?? docs/frontage-topology-v1-report.md
?? docs/frontage-topology-v1-stabilisation-report.md
```
