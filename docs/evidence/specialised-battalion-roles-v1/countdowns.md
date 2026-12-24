# Project Echelon · Movement countdown verification

The 20,000-unit [Strategic Redeployment V1 measurements](../../strategic-redeployment-v1-verification.md)
showed two distinct costs. In the native mixed workload, 19,300 individual
orders took about 395 ms to admit. In the headless mixed workload, 2,000
Division commands were followed by a 48.21 ms active tick p95. This
experiment isolates the simulation work after admission. It does not
measure rendering, pointer handling or the initial order burst.

## What changed

Every active traveller still checks engagement, destination ownership,
the strategic route's current and next cells where applicable, and the
remaining time on its edge. The original loop also scheduled recovery and
a fresh reduction of unit strength on every countdown tick. These reads
do not depend on the remaining travel time.

The new loop separates a decrement that leaves time on the edge from an
actual transition. It publishes the same sorted, deduplicated changed IDs.
Edge entries, readiness changes, preparation, reassembly, interruptions,
occupancy retries and units designated as reserves keep their normal work.
Other changes to the same unit in the same tick still invalidate its
summary. No countdown cache or saved scheduling state was added.

## Paired runs

Both builds used the original infantry roster at `ae2519e`. The first
added timing-independent summary counters and a final authority digest.
The second changed only the countdown path and added its regression test.
Each worker used a fresh legal OOB for both countries. Every Division had
nine Battalions and one HQ. Successive pairs alternated between ordinary
movement and strategic transport.

One untimed reference trial checked adjacent physical steps, friendly
control, capacity, manual ownership and final destinations. Each of two
timed repeats had to reproduce the reference trial's complete final
authority and deterministic work counts. The active sample covers all
190 ticks that started with outstanding movement. Admission, setup,
verification and the remaining 90 idle ticks are outside those samples.
The median averages the two central observations. Tail percentiles use
nearest rank. Peak memory covers the process, including its reference
state and verification.

| Units | Build | Repeat | Active p50 / p95 / p99 / max, ms | Active ticks/s | Peak bytes |
| ---: | --- | ---: | --- | ---: | ---: |
| 1,000 | Before | 1 | 0.549 / 1.762 / 2.206 / 2.553 | 1,416.0 | 19,247,104 |
| 1,000 | Before | 2 | 0.564 / 1.649 / 2.044 / 2.142 | 1,422.4 | 19,247,104 |
| 1,000 | After | 1 | 0.397 / 1.528 / 2.216 / 2.955 | 1,746.5 | 19,439,616 |
| 1,000 | After | 2 | 0.416 / 1.493 / 1.957 / 2.282 | 1,766.1 | 19,439,616 |
| 5,000 | Before | 1 | 3.117 / 10.969 / 14.715 / 17.650 | 237.4 | 67,604,480 |
| 5,000 | Before | 2 | 3.058 / 10.243 / 11.812 / 11.903 | 256.6 | 67,604,480 |
| 5,000 | After | 1 | 2.761 / 9.833 / 13.050 / 13.758 | 286.4 | 67,837,952 |
| 5,000 | After | 2 | 2.219 / 9.545 / 12.929 / 20.771 | 306.6 | 67,837,952 |

The number of unit summaries fell by about **65%** at both scales.
Every run delivered 280 ticks. Every ordered member arrived by tick 190.
Both builds ended with zero outstanding movement and performed zero
route searches during execution.

| Units | Unit summaries before → after | Child summaries in both | Admission nodes / searches in both | Final authority digest in both |
| ---: | --- | ---: | --- | --- |
| 1,000 | 123,920 → 43,290 | 55,800 | 336,300 / 1,150 | `0410502c561ec639e3354a5d8d0442f483eab7f184c78f71f5428410c5cf8585` |
| 5,000 | 620,920 → 217,090 | 281,400 | 1,681,500 / 5,750 | `1f169e5f660feb0717303b38fb4ae7ede1a875c0cd2408fc097bddb5825aebf3` |

Other builds ran on this Windows machine during the comparison. Median
and p95 improved in both repeats, while the largest individual tick
increased at each scale. The reduction in measured work and unchanged
authority are stronger evidence than any individual timing.

## Reproduction

The detached verification worktree was `E:/Project-Echelon/target/sbr1/d`.
The two measured commits were `0b68254` and `303b837`. To reproduce from
published history in an isolated checkout of `ae2519e`, apply only the
diagnostics change from `3bc6e72` for the first run and then the
countdown change from `37b3ed6` for the second. The intervening
development-branch role changes were absent from this comparison.

```powershell
$env:CARGO_BUILD_JOBS='2'
cargo +1.98.0 build --offline --target-dir E:/Project-Echelon/target/sbr1/dbuild --release -p ech_sim --example formation_movement_benchmark
Copy-Item -LiteralPath ../dbuild/release/examples/formation_movement_benchmark.exe -Destination ../d-base.exe
& ./tools/formation_movement_profile.ps1 -Executable ../d-base.exe -OutputDirectory ../d-base -Divisions @(100,500) -Strategic mixed -Repeats 2

# After applying the countdown change
cargo +1.98.0 build --offline --target-dir E:/Project-Echelon/target/sbr1/dbuild --release -p ech_sim --example formation_movement_benchmark
Copy-Item -LiteralPath ../dbuild/release/examples/formation_movement_benchmark.exe -Destination ../d-opt.exe
& ./tools/formation_movement_profile.ps1 -Executable ../d-opt.exe -OutputDirectory ../d-opt -Divisions @(100,500) -Strategic mixed -Repeats 2
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/sbr1/dbuild --release -p ech_sim --test battalion_roles

foreach ($n in 100,500) {
    $before=Get-Content "../d-base/mixed-$n-divisions.json" -Raw | ConvertFrom-Json
    $after=Get-Content "../d-opt/mixed-$n-divisions.json" -Raw | ConvertFrom-Json
    if ($before.final_digest -ne $after.final_digest) { throw "Authority changed for $n Divisions" }
    foreach ($item in $before.outcome.PSObject.Properties) {
        if ($item.Name -ne "summary_units" -and $item.Value -ne $after.outcome.($item.Name)) { throw "Changed $($item.Name)" }
    }
    foreach ($result in $before,$after) {
        "count $n summary=$($result.outcome.summary_units) nodes=$($result.outcome.admission_nodes) digest=$($result.final_digest)"
        $result.timings | ForEach-Object { $_.active_tick_ns; $_.active_ticks_per_second }
    }
}
```

## Integrated mixed roster checks

The final headless harness accepts `-Roles` for the six-type roster.
Every Division contains all six types, and the role sequence rotates
between pairs of lanes. In the combat case one front-rank Battalion attacks
an adjacent opponent per pair of Divisions. The attacking side alternates.
In the loan case eight transactions borrow three Battalions each. The loans
expire at four-tick intervals from tick 16 through 44. Active samples cover
ticks starting with outstanding combat or loans. Loan creation includes the
review and validation. The report gives expiry times separately. These
synthetic workloads omit national production and personnel delivery.

The debug smoke run checked 160 physical units in all seven cases for 280
ticks. All 160 arrived by tick 76 in mass transport, 86 at the choke and
195 in mixed and marching trials. Losing the passage halted 32 front-rank
members and left 128 waiting for capacity. No traveller crossed it.
Eight battles completed and all 24 loans returned. This run verified
physical behaviour and reproducibility. Use the release runs for timing.

The V17 reader also loaded the original 1,665,665-byte tick-24 checkpoint
from the 100-Division player march. It matched both the arrival digest
and the final authority digest
`de5e470fb15af00b1ef6bd2d332c21909a817f7e4946b56deffba9df96e6496d`
after 256 continuation ticks. The original worker produced
`../manual.echsave` and `../base-100.json` before this check.

All four independent role tests and all 15 strategic transport tests passed
with opt-ins enabled. The latter count includes the replay worker. The
ordinary and mixed battle-group cases also launched separate worker processes
to continue for 200 ticks. Both matched their expected digests.

The mixed Italy tests checked every command level for both countries,
including physical HQs and the active composition after attachment, expiry
and reload. With a national opponent on either side, a screened assessment
appeared while the opposing player retained manual transport. The Side B
transfer test waited 128 ticks for real staff and stock. It verified both
automatic retirement and an explicit retained command across a reload.
Only the owner could release the HQ. Returning it credited the three staff
categories and national supplies exactly once, released its commander to
reserve and left its Corps with the same roster. Repeated disband, ordinary
movement and transport attempts could not reactivate the retired HQ.

The focused strict Clippy run and formatting check passed.

```powershell
$env:CARGO_BUILD_JOBS='2'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:RUST_MIN_STACK='16777216'
cargo +1.98.0 fmt --all -- --check
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/sbr1/dbuild -p ech_sim --test battalion_roles --test strategic_redeployment -- --include-ignored --test-threads=1
cargo +1.98.0 clippy --offline --target-dir E:/Project-Echelon/target/sbr1/dbuild -p ech_sim --test battalion_roles --test strategic_redeployment --example formation_movement_benchmark -- -D warnings
cargo +1.98.0 build --offline --target-dir E:/Project-Echelon/target/sbr1/dbuild -p ech_sim --example formation_movement_benchmark
if ($LASTEXITCODE -eq 0) {
    foreach ($case in 'mass','mixed','march','choke','interrupted','combat','loans') {
        & ./tools/formation_movement_profile.ps1 -Executable ../dbuild/debug/examples/formation_movement_benchmark.exe -OutputDirectory ../d-smoke -Divisions @(16) -Strategic $case -Roles -Repeats 1
    }
}
& ../dbuild/debug/examples/formation_movement_benchmark.exe --player --divisions=100 --repeats=1 --read-checkpoint=../manual.echsave --output=../d-smoke/legacy.json
if ($LASTEXITCODE -ne 0) { throw "Legacy worker exit $LASTEXITCODE" }
$base=(Get-Content ../base-100.json -Raw | ConvertFrom-Json).cases[0]
$parsed=(Get-Content ../d-smoke/legacy.json -Raw | ConvertFrom-Json).cases[0]
if ($base.restart.final_authority_digest -ne $parsed.restart.final_authority_digest -or $base.outcome.arrivals_digest -ne $parsed.outcome.arrivals_digest) { throw "Legacy digest changed" }
$parsed.restart
```
