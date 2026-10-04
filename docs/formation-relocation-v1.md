# Formation Relocation and Deployment v1

Project Echelon adds an explicit formation relocation command to the existing
simulation command boundary. The accepted counter artwork, inspector-first
interaction, force views and hierarchy workflows remain the baseline.

## Preserved controls and regression baseline

The baseline was inspected before editing at Git revision
`3e88051d1160b9872511523eee0dbef1d487f72f`, including the root `AGENTS.md`,
architecture, command-input compatibility, force presentation, movement,
defensive deployment and encounter documentation. No nested `AGENTS.md` or
`AGENT.md` was present. The starting Git worktree was clean.

| Input | Existing meaning retained |
| --- | --- |
| Plain left-click Battalion or physical HQ | Inspect/select that physical UnitId. |
| Completed unmodified HQ double-click | Select its represented formation through the canonical FormationId path. |
| Formation summary single/double-click | Browse exact local presence / explicitly select the whole formation. |
| Ctrl-left physical counter, OOB unit or inspector member | Toggle the stable physical UnitId once. |
| Ctrl-left formation OOB row | Toggle an eligible FormationId through canonical selection. |
| Shift-left | Retain the existing surface-specific add/toggle behavior; Ctrl takes priority when both are held. |
| Plain right-click | Existing contextual physical-unit movement/advance/attack. Selecting an HQ does not turn this into formation relocation. |
| Shift-right | Append the ordinary movement/advance waypoint. |
| Ctrl-right | Consume the hierarchy-intended gesture without movement and show the existing unavailable-attachment feedback. No runtime attachment command was found in the baseline. |
| Ctrl-HQ with an eligible selected Corps frontline | Existing direct-subordinate line-participation shortcut gets first refusal. |
| Box drag; Shift-box drag | Replace / add physical units; cancelled gestures issue no commands. |
| Middle-button pan and keyboard/wheel camera controls | Existing camera behavior; camera motion cancels pending counter clicks. |
| Create Corps / Form Army | Existing explicit hierarchy transactions; no reparenting by relocation. |
| Space; 1-5 | Pause/resume; existing simulation speeds. |

Tactical, Formations and Macro remain presentation-only views. Automatic
projected-diameter thresholds remain 72/88 logical pixels between Tactical and
Formations and 36/44 between Formations and Macro. Explicit overrides retain
Auto, Macro, Formations and Tactical. Physical HQs stay separate from Battalion
counts, local summaries do not become command rosters, and camera motion does
not alter effective membership.

The relevant pre-existing regression surfaces include:

- `selection`: exact physical selection, HQ double-click, modifier capture,
  cancellation and effective descendant selection.
- `oob_panel`: completed Ctrl workflows and combined terrain/OOB/inspector
  physical selection.
- `hierarchy_input`, `hierarchy_toolbar`, `toolbar_grouping` and `command_cards`:
  actual eligible sources, rejected mixed sources, paused admission, Corps and
  Army creation, and retained command-card access.
- `frontline`: Ctrl-HQ direct-subordinate assignment and shared UI capture.
- `macro`, `overview`, `counter_access` and `operational_ui`: exact membership,
  attachment/expiry, physical HQ exclusion, all three views, hysteresis and
  command-free browsing.

## Existing command and persistence boundaries

`ech_sim` owns commands, formation/OOB records, effective operational membership,
physical units, occupancy, movement, combat and deployment. `ech_app` owns
selection, previews, widgets and render caches. Faction commands enter through
`GameState::apply_faction_command` and ordinary authoritative admission.

Ordinary movement preserves stable UnitIds and rechecks occupancy/capacity at
each step. HQs use friendly-control movement. The existing stacking limit is
four points; current Battalions and physical HQs each cost one. Existing direct
player movement and queues take precedence over defensive automation. Plan
ownership must remain explicit after an early participant arrives.

The repository has serializable command/domain records and deterministic cloned
GameState continuation, but no complete save-file or replay transport. This
milestone does not add a second persistence framework or claim a complete
save/load workflow.

## Player workflow

Select one formation through its existing OOB/inspector formation action or
completed HQ double-click. In the contextual **Formation Relocation** panel,
choose **Reposition Formation**, click a loaded terrain cell for the physical
HQ destination, and choose one of the six explicit grid-facing buttons. Facing
is independent of camera rotation. Inspect the dashed proposed destinations,
HQ cross/facing arrow and formation areas, then **Confirm**. **Cancel preview**
or Escape discards only the draft.

Confirmation visibly queues authoritative revalidation, including while paused.
An accepted command does not move any unit until ordinary simulation ticks run;
Space resumes the clock. The panel reports participant arrivals and physical HQ
arrival separately. **Cancel relocation** releases a retained admitted plan.
Plain right-click continues to order physical units after leaving the preview.

Corps, Army and other unsupported levels explain the v1 scope and direct the
player to an eligible child Regiment, Brigade or Division. An eligible source
must be active, independently commandable and own an actual physical HQ.
HQ-less organic Regiments do not receive invented HQs or borrowed command-host
substitutes.

## Layout and admission

`GameCommand::RepositionFormation` carries a serializable proposal with stable
formation/unit identities, exact effective membership, physical HQ identity,
explicit facing, destinations, ordinary routes and observed order revisions.
The read-only preview and admission call the same deterministic planner.
Admission re-derives the whole proposal before any order, ownership or ID
allocator changes. Changed membership/HQ identity or a changed proposal requires
an explicit fresh preview. A preview is neither a reservation nor a promise.

The source HQ is fixed at the chosen destination. Effective descendants and
actual subordinate physical HQs are included once. Battalions belong to their
nearest actual Regiment; without one, their nearest actual Brigade or the
selected formation supplies the fallback cohort. Direct and ad hoc attachments
therefore remain actual members without fictional formation records.

Groups are ordered by stable FormationId. The common three-Regiment Division
gets three forward areas distributed across the requested facing, with coherent
nearby destinations inside each area's bounded Voronoi region. One group is
centred; two groups split across the facing; additional groups form further
rows of at most three. Subordinate physical HQs prefer the rear of their own
area. Existing role and friendly-movement restrictions still apply. This is a
default arrangement rather than an immutable ring or a requirement that every
Division contain nine Battalions.

V1 bounds are 64 physical participants, 16 groups, a radius-two candidate area,
4,096 visited route nodes per participant and 65,536 total route nodes per
proposal. The planner reuses the existing friendly-control deployment route
solver and its bounded detour corridor. It respects current terrain, hostile
occupancy, stack capacity and unrelated inbound destination reservations, and
assigns distinct participant destination cells. Greedy bounded allocation can
reject a layout that a wider or different search could find. Search-budget
exhaustion and failure to find a complete local deployment explicitly describe
that limit; neither proves global impossibility.

## Execution and ownership

Admission installs ordinary `MovementOrder` records with
`MovementPlanSource::FormationRelocation { plan_id }`. There is no teleport,
position write, combat immunity or synthetic arrival. Coherence applies to
destinations, not to a rigid marching pattern. Participants must be currently
eligible; existing engagement, routing, defeat and blocked-order restrictions
are not a new withdrawal mechanism.

The plan retains per-unit ownership through travel and arrival so frontline,
defensive, reserve, offensive and HQ automation cannot immediately overwrite it.
Completion requires every admitted participant physically at its own valid
destination; HQ arrival or an empty movement queue is insufficient. Completed
plans retain the player's hold until explicit cancellation or later accepted
manual supersession.

An accepted later manual Move, Advance, Attack, append or clear releases only
the admitted affected units. Rejected manual commands preserve their prior
relocation ownership. Released participants are retained as explicit history
and are never automatically reclaimed. The remaining plan is inspectable and
cannot report complete while an admitted participant is released or stalled.
Cancelling a plan clears only movement still owned by that plan, preserving
later manual orders and unrelated formations.

Changed effective membership or HQ identity releases the old snapshot and its
owned routes; a fresh plan is required and new attachments are not silently
absorbed. Interrupted routes, contact, eligibility loss or a destination losing
friendly control produce inspectable stalled reasons. V1 performs no automatic
route repair or target oscillation. Normal movement retains its existing
capacity-block retry behavior.

Proposal counters report candidate cells, route requests and visited nodes
separately from ordinary movement execution. Preview planning runs on explicit
destination/facing changes and admission, not each render frame. Progress reads
perform no routing. Fully released historical plans do not retain active
per-tick ownership work. Bevy owns only draft/panel/mesh caches.

## Defensive regression launches

The existing finite encounters use the existing local V3 package; they do not
regenerate maps or install an opponent planner. Their exact commands are:

```powershell
cargo run -p ech_app -- --scenario=italy-v3-defence-adequate
cargo run -p ech_app -- --scenario=italy-v3-defence-gap
cargo run -p ech_app -- --scenario=italy-v3-defence-overextended
cargo run -p ech_sim --example defensive_encounter -- --case=adequate --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/formation-relocation-v1/adequate.csv
cargo run -p ech_sim --example defensive_encounter -- --case=gap --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/formation-relocation-v1/gap.csv
cargo run -p ech_sim --example defensive_encounter -- --case=overextended --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/formation-relocation-v1/overextended.csv
```

The package at `map-generation/output/northern-italy-v3` is a pre-existing
ignored local output. Missing assets must be reported, never regenerated or
silently replaced for this verification.

## Baseline defensive verification

Before simulation edits, the three 600-tick headless commands above ran against
the current freshly built source with exit code 0. CSVs, logs and a copy of the
baseline runner are retained locally in `target/relocation-checks/baseline/`.
The final `(required, occupied, incoming, empty)` physical-position tuples were
`(4, 4, 0, 0)` for Adequate and Gap and `(8, 3, 0, 5)` for Overextended. The latter
count is the evolved 600-tick frontage, not its six initial positions.

## Implementation and verification record

The same three headless encounters ran again against the relocation
implementation for 600 ticks each, with exit code 0. The actual output paths
were `target/relocation-checks/after/{adequate,gap,overextended}.csv`; adjacent
logs contain the Cargo invocation and exit result. The comparison command was:

```powershell
python tools/analyse_defensive_encounter.py target/relocation-checks/baseline target/relocation-checks/after --output=target/relocation-checks/comparison.json
```

All 1,803 before/after snapshots agree in every non-timing field. This includes
exact unit positions, orders, provenance, combat state, frontage observations
and deterministic work counters, not merely final occupancy. The 600-tick final
physical tuples match the baseline above.

| Encounter | Before median / p95 tick microseconds | After median / p95 tick microseconds |
| --- | ---: | ---: |
| Adequate | 10 / 3,245 | 12 / 3,210 |
| Gap | 11 / 3,296 | 10.5 / 3,140 |
| Overextended | 8 / 27 | 9 / 32 |

These are debug-build observations on this workstation while development work
was active, not performance requirements. The runner times
`advance_one_tick`; trace formatting, index checks and observation are outside
the measured interval. Relocation proposal work is measured separately.

`cargo test -p ech_sim relocation -- --nocapture` passed all 19 relocation tests;
the log is `target/relocation-verification/sim-focused.log`. Self-contained
fixtures cover three-Regiment layout, irregular Brigade/Regiment counts, real
subordinate HQs, Brigade/ad hoc/effective attachments and expiry, all six
facings, separate HQ arrival, hostile/impassable/edge/capacity restrictions,
wrong authority, forged/stale proposals, rejected-plan equality, cancellation,
accepted-only manual overrides, interrupted routes and live membership change.
An enabled defensive-frontline test runs through participant arrival and
completion, then forces reconciliation to verify both Battalion and HQ holds.
Serializable commands/retained relocation records round-trip and resume
identically alongside a cloned GameState; this is not a complete save-file test.

The clear three-Regiment fixture visits 172 candidates, makes 10 route searches
and visits 2,704 route nodes for one proposal. A long-map production-preview
fixture exhausts exactly 4,096 HQ route nodes, returns the explicit budget
rejection and leaves authoritative state equal. After admission, 240 ordinary
travel/hold ticks perform zero new movement searches. Clearing disposable work
diagnostics does not change proposal admission.

The final workspace commands passed. Exact argument vectors, exit codes and
wall-clock durations, including the expanded 31-file `include!` formatting
command, are retained in
[`target/relocation-checks/final/results.json`](../target/relocation-checks/final/results.json).

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check` on all 31 `include!` source files | Passed; exact file arguments in `results.json` |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 1,276 passed, 0 failed; 3 existing external-V3-package tests ignored |
| `cargo test -p ech_app macro -- --nocapture` | 30 passed |
| `cargo test -p ech_app overview -- --nocapture` | 22 passed |
| `cargo test -p ech_sim relocation -- --nocapture` | 19 passed |
| `git diff --check` | Passed; existing CRLF normalization notices only |

Workspace passing counts are app 568, core 70, mapgen 2 and simulation 636.
The suite includes existing Ctrl-selection, HQ double-click, hierarchy creation,
attachment-gesture guards, all three force views and exact membership tests.
New app checks include proposal purity, queued paused admission, idle cache
behavior, physical/local inspector exclusion, preview mesh winding and Escape
retaining the active battle while cancelling a relocation draft. Authority and
stale proposal rejection are tested at the simulation boundary.

No dependency versions, scenario definitions or map assets changed. No map
generator was run, no physics/picking dependency was added, and no save or
network framework was introduced. Nothing was committed, pushed or merged.

## Native application demonstration

The final native run used the unchanged Northern Italy V2 scenario and its
existing 2nd Division. It passed 27 production-input checkpoints in 37.03 seconds
and exited with code 0. The route selected the Division through a completed HQ
double-click, rejected a destination, cancelled the draft with Escape, selected
a rear HQ destination/facing, confirmed while paused, resumed at the ordinary
Speed 3 setting and observed physical travel to all ten admitted destinations.
It then demonstrated explicit cancellation, a later ordinary physical-HQ
right-click override, continued travel without reclaiming that HQ, and
double-click reinspection of the retained stalled plan.

The authoritative trace first observes the HQ arrived at tick 31 and the whole
ten-participant plan complete at tick 76. Completion preserves all three real
Regiments and their three Battalion assignments. The trace records each
participant's stable ID, actual coordinate, assigned destination, cohort,
relocation owner, movement provenance and status; visual alignment alone is not
the correctness evidence.

Three measured production-UI preview rebuilds took 13.073, 10.491 and 10.093 ms
in this debug run. Each examined 172 candidates and made ten route searches;
they visited 691, 553 and 553 nodes respectively. These explicit preview
measurements exclude ordinary movement execution and do not establish a timing
limit on other maps or machines.

Input was injected through framework cursor events and `ButtonInput` before
Bevy UI focus, then travelled through normal selection, picking, buttons and
the command queue. The probe neither assigned positions/orders nor forced
simulation ticks. Native rendering and production input dispatch were verified;
manual OS mouse gestures were not. Desktop discovery failed with native pipe
error 2, so no manual desktop-input claim is made.

Normal interactive launch, from the repository root:

```powershell
cargo run -p ech_app -- --scenario=italy
```

Reproduce the renderer probe with a disposable capture directory:

```powershell
$env:ECH_RELOCATION_CAPTURE = 'target/relocation-verification/reproduction'
cargo run -p ech_app -- --scenario=italy
Remove-Item Env:ECH_RELOCATION_CAPTURE
```

The actual final evidence executable was built separately to avoid replacing
another running application:

```powershell
cargo rustc -p ech_app --bin ech_app -- -o E:/Project-Echelon/target/relocation-verification/bin/ech_app.exe
```

That build passed, with the two expected rustc alternate-output routing warnings.
It was launched with `ECH_RELOCATION_CAPTURE=target/relocation-verification/native-final`
and `--scenario=italy`, using `Start-Process -WindowStyle Hidden` from the
repository root. Standard output/error, assertions, full-size captures and the
CSV trace are retained in `target/relocation-verification/native-final/`.

The same final executable also passed the existing normal-Italy command-input
route with 23 checkpoints and exit code 0: Ctrl physical-HQ selection, exact
membership in all three force views, Create Corps, Form Army, mixed-source
rejection and the guarded Ctrl-right attachment gesture. This second run used
`ECH_COMMAND_INPUT_CAPTURE=target/relocation-verification/regression-final-source`
and `ECH_COMMAND_INPUT_NORMAL_SOURCES=1` with `--scenario=italy`. Its raw
assertions and frame trace remain in that local capture directory.

The small review set contains the
[destination/facing preview](../artifacts/formation-relocation-v1/preview.png),
[all-participant arrival](../artifacts/formation-relocation-v1/arrived.png),
[rejected destination](../artifacts/formation-relocation-v1/rejected.png) and
[retained manual override](../artifacts/formation-relocation-v1/manual-override.png),
plus [authoritative trace](../artifacts/formation-relocation-v1/authoritative-trace.csv),
[assertions](../artifacts/formation-relocation-v1/assertions.txt) and
[reproduction/evidence notes](../artifacts/formation-relocation-v1/README.md).
Full-size rejection, cancellation and travel checkpoints remain under `target/`.

## Changed files

Repository and documentation:

- `.gitignore`
- `README.md`
- `docs/architecture.md`
- `docs/command-input-compatibility-v1.md`
- `docs/formation-relocation-v1.md`

Application command integration, preview, input guards and native probe:

- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/combat.rs`
- `crates/ech_app/src/counter_ui_probe.rs`
- `crates/ech_app/src/frontline.rs`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/relocation.rs`
- `crates/ech_app/src/relocation_probe.rs`
- `crates/ech_app/src/selection.rs`
- `crates/ech_app/src/session.rs`
- `crates/ech_app/src/simulation.rs`

Authoritative planning, movement ownership, automation priority and tests:

- `crates/ech_sim/src/command_authority.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/movement.rs`
- `crates/ech_sim/src/orders.rs`
- `crates/ech_sim/src/relocation.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/cohesion.rs`
- `crates/ech_sim/src/state/defensive.rs`
- `crates/ech_sim/src/state/frontage_topology.rs`
- `crates/ech_sim/src/state/offensive_planner.rs`
- `crates/ech_sim/src/state/offensive_reserves.rs`
- `crates/ech_sim/src/state/relocation.rs`
- `crates/ech_sim/src/state/relocation/tests.rs`
- `crates/ech_sim/src/state/unit_duty.rs`

Curated evidence:

- `artifacts/formation-relocation-v1/README.md`
- `artifacts/formation-relocation-v1/preview.png`
- `artifacts/formation-relocation-v1/arrived.png`
- `artifacts/formation-relocation-v1/rejected.png`
- `artifacts/formation-relocation-v1/manual-override.png`
- `artifacts/formation-relocation-v1/authoritative-trace.csv`
- `artifacts/formation-relocation-v1/assertions.txt`
- `artifacts/formation-relocation-v1/results.json`
