# Project Echelon · Operational AI V3 verification

## Independent installed-map acceptance

All seven tests passed in a direct run of the final `operational_ai_v3` debug executable. The test process took 65 seconds. Two worker processes started from the same tick-103 save with a live mission-owned route, reproduced the checkpoint bytes and matched all 121 per-tick authority digests through tick 223.

- Mission admission rejected stale geometry, a mismatched mission kind, the Army as mission owner, a tampered preview, a duplicate duty and an actor from the other country. Release rejected a stale revision and preserved an admitted manual movement intent. The Army roster, child scope identities and administrative parentage were checked across assignment and release.
- The northern review retained 23 open primary edges and admitted a separate 12-edge anchored open mission. The independent mission's participants stayed outside the primary Corps roster.
- The first Milan pocket contained two vacant B-controlled cells. Both changed to A control through movement owned by the explicit reduction mission. Completion removed its active routes. In the separate contested opening, B Battalion 2042 entered the bridge by tick 197 through an admitted direct approach. Three B Division battles occurred near the bridge. Reconnection completed the pocket mission with the original primary identity and Army child scopes intact.
- At Milan tick 384, the manual review reproduced one of four objectives held, 25 ready, zero moving or engaged, two capacity blocks, and typed failed-contact and frontage-gap evidence. The explicit recovery command sent Battalion 1027 towards (6, −6) around the full cell at (6, −5). It retained the fixed objectives and prior failed-contact history. Foreign and repeated submissions preserved the authority digest.

## Paired headless profiles

The baseline is `8f086614c5d7fb2250bbaf495915d0c188cfa646`, the V2.1 merge tree. The release harness and the candidate use the same installed Northern Italy V3 package, with content fingerprint `66b8c2e34020a8f806e2135bbdd0a781c66697f45afc42235e1343fe0a564f33`, and Rust 1.98.0 on Windows x86-64. The baseline worktree includes the same test-only tail instrumentation as the candidate. Stage timing excludes fixture setup, authority hashing, quantile calculations, and the diagnostic snapshot taken after each tick. Each profile pools three timed replays following an untimed reference that contributes a canonical digest at every tick. All timed replays finish equal to their reference.

The final candidate and V2.1 baseline ran consecutively in one quiet window. Each workload starts at the same tick and ends at 384. The scaling cases issue one, three or five fronts in one world, with the same opposing orders. AI-A and AI-B retain the V2 national policy for the paired comparison. Two earlier runs of the instrumented baseline give an indication of timing variation. [V2.1 measurement method and historical traces](operational-ai-v2.1-stabilisation.md#release-measurements)

| Case | Timed ticks | V2.1 median / p95 / p99 / max, ms | Candidate median / p95 / p99 / max, ms | Searches | Visited nodes, V2.1 → candidate |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fronts-1 | 1,152 | 0.006 / 0.866 / 1.740 / 2.635 | 0.006 / 0.879 / 1.761 / 2.643 | 218 | 3,865 → 3,854 |
| Fronts-3 | 1,152 | 0.376 / 4.442 / 6.374 / 8.376 | 0.387 / 4.379 / 6.244 / 7.561 | 1,245 | 19,485 → 17,402 |
| Fronts-5 | 1,152 | 1.083 / 6.434 / 8.181 / 11.122 | 1.116 / 6.403 / 8.353 / 10.640 | 1,767 | 28,801 → 23,925 |
| Milan | 1,140 | 1.311 / 5.360 / 7.769 / 8.695 | 1.336 / 4.974 / 7.164 / 8.776 | 975 | 15,147 → 10,961 |
| Rejoin | 846 | 1.713 / 7.069 / 12.781 / 28.041 | 1.729 / 6.055 / 11.044 / 14.545 | 649 | 34,720 → 5,368 |
| Breakthrough | 864 | 0.021 / 0.520 / 4.761 / 9.745 | 0.022 / 0.520 / 1.654 / 1.809 | 179 | 11,826 → 3,270 |
| AI-B | 1,152 | 0.890 / 3.571 / 8.425 / 23.618 | 0.906 / 3.047 / 4.017 / 4.446 | 906 | 41,279 → 8,022 |
| AI-A | 1,152 | 1.070 / 3.214 / 5.055 / 10.729 | 1.089 / 3.167 / 4.142 / 5.306 | 899 | 19,382 → 8,629 |

All eight candidate BLAKE3 traces matched both the paired run and the documented V2.1 traces. Visited movement nodes were the only reported work-counter change. Rejoin retained 72 topology rebuilds, one split, one merge and 649 searches. Single-destination searches now stop when the cheapest destination is settled. The route regression compares ordinary movement, projected advance and friendly routes against the full search, including tied predecessors on negative coordinates. In the paired run Milan and Rejoin have slightly higher medians, while their p95 and p99 times fall. Five fronts shows a higher median and p99.

Baseline Rejoin ticks 154 and 182 dominated all three baseline runs. In the paired baseline the worst sample was tick 182 at 28.04 ms, including 19.10 ms of movement from six searches and 8,588 nodes. The earlier runs had 28.95 and 30.92 ms maxima. Both suspect ticks leave the candidate's eight slowest samples. Tick 271 becomes the worst at 14.54 ms, with 11.33 ms of topology, three projections and 640 candidate paths. Its three searches visit 22 nodes. The merge at tick 197 has an 8.64 ms topology sample and a 12.07 ms total. Topology projection remains the largest observed headless Rejoin cost after the movement change.

Windows `PeakWorkingSet64`, sampled every 20 ms, reported 31.54 → 32.06 MiB for the paired harness and 45.52 → 45.61 MiB for the legacy example. These figures include the test process and installed map data. Sampling can miss short peaks. The new-workload harness peaked at 24.97 MiB. The native release analysis uses its own frame timing and records the number of simulation ticks the frame loop delivered.

## V3 workloads

The V3 national opening assigns three available formations to one Corps, keeps one Division independent for eligible secondary duties, and retains the formation reserve. Original AI review openings retain their V2 policy and two-Corps organisation. The V3 measurements use separate admitted command streams and their own authority traces. Each timed repeat reached equal authority to its own untimed reference.

| Case | Timed ticks | Median / p95 / p99 / max, ms | Ticks with active missions / routes | Peak missions | Searches / nodes | National reviews / submissions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Reduce | 846 | 1.335 / 5.840 / 7.905 / 9.501 | 83 / 83 | 1 | 656 / 9,102 | 0 / 0 |
| Contested rejoin | 846 | 1.818 / 5.921 / 10.774 / 12.305 | 94 / 94 | 1 | 671 / 6,904 | 0 / 0 |
| Two simultaneous pockets | 885 | 1.868 / 5.069 / 7.768 / 8.744 | 295 / 135 | 2 | 775 / 11,912 | 0 / 0 |
| Adaptive AI A | 1,152 | 0.819 / 2.772 / 4.000 / 5.141 | 274 / 117 | 1 | 606 / 8,793 | 38 / 9 |
| Adaptive AI B | 1,152 | 0.438 / 2.656 / 3.852 / 5.644 | 306 / 72 | 1 | 478 / 6,256 | 36 / 9 |

Mission activity and work counts are per replay. The dual-pocket profile starts at tick 89 with two independently owned missions. It has 236 ticks with live battles and 32 topology rebuilds, including one split. Contested rejoin includes one merge, 72 rebuilds, and 167 ticks with live battles. These are case-specific observations.

<details>
<summary>V3 BLAKE3 authority traces</summary>

```text
V3-Reduce e4ae587579bb46fa821268463a113e76e7dd173db9b89181ae79be6029177d16
V3-Rejoin 373cadd5b9a0958d0f386cfe614b3030573e85bcd11f71344c886a3f0ac32d6a
V3-Dual 21840e561533f8e1cb8e00469e4b08b939bdb0809ac98e0fa7684c12b45b3e16
V3-AI-A 3186397ad57b50152cdfba71b5db412bca7ea1f829171cb11584c957475893c0
V3-AI-B 95dc599a0c7711618f9e458982deaeea22f24a2fc113dda2089ad5a3ea667f7a
```

</details>

## Legacy playable scenarios

All three 601-entry authority files matched byte for byte. Tick-20 checkpoint size matched in every case, including Hold at 53,767 bytes. Every run verified its checkpoint reload and repeated continuation. The timed candidate legacy example preceded the final membership guard for active missions. These legacy fixtures have no active missions. A separate final-source release build repeated all three benchmarks and verified the files against the baseline by SHA-256. The paired stage run used the final code.

| Case | Ongoing tick median / p95, V2.1 → candidate, µs | Visited nodes, V2.1 → candidate |
| --- | ---: | ---: |
| Uncommanded | 7.2 / 915.9 → 6.3 / 40.4 | 12,934 → 250 |
| Hold | 185.6 / 3,704.8 → 153.2 / 364.9 | 26,879 → 553 |
| Capture and Hold | 11.3 / 190.9 → 10.2 / 134.9 | 13,072 → 558 |

## Reproduction

Set the installed map path and an isolated build directory in each worktree. The baseline adds the shared `TickSample` and `report_tail` instrumentation to V2.1's `frontage_profile.rs`. The candidate also includes the V3 cases and their mission counters. Preserve the compiled baseline executable before building the candidate. Build and time each binary without overlapping compilation or other benchmark processes.

```powershell
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:CARGO_TARGET_DIR='E:/Project-Echelon/target/ai3/profiles'
cargo test --offline --locked --release -p ech_sim --lib --no-run
cargo build --offline --locked --release -p ech_sim --example v3_playable_benchmark
```

Use the name of the test executable printed by Cargo. Repeat with the separately compiled candidate. Point each legacy run at its own output directory.

```powershell
& $profileExe free_play_frontage_ --ignored --nocapture --test-threads=1 --skip free_play_frontage_v3
& $legacyBenchmarkExe --ticks=600 --repeats=3 "--output=$legacyOutput"
& $candidateProfileExe free_play_frontage_v3 --ignored --nocapture --test-threads=1
```

For installed-map acceptance, use the `operational_ai_v3` debug integration test executable printed by `cargo test --workspace --all-targets`. The test worker is invoked twice by its parent with independent map loads and separate trace output. Each worker writes one canonical authority digest per tick from the same active-mission disk checkpoint, and the parent compares all entries with its own uninterrupted continuation.

```powershell
$env:ECH_TEST_ARTIFACT_DIRECTORY='E:/Project-Echelon/target/ai3/headless-candidate/test-artifacts'
$debugAcceptanceExe='E:/Project-Echelon/target/v21/build/debug/deps/operational_ai_v3-6caaadc0760efddb.exe'
& $debugAcceptanceExe --ignored --nocapture --test-threads=1 --skip active_pocket_mission_replay_worker
```
