# Project Echelon Free Play Sustainability and Stabilisation V1

## Playtest

With the [V3 package](northern-italy-v3-package.md) installed, open **Northern Italy — Free Play** as Country A. Start a fresh session. The game opens paused in Manual mode.

1. Hover **Supply**. Check 32,000 national points. Click it and scroll to **Supply & industry**. Military should read **4/4** on the strip. Six civilian factories are idle.
2. Press **Remove 1**. Check **3/4**, 1,800 planned per day and the idle-factory alert. Check that time and stock have stayed still. **Assign 1** restores all four. Switching control to B shows its own allocation.
3. With both sides idle, resume for one day. At midnight on 2 January expect 32,648 national points, 2,400 produced, 1,752 delivered and net +648. Click a Battalion to compare its local stock with the national counter.
4. For a shortage test, restart and remove all four factories before resuming. By 17 January the alert should read **Supply critical**. By 20 January expect **Reserve empty**. Assign one factory, run one more day and inspect Supply. The reserve can still read zero with 600 produced and 600 delivered.
5. Save with one factory assigned, advance time, then reload. Check the date, allocation, stock and recent totals against the saved values. **Assign 1** three more times to restore normal output.
6. For an operating test use the [Army and reinforcement checklist](live-command-handoff-v1.md#manual-checklist). Compare depot access, local supply, personnel losses and replacements during movement and contact. Check orders before approving an Assisted recommendation. Explicitly enable any Delegated permissions you want to try.

## Rules

Four military factories per country make 600 abstract supply points each per game day. These are provisional game values. See [opening demand](northern-italy-free-play.md#supply-endurance-in-game-time) for activity assumptions and the effect of extra HQs. Production remains independent of commander policy. There is no automatic allocation or opposing-country AI.

The host binds the country separately from the command. `SetSupplyFactories` sets an absolute count between zero and capacity. Unavailable industry, missing authority and over-allocation cannot spend or create points. Civilian capacity has no output. No physical factories, additional spending ledger or industrial entity updates are involved.

On each authoritative 15-minute tick, add assigned factories times the configured daily rate to the country's numerator. Divide by 96 and retain the remainder, including through zero allocation. Credit whole points immediately before local supply processing. No simulation tick means no credit. Every fourth tick the existing distribution cycle consumes local stocks and funds only accepted refills. Production never bypasses depot ownership, range, control, contest, throughput, weighting, refill limits or unit capacity. Lifetime credits stop at the remaining representable funding limit so the opening balance plus credits always fits a u64.

For any interval, closing national stock equals opening stock plus actual output minus actual deliveries. There are no other national supply sinks in V1. Local stock separately equals its opening balance plus refills minus actual consumption for a fixed roster. Sampled demand can exceed consumption if a unit runs dry. An empty national reserve does not establish isolation. A disabled depot, limited throughput or a lost connection can leave units short with abundant national stock.

The report retains 96 tick slots and rolling totals per country. Each tick replaces one slot. The panel reports elapsed observations until a full day is available. Endurance divides stock by positive trailing daily net draw only after a full day at the current allocation with deliveries in all 24 hourly cycles. It is conditional on that draw continuing. No estimate is shown on interrupted delivery, net growth or a change in allocation. Empty stock takes alert priority over a decline to three days or less, then unused military capacity. The tooltip retains the unused count. One condition-driven slot per controlled country clears or changes in place.

The versioned rate lives in `ech_sim::FREE_PLAY_SUPPLY_RATE`. The [v10 envelope](save-load-v1.md#national-production-extension) preserves the rule and progress without changing the immutable opening setup. Future output types could share the capacity check and own their own retained progress and destination account. Future logistics can expand source or route constraints downstream. A future country policy can read `GameState::production_report` and use the same country command boundary.

## Sustained runs

The baseline was clean main at `a006c7da55c6a06fec4a7a930944a9953a38d2b5`, also the live main and Operational-Command-Intelligence tips at start. The external V3 package was shared for simulation and copied unchanged for the archived application. No maps or catalogue entries changed.

Both connected idle countries held 34 Battalions and five physical HQs. After 2,880 ticks each had produced 72,000 points, delivered 52,560 and retained 51,440. All 78 units stayed in place at capacity. The asserted hourly policy gives 1,752 idle, 3,504 moving, 4,104 mixed and 6,768 engaged points per day for the specified rosters. The last three are rate calculations, not claims that a whole army fought continuously. Balance values were unchanged.

The integrated fixture creates a 25-Battalion Army and two Corps, delegates a line, executes an offensive, attaches the third Division and separately admits its nine Battalions. It designates and commits the Division as reserve. Withdrawal while still designated is rejected. Explicit release permits withdrawal. A nearby repositioning delays the transfer to the other Corps. The test saves this pending request with one Assisted and one authorised Delegated Corps. Repeated explicit Country B group advances at ticks 1, 385 and every 384 ticks thereafter sustain contact. The transfer expires safely under this workload. It never silently grants control. Separate tests exercise successful transfer, cancellation, approved, dismissed and stale commander decisions, manual precedence and offensive history.

| Country A | Day 1 | Day 4 | Day 15 | Day 30 |
| --- | ---: | ---: | ---: | ---: |
| National balance | 31,643 | 33,708 | 46,942 | 82,942 |
| Cumulative deliveries | 2,757 | 7,892 | 21,058 | 21,058 |
| Sampled cumulative demand | 3,098 | 11,565 | 31,966 | 56,518 |
| Local consumption | 3,095 | 8,594 | 25,338 | 25,338 |
| Recorded personnel losses | 441 | 5,166 | 10,881 | 11,619 |
| Combat ticks across the map | 70 | 358 | 1,414 | 2,854 |

The first day drew 357 points more than production. By day 15 A's depot at (-5, 1) reported SourceDisabled and all 4,280 opening local points plus the 21,058 delivered had been consumed. The later stock increase reflects a distribution failure. All trained pools were empty by day 15 and raw manpower remained 4,000 with conversion off. Movement across both sides totalled 715 observed changes of unit position. The run recorded 13 distinct actionable Assisted recommendations, one Delegated submission, a peak of one support request and two queued reviews. At tick 2,880 there were 558 evaluations, 1,788 candidates, zero backlog and two controllers. Both simulations produced equal tick outcomes with full state equality at each checkpoint. Repeated loads validated identities, accounting, commanders and combat indexes.

The original Army orders alone did not force contact in a trial, so the test issues player orders for B. No statistics or combat outcomes were set. Separate live handoff, frontage and intelligence suites cover restrictions outside this route. Unsupported multi-component Army delegation stays unsupported. The intelligence demo's nine Battalions for ten positions and three for eight are real shortfalls. The renderer still reports 66 unresolved candidate river sides. No planner, river or combat rules were changed.

## Measurements

Two release runs per revision used the same integration fixture on Windows, with the pre-change test adapter reading cumulative deliveries instead of the new report. Timings exclude the first 96 ticks, setup, readouts, commands, save/load and the comparison simulation. Each sample covers 2,784 tick advances. The baseline and current games can diverge when a country's supply runs out.

| Measurement | Archived main | Production |
| --- | ---: | ---: |
| Median tick, microseconds | 13.2 / 13.9 | 12.9 / 13.0 |
| p95 tick, microseconds | 152.9 / 153.3 | 152.5 / 151.4 |
| Pending save, bytes | 121,147 | 124,333 |
| Day 30 save, bytes | 188,324 | 190,663 |
| Day 30 decode and restore, first run | 1.516 ms | 1.524 ms |
| Native frame median / p95 | 40.26 / 47.72 ms | 40.58 / 47.01 ms |

Production saves at ticks 96, 384 and 1,440 measured 184,238, 184,261 and 189,566 bytes. Serialized authority is a retained-state proxy and excludes caches, allocator overhead and GPU memory. Each production history has constant capacity. Native frame observations used one 240-frame debug Command Room route per build at 1920×1080 after a five-second warm-up, including pan, OOB filtering and speed four. The fixed-step driver advanced 81 and 82 ticks respectively. These measurements describe this small roster and one machine. They do not establish world-scale performance.

The existing intelligence_baseline example provided an additional comparison. In the first three samples the median of the Army tick medians rose from 41.4 to 44.0 microseconds. Alternating archived and current binaries gave nine samples per revision. The same statistic was then 43.1 versus 41.7 microseconds, with p95 at 1,453.8 versus 1,398.9 microseconds. Both builds reconsidered 131 plans and read 9,214 summary units during the 384-tick attack. Settled idle median was 0.4 microseconds for both, with p95 at 17.8 versus 18.4 microseconds and 6,528 summary units. These observations show small run-to-run variation and no consistent attack slowdown.

## Verification results

The Windows workspace checks passed with 1,742 standard tests and 64 opt-in tests. The macro and overview filters passed 32 and 22 tests respectively, already included in the workspace totals. Direct rustfmt covered 37 included files. The historical tests exercised the v7 digest, a completed v8 handoff and a v9 Assisted session. The v10 tests restored fractional progress, an inactive allocation, a pending handoff and active commander state. With both countries' factories removed, the supply recommendation returned at tick 1,844 with 29.2% local stock still held. No factory action grants commander permissions.

Native runs used both 1280 by 720 and 1920 by 1080. They removed four factories, observed a critical and then exhausted reserve, reassigned one and verified that the next 600 points were delivered. Separate native Army and intelligence runs exercised reinforcement, save and reload, permission blockers and commitment of the Brigade. The Army screen reported 22 advancing, one stalled or failed, one reserve cohort member and no captured objectives at the early capture. The Assisted Corps report showed 96% supply held and 49 personnel short.

## Reproduction and limitations

Use a fresh PowerShell window at the repository root. Native checks require Windows, a display and the installed Northern Italy V3 package. Use a new directory if preserving earlier captures.

```powershell
$env:CARGO_TARGET_DIR = "$PWD/target/sustain-v1"
$env:ECH_V3_ASSET_DIR = "$PWD/map-generation/output/northern-italy-v3"
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:ECH_SAVE_DIRECTORY = "$env:CARGO_TARGET_DIR/saves"
$env:ECH_HUD_PREFS_DIRECTORY = "$env:CARGO_TARGET_DIR/prefs"
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test --workspace --all-targets -- --ignored --nocapture
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
cargo test --release --offline --locked -p ech_sim --test command_reinforcement sustainability -- --ignored --nocapture
cargo run --offline --release --locked -p ech_sim --example intelligence_baseline -- target/sustain-v1/after.json
cargo build --locked --offline -p ech_app
```

The [integration test](../crates/ech_sim/tests/command_reinforcement.rs) reports per-checkpoint flow, source availability, pending requests, load time and work. For historical comparison the archive ran the same orders using a 96-slot difference of cumulative deliveries, with no production term. Historical demand observations used current demand. The new run uses the exact sampled demand. The current workload does not require any archive.

For rendered checks, set the following in that same shell. Each route exits automatically. These are instrumented Bevy events, selection and tick adapters. They do not verify physical mouse input.

```powershell
$env:ECH_PRODUCTION_ROUTE = '1'
foreach ($width in 1280, 1920) {
    $env:ECH_STRATEGIC_WIDTH = "$width"
    $env:ECH_REINFORCEMENT_CAPTURE = "$env:CARGO_TARGET_DIR/production$width"
    $env:ECH_SAVE_DIRECTORY = "$env:CARGO_TARGET_DIR/production$width-saves"
    $env:ECH_HUD_PREFS_DIRECTORY = "$env:CARGO_TARGET_DIR/production$width-prefs"
    & "$env:CARGO_TARGET_DIR/debug/ech_app.exe" --scenario=free-play
}
```

In a fresh shell with only the isolated directory settings, use `ECH_REINFORCEMENT_CAPTURE` alone for the Army route. Add `ECH_COMMANDER_DEMO=1` and `ECH_INTELLIGENCE_ROUTE=1` for the commander route. For frame measurements instead set `ECH_TIMING_CAPTURE` to a fresh output directory and both `ECH_TIMING_AUTOSTART` and `ECH_ROOM_BENCH` to 1. Run the same executable with `--scenario=free-play`.

The extra alert initially consumed another row at double UI scale. The narrower slot preserves the browser and inspector scroll bounds. Tests cover the strip at supported scales. No defect required changing operational authority, AI decisions, movement, penalties or the supply solver. Autonomous production allocation, equipment output, placement, capture, new transport infrastructure and autonomous opposing play are outside this milestone.
