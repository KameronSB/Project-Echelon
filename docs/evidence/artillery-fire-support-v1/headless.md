# Project Echelon artillery simulation measurements

The [worker reports](headless.json) cover both countries with 1,000, 5,000, 10,000 and 20,000 physical units. Each run uses an independently launched Windows x86-64 release executable from `c1d3445` on the integrated simulation at `33e6d09`. One untimed reference checks the physical simulation. Two timed repeats must match its work and final state. These measurements exclude rendering. Frame rates and zoom require separate client measurements.

## What the workers exercise

Each ten-unit Division has one physical HQ, two artillery Battalions and seven other Battalions. The same six manoeuvre types rotate through the roster alongside all four artillery classes. The synthetic terrain has separate lanes for each pair of opposing Divisions.

- **Combat** starts one battle per pair, alternating the attacking country. Each Division keeps its second support Battalion on Hold Fire under a real country order. The first is eligible for automatic support. All stocks are finite with no resupply in the fixture. The worker rejects a held unit firing or a run with no actual support.
- **Mixed** sends half the Divisions by transport and half by ordinary group march. A preliminary 25-row march excluded a super-heavy member with `NoRoute` because the group's individual reachability check ends at 192 ticks. The final march targets an open approach 12 rows forward and one column across. Transport retains the 25-row trip. This is a different workload from the six-role control below.
- **Mass** sends everyone by transport to the full 25-row destination, including staging, ordinary contact restrictions, actual occupancy and reassembly.
- **Loans** creates eight temporary battle groups with staggered expiry. Each borrows both artillery Battalions and one other Battalion from another Division. The worker checks command identity on admission and again after return, alongside the original roster counts. This tests effective membership under a fixed number of loans as unrelated roster size grows. The held guns in the combat workload are organic assets. The V3 Army reserve exercise covers independent command.

These are whole-tick timings. Admission is measured separately and the raw reports include its distribution. Only movement workloads check every physical step in the untimed reference. Combat and loan references validate movement and combat indexes per tick. Work differs between cases because some orders take longer and some battles end earlier. Other project work ran concurrently on this workstation. Use exact counts and digests for reproducibility, and treat timing variation as descriptive.

## Tick measurements

Each latency is the higher of two release measurements for that statistic in milliseconds. Throughput uses the lower of the two active tick rates. Peak working set covers the full worker including setup, the untimed reference and validation. A tick counts as active when it starts with at least one movement order, battle or open loan.

| Case | Units | Active / delivered | Active p50 / p95 / p99 / max | All p50 / p95 / p99 / max | Active ticks/s | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Combat | 1,000 | 80 / 280 | 0.0016 / 0.3935 / 1.4411 / 1.4411 | 0.0005 / 0.2552 / 0.4500 / 1.4411 | 11,058.6 | 9.5 |
| Combat | 5,000 | 80 / 280 | 0.0065 / 2.2074 / 7.3321 / 7.3321 | 0.0013 / 1.6424 / 2.6136 / 7.3321 | 1,870.2 | 29.3 |
| Combat | 10,000 | 80 / 280 | 0.0147 / 5.9649 / 16.7826 / 16.7826 | 0.0018 / 4.0882 / 6.3967 / 16.7826 | 742.2 | 51.5 |
| Combat | 20,000 | 80 / 280 | 0.0315 / 19.8967 / 36.2311 / 36.2311 | 0.0040 / 11.4562 / 21.4872 / 36.2311 | 259.0 | 96.8 |
| Mixed | 1,000 | 209 / 280 | 0.3203 / 1.5264 / 1.9153 / 3.0024 | 0.2349 / 1.3020 / 1.9153 / 3.0024 | 2,002.2 | 22.2 |
| Mixed | 5,000 | 209 / 280 | 2.3177 / 8.5984 / 11.0000 / 14.4562 | 1.4186 / 7.6126 / 11.0000 / 14.4562 | 330.1 | 82.6 |
| Mixed | 10,000 | 209 / 280 | 7.8894 / 24.2742 / 36.6995 / 41.9563 | 4.8463 / 22.8277 / 36.6995 / 41.9563 | 104.0 | 159.0 |
| Mixed | 20,000 | 209 / 280 | 17.1868 / 53.9478 / 74.7907 / 90.9171 | 10.7104 / 47.0247 / 74.7907 / 90.9171 | 50.2 | 306.7 |
| Mass | 1,000 | 144 / 280 | 0.8552 / 1.9097 / 3.0052 / 3.0664 | 0.4154 / 1.8160 / 2.7852 / 3.0664 | 1,020.6 | 22.2 |
| Mass | 5,000 | 144 / 280 | 8.2500 / 16.5768 / 25.0232 / 26.5789 | 3.5846 / 14.8158 / 19.5362 / 26.5789 | 120.0 | 83.5 |
| Mass | 10,000 | 144 / 280 | 17.2172 / 38.6419 / 58.2467 / 58.4338 | 8.3422 / 29.6818 / 47.5949 / 58.4338 | 52.8 | 160.8 |
| Mass | 20,000 | 144 / 280 | 37.6244 / 82.2980 / 95.7278 / 106.3892 | 18.3264 / 68.5037 / 92.6597 / 106.3892 | 24.6 | 311.3 |
| Loans | 1,000 | 44 / 280 | 0.0005 / 1.4377 / 1.5636 / 1.5636 | 0.0003 / 0.0010 / 1.4377 / 1.5636 | 3,843.9 | 12.7 |
| Loans | 5,000 | 44 / 280 | 0.0006 / 8.7508 / 9.1173 / 9.1173 | 0.0004 / 0.0032 / 8.7508 / 9.1173 | 642.5 | 38.9 |
| Loans | 10,000 | 44 / 280 | 0.0007 / 20.6292 / 21.9517 / 21.9517 | 0.0004 / 0.0069 / 20.6292 / 21.9517 | 267.5 | 69.7 |
| Loans | 20,000 | 44 / 280 | 0.0006 / 44.3317 / 55.7032 / 55.7032 | 0.0005 / 0.0129 / 44.3317 / 55.7032 | 122.4 | 132.8 |

## Movement and outcome checks

Routes show nodes / searches. A pass requires identical final authority and work in both measured repeats and the reference. The final column includes the first 12 characters of the authority digest.

| Case | Units | Outcome | Admission routes | Tick routes | Unit summaries | Authority and work |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Combat | 1,000 | 50 battles | 0 / 0 | 0 / 0 | 7,964 | Pass `ac279325967a` |
| Combat | 5,000 | 250 battles | 0 / 0 | 0 / 0 | 39,662 | Pass `88040af3c5f7` |
| Combat | 10,000 | 500 battles | 0 / 0 | 0 / 0 | 79,362 | Pass `aba4f4f19a56` |
| Combat | 20,000 | 1,000 battles | 0 / 0 | 0 / 0 | 158,672 | Pass `535230ff084e` |
| Mixed | 1,000 | 1,000 arrivals | 286,274 / 1,150 | 0 / 0 | 35,688 | Pass `0e5279beb194` |
| Mixed | 5,000 | 5,000 arrivals | 1,431,412 / 5,750 | 0 / 0 | 179,078 | Pass `5251f4a5037e` |
| Mixed | 10,000 | 10,000 arrivals | 2,862,506 / 11,500 | 0 / 0 | 358,320 | Pass `2ecf4f38da29` |
| Mixed | 20,000 | 20,000 arrivals | 5,724,503 / 23,000 | 0 / 0 | 716,889 | Pass `a6f4ae4d7285` |
| Mass | 1,000 | 1,000 arrivals | 35,300 / 250 | 0 / 0 | 58,159 | Pass `86542fec18b5` |
| Mass | 5,000 | 5,000 arrivals | 176,500 / 1,250 | 0 / 0 | 292,105 | Pass `db2ccf2215a6` |
| Mass | 10,000 | 10,000 arrivals | 353,000 / 2,500 | 0 / 0 | 584,557 | Pass `ff1487f8eeac` |
| Mass | 20,000 | 20,000 arrivals | 706,000 / 5,000 | 0 / 0 | 1,169,611 | Pass `bf390f7c5653` |
| Loans | 1,000 | 24 returns | 0 / 0 | 0 / 0 | 7,200 | Pass `85c91fb30921` |
| Loans | 5,000 | 24 returns | 0 / 0 | 0 / 0 | 36,000 | Pass `1a78a846a391` |
| Loans | 10,000 | 24 returns | 0 / 0 | 0 / 0 | 72,000 | Pass `f4967656ee5f` |
| Loans | 20,000 | 24 returns | 0 / 0 | 0 / 0 | 144,000 | Pass `5eaed02ae50f` |

## Fire support work

Fired and held count Battalions. Candidates count visits, including repeats, to the cached set covering a target. The last column includes index construction at scenario setup.

| Case | Units | Fired | Hold fire | Ammunition spent | Queries | Candidates | Contributions | Range builds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Combat | 1,000 | 100 | 100 | 1,654 | 735 | 2,940 | 556 | 200 |
| Combat | 5,000 | 500 | 500 | 8,254 | 3,626 | 14,504 | 2,756 | 1,000 |
| Combat | 10,000 | 1,000 | 1,000 | 16,500 | 7,260 | 29,040 | 5,500 | 2,000 |
| Combat | 20,000 | 2,000 | 2,000 | 33,000 | 14,505 | 58,020 | 11,000 | 4,000 |
| Mixed | 1,000 | 0 | 0 | 0 | 0 | 0 | 0 | 400 |
| Mixed | 5,000 | 0 | 0 | 0 | 0 | 0 | 0 | 2,000 |
| Mixed | 10,000 | 0 | 0 | 0 | 0 | 0 | 0 | 4,000 |
| Mixed | 20,000 | 0 | 0 | 0 | 0 | 0 | 0 | 8,000 |
| Mass | 1,000 | 0 | 0 | 0 | 0 | 0 | 0 | 400 |
| Mass | 5,000 | 0 | 0 | 0 | 0 | 0 | 0 | 2,000 |
| Mass | 10,000 | 0 | 0 | 0 | 0 | 0 | 0 | 4,000 |
| Mass | 20,000 | 0 | 0 | 0 | 0 | 0 | 0 | 8,000 |
| Loans | 1,000 | 0 | 0 | 0 | 0 | 0 | 0 | 200 |
| Loans | 5,000 | 0 | 0 | 0 | 0 | 0 | 0 | 1,000 |
| Loans | 10,000 | 0 | 0 | 0 | 0 | 0 | 0 | 2,000 |
| Loans | 20,000 | 0 | 0 | 0 | 0 | 0 | 0 | 4,000 |


## Same-session control and fresh-process combat replay

Baseline and control used identical 20,000-unit six-role rosters and full 25-row marches. The baseline was measured on integrated main at `52ee427`. The control reused the same orders and roster in the artillery build. Confirmation ran the 20,000-unit artillery combat workload again in a new process. Peak memory is per process, shared by both repeats.

| Worker and repeat | Active p50 / p95 / p99 / max (ms) | Active ticks/s | Admission p50 / p95 (ms) | Peak MiB |
| --- | ---: | ---: | ---: | ---: |
| Baseline 1 | 10.773 / 41.542 / 59.696 / 69.232 | 63.1 | 6.436 / 15.938 | 241.2 |
| Baseline 2 | 17.620 / 58.092 / 71.747 / 74.629 | 44.1 | 6.921 / 19.466 | 241.2 |
| Control 1 | 16.472 / 55.567 / 77.359 / 85.775 | 46.6 | 6.595 / 17.727 | 263.9 |
| Control 2 | 14.790 / 57.227 / 90.100 / 91.858 | 46.2 | 6.824 / 18.021 | 263.9 |
| Confirmation 1 | 0.094 / 27.944 / 41.489 / 41.489 | 177.6 | 0.003 / 0.006 | 96.5 |
| Confirmation 2 | 0.050 / 20.105 / 45.170 / 45.170 | 228.4 | 0.003 / 0.005 | 96.5 |

Both six-role builds arrived by tick 195 and delivered 280 ticks. Both made 23,000 admission searches visiting 7,361,893 nodes, zero movement searches during execution, 837,322 unit summary visits and 1,125,411 child summary visits. The final digest and all outcome fields matched. Route search work occurred entirely during admission. Slow active ticks still greatly exceed the median with no further searches.

The six-role control used 22.7 MiB more peak memory than the baseline on the 858,000-cell fixture. The new static spatial index is present even without artillery. The worker measures the whole process and does not isolate that index's allocation. The slower control repeat also had a higher p99 than either baseline repeat. The comparison establishes equal work and outcomes, with no evidence of a timing improvement.

The two 20,000-unit combat processes also matched in every outcome, support counter and final authority digest. All 1,000 battles completed by tick 80. The 2,000 firing Battalions spent 33,000 ammunition across 11,000 contributions. All 2,000 held Battalions conserved their stocks. Each of 14,505 queries visited four candidates. In the 20,000-unit movement workloads each artillery Battalion built its range twice, at setup and after movement.

## Geometry and readiness checks

The checked-in V2 map and installed V3 map each use the ECHMAP02 grid. The importer already checks projected metres and geographic centres against spherical Mercator with a 6,371,008.8 m radius and true scale at 50 degrees. It validates 2,230 actual cells in 16 radius-eight parents, including partial ones. The runtime now retains the cell centres as Earth-centred Cartesian millimetres. Great-circle separation uses the angle between these vectors and rounds once to whole metres for an inclusive comparison. Synthetic maps use the exact squared axial metric with a 3,000 m side and integer rounding. Elevation, travel time and screen coordinates play no role.

The installed V3 data have the same 5,196.069 m projected east-west separation on each sampled row. Rows 1920, 1945 and 1970 have physical separations of 5,800, 5,689 and 5,578 m respectively. A local query finds the actual parent IDs intersecting nearby 32 km blocks, checks their loaded members, then returns sorted in-range coordinates. Shared map clones use a disposable cache of up to 512 queries of at most 256 cells each. A very large request still returns the complete result. Tests compare against exhaustive reference results at the three latitudes and cover missing cells, signed coordinate extremes, clipped parents, poles, antipodes, longitude wrap and exact range thresholds. These tests check the Windows build. They do not establish bitwise equality of geographic conversion on other platforms. Longitude wrap is a distance property only. No global movement seam is added.

Movement order admission immediately clears support. An intermediate edge, queue handoff or transport reassembly retains the moving state. Final arrival, interruption, cancellation or an independent physical retreat starts class-specific deployment. Releasing an active support commitment starts recovery unless movement has superseded it. The tick loop reads only due deadlines from the ordered index. Tests cover both countries, all four classes, accepted and rejected orders, reassembly, interruption and cancellation while deploying.

## Reproduction

Run from the project root on Windows with the installed V3 package. The profile script samples whole-process memory, including the untimed reference and final verification. Use an isolated directory per build.

```powershell
$env:CARGO_BUILD_JOBS='2'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$checks='E:/Project-Echelon/target/afs1/bbuild'
$root='E:/Project-Echelon/target/afs1/brelease'
cargo +1.98.0 test --offline --target-dir $checks -p ech_core --lib geography:: -- --include-ignored --nocapture
cargo +1.98.0 clippy --offline --target-dir $checks -p ech_core --all-targets --all-features -- -D warnings
cargo +1.98.0 test --offline --target-dir $checks -p ech_core --all-targets -- --include-ignored
cargo +1.98.0 test --offline --target-dir $checks -p ech_sim --lib artillery_readiness -- --nocapture
cargo +1.98.0 build --offline --locked --release --target-dir $root -p ech_sim --example formation_movement_benchmark
$worker="$root/release/examples/formation_movement_benchmark.exe"
foreach ($case in 'mixed','mass','combat','loans') {
    & $worker "--strategic=$case" --artillery --divisions=16 --ticks=280 --repeats=1 "--output=$root/$case-smoke.json"
}
foreach ($case in 'combat','mixed','mass','loans') {
    & ./tools/formation_movement_profile.ps1 -Executable $worker -OutputDirectory "$root/headless" -Divisions @(100,500,1000,2000) -Strategic $case -Artillery -Ticks 280 -Repeats 2
}
& ./tools/formation_movement_profile.ps1 -Executable $worker -OutputDirectory "$root/control" -Divisions @(2000) -Strategic mixed -Roles -Ticks 280 -Repeats 2
& ./tools/formation_movement_profile.ps1 -Executable $worker -OutputDirectory "$root/confirm" -Divisions @(2000) -Strategic combat -Artillery -Ticks 280 -Repeats 2
```
