# Tactical Formation AI V1 acceptance

**Project Echelon · 20 December 2026**

[Player walkthrough](tactical-formation-ai-v1.md) · [Architecture](architecture.md) · [Native checkpoint log](evidence/tactical-formation-v1/native.json)

The development branch `Tactical-Formation-AI-V1` starts at
`2c919e1fcb3023e0dace2eef3a8b1aad1ee47e45`. Both main refs matched this
commit at the start. The initial working tree was clean. Testing used the
installed Northern Italy V3 package, offline dependencies, isolated save
and preference directories and temporary copies of historical checkpoints.
Map validation reported 2,230 cells, 16 parents and 247 canonical river edges.
The renderer still flags 66 unresolved candidate sides. Mandatory Po topology
is complete. No map or dependency changes were made.

## Command corrections

* **Two busy Corps.** The old creation checks treated retained orders as a
  regrouping conflict even when the same Corps would keep the same children
  and orders. Preview and admission now distinguish a change of superior
  from a regrouping. In both countries a defending 18-Battalion Corps and a
  16-Battalion Corps with a reserve can form an Army directly. The seven
  existing HQs remain. The transaction creates one real Army HQ after
  capacity checks. Tests compare existing physical positions, orders, duty
  state and combat ownership across the transaction. See the
  [selection](images/tactical-formation-v1/two-corps.png) and
  [review](images/tactical-formation-v1/army-review.png).
* **Authority.** An existing superior, a pending transfer (including the
  organic receiver on return), a timed assignment, an ambiguous detached
  branch and a separate containment mission cannot be silently replaced.
  These cases require resolution through the existing handoff or release
  controls. Admission checks again after review. Runtime Army Group creation
  lacks a simulation command and HQ transaction, so the UI offers no such action.
* **March.** Once creation was possible, the reviewed Army mover could
  complete the idle case. An active line or held subordinate march needs
  its own replacement review. Creating a superior does not grant that
  release. The installed-map tests checked 42 arrivals in each of the four
  A/B × idle/active combinations. They also cover held marches, pending
  handoffs and retained player orders. The [arrival capture](images/tactical-formation-v1/arrivals.png)
  is from a command issued after reselecting the Army in the tray.
* **Tray.** The HUD count includes busy independent roots. The
  [tray](images/tactical-formation-v1/tray.png) and OOB share selection.
  The shelf preserves organised commands, parent access and expansion.
  Filters, locate, formation creation, assignment and drag workflows use
  the existing authority boundary. A screenshot caught stale duties when
  the tray was closed during a simulation change. The painter now invalidates
  those entries even while hidden. The native regression checks the actual
  Defence and In place labels before Form Army.
* **Stationary rear Battalion.** No original save, ID or tick was available.
  In the reproduced A 2nd Division opening #U1028 stayed 12 hexes behind
  the line while its Corps HQ was four back. Extra depth was legitimate.
  A search that could only reach a final rear slot within one local horizon
  stranded the unit. The repair admits a bounded, strictly closer friendly
  leg when ordinary rear placement cannot find a destination. It checks
  donor safety, existing duties and inbound capacity. The unit received a
  leg to (−9, 2) at tick 163 and was at (−2, 3), two hexes back, at tick
  600 with all six front positions physically held. This identifies a
  reproducible failure mode. The original unit remains unidentified.
  [Inspector evidence](images/tactical-formation-v1/rear-support.png)
  separates duty, physical location, sector, destination, route and reason.
  Crisis, Hold policy, national opposition on that side, scripted encounters,
  active objectives and fallback retain their own placement behaviour.

## Tactical policy and evidence

An admitted single hostile point for an independently commandable Regiment,
Brigade or Division can use the new policy on an unpartitioned primary.
Existing explicit sectors and scoped operations keep their responsibility.
Policy version 2 is retained with the objective. Version 1 continues its
old behaviour. One local review uses the admitted roster, effective branch,
one-ring friendly approaches, watched capacity and travel cost. It favours
one lead per branch before follow-on movement. Nearby combat candidates
come from the local position index. A member moving in support may still
be outside combat. Ordinary movement and combat check final admission.

Existing recovery, exposure, reserve, HQ, rejoin, posture and intelligence
rules constrain the planner. The same-plan destination count helps avoid
overbooking. Other commands still compete at actual movement admission.
Losses, supply and organisation affect the existing combat estimates. No
extra visibility or combat multiplier is granted. The five capability inputs
are neutral. A failed contact stays latched until reactivated. Manual orders
retain priority. The client reads retained decisions. It cannot trigger
planner work by rendering the dossier.

| Installed V3 formation | A target (1, 2) | B target (−1, −2) |
| --- | --- | --- |
| Regiment 112 / 212 | 3/3 moved, secured | 3/3 moved, secured |
| Brigade 115 / 215 | 4/4 moved, secured | 4/4 moved, secured |
| Division 110 / 210 | 8/9 moved, secured | 8/9 moved, secured |

All six tests required combat at the original target, occupation, secured
status and retained branch responsibility. The [Division capture](images/tactical-formation-v1/roles.png)
shows the tick 82 review with one Attack, one Support, six Hold and one
Reserve. Separate regressions check explicit player orders under Manual,
Assisted and Delegated policies, delegated failure latching, an active manual
route across battle-group expiry, a supported ad hoc host, later attachment
exclusion and independent-process continuation. National planning, V3
containment and V3.1 intelligence were exercised through their own suites.
The policy grants no new automatic commander or country authority.

## Native play

| Entry used to reselect the new Army | Country | Window | Evidence |
| --- | --- | --- | --- |
| Commander shelf | A | 1920 × 1080 | Defended line, held march, new Army, physical arrival |
| OOB | B | 1920 × 1080 | Same chain through OOB selection |
| Physical HQ | A | 1280 × 720 | Shared stack, HQ selection, formation focus and arrival |
| Independent tray | B | 1280 × 720 | Ctrl-selection, creation, reselection and arrival |

The probes start the native Bevy binary and inject pointer and key events
into its input path. They also use scripted camera framing, list navigation
and inspection helpers. Save and load use the rendered dialog controls
through test adapters. These are automated renderer runs. The desktop
control surface was unavailable, so no physical mouse, keyboard, OS focus
or manual desktop usability pass is claimed. The screenshots were converted
losslessly from renderer PPMs to PNGs. The checkpoint log extracts game
steps and pass markers. Wall-clock execution can change the observed tick.

The ordinary Free Play runs used neither a prepared review nor a grant to
the national opponent. Each created both Corps, formed an Army with the
first and assigned the second via Ctrl-right-click. The Army marched to
friendly territory, physically assembled, reviewed a hostile point and
delegated it to Corps 2 with 16 participants. The probe paused in active
combat, issued an individual rear move to an unengaged member, saved,
reloaded, verified the restored simulation and compared continuation with
the same inputs through arrival. This exercises Army delegation. The
separate Division run and six cases above exercise the lower tactical policy.

| Ordinary run in `native-flow3` | Army arrival | Contact and save | Individual override | Restored arrival check |
| --- | ---: | ---: | --- | ---: |
| A | 144 | 288 | #U1013 to (−5, 0) | 312 |
| B | 78 | 216 | #U2014 to (2, −4) | 240 |

The [walkthrough](tactical-formation-ai-v1.md) gives the starting states,
actions and expected results for the five new Gameplay review entries and
the continuous ordinary session.

## Paired release measurements

All timings are milliseconds. Timing groups below give **median / p95 / p99 /
maximum** in that order. Arrows go from `2c919e1` to this branch. Each
pair used the same machine and installed map where relevant. These are
short observations, sensitive to background activity and warm-up. No
machine-independent frame or tick budget was set.

### Simultaneous tactical commands

The same benchmark source was compiled directly against the clean and
candidate release libraries. Each worker ran two 96-tick repetitions with
opposing Divisions, varying terrain, two defensive fronts, two seeded
battles and two temporary loans expiring halfway through. Larger cases
include idle rear commands. Supply is absent on this synthetic map.
Installed V3 tests cover supply. Work outside the timed tick, including
command admission and trace capture, is reported separately. The [raw
summary](evidence/tactical-formation-v1/tactical.json) includes both
versions' work, contact counts, sampled roles, digests, timing distributions
and process memory. Tick quantiles pool 192 observations per side with a
midpoint median and nearest-rank tails.

| Physical units | Attacking Divisions | Baseline tick | Candidate tick | Peak working MiB | Sampled private MiB |
| ---: | ---: | --- | --- | ---: | ---: |
| 1,000 | 4 | 0.745 / 2.684 / 4.332 / 4.532 | 0.634 / 2.426 / 4.227 / 4.823 | 13.00 → 12.91 | 6.29 → 6.31 |
| 5,000 | 8 | 0.803 / 5.108 / 11.095 / 11.400 | 0.866 / 5.319 / 9.640 / 9.958 | 21.83 → 21.54 | 15.55 → 12.75 |
| 10,000 | 12 | 1.066 / 7.323 / 20.382 / 20.515 | 1.351 / 7.893 / 18.817 / 18.829 | 32.61 → 32.36 | 25.58 → 23.46 |
| 20,000 | 16 | 1.209 / 10.359 / 39.137 / 39.239 | 1.484 / 10.410 / 37.358 / 37.505 | 55.54 → 55.65 | 50.51 → 50.00 |

| Physical units | Preview median | Admission median | Point members moving | Secured at tick 48 | Secured at tick 96 on each version |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 1.291 → 1.304 | 1.228 → 1.248 | 23 → 21 | 2 → 1 | 4/4 |
| 5,000 | 3.011 → 3.404 | 2.910 → 3.427 | 45 → 41 | 6 → 3 | 8/8 |
| 10,000 | 6.690 → 6.255 | 6.623 → 6.312 | 67 → 61 | 10 → 5 | 12/12 |
| 20,000 | 14.986 → 14.822 | 14.670 → 14.955 | 89 → 81 | 14 → 7 | 16/16 |

**Regressions.** Median tick cost increased by 7.8%, 26.7% and 22.7%
in the three larger cases. The 1,000-unit maximum increased. At 20,000
units the p95 was nearly flat and the p99 fell by 1.78 ms. Preview and
admission still cost about 15 ms each at this scale. Per 96 ticks the
largest case used 151 planner revisions against 135, 110 offensive path
requests against 94 and 984 movement nodes against 627. There were 18
simultaneous combats at peak. Across sizes the revised policy kept point
combat active for 74 ticks against 70. It spent longer approaching and
holding with fewer movers. The runs establish a trade-off in this fixture,
without establishing general tactical superiority.

Map fingerprints and initial simulation digests matched. The new objective
version, roles and dispositions change the post-admission trace. Within each
revision both runs agreed on checkpoints at 0, 24, 48, 72 and 96, work
and outcomes. All 40 points had holders and correct control by tick 96.
The comparison keeps these differences visible. Process memory includes the
fixture and measurements. Sampled private bytes can miss short spikes.

### Existing workloads and deterministic comparison

The unchanged comparison script accepted **7,835 matching states** across
congestion (260), reviewed marches (1,124), choke (401) and frontage
(6,050). It also checked common non-timing columns and backlogs. Both
intelligence harnesses matched checkpoint digests, serialized byte counts
and non-timing phase columns. [Full results](evidence/tactical-formation-v1/regression.json)
include the 17 frontage traces, component timings and process samples.
The repeated copies of the same process table are stored once. March and
congestion use the median of repeat quantiles and larger maximum. Frontage
uses nearest ranks over the pooled rows.

| Case | Baseline | Candidate |
| --- | --- | --- |
| March, active ticks, 20,000 | 1.082 / 5.234 / 5.622 / 24.968 | 1.051 / 5.090 / 5.409 / 24.357 |
| Congestion, active ticks, 20,000 | 8.012 / 76.591 / 76.591 / 81.812 | 6.485 / 60.418 / 60.418 / 60.772 |
| Five fronts | 1.173 / 5.298 / 6.864 / 8.778 | 1.094 / 5.035 / 6.151 / 7.248 |
| Milan | 1.401 / 4.334 / 6.363 / 7.558 | 1.369 / 4.224 / 5.899 / 9.864 |
| V3 dual | 1.882 / 4.370 / 6.532 / 8.017 | 1.887 / 4.516 / 6.564 / 7.706 |
| V3 reduce | 1.413 / 4.996 / 6.801 / 8.848 | 1.371 / 4.357 / 6.328 / 7.452 |
| V3.1 AI A | 0.256 / 2.130 / 3.616 / 4.483 | 0.251 / 2.039 / 3.210 / 5.635 |
| V3.1 AI B | 0.084 / 1.864 / 3.074 / 5.148 | 0.083 / 1.787 / 3.091 / 5.026 |

V3 dual p95 increased by 3.3%. The Milan and V3.1 A maxima rose, as did
the AI B and V3 AI B maxima. The separate intelligence Army attack active
p95 rose from 1.268 to 1.395 ms. The largest march process peaked at
176.76 MiB against 174.78 MiB. The largest congestion process peaked at
100.26 MiB against 100.34 MiB. The remaining 60 ms congestion tail matters
for pacing. Broad timing improvements in identical-work cases may reflect
run-to-run variation.

### Native frame pacing

The [render summary](evidence/tactical-formation-v1/render.json) records
sample counts, median and nearest-rank tails computed from frame rows,
Update and PostUpdate timings, memory and the manual digest pair. The
six battle views advanced five ticks apiece. Each matched its unrendered
simulation control. The 600-frame manual captures agreed across builds on
both digests and all 240 elapsed ticks. The first idle frame is excluded.
Frame tests use the installed-map gameplay workloads. The 20,000-unit
cases above are simulation measurements only.

| Frame series | Baseline | Candidate |
| --- | --- | --- |
| Battle closed, 1920 × 1080 | 4.771 / 6.764 / 8.458 / 9.575 | 4.168 / 5.299 / 6.556 / 7.956 |
| Battle open, 1920 × 1080 | 4.872 / 7.134 / 8.551 / 10.245 | 4.173 / 5.486 / 6.917 / 9.452 |
| Battle closed, 1366 × 768 | 4.615 / 6.565 / 8.025 / 9.468 | 3.957 / 4.894 / 5.463 / 6.798 |
| Battle open, 1366 × 768 | 4.756 / 8.158 / 9.505 / 11.674 | 3.975 / 5.083 / 5.773 / 6.529 |
| Closed at 125%, 1366 × 768 | 4.426 / 7.211 / 8.499 / 11.012 | 3.898 / 4.961 / 5.793 / 7.314 |
| Open at 125%, 1366 × 768 | 4.665 / 6.724 / 7.869 / 14.036 | 3.930 / 4.929 / 5.889 / 14.858 |
| Manual idle | 4.549 / 7.393 / 8.498 / 8.773 | 3.772 / 4.511 / 4.895 / 6.849 |
| Manual pan | 4.608 / 5.409 / 5.629 / 5.825 | 4.051 / 4.925 / 5.315 / 5.669 |
| Manual browser | 4.345 / 5.477 / 5.918 / 6.332 | 3.946 / 4.947 / 5.527 / 6.506 |
| Manual running | 4.711 / 5.414 / 6.162 / 7.100 | 4.267 / 4.727 / 5.354 / 7.741 |

All observed frame p95 values fell. Maxima increased in the scaled open
battle view and in the manual browser and running phases. Battle peak
working set moved from 812.78 to 812.02 MiB and sampled private memory
from 1,141.52 to 1,121.29 MiB. Manual peak working set moved from 714.44
to 712.61 MiB and sampled private memory from 1,061.82 to 1,058.02 MiB.

## Verification record

| Check | Outcome |
| --- | --- |
| Formatting, including included Rust sources, workspace check, strict Clippy | Passed with Rust 1.98.0 |
| Normal workspace tests | 1,909 passed across 51 test binaries |
| Focused command UI, hierarchy and physical movement | 47, 11 and 7 passed respectively |
| Tactical tests | Three normal and three installed-map tests passed. The replay parent invoked the worker in independent processes for both factions. |
| Legacy active capture | Two saves written against the old release library at tick 24. All 21 digests per side matched through tick 184, including combat and capture. |
| Application opt-in | 29 passed including all review openings, session isolation, saves and timing checks |
| Other debug opt-in | Passed including V3 formations, containment, frontline continuation, logistics and supply. The separate 30-day roster test and three V1.2 movement cases passed. |
| Release opt-in | Passed national opponent, takeover, pending transfers, V3.1 replay, historical manual and policy 2/3 checkpoints, strength and movement reviews, five frontage tests, three V1.2 tests and browser timing |
| Macro and overview filters | 34 and 23 passed |
| Binaries | Map tool help, V3 validation, grid contract and bounded native Free Play launch passed |

Child workers were invoked by their owning tests. Replaying old fixtures
used existing V1 and V3.1 inputs. Historical capture generation was excluded
from candidate tests. The separate tactical fixture generator links the old
library to avoid validating against data produced by the new rules. Each
new A/B point replay used a writer and two fresh readers with a 96-tick
continuation. Test rows overlap and should not be summed.

Interim failures included an OOB/stacked-HQ probe that could not select its
intended Army, a save-dialog probe that stopped advancing inside a modal,
an obsolete march feedback assertion, a release reference to a debug-only
probe and a historical browser timing fixture that counted the new rows.
Each was corrected and rerun. The historical list remains 54 entries. The
current browser has 62 reviews. Release builds still emit pre-existing
unused helper warnings (31 binary, 22 test, the same counts as the base).
Strict workspace Clippy in the specified development configuration passes.

### Team and integration

The model registry listed `gpt-6.2-sol` with High reasoning. All four
specialist launches accepted those settings. The runtime does not provide
independent per-inference model attestation. The lead coordinated builds,
integrated from separate detached worktrees following read-only audits,
implemented the tactical policy and native continuous run, and checked the
final evidence. There was no nested delegation.

| Specialist | Contribution |
| --- | --- |
| Structure | Army transaction, authority and preservation tests, mixed attachments and replay cases |
| March | Hierarchical arrival and native input routes, independent review of the integrated simulation and UI |
| Tray | Command list, action eligibility, status and selection. Independent review identified the pending organic-return receiver. |
| Participation | Distant rear movement, physical duty inspection and standalone multi-formation benchmark |

Review prompted the versioned legacy policy, unpartitioned-source limit,
inbound staging count, effective host expectation and tactical-only labels.
A second read-only integration pass found no remaining material blocker.
The lead separately checked the rendered duty labels after reopening.

### Commands

These are the verification invocations, with repeated identical runs listed
once. PowerShell ran from the repository root. `$root` was the ignored
`target/tfa` scratch directory and `$build` the Cargo build directory.
`ECH_V3_ASSET_DIR` pointed to the local `map-generation/output/northern-italy-v3`.
`ECH_SAVE_DIRECTORY`, `ECH_HUD_PREFS_DIRECTORY` and
`ECH_TEST_ARTIFACT_DIRECTORY` were isolated. `ECH_V1_OPPONENT_SAMPLE`,
`ECH_V31_LEGACY_CHECKPOINTS` and `ECH_TACTICAL_LEGACY` selected local
fixtures. No player saves or raw checkpoints are included in the branch.

```powershell
$env:RUSTUP_TOOLCHAIN='1.98.0'
cargo fmt --all
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
Remove-Item Env:RUSTUP_TOOLCHAIN
cargo build -p ech_app
cargo test -p ech_app -- --test-threads=1 paused_movement_commands_refresh_unit_duty_at_the_same_tick dossier command_tray command_cards shelf scenario_browser_tests hierarchy_input
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p ech_sim --lib -- --nocapture --test-threads=1 command_hierarchy::preview defensive_distant_rear_staging
cargo test -p ech_sim --test command_ux_stabilisation_movement -- --ignored --nocapture --test-threads=1
cargo test -p ech_sim --test tactical_formation -- --nocapture --test-threads=1
cargo test -p ech_sim --test tactical_formation -- --ignored --nocapture --skip _worker --test-threads=1
cargo test -p ech_sim --test tactical_legacy -- --ignored --nocapture
cargo check --workspace --all-targets
cargo test --workspace --all-targets
cargo test -p ech_app -- --ignored --test-threads=1 --nocapture review_browser_model_timing measurement measure_save_load_idle
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo build --offline --locked -p ech_app
```

The original combined opt-in command stopped at the browser timing fixture.
The subsequent split commands covered those tests after correction.

```powershell
cargo test --workspace --all-targets -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
```

```powershell
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker
cargo test --workspace --all-targets --exclude ech_app -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_sim --test formation_movement_v12 -- --ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p ech_sim --test operational_ai_v31 --test autonomous_opponent --test strength_reviews --test formation_movement -- --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_ -- --ignored --nocapture --test-threads=1
cargo test --offline --locked --release -p ech_sim --test formation_movement_v12 -- --ignored --nocapture --test-threads=1
cargo test --release -p ech_app scenario_catalogue::reviews::tests::review_browser_model_timing -- --ignored --exact --nocapture
```

The bounded application launch ran in its own shell.

```powershell
$env:ECH_FRONTLINE_PARTICIPATION_CAPTURE="$root/explicit-launch"
$env:ECH_STRATEGIC_WIDTH='1920'
cargo run -p ech_app -- --scenario=free-play --faction=A
```

The native runner used copies of the corresponding debug build. The first
two cases in `native-b` were the selection failures above. All four routes
passed in `native-c`. The last two `native-duty` runs also assert rendered
text before confirming creation.

```powershell
& ./tools/command_ux_native.ps1 -Binary "$root/phaseA.exe" -OutputDirectory "$root/native-b" -Cases 'stable-army-full-oob','stable-army-full-hq','stable-flow','stable-ux-idle-army'
& ./tools/command_ux_native.ps1 -Binary "$root/gate.exe" -OutputDirectory "$root/native-c" -Cases 'stable-army-full-oob','stable-army-full-hq','stable-army-full-shelf','stable-army-full-tray'
& ./tools/command_ux_native.ps1 -Binary "$root/gate3.exe" -OutputDirectory "$root/native-d" -Cases 'participation-A','participation-B','stable-tray-actions','stable-ux-active-transfer','stable-ux-held-transfer'
& ./tools/command_ux_native.ps1 -Binary "$root/flow3.exe" -OutputDirectory "$root/native-flow3" -Cases 'stable-tactical-division','stable-tactical-flow-a','stable-tactical-flow-b'
& ./tools/command_ux_native.ps1 -Binary "$root/final.exe" -OutputDirectory "$root/native-final" -Cases 'stable-tray-actions','stable-army-full-tray','stable-tactical-division','stable-tactical-flow-a','stable-tactical-flow-b'
& ./tools/command_ux_native.ps1 -Binary "$root/duty.exe" -OutputDirectory "$root/native-duty" -Cases 'stable-army-full-tray','stable-army-full-shelf'
```

The same release build command ran on the baseline and candidate.

```powershell
cargo build --offline --locked --release -p ech_sim --example command_ux_v11_benchmark --example formation_movement_benchmark --example command_ux_sim_congestion --example intelligence_benchmark --example intelligence_baseline --lib --tests -p ech_app --bin ech_app
```

For the historical point fixture, `$sim` and `$core` identify the
`2c919e1` libraries. The writer flag was scoped to the old process.

```powershell
rustc --edition 2024 --test -C opt-level=3 -L "dependency=$deps" --extern "ech_sim=$sim" --extern "ech_core=$core" crates/ech_sim/tests/tactical_legacy.rs -o "$root/tactical-legacy-gen.exe"
if($LASTEXITCODE -eq 0){$env:ECH_TACTICAL_WRITE_LEGACY='1'; & "$root/tactical-legacy-gen.exe" --ignored --nocapture}
```

The simulation and rendering probes ran serially per revision. For the
baseline, `$version` was `base` and the latest release libraries and
stage test executable came from the clean build. The tactical harness was
also compiled against that baseline. Candidate paths below select the
equivalent combined-build artifacts explicitly. Local artifact hashes may vary.

```powershell
$version='candidate'
$deps="$build/release/deps"
function Get-LatestRustLibrary($name) { (Get-ChildItem -Path $deps -Filter "lib$name-*.rlib" | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName }
$sim="$deps/libech_sim-4ee33425bf32ec5d.rlib"
$core=Get-LatestRustLibrary ech_core

$serdeJson=Get-LatestRustLibrary serde_json
rustc --edition 2024 -C opt-level=3 -L "dependency=$deps" --extern "ech_sim=$sim" --extern "ech_core=$core" --extern "serde_json=$serdeJson" "crates/ech_sim/examples/tactical_formation_profile.rs" -o "$root/tactical-$version.exe"
if ($LASTEXITCODE -eq 0){ & "$root/tactical-$version.exe" --smoke "--output=$root/smoke-$version.json" }
if ($LASTEXITCODE -ne 0) {throw 'Benchmark smoke failed'}

$bin=New-Item -ItemType Directory -Force "$root/tactical-bin-$version"
Copy-Item -LiteralPath "$root/tactical-$version.exe" -Destination "$($bin.FullName)/tactical_formation_profile.exe"
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $bin.FullName -OutputDirectory "$root/tactical-$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet tactical -Repeats 2
$ErrorActionPreference='Stop'
$stages=Get-Item "$build/release/deps/ech_sim-aee7ca2ad9e2c892.exe"
$examples="$build/release/examples"
Copy-Item -LiteralPath "$build/release/ech_app.exe" -Destination "$root/$version.exe"
Copy-Item -LiteralPath "$examples/command_ux_v11_benchmark.exe" -Destination "$root/$version-transition.exe"
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -StageExecutable $stages.FullName -OutputDirectory "$root/$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet all -Repeats 2
& ./tools/command_ux_render_profile.ps1 -Executable "$root/$version.exe" -OutputDirectory "$root/$version-render" -MapDirectory $env:ECH_V3_ASSET_DIR -Cases 'battle','manual' -SampleTimeline
```


```powershell
python tools/tactical_formation_compare.py "$root/tactical-base" "$root/tactical-candidate" docs/evidence/tactical-formation-v1/tactical.json
python tools/command_ux_sim_compare.py "$root/base" "$root/candidate" "$root/comparison.json"
python tools/analyse_command_ux_render_profile.py "$root/base-render" "$root/candidate-render"
```

## Changed files

All 67 paths relative to the starting revision, including this report.

```text
README.md
crates/ech_app/src/command_cards.rs
crates/ech_app/src/command_cards/tests.rs
crates/ech_app/src/command_input_probe.rs
crates/ech_app/src/command_tray.rs
crates/ech_app/src/counter_ui_probe.rs
crates/ech_app/src/frontline_participation_probe.rs
crates/ech_app/src/hierarchy_input.rs
crates/ech_app/src/hud.rs
crates/ech_app/src/hud/reference.rs
crates/ech_app/src/hud/strategic.rs
crates/ech_app/src/hud/strategic/probe.rs
crates/ech_app/src/hud/strategic/tests.rs
crates/ech_app/src/oob_panel.rs
crates/ech_app/src/operational_ui/dossier.rs
crates/ech_app/src/operational_ui/dossier/model.rs
crates/ech_app/src/operational_ui/dossier/tests.rs
crates/ech_app/src/operational_ui/unit_inspector.rs
crates/ech_app/src/personnel_ui.rs
crates/ech_app/src/personnel_ui/review.rs
crates/ech_app/src/relocation.rs
crates/ech_app/src/relocation_probe/stability.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue/reviews.rs
crates/ech_app/src/session.rs
crates/ech_sim/examples/tactical_formation_profile.rs
crates/ech_sim/src/free_play/march_review.rs
crates/ech_sim/src/frontline_objective.rs
crates/ech_sim/src/lib.rs
crates/ech_sim/src/operational_command.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/command_hierarchy.rs
crates/ech_sim/src/state/command_hierarchy/preview.rs
crates/ech_sim/src/state/defensive.rs
crates/ech_sim/src/state/defensive_tests.rs
crates/ech_sim/src/state/frontline_objective.rs
crates/ech_sim/src/state/offensive_execution.rs
crates/ech_sim/src/state/offensive_planner.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/state/tactical.rs
crates/ech_sim/src/state/unit_duty.rs
crates/ech_sim/src/state/unit_duty_tests.rs
crates/ech_sim/src/unit_duty.rs
crates/ech_sim/tests/command_ux_stabilisation_movement.rs
crates/ech_sim/tests/tactical_formation.rs
crates/ech_sim/tests/tactical_legacy.rs
docs/architecture.md
docs/evidence/tactical-formation-v1/native.json
docs/evidence/tactical-formation-v1/regression.json
docs/evidence/tactical-formation-v1/render.json
docs/evidence/tactical-formation-v1/tactical.json
docs/images/tactical-formation-v1/army-review.png
docs/images/tactical-formation-v1/arrivals.png
docs/images/tactical-formation-v1/contact.png
docs/images/tactical-formation-v1/objective.png
docs/images/tactical-formation-v1/override.png
docs/images/tactical-formation-v1/rear-support.png
docs/images/tactical-formation-v1/reporting.png
docs/images/tactical-formation-v1/resumed.png
docs/images/tactical-formation-v1/roles.png
docs/images/tactical-formation-v1/tray.png
docs/images/tactical-formation-v1/two-corps.png
docs/tactical-formation-ai-v1-acceptance.md
docs/tactical-formation-ai-v1.md
tools/command_ux_native.ps1
tools/command_ux_sim_profile.ps1
tools/tactical_formation_compare.py
```
