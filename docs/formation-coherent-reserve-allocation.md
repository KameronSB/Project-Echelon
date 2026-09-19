# Formation-coherent reserve allocation and complete rear deployment

This follows `reserve-hq-selection-inspector.md` on the existing uncommitted `codex/reserve-hq-selection` checkout. The incoming source was copied to ignored `target/coherent-reserve-baseline` before policy edits. No reset, branch switch, commit, merge or dependency change was performed. This report lists only the incremental changes.

## Reproduction and cause

Three command-driven regression cases were added and executed before policy changes. All three failed (`target/formation-reserve-before.log`): an independent Regiment was not selected, no nested Regiment was selected, and eligible battalion `1004` had neither frontage nor a destination. In that ordinary two-Division-plus-independent-Regiment case, its actual controller was runtime Corps `20049`, the defensive target was **42 defence-power units**, and the old allocator selected scattered battalions `1023, 1025, 1026, 1027, 1028`. Battalion `1004` had no manual override or active commitment. Its old “intentional hold” was an allocation fallthrough, not an exclusion.

The prior native Army example's battalion `1027` was also unallocated. Its absence from the selected reserve set did not establish a reason for remaining at spawn. It now receives a distinct rear-support assignment through ordinary movement. Battalion `1026` can instead be a frontage assignee under the new selection; the regression follows actual duties rather than preserving obsolete reserve identities.

The ordering caused the gap: frontage consumed individual battalions first, defensive reserve selection ranked the remaining battalions by distance, and coherent `ReserveFormation` records were created only by explicit designation. Unselected surplus had no rear task. The new allocator extends the existing defensive selection/admission path and reuses the coherent ownership, commitment, staging, movement and retry machinery.

## Resulting policy and safety

The version-5 defensive policy considers actual effective descendants before the next frontage reconciliation: eligible direct subformations first, then intact descendant subformations, larger fitting groups before fragments, with stable IDs as tie breakers. It retains suitable existing groups. Combat power remains the target metric; it is not replaced with battalion count. Whole groups cannot exceed the remaining target. Small residual individual selection retains the existing bounded tolerance and prefers siblings/retained parents to limit fragmentation.

The source's admitted participant snapshot, effective ancestry, current authority, readiness, protected orders and commitments constrain selection. Each component must retain enough eligible physical holders. Automatic groups use the same `ReserveFormation` records as explicit designations, with their source and occupied-front withdrawal positions retained in authoritative state. Explicit designation can adopt an automatic group. No operational/admin parent is changed and no physical HQ is created by allocation.

Selection and withdrawal are separate: a selected occupied-front member retains its physical duty until a replacement is present. Existing physical and combat-power donor checks gate staging. Same-batch departures are accounted for so two surplus holders cannot both leave the last occupied cell. Coherent and surplus destinations prefer less-loaded rear cells, including admitted incoming movement. HQ reservation accounting also includes inbound battalions.

Eligible surplus beyond the selected target gets `RearSupport` duty, owner-associated rear geometry and a retained destination through the existing defensive movement owner. It is not counted as selected reserve. Manual, recovery, authority, commitment, reintegration and replacement restrictions have retained factual reasons. Arrival persists after the queue completes. The explicit `None` reserve policy retains its documented all-forward compatibility behavior and reports that policy rather than pretending an unassigned unit is intentionally holding without explanation.

A wholly reserved formation's physical HQ resolves supporting responsibility through the reserve owner and stays within the existing group staging radius while satisfying its existing echelon rear band. Shared hosts continue to resolve to one physical authority; an organic Regiment does not acquire a new HQ or drag a still-active Division's shared host away from its other duties. The distance bands themselves are unchanged.

Rear deployment exposed a fallback capacity interaction: one wave could target a cell occupied by another friendly wave that still had to leave. Existing wave sequencing now prefers admissible destinations and waits for that known friendly capacity change; genuine route loss retains its existing explicit-resume latch. The prior completed-fallback regression passes unchanged in its safety assertions.

Only shared duty labels and the existing fallback reason label changed in presentation. The OOB and inspector layouts and selection behavior are preserved. UI reads do not allocate or move units.

## Command-driven evidence

`cargo test -p ech_sim formation_reserve_ -- --nocapture` runs eight focused tests without preassigning reserves or staging destinations:

* Two Divisions plus an independent Regiment, on both sides: intact `112` / `212` selected, correct Corps owner, all three battalions and the Regiment HQ reach the retained group area, and the group remains unchanged for another 100 ticks with completed queues.
* Two Divisions without an independent group: an actual nested three-battalion Regiment is selected, with unchanged OOB definition/parentage.
* Fifteen equally strong eligible battalions (six others genuinely recovering at admission): target 30 defence power selects the intact three-battalion independent Regiment.
* Unequal strength: target 39 from 195 actual defence power; the weakened intact Regiment has three members but contributes only 15 power. Selection respects power rather than headcount.
* Three Divisions plus an independent Regiment at 30 percent: target 90 selects one whole nine-battalion Division instead of fragments.
* A target smaller than an intact Regiment groups the two selected battalions under one actual Regiment and reproduces exact cloned-state equality over 450 ticks.
* An occupied front retains a physical friendly holder at every originally occupied cell throughout 450 ticks of replacement/withdrawal.
* A protected manual member prevents its whole Regiment being seized. Every eligible default-policy participant in the surplus case receives a real destination.

Older defensive/relief/contact fixtures had assumed every non-reserve was still at the front or adjacent to a scripted setup coordinate. Those fixtures now identify the actual frontage holder and traverse legal fixture setup paths. Their relief, coverage, manual-order and combat-index assertions remain. The synthetic long-route regression now follows actual remote surplus `1027/1028`, observing admitted movement, adjacent steps, arrival and a further 100 ticks of stable destinations.

## Incremental files

| File | Increment |
| --- | --- |
| `crates/ech_sim/src/defensive.rs` | Policy version, surplus duty and retained exclusion reasons. |
| `crates/ech_sim/src/operational_command.rs` | Automatic source and replacement/withdrawal state on existing reserve groups. |
| `crates/ech_sim/src/state/reserve_formations.rs` | Formation-aware selection, shared admission, coherent staging/capacity, withdrawal and lifecycle protection. |
| `crates/ech_sim/src/state/defensive.rs` | Allocation before reconciliation, sibling fallback, surplus staging, reasons and power accounting. |
| `crates/ech_sim/src/state/physical_frontage.rs` | Replacement preference recognizes selected groups awaiting withdrawal. |
| `crates/ech_sim/src/state.rs` | Reserved HQ responsibility/capacity and new test include. |
| `crates/ech_sim/src/unit_duty.rs` | Rear-support role label. |
| `crates/ech_sim/src/state/unit_duty.rs` | Surplus destination, withdrawal commitment and factual exclusion observations. |
| `crates/ech_sim/src/fallback.rs` | Friendly capacity-wait reason. |
| `crates/ech_sim/src/state/fallback.rs` | Existing wave sequencing waits for friendly destination clearance. |
| `crates/ech_sim/src/state/formation_reserve_tests.rs` (new) | Eight command-driven allocation, movement, grouping and safety tests. |
| `crates/ech_sim/src/state/defensive_tests.rs` | Actual-holder/contact fixture setup and remote surplus arrival regression. |
| `crates/ech_sim/src/state/cohesion_tests.rs` | Relief fixture exhausts its actual frontage holder. |
| `crates/ech_sim/src/state/fallback_tests.rs` | Shared-combat fixture establishes an actual adjacent multi-unit contact. |
| `crates/ech_app/src/defensive.rs` | Existing panel's capacity-wait label only. |
| `crates/ech_app/src/battle_probe.rs` | Single native allocation capture and factual group/owner/destination audit. |
| `docs/formation-coherent-reserve-allocation.md` (new) | This incremental report. |

## Verification

Final source checks:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed. |
| `rustfmt --edition 2024 --check $includeFiles` | Passed on all 29 `include!` files; discovery script is in the previous report. |
| `cargo check --workspace --all-targets` | Passed; `target/formation-reserve-check.log`. |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed; `target/formation-reserve-clippy.log`. |
| `cargo test --workspace --all-targets` | 1,040 passed: 395 app, 43 core, 1 mapgen integration and 601 simulation tests; `target/formation-reserve-workspace-tests.log`. |

Focused iteration used `cargo test -p ech_sim formation_reserve_`, `cargo test -p ech_sim defensive_`, `cargo test -p ech_sim fallback_`, `cargo test -p ech_sim cohesion_army_completed_fallback`, `cargo test -p ech_sim defensive_reserve_is_physical_stable_and_idle_work_is_zero`, and `cargo test -p ech_sim --lib`. Initial failures guided the fixes described above; the final full workspace run passes all those tests. Formatting was applied with `cargo fmt --all` and direct `rustfmt --edition 2024 $includeFiles` before checking.

`cargo build -p ech_app` was blocked by an already-running user's `target/debug/ech_app.exe` (Windows access denied). That process was left running. A separate executable was successfully built with:

```powershell
cargo rustc -p ech_app --bin ech_app -- -o E:/Project-Echelon/target/debug/ech_app-coherent.exe
$env:ECH_COHERENT_RESERVE_PROBE = '1'
& E:/Project-Echelon/target/debug/ech_app-coherent.exe
```

The alternate-output build emitted only Rust's two expected `-o`/`--out-dir` output-path warnings. Normal workspace Clippy above remains clean. The native run exited successfully after 400 normal simulation ticks and one 1920x1080 capture. Its frozen authoritative-state equality check was `true`; log: `target/formation-reserve-native.log`. No mouse-automation setup or six-capture matrix was run.

Native results in the standard synthetic Army command flow:

| Actual allocation | Destination / result |
| --- | --- |
| Corps `20051`, target 42 defence power, available selected reserve power 40 | Whole independent Regiment `112` contributes three battalions; one residual local reserve supplies the remaining selected power. |
| Regiment `112`, battalions `1010,1011,1012` | Coherent around anchor `(-4,0)`; arrived at `(-5,1)`, `(-4,2)`, `(-4,-1)` respectively, retaining owner `20051`. |
| Regiment `112` physical HQ `1190` | At assigned rear command position `(-2,-2)`, within two hexes of the reserve anchor. |
| Corps `20050`, target 26 defence power, available selected reserve power 20 | Whole nested two-battalion Regiment `116`, coherent around `(-3,7)`; members `1013,1014` at `(-3,7)`, `(-4,7)`. A three-battalion group would exceed this owner's target. |
| Previously unallocated battalions `1027,1028` | Rear support under Corps `20050`, at assigned positions `(-3,4)`, `(-3,5)`; not counted as selected reserves. |

Visually inspected [the single native capture](../target/coherent-reserve-deployment/01-reserve-1920.png): the Reserve-filtered OOB highlights the independent Regiment's selected member, and the existing inspector shows its reserve group, owner and arrival. The OOB, inspector and command toolbar remain separate. This visual check was at 1920x1080 only; both-side allocation and protection evidence comes from headless command-driven tests. `git diff --check` also passed (only existing CRLF-normalization notices).

For an ordinary interactive reproduction, use the standard synthetic scenario, create a Corps from `110,130,112` (Side B: `210,230,212`), then draw a reachable defensive line. Default target is 20 percent of actual eligible defence power. Run the simulation; inspect the independent Regiment's reserve group/owner and rear arrival, and the other surplus battalions' separate rear-support role. The exact headless fixture authors the seven-cell boundary at Side A `q=0, r=-3..3`, or its Side B orientation at `q=1`; its helpers are in `formation_reserve_tests.rs`. Neither tests nor native setup designate a reserve with `SetReserveFormation` or inject a staging destination.

Limit: this extends the defensive allocation path used by normal defensive-frontline commands. Explicit offensive, fallback and all-forward policies retain their existing execution authority. It is not a new general-purpose AI or command hierarchy. A true route obstruction, unavailable group or protected holder can still delay deployment, with factual duty/hold state.
