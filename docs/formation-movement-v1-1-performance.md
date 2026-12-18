# Formation Movement V1.1 paired simulation measurements

Baseline revision `93e9ec3705e64c3a611576fc0efa31323e8ecd35` and integrated V1.1 release examples built with Rust 1.98.0, offline and locked, on this Windows host.

Each scale ran in a separate process with one unmeasured warmup and three measured repeats. Values in timing columns are median/p95/p99/max in milliseconds. The first three values are medians of each repeat's corresponding statistic. The maximum is the highest observed sample. Process memory is peak Windows working set sampled at 10 ms across setup, timing, restart and teardown. A short process can exit between samples. The candidate timing window ran without competing compilation. The baseline and candidate ran in separate windows, so compare the deterministic work counters and authority digests alongside variable wall time.

Preview and admission were timed independently. Active tick timing includes fixed-tick samples where movement was active at the beginning. Reservations are IDs actually examined during explicit preview. Admission independently revalidates the proposal. No periodic route search ran during ordinary fixed-tick lane, choke or replacement movement.

## Ordinary separate lanes

Nine manoeuvre Battalions and one physical HQ per Division traverse separate 24-hex terrain lanes, with a ridge choke in alternating lanes and both countries at every scale above one. All route nodes, searches, planned travel, physical arrivals, final authority digests, backlog and release ticks match the baseline exactly. The 400-Division case is an additional synthetic scaling workload.

| Divisions | Route searches | Route nodes | Inbound visits, V1 to V1.1 | Peak backlog | Release tick | Peak MiB, V1 to V1.1 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 3 | 439 | 0 to 0 | 10 | 208 | 6.77 to 4.84 |
| 10 | 26 | 4,146 | 450 to 0 | 100 | 214 | 8.99 to 8.93 |
| 50 | 126 | 20,486 | 12,250 to 0 | 500 | 214 | 19.21 to 17.99 |
| 100 | 250 | 40,850 | 49,500 to 0 | 1,000 | 214 | 29.86 to 29.40 |
| 200 | 500 | 81,700 | 199,000 to 0 | 2,000 | 214 | 57.41 to 57.75 |

| Divisions | V1 preview | V1.1 preview | V1 admission | V1.1 admission | V1 active tick | V1.1 active tick |
| ---: | --- | --- | --- | --- | --- | --- |
| 1 | 0.606/0.606/0.606/0.615 | 0.588/0.588/0.588/0.589 | 0.584/0.584/0.584/0.586 | 0.614/0.614/0.614/0.619 | 0.002/0.013/0.015/0.022 | 0.002/0.012/0.015/0.034 |
| 10 | 0.643/0.757/0.757/0.768 | 0.633/0.755/0.755/0.772 | 0.643/0.742/0.742/0.752 | 0.623/0.748/0.748/0.837 | 0.025/0.228/0.238/0.363 | 0.027/0.215/0.234/0.252 |
| 50 | 0.753/0.875/0.885/1.295 | 0.725/0.826/1.014/1.098 | 0.741/0.858/0.940/1.280 | 0.713/0.826/1.096/1.243 | 0.245/1.830/2.009/3.179 | 0.246/1.698/1.859/2.444 |
| 100 | 0.809/0.941/1.175/1.355 | 0.745/0.851/0.886/1.159 | 0.788/0.920/1.083/1.345 | 0.730/0.837/0.853/0.993 | 0.514/5.310/5.918/6.224 | 0.510/4.687/5.120/5.943 |
| 200 | 0.901/1.532/1.726/2.570 | 0.784/0.876/0.903/2.115 | 0.883/1.498/1.791/2.405 | 0.772/0.879/0.906/1.262 | 1.390/20.928/27.914/39.851 | 1.078/15.885/17.897/22.622 |

| Divisions | Route searches | Route nodes | Inbound visits, V1 to V1.1 | Peak backlog | Release tick | Peak MiB, V1 to V1.1 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 400 | 1,000 | 163,400 | 798,000 to 0 | 4,000 | 214 | 107.08 to 107.71 |

| Divisions | V1 preview | V1.1 preview | V1 admission | V1.1 admission | V1 active tick | V1.1 active tick |
| ---: | --- | --- | --- | --- | --- | --- |
| 400 | 1.008/1.466/1.945/2.705 | 0.842/0.935/1.005/1.310 | 0.988/1.482/2.070/6.629 | 0.821/0.924/1.081/1.286 | 3.167/67.654/79.516/107.851 | 2.306/58.005/66.268/70.131 |

The 200-Division preview phase eliminates 199,000 global order visits. The 400-Division case eliminates 798,000 visits. The reservation index reads only active final waypoints in a local assembly region. An index lookup may have zero matching orders, so the measured reservation visits exclude lookups themselves. Route nodes confirm the directed planner's work and its results are unchanged. There is no measured case for adding a macro route graph.

## Shared two-cell choke

Same-country pairs traverse the same ridge passage and assemble at separate anchors. The other country's lanes remain separate. Route work, arrival digests, travel, complete authority and release ticks match the baseline. The pair shares transit and each assembly remains distinct, which accounts for zero matching inbound destinations in the candidate.

| Divisions | Route searches | Route nodes | Inbound visits, V1 to V1.1 | Peak backlog | Release tick | Peak MiB, V1 to V1.1 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | 20 | 4,626 | 450 to 0 | 100 | 232 | 8.88 to 8.98 |
| 50 | 100 | 22,806 | 12,250 to 0 | 500 | 232 | 18.93 to 18.86 |
| 200 | 400 | 90,900 | 199,000 to 0 | 2,000 | 232 | 54.47 to 54.65 |

| Divisions | V1 preview | V1.1 preview | V1 admission | V1.1 admission | V1 active tick | V1.1 active tick |
| ---: | --- | --- | --- | --- | --- | --- |
| 10 | 0.714/0.865/0.865/0.868 | 0.815/1.013/1.013/1.041 | 0.703/0.846/0.846/0.849 | 0.809/1.004/1.004/1.008 | 0.031/0.180/0.235/0.252 | 0.035/0.212/0.245/0.306 |
| 50 | 0.813/0.940/0.952/1.169 | 0.779/0.897/0.933/1.290 | 0.803/0.929/0.951/0.955 | 0.771/0.900/0.938/1.217 | 0.245/1.373/1.854/1.941 | 0.248/1.392/1.842/2.151 |
| 200 | 0.956/1.105/1.177/1.442 | 0.862/0.989/1.155/1.681 | 0.940/1.090/1.113/1.423 | 0.840/0.975/1.135/1.655 | 1.065/11.646/16.954/19.204 | 1.099/11.875/16.279/17.846 |

## Rapid replacement while paused

All initial marches are admitted, then each receives a new assembly two hexes farther along its lane before movement advances. The legacy sequence explicitly cancels its old plan before preview and confirmation. V1.1 previews and confirms with the old lease still intact. Timing includes the complete operation per replaced formation, with legacy cancellation included. The candidate preserves the superseded plan history. Final arrival digests, travel, route work and release ticks match. The retained authority digests differ because the historical cancellation and transactional supersession record different commands. Every repetition and same-revision restart still matches exactly.

| Divisions | Route searches | Route nodes | Inbound visits, V1 to V1.1 | Peak backlog | Release tick | Peak MiB, V1 to V1.1 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | 52 | 8,512 | 1,350 to 100 | 100 | 226 | 9.16 to 9.12 |
| 50 | 252 | 42,072 | 36,750 to 500 | 500 | 226 | 19.43 to 19.49 |
| 200 | 1,000 | 167,800 | 597,000 to 2,000 | 2,000 | 226 | 64.12 to 61.85 |

| Divisions | V1 preview | V1.1 preview | V1 admission | V1.1 admission | V1 active tick | V1.1 active tick |
| ---: | --- | --- | --- | --- | --- | --- |
| 10 | 0.672/0.761/0.795/0.825 | 0.693/0.819/0.844/0.953 | 0.660/0.769/0.815/0.820 | 0.678/0.855/0.886/0.937 | 0.026/0.222/0.232/0.323 | 0.027/0.216/0.236/0.305 |
| 50 | 0.816/0.957/1.162/1.640 | 0.756/0.857/0.920/1.332 | 0.801/0.965/1.146/5.052 | 0.742/0.843/0.871/1.587 | 0.261/1.717/2.050/2.545 | 0.260/1.827/2.108/2.769 |
| 200 | 0.937/1.084/1.308/1.996 | 0.811/0.926/1.006/1.281 | 0.919/1.071/1.356/1.792 | 0.797/0.910/1.027/1.258 | 1.097/15.619/18.683/20.670 | 1.063/14.529/17.133/21.981 |

| Divisions | V1 cancel + review + confirm | V1.1 direct replacement |
| ---: | --- | --- |
| 10 | 1.343/1.621/1.621/1.644 | 1.386/1.667/1.667/1.813 |
| 50 | 1.695/2.204/2.582/6.591 | 1.528/1.740/1.933/2.761 |
| 200 | 1.983/2.237/2.587/3.554 | 1.675/1.857/1.885/2.518 |

At 200 Divisions, 597,000 inbound visits drop to 2,000. The candidate examines the active local plans being replaced and preserves them until the new review succeeds.

## Mass transfers

The fixture adds one physical Corps headquarters for each country with eligible Divisions, named commanders and personnel. Each country attaches its selected roots in batches of up to 32 and then unassigns them. This paired workload calls the existing reviewed handoff API in each executable. It measures preserved same-superior transfer performance, with the new mixed-Corps Army allocation exercised by separate focused simulation tests. Review and admission capture the full command boundary. There is one membership revision per completed batch, with zero structural revision changes, pending handoffs or movement backlog. Physical units and administrative OOB records remain identical.

| Divisions | Transferred roots, including return | Commands / membership revisions | V1 preview | V1.1 preview | V1 admission | V1.1 admission | Peak MiB, V1 to V1.1 |
| ---: | ---: | ---: | --- | --- | --- | --- | ---: |
| 10 | 20 | 4 / 4 | 0.015/0.017/0.017/0.017 | 0.016/0.017/0.017/0.017 | 0.464/0.583/0.583/0.689 | 0.442/0.557/0.557/0.648 | 7.66 to 3.33 |
| 50 | 100 | 4 / 4 | 0.123/0.127/0.127/0.128 | 0.118/0.124/0.124/0.127 | 2.843/3.385/3.385/3.460 | 2.789/3.243/3.243/3.405 | 15.56 to 15.66 |
| 200 | 400 | 16 / 16 | 0.198/0.246/0.246/0.265 | 0.196/0.258/0.258/0.266 | 16.141/18.263/18.263/18.519 | 14.753/16.774/16.774/17.055 | 46.95 to 47.14 |

## Legacy replay and saves

Both baseline 10-Division checkpoints at tick 24 were produced by the V1 executable and read by the candidate through the ordinary codec and reconstructed indexes. The two checkpoint digests and 256-tick continuations match their corresponding baseline states. Every physical move was checked for adjacent entry, friendly control and capacity. V3 playable traces match byte for byte for 600 ticks plus the initial state for each of three unchanged cases, 1,803 states total.

| Active checkpoint | Canonical bytes | Save bytes | Final BLAKE3 authority digest |
| --- | ---: | ---: | --- |
| march | 171,569 | 171,843 | `dc30f7d7307c92a10791727ef0a5a81a722c63bec3441189376f8a7410bad021` |
| exact | 172,177 | 172,451 | `76964bfe6398acf71e9f4e8067989c381fcd72baa9484d3a78b33eececb77e3e` |

| V3 trace | SHA-256 |
| --- | --- |
| uncommanded | `e8bb9202e8d1ebacc73ed397489bfc090980cacb3206bc821a7cb5dfb3973e42` |
| hold | `c2b10dd6c879474bf4f6539ecf293e98ff6ddf2e0478c135e6ee6e029a26d708` |
| capture-and-hold | `d0e1e9e42e4d627210762097f17364f6576a012bf761a61f6b87860d07feda7b` |

## Commands and evidence

The original baseline scale run and checkpoints are in `E:\Project-Echelon\target\fm11\evidence`. The extended baseline, candidate profiles, legacy comparisons and process-memory logs are in `$env:TEMP\ech-fm11-93e9ec3\profiles`. Run the paired commands from the specified working trees. The candidate executable was built before app-only follow-up changes. Simulation sources were checked against its build time.

Initial baseline release compile from the detached baseline worktree and its original runner

```powershell
cargo build --offline --locked --release --target-dir ../d-build -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark
```

From the baseline worktree for the extended workload, then from the integrated root for the candidate

```powershell
$build = Join-Path $env:TEMP 'ech-fm11-93e9ec3\profile-build'
$profiles = Join-Path $env:TEMP 'ech-fm11-93e9ec3\profiles'
cargo +1.98.0 build --offline --locked --release --target-dir $build -p ech_sim --example formation_movement_benchmark
# Preserve the baseline binary before building integrated source.
Copy-Item -LiteralPath (Join-Path $build 'release\examples\formation_movement_benchmark.exe') -Destination (Join-Path $profiles 'baseline-formation-movement.exe')
# From the integrated root
cargo +1.98.0 build --offline --locked --release --target-dir $build -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark
```

Baseline extended and candidate profile runs used the same script flags with `-Replacement legacy` on the baseline and `-Replacement direct` on the candidate.

```powershell
& .\tools\formation_movement_profile.ps1 -Executable $exe -OutputDirectory $lanes
& .\tools\formation_movement_profile.ps1 -Executable $exe -OutputDirectory $choke -Divisions @(10,50,200) -SharedChoke -Ticks 400
& .\tools\formation_movement_profile.ps1 -Executable $exe -OutputDirectory $replacement -Divisions @(10,50,200) -Replacement direct -Ticks 320
& .\tools\formation_movement_profile.ps1 -Executable $exe -OutputDirectory $transfer -Divisions @(10,50,200) -MassTransfers
& .\tools\formation_movement_profile.ps1 -Executable $exe -OutputDirectory $large -Divisions @(400)
```

Legacy comparisons used the normal and exact benchmark adapters and the existing V3 replay harness.

```powershell
$old = 'E:\Project-Echelon\target\fm11\evidence'
$map = 'E:\Project-Echelon\map-generation\output\northern-italy-v3'
& $exe --divisions=10 --repeats=1 "--output=$profiles\candidate-legacy-march.json" "--read-checkpoint=$old\baseline-march.echsave"
& $exe --exact --divisions=10 --repeats=1 "--output=$profiles\candidate-legacy-exact.json" "--read-checkpoint=$old\baseline-exact.echsave"
& (Join-Path $build 'release\examples\v3_playable_benchmark.exe') --ticks=600 --repeats=3 "--assets=$map" "--output=$profiles\candidate-v3"
```

Focused destination-reservation unit tests ran before integration in the isolated performance worktree.

```powershell
cargo test --offline --locked --target-dir ../d-build -p ech_sim --lib destination_reservation -- --nocapture
```

Result 2 passed, 0 failed. They cover append and replacement, rejected movement, cancellation through engagement, defeat, save restoration, negative coordinates, stable shared-destination order and detection of index drift.

The independent review checked stable HQ/no-HQ wire compatibility, exclusivity of retained relocation owners across replace and queue, bounded deterministic handoff allocation and the reconstruction of both reservation maps. Only final waypoints are indexed as reservations. Intermediate waypoints obey live movement capacity and friendly control checks, and a later route can stall. See the [native evidence](formation-movement-v1-1-acceptance.md) for renderer measurements.
