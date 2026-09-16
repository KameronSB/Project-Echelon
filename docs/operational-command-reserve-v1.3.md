# Operational Command & Reserve Cohesion V1.3

Project Echelon development milestone. This document supersedes the earlier restriction on runtime Army creation. It does not supersede the simulation/presentation boundary or authorize later strategic systems.

## Implementation report

1. **Problems found.** Army and Corps already existed as flat OOB records, but ordinary Army children could include lower formations, and Army frontage could obtain a flat Battalion roster. Reserves were selected UnitIds inside individual operations. Coverage repair admitted only one donor per window, while separate threat responses could spend remaining surplus. Offensive execution retained failed contacts and paused/completed phases but had no explicit readiness recovery lifecycle. Existing source indexes, retained planner inputs, topology generations and local coordinate notifications provided the foundation for this work.

2. **Hierarchy invariant.** Administrative and effective operational validation require an Army's ordinary children to be Corps. Army frontage creation requires active, independently commandable Corps scopes. Its own deployment and execution rosters are empty. Corps remain the detailed execution authorities.

3. **Form Army.** `GameCommand::FormArmy` canonicalises submitted stable FormationIds, validates faction, command capability, common Force and ownership conflicts, then applies a transaction. Rejection preserves the previous state and ID allocators. Original administrative parents remain unchanged.

4. **Missing Corps.** The transaction creates real authoritative Army/Corps records and HQ units, using stable allocators, validated friendly HQ placement, and operational assignments. Empty or unsupported selections cannot produce a flat Army.

5. **Allocation.** Existing Corps are separated from loose formations. Loose formations are ordered by retained geographic anchor and stable ID, then partitioned into contiguous groups against remaining actual manoeuvre combat power. The versioned rule starts one new Corps per three loose formations, rounded up; it does not simply equalise formation counts. Whole formations remain intact. Allocation happens only on the explicit command.

6. **Existing Corps.** Valid selected Corps retain their FormationId, HQ and children. They are attached operationally to the new Army; they are not dissolved for a marginal strength-balancing improvement. Unsupported restructuring that overlaps existing operations or reserve ownership is rejected.

7. **Army offensives.** Broad intent creates a parent OffensivePlan and separate Corps plans. Consecutive frontage edges sharing a friendly cell remain together. Corps scopes have disjoint authored responsibility and objective partitions, using retained geographic order and frontage/power weights. Execute, pause, resume, cancel and policy commands delegate to the children. The parent never enters the Battalion controller index.

8. **Army defence and fallback.** Defensive intent reaches Corps through the same command path. An Army fallback creates disjoint Corps rear lines and real Corps participant snapshots, with a passive parent plan. Existing Corps fallback execution owns movement. Parent progress is reduced from child summaries. Creating or changing delegated intent is transactional.

9. **Subordinate objectives.** `SetCorpsObjective` admits a bounded objective within the original Corps lane envelope plus the versioned two-cell local allowance. The original Corps plan is paused and retained, and the temporary objective inherits its policies. Siblings continue their existing intent. Successful completion restores the original source-plan association and resumes the same plan, preserving failed-contact and exploitation history. The parent Army objective keeps its identity.

10. **Critical-gap priority.** Critical repair may admit several useful donors up to the existing bounded candidate limit, rather than stopping after one underpowered arrival. Each admission rechecks donor safety against earlier accepted donors. Ordinary reserve targets do not veto a Critical repair. Ordinary gaps retain a one-donor response. A bounded counterattack which actually restores a local severed connection qualifies as emergency work; unrelated optional counterattacks are excluded while Critical coverage remains open.

11. **Intentional fallback vacancies.** A Planned fallback never releases the forward obligation. Accepted Execute/Resume enters Preparing and later Executing/Establishing; these phases own withdrawal responsibility. Suspended withdrawal retains that ownership, avoiding contradictory forward redeployment while the player resolves its blockage. Complete uses the established replacement responsibility. Cancelled, Failed and Superseded plans do not retain withdrawal ownership. A blocked Planned plan stays Planned.

12. **Gap diagnostics.** Passive UI/debug reads expose NoEligibleUnit, OutsideAuthority, ManualOrder, HardCommitment, RetainedDuty, DonorWouldOpenGap, CapacityRestriction, CandidateBudget, RouteUnavailableWithinBudget, UnresolvedTopology and IntentionalFallbackRelease. Reasons describe local candidate exclusions and the last bounded attempt. A failed bounded route does not claim that no longer route exists. These observations are disposable and excluded from gameplay equality; they never drive eligibility or retry decisions.

13. **Coherent reserve formations.** Designation takes an owner and a capable direct-child FormationId, with an explicit manoeuvre participant snapshot. The record retains ownership, staging anchor, committed units, manual detachments, state and retention deadline. Regiment and Brigade names are not eligibility requirements. Staging uses real friendly-territory movement near the formation's command node, without combat bonuses or unit abstractions.

14. **Emergency fragmentation.** Critical safety work and direct continuity relief can commit available subordinate units after mission admission. Partial/full commitment remains authoritative. Uncommitted units retain the coherence preference. Reintegration waits at least 24 ticks after commitment/manual release and requires safe donor removal and no live mission. An Army-owned reserve Corps stays under Corps command and requires explicit Army commitment before its units become available below that authority; the Army does not stage its Battalions.

15. **Prototype forces.** Each side now has three standard nine-Battalion Divisions, the existing independent three-Battalion Regiment and four-Battalion Brigade. The standard scenario contains 68 manoeuvre Battalions and 12 real HQs: 80 units total. The extra Divisions use symmetric rear placements and new stable IDs; original units keep their positions and IDs. Narrow historical fixtures explicitly retain their original two-Division workload where needed to preserve the purpose of earlier tests.

16. **Culmination and recovery.** The existing Active execution phase now exposes Executing, Culminated, Reorganising and Ready. Actual ready attack power is compared with retained admitted power. Versioned Cautious/Balanced/Aggressive culmination thresholds are 60/35/20 percent, resume thresholds 80/60/40 percent, and minimum dwell times 24/16/8 ticks. Reorganisation retains plan, lanes, controllers and gained-frontage safety duties; it stops new unsuitable attacks and uses ordinary Organisation recovery. Relevant input changes and due timers reconsider the same operation. Automatic recovery does not erase failed contact or reset exploitation depth. Permanent strength loss can legitimately leave a plan unable to recover sufficiently.

17. **Hierarchical summaries.** Retained summaries aggregate actual manoeuvre/ready/reserve power, frontage load, Thin/Critical windows, objective completion, offensive lifecycle, fallback phase and spatial anchor. Each node combines immediate children. Graph links, depth ordering and unit-to-leaf indexes rebuild on structural revision, rather than on every tick.

18. **Performance and invalidation.** Unit changes dirty their leaf; changed values propagate upward. Source changes dirty their owner. Army reconsideration reads Corps summaries through an ordered pending set. Reserve work uses formation pending sets, local coordinate watches and ordered retention deadlines. Reorganisation uses ordered due events. Counters expose summary leaf reads, child reductions, Army reconsiderations and child-summary reads. Clearing diagnostic counters changes no decision. The tests demonstrate settled and unrelated-event behaviour; they are not a claim of a measured 20,000-entity frame rate.

19. **Manual authority.** Direct Move/Attack and Shift queues exclude units from automation. Reserve staging and emergency work admit orders only after those checks. Manually detached reserve units remain physical, reduce coherence and receive a retained return delay. Parent operations keep stable ownership without inserting work into player queues.

20. **Ad-hoc compatibility.** Capable ad-hoc records remain valid beneath Corps, including frontline responsibility, coherent reserve designation and emergency offensive safety. Tests substitute a task force for a nominal Brigade and exercise an ad-hoc reserve group. General runtime ad-hoc creation remains outside this milestone.

21. **Authority and determinism.** All new gameplay state is pure Rust in `ech_sim`, using stable IDs, ordered containers, explicit snapshots and serializable retained scheduling state. Bevy presents results and submits commands. No networking, supply, surrender, combat command bonus or strategic planner was introduced. No dependency version was changed.

22. **Verification.** Exact final commands and results are recorded below. Integration tests exercise deterministic Army creation, preserved Corps, real HQs, invalid restructuring, disjoint delegated rosters, fallback movement, temporary objectives, reserve authority/staging/manual priority, emergency ad-hoc reserve commitment, retained reintegration, passive diagnostics, culmination/recovery and local summary work. Existing movement/combat/topology and app tests remain part of the complete suite.

23. **Native verification.** The development-only `ECH_COMMAND_UI_PROBE=1` path invokes the real Form Army and reserve toolbar buttons, records authoritative results, captures rendered frames and exits. Native results are recorded below. The already-running user application is preserved.

24. **Limits.** Existing active operational restructuring is rejected. Delegated frontline geometry changes require removing and recreating the broad delegation; unrestricted mid-operation scope editing is not supported. Army fallback edit/supersede is likewise rejected rather than partially changing Corps. Scope authoring requires enough contiguous cells for every participating Corps and rejects inadmissible child geometry as a transaction. Army reserve commitment is an explicit package release, not reinforcement negotiation or automatic reserve-Corps mission planning. Rear staging and counterattacks remain locally bounded. No full 20,000-entity benchmark or extended human playtest is claimed.

## Player surfaces

Ctrl-select eligible formations and use **Form Army**, or create Corps first and include them in the selection. The result selects the new Army and adds cards for its runtime command formations. Select a capable subordinate and use the reserve designation/commit buttons. Army frontlines use the existing defensive/offensive controls. Under an active Army offensive, the Corps objective tool submits the bounded subordinate-objective command. Inspectors show retained reserve state, command summaries, offensive lifecycle and recovery reason.

## Verification record

The final suite passed with 947 tests: 347 application tests, 43 core tests, 556 simulation tests and one map-generator integration test. Sixteen dedicated V1.3 integration tests supplement the existing coverage. All commands below ran locally; logs are under `target/v13-verification`.

| Exact command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check <included files>` | Passed for all 24 files referenced by `include!`; exact arguments are listed in `target/v13-verification/included-files.txt` |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | Passed: 947 tests, zero failures |
| `cargo run -p ech_mapgen` | Passed |
| `cargo run -p ech_app` | Attempted; Windows denied replacing `target/debug/ech_app.exe` because the user's existing application was running |
| `cargo rustc -p ech_app --bin ech_app -- -o E:/Project-Echelon/target/v13-verification/ech_app_v13.exe` | Passed; rustc emitted its expected output-path override warnings |
| `ECH_COMMAND_UI_PROBE=1 target/v13-verification/ech_app_v13.exe` (environment set in the subprocess) | Passed; native process exited 0 |

Development also used `cargo fmt --all`, direct `rustfmt --edition 2024` on the included files, filtered `cargo test -p ech_sim command_v13 -- --nocapture`, `cargo test -p ech_sim --lib`, and `cargo test --workspace --all-targets --no-fail-fast`. Intermediate failures exposed stale two-Division expectations, mismatched fallback seams, reserve admission before source reconciliation, and continuity arbitration. They were corrected before the successful final suite. The sustained offensive test now observes seven retained failed contacts instead of six after stronger safety allocation; its combat, exploitation depth, determinism and settled-work assertions still pass.

The native run uses the same real toolbar command queue as player interaction. Its log records Army `20049`, Corps `20050` and `20051`, then reserve formation `115` under Corps `20050` with physical Units `1013` through `1016`. The first capture attempt preceded shader readiness and was blank; later captures are used for visual inspection. Native verification covers formation creation/cards and reserve designation/presentation. Offensive, fallback, handback and recovery behaviour are verified through deterministic simulation tests, not claimed as an extended interactive campaign playtest.

The final 1920x1080 captures were visually inspected: [Army and two Corps cards](../target/v13-verification/native-150.png) and [reserve designation and compact inspector](../target/v13-verification/native-250.png). The native log is [native-probe.log](../target/v13-verification/native-probe.log). Army/reserve creation works while paused; aggregate statistics are retained simulation summaries and can lag a just-issued command until the next fixed-tick summary update. Dense OOB text wrapping remains a prototype presentation limitation.

Explicit invariant confirmation: an Army cannot execute through a flat Division roster; Form Army creates missing Corps and preserves valid selected Corps. All Army intent delegates, with Corps retaining detailed execution and the unique UnitId controller index. Repairable Critical gaps outrank ordinary reserve preservation except authoritative withdrawal, with direct continuity restoration counted as emergency work. Coherent reserves and capable ad-hoc formations work below Corps. Offensives retain their objective through culmination/reorganisation/recovery. Routine Army work reads child summaries, not descendant Battalions. Gameplay state is deterministic pure Rust, manual commands remain authoritative, and no networking, supply or surrender system was added.

## Changed files

The list below identifies V1.3 edits relative to the session's initial file inventory, including the simulation module/export wiring. Pre-existing uncommitted V1.2/V1.2.1 work was preserved. No commit was created.


- `AGENTS.md`
- `README.md`
- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/command_cards.rs`
- `crates/ech_app/src/command_lines.rs`
- `crates/ech_app/src/defensive.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/oob_panel.rs`
- `crates/ech_app/src/operational_ui.rs`
- `crates/ech_app/src/selection.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_app/src/units.rs`
- `crates/ech_sim/src/defensive.rs`
- `crates/ech_sim/src/diagnostics.rs`
- `crates/ech_sim/src/frontline.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/offensive.rs`
- `crates/ech_sim/src/oob.rs`
- `crates/ech_sim/src/operational_command.rs`
- `crates/ech_sim/src/orders.rs`
- `crates/ech_sim/src/scenario.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/army_operations.rs`
- `crates/ech_sim/src/state/cohesion.rs`
- `crates/ech_sim/src/state/command_hierarchy.rs`
- `crates/ech_sim/src/state/command_summaries.rs`
- `crates/ech_sim/src/state/command_v13_tests.rs`
- `crates/ech_sim/src/state/defensive.rs`
- `crates/ech_sim/src/state/defensive_tests.rs`
- `crates/ech_sim/src/state/fallback.rs`
- `crates/ech_sim/src/state/fallback_tests.rs`
- `crates/ech_sim/src/state/offensive_execution.rs`
- `crates/ech_sim/src/state/offensive_performance_tests.rs`
- `crates/ech_sim/src/state/offensive_planner.rs`
- `crates/ech_sim/src/state/offensive_planner_tests.rs`
- `crates/ech_sim/src/state/offensive_reorganisation.rs`
- `crates/ech_sim/src/state/offensive_reserves.rs`
- `crates/ech_sim/src/state/offensive_safety.rs`
- `crates/ech_sim/src/state/offensive_v3_sustained_tests.rs`
- `crates/ech_sim/src/state/reserve_formations.rs`
- `docs/architecture.md`
- `docs/operational-command-reserve-v1.3.md`
- `docs/prototype-scope.md`
