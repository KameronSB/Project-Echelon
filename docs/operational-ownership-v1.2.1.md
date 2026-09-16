# Project Echelon — Operational Ownership & Objective Continuation V1.2.1

Stabilization report, 12 September 2026. This pass builds on the existing uncommitted V1.2 work. It adds no doctrine mode, formation kind, command hierarchy, networking, or strategic planner.

## 1. Root cause: physically Idle but reserved by player offense

Physical movement/combat state and operational authority are separate. An idle Battalion can have no active movement or engagement while its UnitId remains in `offensive.controllers`, its OffensivePlan participant snapshot, and possibly its reserve cohort.

The source-wide predicate `player_offensive_reserves()` accepts every non-completed player-authored plan, including draft and paused plans. In `process_defensive_operations()`, that predicate selects `PlayerOffensivePlan`, skips coverage repair, and clears defensive movement. `defensive_available()` separately rejects the source-wide claim and any offensive controller. Neither rejection asks whether the participant currently has useful offensive work. Reintegration previously queued the controller and recorded `ExplicitOffensive`; that decision alone did not produce coverage movement.

Consequently, the coverage observation could correctly report Critical gaps while the only authority permitted to use the available Battalions had no coverage allocation step. This is an allocation/lifecycle defect, not evidence that visible map holes invalidate Coverage's responsibility model.

The regression `ownership_native_idle_offensive_repairs_critical_frontage` fails with the new safety allocation call disabled: physically idle player-owned participants receive no incoming coverage work. Restoring the call passes the same assertion. The initial fixture attempt first failed its displacement setup; the corrected test, not that setup failure, supplies the reproduction evidence.

## 2. Post-destruction stacks

The existing temporary-task cleanup usually removed the task correctly; the reproduced problem is not a permanently retained Reduce ID in that path. Cleanup prepared a friendly return corridor, but ordinary continuation selected an uncaptured objective from the Battalion's own immutable objective allocation first. If another participant had already captured that allocation, the Battalion became Satisfied before any return-to-lane movement was created. A still-active parent objective elsewhere did not fix this ordering.

This is a reproducible explanation for post-reduction idle units. It cannot establish the precise state of the original B Corps screenshot without that playtest's runtime state. Other distinguishable causes remain possible: manual orders, failed-contact latches, unreachable local joins, insufficient Organisation, unresolved responsibility, or an exhausted exploitation envelope.

`ownership_native_reduction_end_and_idle_stack_repair_share_one_controller` exercises the combined sequence: active offensive, real reduction combat, defeated hostile target, combat cleanup, idle displaced participants, Critical owned frontage, removal of the temporary task, and ordinary coverage movement under the original plan. The authored objective survives.

## 3. Ownership and arbitration

`OffensiveExecution.safety` retains coverage duties under the existing offensive controller. Its UnitId-to-`CoverageAssignment` map records the component and friendly target. No defensive planner borrows or steals the Battalion, and no second operational controller is installed.

The defensive planner remains excluded while player offensive authority is active. The offensive allocation path now consumes the same coverage observations and performs its own minimum-safety allocation before optional work. Ordinary frontline deployment also explicitly yields to an offensive controller, including one whose Hold unit has arrived and no longer has an active movement order.

## 4. Frontage safety during an offensive

Only owned, committed, resolved coverage windows classified `CriticalGap` trigger new safety duties. Physical presence, incoming power, span limits, faction control, and actual combat values still come from the existing Coverage calculation. No inferred visual hole or solver diagnostic becomes authority.

Allocation retains valid existing duties, checks local idle candidates in stable distance/UnitId order, preserves donor coverage, and admits ordinary friendly movement before publishing a new duty. A donor cannot reduce any already supported window below its prior minimum contribution. Earlier repairs are included when considering later ones.

Unrepaired Critical windows retain a deterministic `critical_deficit` and `missing_power`. Soft automatic participants hold while the operation is constrained. Attack/Support already executing and explicit manual work are preserved. There is no invented strength and no silent cancellation of the player's offensive.

## 5. Hard and waiting commitments

The distinction is derived from existing authoritative state rather than a new ownership enum. Manual Move/Attack/Shift, current engagement, an active destination intent, and active movement are hard commitments. A participant with no such work can be considered by its current offensive authority. Removed participants and failed-contact participants remain excluded.

Arrived safety duties remain assigned while removing them would reopen coverage. This is structural hysteresis: arrival does not release the duty that made the gap safe. Redundant or invalidated duties reconcile through the existing reintegration path and can return to ordinary objective work.

## 6. Temporary-task completion

Disappearing enemy groups are reconciled before reserve, safety, breakthrough, and optional enemy-task allocation. Each removed task releases its participant set once. Matching task work is completed, stale reserve selection and return geometry are cleared, and the UnitIds enter the deduplicating reintegration queue. The last ended task ID is retained per participant.

Contain/Reduce replacement also releases removed participants through this path. A Battalion already admitted to a safety duty is not reset by the later optional-task release. Existing attack-completion, defensive-response, fallback-release, and lifecycle notifications continue to use the common queue. Failed-contact latches are recorded before safety can change a participant's displayed role.

## 7. Main-objective rejoining

Returning participants retain their original lane and objective cells. A bounded return domain is retained even when no friendly join is currently possible, so later local input changes can retry it. Every entered return cell must currently be friendly and outside excluded secondary frontage.

The planner considers friendly cells on the existing lane in deterministic distance/coordinate order and tries another bounded join if the nearest is blocked. It creates ordinary offensive-owned movement even when the participant's own objective allocation is already captured. This friendly return work does not require a spare attack commitment slot or permission to expose a new hostile corridor.

Once back on the lane, the existing objective planner resumes. If there is no actionable continuation, the participant has an explicit Hold, reserve, satisfied-objective, readiness, failure, or locality reason. The authored objective is never replaced with a new one.

Participants with a retained return disposition are excluded from fresh optional Contain/Reduce allocation until they rejoin. This prevents immediate reassignment to another diversion from starving the completed task's parent continuation.

## 8. Reserve interaction

Critical safety can consume otherwise waiting offensive reserves. Reserve targets remain desired counts, not admission vetoes; safety duties are excluded from reserve selection. Ordinary Thin coverage does not trigger this override.

A waiting shallow exploitation commitment can also be reconciled after coverage movement is admitted. It becomes Released with `FrontageSafety`, retaining its original breach, envelope, consumed depth, and maximum depth. Coverage travel cannot increase or reset exploitation depth. The retained commitment record prevents a new breach from silently reusing that history.

Breakthrough widening, new reserve commitments, and automatic supporter selection respect safety allocation. This closes an internal support-selection path that could otherwise reuse a settled Hold participant.

## 9. Manual-order guarantees

Manual orders remain absolute. Coverage admission rejects active manual movement, Shift queues, and manual combat. Release clears only matching automatically owned work. Rejected admission does not replace an existing order. The dedicated manual regression and existing shared-combat/manual-lifecycle tests pass.

## 10. Hierarchy and ad hoc compatibility

Eligibility uses stable FormationId, effective operational membership, the admitted participant snapshot, source assignment, and the existing UnitId controller. The capable AdHocGroup regression produces the same coverage allocation as the nominal formation. No Corps/Division/Regiment switch was added, and later attachments are not silently absorbed into an active snapshot.

## 11. Deterministic state

Safety duties, reserve-donor provenance, deficits, last-ended task IDs, return domains, controller state, and planner retry inputs remain pure Rust GameState data. Future-affecting records participate in clone equality and serialization. Ordered maps/sets and stable IDs determine ties. Bevy only displays diagnostics and handles client-local selection/page state.

## 12. Wakeups and work bounds

There is no new per-tick idle-unit or full-map scan. Existing completion/reintegration notifications and pending offensive sources drive work. Input equality suppresses unchanged planning. Coverage becomes an explicit planner dependency; changed cells near owned frontage and on admitted coverage routes wake the source. Detailed safety route observations are limited to Critical windows and current routes, avoiding unrelated-source input churn.

The pass reuses the simulation's versioned defensive locality limits: radius four, at most four candidate route attempts per deficit, and a 32-tick friendly route horizon. Enemy return domains retain the existing radius-two bound. These are simulation rules, not UI tuning. This is local repair of retained duties, not a full frontage repartition.

The tests compare cloned progression, forced route reconsideration over 600 ticks, stable component/participant identity, failed-contact preservation, and exploitation depth. Settled fixtures produce no repeated reintegration, coverage repair, or offensive allocation. Existing sustained workload budgets were updated for the additional real coverage/return work; one workload now settles a later material readiness threshold before measuring zero idle work. The zero-work assertions remain.

## 13. Diagnostics and UI

For a selected unit, **F10** opens a dedicated ownership page within the existing inspector. It exposes physical state, formation/source owner, OffensivePlan ID, defensive response ID, fallback ID, current and last-ended temporary task IDs, role, active/waiting commitment, next disposition, and the retained reason no order exists. It does not run a planner or pathfinder.

Formation summaries distinguish physical idle/moving/engaged/blocked counts from availability within the current owner and offensive active/waiting, Hold/coverage, reserve, and manual duties. The offensive inspector shows safety Hold count and Critical/power deficits. Defensive conflict wording identifies the offensive authority's safety responsibility rather than implying that every reserved unit is actively attacking.

## 14. Verification

Final commands and results:

| Command | Result |
| --- | --- |
| `cargo fmt --all` | Passed |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check` on all 23 files referenced by `include!` | Passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | Passed: 931 tests — app 347, core 43, mapgen library 1, simulation 540; mapgen binary has zero tests |
| `git diff --check` | Passed; Git reported existing LF/CRLF conversion notices |

Focused commands also executed during implementation: `cargo test -p ech_sim ownership_native_idle_offensive_repairs_critical_frontage -- --nocapture`, `cargo test -p ech_sim ownership_ -- --nocapture`, `cargo test -p ech_sim execution_local_retry_does_not_replan_an_unrelated_offensive -- --nocapture`, `cargo test -p ech_sim v3_reserve_membership_removal_is_not_silently_reabsorbed -- --nocapture`, `cargo test -p ech_sim v2_local_route_reuse_matches_full_reconsideration_over_600_ticks -- --nocapture`, `cargo test -p ech_sim ownership_native_reduction_end_and_idle_stack_repair_share_one_controller -- --nocapture`, and `cargo test -p ech_sim --lib`. Intermediate failures exposed fixture setup errors, failure-status masking, an overly broad observation domain, and obsolete workload expectations; the final suite includes their corrected regressions.

The ten new ownership tests cover the combined native sequence, reduction continuation after local objective capture, all three enemy policies, adequate coverage, insufficient strength, manual priorities, reserve/Thin behavior, stable recovery, ad hoc capability, and deterministic/passive observations. Two new application tests check ownership-page content and readable panel bounds.

Verification logs and native screenshots are retained under `target/ownership-verification/` and are not source changes. Map generation behavior was untouched; its tests ran, and `cargo run -p ech_mapgen` was not needed.

## 15. Native verification

`cargo run -p ech_app` was attempted and failed with OS error 5 because an existing process held `target/debug/ech_app.exe` open. That existing process was preserved.

`cargo rustc -p ech_app --bin ech_app -- -o E:/Project-Echelon/target/ownership-verification/ech_app_v121.exe` succeeded. Rustc emitted the expected alternate-output-path warnings; the normal Clippy run had no warnings. The separately named executable launched successfully, rendered the 3D map and counters, and displayed the F10 ownership page. Native window captures are `native-full.png` and `native-ownership.png` in the verification directory.

Windows refused the foreground-focus request for desktop mouse selection, so no desktop click was sent after that failure. Selected-unit page content/layout was verified by application tests, not claimed as an interactive native selection pass. The original B Corps playtest and its exact post-destruction screenshot have not been replayed natively. The regression is authoritative simulation evidence plus a native rendering/page smoke check, not a claim of a complete manual gameplay session.

## 16. Limits and confirmations

Repair remains bounded by owned committed responsibility, the admitted participant snapshot, friendly routes, real power/capacity, and the existing locality limits. A globally reachable but locally out-of-bounds candidate is not recruited. Failed contacts still require explicit reactivation. Paused/draft plans retain the existing inactive-execution semantics; this pass changes active offensive allocation.

Confirmed within those rules:

- Player plan identity, authored objective cells/line, Enemy Handling setting, posture, and history are not silently cancelled or rewritten.
- Repairable Critical gaps cannot be blocked solely by a broad stale offensive claim over otherwise eligible waiting participants; their existing offensive controller performs admission.
- Completed temporary tasks do not leave permanent orphan task claims, and waiting participants have a reasoned disposition.
- Manual commands remain absolute.
- Attack, Support, Hold movement, combat, and cleanup use the existing execution systems.
- No nominal-echelon hardcoding, full-map per-tick scan, new Enemy Handling mode, or unrestricted exploitation was introduced.

## Files changed by this pass

The pre-existing V1.2 working-tree changes were preserved. This pass changed or added these 21 source/report files; no commit was made:

- `crates/ech_sim/src/breakthrough.rs`
- `crates/ech_sim/src/cohesion.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/offensive.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/cohesion.rs`
- `crates/ech_sim/src/state/enemy_handling.rs`
- `crates/ech_sim/src/state/offensive_breakthrough.rs`
- `crates/ech_sim/src/state/offensive_breakthrough_tests.rs`
- `crates/ech_sim/src/state/offensive_execution.rs`
- `crates/ech_sim/src/state/offensive_performance_tests.rs`
- `crates/ech_sim/src/state/offensive_planner.rs`
- `crates/ech_sim/src/state/offensive_reserves.rs`
- `crates/ech_sim/src/state/offensive_v3_sustained_tests.rs`
- `crates/ech_sim/src/state/offensive_safety.rs` (new)
- `crates/ech_sim/src/state/operational_diagnostics.rs` (new)
- `crates/ech_sim/src/state/operational_ownership_tests.rs` (new)
- `crates/ech_app/src/defensive.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/operational_ui.rs`
- `docs/operational-ownership-v1.2.1.md` (new)
