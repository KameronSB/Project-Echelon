# Offensive Execution V3 implementation report

This milestone adds bounded formation operational reserves, local breach security,
shallow exploitation and provisional line loop erasure. It does not add strategic
AI, deep pursuit, networking, save/load or ad-hoc formation creation.

## Behavior and authority

1. **Reserve architecture.** `OffensiveExecution` owns selected stable UnitIds,
   target/revision and retained selection inputs. Participants keep their original
   effective FormationId responsibility, fixed lane and objectives. Reserve is a
   typed role, separate from existing per-combat capacity reserves.
2. **Reserve policies.** None/Auto/10/20/30 are typed, faction-validated commands.
   Auto is the default. Targets use integer floor and leave at least one eligible
   participant nonreserve; 25 eligible participants yield 2/5/7 for 10/20/30.
   Explicit None together with exploitation None preserves the V2 baseline path.
3. **Posture.** Auto gives Cautious/Balanced/Aggressive 30/20/10 percent. Existing
   V2 odds, Organisation, group-size, commitment and combat rules are unchanged.
   Stable valid reserves are retained before filling vacancies by Organisation,
   participant order and UnitId; small numerical changes do not rotate them.
4. **Staging.** Reserves stay in an already friendly, idle position in their own
   lane within three cells of the committed responsibility. No staging route is
   issued. Material displacement may select a nearer eligible participant; a pool
   may be underfilled. Manual queues retain priority. HQs are not participants;
   their responsibility solver and hysteresis remain unchanged.
5. **Breach state.** LocalSuccess, Candidate, Secured and Exploitable are retained
   typed records. Actual plan-owned forward territorial entry records provenance;
   ordinary captures stay LocalSuccess, while combat advance may qualify further.
   At most four records are retained in a radius-four responsibility ribbon.
6. **Security conditions.** The captured cell must remain friendly, the captor
   must survive and be ready, a traversable forward continuation must exist outside
   failed contacts, and a friendly local connection must reach the committed
   source frontage through the original rear origin. Cautious requires two friendly
   shoulders, Balanced one shoulder or organised support. Aggressive permits a
   connected unsupported depth of one; depth two requires shoulder/support.
7. **Widening before deepening.** Limited holds an unsafe candidate's eligible
   captor from routine deeper advance and offers an adjacent shoulder step no
   deeper than the breach. Existing odds, readiness, local group limit and failed
   contacts still govern admission. No legal shoulder means hold.
8. **Commitment.** Existing commitments retain priority. Breaches rank by objective
   distance, estimated forward defence, shoulders/support and stable breach ID.
   Nearby ready idle reserves in the same responsibility rank by distance then ID.
   Per-breach limits are one/two/three by posture; the ordinary overall commitment
   ceiling also applies. A full ceiling waits rather than creating a failure.
9. **Envelope/depth.** A commitment pins the original breach, friendly approach
   ribbon and a two-cell forward envelope toward the fixed objective. Approach is
   friendly-only. Each forward step uses normal movement or adjacent shared
   combat. Later reserve captures and Resume cannot reset the maximum observed
   depth or rebase the envelope.
10. **Failed front beside a breach.** A failed frontal coordinate remains latched.
    A different secured local breach may commit an eligible reserve; neither
    posture nor a neighbouring success reactivates the failed participant/contact.
    Explicit Pause/Resume remains the reactivation boundary without resetting depth.
11. **Combat and lifecycle.** Primary/support victory semantics and combat indexes
    remain unchanged. Lost connection, unsafe shoulders, low readiness, failure,
    depth/objective, source, manual/member or lifecycle changes halt/release matching
    actions with typed reasons. Cleanup preserves manual queues, unrelated actions
    and surviving participants in shared combat. Pause preserves reserve identity;
    Cancel clears execution history while retaining policy; completion releases it.
    An acknowledged failed-intent revision lets Resume retry a Halted commitment
    while still detecting a later new failure. Each Battalion has at most one
    commitment per execution; Released histories cannot refill the reserve pool,
    and their eligible units return to ordinary coordination. Cancel/Execute permits
    a fresh commitment without silently rebasing a running operation.

## Work, compatibility and authoring

12. **Performance.** The 25-participant Cautious/Balanced workload runs 600 active
    plus 200 settled ticks. A wider-front scenario runs 1,200 active plus 200 settled
    ticks and produces actual depth-two exploitation. Measurements appear below.
    V3 uses exact local retry inputs for reserves, breach classification, widening
    and exploitation. Inputs include local supporting participants' readiness,
    power, engagement and manual ownership. Released commitment history does not
    keep obsolete envelope regions subscribed. New disposable counters cover
    selection/role publication, breach evaluation/revision, bounded connection
    searches/nodes, and exploitation reconsideration/commitment/path requests.
13. **Determinism/multiplayer.** Historical selections, captures, envelopes, depths
    and retry inputs are serializable authoritative state. Ordered stable IDs and
    integer policies drive decisions. Counters, UI polling and rebuilt caches are
    not command inputs; no network, save/load or replay infrastructure is added.
14. **Ad-hoc compatibility.** The implementation uses capability validation, stable
    FormationId responsibility and frozen effective participant snapshots. It adds
    no Corps/Division-specific planner implementation or fake reserve formation.
15. **Line authoring.** Both tools call `ech_core::loop_erased_path`; offensive
    strokes use exact microhex identities and defensive strokes exact boundary
    corner vertices reconstructed into edges. Pointer state stays client-local.
16. **Exact erasure.** `A-B-C-D-E-F-C` becomes `A-B-C`; retracing progressively
    shortens the suffix, repeated edges/cells do not duplicate it, and continued
    dragging through G-H yields `A-B-C-G-H`. A complete boundary ring can erase all
    provisional edges and remains unconfirmable. New gestures retain the existing
    replace-stroke semantics. Erased vertices can be reused without a stale index.
17. **Shared helper and validator boundary.** Both tools share the pure-Rust helper.
    Confirm queues only canonical Create/Edit geometry; Cancel preserves the
    committed original. Final authority still rejects unsupported geometry.
    Effective projection, continuation seeds, generation publication and render/
    hit-test consistency are not repaired or relaxed by authoring loop erasure.

## Delivery evidence

18. **Tests.** 771 workspace tests pass: 312 app, 43 core, one map-generator CLI,
    and 415 simulation tests. This adds 44 tests over the 727-test baseline:
    four pure authoring, six app authoring, five policy/UI/diagnostics, one reserve
    rule and 28 focused V3 simulation tests (including both sustained scenarios).
19. **AGENTS.md.** Changed for two durable requirements: preserve pinned breach,
    reserve/envelope/depth history as authority; canonicalise provisional drawing
    through exact identities without applying loop erasure to effective projection
    or weakening validators. Its scope exclusion now permits this bounded V3 work.
    No milestone changelog was added to AGENTS.md.
20. **Files changed.** 34 files; full inventory below.
21. **Dirty changes.** The checkout was clean at the start of this V3 milestone.
    No files were staged or committed and no unrelated changes were discarded.
22. **Verification.** Formatting, direct included-file formatting checks, workspace
    check, Clippy with warnings denied, all-target workspace tests, focused V2/V3,
    shared-combat/HQ/line tests, map-generator smoke and diff check pass. The separate
    native app opened a responding window and closed normally with the linker
    workaround below; ordinary PDB-enabled linking still reproduced LNK1318.
23. **Native checks.** Startup/close smoke does not verify native pointer drawing,
    render appearance or sustained frame responsiveness. Manual checks must cover
    loop/retrace/reconnection feel, scaled two-row controls, inspector readability,
    combat overlays/frontline visibility and long offensive play on native GPU.
24. **Next-milestone limits.** No rear staging solver, traffic deconfliction, timed
    assembly, deep exploitation, strategic reserves, encirclement/counterattack AI,
    supply or intelligence model is added. Fixed lanes can crowd a breach; limited
    commitments stop at the original depth envelope and require explicit lifecycle
    reactivation after a halt. Source safety may suspend a promising operation.

## Deterministic work measurements

Counts below are for the same existing 25-participant, two-rank defensive fixture
for 600 ticks. V2 explicitly selects reserve None and exploitation None. V3 selects
Auto and Limited. Therefore the V3 column includes intentional gameplay changes
from withholding reserves and evaluating breaches; it is not an equivalent-decision
speedup comparison. A fresh run of the retained V2 test exactly reproduces all
listed counters from the committed V2 stabilisation report, including 24/88 planner
revisions, 128/141 paths, 29/67 intent writes and zero V3 work.

| Work | V2 Cautious | V2 Balanced | V3 Cautious | V3 Balanced |
| --- | ---: | ---: | ---: | ---: |
| Plans checked | 31 | 145 | 28 | 197 |
| Planner revisions | 24 | 88 | 20 | 105 |
| Participant visits | 600 | 2,200 | 493 | 2,469 |
| Local targets | 111 | 106 | 74 | 99 |
| Candidate groups / friendly estimates | 264 | 222 | 214 | 428 |
| Enemy estimates | 649 | 2,113 | 523 | 3,012 |
| Exposure evaluations | 792 | 575 | 486 | 626 |
| Ordinary offensive path requests | 128 | 141 | 83 | 123 |
| Exploitation path requests | 0 | 0 | 4 | 9 |
| Intent writes | 29 | 67 | 22 | 59 |
| Reserve selections | 0 | 0 | 10 | 34 |
| Reserve role writes | 0 | 0 | 7 | 5 |
| Breach evaluations / revisions | 0 / 0 | 0 / 0 | 39 / 15 | 352 / 47 |
| Local connection searches / visited nodes | 0 / 0 | 0 / 0 | 93 / 409 | 878 / 4,041 |
| Exploitation reconsiderations / commitments | 0 / 0 | 0 / 0 | 7 / 1 | 87 / 2 |
| Frontline projections | 5 | 11 | 3 | 10 |
| Projection distance calculations | 4,668 | 15,806 | 2,460 | 12,191 |
| Combats / failed contact coordinates | 3 / 0 | 7 / 7 | 2 / 0 | 7 / 7 |

All new operational counters, planner revisions, route requests and intent writes
are zero in the final 200-tick settled intervals. Connection traversal is bounded
by the radius-four domain: visited nodes cannot exceed 61 per search. Tests use
work-count bounds, never elapsed-time pass thresholds. The original narrow front
can crowd captured cells and leave a reserve's legal approach blocked; its
commitment does not repeatedly repath or deepen through an occupied cell.

The wider-front scenario changes only authored source/objective geometry through
normal commands before activation, preserving 25 participants, existing layered
defenders and Balanced Auto/Limited policies. Real ticks produce eight combats
(up to five simultaneous), six combat-created secured breaches, four commitments,
two reserves at depth two and eight failed-contact coordinates. No direct test
coordinate-entry or combat-resolution calls manufacture its successes.

| Work over 1,200 active ticks | Count |
| --- | ---: |
| Plans / revisions / participant visits | 223 / 133 / 2,919 |
| Local targets / candidate groups | 116 / 276 |
| Ordinary / exploitation path requests | 145 / 19 |
| Intent writes | 79 |
| Reserve selection / role writes | 49 / 5 |
| Breach evaluations / revisions | 355 / 86 |
| Connection searches / visited nodes | 948 / 3,865 |
| Exploitation reconsiderations / commitments | 118 / 4 |
| Movement searches / visited nodes | 164 / 915 |
| Frontline projections / distance calculations | 22 / 106,355 |
| HQ solves / routes | 4 / 1 |

The final 200 ticks produce zero in every measured work counter. All 1,400 ticks
remain authoritatively equal to a clone whose disposable sector cache and counters
are cleared independently. Both successful reserves stop at their original
maximum depth; failed contacts never reactivate without an explicit command.
These are headless simulation measurements, not native FPS or pointer evidence.

## Changed files

- `AGENTS.md`
- `README.md`
- `assets/rules/README.md`
- `crates/ech_app/src/diagnostics.rs`
- `crates/ech_app/src/frontline.rs`
- `crates/ech_app/src/frontline_authoring_tests.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/offensive_authoring_tests.rs`
- `crates/ech_app/src/operational_ui.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_app/src/toolbar_icon_tests.rs`
- `crates/ech_app/src/toolbar_icons.rs`
- `crates/ech_core/src/lib.rs`
- `crates/ech_core/src/line_authoring.rs`
- `crates/ech_sim/src/breakthrough.rs`
- `crates/ech_sim/src/diagnostics.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/offensive.rs`
- `crates/ech_sim/src/offensive_reserves.rs`
- `crates/ech_sim/src/orders.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/offensive_breakthrough.rs`
- `crates/ech_sim/src/state/offensive_breakthrough_tests.rs`
- `crates/ech_sim/src/state/offensive_execution.rs`
- `crates/ech_sim/src/state/offensive_execution_tests.rs`
- `crates/ech_sim/src/state/offensive_performance_tests.rs`
- `crates/ech_sim/src/state/offensive_planner.rs`
- `crates/ech_sim/src/state/offensive_planner_tests.rs`
- `crates/ech_sim/src/state/offensive_reserve_tests.rs`
- `crates/ech_sim/src/state/offensive_reserves.rs`
- `crates/ech_sim/src/state/offensive_v3_sustained_tests.rs`
- `docs/architecture.md`
- `docs/offensive-v3-report.md`
- `docs/prototype-scope.md`

## Verification commands

- `cargo fmt --all -- --check`: passed.
- `cargo check --workspace --all-targets`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --workspace --all-targets`: passed, 771 tests, none ignored.
- `rustfmt --edition 2024 --check` applied directly to all 13 `include!` files:
  passed. The file list is discovered from literal include paths beneath `crates`.
- `cargo test -p ech_sim v3_ -- --nocapture`: passed, 28 tests; includes the
  Cautious/Balanced 600+200 and wider Balanced 1,200+200 scenarios.
- `cargo test -p ech_sim v2_sustained_corps_workload_measurement -- --nocapture`:
  passed, one test running both postures with unchanged V2 counts.
- `cargo test -p ech_sim shared`: passed, six focused shared-combat/ownership tests.
- `cargo test -p ech_sim headquarters`: passed, 17 tests.
- `cargo test -p ech_core`: passed, 43 tests.
- `cargo test -p ech_app --bin ech_app authoring`: passed, six tests.
- `cargo test -p ech_app --bin ech_app frontline::tests`: passed, 47 tests.
- `cargo run -p ech_mapgen`: passed with the expected GIS-placeholder message.
- `git diff --check`: passed.

During development, tests caught legal-admission/OOB fixture mistakes and a
failure-revision assertion that sampled before the terminal status increment;
the fixtures/assertion were corrected while preserving their behavioral checks.
Clippy's two let-chain suggestions and argument-count warning were fixed without
lint suppression. Final commands above passed after those corrections.

## Native startup and PDB limitation

The first isolated smoke build with `-C debuginfo=0 -C strip=debuginfo` still
invoked MSVC `/DEBUG` and failed with `LNK1318: Unexpected PDB error; LIMIT (12)`.
That is a reproduced build limitation, not a passing normal debug launch. Only
this turn's failed generated smoke PDB was removed, using its checked absolute
path; unrelated artifacts and the existing application process were preserved.

This exact build then succeeded:

```powershell
cargo rustc -p ech_app --bin ech_app -- -C debuginfo=0 -C strip=debuginfo -C link-arg=/DEBUG:NONE -o E:/Project-Echelon/target/ech-v3/ech_app_smoke.exe
```

MSVC documents `/DEBUG:NONE` as disabling PDB generation; applying compiler-side
stripping alone did not suppress the linker request in this environment.
[MSVC /DEBUG reference](https://learn.microsoft.com/en-us/cpp/build/reference/debug-generate-debug-info?view=msvc-170).
Cargo emitted the expected explicit-output-name/out-directory warnings; no
repository build configuration, dependency or compiler version was changed.

The generated executable was launched with PowerShell `Start-Process`, the
repository working directory, `-WindowStyle Hidden`, and separate stdout/stderr
logs. Its window title became `Project Echelon` and `Responding` was true.
`CloseMainWindow()` returned true and the process exited within ten seconds.
The already-running `target/debug/ech_app.exe` process was left running. The
stderr log contained the startup banner and no panic. The process API did not
return a usable executable exit-code value, so none is claimed.

Logs and the smoke executable are beneath ignored `target/ech-v3`. The normal
`cargo run -p ech_app` PDB-enabled build was not claimed to pass. This smoke
verifies startup/close only; native drawing, overlay visibility, scaled UI
readability and sustained frame responsiveness remain manual playtests.
