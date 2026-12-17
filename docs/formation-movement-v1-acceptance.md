# Project Echelon · Formation Movement V1 acceptance

Branch `Formation-Movement-V1` started from verified local and remote main
`6d48c4b4bc38c9cf673cb28c08eae1420fa5c48a`. Development branch only.
See the [player walkthrough](formation-movement-v1.md) and the
[paired routing, memory and replay report](formation-movement-v1-verification.md).

## Gameplay evidence

The installed Northern Italy V3 package had canonical content hash
`66b8c2e34020a8f806e2135bbdd0a781c66697f45afc42235e1343fe0a564f33`.
The existing map warning on 66 unresolved river sides remains. The mandatory
Po topology check passed. The run used the installed files without regeneration.

| Native evidence | What to look for |
|---|---|
| [Single click](images/formation-movement-v1/01-physical-hq-single-click.png) · [Double click](images/formation-movement-v1/02-division-double-click.png) | One physical HQ, then its represented command. The queue stayed empty and simulation equality held. |
| [1920 × 1080](images/formation-movement-v1/03-wide-march-review.png) · [1280 × 720](images/formation-movement-v1/04-compact-march-review.png) | The same review survived resizing from 100% to 125% UI scale. Facing, confirmation, dismissal and member paging stay in the panel. |
| [Paused admission](images/formation-movement-v1/05-admitted-paused.png) · [Arrival](images/formation-movement-v1/06-arrived-holding.png) · [Cancellation](images/formation-movement-v1/07-cancelled-hold.png) | The physical HQ started at (−5, −1) and reached (−7, −2). Every admitted unit occupied its own destination. Cancelling the completed hold left positions intact. |
| [Review browser](images/formation-movement-v1/reviews.png) · [Intact](images/formation-movement-v1/march.png) · [Terrain](images/formation-movement-v1/march-terrain.png) | Ordinary Free Play openings. The slowest planned route rose from 139 to 215 ticks on the mountain approach. |
| [Congestion](images/formation-movement-v1/march-full.png) · [Protected](images/formation-movement-v1/march-duty.png) | A stack of four rejects the HQ anchor. A-01 keeps its manual queue while the other members can march. |
| [Split](images/formation-movement-v1/march-split.png) · [Partial assembly](images/formation-movement-v1/march-partial.png) | At tick 90 four are in place and six are moving. In the separate partial case eight Battalions and their HQ arrived and the excluded Battalion has no lease. |
| [Manual override](images/formation-movement-v1/march-override.png) · [Transfer](images/formation-movement-v1/march-transfer.png) | A later direct order releases only its member. The transfer setup verifies refusal, explicit cancellation, Corps transfer and a fresh proposal. |
| [Reload](images/formation-movement-v1/march-load.png) · [Two commands](images/formation-movement-v1/march-two.png) | A live parent survives encoding and restoration. Two independent parents each own their actual members and can finish. |
| [0.93×](images/formation-movement-v1/strength-weak.png) · [Advantage](images/formation-movement-v1/strength-advantage.png) · [Reserve](images/formation-movement-v1/strength-reserve.png) | Army and Corps green/red comparison bars in OOB and on the shelf. Held reserves have a text status. Operations retains the exact estimate, age and explanation. |

The pointer probe uses Bevy cursor, focus and input events with real native windows.
It exercises the production hit tests, selection, command queue, clock and renderer.
The probe can supply a framework focus event if a background window lacks it.
The review images use the ordinary new-game path. The screenshots are lossless
PNG encodings of the native RGB captures. These were automated tests. No physical
mouse session or human visual playtest is claimed.

## New Army and Corps positions

[See the starting deployment](images/formation-movement-v1/march-hq.png) and
[compare the settled positions](images/formation-movement-v1/hq-arrived.png).
Both sides were tested from fresh country-owned Free Play states with either
`CreateCorps` or `FormArmy` and a newly drawn defensive front. The test
observed an automatic HQ movement order, checked adjacent steps and occupancy
through tick 384, confirmed arrival at the chosen legal destination and
checked 24 more ticks without drift.

| Country | Physical command | Starting hex | Arrival hex | Distance to front |
|---|---|---|---|---|
| A | Newly created Army | (−7, −3) | (−6, 14) | 21 → 6 |
| A | Corps, independent and Army child | (−7, −3) | (−4, 14) | 21 → 4 |
| A | Division 110 | (−5, −1) | (−2, 12) | 17 → 2 |
| B | Newly created Army | (5, 1) | (7, −17) | 16 → 6 |
| B | Corps, independent and Army child | (5, 1) | (5, −15) | 16 → 4 |
| B | Division 210 | (5, 1) | (3, −15) | 18 → 2 |

The existing HQ solver already moves these units. Its rear bands and manual
order precedence were kept intact. The new wide HQ review explicitly opens
Tactical view so the counters remain visible.

## Performance and continuity

At 200 Divisions, visited route nodes per planning phase dropped from
728,300 to 81,700. Median preview time dropped from 6.770 ms to 0.840 ms
and admission from 7.388 ms to 0.827 ms. Peak worker memory rose from
57.01 to 58.20 MiB. The slowest arrival moved from tick 208 to 214.
The active queue drained from 2,000 to zero with no in-tick route searches.
The paired report covers 1, 10, 50, 100 and 200 Divisions and the baseline,
cache, backlog and percentile methodology. Separate campaign replay processes
matched after a live save. The historical V3 suite matched all 1,803 digests.

The fixture uses physically separate lanes. The results do not predict
throughput for 2,000 units sharing a single choke point. Inbound capacity
still scans active movement orders once per proposal, including a fresh
admission pass. An explicit burst of 200 Divisions examined 199,000 incoming
orders per phase. This cost, the bounded search caps and occasional longer
individual routes are the main limitations. The defaults preserve normal
travel timing. No rail model or new macro routing graph was added.

### Native frame comparison

Two 240-frame samples per workload used the built-in room benchmark at
1920 × 1080. Each run warmed up for five seconds, then sampled 60 frames
paused, 60 panning, 60 changing OOB filters and 60 running at speed 4. Both
Windows x86-64 builds had debug assertions enabled. The before/after
comparison used the same `weak` opening in alternating order. The extra
`march-two` case starts with two accepted Division commands. It has no
pre-feature counterpart. No Cargo builds or other verification workers ran
during these captures.

All values are milliseconds, pooled over both runs in median / p95 / p99 /
maximum order using nearest rank. Intervals are successive Bevy frame starts.
Schedule time measures the main-world First through Last schedules. Neither
measurement isolates GPU execution or presentation latency.

| Opening | Frame intervals | Main-world schedule | Speed 4 intervals | Ticks | Peak backlog |
|---|---:|---:|---:|---:|---:|
| Understrength, baseline | 45.65/56.41/65.39/77.13 | 40.75/50.60/56.02/62.88 | 49.53/60.40/68.46/77.13 | 194 | 0 |
| Understrength, candidate | 45.20/56.39/66.30/71.99 | 40.24/50.10/54.14/58.13 | 49.96/60.52/67.45/71.99 | 197 | 0 |
| Two marches, candidate | 45.05/67.09/83.01/125.26 | 39.92/50.86/63.58/115.46 | 52.23/75.96/83.01/86.55 | 210 | 0 |

The matched median differed by less than half a millisecond. The frame interval p99 rose 0.91 ms. Two short debug runs per case cannot establish a change in renderer performance. At speed 4, wall-clock differences also change how many fixed ticks the game requests. The separate simulation benchmarks use comparable fixed workloads.

The cached baseline native binary matched the original local debug executable
byte for byte. Its source revision `613e5bd` and the verified merge base
have the same Git tree `d0db38d448bf0ea19bc37ae7592836b86b49d9b3`.
The baseline and candidate executable SHA-256 values for this machine were
`C4099559B559937A47F593B57BE0B72B7CD6F6F105F8ED85D405581F926ADA3D`
and `5B23877C895188F17A00C342155A5BAEE694DED8447E491E2DE63695F86A718B`.

Run in a fresh shell after the environment setup below. The baseline can
also be rebuilt in the detached main worktree with its own target directory
and `cargo build --offline --locked -p ech_app`. Point `$before` to that
executable if the cached copy is absent.

```powershell
$before="E:/Project-Echelon/target/ai31/probe7.exe"
$env:ECH_STRATEGIC_WIDTH='1920'
$env:ECH_TIMING_AUTOSTART='1'
$env:ECH_ROOM_BENCH='1'
$env:ECH_FREE_PLAY_SIDE='A'
foreach ($run in 'before1-weak','after1-weak','after2-weak','before2-weak','after1-march-two','after2-march-two') {
    $bin=if ($run.StartsWith('before')) { $before } else { "$env:CARGO_TARGET_DIR/debug/ech_app.exe" }
    $dir="$root/frames-$run"
    $env:ECH_SAVE_DIRECTORY="$dir-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
    $env:ECH_TIMING_CAPTURE=$dir
    New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    $env:ECH_FRONTAGE_REVIEW=$run.Substring($run.IndexOf('-')+1)
    & $bin --scenario=free-play --faction=A
    if ($LASTEXITCODE) { throw "$run failed" }
}
```

## Verification results

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` and direct Rust 2024 formatting of 39 included files | Passed |
| Workspace check, all targets | Passed |
| Workspace Clippy, all features and targets with warnings denied | Passed |
| Standard workspace tests, all targets | 1,835 passed, 0 failed, 111 marked ignored |
| Serial opt-in workspace run, with the exclusions below | 77 passed, 0 failed |
| Targeted movement authority including the Milan containment mission | 8 passed |
| Full browser sweep, including all 39 paused reviews and clean Free Play return | Passed |
| Thirty-day V3 supply, UI measurements, macro and overview filters | 1, 5, 32 and 22 passed respectively |
| Release campaign, movement, V3.1 replay and posture suites | 13 passed, including seven opponent tests, two movement tests, two V3.1 process tests and two strength tests |
| Release frontage, scaling, V3 and V3.1 profiles | 5 passed |
| Map tool help, V3 validation and grid contract | All exited 0 |
| Native launch routes | All 17 passed. The final three follow-up launches also passed. |

These are top-level harness counts, excluding nested worker output. The tests
cover both country grants and opposing manual play, Manual/Assisted/Delegated
commander policies, active offensives and containment, temporary assignments
and ad hoc groups, transfers, expiry, protected orders, HQ loss, congestion,
river crossing costs, simultaneous movement, historical saves and continuation
across independent process boundaries.

## Who did what

The lead verified main and the remote, created the development branch,
coordinated the four initial read-only audits and then assigned disjoint
files in detached worktrees. Only the lead integrated and published.
The model catalogue advertised `gpt-6.2-sol` with high reasoning. All four
explicit requests were accepted. Agent status exposed no independent runtime
attestation of effective backend or reasoning effort. No fallback was
reported. No specialist delegated further.

| Role | Contribution |
|---|---|
| A | Formation command and country authority, exclusions, effective membership, ownership, save checks and protected-duty tests |
| B | Shared directed search, bounded local assembly, terrain and inbound capacity scoring, river, stack and partial-route regressions |
| C | Canonical selection integration, movement panel, per-member paging, route mesh, receipts and production pointer probes |
| D | Independent before/after workloads, process memory, legacy digest comparison, disk continuation and review of integrated simulation and UI boundaries |
| Lead | Admission contract, integration, playable reviews, both-country Army/Corps movement proof, balance bars, renderer and test corrections, evidence and branch delivery |

The independent run covered the integrated production simulation. Subsequent
changes after the measured build were presentation, a corrected offensive
test fixture and documentation. The lead reran the complete workspace gates.

## Reproduce the checks

Commands run from the repository root in Windows PowerShell. Rust 1.98.0,
the checked-in lockfile and the local offline cache were used. The project
checkout had an existing external Cargo target override. These runs used
a separate writable target with cached Bevy dependencies. The five historical
Free Play saves and their reference traces were already present locally.
See [the V3.1 checkpoint procedure](operational-ai-v31-verification.md)
for generation on a machine without them. The V1 sample was
`Opponent B 10028.echsave`. No old save was rewritten.

```powershell
$root="E:/Project-Echelon/target/march"
$env:CARGO_TARGET_DIR="E:/Project-Echelon/target/v21/build"
$env:ECH_V3_ASSET_DIR="E:/Project-Echelon/map-generation/output/northern-italy-v3"
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:CARGO_NET_OFFLINE="true"
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem 'target/operational-ai-v2/b-before-saves' -Filter *.echsave | Select-Object -First 1).FullName

$env:ECH_V31_LEGACY_CHECKPOINTS="E:/Project-Echelon/target/ai31/perf/checkpoints"
New-Item -ItemType Directory -Force -Path $env:ECH_TEST_ARTIFACT_DIRECTORY,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null

cargo fmt --all
cargo build --offline --locked -p ech_app
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"include count $($files.Count)"
rustfmt --edition 2024 --check $files
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test --offline --locked -p ech_sim --lib formation_march -- --include-ignored --nocapture --test-threads=1
cargo test -p ech_app -- --ignored --test-threads=1 gameplay_review_pauses_every_opening
cargo test --workspace --all-targets -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_app -- --ignored --test-threads=1 --nocapture measurement measure_save_load_idle
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
cargo test --offline --locked --release -p ech_sim --test operational_ai_v31 --test autonomous_opponent --test strength_reviews --test formation_movement -- --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_ -- --ignored --nocapture --test-threads=1
```

Workers marked ignored are invoked through their parent tests. The historical
checkpoint generator writes reference data and was intentionally excluded.
The large national runs, profile tests and independent V3.1 replays run in
release mode. The scoped authority and browser tests overlap broader suites.
Do not add their pass counts together.

### Native evidence commands

The native renderer launched with the installed Bevy backend. Each route
used an isolated preferences and saves directory. The following reproduces
the capture set after the build above. Launch from a shell with other probe
and AI startup variables unset.

```powershell
$exe="$env:CARGO_TARGET_DIR/debug/ech_app.exe"
$env:ECH_STRATEGIC_WIDTH='1920'
$env:ECH_FREE_PLAY_SIDE='A'
foreach ($case in 'march-load','march-hq','march','march-full','march-duty','march-split','march-partial','march-override','march-terrain','march-transfer','march-two','pointer','strength-weak','strength-reserve','strength-advantage','browser','legacy') {
    $dir="$root/final-$case"
    $env:ECH_SAVE_DIRECTORY="$dir-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
    New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    foreach ($variable in 'ECH_FORMATION_MARCH_CAPTURE','ECH_REVIEW_BROWSER_CAPTURE','ECH_FRONTAGE_REVIEW','ECH_MARCH_REVIEW_CAPTURE','ECH_RELOCATION_CAPTURE','ECH_REINFORCEMENT_CAPTURE','ECH_OPERATIONAL_V3_ROUTE','ECH_OPERATIONAL_V3_REQUIRE_SUCCESS','ECH_REINFORCEMENT_SCALE','ECH_REINFORCEMENT_COUNTRY') {
        [Environment]::SetEnvironmentVariable($variable,$null,'Process')
    }
    $arguments=@('--scenario=free-play','--faction=A')
    if ($case -eq 'pointer') { $env:ECH_FORMATION_MARCH_CAPTURE=$dir }
    elseif ($case -eq 'browser') { $env:ECH_REVIEW_BROWSER_CAPTURE=$dir
        $arguments=@() }
    elseif ($case -eq 'legacy') { $env:ECH_RELOCATION_CAPTURE=$dir }
    elseif ($case -like 'strength-*') {
        $env:ECH_REINFORCEMENT_CAPTURE=$dir
        $env:ECH_REINFORCEMENT_SCALE='1'
        $env:ECH_FRONTAGE_REVIEW=$case.Split('-')[1]
        $env:ECH_REINFORCEMENT_COUNTRY='A'
        $env:ECH_OPERATIONAL_V3_ROUTE='strength'
        $env:ECH_OPERATIONAL_V3_REQUIRE_SUCCESS='1'
    } else {
        $env:ECH_FRONTAGE_REVIEW=$case
        $env:ECH_MARCH_REVIEW_CAPTURE=$dir
    }
    & $exe @arguments
    if ($LASTEXITCODE) { throw "$case failed" }
}
```

The evidence run used copies of `ech_app.exe` to avoid locking the build
output. The first complete set used `target/march/final.exe`. The final
Tactical HQ view and its arrival probe were then added. The HQ, pointer
and reload evidence was recaptured with `target/march/follow.exe` under
`follow-*`. The legacy probe also exercised a Brigade arrival, in-transit
cancellation and a retained manual override.

### Corrections during verification

Initial integration caught a missing restore initializer for the disposable
membership stamp, a routing-test index type and a redundant benchmark clone.
The offensive test needed a valid two-cell objective. The OOB pool test now
counts the three fixed bar segments per visible row separately and preserves
the old bound on the remaining widgets. The native browser check scrolls to
Milan after the new entries. Native window scaling and background focus were
handled in the probe. A debug Windows stack overflow on the reload opening
required a scoped restore worker with an 8 MiB stack. It joins before session
publication. All affected paths were rerun, including the previously failing
native launches.

## Changed files

All 72 paths relative to the verified starting revision.

```text
README.md
crates/ech_app/src/clock.rs
crates/ech_app/src/clock/receipts.rs
crates/ech_app/src/command_cards.rs
crates/ech_app/src/command_cards/model.rs
crates/ech_app/src/counter_ui_probe.rs
crates/ech_app/src/oob_panel.rs
crates/ech_app/src/oob_panel/tests.rs
crates/ech_app/src/relocation.rs
crates/ech_app/src/relocation/march.rs
crates/ech_app/src/relocation_probe.rs
crates/ech_app/src/relocation_probe/march.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue/reviews.rs
crates/ech_app/src/session.rs
crates/ech_app/src/simulation.rs
crates/ech_app/src/strength.rs
crates/ech_app/src/toolbar.rs
crates/ech_sim/examples/formation_movement_benchmark.rs
crates/ech_sim/examples/support/formation_movement_exact_routing.rs
crates/ech_sim/examples/support/formation_movement_routing.rs
crates/ech_sim/src/command_authority.rs
crates/ech_sim/src/free_play.rs
crates/ech_sim/src/free_play/march_review.rs
crates/ech_sim/src/movement.rs
crates/ech_sim/src/movement/formation_routing.rs
crates/ech_sim/src/movement/formation_routing/tests.rs
crates/ech_sim/src/orders.rs
crates/ech_sim/src/playable_encounter.rs
crates/ech_sim/src/relocation.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/battle_groups.rs
crates/ech_sim/src/state/frontline_objective.rs
crates/ech_sim/src/state/intelligence/observation/events.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/state/relocation.rs
crates/ech_sim/src/state/relocation/deployment.rs
crates/ech_sim/src/state/relocation/deployment/tests.rs
crates/ech_sim/src/state/relocation/march.rs
crates/ech_sim/src/state/relocation/tests.rs
crates/ech_sim/src/state/relocation/tests/march_tests.rs
crates/ech_sim/src/state/unit_duty.rs
crates/ech_sim/tests/formation_movement.rs
docs/architecture.md
docs/formation-movement-v1-acceptance.md
docs/formation-movement-v1-verification.md
docs/formation-movement-v1.md
docs/images/formation-movement-v1/01-physical-hq-single-click.png
docs/images/formation-movement-v1/02-division-double-click.png
docs/images/formation-movement-v1/03-wide-march-review.png
docs/images/formation-movement-v1/04-compact-march-review.png
docs/images/formation-movement-v1/05-admitted-paused.png
docs/images/formation-movement-v1/06-arrived-holding.png
docs/images/formation-movement-v1/07-cancelled-hold.png
docs/images/formation-movement-v1/hq-arrived.png
docs/images/formation-movement-v1/march-duty.png
docs/images/formation-movement-v1/march-full.png
docs/images/formation-movement-v1/march-hq.png
docs/images/formation-movement-v1/march-load.png
docs/images/formation-movement-v1/march-override.png
docs/images/formation-movement-v1/march-partial.png
docs/images/formation-movement-v1/march-split.png
docs/images/formation-movement-v1/march-terrain.png
docs/images/formation-movement-v1/march-transfer.png
docs/images/formation-movement-v1/march-two.png
docs/images/formation-movement-v1/march.png
docs/images/formation-movement-v1/reviews.png
docs/images/formation-movement-v1/strength-advantage.png
docs/images/formation-movement-v1/strength-reserve.png
docs/images/formation-movement-v1/strength-weak.png
docs/save-load-v1.md
tools/formation_movement_profile.ps1
```
