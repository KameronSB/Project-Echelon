# Project Echelon: reserve/HQ deployment and selection-aware inspection

Work is on `codex/reserve-hq-selection`, created from a clean `main` working tree. No commit, reset or merge was performed. Dependency versions and scenario entities are unchanged.

## Reproduced deployment causes

Distance and the old Holding label were not sufficient evidence. The first distant solitary donor was correctly ineligible under existing coverage rules. The regression fixture instead uses two eligible surplus battalions and physically staffed frontage.

The trace follows retained eligibility and owner, destination admission, movement source, arbitration, edge execution and arrival:

* A defensive reserve retained its selection-time position as its anchor. The old rear/within-four-of-anchor check certified a reserve at `(-5, 0)` without ever assigning a destination. Current committed component/sector responsibility now supplies the rear reference.
* The native synthetic Army fixture exposed two additional local reserves, 1026 and 1028, still without destinations at tick 400. Both were eligible, uncommitted and Corps-owned. Every tested rear candidate was rejected by the reused 32-tick emergency-response route horizon; the same friendly paths were reachable in 54-75 ticks. Local reserve staging now has a separate 128-tick horizon, leaving emergency response at 32. The regression observes admitted orders and adjacent movement on every tick, then retained destinations after arrival. Battalion 1027 has no physical frontage slot and is not a selected reserve; its stationary position is not classified as a failed deployment.
* Offensive reserve selection retained Reserve identity but the planner immediately skipped it, without admitting rear movement. Selected reserves now receive bounded friendly rear routes through the existing offensive movement owner. Critical frontage duties, failed-contact latches, commitments, manual orders and recovery retain priority.
* Coherent reserve formations froze the child HQ's old position as their staging anchor. Their 32-tick route budget could not span the standard initial rear distance, and concurrent destinations lacked inbound capacity accounting. Staging now follows the actual owner's resolved responsibility, retains suitable exact per-unit destinations, uses capacity reservations and a bounded 128-tick friendly route budget. Army-owned reserves keep Army ownership and stage through their designated Corps; no Army offensive controller or combat commitment is introduced.
* A hosted formation's frontline scheduled the logical formation, while the HQ worker required an owned physical HQ and skipped it. Pending work now resolves to unique physical hosts. A host's own responsibility takes precedence, otherwise the first stable supported responsibility supplies its command position. The physical host's echelon supplies the distance policy.
* An unsuccessful HQ route had no retained region to wake when an intermediate corridor reopened. Failed searches now retain a bounded retry region. Coherent reserves likewise watch the bounded failed corridor when no destination was admitted. Pending eligible local reserves retain/watch the bounded route-input region too; opening a blocker outside the old endpoint watches retries staging without a global planner wake.
* Automatic HQ repositioning cleared a legal player queue outside its preferred rear band. Legal manual routes remain protected; routes invalidated by hostile control still follow the existing legality rules.

An independent review caught reserve staging pulling a sole established fallback holder away from its completed rear line. Donor safety now protects that duty, and completed fallback responsibility supplies the reserve reference.

The isolated regression comparison under `target/deployment-baseline` restored the original `state.rs` and `state/defensive.rs` paths into a copy containing the regression tests and read-only facts API. It produced five failures and eight passes: remote local reserve, blocked local reserve, hosted HQ, manual HQ and reopened HQ route. This is a targeted old-path comparison, not a pristine historical build. The shared working tree was never reset. Evidence is in `target/deployment-baseline-results.log`.

## Policies and retained facts

Defensive policy version 4 uses rear candidate radius 3, acceptable distance 1-4 micro hexes and a separate 128-tick staging route horizon. Coherent command policy version 2 uses desired distance 2, acceptable distance 1-4, group radius 2, bounded candidate/route work and a 128-tick route horizon. Existing HQ hysteresis bands remain; HQ policy version 2 adds Army/Force desired 6-10 and acceptable 3-15. These are simulation rules, not UI tuning.

`GameState::unit_duty` passively reports role, controller, reserve owner, commitment, manual protection, assigned destination, execution and reason. It distinguishes an actual assigned arrival from no destination. It uses retained targets and indexes, never invokes projection/pathfinding/planning and never infers availability from idleness. Shared HQ support relationships have an OOB index rebuilt only with structure.

## Verification record

The deployment pass ran `cargo test -p ech_sim --lib`: 590 passed before UI implementation. After the final native/corridor regressions, `cargo test -p ech_sim deployment_` passed 16 tests. Tests cover normal movement, stable arrivals, material frontage changes, failed routes and focused retries, manual/ownership protection, shared physical HQs, Army reserve Corps control, fallback holders, passive facts and exact deterministic state equality. All run without presentation or inspectors.

Moving offensive reserves changes their arrival times and support in the sustained exploitation fixture. That regression now checks retained breach provenance, bounded positive depth, safety halts, failed-contact latches, exact cloned-state equality and bounded work instead of requiring the old stationary-reserve combat count. No combat-resolution formula changed.

## Selection, reserve visibility and inspector

Follow Selection is enabled by default. Map, stack and battle-row selection share the existing stable-unit selection boundary. The OOB resolves the selected record through its current effective command ancestry, expands only that path, switches the viewed side when needed and pages to the row. Turning Follow off preserves independent browsing. Search and filters stay intact; Reveal Selected temporarily includes the hidden selection and its ancestors. Ordinary selection never requests camera movement.

The Reserve filter and compact per-battalion role/activity indicators use the same `UnitDuty` facts as the inspector. Manual protection is a separate M indicator; C denotes a retained commitment, not a claim of availability. Formation tooltips report unique battalion totals and reserves directly owned, owned by descendants, or owned higher/elsewhere. HQs are excluded from combat-battalion and reserve totals. Both sides remain inspectable under the existing sandbox observation rules. The existing `CombatVisibilityPolicy` gates the OOB catalog and inspector before duty reads; a policy change clears hidden facts and disables stale navigation actions. Changing the viewed OOB does not submit commands or change simulation authority.

The existing inspector now has OOB-themed Identity, Condition, Role/Task, Command Relationship and Destination/Execution sections, with bounded scrolling. Raw IDs and planner diagnostics are behind Details. The fixed footer uses existing handlers for Centre, Reveal OOB, Formation and Orders. Centre is the only navigation action that changes the camera. A short empty state keeps the existing safe panel/input footprint. Formation, frontline, offensive and combat contexts retain their previous layouts.

The catalog still rebuilds only on structural/effective-membership revisions. Statistic refreshes reuse the tree and retained row pool. Duty facts are read once per unit in each OOB summary batch; rows do not run solvers or scan the entire world. Inspector entities persist through statistic changes, and scrolling resets only when the selected unit/view changes.

## Changed files

| File | Change |
| --- | --- |
| `crates/ech_sim/src/defensive.rs` | Versioned local reserve staging policy. |
| `crates/ech_sim/src/headquarters.rs` | Army/Force rear command-position bands. |
| `crates/ech_sim/src/lib.rs` | Shared duty API exports. |
| `crates/ech_sim/src/offensive_reserves.rs` | Retained offensive reserve staging destinations. |
| `crates/ech_sim/src/oob.rs` | Indexed physical HQ support relationships. |
| `crates/ech_sim/src/operational_command.rs` | Coherent reserve destinations and staging policy. |
| `crates/ech_sim/src/state.rs` | Physical-host scheduling, manual HQ protection, failed-route retry watches and duty module wiring. |
| `crates/ech_sim/src/state/command_v13_tests.rs` | Coherent reserve arrival, owner/controller, capacity and blocked-corridor regressions. |
| `crates/ech_sim/src/state/defensive.rs` | Current-sector local reserve staging, stable goals and protected fallback holders. |
| `crates/ech_sim/src/state/defensive_tests.rs` | Local reserve normal arrival, stability, changed responsibility, route and native scenario regressions. |
| `crates/ech_sim/src/state/fallback_tests.rs` | Completed fallback-holder protection regression. |
| `crates/ech_sim/src/state/headquarters_stabilisation_tests.rs` | Shared-host HQ, manual queue and blocked-route reopening regressions. |
| `crates/ech_sim/src/state/offensive_execution.rs` | Offensive staging lifecycle reconciliation. |
| `crates/ech_sim/src/state/offensive_planner.rs` | Reserved participants stage through existing movement ownership; focused inputs. |
| `crates/ech_sim/src/state/offensive_reserve_tests.rs` | Offensive reserve arrival, stable retained goals, protections and capacity wakeups. |
| `crates/ech_sim/src/state/offensive_reserves.rs` | Friendly rear staging and retained-goal validation. |
| `crates/ech_sim/src/state/offensive_v3_sustained_tests.rs` | Deterministic bounded exploitation expectations with moving reserves. |
| `crates/ech_sim/src/state/reserve_formations.rs` | Owner-based coherent staging, capacity reservations, Army/Corps control and focused retries. |
| `crates/ech_sim/src/state/unit_duty.rs` (new) | Passive facts derived from retained authority and execution. |
| `crates/ech_sim/src/state/unit_duty_tests.rs` (new) | Truthful arrival, owner/controller, HQ exclusion and passive-read tests. |
| `crates/ech_sim/src/unit_duty.rs` (new) | Shared role/execution types and labels. |
| `crates/ech_app/src/battle_probe.rs` | Native deployment fixture, passive UI captures and arrival assertions. |
| `crates/ech_app/src/combat.rs` | Test-only constructor for existing faction visibility policy. |
| `crates/ech_app/src/oob_panel.rs` | Follow/reveal controls, reserve filter and role/activity indicators. |
| `crates/ech_app/src/oob_panel/model.rs` | Effective ancestry, selection paging, shared facts and unique reserve counts. |
| `crates/ech_app/src/oob_panel/tests.rs` | Deep selection, sides, filters, ownership counts and authority regressions. |
| `crates/ech_app/src/operational_ui.rs` | Existing inspector integration and footer navigation. |
| `crates/ech_app/src/operational_ui/unit_inspector.rs` (new) | Structured retained inspector, bounded scrolling, details and UI tests. |
| `docs/reserve-hq-selection-inspector.md` (new) | Evidence, implementation and verification record. |

## Final verification commands

Run in PowerShell from `E:\Project-Echelon` on the final source:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed. |
| `rustfmt --edition 2024 --check $includeFiles` | Passed for all 28 files loaded with `include!`; discovery script below. |
| `cargo check --workspace --all-targets` | Passed; `target/reserve-hq-final-check.log`. |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed; `target/reserve-hq-final-clippy.log`. |
| `cargo test --workspace --all-targets` | 1,032 passed: 395 app, 43 core, 1 mapgen integration and 593 simulation tests; `target/reserve-hq-final-tests.log`. |
| `cargo test -p ech_sim deployment_` | 16 passed; `target/reserve-hq-deployment-final.log`. |
| `cargo test -p ech_sim deployment_native_synthetic_rear_reserves_arrive_beyond_response_horizon` | Passed after separating the staging horizon; `target/reserve-hq-native-regression.log`. |
| `git diff --check` | Passed; only Git line-ending normalization notices. |

Formatting was applied with `cargo fmt --all` and `rustfmt --edition 2024 $includeFiles` before the checks. The include-file list was generated with:

```powershell
$includeFiles = @(rg -l 'include!\(' crates --glob '*.rs' | ForEach-Object {
    $sourceDir = Split-Path $_
    $sourceText = Get-Content -Raw -LiteralPath $_
    [regex]::Matches($sourceText, 'include!\("([^"]+\.rs)"\)') | ForEach-Object {
        Join-Path $sourceDir $_.Groups[1].Value
    }
} | Sort-Object -Unique)
rustfmt --edition 2024 --check $includeFiles
```

Earlier focused checks included `cargo test -p ech_sim --lib` (590 passed at the end of the initial deployment pass), `cargo test -p ech_app --bin ech_app` (393 passed before the two visibility regressions), and the offensive reserve suite (37 passed). The final full workspace run supersedes these intermediate results.

## Native verification and remaining limits

`cargo build -p ech_app` passed. The native fixture runs with:

```powershell
$env:ECH_UNIT_DUTY_PROBE = '1'
cargo run -p ech_app
```

It creates an Army through the existing command, assigns a real synthetic frontline and advances 400 ordinary simulation ticks before opening the inspected views. The existing Army command creates its usual HQs; no new production HQ type or duplicate shared physical entity was introduced. The final trace shows all eight selected Side A reserves and all eight physical Side A HQs at assigned positions, including reserves 1026 and 1028. The app regression requires every such reserve/HQ to arrive, not merely one representative. The simulation regression also checks each physical step and a further 100 ticks of stable destinations.

The native render probe freezes that legitimately reached state to compare UI views without simulation drift. It checks authoritative equality after the captures. Its frame-time CSV describes only this small diagnostic scene; it is not a large-army performance benchmark.

Manual mouse/keyboard automation was unavailable: the Computer Use helper could not connect its native pipe (`os error 2`). Consequently, screenshots verify real native rendering and layout, while selection, navigation and input capture are covered by deterministic ECS/handler tests. No single new test drives a physical map, stack or battle-row click through the complete render pipeline. Those handlers share the existing stable-unit selection boundary and have separate tests.

The policies remain bounded. A genuinely unavailable destination, protected order, recovery state, unresolved responsibility or exhausted route horizon can still leave a unit stationary; the inspector reports its retained facts rather than assuming it is available. Surplus battalions without an assigned frontage slot or an actual reserve designation are not silently given a new role. No general AI, logistics, new combat framework, map import, networking or dependency upgrades were added.

The final native run exited successfully. `target/reserve-hq-native.log` records `frozen probe authoritative equality: true` at tick 400. All six final captures were visually inspected: section wrapping, selected rows, rear-position facts, lower-section scrolling and panel separation are correct. The 1366 default view uses the existing responsive 0.75 UI scale; its 1.25 configured-scale case resolves to 0.9375. Fonts are smaller at the default compact resolution.

| Capture | View |
| --- | --- |
| [01-reserve-1920.png](../target/reserve-hq-inspector/01-reserve-1920.png) | 1920x1080: Reserve filter, selected arrived reserve, identity/condition/role. |
| [02-hq-1920.png](../target/reserve-hq-inspector/02-hq-1920.png) | 1920x1080: physical HQ and supported formation. |
| [03-side-b-1920.png](../target/reserve-hq-inspector/03-side-b-1920.png) | 1920x1080: inspectable Side B selected through Follow. |
| [04-reserve-1366.png](../target/reserve-hq-inspector/04-reserve-1366.png) | 1366x768: actual command ancestry and assigned destination in scrolled inspector. |
| [05-hq-1366-scale125.png](../target/reserve-hq-inspector/05-hq-1366-scale125.png) | 1366x768 with configured 1.25 scale: HQ command/execution details. |
| [06-frontline-1920.png](../target/reserve-hq-inspector/06-frontline-1920.png) | 1920x1080: assigned frontline battalion and distinct reserve/other rows. |

PPMs and `frame-times.csv` are alongside the PNGs under ignored `target/reserve-hq-inspector`. PNG conversion used Pillow without altering the native capture layout:

```powershell
python -c "from PIL import Image; from pathlib import Path; [Image.open(p).save(p.with_suffix('.png')) for p in Path('target/reserve-hq-inspector').glob('*.ppm')]"
```

The branch remains `codex/reserve-hq-selection`; all changes are uncommitted for review.
