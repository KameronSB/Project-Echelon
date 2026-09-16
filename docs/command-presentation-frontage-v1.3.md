# Project Echelon - V1.3 command presentation and frontage delegation stabilisation

This follow-up improves HQ identification, makes Army-to-Corps responsibility visible and validates delegation separately from local combat coverage. It retains the standard Force-only higher-command startup and creates real Army/Corps through the existing explicit commands.

## 1. Army HQ XXXX

Army HQ counters now have an actual four-cross `XXXX` mesh. The renderer derives the marker from the physical HQ's authoritative owning `FormationKind`; no scenario FormationId or display string determines authority. Army HQ entities remain physical authoritative units with ordinary occupancy and movement.

## 2. Other echelon markers and HQ readability

| Authoritative formation kind | Presentation marker |
| --- | --- |
| Regiment | `III` |
| Brigade | `X` |
| Division | `XX` |
| Army Corps | `XXX` |
| Army | `XXXX` |
| Army Group | `XXXXX` |

Army Group presentation is supported without adding Army Group creation. Force and unspecified ad hoc HQs retain their HQ counter without inventing an echelon. Battalion `II` remains distinct from the HQ role.

HQ plates use faction-consistent colours, dark high-contrast HQ/echelon strokes and a slightly larger 1.12 by 1.02 footprint. Shared symbol meshes avoid a separate text object for every unit. Existing stack/selection decluttering is retained. One hover readout lists the HQ name, stable FormationId and echelon for the hovered stack; selected formation inspection also includes the marker. There are no enormous permanent unit-name labels and no removal of created Corps HQs.

## 3. Corps HQ positioning

The existing responsibility-based HQ scheduler already receives a newly created Corps' delegated source and schedules its physical HQ. No direct scripted Corps movement or second HQ controller was needed. The new integration test verifies each Corps sees the exact delegated child frontage and, after ordinary ticks, occupies or approaches a valid rear position. Corps desired distance remains 4-8 micro hexes; its hysteresis band remains 2-12, with the existing rear/terrain/route checks. Manual HQ destinations retain their existing precedence.

Native verification recorded Corps 20050 moving through the existing HQ scheduler from `(-7, -3)` to `(-5, 8)`, four micro hexes behind its assigned frontage. Corps 20051 retained its acceptable position at `(-5, 0)`, five micro hexes from its frontage. Both were acceptable at tick 301.

## 4. Army partition and delegation findings

Initial Army allocation previously used total summary power and independently authored child lines. There was no complete retained Army-to-Corps contact partition constraining their later effective projection.

The Army now retains exact ordered child scopes, their last valid allocation and the current parent topology generation in authoritative state. Initial allocation uses integer weights of three parts ready power plus one part total effective power from existing combat-derived summaries. Geographic ordering uses summary anchors and stable IDs. Complete edge intervals sharing any friendly responsibility cell are indivisible, including cells repeated around a bend; a window cannot be split between Corps.

Topology changes preserve surviving boundary contacts and prior burden before proportionally placing a replacement seam. Readiness changes alone do not repartition frontage. Objective partition follows the established ordinary burden; fallback rear allocation remains power-weighted so rear capacity can serve the Corps' forces.

The explicit `ReconsiderArmyResponsibility` command can move one adjacent indivisible frontage group from a deficient Corps to a sibling with clear assigned-power surplus. It keeps Corps order and formation membership intact. Transactional local validation rejects a new or worse Critical gap. Unresolved responsibility, fallback and active offensive execution reject this adjustment.

## 5. DelegationGap defects and safeguards

Two defects were corrected: child projections could evolve independently across an Army seam, and geographical ordering occurred before authored-chain orientation was canonicalised. Reversing the same submitted chain now produces identical authoritative state. A delegated child consumes its exact parent-owned span through the existing whole-component validator and stable primary lineage; independent local discovery cannot extend it into a sibling's scope.

`army_frontage_audit` compares current committed responsibility, exposes missing windows and overlaps, and reports Complete, ProjectionPending, Unresolved, MultiComponent, Fallback or DelegationGap. It performs no projection, HQ solver or route search. An ordinary Complete result requires the current parent and child generations; pending historical presentation is insufficient.

A redundant pending full-projection request after direct child reconciliation initially made paused, newly created Army coverage appear unresolved. Requests published by parent scope changes are now consumed before that child reconciliation, so completed work is not falsely left pending.

## 6. CoverageGap after correct delegation

DelegationGap means an Army window has no Corps owner. CoverageGap means a Corps owns a window but lacks adequate assigned/present combat power. CriticalGap identifies the locally threatened uncovered case. Thin and visual counter spacing are shown separately. Neither diagnosis changes contact topology to conceal the condition.

Corps retain their own deployment, defensive operations, reserves, local responses and Battalion snapshots. Army summaries aggregate cached Corps coverage counts and required/assigned power. Army has no Battalion response roster or Battalion placement controller.

The native standard-scenario workflow authored a 41-edge Army frontage covering 21 distinct friendly responsibility windows. The Corps with 13 and 21 manoeuvre Battalions received 8 and 13 windows respectively. Immediately after delegation all 21 windows were Thin with sufficient assigned/incoming power. At tick 301 all 21 were Covered, with zero DelegationGap, overlap, CoverageGap or CriticalGap. Empty space between counters in the settled view is visual spacing; the initial sparse line is Thin coverage during deployment. Neither represents missing Corps ownership.

## 7. Critical repair and exact rejection reasons

The old ordinary donor-safety check could block an emergency repair because moving a donor reduced quiet/Thin coverage, even when no other Critical window would be opened or worsened. Critical repair now uses the requested Critical-to-Critical safety rule; ordinary reserve and noncritical donor decisions retain their stricter checks.

An admitted local EmergencyPlug response uses the existing movement controller, explicit Corps participant authority and retained coverage duty. A test verifies a legal donor receives an actual defensive movement plan and reduces Critical exposure without creating another Critical window. Another rejects a move that would create or deepen a Critical gap elsewhere.

Unresolved cases expose deterministic reasons, including unavailable combat power, manual order, hard commitment, retained duty, donor safety, authority mismatch, capacity restriction, route/candidate budget, no candidate within the existing response radius, insufficient repair power, disabled local response or intentional fallback release. A diagnostic awaiting the next authoritative local evaluation is labelled as such; it does not falsely claim that no eligible unit exists. Bounded route/radius rejection does not claim that no longer route or more distant Corps candidate exists.

No Critical gap occurred in the captured native standard-scenario workflow. The deliberately exhausted-Corps test retains Critical gaps and verifies explicit unavailability/eligibility reasons rather than manufacturing reinforcements.

## 8. Corps sector overlay

The Army frontline remains the main line. Restrained stable-ID sector tints, short boundary ticks and `XXX C<FormationId>` labels distinguish Corps spans. Colour is supplemental: labels, boundary markers and a textual legend also identify ownership. Sector rails reuse the complete parent world-edge geometry by exact edge identity; missing conversion withholds the sector overlay instead of silently dropping edges.

Coverage mode adds differently sized hollow markers for Thin/CoverageGap and filled markers for CriticalGap. The legend separates DelegationGap/overlap totals from each Corps' CoverageGap/Critical counts. It exposes current repair counts, required/present/incoming power and detailed reasons; the next-gap control cycles through Critical diagnostics.

## 9. Army/Corps selection and changing geometry

Selecting the Army shows all participating Corps spans. Selecting a Corps highlights its span and dims siblings while preserving Army context. Selection, sector colours, labels and mesh caches never write responsibility to GameState. Reconsider sectors explicitly queues the authoritative command.

During fallback, relinquished forward sectors are not presented as current Corps ownership. Current rear cells are shown with a labelled rear trace. Completed fallback retains rear coverage rather than repairing abandoned forward windows. Pending, multi-component and unresolved responsibility is visibly marked incomplete; it does not acquire speculative geometry. Local penetration/counterattack continues through the same committed topology and local response mechanisms. Intentional fallback release and unresolved topology are source-status explanations, never numbered as actual Critical windows. The legend blocks underlying map input using its computed layout, including wrapped text and UI/DPI scaling.

## 10. Reserve formation inspection

A selected designated reserve displays Operational Reserve, owner name/FormationId, state, available power and committed/total subordinate Battalion count. Staging, coherent, partially committed, fully committed and reintegrating states are distinguished. Available power sums ready uncommitted participants from cached combat-derived leaf summaries, using the explicit reserve snapshot. Presentation invalidates only for the relevant reserve/summary/OOB revision or participant change. No combat-stat effect was added.

## 11. Performance implications

Delegation/audit work is primarily proportional to selected Corps and frontage size. A reverse child-source index avoids searching every Army during child reconciliation. Parent topology events update scopes; readiness changes do not trigger a per-tick repartition. Explicit boundary reconsideration visits only its two affected Corps' local coverage, with no global Battalion scan. A three-Corps test verifies that an untouched third Corps retains its topology, deployment, defensive record and pending-work state; the adjustment performs at most two line reconciliations and zero leaf-summary scans.

Overlay and coverage geometry are cached by relevant selection, topology, responsibility, operation and summary revisions. Focused unit/coordinate watches account for arrivals and departures without polling every Battalion per frame. Empty watches exit immediately; active watches probe their retained IDs and bounded local occupancy instead of iterating every changed world unit. Fallback and topology generations refresh the watched rear cells. Repeated unchanged overlay reads do not rebuild meshes. No new 20,000-entity timing benchmark was claimed; deterministic work-shape tests and the existing simulation regression suite provide the measured evidence for this pass.

## 12. Authority, determinism and multiplayer boundary

Army scopes, retained boundary history, generation references, command outcomes and summary inputs remain pure Rust, stable-ID, equality/serde-derived state. Integer weights, canonical orientation and ordered maps provide deterministic decisions. Historical rendering never grants current ownership. HQ markers, colours, labels, selection and overlays remain Bevy-only presentation. No networking, save transport, additional dependencies or pinned dependency upgrades were introduced.

## 13. Ad hoc compatibility

The change partitions Army responsibility over its real Corps children. It does not change capability-based composition beneath those Corps or transfer Battalion membership. Existing compatible Division, independent Brigade/Regiment and ad hoc command compositions continue to use the existing effective membership and participant snapshots. Army ordinary children remain Corps; Force remains a command container.

## 14. Tests and verification

Nine new Army tests cover complete weighted contiguous delegation, passive audit equality/work counters, canonical input orientation, ordinary reprojection/primary lineage, physical HQ responsibility and rear positioning, bounded reconsideration with manual-order preservation, insufficient surplus, untouched third-Corps locality, and multi-component/fallback fail-closed behavior.

Application tests cover the requested Regiment/Brigade/Division/Corps/Army metadata mapping, Army Group marker support, physical runtime HQs, hover identity, reserve inspection/cache behavior, exact shared sector joins, Army/Corps selection without authority mutation, idle overlay caching, focused coverage arrival/departure invalidation, rear-window watch refresh, fallback-status classification, and scaled/wrapped legend hit testing. Coverage tests cover sufficient Corps strength, exhausted Corps reasons, Critical donor acceptance/rejection and completed fallback relinquishment.

Executed focused checks before final integration:

| Exact command | Observed result |
| --- | --- |
| `cargo check -p ech_sim --all-targets` | Passed |
| `cargo test -p ech_sim army_partition -- --nocapture` | Nine passed on final delegation code |
| `cargo test -p ech_sim --all-targets` | 572 passed at the final delegation handoff; later coverage/app edits require the final workspace run below |
| `cargo clippy -p ech_sim --all-targets --all-features -- -D warnings` | Passed before the final pending-request polish; superseded by final workspace verification |
| `cargo test -p ech_app units::tests -- --nocapture` | 15 passed at the HQ presentation handoff |
| `cargo test -p ech_app operational_ui::tests::reserve_inspector_reads_snapshot_owner_commitment_and_cached_ready_power -- --nocapture` | One passed at the reserve presentation handoff |

Final verification on the integrated code:

| Exact command | Result |
| --- | --- |
| `cargo fmt --all` | Exit 0 |
| `rustfmt --edition 2024 <25 included files>` | Exit 0; exact expanded argument list in the verification record |
| `cargo fmt --all -- --check` | Exit 0 |
| `rustfmt --edition 2024 --check <25 included files>` | Exit 0; all include-loaded Rust files checked directly |
| `cargo check --workspace --all-targets` | Exit 0 |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Exit 0; no warnings |
| `cargo test --workspace --all-targets` | Exit 0; **971 passed**, zero failed/ignored (355 app, 43 core, 1 mapgen integration, 572 sim) |
| `cargo test -p ech_app frontline::army_sectors::tests -- --nocapture` | Five passed after the fallback/cache fixes |
| `git diff --check` | Exit 0 |

The [verification record](../target/command-stabilisation-verification/final-verification.json) contains exact expanded commands and log paths, including the complete 25-file rustfmt argument list. The [workspace test log](../target/command-stabilisation-verification/workspace-tests.log) records every test. An earlier Clippy run rejected a loop in the debug-only frontage authoring helper; it was rewritten as `while let` before the successful final run. Focused iterations also caught and corrected a reference/value type mismatch in the local watch. These failures are not counted as successful checks.

Map generation was unchanged; its existing integration test ran in the workspace suite. No separate `cargo run -p ech_mapgen` was needed.

## 15. Native verification and captures

The native workflow completed successfully through tick 301 and captured seven 1920 by 1080 frames. Inspection confirmed startup without Army/Corps, the created Army `XXXX` and Corps `XXX` physical HQ counters, two labelled sectors with boundary markers, and a bright selected Corps span with its sibling dimmed.

| Native observation | Result |
| --- | --- |
| Standard startup | Two Force containers; no Army or Corps |
| Form Army | One Army, two new Corps and all three physical HQs |
| Ordinary responsibility | 41 edges / 21 windows, partitioned 8 and 13 |
| Delegation audit | Complete; zero DelegationGap and overlap, paused and at tick 301 |
| Initial combat coverage | 21 Thin windows; assigned power incoming through Corps deployment |
| Settled combat coverage | 21 Covered windows; zero CoverageGap or CriticalGap |
| Corps HQ positioning | Both acceptable; distances 4 and 5 micro hexes from own frontage |
| Critical repair observation | No native Critical gap arose; actual movement for safe repair is verified by simulation tests |

The native process exited with code 0. The probe pauses at the first rendered frame after at least 300 simulation ticks; this final run paused at tick 301. See [structured native observations](../target/command-stabilisation-verification/native-summary.json).

Native verification uses an explicit opt-in debug workflow through the ordinary Form Army toolbar and command queue. It starts with no Army/Corps, forms the Army, authors a frontage, selects the Army and each Corps, enables coverage, and advances the ordinary simulation. Normal application startup receives no probe commands. Screenshots are captured from the actual native Bevy framebuffer.

The existing user `ech_app.exe` process locked the default output: `cargo run -p ech_app` encountered Windows access error 5. The user process was preserved. Building an alternate executable with `cargo rustc -p ech_app --bin ech_app -- -o E:/Project-Echelon/target/command-stabilisation-verification/ech_app_probe.exe` allowed native verification (exit 0). Rustc emitted two output-path option warnings for the explicit `-o`; the required Clippy run remained warning-free. The exact generated executable and `ECH_COMMAND_STABILISATION_PROBE=1` environment are recorded in the verification JSON. Computer-use helper pipe initialization remained unavailable after retry/reset, so this evidence is an instrumented native workflow rather than claimed manual pointer automation.

Captured and visually inspected frames:

- [Standard startup](../target/command-stabilisation-verification/01-startup.png)
- [Created Army and Corps HQs](../target/command-stabilisation-verification/02-created-hqs.png)
- [Army responsibility spans](../target/command-stabilisation-verification/03-army-spans.png)
- [First Corps selected](../target/command-stabilisation-verification/04-first-corps.png)
- [Second Corps selected](../target/command-stabilisation-verification/05-second-corps.png)
- [Initial coverage](../target/command-stabilisation-verification/06-coverage-initial.png)
- [Settled coverage](../target/command-stabilisation-verification/07-coverage-settled.png)
- [Native command, audit, coverage and HQ log](../target/command-stabilisation-verification/native-final.log)

## 16. Remaining limitations and explicit confirmations

Army ordinary delegation remains limited to one resolved open component. Multi-component/unresolved cases fail closed; no expanded Army fallback capability is claimed. Responsibility reconsideration is explicit and bounded, and may refuse a change without clear surplus or local safety. It does not continuously rebalance frontage or transfer individual Battalions. Corps repair retains existing local radius/candidate/path budgets and exposes their rejection reasons. Native standard-scenario coverage need not produce a repairable Critical gap; the targeted simulation tests exercise that case separately. Instrumented native screenshots are not a broad manual gameplay or graphics-driver qualification. The existing narrow OOB and long formation-inspector text can still overflow at this viewport; a general panel-layout redesign is outside this pass. Native fallback and penetration/counterattack interaction were not exercised; focused deterministic tests cover the changed responsibility and fallback paths.

- Army HQ uses `XXXX`; Corps HQ uses `XXX`.
- Complete ordinary Army frontage has no silently undelegated windows or sibling overlap.
- Visible Corps responsibility is derived presentation, never authoritative UI state.
- Critical gaps receive an admitted local repair or an explicit pending/rejection reason.
- Army does not directly micromanage Corps Battalions.
- No per-tick global repartition or world Battalion scan was added.
- Manual orders remain authoritative.
- No new strategic AI, supply, combat bonuses, scenario reinforcements, command echelons or networking was added. No commits were created.

## Changed files

This inventory compares SHA-256 hashes with `target/command-stabilisation-verification/baseline.json`, excluding pre-existing dirty work from earlier milestones. Generated logs, images and verification executables remain under `target/`.


- [crates/ech_app/src/defensive.rs](../crates/ech_app/src/defensive.rs)
- [crates/ech_app/src/frontline/army_sectors.rs](../crates/ech_app/src/frontline/army_sectors.rs) (new)
- [crates/ech_app/src/frontline.rs](../crates/ech_app/src/frontline.rs)
- [crates/ech_app/src/operational_ui.rs](../crates/ech_app/src/operational_ui.rs)
- [crates/ech_app/src/toolbar/stabilisation_probe.rs](../crates/ech_app/src/toolbar/stabilisation_probe.rs) (new)
- [crates/ech_app/src/toolbar.rs](../crates/ech_app/src/toolbar.rs)
- [crates/ech_app/src/units.rs](../crates/ech_app/src/units.rs)
- [crates/ech_sim/src/cohesion.rs](../crates/ech_sim/src/cohesion.rs)
- [crates/ech_sim/src/frontline/topology.rs](../crates/ech_sim/src/frontline/topology.rs)
- [crates/ech_sim/src/operational_command.rs](../crates/ech_sim/src/operational_command.rs)
- [crates/ech_sim/src/orders.rs](../crates/ech_sim/src/orders.rs)
- [crates/ech_sim/src/state/army_operations.rs](../crates/ech_sim/src/state/army_operations.rs)
- [crates/ech_sim/src/state/army_partition_tests.rs](../crates/ech_sim/src/state/army_partition_tests.rs) (new)
- [crates/ech_sim/src/state/cohesion.rs](../crates/ech_sim/src/state/cohesion.rs)
- [crates/ech_sim/src/state/cohesion_tests.rs](../crates/ech_sim/src/state/cohesion_tests.rs)
- [crates/ech_sim/src/state/command_summaries.rs](../crates/ech_sim/src/state/command_summaries.rs)
- [crates/ech_sim/src/state/offensive_safety.rs](../crates/ech_sim/src/state/offensive_safety.rs)
- [crates/ech_sim/src/state.rs](../crates/ech_sim/src/state.rs)
- [docs/architecture.md](../docs/architecture.md)
- [docs/command-presentation-frontage-v1.3.md](../docs/command-presentation-frontage-v1.3.md) (new)
- [docs/prototype-scope.md](../docs/prototype-scope.md)
- [README.md](../README.md)
