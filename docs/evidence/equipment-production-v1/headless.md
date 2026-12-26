# Project Echelon · Equipment and Production V1 headless verification

[Worker records, memory, digests and executable hashes](headless.json) · [Independent reducer](../../../tools/equipment_measurements.py) · [Fresh-process test](../../../crates/ech_sim/tests/equipment_replay.rs)

## Active simulation

Every worker delivered 280 fixed ticks. A separate process per case and size first ran an untimed reference with physical movement or combat-index checks. The same 64 mixed design revisions were published after this run and before each measured run. Full final simulation equality, specialist duties, reserve fire policy, ammunition, work and independent sums over physical inventories were checked outside the tick timer. A separate system-allocator counting worker reproduced the digests and outcomes in all 16 pairs.

Active samples cover 209 movement ticks with outstanding orders, 128 combat ticks with open battles, or the 70 scheduled hourly reviews for stationary cases. Review p99 is its maximum at that sample size. Columns take the larger latency statistic and slower active rate across two serial runs. Medians interpolate the two centre samples and tails use nearest rank. The raw file also includes all-tick, command admission and delivery-only distributions. Peak is Windows whole-worker working set, including map, copies and reference. Calls and requested MiB cover allocations and reallocations inside all 280 ticks, excluding admission and validation. Visits count deficit entries checked by allocation.

| Case | Units | p50 / p95 / p99 / max (ms) | Active ticks/s | Peak MiB | Calls / MiB | Visits |
|---|---:|---:|---:|---:|---:|---:|
| Mixed | 1,000 | 0.2817 / 1.2004 / 1.6375 / 3.7059 | 2,484.6 | 24.4 | 26,685 / 6.33 | 0 |
| Mixed | 5,000 | 1.7498 / 6.8274 / 7.9072 / 14.0622 | 417.9 | 88.0 | 107,089 / 36.44 | 0 |
| Mixed | 10,000 | 5.2213 / 19.7475 / 25.8122 / 29.3596 | 143.3 | 167.2 | 203,899 / 72.34 | 0 |
| Mixed | 20,000 | 13.9374 / 43.0082 / 53.3459 / 105.2957 | 59.8 | 323.0 | 399,164 / 144.96 | 0 |
| Combat | 1,000 | 0.0191 / 0.9965 / 1.0903 / 1.2739 | 4,079.7 | 12.7 | 23,560 / 2.63 | 13,537 |
| Combat | 5,000 | 0.1421 / 6.3433 / 7.2673 / 8.1063 | 660.4 | 34.1 | 107,532 / 12.55 | 67,687 |
| Combat | 10,000 | 0.3075 / 15.7162 / 16.8029 / 18.2636 | 275.9 | 59.9 | 212,054 / 24.98 | 135,375 |
| Combat | 20,000 | 0.9094 / 31.5621 / 36.8127 / 54.6141 | 122.8 | 109.4 | 420,871 / 49.84 | 270,750 |
| Shortage | 1,000 | 0.3733 / 0.4118 / 0.5695 / 0.5695 | 3,037.9 | 12.6 | 5,835 / 4.88 | 48,000 |
| Shortage | 5,000 | 1.8370 / 2.2082 / 2.9442 / 2.9442 | 600.7 | 34.9 | 15,262 / 32.84 | 240,000 |
| Shortage | 10,000 | 4.3096 / 6.3279 / 8.3315 / 8.3315 | 234.3 | 62.0 | 26,063 / 65.63 | 480,000 |
| Shortage | 20,000 | 9.8877 / 11.7278 / 12.9407 / 12.9407 | 116.7 | 114.8 | 47,104 / 131.16 | 960,000 |
| Burst | 1,000 | 0.1716 / 0.1936 / 1.1063 / 1.1063 | 5,349.4 | 12.6 | 5,081 / 4.68 | 1,000 |
| Burst | 5,000 | 0.9986 / 1.0784 / 6.8979 / 6.8979 | 918.8 | 34.9 | 14,236 / 31.52 | 5,000 |
| Burst | 10,000 | 2.1971 / 4.5281 / 21.5455 / 21.5455 | 376.1 | 62.0 | 24,947 / 63.03 | 10,000 |
| Burst | 20,000 | 4.8184 / 6.4559 / 38.5566 / 38.5566 | 182.5 | 114.7 | 45,898 / 125.98 | 20,000 |

The 20,000-unit mixed run fell below the speed-five request of 96 ticks/s. It admitted 23,000 searches visiting 5,371,630 nodes, then executed without another route search. All 10,000 ordinary marchers and 10,000 transport passengers arrived. The burst p99 includes the first and only funded issue of 20,000 items. No frame rate can be inferred from an uncapped simulation worker. See the separate native results for rendered FPS and game-speed delivery.

## Inputs and results

Each side owned four military factories. Country commands allocated one to supply, two to infantry equipment and one to light artillery. Normal endowments gave each 96 steel plus 96 per completed day. Both spent 280, finished with eight and produced 186 items each. Supply retained its four-tick cadence, finite national balances and two actual sources. The 20,000-unit runs still incurred 1.4 million scheduled local supply visits each. No personnel replenishment or national AI ran in these scale workers.

* Movement and combat use isolated lanes and ample opening rations. Only the first country pair has supply sources. Combat alternated the attacker, preserving a second artillery Battalion on hold per Division. At 20,000 units 1,000 battles completed, 11,013 artillery pulses spent 33,026 rounds and 30,747 anti-tank and 30,747 engineer duties occurred. Losses left 305,723 missing items. No replacements reached those combatants. Connected delivery is measured separately.
* Stationary rosters use contiguous three-by-nine lanes in range of two supply fields. Every physical unit starts short of its first authorised family. Burst seeds one missing and one matching stock item per unit. All items reach their owners in one pulse. Shortage seeds up to 12 missing per unit, no stock and only nine opening steel per country. Both spend 193 steel each. All 212 finished items reach recipients in 48 pulses. The 20,000-unit scenario still needs 217,788 items. A funded pulse there inspected all current deficits including unfunded families, an opportunity for narrower indexing.

## Bottleneck controls

The integrated Formation Designer checkout was `90995aa`. Both original 20,000-unit controls used the template and specialist fixtures. Restricting repeated territory checks to the exact edge and control revision retained the same physical outcomes, work and authority digests. The next stack is always checked live. The slower mass-transport trial improved from 37.0 to 38.3 active ticks/s while the slower mixed trial changed from 75.3 to 72.4. Compiler traffic overlapped part of this comparison. The isolated movement result is mixed.

The next pair used the same mixed lanes and finite supply as the equipment run with industry disabled. A temporary worker installed the same sources, capacities and country records through `install_countries` and recorded `supply_work_diagnostics().elapsed_nanoseconds`. Its comparison used the movement-only library and the integrated library with supply changes. Both produced digest `f3c4cf3a770788f7bf09307093c5140025b7496e30f876d85c3dbce1029a0d5f`.

| Supply control | p50 / p95 / p99 / max (ms) | Active ticks/s | Supply phase over 280 ticks | Summary leaves |
|---|---:|---:|---:|---:|
| Before | 25.4101 / 61.4798 / 71.5319 / 79.2738 | 38.3 | 1.52 s | 1,564,696 |
| After | 11.2792 / 37.1977 / 45.5792 / 59.3542 | 69.4 | 0.22 s | 432,580 |

A consecutive sequence of benign moves preserves the blocker set. An insertion, removal, hostile obstruction, cold restore, combat or control change still requires a full check. Pending reads remain pending until the supply phase. The live mixed run checked occupied cells once at opening. A ration cycle now compares exact consumed modifiers only when consumption might have crossed the full-effect threshold. It keeps reserve notifications and visible unit changes. Supply alone cannot change the physical command leaf. Separate changes on the same tick still reach reduction. Unit tests compare cold rebuilds, allied isolation, hostile obstruction and 50 pulses against full summaries.

## Replay and test results

The 1,000-unit prior movement save continued through arrival with final digest `de5e470fb15af00b1ef6bd2d332c21909a817f7e4946b56deffba9df96e6496d`. Three V3 600-tick traces matched the Formation Designer archive byte for byte. V18/V19 checks and the original nonadjacent fire, active Halt and template continuation passed. The new test serializes to stdin and launches a separate copy of the test executable with the installed V3 environment. It requires exact re-encoding and compares all 105 canonical states. The child also polls inspector data.

* The previous client’s 98,529-byte V20 Formation library file remained outside equipment authority. Its final digest was `eee83e5ab6c7b34dfd241fc9e227db5503bf833855167f6c4bca977fadd2222b`.
* The live V21 state was saved at tick 13 with fractional item progress, a partial factory shift, a shortage and the first opponent review. Both runs applied a priority, switched models, encountered a steel shortage and crossed the next daily replenishment. AI spent steel under its own grant. The 154,120-byte checkpoint reached digest `f7b78f11f740609dcde4c6817a6a034c1f84e4f0ae777761850c438b36c39816`.
* Arrival with a retained manual transport hold allowed seven missing items to be issued. Three non-operational items remained damaged. The initial implementation blocked even completed transport. This was corrected before the replay run.

Windows x86-64, Rust 1.98.0, detached worker `target/ep1/d`. Benchmarks used the lead's 23:30 UTC simulation snapshot plus the supply and transport patches. Later integration removed redundant allocation work. Headless and rendered matrices had separate slots. The machine was shared with parallel development builds and scheduling was unpinned. Work and digest equality are stronger evidence than small timing differences.

## Reproduction

Use an isolated build directory with a single release library per dependency. The archived counting helper modifies only temporary copies. The reducer's optional `--controls` includes the historical worker pairs when their original files exist.

```powershell
$build='E:/Project-Echelon/target/csv2/dbuild'
$root='E:/Project-Echelon'
$env:ECH_V3_ASSET_DIR="$root/map-generation/output/northern-italy-v3"
$env:ECH_ARTILLERY_V18_SAMPLE="$root/target/csv2/isolated/old-guide-fire-reload-saves/Artillery continuation.echsave"
$env:ECH_SUPPORT_V19_SAMPLE="$root/target/csv2/isolated/native-guide-support-reload-saves/Specialist continuation.echsave"
$env:ECH_DESIGNER_V20_SAMPLE="$root/target/fd1/isolated/native-guide-design-reload-saves/Formation library.echsave"
cargo +1.98.0 test -p ech_sim --lib --target-dir $build -j3 --locked --offline -- state::supply::tests state::offensive_supply_tests state::redeployment::tests --test-threads=2
cargo +1.98.0 test -p ech_sim --lib --target-dir $build -j3 --locked --offline -- state::redeployment::tests contact::tests state::engineering::tests state::artillery::tests designer_halt --test-threads=2
cargo +1.98.0 test -p ech_sim --test combat_support_replay --test formation_designer_replay --target-dir $build -j3 --locked --offline -- --include-ignored --nocapture
cargo +1.98.0 test -p ech_sim --test equipment_replay --target-dir $build -j3 --locked --offline -- --include-ignored --nocapture
cargo +1.98.0 clippy -p ech_sim --example formation_movement_benchmark --test equipment_replay --target-dir $build -j3 --locked --offline -- -D warnings
rustfmt +1.98.0 --edition 2024 --check crates/ech_sim/examples/formation_movement_benchmark.rs crates/ech_sim/examples/support/equipment.rs crates/ech_sim/tests/equipment_replay.rs crates/ech_sim/src/state/supply.rs crates/ech_sim/src/state/redeployment.rs crates/ech_sim/src/supply.rs
cargo +1.98.0 build -p ech_sim --release --example formation_movement_benchmark --example v3_playable_benchmark --target-dir $build -j3 --locked --offline
if ($LASTEXITCODE -ne 0) { throw 'release build' }
Copy-Item -LiteralPath "$build/release/examples/formation_movement_benchmark.exe" -Destination target/economy.exe
Copy-Item -LiteralPath "$build/release/examples/v3_playable_benchmark.exe" -Destination target/replay.exe
Get-Content docs/evidence/combat-support-v2/headless.md | Select-Object -Skip 131 -First 44 | Set-Content -Encoding ascii target/alloc.py
python target/alloc.py $build counted
foreach ($run in 'timed','allocations') {
    $exe = if ($run -eq 'timed') {'./target/economy.exe'} else {'./target/counted/counter.exe'}
    $repeats = if ($run -eq 'timed') {2} else {1}
    foreach ($case in 'mixed','combat','shortage','burst') {
        [DateTime]::UtcNow
        & ./tools/formation_movement_profile.ps1 -Executable $exe -OutputDirectory "./target/$run" -Divisions @(100,500,1000,2000) -Strategic $case -Support -Templates -Equipment -Repeats $repeats -Ticks 280
    }
}
[DateTime]::UtcNow
python tools/equipment_measurements.py target docs/evidence/equipment-production-v1/headless.json
& ./target/economy.exe --player --divisions=100 --repeats=1 "--read-checkpoint=$root/target/fd1/prior.echsave" --output=./target/legacy.json
if ($LASTEXITCODE -ne 0) { throw 'legacy movement failed' }
& ./target/replay.exe "--assets=$env:ECH_V3_ASSET_DIR" --ticks=600 --repeats=2 --output=./target/v3
if ($LASTEXITCODE -ne 0) { throw 'legacy V3 replay failed' }
foreach ($file in Get-ChildItem "$root/target/fd1/candidate-replay" -Filter '*-authority-digests.json') {
    $actual=Get-FileHash (Join-Path ./target/v3 $file.Name)
    if ((Get-FileHash $file.FullName).Hash -ne $actual.Hash) { throw $file.Name }
    $actual
}
[DateTime]::UtcNow
```

The two earlier control loops ran `./tools/formation_movement_profile.ps1 -Executable $exe -OutputDirectory $folder -Divisions @(2000) -Strategic $case -Support -Templates -Repeats 2 -Ticks 280` for mixed and mass at baseline and with the transport change. The supply comparison ran mixed only. The focused 32 movement/contact tests, 36 supply and transport tests, four previous replay tests, two new replay tests, focused Clippy, direct formatting check and release build passed. A separate 21-test cross-check including opt-ins passed 20, including planner wakes, manual latches, finite AI artillery and timed loans. The remaining prior test assumed infantry output left fractional progress after four days. Its corrected light-artillery fixture was supplied separately. A copied older timestamp left the stale test binary in this worker. The integrated workspace run governs the corrected result.
