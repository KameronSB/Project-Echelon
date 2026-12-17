# Project Echelon · Operational AI V3.1 acceptance

The base is `98db93279f30330aac087bc13bd3e9d2d96aafd0`. Local main,
origin/main and the remote main ref agreed before work. The development
branch is `Operational-AI-V3.1-Combat-Intelligence`. No merge into main.
See the [player guide and screenshots](operational-ai-v31.md), the
[simulation and replay results](operational-ai-v31-verification.md) and
the [save contract](save-load-v1.md#force-posture-extension).

## Who worked on it

Four specialist launches requested `gpt-6.2-sol` with `high` reasoning.
The available-model catalogue listed this combination and all requests
were accepted. The live status interface did not independently expose
the effective backend or reasoning effort. No fallback was reported.
The team completed read-only audits before editing, agreed on interfaces,
used separate detached worktrees and build targets, and did no nested
delegation. The lead integrated and reviewed the changes on the named
development branch. The fifth detached tree held the reference build.

| Contributor | Responsibility |
| --- | --- |
| A | Integer Army and Corps evidence, contact sampling, deduplication, readiness, protected duties, reserves, refresh budget and tests |
| B | National policy 4, configurable doctrine, objective and supply admission, retention, recovery, independent containment and critical relief |
| C | OOB, commander shelf, Operations pages, map navigation, posture input, review browser and native pointer routes |
| D | Independent code review, historical checkpoint workers, scale and active-front workloads, paired release profiling and verification report |
| Lead | Architecture, shared estimator and scheduling integration, local command ownership, commander review, V13 serialization, six Free Play setups, posture trials, save compatibility, native acceptance and publication |

## What changed in play

The comparison uses the same installed map with a passive human. Over
the first 384 ticks policy 3 A first entered combat at 57 and fought
for 158 ticks. Balanced policy 4 A first entered combat at 127 and
fought for 135 ticks. B first fought at 96 and fought for 56 ticks under
both policies. Existing policy versions keep their traces. New national
and explicit local postures intentionally change decisions and the save
envelope.

Eight 576-tick trials exercised the actual national controller. The table
gives first launch / first battle. A dash means no battle during the trial.

| Country | Preservation | Defensive | Balanced | Offensive |
| --- | ---: | ---: | ---: | ---: |
| A | 127 / – | 127 / – | 103 / 127 | 103 / 121 |
| B | 23 / – | 23 / – | 23 / 96 | 23 / 96 |

All trials kept country control and submitted at most one command per
review with zero rejected submissions. The two more cautious postures
can pursue an admissible corridor without entering combat. B assigned an
independent containment mission at 79 under Balanced and Offensive.
One passive opening does not establish win rates. The six playable
reviews also test a disadvantage with a local opening, a transferred
Division arriving over time, changing observation, a held Corps and an
executable objective.

## Verification

The final runs used Windows x86-64, Rust 1.98.0, the pinned workspace
lockfile and the installed V3 package. The reference measurements used
a quiet build window. They precede the additional Windows setup hash
compatibility check, which only affects save identity. The independent
review covered the integrated simulation and later acceptance changes.

| Check | Result |
| --- | --- |
| Workspace formatting and direct included files | Passed, 39 included files |
| Workspace check, all targets | Passed |
| Clippy, all targets and features with warnings denied | Passed |
| Workspace tests | 1,820 passed, 0 failed, 108 opt-in entries |
| Broad opt-in selection | 74 parents passed, plus three nested worker results printed by the harness |
| Release country campaigns | 7 passed, including the earlier V1 sample |
| Six paused reviews and eight posture trials | 2 release tests passed, also covered by the broad debug run |
| Historical and policy-4 continuation | 2 parents and 17 fresh processes passed, including polling and takeover |
| Release profiles | 5 candidate workloads passed, with 15 matching historical cases and 2 new cases |
| Final browser and save adapter checks | 3 passed, including every review opening |
| Native Bevy | 11 successful processes |
| Thirty-day peacetime supply and retained UI measurements | 1 and 5 passed |
| Macro and overview filters | 32 and 22 passed |
| Mapgen CLI, installed V3 validation and grid contract | All passed. V3 had 2,230 cells, 16 parents and 247 canonical river edges |
| Inventory and image checks | All 75 paths accounted for. All 13 PNGs matched the native RGB bytes |

The tests cover Manual advice, Assisted approval and invalidation,
Delegated permissions, player override, country ownership, depletion,
reserve relief, V3 missions, temporary groups, effective transfers,
historical campaigns and replay. The normal test suite lists opt-in
parents and their subprocess workers as ignored. The commands below
run the parents separately. Workers receive checkpoint and trace paths
from their parent. Do not run a worker by itself.

### Findings addressed during integration

- A manual order, foreign operation or nearby secondary defensive cohort
  could inflate power available to sustain the primary. They are excluded.
  A focused regression keeps an adjacent secondary cohort out of primary power.
- New observation counters initially broke a profiling fixture. Updating
  the fixture and re-running the full suite restored coverage. Clippy found
  a redundant option check. The first takeover probe build held a read borrow
  across a screenshot call. Both were corrected before acceptance.
- A genuine reference replay failed in the lead checkout after passing
  between two clean checkouts. The existing local Free Play setup was CRLF,
  while the Git blob was LF. The content digests differed. The fix binds
  both historical encodings to the same assets and canonicalizes new saves.
  The historical replay passed on the lead checkout. The app also rejects
  a different digest. No asset or existing user save was changed.
- At 125 Corps the cache used 767 of 768 available refresh slots in 192
  ticks. Four reports remained due. Median synthetic tick cost rose by
  0.033–0.047 ms. The separate manual Army-attack benchmark also has a
  measurable cost. See the [paired tables](operational-ai-v31-verification.md#paired-tick-timings-and-memory)
  for both run orders, tail latency and process memory. The limit applies
  to published reports. A scheduled policy review checks current evidence.

### Commands

Run in PowerShell from the repository root. The paths below reproduce
the local layout. Use fresh output folders for another run. The existing
V1 battle save is an optional local input. Leave `ECH_V1_OPPONENT_SAMPLE`
unset if unavailable. The external V3 package is required. No command
regenerates terrain. Standard output and errors were redirected to
per-command logs under `target/ai31` and exit codes were checked.


```powershell
$root="E:/Project-Echelon/target/ai31"
$env:CARGO_TARGET_DIR="E:/Project-Echelon/target/v21/build"
$env:ECH_V3_ASSET_DIR="E:/Project-Echelon/map-generation/output/northern-italy-v3"
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:CARGO_NET_OFFLINE="true"
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem 'target/operational-ai-v2/b-before-saves' -Filter *.echsave | Select-Object -First 1).FullName

cargo check -p ech_app --all-targets
cargo test -p ech_sim --lib force_policy -- --nocapture
rustfmt --edition 2024 crates/ech_sim/tests/strength_reviews.rs
rustfmt --edition 2024 crates/ech_app/src/save_load.rs
cargo fmt --all
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"include count $($files.Count)"
rustfmt --edition 2024 --check $files
cargo build -p ech_app --offline --locked
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/clean"; cargo test --workspace --all-targets
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
cargo test --workspace --all-targets -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_app -- --ignored --test-threads=1 --nocapture measurement measure_save_load_idle
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/adapter"; cargo test -p ech_app -- --ignored --test-threads=1 free_play_opponent_restores_only_for_the_saved_human_country free_play_restores_battalion_loan_national_supply_and_selected_country gameplay_review_pauses_every_opening
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:ECH_V31_LEGACY_CHECKPOINTS="$root/perf/checkpoints"; cargo test --offline --locked --release -p ech_sim --test operational_ai_v31 -- --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
cargo test --release --locked --offline -p ech_sim --test strength_reviews -- --ignored --nocapture --test-threads=1
cargo test --release --locked --offline -p ech_sim --test autonomous_opponent -- --ignored --nocapture --test-threads=1
```

The focused commander checks were also run during integration. A local
fixture was moved ahead of first contact to exercise the approval path
without encountering the existing shared-combat protection. The two
local force-policy tests then passed. Final checks also covered that
fixture in the full workspace. The included-file command found 39 paths.
The `grid-contract` output was captured as `$root/grid.log`.

For replay set up the [baseline checkpoints](operational-ai-v31-verification.md#commands)
before the release continuation command. The historical generator runs
in the instrumented base. The lead used the same files for a second
candidate run. `Opponent B 10028.echsave` provided the genuine V1 battle
sample. The [independent report](operational-ai-v31-verification.md)
records profile commands, hash comparisons, memory and timing.
The reference patch passed both checks below against the baseline
worktree with test changes in its working directory and a clean index.
Converting the reference patch to CRLF broke Git patch parsing. An LF
attribute now protects this file. The filtered Git checkout with
`core.autocrlf=true` matched the original 26,669 bytes and passed both
checks.

```powershell
git -C target/ai31/base apply --cached --check E:/Project-Echelon/tools/operational_ai_v31_reference.patch
git -C target/ai31/base apply --reverse --check E:/Project-Echelon/tools/operational_ai_v31_reference.patch
git diff --check
git diff --cached --check
git diff 98db93279f30330aac087bc13bd3e9d2d96aafd0 --check
```

## Native UI

The [review menu](images/operational-ai-v31/reviews.png) lists the six
new openings first. All eleven final runs exited successfully. The six
report routes compare sectors, locate a sector and open posture settings.
The weak opening changes posture, the reserve route selects the held
Corps and the contact route advances until the estimate changes. The
other runs cover a menu start, assignment and release of a pocket
mission, the Milan transfer and a live battle reload and takeover for
each opponent. Cancelling the transfer preserved the digest. Confirming
it added nine members without changing the 25 admitted participants.

| Opponent | First battle and reloaded brief | Identical digest before and after load |
| --- | --- | --- |
| A | [Tick 127](images/operational-ai-v31/opponent-A-127-reloaded.png) | `49423b355ee51556d69dd84754828df75974c926d41cdbec171833adff2d97b3` |
| B | [Tick 96](images/operational-ai-v31/opponent-B-096-reloaded.png) | `6ed8b374a3a5659b29d0fdf22c6f1a2be3f217cbc05ab4aee96eb97cfeb545bc` |

These are native Bevy debug runs on Windows. The pointer probes inject
cursor and button input into real widgets. The menu probe presses rendered
controls. The gallery uses the renderer's P6 captures converted losslessly
to PNG. Screens include 1280×720 at 0.85 and 1920×1080 at 1.0 and 1.15.
Other displays and physical mouse hardware were outside this check.
The existing V3 river overlay warns about 66 unresolved shared sides
with the mandatory Po topology complete. No river or map data changed.

Run in a fresh shell with the same environment and a built debug
executable. Each case writes separate preferences, saves and captures.

```powershell
$bin="$root/probe7.exe"
Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR/debug/ech_app.exe" -Destination $bin
foreach ($case in 'weak','local-small','reserve','reinforce','contact','advantage-large','human-A','human-B','browser','mission','transfer') {
    $dir="$root/probe7-$case"
    $env:ECH_SAVE_DIRECTORY="$dir-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
    New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    $takeover=$case -like 'human-*'
    $side=if ($case -eq 'human-B') {'B'} else {'A'}
    $env:ECH_FREE_PLAY_SIDE=$side
    $env:ECH_REINFORCEMENT_COUNTRY=$side
    $env:ECH_STRATEGIC_WIDTH=if ($case -like '*small') {'1280'} else {'1920'}
    $env:ECH_REINFORCEMENT_SCALE=if ($case -like '*small') {'0.85'} elseif ($case -like '*large') {'1.15'} else {'1'}
    $env:ECH_OPPONENT_ROUTE=if ($takeover) {'1'} else {$null}
    $env:ECH_FREE_PLAY_OPPONENT=$env:ECH_OPPONENT_ROUTE
    $env:ECH_OPPONENT_RELOAD=$env:ECH_OPPONENT_ROUTE
    $env:ECH_REINFORCEMENT_CAPTURE=if ($case -ne 'browser') {$dir} else {$null}
    $env:ECH_REVIEW_BROWSER_CAPTURE=if ($case -eq 'browser') {$dir} else {$null}
    $env:ECH_MILAN_TRANSFER_REVIEW=if ($case -eq 'transfer') {'1'} else {$null}
    $env:ECH_OPERATIONAL_V3_REQUIRE_SUCCESS='1'
    $env:ECH_OPERATIONAL_V3_ROUTE=if ($takeover -or $case -in 'browser','transfer') {$null} elseif ($case -eq 'mission') {'mission'} else {'strength'}
    $env:ECH_FRONTAGE_REVIEW=if ($takeover -or $case -eq 'browser') {$null} elseif ($case -eq 'mission') {'contain'} elseif ($case -eq 'transfer') {'milan'} else {$case.Split('-')[0]}
    $gameArgs=if ($case -eq 'browser') {@()} else {@('--scenario=free-play',"--faction=$side")}
    & $bin @gameArgs *> "$dir.log"
    $code=$LASTEXITCODE
    "$case exit=$code" | Tee-Object -FilePath "$root/native-results.txt" -Append
    Get-Content "$dir.log" -Tail 4
    if ($code) {exit $code}
}
```

## Branch and changed files

The lead verified the remote with Git's Windows TLS backend. The default
client certificate lookup failed in this environment. Verification stayed
enabled. The branch starts at the verified main commit. The worktrees
and local logs are under the ignored `target/ai31` directory.
Publication uses a single explicit head refspec.

```powershell
git -c http.sslBackend=schannel ls-remote --heads origin main Operational-AI-V3.1-Combat-Intelligence
git switch -c Operational-AI-V3.1-Combat-Intelligence 98db93279f30330aac087bc13bd3e9d2d96aafd0
foreach ($name in 'a','b','c','d','base') { git worktree add --detach "target/ai31/$name" 98db932 }
git add -- crates/ech_sim/src ':!crates/ech_sim/src/state/frontage_profile.rs' ':!crates/ech_sim/src/state/frontage_profile/scale.rs' crates/ech_sim/tests/strength_reviews.rs crates/ech_app/src/clock/receipts.rs crates/ech_app/src/main.rs crates/ech_app/src/strength.rs crates/ech_app/src/save_load.rs
git diff --cached --check
git commit -m 'Assess Army and Corps power and gate authorised offensives with saved force postures'
git add -- crates/ech_app/src
git diff --cached --check
git commit -m 'Show force assessments in the OOB, shelf and Operations and add six Free Play reviews'
git add -- crates/ech_sim/examples/support/intelligence_workloads.rs crates/ech_sim/src/state/frontage_profile.rs crates/ech_sim/src/state/frontage_profile/scale.rs crates/ech_sim/tests/operational_ai_v31.rs tools/operational_ai_v31_profile.ps1 tools/operational_ai_v31_reference.patch docs/operational-ai-v31-verification.md
git diff --cached --check
git commit -m 'Verify historical and national replay and measure active frontage workloads'
git add -- .gitattributes README.md docs/architecture.md docs/save-load-v1.md docs/operational-ai-v31.md docs/operational-ai-v31-acceptance.md docs/images/operational-ai-v31
git diff --cached --check
git commit -m 'Document force preservation, playable examples and native acceptance evidence'
git diff 98db93279f30330aac087bc13bd3e9d2d96aafd0 --check
git -c http.sslBackend=schannel push -u origin HEAD:refs/heads/Operational-AI-V3.1-Combat-Intelligence
git -c http.sslBackend=schannel ls-remote --heads origin main Operational-AI-V3.1-Combat-Intelligence
git status --short --branch
```

The branch changes 75 files, including the guide, this record and
the lossless screenshot gallery. To compare the inventory, run
`git diff --name-only 98db93279f30330aac087bc13bd3e9d2d96aafd0 HEAD`.

```text
.gitattributes
README.md
crates/ech_app/src/clock/receipts.rs
crates/ech_app/src/command_cards.rs
crates/ech_app/src/command_cards/model.rs
crates/ech_app/src/hud/opponent.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/operational_v3.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/opponent.rs
crates/ech_app/src/main.rs
crates/ech_app/src/oob_panel.rs
crates/ech_app/src/operational_ui/dossier.rs
crates/ech_app/src/operational_ui/dossier/directives.rs
crates/ech_app/src/operational_ui/dossier/strength_report.rs
crates/ech_app/src/operational_ui/dossier/tests.rs
crates/ech_app/src/save_load.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue.rs
crates/ech_app/src/scenario_catalogue/reviews.rs
crates/ech_app/src/session.rs
crates/ech_app/src/simulation.rs
crates/ech_app/src/strength.rs
crates/ech_sim/examples/support/intelligence_workloads.rs
crates/ech_sim/src/command_authority.rs
crates/ech_sim/src/free_play.rs
crates/ech_sim/src/free_play/strength_review.rs
crates/ech_sim/src/lib.rs
crates/ech_sim/src/oob.rs
crates/ech_sim/src/orders.rs
crates/ech_sim/src/persistence.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/command_summaries.rs
crates/ech_sim/src/state/frontage_profile.rs
crates/ech_sim/src/state/frontage_profile/scale.rs
crates/ech_sim/src/state/intelligence.rs
crates/ech_sim/src/state/intelligence/admission.rs
crates/ech_sim/src/state/intelligence/posture.rs
crates/ech_sim/src/state/intelligence/tests.rs
crates/ech_sim/src/state/intelligence/tests/force_policy.rs
crates/ech_sim/src/state/intelligence/utility.rs
crates/ech_sim/src/state/offensive_execution.rs
crates/ech_sim/src/state/offensive_planner.rs
crates/ech_sim/src/state/opponent.rs
crates/ech_sim/src/state/opponent/doctrine.rs
crates/ech_sim/src/state/opponent/observation.rs
crates/ech_sim/src/state/opponent/observation/coordination.rs
crates/ech_sim/src/state/opponent/operations.rs
crates/ech_sim/src/state/opponent/organisation.rs
crates/ech_sim/src/state/opponent/tests.rs
crates/ech_sim/src/state/opponent/validation.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/state/strength.rs
crates/ech_sim/src/state/strength/observation.rs
crates/ech_sim/src/state/strength/tests.rs
crates/ech_sim/tests/operational_ai_v31.rs
crates/ech_sim/tests/strength_reviews.rs
docs/architecture.md
docs/images/operational-ai-v31/advantage.png
docs/images/operational-ai-v31/contact-changed.png
docs/images/operational-ai-v31/contact.png
docs/images/operational-ai-v31/local.png
docs/images/operational-ai-v31/opponent-A-127-reloaded.png
docs/images/operational-ai-v31/opponent-B-096-reloaded.png
docs/images/operational-ai-v31/reinforce.png
docs/images/operational-ai-v31/reserve-corps.png
docs/images/operational-ai-v31/reserve.png
docs/images/operational-ai-v31/reviews.png
docs/images/operational-ai-v31/weak-posture-changed.png
docs/images/operational-ai-v31/weak-posture.png
docs/images/operational-ai-v31/weak.png
docs/operational-ai-v31-acceptance.md
docs/operational-ai-v31-verification.md
docs/operational-ai-v31.md
docs/save-load-v1.md
tools/operational_ai_v31_profile.ps1
tools/operational_ai_v31_reference.patch
```
