# Project Echelon · Formation Designer V1 simulation measurements

[Raw worker records](headless.json) · [Combat Support V2 controls](../combat-support-v2/final-workers.json) · [Replay test](../../../crates/ech_sim/tests/formation_designer_replay.rs)

## What changed

The unmodified V19 worker at 20,000 units visited 5,371,630 nodes across 23,000 mixed movement searches at admission. Once admitted, the routes needed **zero additional searches** over 280 ticks. The active march still took tens of milliseconds at synchronised arrivals. The changes reduce work in the fixed tick while retaining search bounds, pace, contact, entry and recovery rules.

* The command summary now sends changed leaves straight to their existing depth batches. Sorting by depth and stable ID deduplicates them against pending structural changes. A leaf uses the same combat value and readiness functions on its already fetched unit.
* An organisation pulse still reports each recovering unit, updates its revision and checks the active controller's posture. A numerical increase within the same line eligibility and Balanced readiness bands leaves the summary alone. Reserve notifications and simultaneous independent changes still take the full path. A focused test compares every incremental summary and revision with a full reduction after each pulse, including the threshold crossing.
* An ordinary move updates eight contact counters. The private index now uses a standard-library hash table with a fixed builder, exact coordinate and faction keys, and no iteration for decisions. Its contents are reconstructed from occupancy. The existing negative-coordinate, boundary and stacked-contact tests exercise the same operations.

## Matched 20,000-unit controls

The reference came from the archived Combat Support V2 executable at the main tree `c162787`. The supplied native save and older executables remained read-only. The first candidate isolated summary changes. The next added the contact index. Both reproduced the original final digests, arrivals, child reductions, route counts and specialist records. The greater reduction in leaf visits on mass transport follows from more Battalions recovering after reassembly.

| Orders | Version | Leaf visits | p50 / p95 / p99 / max (ms) | Active ticks/s | Tick calls / MiB |
|---|---|---:|---:|---:|---:|
| Mixed | V19, first | 693,568 | 9.4723 / 36.6092 / 44.4901 / 52.5603 | 79.1 | 520,999 / 133.90 |
| Mixed | V19, second | 693,568 | 11.9530 / 40.2303 / 53.7082 / 59.2761 | 63.7 | 520,999 / 133.90 |
| Mixed | Updated movement | 432,580 | 11.7545 / 41.5765 / 54.4960 / 66.1966 | 67.5 | 397,831 / 121.62 |
| Mixed | 64 designs | 432,580 | 8.5731 / 32.6970 / 46.2660 / 50.8864 | 83.8 | 397,831 / 121.62 |
| Mass | V19, first | 1,114,122 | 24.6429 / 53.8302 / 67.2549 / 72.5890 | 37.9 | 647,090 / 147.08 |
| Mass | V19, second | 1,114,122 | 27.2084 / 54.0531 / 67.6919 / 70.6504 | 36.4 | 647,090 / 147.08 |
| Mass | Updated movement | 593,910 | 23.1844 / 51.4315 / 63.7658 / 78.4591 | 41.6 | 447,717 / 127.01 |
| Mass | 64 designs | 593,910 | 26.5259 / 54.7475 / 66.8943 / 68.9742 | 36.8 | 447,717 / 127.01 |

The V19 traffic columns reuse the archived counting runs. Tick requests fell by 23.6% on mixed movement and 30.8% on mass transport. With the updated movement code, both 20,000-unit cases had identical allocation calls and bytes with an empty library and with 64 designs, including at admission. The populated run recorded a lower mixed median than both baseline trials. Its 46.27 ms p99 was between the two control measurements. Synchronised arrivals still cost tens of milliseconds, and 83.8 active ticks/s is below the 96 ticks/s requested by speed 5.

The workload executables ran serially. Other development processes shared the machine, including compiler activity during part of the second baseline and the larger matrix. The raw records retain earlier exploratory trials. During heavy compilation the isolated contact run reached 54.36 ms mixed p99 and 117.63 ms mass p99. The updated movement row above is a repeat with the identical binary after the matrix. Exact work, allocation counts and physical outcomes are more reliable comparisons than these wall times.

## Populated library

Each process starts from an independent synthetic map with ten physical units per Division. Both factions have one HQ, four manoeuvre Battalions, two artillery, one anti-tank, one anti-air and one engineer per Division. The V19 physical reference verifies every movement step or checks combat indexes. Its canonical digest is recorded before any design exists. Timed trials use the **same starting deployment** with 32 mixed Regiment designs per country, each containing all 14 selectable Battalion types and all 12 company kinds, alternating central and distributed shares. The library totals 896 proposed Battalion slots and 768 company slots, irrespective of the physical roster size.

The worker adds identical designs to the physical reference only after it finishes, then compares that state with each timed trial. This checks whether loading the library before commands changes a deployment, orders, work, ammunition or support. The outer V20 digest includes the library and differs from V19 by design. The V19 deployment digest permits an independent comparison to the previous release. All 16 physical reference digests matched the archived V19 records. The updated timed and counting workers matched each other on final authority, outcomes, support and work at every size.

* Mixed orders alternate 12-row ordinary marches and 25-row transport by country pair. Mass uses transport for everyone. The last active movement tick was 209 or 144 respectively. All ordered units arrived and retained their manual holds.
* Combat alternates attackers, keeps a reserve gun on hold and exercises finite artillery, anti-tank and engineer duties. There are no supply deliveries or air missions in this fixture.
* Eight staggered groups borrow 24 specialist Battalions. The tests require automatic restoration to the original command. Membership changes can still rebuild the command graph.

| Orders | Units | Active / delivered | p50 / p95 / p99 / max (ms) | Active ticks/s | Peak MiB | Tick calls / MiB | Admission searches / nodes |
|---|---:|---:|---:|---:|---:|---:|---:|
| Mixed | 1,000 | 209 / 280 | 0.2305 / 1.0067 / 1.3229 / 2.1531 | 2,743.9 | 23.3 | 25,278 / 5.11 | 1,150 / 268,909 |
| Mixed | 5,000 | 209 / 280 | 1.7192 / 6.9027 / 9.8174 / 12.2741 | 413.3 | 84.5 | 105,722 / 30.49 | 5,750 / 1,343,339 |
| Mixed | 10,000 | 209 / 280 | 3.2353 / 15.0009 / 16.7629 / 25.5891 | 201.2 | 161.7 | 202,549 / 60.59 | 11,500 / 2,685,944 |
| Mixed | 20,000 | 209 / 280 | 8.5731 / 32.6970 / 46.2660 / 50.8864 | 83.8 | 313.6 | 397,831 / 121.62 | 23,000 / 5,371,630 |
| Mass | 1,000 | 144 / 280 | 0.6222 / 1.3979 / 2.1715 / 2.2232 | 1,426.9 | 23.2 | 26,834 / 5.30 | 250 / 35,300 |
| Mass | 5,000 | 144 / 280 | 4.4065 / 10.5623 / 12.5880 / 12.7118 | 203.4 | 85.5 | 116,397 / 31.57 | 1,250 / 176,500 |
| Mass | 10,000 | 144 / 280 | 9.9468 / 23.6565 / 28.3046 / 28.6131 | 89.7 | 162.9 | 227,030 / 63.31 | 2,500 / 353,000 |
| Mass | 20,000 | 144 / 280 | 26.5259 / 54.7475 / 66.8943 / 68.9742 | 36.8 | 316.0 | 447,717 / 127.01 | 5,000 / 706,000 |
| Combat | 1,000 | 128 / 280 | 0.0214 / 0.6779 / 0.9567 / 1.1729 | 5,956.0 | 11.6 | 22,517 / 1.61 | 0 / 0 |
| Combat | 5,000 | 128 / 280 | 0.1031 / 3.5763 / 3.9479 / 6.3316 | 1,110.6 | 31.0 | 105,433 / 7.88 | 0 / 0 |
| Combat | 10,000 | 128 / 280 | 0.2136 / 8.1104 / 12.6986 / 12.9861 | 506.5 | 54.1 | 208,629 / 15.76 | 0 / 0 |
| Combat | 20,000 | 128 / 280 | 0.5685 / 18.8220 / 29.1616 / 46.0649 | 211.6 | 99.9 | 414,630 / 31.50 | 0 / 0 |
| Loans | 1,000 | 44 / 280 | 0.0004 / 1.2971 / 1.5929 / 1.5929 | 4,265.5 | 13.7 | 33,632 / 6.73 | 0 / 0 |
| Loans | 5,000 | 44 / 280 | 0.0004 / 6.7574 / 7.6641 / 7.6641 | 823.1 | 40.1 | 164,192 / 33.37 | 0 / 0 |
| Loans | 10,000 | 44 / 280 | 0.0008 / 28.6885 / 30.9275 / 30.9275 | 224.2 | 72.4 | 327,256 / 66.77 | 0 / 0 |
| Loans | 20,000 | 44 / 280 | 0.0006 / 33.7557 / 38.9377 / 38.9377 | 168.7 | 136.4 | 653,328 / 133.50 | 0 / 0 |

Execution consumed zero additional route searches across all 16 cases. At 20,000 units, the combat fixture completed 1,000 battles with 30,750 anti-tank uses, 30,750 engineer duties and 11,000 artillery contributions consuming 33,000 ammunition. The loan fixture completed all eight returns.

Latency columns take the larger value for each statistic across two timed repeats. Tick rate uses the lower active throughput. Each worker delivered 280 fixed ticks. The active sample starts with outstanding orders, a live combat or an unexpired loan. The raw records also give all-tick and admission distributions. Median interpolates the two central samples and tails use nearest rank. A 44-sample loan p99 is its maximum. Windows peak working set covers the whole worker including setup, the validation reference, copies and both trials. Separate counting workers forward the system allocator, recording allocation and reallocation requests and bytes across all 280 tick calls. They exclude setup, admission and final validation. Counting-worker timings are discarded.

These are uncapped simulation rates. Frame time, FPS, player zoom and delivered ticks at a requested game speed require the separate native recordings. The synthetic movement cases have no river crossings or dynamic changes of territorial control.

## Save integrity and independent replay

The previous 100-Division player movement checkpoint resumed from tick 24 for 256 ticks. All 1,000 units arrived. The worker's full untimed outcome and final authority digest `de5e470fb15af00b1ef6bd2d332c21909a817f7e4946b56deffba9df96e6496d` matched the archived record. On the installed V3 map, the uncommanded, Hold and Capture and Hold workloads each ran for 600 ticks and two repetitions. Their authority traces matched all three archived files byte for byte.

The previous native V19 **Specialist continuation** checkpoint was 112,146 bytes, SHA-256 `522936b1224e25eb83099e8601ab8b8ccd0175896d7d1959eda7bb41a821651d`. It re-encoded byte for byte and matched a fresh Northern Italy V3 support opening across all 49 states from tick 164 through 212. The existing V18 file check and the V19 fresh-process test passed as well.

In V20, U1061 first refused assignment under Hold fire, then accepted an explicit nonadjacent battle after a change to Priority. Each side published a mixed Division with five Regiments, two nested under a Brigade, every new-template Battalion type and both kinds of support allocation. A new version with five groups of five heavy artillery Battalions retained the original record. Physical units, personnel accounts, command graph, orders, combat, inventories and clock stayed unchanged through editing.

The parent kept the live state. A second process received only the save through stdin and rebuilt the map and rivers from installed V3 assets. It re-encoded identical bytes and inspected the stored designs at every boundary. Both runs required another artillery pulse and U1081 anti-tank duty. They duplicated each country's original version four ticks after saving. At tick 169 they halted U1001, required a released target and verified its position, disengagement and manual hold through tick 212. All 49 canonical digests matched. The final digest was `a7ddbd31435d87e14dc80342eeadd6fb1518493a19c1ad84e6800eba587d481b`.

## Reproduction

Windows x86-64, Rust 1.98.0, isolated detached checkout `target/fd1/d`. The measured candidate combined `e04ef99` and `8b58306` with the lead's simulation snapshot at 22:05 UTC, before a subsequent explicit-country guard for actorless Halt. All tested requests were country-authorised. The release example hashes are in the raw records. The library and official command API are required to build the designer worker.

Recovery had 28 passes and two opt-ins skipped. The contact, artillery, engineering, redeployment and Halt filter passed all 31 tests. The two replay suites passed all four tests with the installed data. Focused Clippy, formatting and the release build passed. An early recovery test needed the scenario command graph initialised before checking a summary. The first replay build held a borrowed iterator too long. The first artillery run pointed to a V1 movement file. The commands below use the corrected code and native V18 file.

```powershell
$root='E:/Project-Echelon/target/csv2'
$build="$root/dbuild"
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_ARTILLERY_V18_SAMPLE="$root/isolated/old-guide-fire-reload-saves/Artillery continuation.echsave"
$env:ECH_SUPPORT_V19_SAMPLE="$root/isolated/native-guide-support-reload-saves/Specialist continuation.echsave"
cargo +1.98.0 fmt -p ech_sim
rustfmt +1.98.0 --edition 2024 --check crates/ech_sim/tests/formation_designer_replay.rs crates/ech_sim/examples/formation_movement_benchmark.rs
cargo +1.98.0 test -p ech_sim --lib recovery --target-dir $build -j3 --offline
cargo +1.98.0 test -p ech_sim --lib --target-dir $build -j3 --offline -- state::redeployment::tests contact::tests state::engineering::tests state::artillery::tests designer_halt --test-threads=2
cargo +1.98.0 test -p ech_sim --test formation_designer_replay --test combat_support_replay --target-dir $build -j3 --offline -- --include-ignored --nocapture
cargo +1.98.0 clippy -p ech_sim --example formation_movement_benchmark --test formation_designer_replay --target-dir $build -j3 --offline -- -D warnings
cargo +1.98.0 build -p ech_sim --example formation_movement_benchmark --release --target-dir $build -j3 --offline
Copy-Item -LiteralPath "$build/release/examples/formation_movement_benchmark.exe" -Destination target/designer.exe
& ./target/designer.exe --player --divisions=100 --repeats=1 "--read-checkpoint=$root/prior.echsave" --output=./target/legacy.json
cargo +1.98.0 run -p ech_sim --example v3_playable_benchmark --release --target-dir $build -j3 --offline -- --assets=E:/Project-Echelon/map-generation/output/northern-italy-v3 --ticks=600 --repeats=2 --output=./target/v3
foreach ($file in Get-ChildItem "$root/candidate-replay" -Filter '*-authority-digests.json') {
    $actual = Get-FileHash (Join-Path ./target/v3 $file.Name)
    if ((Get-FileHash $file.FullName).Hash -ne $actual.Hash) { throw $file.Name }
}
foreach ($case in 'mixed','mass') {
    & ./tools/formation_movement_profile.ps1 -Executable "$root/candidate-move.exe" -OutputDirectory ./target/control -Divisions @(2000) -Strategic $case -Support -Repeats 2 -Ticks 280
}
foreach ($case in 'mixed','mass','combat','loans') {
    & ./tools/formation_movement_profile.ps1 -Executable ./target/designer.exe -OutputDirectory ./target/candidate -Divisions @(100,500,1000,2000) -Strategic $case -Support -Templates -Repeats 2 -Ticks 280
}
Get-Content docs/evidence/combat-support-v2/headless.md | Select-Object -Skip 131 -First 44 | Set-Content -Encoding ascii target/alloc.py
python target/alloc.py $build quoted
foreach ($case in 'mixed','mass','combat','loans') {
    & ./tools/formation_movement_profile.ps1 -Executable ./target/quoted/counter.exe -OutputDirectory ./target/counted -Divisions @(100,500,1000,2000) -Strategic $case -Support -Templates -Repeats 1 -Ticks 280
}
```

The [standalone allocation helper](../combat-support-v2/headless.md#reproduction) expects a build directory containing one release library per dependency. It only instruments a temporary copy of the example. The archived controls use the same two-case loop and roster sizes for `reference` and `control`. The isolated runs used `target/isolated.exe` for summaries alone and `target/contact.exe` for both changes before merging the template library. The isolated allocator used `python target/alloc.py $build measured` with the same control loop, `target/measured/counter.exe`, one repeat and `target/counted-alone`. The final movement-only repeat used the control loop with `target/contact.exe` and `target/quiet`.
