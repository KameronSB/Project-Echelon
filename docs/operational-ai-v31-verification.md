# Operational AI V3.1 verification

## Release simulation profiles

The reference source is `98db93279f30330aac087bc13bd3e9d2d96aafd0`.
Both source trees use the same installed Northern Italy V3 map, lockfile and
Rust 1.98.0 on Windows x86-64. The installed `northern_italy.echmap` SHA-256 is
`3b308e27b27e0a1d53fa4faba0e823193668a3b7d89199a032aecc1dc12e891c`.
The reference tree adds the test-only workload, trace and general
work measurements from the candidate. Strength cache diagnostics and the two
new policy-4 games require the candidate.

The installed-map profile exercises 1, 3 and 5 admitted simultaneous
frontlines, Milan, Rejoin, Breakthrough, three independent mission setups and
both factions under policies 2 and 3. The candidate also plays policy 4 as
each faction with Balanced posture through tick 576. The synthetic load
adds 5 active fronts to a 1,025-unit world with 25 Corps and 12 to a
5,125-unit world with 125 Corps. The Regiments have three Battalions and
their own HQ. Each Corps also has a physical HQ. The forward pairs operate
through normal country commands and the remaining units start in distinct
friendly rear positions. These cases measure the larger world with a
specified number of active fronts.
The existing command-intelligence examples separately cover quiet manual
and Assisted formations at 1,000, 5,000, 10,000 and 20,000 units.

Each scenario runs three timed repeats from the same opening and one reference
that records the canonical digest at every tick, including its initial state.
The timed repeats must finish with the same authority as their reference.
The median, p95, p99 and maximum use nearest rank across all timed ticks.
The active subset counts ticks ending with a live battle or active movement
order. Per-tick CSVs capture activity, the movement and operational work
counters and end-of-tick reconciliation, HQ and commander work queues. The
candidate also reports retained observation work and queue occupancy. Cached
report lookup timings measure a batch of up to 16 current front owners
after each tick, outside the simulation interval. Every batch must leave the
strength work counters unchanged. The national AI stage includes due review
and any command admission, commander evaluation and strength observation
maintenance. On synthetic runs without controllers, this stage measures the
strength maintenance plus the empty national review check.

The Windows sampler reads process memory at roughly 20 ms intervals. Each
worker records sampled working set, Windows peak working set as reported
at sampling time, and sampled private bytes. These figures include the
fixture, diagnostics, map data and allocator. Serialized sizes and digests
are measured separately.

### Paired authority and work

The 15 common cases have identical authority at every recorded tick.
The CSVs also match on every existing per-tick work and backlog column.
The legacy V3 playable example matches all three 601-entry authority traces,
and the 12 workloads in the two command-intelligence examples match their
authority digests. The legacy trace hashes use SHA-256.

| Case | SHA-256 |
| --- | --- |
| Uncommanded | `e8bb9202e8d1ebacc73ed397489bfc090980cacb3206bc821a7cb5dfb3973e42` |
| Hold | `c2b10dd6c879474bf4f6539ecf293e98ff6ddf2e0478c135e6ee6e029a26d708` |
| Capture and hold | `d0e1e9e42e4d627210762097f17364f6576a012bf761a61f6b87860d07feda7b` |

The installed 1/3/5-front cases have live independent Division and Regiment
owners. Those echelons generate no retained strength reports. The installed
Milan, Rejoin, national and mission cases, and the authored Corps scale
cases, exercise report maintenance. The two scale cases each sustain
106 combat ticks and peak at five and twelve fighting sectors respectively.
The 125-Corps fixture preserves 180 movement searches and 20,109 search
nodes, of which 84 searches and 19,785 nodes occur at tick 1. The timed
maximum is at that tick in both revisions of the first pair.

### Paired tick timings and memory

The first pair ran reference then candidate. The reverse pair ran candidate
then reference. Each entry gives median / p95 / p99 / maximum in milliseconds
over three repeats, with reference on the left of the arrow.

| Case | First pair | Reverse pair |
| --- | --- | --- |
| AI A, policy 2 | 1.306 / 3.688 / 4.870 / 6.139 → 1.107 / 3.035 / 4.157 / 5.211 | 1.031 / 2.972 / 4.089 / 5.904 → 1.120 / 3.058 / 4.252 / 5.216 |
| AI B, policy 2 | 0.998 / 3.138 / 4.213 / 4.987 → 0.948 / 2.989 / 3.811 / 4.575 | 0.865 / 2.977 / 3.822 / 4.343 → 0.952 / 2.984 / 3.868 / 4.530 |
| Breakthrough | 0.023 / 0.522 / 1.653 / 1.813 → 0.021 / 0.504 / 1.685 / 1.731 | 0.021 / 0.507 / 1.624 / 1.794 → 0.025 / 0.522 / 1.657 / 1.781 |
| 1 installed front | 0.006 / 0.884 / 1.784 / 2.736 → 0.006 / 0.857 / 1.740 / 2.583 | 0.006 / 0.858 / 1.727 / 2.686 → 0.006 / 0.890 / 1.763 / 3.134 |
| 3 installed fronts | 0.394 / 4.456 / 6.535 / 7.848 → 0.380 / 4.368 / 6.432 / 7.702 | 0.383 / 4.304 / 6.148 / 7.564 → 0.381 / 4.466 / 6.366 / 7.639 |
| 5 installed fronts | 1.220 / 6.941 / 9.088 / 12.739 → 1.097 / 6.415 / 8.791 / 11.870 | 1.103 / 6.158 / 8.035 / 9.768 → 1.091 / 6.315 / 8.193 / 11.265 |
| Milan | 1.359 / 5.520 / 8.238 / 10.053 → 1.406 / 5.319 / 7.820 / 9.426 | 1.319 / 4.993 / 7.225 / 9.471 → 1.375 / 5.134 / 7.518 / 8.955 |
| Rejoin | 1.864 / 6.483 / 11.105 / 13.810 → 1.830 / 5.725 / 10.964 / 12.106 | 1.685 / 5.784 / 10.856 / 11.839 → 1.904 / 5.662 / 10.901 / 13.237 |
| 1,025 units, 5 synthetic fronts | 0.082 / 2.041 / 7.749 / 12.184 → 0.117 / 1.833 / 6.929 / 10.375 | 0.078 / 1.813 / 6.965 / 9.989 → 0.111 / 1.812 / 6.923 / 10.117 |
| 5,125 units, 12 synthetic fronts | 0.254 / 5.070 / 17.728 / 57.228 → 0.299 / 5.029 / 17.696 / 56.230 | 0.253 / 5.037 / 17.715 / 54.938 → 0.300 / 4.939 / 17.563 / 55.535 |
| AI A, policy 3 | 0.855 / 3.043 / 4.295 / 5.939 → 0.861 / 2.679 / 3.827 / 4.907 | 0.777 / 2.663 / 3.941 / 4.952 → 0.860 / 2.723 / 3.931 / 5.011 |
| AI B, policy 3 | 0.507 / 2.812 / 4.569 / 6.413 → 0.542 / 2.503 / 3.796 / 5.412 | 0.424 / 2.482 / 3.727 / 5.344 → 0.515 / 2.404 / 3.828 / 5.382 |
| Two pockets | 1.895 / 5.426 / 8.313 / 9.644 → 1.892 / 5.315 / 8.528 / 12.959 | 1.849 / 5.462 / 8.118 / 12.803 → 1.851 / 5.073 / 7.754 / 8.812 |
| Reduction | 1.388 / 6.455 / 9.043 / 11.613 → 1.403 / 6.399 / 8.811 / 11.989 | 1.337 / 5.954 / 8.095 / 9.398 → 1.361 / 6.055 / 7.912 / 9.803 |
| Contested rejoin | 2.117 / 7.131 / 12.031 / 14.036 → 1.876 / 6.119 / 11.091 / 12.461 | 1.826 / 6.159 / 10.816 / 12.239 → 1.876 / 6.226 / 11.668 / 13.100 |

In both pairs the active synthetic medians rise by 0.033–0.047 ms. Their
p95s stay flat or fall. Each p95 increase in the 15-case reverse comparison
is less than 4%. Isolated maxima and p99 changes go in both directions.
The separate 384-tick manual Army-attack example measures median / p95
of 39.4 / 1,176.5 µs before and 66.2 / 1,231.6 µs after in the first pair,
and 36.9 / 1,123.4 µs before and 67.1 / 1,211.7 µs after in reverse.
The quiet 20,000-unit Assisted settled median / p95 measures
20.5 / 22.1 → 18.9 / 20.5 µs and 19.3 / 22.8 → 18.9 / 20.3 µs.

| Process | First pair peak working set MiB | Reverse pair peak working set MiB |
| --- | --- | --- |
| Installed scenarios | 25.05 → 25.24 | 25.31 → 26.58 |
| Installed 1/3/5 fronts | 25.12 → 25.17 | 25.10 → 25.22 |
| Installed missions and policy 3 | 25.12 → 25.06 | 25.29 → 25.30 |
| Active synthetic Corps | 25.78 → 26.48 | 25.52 → 26.18 |
| Legacy playable example | 45.70 → 45.95 | 45.71 → 45.70 |
| Manual scale example | 72.42 → 73.34 | 72.46 → 72.52 |
| Assisted scale example | 92.98 → 94.11 | 92.76 → 93.35 |
| Policy 4 candidate worker | 25.27 | 25.24 |

The active synthetic process's sampled private peak rises from 18.93 to
19.91 MiB in the first pair and from 18.76 to 19.41 MiB in reverse. Small
working-set differences include the additional per-tick profile columns in
the candidate. Full active-tick quantiles, process private memory,
per-tick work and raw traces are in `target/ai31/perf/before-a`,
`after-a`, `before-b`, `after-b`, `comparison-a.md` and `comparison-b.md`.

### Strength work and national games

Counts represent one deterministic replay. Cell reads count distinct local
estimator cells per assessment. Unit reads count unique friendly Battalions
and roster nodes include traversed command records. Local checks count
opportunity estimates. National doctrine makes its own fresh assessments
during its scheduled reviews.

| Case | Display refreshes | Sector / cell / Battalion reads | Roster nodes / local checks | Peak due / ending due |
| --- | ---: | --- | --- | --- |
| Milan | 251 | 339 / 10,013 / 4,231 | 6,679 / 790 | 3 / 0 |
| Rejoin | 210 | 280 / 10,454 / 3,500 | 5,530 / 620 | 3 / 0 |
| Two pockets | 146 | 146 / 9,376 / 3,212 | 5,037 / 440 | 2 / 0 |
| 1,025 units, 25 Corps | 384 | 187 / 3,379 / 1,152 | 1,920 / 1 | 25 / 0 |
| 5,125 units, 125 Corps | 767 | 152 / 2,845 / 2,301 | 3,835 / 6 | 125 / 4 |
| Policy 4 AI A | 204 | 200 / 6,224 / 5,094 | 7,846 / 366 | 2 / 0 |
| Policy 4 AI B | 186 | 182 / 6,868 / 4,644 | 7,153 / 410 | 2 / 0 |

The scale runs service up to four reports per tick. After tick 48, the
largest end-of-tick queue is 6 at 25 Corps and 63 at 125 Corps. The
125-Corps workload services 767 of 768 possible refresh slots over 192
ticks and retains four due reports at the end. These measurements show
deferred refreshes under sustained pressure. The synthetic cache lookup
batches cover up to twelve front owners. The first candidate run measures
0.300 µs median and 0.400 µs p95 for the twelve-owner batch. The same
workload's strength-and-AI stage measures 17.0 µs median and 56.2 µs p95.

Policy 4 AI A spends 135 ticks in battles across the 576-tick run and makes
eight submissions in 73 reviews. AI B spends 56 ticks in battles and makes
nine submissions in 74 reviews. B's independently owned mission is active
for 498 ticks and has an active route for 72. Both runs preserve the same
authority across timed repeats. Their full-sequence BLAKE3 traces are
`5416d3220c88415ba9b14106a51a0ca0c82976646f04274097639c91aba32dd5` for AI A and
`a1e3bf064a6703092ab0cbdcba98beef9a62ae8a0b30568b20e077fc8953ad7c` for AI B.
Both authority files also match byte for byte across the two independent
profile processes.

| Policy 4 case | First pair median / p95 / p99 / max ms | Reverse pair median / p95 / p99 / max ms |
| --- | --- | --- |
| AI A | 0.247 / 2.466 / 3.705 / 4.700 | 0.247 / 2.436 / 3.588 / 4.654 |
| AI B | 0.084 / 1.823 / 3.905 / 6.517 | 0.083 / 1.827 / 3.835 / 5.689 |

## Save continuation

The baseline executable creates V10 manual Milan, V11 policy-2 games for
both AI countries and V12 policy-3 games for both AI countries. V10 and V11
are captured with an active battle and V12 with an active mission-owned route.
Each candidate worker starts in a fresh process, loads the real baseline
checkpoint against the installed map, checks byte-identical re-encoding and
compares the next 97 authoritative digests with the baseline's uninterrupted
advance.

The policy-4 test starts each country on Balanced and measures replay at a
pending national review, during a live battle or mission-owned route, and
after takeover.
Each checkpoint has an uninterrupted reference and two fresh-process
continuations. One worker also polls the strength display cache. The test
compares each authoritative tick, asserts that cache polling adds no
assessment work, checks both sides of the exclusive country command boundary
and verifies that takeover preserves admitted plans, missions and movement.

Both integration tests passed in 7.39 seconds. The five historical saves
re-encoded byte for byte and matched the 97 uninterrupted digests below.

| Historical checkpoint | Envelope | Compared ticks |
| --- | ---: | ---: |
| Manual Milan with an active battle | 10 | 49–145 |
| Policy 2, AI A | 11 | 88–184 |
| Policy 2, AI B | 11 | 137–233 |
| Policy 3, AI A | 12 | 112–208 |
| Policy 3, AI B | 12 | 80–176 |

Policy 4 reopened the pending reviews for both countries at tick 1. AI A
reopened an active battle at tick 127, and AI B an active mission route at
tick 80. The takeover checkpoints used those same ticks. All six checkpoints
matched 97 per-tick digests in each of two worker processes, including the
worker polling displayed strength. The logs and checkpoints are in
`target/ai31/perf/replay-results.log`, `checkpoints` and `replays`.

## Commands

Use Windows PowerShell and an installed Northern Italy V3 asset directory.
Compile with the same release settings in the two source trees using separate
target directories. Apply the shared profile and historical fixture changes
to a detached reference worktree before building. The reference copy omits
policy-4 profile cases, strength cache queries and the policy-4 replay test.
The [reference patch](../tools/operational_ai_v31_reference.patch) contains
only test and measurement code. The following commands prepare a fresh
reference checkout from the candidate repository root. Choose a new output
root if keeping earlier measurements.

```powershell
$repo=(Get-Location).Path
$root="$repo/target/ai31/perf"
$map="$repo/map-generation/output/northern-italy-v3"
$env:ECH_V3_ASSET_DIR=$map
git worktree add --detach "$root/reference" 98db93279f30330aac087bc13bd3e9d2d96aafd0
git -C "$root/reference" apply "$repo/tools/operational_ai_v31_reference.patch"
```

Run the build commands below once in `$root/reference` with
`$env:CARGO_TARGET_DIR="$root/before"` and once in `$repo` with
`$env:CARGO_TARGET_DIR="$root/after"`. Run subsequent commands from `$repo`.

```powershell
rustc -Vv
cargo test --offline --locked --release -p ech_sim --lib --test operational_ai_v31 --no-run
cargo build --offline --locked --release -p ech_sim --example v3_playable_benchmark --example intelligence_baseline --example intelligence_benchmark
```

The profile script launches and samples the release workers serially. Pass
the emitted unit test executable for each build. The commands below
reproduce the first pair. For the reverse pair, run the candidate first and
use the suffix `-b` for both output paths.

```powershell
$root='E:/Project-Echelon/target/ai31/perf'
$map='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$profile='release/deps/ech_sim-be43aa2053e5cef3.exe'
& ./tools/operational_ai_v31_profile.ps1 -BuildDirectory "$root/before" -OutputDirectory "$root/before-a" -MapDirectory $map -ProfileExecutable "$root/before/$profile"
& ./tools/operational_ai_v31_profile.ps1 -BuildDirectory "$root/after" -OutputDirectory "$root/after-a" -MapDirectory $map -ProfileExecutable "$root/after/$profile" -IncludeV31
```

The script invokes the legacy example as
`v3_playable_benchmark.exe --ticks=600 --repeats=3 --output=<run-output>/legacy`
and passes separate JSON paths to `intelligence_baseline.exe` and
`intelligence_benchmark.exe`. Use a fresh output directory for a repeat.
Compare the common per-tick `*.digests` and legacy
`*-authority-digests.json` files byte-for-byte.

Set `ECH_V31_LEGACY_CHECKPOINTS` to a shared artifact directory. Using the
baseline test executable, run `--ignored --exact capture_historical_free_play_checkpoints --nocapture --test-threads=1`.
Using the candidate, run the continuation tests with the worker and baseline
generator excluded. Set `ECH_TEST_ARTIFACT_DIRECTORY` for candidate checkpoint
output.

```powershell
$env:ECH_V3_ASSET_DIR=$map
$env:ECH_V31_LEGACY_CHECKPOINTS="$root/checkpoints"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/replays"
$replay='release/deps/operational_ai_v31-50c06e54d2aaa7f1.exe'
& "$root/before/$replay" --ignored --exact capture_historical_free_play_checkpoints --nocapture --test-threads=1
& "$root/after/$replay" --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
```
