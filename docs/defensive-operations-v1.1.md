# Defensive Operations V1.1 - Project Echelon

Current policy correction: [Defensive encounter V1](defensive-encounter-v1.md)
requires explicit **Allow local withdrawal** for automatic fallback. Hold and
Preserve Line do not grant that permission. The historical V1.1 behavior and
verification below are retained as a record.

Historical V1.1 report. [Operational Cohesion V1.2](operational-cohesion-v1.2.md)
extends coverage obligations, lifecycle reintegration, fallback selection and
supersession. V1.2 also releases the reservation of completed player offensive
plans while preserving their objectives and history. The verification below
records the V1.1 milestone.

## Using the feature

Select a formation, its physical HQ, or its frontline. The **Defensive Operations**
panel appears below the clock when that selection resolves to owned defensive
frontage. A subordinate inspecting a parent source sees the parent owner explicitly.
The panel exposes enable/disable, Conservative/Balanced/Active posture,
Auto/Small/Standard/Strong reserves, counterattack permission, and Hold/Preserve Line.
Small, Standard and Strong reuse the existing 10%, 20% and 30% policies. Reserve
power and retained reserve count are displayed separately; manual/unavailable
reserves contribute no available power.

Use **Fallback Line**, drag a connected rear stroke, release, and **Confirm line**.
The plan is initially Planned; inspect its owner and segments, then **Execute**.
**Next segment** highlights a segment; **Select participants** uses normal stable
UnitId selection. **Edit** is available before execution. **Cancel fallback** releases
its automatic work. A suspended plan requires **Resume** after the cause is removed;
changed membership or split responsibility can require cancel and re-authoring.
Changing map tools cancels the local draft. A fallback line cannot be drawn through
hostile, missing or impassable cells. Rejections appear in the panel.

Commands are accepted while paused. Planning and physical movement occur on
simulation ticks, so use the ordinary clock Resume control to observe execution.
No function key is needed. F5-F9 remain optional development shortcuts.

## Completion report

1. **F5 root cause.** V1 checked `FrontLineToolState.selected_order` and rejected
   input implicitly while authoring. Formation/HQ selection alone never reached
   the handler. Its headless test directly installed the required frontline
   selection, missing that native workflow. Paused time also produced no movement.
   V1 intent commands themselves worked. The panel resolves formation, physical
   HQ and frontline sources; optional F5 now uses that same selected panel source.

2. **Mouse UI.** The panel shows intent, posture, reserve policy/power/count,
   strongest threat, continuity risk, response count, counterattack permission and
   decision, fallback lifecycle/owner/segments and conflict/rejection reasons.
   It reuses Bevy buttons, the existing command queue, UI scale conversion,
   pointer capture, loop-erased cell drawing and managed mesh primitives. Green
   fallback lines, yellow selected segments/moving participants and red continuity
   warnings remain client-local presentation.

3. **Defaults and migration.** New interactive frontage uses additive
   `CreateDefensiveFrontLineOrder`: normal source creation plus Standard Defence
   (enabled, Balanced, Auto, counters allowed, Preserve Line). Legacy
   `CreateFrontLineOrder` remains passive, preserving authored scenarios/tests.
   Serialized V1 intent without the new policy field deterministically reads as
   Hold. New `DefensiveIntent::default()` uses Preserve Line. Explicit disable
   remains available; disabling defence does not cancel a separately authored
   fallback plan.

4. **V1 verification and fixes.** The original 19-test defensive filter passed
   before editing. V1 reinforcement, physical reserves, manual Move/Attack/Shift,
   relief, hysteresis, counterattack admission and split/merge checks remain.
   Planned player offensives now reserve their source before Execute, and their
   creation/deletion wakes defence and fallback. Accepted edits of automatic
   scoped objectives transfer them to player ownership, preventing later defensive
   deletion. A real corridor test exposed a 16-tick route budget that could not
   traverse a short friendly detour: version-2 defensive rules use 32 ticks while
   retaining the local response radius. Continuity threats receive priority and
   at most one response per radius-2 neighbourhood in a reconsideration, allowing
   reinforcement to precede another response.

5. **Continuity architecture.** `ContinuityRisk` retains component, anchor,
   severity, neighbour/shoulder observations, rear-connection observation, start
   tick and quiet timer. Evaluation covers owned defensive positions and their
   immediate shoulders. Friendly connection searches are radius 3, using actual
   control and local indexes. Narrow necks need a fully observed neighbourhood;
   missing map cells are not treated as hostile shoulders. Lost rear connections
   or repeated nearby losses can raise a narrow neck to Critical. Quiet recovery
   is hysteretic. These observations have no logistical effects.

6. **Relief counterattacks.** The existing primary-lineage, faction-aware combat
   estimator and Offensive Execution path are retained. A local hostile cell can
   qualify without being in recent-loss memory if its capture joins disconnected
   friendly shoulders or widens a threatened narrow neck. Candidates remain
   bounded, adjacent, ready participants with safe donor coverage. There is one
   scoped objective and no exploitation. Reinforcement is preferred for a new
   continuity threat. The corridor integration scenario reinforces, commits an
   ordinary scoped counterattack against an older corridor cell, and recaptures
   through normal movement/combat progression.

7. **Fallback authority.** `FallbackPlanId`, `FallbackPlan`, `FallbackSegment`,
   `FallbackPhase`, `FallbackReason`, commands/results and exact retry inputs are
   serializable authoritative state. IDs and allocator state are retained.
   Phases include Planned, Preparing, Executing, Establishing, Complete,
   Suspended, Cancelled and Failed. Cancelled history is retained. One source
   indexes one current plan; active snapshots never silently acquire attachments.

8. **Parent/subordinate scope.** Only the validated frontage owner can create a
   fallback. Current operational child responsibility and participant positions
   establish ordering; integer weights partition a connected rear chain into
   contiguous segments. Stable FormationIds and UnitIds carry authority. There
   are no new nominal-echelon switches. A three-child fixture includes an
   independently commandable third responsibility; a separate fixture changes
   the owner to a capable AdHocGroup and exercises the same execution.

9. **Physical withdrawal.** Each segment starts with a reserve/rear element when
   available and moves at most one participant at a time. Covering elements wait
   until the segment and adjacent segments have destination anchors. All movement
   uses bounded friendly routes and `MovementPlanSource::Fallback`; it cannot
   teleport or capture. Manual withdrawals may be deeper than automatic ones,
   within the stated bounds. Established targets release old execution duties
   progressively. A completed plan retains rear-position responsibility and
   ordinary defence can assess those positions. Existing HQ positioning receives
   established rear-facing references and revisions; fallback never directly
   orders HQ movement or includes HQs as assault participants.

10. **Topology boundary.** Rear position intent is separate from contact geometry.
    It does not overwrite territory, manufacture edges in committed topology,
    splice components or bypass complete-generation validation. Existing contact
    rendering can therefore remain forward of a withdrawing force until normal
    territorial changes move contact. Admission requires one resolved component;
    a split suspends execution before defensive planning can act on stale scope.
    A later merge does not silently resume the plan. Component identity migrates
    only through existing continuation lineage.

11. **Manual priority.** Direct/group Move, Attack and Shift queues are never
    imported, replaced or cancelled by fallback. A manual participant is released
    from that plan. Available surplus can refill an uncovered target within the
    same segment; insufficient coverage suspends visibly. Cancelling fallback
    only clears orders carrying its own plan ID. Explicit Resume clears cancelled
    moving-slot state so routes can restart after a conflict is removed.

12. **Player offensives.** Planned, active and retained player objectives are left
    intact. A conflicting fallback suspends; defence exposes the conflict and
    cannot borrow those participants. A player can remove the conflict, then
    explicitly Resume. Only still-owned automatic defensive counters are retired
    when a fallback takes over. Player-edited objectives are protected.

13. **Determinism.** Commands contain stable IDs and integer coordinates. Exact
    observations, timers, component references, response budgets, manual releases,
    participant targets, lifecycle and pending work are authority. Ordered maps,
    sets and explicit tie ordering are used throughout. Clone/progression and
    serialization tests cover these records; clearing/disregarding diagnostic
    counters never changes decisions. No Bevy timer or selected entity is an
    authoritative planning input.

14. **Work bounds.** Defensive input equality and local coordinate/source watches
    drive reconsideration. Fallback pending work and moving participants are
    indexed; unchanged input skips planning. Watches include the radius-5 domain
    needed by radius-3 rear-anchor searches and their neighbour checks, and move
    to established rear responsibility even after a deep manual fallback. OOB
    revisions cover capability/authority changes. Automatic search tries at most 12
    one/two-cell translations of an owned chain of at most 16 positions, after
    retained Critical continuity, no active response and no available reserve.
    Candidates must reduce observed risk, be friendly and pass bounded route
    preflight. No safe candidate means hold. Manual lines are limited to 64 cells,
    32 cells from contact, and 128-tick friendly route searches. Diagnostics count
    continuity evaluations, fallback candidates, route requests, reconsiderations
    and admitted responsibilities. Settled and distant-event tests assert zero
    fallback reconsideration/routes; diagnostic reads have no solver side effects.

15. **Automated verification.** See the exact commands and final results below.
    New tests cover defaults/migration, HQ/formation mouse context, button command
    boundaries, authoring, scaled pointer bounds, continuity/relief, three-part
    withdrawal, manual Move/Attack/Shift, surplus reassignment, player objectives,
    resume, split/merge, ad-hoc capability, serialization, clone equality, shallow
    automatic admission and local work. Automatic candidate admission is also
    tested independently using a retained Critical observation; that test does
    not claim to be a complete autonomous encirclement scenario.

16. **Native verification.** A debug-only `ECH_DEFENCE_UI_PROBE=1` probe exercises
    the actual panel button components and command queue in the native renderer.
    It selects a formation without selecting frontline geometry, changes policy,
    draws/confirms a rear line, executes it through Complete and captures the rendered panel/map.
    Captures are raw PPM because the pinned build has no PNG encoder; conversion
    to PNG for inspection needs no application dependency. The tool session's
    Windows desktop capture failed with "The handle is invalid", so physical
    OS mouse input was not manually verified. Native rendered interaction through
    Bevy components and headless input/command tests were verified separately.

17. **Documentation.** README, architecture, prototype scope and the historical
    V1 report link to this guide. The V1 report retains its original verification
    record and clearly identifies its superseded defaults and limits.

18. **Deliberate limits / next milestone.** Fallback is parent-owned only: no
    subordinate request/approval negotiation. Multi-component/pocket withdrawal
    fails closed. Edits are pre-execution only; manual routes remain normal
    friendly routes rather than a sophisticated bounding doctrine. Automatic
    withdrawal is shallow and conservative; it does not select theatre objectives.
    The next useful milestone is larger native playtesting of rear-line coverage,
    route/stack contention and contact catching up with completed fallback, then
    narrowly delegated seam authority. Supply, logistical isolation, surrender,
    starvation, breakout doctrine, command bonuses, strategic AI and networking
    remain outside scope.

## Verification record

Final verification completed successfully:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check <file>` for each file in `target/defensive-v11-verification/included-files.txt` | All 19 included Rust files passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 880 passed, 0 failed: app 339, core 43, mapgen 1, sim 497 |
| `git diff --check` | Passed; Git reported existing CRLF-to-LF normalization notices |
| `cargo run -p ech_app` | Could not replace the existing locked executable; alternate native verification below succeeded |
| `cargo rustc -p ech_app --bin ech_app -- -o E:\Project-Echelon\target\defensive-v11-native\ech_app.exe` | Built successfully |
| `$env:ECH_DEFENCE_UI_PROBE='1'; & .\target\defensive-v11-native\ech_app.exe` | Exited successfully after rendered policy, authoring and physical fallback checks through Complete |

The final native capture preceded two subsequent simulation watch-domain fixes;
both fixes passed focused tests and the final complete workspace suite above.
No application dependencies or pinned versions were changed.

Native artifacts are under `target/defensive-v11-verification/`: `panel-30`,
`panel-45`, `panel-90`, `panel-180` and `panel-220` captures, plus the workspace
verification log and explicit list of included Rust files. `target/` is ignored.
The first ordinary `cargo run -p ech_app` attempt encountered a locked existing
`target/debug/ech_app.exe`; the verification binary was built separately with
`cargo rustc -p ech_app --bin ech_app -- -o E:\Project-Echelon\target\defensive-v11-native\ech_app.exe`.
Rustc's two output-path adaptation warnings apply only to that alternate-output
probe build, not to workspace Clippy verification. The existing process was not
terminated to replace its executable.

## File inventory

New V1.1 files:

- `crates/ech_app/src/defensive.rs`
- `crates/ech_sim/src/fallback.rs`
- `crates/ech_sim/src/state/continuity.rs`
- `crates/ech_sim/src/state/fallback.rs`
- `crates/ech_sim/src/state/fallback_tests.rs`
- `docs/defensive-operations-v1.1.md`

Updated for V1.1:

- `README.md`
- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/frontline.rs`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/selection.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_sim/src/defensive.rs`
- `crates/ech_sim/src/diagnostics.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/offensive.rs`
- `crates/ech_sim/src/orders.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/defensive.rs`
- `docs/architecture.md`
- `docs/prototype-scope.md`
- `docs/defensive-operational-v1.md`

Other pre-existing uncommitted V1 work remains in
`crates/ech_app/src/operational_ui.rs`,
`crates/ech_sim/src/state/offensive_execution.rs`, and
`crates/ech_sim/src/state/defensive_tests.rs`. No commit was created and no existing
work was discarded. Dependency manifests and pinned versions are unchanged.

## Boundary confirmations

Bevy owns no defensive decisions. No nominal-echelon hard-coding was introduced;
a future capable ad-hoc FormationId uses the same ownership/segment mechanism.
One parent plan and non-overlapping participant snapshots prevent competing HQ
orders for the same unit. Manual orders remain authoritative. Fallback units
physically move. Counterattacks still use Offensive Execution. Topology is never
directly manufactured by these planners. Geometric separation is not logistical
isolation. Planning uses local/revision-driven work rather than full-map per-tick
formation scans. This preserves the future command/snapshot boundary without
implementing networking or save transport.
