# Project Echelon: HQ and physical frontage correctness pass

Historical startup audit: the later [independent startup correction](independent-startup.md) explicitly removes the two Force formations and HQs identified in this report. The frontage and label corrections remain in place.

Verified 16 September 2026. This pass builds on the existing V1.2 cohesion/fallback and V1.3 command/delegation work. No scenario units, dependencies, command echelons or major systems were added. The pre-existing working-tree changes were preserved; nothing was committed.

## Findings and startup HQ audit

The standard scenario was already correct: each faction starts with one Force, three Divisions, one independent Brigade and one independent Regiment. Army formations/HQs and Corps formations/HQs are all zero. The historical small scenario fixtures still contain Corps intentionally; they are not standard startup.

The legacy seed labels `A-CORPS-HQ` and `B-CORPS-HQ` are relabelled to Force HQs by the standard scenario builder. Units 1091 and 2091 belong to the legitimate Forces. They are neither unwanted Corps HQs nor phantom Bevy entities. No legitimate HQ was deleted, and no scenario ownership change was necessary.

Native startup audit (positions are axial micro-hex coordinates; name is the owning formation's name):

| UnitId | FormationId | Kind | Name | Position | Authoritative/on map | Render entity |
|---|---|---|---|---|---|---|
| 1090 | 110 | Division | A 1st Infantry Division | (-5, -1) | yes | yes |
| 1091 | 100 | Force | A Force | (-6, -1) | yes | yes |
| 1190 | 112 | Regiment | A Independent Regiment | (-4, 0) | yes | yes |
| 1290 | 115 | Brigade | A Independent Brigade | (-7, 2) | yes | yes |
| 1490 | 130 | Division | A 2nd Infantry Division | (-7, -3) | yes | yes |
| 1590 | 140 | Division | A 3rd Infantry Division | (-7, 5) | yes | yes |
| 2090 | 210 | Division | B 1st Infantry Division | (5, 1) | yes | yes |
| 2091 | 200 | Force | B Force | (6, 1) | yes | yes |
| 2190 | 212 | Regiment | B Independent Regiment | (4, 0) | yes | yes |
| 2290 | 215 | Brigade | B Independent Brigade | (7, -2) | yes | yes |
| 2490 | 230 | Division | B 2nd Infantry Division | (7, 3) | yes | yes |
| 2590 | 240 | Division | B 3rd Infantry Division | (7, -5) | yes | yes |

All seven native capture audits reported `phantom-markers=0`. Startup rendering tests also verify unique markers, real authoritative units and matching HQ ownership. Existing creation tests verify a new Corps gets its physical XXX HQ, and Form Army creates an XXXX Army HQ with required XXX Corps HQs.

## Why physical holes existed

Ordinary deployment treated stacked capacity as additional deployment slots and retained those assignments. Coverage repair measured projected combat power: one nearby Battalion could cover several windows without standing on each friendly position. Ordinary reserve selection could then remove a physically necessary holder because combat coverage remained adequate. Power-weighted Army partitioning could also allocate more positions to a Corps than its Battalion count could physically hold.

The fix separates three concepts: committed contact topology, combat-power coverage, and actual physical primary duty. Nearby support still contributes to multiple combat windows. An incoming route is reported separately from an occupied cell.

## Deployment, reserves and authority

Ordinary deployment policy version 2 gives each distinct required friendly position one primary slot. It retains legal stationary holders and valid incoming routes before considering replacements. Units with manual queues, active combat/offensive ownership, explicit defensive missions or executing fallback ownership are unavailable for ordinary reassignment.

Assignment uses deterministic retained source/component responsibility and subordinate locality. It fills empty slots with ordinary units in their preferred span, then ordinary surplus within the same committed component, then ordinary reserves through the same two stages. Existing bounded route search, stable ordering and route dependencies remain in use. Candidate ranking retains previous destinations and locality/crossing preferences, then valid movement cost and stable ties; it is not a global minimum-distance matching solver. Once every required slot has a primary, extra Battalions remain available behind the line.

Reserve release happens only after a valid destination route is admitted. The ordinary reserve target is capped by usable Battalions minus required positions, and donor checks protect physical primary duty independently of combat-power coverage. Optional counterattacks cannot remove the sole retained primary; the existing narrowly scoped continuity-restoring counterattack can use the restoration exception with combat-power safety checks.

Initial Army sector admission uses cached hierarchical Battalion counts to cap power-weighted lengths when enough total force exists. It redistributes excess length deterministically at admission; it does not add recurring Army descendant scans or silently reassign settled Corps responsibility.

With 15 usable Battalions for 21 positions, the simulation retains 15 physical holders and reports six unfilled positions. Multi-window combat coverage remains available, and existing threatened-sector defensive rules still apply. Planned fallback leaves current occupancy requirements intact. Only executing withdrawal releases affected responsibility; completed fallback uses its rear positions. Manual Move/Attack/Shift authority and command admission are preserved.

Physical observations expose required, occupied, incoming, empty, ordinary stacked surplus, available reserves and committed reserves. Every unfilled position carries a reason: `NoEligibleUnit`, `OutsideAuthority`, `ManualOrder`, `HardCommitment`, `RouteUnavailableWithinBudget`, `CapacityRestriction`, `IntentionalFallbackRelease` or `UnresolvedTopology`. These are passive reads of retained state and indexed occupancy, not new pathfinding or projection calls. Reason classification is conservative when several restrictions coexist; it is not a counterfactual route proof for every possible donor.

Offensive activation now snapshots the full eligible roster rather than only primary assignments, preserving surplus participation and capability-based formations. Nearby non-primary support contributes power through bounded local-cell lookup. A regression-oracle failure also exposed a planner cache issue: coverage changed during movement admission must be consumed on the next wakeup, not marked as already evaluated. That invalidation is now retained correctly.

## Sector labels and performance

Corps labels derive from the middle of committed responsibility and start five world units toward the friendly rear. Eight deterministic screen candidates avoid sibling labels, nearby counter boxes, the command toolbar, operational inspector, defensive panel and sector legend where possible. Boundary ticks remain at the actual seams. Army selection shows all sectors; Corps selection strengthens that sector and dims sibling geometry while keeping sibling text readable. Physical HQ counters remain on map, with Army XXXX and Corps XXX.

All anchors, colours, collision boxes and layout caches are client presentation. No label position enters `GameState`. Layout invalidates on quantized camera/projection changes, viewport/panel bounds, overlay/selection changes or relevant local occupancy. Counter lookup is bounded to a 7-by-7 coordinate neighbourhood per label, using occupancy indexes. There is no per-frame scan of all map units and no general collision solver.

Simulation deployment remains source-dirty and retained. Settled 34/21 and 21/21 tests perform zero additional frontline route work. Local topology tests retain valid assignments; unrelated Corps do no defensive reconsideration. Army counts reduce dirty child summaries. Passive observations and selection tests preserve exact authoritative equality. Stable IDs, explicit command boundaries, operational membership and participant snapshots remain usable for ad-hoc formations; no Division/Brigade/Regiment execution special case was introduced below the existing Army-to-Corps rule. No networking was added.

## Verification

Final commands executed successfully:

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo build -p ech_app
```

Also executed `rustfmt --edition 2024 --check` directly against all 26 Rust files discovered from literal `include!("...rs")` declarations. Result: passed.

Workspace tests: 978 passed, zero failed: ech_app 357, ech_core 43, mapgen integration 1, ech_sim 577. Coverage includes startup HQ authority, created HQ symbols, 34/21 and 21/21 occupancy, 15/21 shortage, strong reserve targets, ordinary stack repair, manual precedence, executing fallback, changed-topology retention, settled work, clone equality, label rear offset/separation and non-authoritative selection/reads. The 600-tick local-cache versus forced-full-reconsideration oracle passes. Existing offensive workload fixtures explicitly stage attack assembly now that ordinary deployment no longer stacks the entire roster; their measured deterministic combat/work baselines were updated for the resulting trajectories.

Local logs and audit dumps are under [logs/hq-frontage-pass](../logs/hq-frontage-pass/), ignored by Git through `logs/.gitignore`. They include `final-check.log`, `final-clippy.log`, `final-tests.log`, `final-build.log`, `final-native.err` and `final-native.out`. Earlier investigation logs include failures fixed during this pass; they are not the final result. Screenshots remain under [artifacts/hq-frontage-pass](../artifacts/hq-frontage-pass/).

## Normal native verification

The freshly built normal `target/debug/ech_app.exe` ran with the existing opt-in `ECH_COMMAND_STABILISATION_PROBE=1` verification path. It uses the ordinary Form Army toolbar action, command queue, normal fixed-tick simulation and renderer. This is a scripted native run, not an alternate simulation executable. The computer-use bridge was unavailable, so this does not claim independent manual mouse/keyboard testing.

```powershell
$env:ECH_COMMAND_STABILISATION_PROBE = '1'
New-Item -ItemType Directory -Path 'E:\Project-Echelon\logs\hq-frontage-pass' -Force
Start-Process -FilePath 'E:\Project-Echelon\target\debug\ech_app.exe' -WorkingDirectory 'E:\Project-Echelon' -WindowStyle Hidden -RedirectStandardOutput 'E:\Project-Echelon\logs\hq-frontage-pass\final-native.out' -RedirectStandardError 'E:\Project-Echelon\logs\hq-frontage-pass\final-native.err' -PassThru
```

Startup had 12 legitimate HQ entities and zero Army/Corps or phantom markers. Form Army produced Army 20049 / HQ 2591, Corps 20050 / HQ 2592 and Corps 20051 / HQ 2593. The inspector and physical counters showed XXXX and XXX respectively. At tick 300 in the final capture:

| Responsibility | Usable Battalions | Required | Occupied | Incoming | Empty | Ordinary stacked surplus | Available reserves |
|---|---:|---:|---:|---:|---:|---:|---:|
| Corps 20050 | 13 | 8 | 8 | 0 | 0 | 0 | 3 |
| Corps 20051 | 21 | 13 | 13 | 0 | 0 | 0 | 5 |
| Total | 34 | 21 | 21 | 0 | 0 | 0 | 8 |

Thus 21 primary line holders settled, with 13 surplus Battalions: eight designated reserves and five otherwise available for support/depth. Combat coverage is reported separately. Screenshots show rearward separated sector labels, preserved seam cues and selection emphasis without labels over the contact counters or operational panels.

- [Startup](../artifacts/hq-frontage-pass/01-startup.png)
- [Created Army and Corps HQs](../artifacts/hq-frontage-pass/02-created-hqs.png)
- [Army responsibility](../artifacts/hq-frontage-pass/03-army-spans.png)
- [First Corps selected](../artifacts/hq-frontage-pass/04-first-corps.png)
- [Second Corps selected](../artifacts/hq-frontage-pass/05-second-corps.png)
- [Settled physical occupancy](../artifacts/hq-frontage-pass/07-coverage-settled.png)

## Limits

The physical minimum applies to eligible, reachable, capacity-admissible positions within committed responsibility, with manual/hard commitments, executing release and unresolved topology reported explicitly. Route search remains deliberately bounded. This pass verifies representative deterministic workloads, not a new 20,000-entity benchmark. Collision avoidance uses approximate local counter boxes and eight candidates; if none is safe, a label is hidden rather than placed over a panel. The native screenshots verify the standard view and two Corps selections, not every camera angle, resolution or extreme crowding case. Existing unrelated OOB/inspector text overflow remains outside this label-placement pass.

## Files changed by this pass

The inventory below is relative to the session-start SHA-256 snapshot, not Git HEAD (the worktree already contained V1.2/V1.3 work):

- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/cohesion.rs`
- `crates/ech_sim/src/frontline.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/operational_command.rs`
- `crates/ech_sim/src/state/army_operations.rs`
- `crates/ech_sim/src/state/army_partition_tests.rs`
- `crates/ech_sim/src/state/cohesion.rs`
- `crates/ech_sim/src/state/cohesion_tests.rs`
- `crates/ech_sim/src/state/command_summaries.rs`
- `crates/ech_sim/src/state/defensive.rs`
- `crates/ech_sim/src/state/defensive_tests.rs`
- `crates/ech_sim/src/state/fallback_tests.rs`
- `crates/ech_sim/src/state/offensive_execution.rs`
- `crates/ech_sim/src/state/offensive_execution_tests.rs`
- `crates/ech_sim/src/state/offensive_performance_tests.rs`
- `crates/ech_sim/src/state/offensive_planner_tests.rs`
- `crates/ech_sim/src/state/offensive_v3_sustained_tests.rs`
- `crates/ech_sim/src/state/physical_frontage.rs` (new)
- `crates/ech_sim/src/state/physical_frontage_tests.rs` (new)
- `crates/ech_app/src/defensive.rs`
- `crates/ech_app/src/frontline/army_sectors.rs`
- `crates/ech_app/src/operational_ui.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_app/src/toolbar/stabilisation_probe.rs`
- `crates/ech_app/src/units.rs`
- `docs/hq-frontage-correctness-pass.md` (new)
- Generated local logs/audit dumps in `logs/hq-frontage-pass/`, screenshots in `artifacts/hq-frontage-pass/`, and native PPM captures in `target/command-stabilisation-verification/`.
