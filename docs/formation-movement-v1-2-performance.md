# Project Echelon · Formation Movement V1.2 performance

[Player guide](formation-movement-v1-2.md) · [Acceptance and screenshots](formation-movement-v1-2-acceptance.md) · [Legacy comparison data](evidence/formation-movement-v1-2/legacy-comparison-final.json) · [Corridor measurements](evidence/formation-movement-v1-2/macro-corridor-probe.json)

The original release baseline was freshly built at `c9aca6f` before editing simulation code. The integrated candidate release was rebuilt after movement authority, hierarchical deployment, contact-index and hostile staging changes. Both used Rust 1.98.0 on the same Windows host with offline locked Cargo builds. Each workload used one unmeasured warmup and three measured repeats. I kept new native probes and builds out of the headless measurement windows. A pre-existing application session was open on this host. Treat times as paired observations on one machine.

All simulation time cells are **median / p95 / p99 / maximum in milliseconds**, reported as the median of the three per-repeat quantiles and highest observed maximum. Windows working-set peak was sampled around each whole worker at a requested 10 ms interval, including setup, command review, fixed ticks, save encoding and replay. Short workers can exit between samples. Explicit preview includes automatic facing for the player adapter. Admission independently revalidates. Route nodes reflect admitted proposal work. Inbound visits reflect the explicit preview. Simulation ticks exclude fixture creation, checkpoint coding and assertions. Renderer frame delivery is separate evidence.

The baseline exercises the original reviewed march interface. The candidate legacy adapter repeats that same interface. The candidate player adapter uses the new reviewed player command. Legacy and player run identical physical OOB, terrain and destination inputs. Player assemblies and physical arrival digests may differ intentionally. All repeats and restarts within each tested adapter are exact.

## Identical legacy continuation

After committing the last source changes at `8a843a3`, I rebuilt both examples and repeated the 21 legacy and 21 player workloads with `-Repeats 1` for functional comparison only. Each reproduced its own previously measured map fingerprint, outcome and final authority digest. I repeated the old checkpoint reads and the V3 trace with three repetitions. The resulting legacy comparison JSON was byte-identical to the linked report. These checks are separate from the three-repeat timing windows.

All **21 legacy workloads** match baseline map fingerprints, full deterministic outcome objects (route work, arrival digest, travel ticks and backlog), and final canonical authority digest. The measured contact-index improvement preserves each of these outcomes. Both 10-Division checkpoints written by the original baseline restored and continued exactly. The original three V3 playable cases match all 1,803 per-tick authority digests.

| V1.1 active checkpoint | Final authority BLAKE3 |
| --- | --- |
| march | `dc30f7d7307c92a10791727ef0a5a81a722c63bec3441189376f8a7410bad021` |
| exact | `76964bfe6398acf71e9f4e8067989c381fcd72baa9484d3a78b33eececb77e3e` |

| V3 trace | States | SHA-256 |
| --- | ---: | --- |
| uncommanded | 601 | `e8bb9202e8d1ebacc73ed397489bfc090980cacb3206bc821a7cb5dfb3973e42` |
| hold | 601 | `c2b10dd6c879474bf4f6539ecf293e98ff6ddf2e0478c135e6ee6e029a26d708` |
| capture-and-hold | 601 | `d0e1e9e42e4d627210762097f17364f6576a012bf761a61f6b87860d07feda7b` |

## Separate lanes

Nine physical manoeuvre Battalions and one physical HQ per Division. Both countries at scales above one. The fixed 24-hex approach includes hills and alternate ridge passages.

| Divisions | Searches, old to new | Nodes, old to new | Inbound visits, old to new | Peak backlog | Release tick, old to new | Peak MiB, old to new |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 3 to 3 | 439 to 366 | 0 to 0 | 10 | 208 to 178 | 7.13 to 5.61 |
| 10 | 26 to 26 | 4,146 to 3,500 | 0 to 0 | 100 | 214 to 190 | 8.70 to 8.82 |
| 50 | 126 to 126 | 20,486 to 17,340 | 0 to 0 | 500 | 214 to 200 | 18.46 to 19.32 |
| 100 | 250 to 250 | 40,850 to 34,600 | 0 to 0 | 1,000 | 214 to 200 | 32.39 to 30.75 |
| 200 | 500 to 500 | 81,700 to 69,200 | 0 to 0 | 2,000 | 214 to 200 | 58.08 to 57.62 |

| Divisions | V1.1 preview | V1.2 preview | V1.1 admission | V1.2 admission | V1.1 active tick | V1.2 active tick |
| ---: | --- | --- | --- | --- | --- | --- |
| 1 | 0.601/0.601/0.601/0.607 | 0.563/0.563/0.563/0.709 | 0.554/0.554/0.554/0.704 | 0.515/0.515/0.515/0.545 | 0.002/0.012/0.018/0.026 | 0.002/0.012/0.018/0.021 |
| 10 | 0.631/0.742/0.742/0.742 | 0.609/0.680/0.680/0.693 | 0.617/0.741/0.741/0.742 | 0.589/0.676/0.676/0.678 | 0.024/0.217/0.238/0.309 | 0.023/0.189/0.209/0.213 |
| 50 | 0.725/0.814/0.829/0.835 | 0.684/0.748/0.768/1.047 | 0.709/0.802/0.833/0.836 | 0.667/0.730/0.777/0.937 | 0.244/1.680/1.845/1.942 | 0.241/1.141/1.225/1.277 |
| 100 | 0.749/0.847/0.881/1.277 | 0.751/0.864/0.926/1.091 | 0.732/0.831/0.854/1.349 | 0.722/0.847/0.919/1.053 | 0.514/4.726/5.309/5.888 | 0.579/2.452/3.068/3.790 |
| 200 | 0.792/0.897/0.963/1.190 | 0.764/0.836/1.038/1.225 | 0.788/0.899/0.939/1.129 | 0.732/0.795/0.902/1.153 | 1.077/15.531/17.425/18.045 | 1.046/5.177/5.413/5.688 |

## Shared two-cell ridge passages

Same-country Division pairs share the same two-cell passage and retain distinct assembly anchors. The single-Division case crosses the passage alone.

| Divisions | Searches, old to new | Nodes, old to new | Inbound visits, old to new | Peak backlog | Release tick, old to new | Peak MiB, old to new |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 2 to 2 | 495 to 430 | 0 to 0 | 10 | 232 to 208 | 5.04 to 5.29 |
| 10 | 20 to 20 | 4,626 to 4,112 | 0 to 0 | 100 | 232 to 222 | 9.05 to 8.92 |
| 50 | 100 to 100 | 22,806 to 20,372 | 0 to 0 | 500 | 232 to 222 | 17.39 to 18.63 |
| 100 | 200 to 200 | 45,450 to 40,650 | 0 to 0 | 1,000 | 232 to 222 | 29.99 to 30.42 |
| 200 | 400 to 400 | 90,900 to 81,300 | 0 to 0 | 2,000 | 232 to 222 | 54.50 to 54.17 |

| Divisions | V1.1 preview | V1.2 preview | V1.1 admission | V1.2 admission | V1.1 active tick | V1.2 active tick |
| ---: | --- | --- | --- | --- | --- | --- |
| 1 | 0.710/0.710/0.710/0.717 | 0.679/0.679/0.679/0.813 | 0.669/0.669/0.669/0.706 | 0.650/0.650/0.650/0.686 | 0.002/0.012/0.015/0.034 | 0.002/0.012/0.015/0.019 |
| 10 | 0.709/0.844/0.844/0.872 | 0.722/0.830/0.830/0.853 | 0.702/0.851/0.851/0.912 | 0.710/0.829/0.829/0.834 | 0.031/0.179/0.236/0.266 | 0.040/0.164/0.204/0.236 |
| 50 | 0.788/0.905/0.931/1.045 | 0.790/0.898/1.121/1.191 | 0.775/0.896/0.952/1.226 | 0.788/0.897/1.071/1.166 | 0.249/1.387/1.865/1.978 | 0.317/0.937/1.203/1.274 |
| 100 | 0.827/0.978/0.990/1.212 | 0.846/0.959/0.975/1.518 | 0.827/0.957/0.986/1.186 | 0.823/0.928/0.961/1.429 | 0.525/3.926/5.307/5.564 | 0.710/1.937/2.567/3.674 |
| 200 | 0.881/1.029/1.127/1.373 | 0.866/0.989/1.118/1.380 | 0.858/0.996/1.106/1.365 | 0.850/0.946/1.123/1.244 | 1.253/12.221/17.639/20.012 | 1.507/4.394/5.596/7.001 |

## Rapid replacement while paused

All initial orders are admitted, then each command receives a new anchor two hexes farther along its lane, without advancing simulation. Both adapters use transactional replacement and preserve prior orders upon rejection.

| Divisions | Searches, old to new | Nodes, old to new | Inbound visits, old to new | Peak backlog | Release tick, old to new | Peak MiB, old to new |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 6 to 6 | 900 to 754 | 10 to 1 | 10 | 220 to 190 | 4.75 to 7.00 |
| 10 | 52 to 52 | 8,512 to 7,220 | 100 to 10 | 100 | 226 to 202 | 9.02 to 9.44 |
| 50 | 252 to 252 | 42,072 to 35,780 | 500 to 230 | 500 | 226 to 212 | 21.08 to 21.01 |
| 100 | 500 to 500 | 83,900 to 71,400 | 1,000 to 580 | 1,000 | 226 to 212 | 35.76 to 35.48 |
| 200 | 1,000 to 1,000 | 167,800 to 142,800 | 2,000 to 1,280 | 2,000 | 226 to 212 | 61.25 to 63.97 |

| Divisions | V1.1 preview | V1.2 preview | V1.1 admission | V1.2 admission | V1.1 active tick | V1.2 active tick |
| ---: | --- | --- | --- | --- | --- | --- |
| 1 | 0.613/0.613/0.613/0.615 | 0.562/0.562/0.562/0.585 | 0.593/0.603/0.603/0.608 | 0.540/0.553/0.553/0.556 | 0.002/0.013/0.017/0.021 | 0.002/0.011/0.017/0.019 |
| 10 | 0.647/0.747/0.790/0.913 | 0.637/0.695/0.764/0.825 | 0.651/0.742/0.793/0.802 | 0.624/0.704/0.725/0.820 | 0.026/0.214/0.231/0.260 | 0.027/0.197/0.218/0.275 |
| 50 | 0.747/0.843/0.877/0.986 | 0.717/0.799/0.821/1.033 | 0.731/0.840/0.871/1.069 | 0.701/0.777/0.841/1.012 | 0.247/1.728/1.921/2.103 | 0.244/1.165/1.218/1.248 |
| 100 | 0.784/0.887/0.911/1.131 | 0.743/0.829/0.850/1.033 | 0.765/0.868/0.888/0.924 | 0.724/0.796/0.842/0.905 | 0.513/4.618/5.298/5.951 | 0.507/2.406/2.558/2.857 |
| 200 | 0.817/0.936/1.071/1.326 | 0.772/0.869/1.017/1.140 | 0.804/0.935/1.010/1.202 | 0.748/0.830/1.019/1.218 | 1.082/14.913/18.101/19.874 | 1.049/5.159/5.484/5.946 |

Complete replacement includes the explicit preview and admission as one operation. At 200 commands the V1.2 p99 is 0.018 ms above baseline. The median, p95 and maximum are lower, and all routes release earlier.

| Divisions | V1.1 complete replacement | V1.2 complete replacement |
| ---: | --- | --- |
| 1 | 1.217/1.217/1.217/1.220 | 1.116/1.116/1.116/1.133 |
| 10 | 1.334/1.591/1.591/1.593 | 1.271/1.449/1.449/1.490 |
| 50 | 1.522/1.717/1.786/2.055 | 1.444/1.594/1.702/2.046 |
| 100 | 1.572/1.773/1.798/1.841 | 1.503/1.634/1.684/1.826 |
| 200 | 1.690/1.930/2.105/2.322 | 1.559/1.731/2.123/2.251 |

## Mixed 5,000–20,000-unit workloads

Each case contains exactly 200 active Divisions (2,000 marching physical units) on the standard lanes. The additional complete Divisions begin idle in compact, separate friendly cells, with actual legal OOB, occupancy and physical HQs. Replay checks every background unit stays at its original coordinate. This is a mixed-roster stress workload. Simultaneous activity by all 20,000 units and full Free Play economic/personnel/supply workloads at that scale are unmeasured.

| Total members | V1.1 active tick | V1.2 legacy active tick (same route) | V1.2 player active tick | V1.1 / legacy / player peak MiB |
| ---: | --- | --- | --- | --- |
| 5,000 | 1.132/44.537/48.956/65.245 | 1.087/5.526/5.859/8.029 | 1.086/5.459/5.913/8.199 | 78.30 / 77.54 / 76.72 |
| 10,000 | 1.296/101.171/111.310/125.746 | 1.079/5.611/5.948/14.257 | 1.090/5.662/6.420/17.465 | 109.40 / 109.56 / 109.79 |
| 20,000 | 1.346/192.799/221.330/256.495 | 1.083/5.738/6.216/27.597 | 1.078/5.750/6.083/27.151 | 174.29 / 174.26 / 174.30 |

| Total members | V1.1 preview | V1.2 player preview | V1.1 admission | V1.2 player admission |
| ---: | --- | --- | --- | --- |
| 5,000 | 0.829/0.934/0.954/1.135 | 0.771/0.842/0.867/1.347 | 0.809/0.917/0.953/1.213 | 0.745/0.812/0.834/1.369 |
| 10,000 | 0.875/0.976/1.114/1.395 | 0.813/0.958/1.150/1.569 | 0.852/0.995/1.132/1.391 | 0.786/0.933/1.115/2.540 |
| 20,000 | 0.931/1.044/1.083/1.547 | 0.826/0.915/1.009/1.172 | 0.910/1.019/1.067/1.699 | 0.794/0.865/0.892/1.114 |

All mixed legacy versions perform exactly 81,700 proposal route nodes (500 searches), zero matching inbound reservations, zero fixed-tick route searches, peak backlog 2,000 and release at tick 214. The player adapter performs 69,200 proposal route nodes (500 searches), zero matching inbound reservations, zero fixed-tick route searches, peak backlog 2,000 and release at tick 200. Every admitted physical member arrives. Ending backlog is zero.

### Measured contact index improvement

The initial 20,000-member baseline’s p95 was 192.799 ms, although median was only 1.346 ms. Each actual unit entry decremented six contact-neighbour counters, then scanned the entire contact map to retain positive entries. V1.2 removes empty entries at the six updated keys. The identical legacy command now has p95 5.738 ms, a ~33.6× decrease with identical route work, authoritative replay, arrivals and release tick. The physical entry remains exact, capacity-checked microhex movement. The focused contact test verifies six changed local keys and complete index equality in a 2,000-distant-unit fixture with overlapping local and faction-separated contributors.

## Mass transfer regression

Idle Divisions with named personnel and physical HQs attach and return in batches of up to 32 to an existing physical Corps for each faction. Each transition uses ordinary reviewed handoff. All authority, physical units, administrative OOBs, membership revisions, pending/active backlog and outcomes match the original.

| Divisions | Old review | V1.2 review | Old admission | V1.2 admission | Old to new peak MiB |
| ---: | --- | --- | --- | --- | ---: |
| 10 | 0.016/0.017/0.017/0.017 | 0.016/0.018/0.018/0.020 | 0.498/0.681/0.681/0.734 | 0.497/0.655/0.655/0.670 | 6.91 to 2.56 |
| 50 | 0.119/0.129/0.129/0.132 | 0.140/0.155/0.155/0.160 | 2.545/3.084/3.084/3.111 | 2.764/3.249/3.249/3.413 | 15.48 to 15.49 |
| 200 | 0.194/0.229/0.229/0.241 | 0.197/0.265/0.265/0.306 | 14.530/16.538/16.538/16.578 | 14.774/15.941/15.941/19.487 | 46.84 to 46.83 |

## Macro corridor investigation

The existing shared approach settles exact weighted microhex routes from the complete friendly assembly to grouped origins. The standalone synthetic analytical probe reproduced measured shared node counts exactly for lanes, choke and replacement. Using the synthetic radius-four integer parent algorithm and adjacent traversable micro cells, it built a macro connectivity graph, found shortest coarse corridors, and reran the same directed, elevation/terrain-weighted micro A* inside each corridor. It compared every approach origin’s exact cost and stable route path. The probe excludes macro graph construction and caching cost, which makes its node-work comparison optimistic. This is a synthetic navigation experiment and does not apply the synthetic partition to imported V3.

| Fixture | Unrestricted shared micro nodes | Strict corridor micro nodes | Unreachable origins / changed costs | Buffered corridor micro nodes | Added macro BFS nodes |
| --- | ---: | ---: | ---: | ---: | ---: |
| lanes | 57,200 | 40,471 | 540 / 1,226 | 57,186 | 2,632 |
| choke | 73,300 | 47,225 | 870 / 386 | 72,846 | 3,693 |
| rapid replacement | 118,800 | 83,183 | 1,080 / 2,480 | 118,755 | 5,264 |
| army 480 | 2,480 | 2,034 | 0 / 0 | 2,452 | 150 |

Strict coarse corridors changed physical routing or removed valid access for the lane and choke workloads. Adding one macro buffer recovered every measured micro route/cost and all origins, but coarse search visits exceeded the saved micro node count. On the open 480-member Army fixture, the strict corridor preserved all 480 exact paths, saving 446 shared micro nodes, or 296 node visits after adding 150 macro visits. Against 27,440 measured complete proposal nodes (the existing shared approach and 13 local directed fields, with zero exact fallbacks), this is only ~1.08% optimistic total node-work reduction before graph construction or invalidation. Keep the established exact shared micro routing. These measurements do not justify another routing authority or persistent macrograph.

## Independent actual Free Play authority test

The opt-in release integration tests operate through public country command APIs on the existing Northern Italy V3 assets. For both factions the prior formation march protected four routine front-duty members. V1.2 accepted reviewed release, moved 10/10 actual members including HQ, preserved administrative OOB and line geometry, retained the arrival hold for 32 further ticks and accepted a repeated destination without another consequential-duty review. Wrong-country and faction-only submissions, forged release review and stale reviews after newer individual orders are rejected with unchanged authority.

The hostile test selected the existing opposing Battalion at `(1,2)`, admitted a new Division point advance through the reviewed country command, retained the existing objective and limited exploitation policy, and advanced through a real combat into a secured objective. The original immediate offensive start cleared initial frontline travel and left all units waiting. The staging fix transfers already-validated approach routes into the existing offensive safety authority. The final test restored at admission, tick 48 and first contact and checked exact authority every tick across 600 ticks. Explicit hostile preview/admission and fixed-tick median/p95/p99/max ms were 2.012/2.168/2.168/2.168, 2.184/2.186/2.186/2.186, and 0.040/0.573/0.775/2.506 respectively. It completed Secured with Side A control. This timing snapshot predates the final hostile-admission guards, removal of a redundant successful objective preview and the reviewed transition from an existing march into a point order. The separate final release tests exercise the integrated build. Likewise, the last restoration of the legacy 64-participant and 16-group bounds has no effect on these 10-unit, three-group legacy performance fixtures.

| Case | Final authority digest |
| --- | --- |
| Side A reviewed friendly movement and repeat | `18dddfc06559de3b818649a5dc549231092a93d4b8e88f077fbd983218be43c3` |
| Side B reviewed friendly movement and repeat | `f5525b41c2b21346077002c2543b8ea9ea50986fd2b28cfe5e99a75b42adb7b2` |
| V3 hostile point advance | `807f1494625869564b3978a560db7585be7d84a92d2d046e6ff992c0138fd099` |

## Release frame delivery

The Windows x86-64 host exposed 24 logical processors. I used the pre-change V1.1 release before implementation and the final V1.2 release after tests and compilation stopped. Both opened `march-two` with two active Divisions on the unchanged V3 map. This keeps the same starting orders and exercises movement presentation. A separate V1.2 run opened `march-release` to measure the new duty review. Its timings are outside the paired comparison.

Each 1920 × 1080 FIFO window at scale 1.0 warmed up for five seconds. The existing benchmark captured 240 frames covering the initial view, camera pan, OOB filter changes and speed four. The columns are nearest-rank median / p95 / p99 / maximum in milliseconds. The interval is elapsed time between frames. The schedule covers First through Last in Bevy's main world. Neither measures display latency. Tick counts depend on elapsed wall time.

| Session | Frame interval | Schedule | Ticks | Peak backlog |
| --- | --- | --- | ---: | ---: |
| V1.1 A | 6.312 / 8.549 / 11.104 / 13.468 | 5.264 / 7.226 / 8.877 / 11.097 | 11 | 0 |
| V1.1 B | 6.329 / 7.908 / 9.852 / 12.678 | 4.49 / 6.485 / 8.285 / 9.856 | 12 | 0 |
| V1.1 C | 6.414 / 9.901 / 11.926 / 16.515 | 4.552 / 8.15 / 10.082 / 11.306 | 11 | 0 |
| V1.2 A | 6.25 / 7.036 / 8.005 / 10.926 | 3.95 / 5.168 / 5.763 / 8.347 | 12 | 0 |
| V1.2 B | 6.28 / 7.144 / 8.025 / 11.587 | 3.898 / 4.959 / 5.968 / 8.99 | 12 | 0 |
| V1.2 C | 6.267 / 7.057 / 7.733 / 11.797 | 3.886 / 5.137 / 5.646 / 9.328 | 11 | 0 |
| V1.2 duty review | 6.221 / 7.055 / 7.792 / 11.343 | 3.845 / 5.054 / 7.135 / 8.209 | 12 | 0 |

Taking the median across the three runs for each version, the typical frame interval was 6.329 ms in V1.1 and 6.267 ms in V1.2. The corresponding p95 values were 8.549 and 7.057 ms. Median schedule time was 4.552 and 3.898 ms. No run accumulated a tick backlog. These short samples describe this host. They cannot establish performance on low-spec hardware.

To repeat, preserve the two release executables as `v11.exe` and `v12.exe` under a fresh temporary root, set the V3 environment from the acceptance report and run the following in a fresh PowerShell process.

```powershell
$failed=0
foreach ($case in 'v11-a','v11-b','v11-c','v12-a','v12-b','v12-c','v12-duty') {
    $exe=$case.Split('-')[0]
    $dir="$root/frames-$case"
    $env:ECH_SAVE_DIRECTORY="$dir-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
    $env:ECH_STRATEGIC_WIDTH='1920'
    New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    $env:ECH_TIMING_AUTOSTART='1'
    $env:ECH_ROOM_BENCH='1'
    $env:ECH_FREE_PLAY_SIDE='A'
    $env:ECH_TIMING_CAPTURE=$dir
    $env:ECH_FRONTAGE_REVIEW=if ($case -eq 'v12-duty') {'march-release'} else {'march-two'}
    & "$root/$exe.exe" --scenario=free-play --faction=A *> "$dir.log"
    "frames $case $LASTEXITCODE"
    if ($LASTEXITCODE) { $failed++; Get-Content "$dir.log" | Select-Object -Last 6 }
}
exit $failed
```

## Reproduction

The final three-test V3 release run also checked the transition from a completed march to a hostile objective. The fresh point case measured 1.964/2.147/2.147/2.147 ms for preview, 2.138/2.149/2.149/2.149 ms for admission and 0.044/0.575/0.764/2.531 ms for ticks. The preview and admission samples are three repeated orders on identical initial states. Treat their tails as sample maxima.

Use separate worktrees and output directories. The original release uses `c9aca6f`. For the mixed roster, `e48224d` contains the measured fixture extension on the same V1.1 simulation. It adds idle Divisions and verifies that none of them move. All other candidate results use the integrated V1.2 implementation. Preserve each executable before rebuilding. Use `crates/ech_sim/examples/formation_movement_benchmark.rs` in each checkout and run the V1.2 profiler wrapper against each executable. Set `$candidate` to `$true` for the new player command and `$false` for original and legacy commands. The V1.2 `--player` flag is optional.

```powershell
$env:RUSTUP_TOOLCHAIN='1.98.0'
$env:CARGO_NET_OFFLINE='true'
cargo build --offline --locked --release --target-dir $build -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark
# Integrated candidate also builds the independent test executable
cargo build --offline --locked --release --target-dir $build -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark --test formation_movement_v12
& ./tools/formation_movement_profile.ps1 -Executable $exe -OutputDirectory $lanes -Player:$candidate
& ./tools/formation_movement_profile.ps1 -Executable $exe -OutputDirectory $choke -Player:$candidate -SharedChoke -Ticks 400
& ./tools/formation_movement_profile.ps1 -Executable $exe -OutputDirectory $replacement -Player:$candidate -Replacement direct -Ticks 320
& ./tools/formation_movement_profile.ps1 -Executable $exe -OutputDirectory $transfer -Divisions @(10,50,200) -MassTransfers
foreach ($total in @(500,1000,2000)) {
    & ./tools/formation_movement_profile.ps1 -Executable $exe -OutputDirectory (Join-Path $profiles "mixed-$total") -Divisions @(200) -TotalDivisions $total -Player:$candidate
}
& $baselineExe --divisions=10 --repeats=1 "--output=$profiles/baseline-march.json" "--write-checkpoint=$profiles/march.echsave"
& $baselineExe --exact --divisions=10 --repeats=1 "--output=$profiles/baseline-exact.json" "--write-checkpoint=$profiles/exact.echsave"
& $legacyExe --divisions=10 --repeats=1 "--output=$profiles/legacy-march.json" "--read-checkpoint=$profiles/march.echsave"
& $legacyExe --exact --divisions=10 --repeats=1 "--output=$profiles/legacy-exact.json" "--read-checkpoint=$profiles/exact.echsave"
& $v3Exe --ticks=600 --repeats=3 "--assets=$assets" "--output=$profiles/v3"
$env:ECH_V3_ASSET_DIR=$assets
$test=Get-ChildItem "$build/release/deps" -Filter "formation_movement_v12-*.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
& $test.FullName --ignored --nocapture --test-threads=1
```

The local raw evidence is at `$env:TEMP/ech-fm12-c9aca6f/evidence`, with `baseline`, `candidate-legacy`, `candidate-final`, `comparison-final.txt`, `legacy-comparison-final.json`, `macro-corridor-probe.json`, `independent-v3-final.txt` and the exact final paired command script `profile-final.ps1`. Baseline old executables and checkpoints are retained there. No source assets were regenerated or substituted. The actual V3 asset directory was `E:/Project-Echelon/map-generation/output/northern-italy-v3`.
