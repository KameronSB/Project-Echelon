# Formation Movement V1 verification

The route baseline was measured before changes to formation routing, on clean
simulation revision `6d48c4b4bc38c9cf673cb28c08eae1420fa5c48a`. The runner called
the production relocation preview and submitted the proposal through faction
command admission. Each preview and confirm searched separately. The baseline
and march runner share one fixed workload and use release builds with Rust
1.98.0 and the pinned offline dependency set.

## Workload and timing

Each Division has nine Battalions in three real Regiments and one physical HQ.
The HQ travels 24 microhexes to its requested anchor. Alternating lanes add a
two-cell choke through a ridge and all lanes include five rows of hills. The
10-, 50-, 100-, and 200-Division cases distribute the workload evenly over
both factions. Lanes are physically separate, so adding Divisions scales
real concurrent orders without changing each route's local terrain. The
fixture measures aggregate route work and movement execution with physically
separate Division destinations and synthetic terrain. A separate legacy
replay exercises the installed V3 package.

All commands are admitted before the first ordinary fixed tick. Each scale
runs in a separate process with one warmup and three measured batches. Each
batch samples every explicit preview, confirmation, and fixed tick. Timing
tables report the median across the three per-batch medians, p95s, and p99s,
followed by the highest observed maximum. The nearest rank defines the
percentiles. The 1-Division case has only one command sample per batch, so
its planning tails have low resolution. Active ticks have movement backlog
at their start. Construction, diagnostics, save handling, replay and output
are outside the timed intervals. Memory is the Windows process peak working
set observed by polling during setup, timing, checkpoint, and replay.
Encoded bytes are reported separately.

## Exact microhex baseline

| Divisions | Searches | Route nodes | Preview ms median/p95/p99/max | Admission ms median/p95/p99/max | Active tick ms median/p95/p99/max | Peak MiB | Checkpoint authority bytes | Save bytes |
| ---: | ---: | ---: | --- | --- | --- | ---: | ---: | ---: |
| 1 | 10 | 3,693 | 4.417/4.417/4.417/4.510 | 4.336/4.336/4.336/4.341 | 0.005/0.016/0.026/0.038 | 5.61 | 18,039 | 18,313 |
| 10 | 100 | 36,518 | 5.014/5.846/5.846/7.108 | 5.019/7.446/7.446/8.831 | 0.070/0.280/0.301/0.486 | 8.78 | 172,177 | 172,451 |
| 50 | 500 | 182,178 | 5.920/6.431/6.674/7.899 | 6.161/6.600/6.914/6.981 | 0.612/2.378/2.440/2.613 | 17.89 | 857,417 | 857,691 |
| 100 | 1,000 | 364,150 | 6.267/6.751/6.919/11.616 | 6.546/7.250/7.500/13.622 | 1.309/6.866/7.052/10.932 | 32.41 | 1,714,031 | 1,714,305 |
| 200 | 2,000 | 728,300 | 6.770/7.434/8.727/11.411 | 7.388/8.467/9.090/13.170 | 2.994/22.552/26.903/31.973 | 57.01 | 3,427,231 | 3,427,505 |

The route work shown is for one planning phase. Exact relocation repeated
that work during admission. Every member arrived on its own destination,
active backlog went from 10/100/500/1,000/2,000 to zero at tick 208, and
ordinary movement ran zero route queries. The 200-Division workload planned
388,400 member travel ticks. Every scale produced exact equal final
authoritative state and work in all repetitions, including a codec round-trip
at tick 24 and 256 subsequent ticks checked for equal authoritative state.

The baseline also produced a 10-Division save with active
`RepositionFormation` orders at tick 24. Its SHA-256 was
`ee4d86a61d7b7b7af4f8837932ad93acff7dd112a77113f29e448edbf894bc64`.

## Shared microhex routing

All five candidate workloads used the same map fingerprints as the exact
baseline. Their admitted movement remained friendly and capacity-legal during
every fixed tick. Pending movement peaked at 10/100/500/1,000/2,000 orders and
returned to zero. The single Division completed at tick 208. The multi-Division
workloads completed at tick 214. At 200 Divisions the planner assigned 384,200
total member travel ticks, down from 388,400 across the exact deployment's
different destinations. The last physical arrival took six more ticks.

| Divisions | Searches | Route nodes | Preview ms median/p95/p99/max | Admission ms median/p95/p99/max | Active tick ms median/p95/p99/max | Peak MiB | Checkpoint authority bytes | Save bytes |
| ---: | ---: | ---: | --- | --- | --- | ---: | ---: | ---: |
| 1 | 3 | 439 | 0.578/0.578/0.578/0.590 | 0.556/0.556/0.556/0.564 | 0.002/0.012/0.015/0.019 | 6.81 | 17,959 | 18,233 |
| 10 | 26 | 4,146 | 0.621/0.732/0.732/0.735 | 0.628/0.737/0.737/0.741 | 0.024/0.213/0.232/0.255 | 9.44 | 171,569 | 171,843 |
| 50 | 126 | 20,486 | 0.722/0.821/0.845/0.901 | 0.709/0.809/0.840/0.857 | 0.240/1.785/1.957/2.046 | 19.58 | 854,569 | 854,843 |
| 100 | 250 | 40,850 | 0.773/0.874/0.904/1.224 | 0.765/0.860/0.895/1.215 | 0.501/4.982/5.666/6.368 | 32.54 | 1,708,431 | 1,708,705 |
| 200 | 500 | 81,700 | 0.840/0.981/1.011/1.230 | 0.827/0.972/1.003/1.090 | 1.032/16.000/18.665/19.576 | 58.20 | 3,416,031 | 3,416,305 |

| Divisions | Shared searches | Local searches | Routes using shared field | Cached local tree hits | Inbound orders examined | Route node reduction |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 2 | 10 | 8 | 0 | 88.11% |
| 10 | 10 | 16 | 100 | 84 | 450 | 88.65% |
| 50 | 50 | 76 | 500 | 424 | 12,250 | 88.75% |
| 100 | 100 | 150 | 1,000 | 850 | 49,500 | 88.78% |
| 200 | 200 | 300 | 2,000 | 1,700 | 199,000 | 88.78% |

Each compatible Division used one shared long-range search. Every member
used that field and one local tree lookup, so local cache hits equal routes
using the field minus newly constructed local trees for these fixtures.
The largest single proposal expanded 439 nodes. At 200 Divisions the shared
fields visited 57,700 nodes and the assembly-local trees visited 24,000.
Fallback searches and in-tick route searches were zero throughout this suite.
The normal route executor still checks each step against current control and
occupancy. Bounded fallback remains available when members cannot join a
shared route or a destination is obstructed.

Assembly scans active movement orders for inbound reservations on each
explicit proposal and confirmation. That work grows with active orders, as
the 199,000 visits at the largest scale show. All route fields and local
trees live within one proposal. The measured reduction comes from reuse of the
exact directed microhex graph during assembly.

## Deterministic continuation and legacy authority

The exact relocation adapter reopened that active baseline save in the
candidate executable and reproduced the same 256-tick continuation to
canonical digest `76964bfe6398acf71e9f4e8067989c381fcd72baa9484d3a78b33eececb77e3e`.
Two independent candidate processes wrote and read an active 10-Division
March save at tick 24. Both produced final canonical digest
`dc30f7d7307c92a10791727ef0a5a81a722c63bec3441189376f8a7410bad021`.
The replay checked every physical unit after every tick for an adjacent
step, friendly control, and legal stack capacity.

The historical V3 uncommanded, Hold, and Capture and Hold files matched
byte for byte between revisions. Each had 601 canonical authority
digests, for 1,803 compared states. All three repetitions in each executable
also agreed on authority, work, and checkpoint recovery.

## Reproducing the paired run

Use a clean detached worktree at the baseline revision and a separate build
target. Substitute the exact-microhex adapter for the march adapter in that
worktree. The extended runner tests physical position transitions and disk
checkpoint exchange outside the measured intervals.

```powershell
$repo = 'E:\Project-Echelon'
$base = Join-Path $repo 'target\march\base'
$evidence = Join-Path $repo 'target\march\evidence'
$baseBuild = Join-Path $repo 'target\march\dbase'
$nextBuild = Join-Path $repo 'target\march\dnext'
$example = 'crates\ech_sim\examples\formation_movement_benchmark.rs'
$support = 'crates\ech_sim\examples\support'
Copy-Item -LiteralPath (Join-Path $repo $example) -Destination (Join-Path $base $example)
Copy-Item -LiteralPath (Join-Path $repo "$support\formation_movement_exact_routing.rs") -Destination (
    Join-Path $base "$support\formation_movement_routing.rs"
)
Push-Location $base
cargo build --release --locked --offline --target-dir $baseBuild -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark
Pop-Location
& "$repo\tools\formation_movement_profile.ps1" -Executable "$baseBuild\release\examples\formation_movement_benchmark.exe" -OutputDirectory "$evidence\baseline" -Exact
& "$baseBuild\release\examples\formation_movement_benchmark.exe" --exact --divisions=10 --repeats=1 "--output=$evidence\baseline-relocation-checkpoint.json" "--write-checkpoint=$evidence\baseline-relocation.echsave"

cargo build --release --locked --offline --target-dir $nextBuild -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark
& "$repo\tools\formation_movement_profile.ps1" -Executable "$nextBuild\release\examples\formation_movement_benchmark.exe" -OutputDirectory "$evidence\candidate-final"
& "$nextBuild\release\examples\formation_movement_benchmark.exe" --exact --divisions=10 --repeats=1 "--output=$evidence\legacy-relocation-final.json" "--read-checkpoint=$evidence\baseline-relocation.echsave"
& "$nextBuild\release\examples\formation_movement_benchmark.exe" --divisions=10 --repeats=1 "--output=$evidence\march-final-write.json" "--write-checkpoint=$evidence\march-final.echsave"
& "$nextBuild\release\examples\formation_movement_benchmark.exe" --divisions=10 --repeats=1 "--output=$evidence\march-final-read.json" "--read-checkpoint=$evidence\march-final.echsave"
```

The legacy V3 benchmark reads the installed immutable Northern Italy V3
package. Each case writes 601 authority
digests per run, including the starting command state. Compare the three
files by SHA-256. The baseline files are already retained under
`target/march/evidence/baseline-v3`.

```powershell
$map = Join-Path $repo 'map-generation\output\northern-italy-v3'
& "$baseBuild\release\examples\v3_playable_benchmark.exe" --ticks=600 --repeats=3 "--assets=$map" "--output=$evidence\baseline-v3"
& "$nextBuild\release\examples\v3_playable_benchmark.exe" --ticks=600 --repeats=3 "--assets=$map" "--output=$evidence\candidate-final-v3"
foreach ($name in 'uncommanded', 'hold', 'capture-and-hold') {
    $baseHash = (Get-FileHash -Algorithm SHA256 -LiteralPath "$evidence\baseline-v3\$name-authority-digests.json").Hash
    $nextHash = (Get-FileHash -Algorithm SHA256 -LiteralPath "$evidence\candidate-final-v3\$name-authority-digests.json").Hash
    if ($baseHash -ne $nextHash) { throw "$name authority traces differed" }
}
```
