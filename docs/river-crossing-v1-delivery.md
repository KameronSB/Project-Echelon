# River Crossing Mechanics v1 delivery

Verified on 12 October 2026, Windows x64, Rust/Cargo 1.98.0, debug profile.
The clean starting checkout was `main` at
`7668ef6f19757c4734f92a3495cb74fa5a02a81b`. The root `AGENTS.md` was the only
applicable instruction file, including the hidden/nested search. Accepted HUD,
V3 integration, hierarchy, movement/combat, relocation, objectives and Save/Load
were audited. No dependency, pinned version, terrain classification or map asset
changed. No map was regenerated.

## One launch and menu paths

From the repository root:

```powershell
cargo run -p ech_app
```

Choose **Main Menu -> Scenarios -> Developer / Legacy -> Northern Italy V3 - River Crossing
Sandbox v1 -> Start Game**. The existing V3 package must be at
`map-generation/output/northern-italy-v3`; missing assets show a reason, never a
V2 fallback. All sessions start paused. **Load Game** stays separate on the main
menu and in the in-game Menu.

The browser groups Playable, Sandbox and hidden-by-default Developer / Legacy.
Every existing CLI alias and save identity remains available. The existing
multi-formation V2 command sandbox is available in Developer / Legacy; balanced encounters
retain their original rosters. During play, **Menu -> Scenarios -> Back to current
session** retains progress, selection, drafts, camera and pause/speed policy.
Starting another session requires **Replace session and Start**. Failed
replacement/restart retains the old battle and its cached save identity;
successful replacement clears session caches and runtime hierarchy at the
existing installation boundary.

See [browser behavior and bounds](scenario-browser-v1.md),
[river assumptions and rules](river-crossing-mechanics-v1.md) and
[exact hierarchy controls](hierarchy-river-compatibility-v1.md).

## Exact play checks

**Corps/Army:** switch the top force-view button to **Tactical** and zoom close
enough to select physical HQ counters. Select Side A Independent Regiment HQ
`1190` (formation `112`), then Ctrl-left Independent Brigade HQ `1290` (`115`)
and 2nd Infantry Division HQ `1490` (`130`). Toggle one off/on to check selection.
Use **Inspect -> Create Corps**. Select its new physical HQ, then Ctrl-left
3rd Infantry Division HQ `1590` (`140`), or Ctrl-left that formation's OOB row.
Use **Form Army**. Queued/admitted/rejected feedback is visible. The expected
result is Corps children `[112,115,130]`, that preserved Corps plus a new Corps
with `[140]` under the Army, 25 unique manoeuvre Battalions and three new HQs.
The first Division `110` retains its starting defence responsibility and is not
used as a free source. Sandbox authority permits either faction separately;
player-bound tests reject enemy commands, and mixed selections remain rejected.

The final rendered V3 test used normal scenario sources and ordinary map/OOB
pointer handlers. It created Corps `20049` / HQ `2591` paused, used the rendered
Resume control to reach tick 1, then admitted Army `20050` running. It passed
24 checkpoints, retained source units/orders/OOB, and showed 25 idle Battalions,
two Corps and one new Corps. Seven zoom/resize checks retained logical selection
and reported zero camera source visits. Repeated/invalid clicks and guarded
Ctrl-right produced no accidental Move. Separate exited-writer/fresh-reader
tests cover both V2 and river-on V3 hierarchy and 24 subsequent ticks.

**Rivers:** in a fresh V3 river sandbox, select physical Battalion `1010`
(`A-I01`, Independent Regiment). With the contextual tool, right-click `(0,8)`,
Resume at speed 3 and pause after arrival. Right-click adjacent `(1,7)` and
Resume. Scroll **Inspect -> DESTINATION / EXECUTION** for the next-edge
terrain/elevation, contact and river cost, plus retained edge countdown. This
canonical Po side is `e:5193:5819:5194:5818`, proxy class 3. The native run reached
`(0,8)` at tick 115, crossed in 18 ticks to `(1,7)` at 133, then returned in
19 ticks to `(0,8)` at 152: the river addition is symmetrically 12; the return
also has one uphill tick.

For combat, move Side B Independent Battalion `2010` (`B-I01`) by ordinary
right-click to `(1,7)`; its native arrival was tick 215. Select `1010` at `(0,8)`
and right-click the enemy-occupied `(1,7)`. Ordinary advance-to-contact admitted
Combat `1`. Click its battle marker: the rendered attacker row reads
**River class 3: attack 55%**. Resume to advance real combat. No positions,
ownership or outcomes were forced. Same-bank/mixed attackers, unknown sides,
detours, natural retreat and per-attacker estimator/resolution equivalence have
focused deterministic tests.

**Mid-crossing save:** choose **Menu -> Save Game**, name the save and confirm
(confirm overwrite separately if needed). After Saved, close, discard/exit and
repeat the same launch command; use separate **Load Game**. Load restores the
saved tick paused; Resume continues the retained edge countdown. The real V3 app
adapter test saved Battalion `2001` crossing `(4,2)->(5,1)` at tick 1 with 12
ticks remaining and compared 48 subsequent ticks in a fresh process. Canonical
Po tests also exit the writer and compare two fresh readers over 32 ticks.

These native checks use framework cursor/buttons/Interaction through production
controls and rendered picking. They do not claim manual OS gestures. Captures,
trace logs, saves and build output remain ignored under `target/river-crossing-v1`.

## Identity and preserved baselines

| Identity | Value |
|---|---|
| New saved scenario | `italy-v3-rivers-v1` |
| New CLI aliases | `italy-v3-rivers`, `italy-v3-rivers-v1` |
| Gameplay map BLAKE3 | `28306f2d83c47a9ab193acf2055df9c1c402de420f6ee7be18ada8279c4b7f95` |
| River rules/index BLAKE3 | `e584e7737ed34dfc065b851fdb7223499a366ac23b07d2876e02f147de01abe5` |
| New app content BLAKE3 | `591d75fafaef8809142aa8ded29be2f2fdcae2b8b24683dadf3be0812aad1cab` |
| Preserved V3 playable app content | `69c5bfe4fcce0d44624a929cbe1155456fd55043c739a803ec5009b97c92047f` |
| Preserved V3 binary SHA256 | `3b308e27b27e0a1d53fa4faba0e823193668a3b7d89199a032aecc1dc12e891c` |

Recursive SHA256 checks retained all 75 existing V3 package files
(293,190,438 bytes) exactly. Source assets, user saves and capture/build dumps
are excluded from delivery. Legacy river-off saves retain their version-one
encoding; only river-on saves use version two with exact rules/index binding.
Changing a river-on save's scenario to a legacy identity fails validation.

Pre-change/final V3 playable benchmarks compare all 1,803 per-tick canonical
samples across Uncommanded, Hold and Capture and Hold exactly. Commands,
combat/movement onset, objectives, terminal states, units, all work counters and
one-tick route maxima also match. Three repeats per case check deterministic
authority/work and restart. Intentional river-on differences are recorded
separately, not substituted for these baselines.

An October 11 ECHSAVE1 checkpoint also restored byte-exactly, and all 140 historic
canonical/command/tick samples matched. Its older diagnostic JSON lacks
`work_comparable`, so that old worker's diagnostic-schema comparison failed;
this is not reported as a completely passing old worker command. Original files
were preserved and comparison copies stayed under ignored target.

## Measurements

Debug, one Windows x64 host, unpinned scheduling/frequency. No competing Cargo or
native application ran during the benchmark/HUD sampling windows. Timings are
observations, not test limits or release guarantees.

The immutable index has 2,230 active coordinates, 234 resolved internal sides
and 66 unknown sides. Owned vector/string capacity is **28,208 bytes** (27.55
KiB); allocator/struct overhead and imported/render assets are excluded. One
index build took 13.576 ms. A separate batch of 234,000 indexed lookups took
99.195 ms, approximately 0.424 microseconds each. Queries allocate nothing and
use bounded binary searches; only installation scans map neighbours.

| 600-tick sandbox, three repeats | Median tick ms | p95 tick ms | Route searches / nodes |
|---|---:|---:|---:|
| Legacy river-off | 0.0030 | 7.6510 | 10 / 3,998 |
| River-on v1 | 0.0031 | 7.8340 | 13 / 3,781 |

Timing columns are medians of repetition statistics. Each case repeated the
same final canonical digest and route work. River-on routing/timing decisions
differ intentionally; the old river-off comparison above remains exact.

The accepted HUD capture measured 852 steady samples per mode across twelve
paused scenes: 1920x1080 and 1280x720 logical windows, scales 1.0/1.25 and all
three representations. Both runs retained exact authority, tick 0 and empty
commands; every sample reported zero micro source visits.

| HUD mode | Frame interval median / p95 ms | Schedule wall median / p95 ms | PostUpdate UI median / p95 ms |
|---|---|---|---|
| V3 river-off | 35.191 / 40.334 | 29.531 / 33.301 | 15.213 / 17.909 |
| V3 river-on | 34.993 / 38.676 | 29.319 / 32.338 | 15.127 / 17.178 |

These are frontend interval/schedule timers, not isolated GPU timing or evidence
of a speedup. One observed river-off HUD process working set was 767,684,608
bytes, including Bevy/rendering; it is not the river feature's memory delta.
Catalogue metadata is eleven cached records: at most 256 KiB metadata plus
eight magic bytes per distinct family and bounded file checks. Browsing never
assembles maps, routes units or invokes planners.

## Executed verification

Every command below completed successfully on the delivered source unless its
separate limitation is explicitly recorded below. Raw logs are under target.

| Exact command | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `rustfmt --edition 2024 --check $taskIncluded` | PASS: 33 actual include targets |
| `cargo check --workspace --all-targets` | PASS |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | PASS |
| `cargo test --workspace --all-targets` | PASS: 1,428 passed, 27 ignored |
| `cargo build --workspace --all-targets` | PASS |
| `cargo test -p ech_app scenario -- --nocapture` | PASS: 10 passed, 1 ignored |
| `cargo test -p ech_app hierarchy -- --nocapture` | PASS: 17 |
| `cargo test -p ech_app river -- --include-ignored --nocapture` | PASS: 7, including real-package inspector and fresh-process app adapter |
| `cargo test -p ech_app macro -- --nocapture` | PASS: 30 |
| `cargo test -p ech_app overview -- --nocapture` | PASS: 22 |
| `cargo test -p ech_app hud -- --nocapture` | PASS: 25, 1 ignored |
| `cargo test -p ech_sim rivers::tests -- --nocapture` | PASS: 7, 1 ignored helper |
| `cargo test -p ech_sim --test river_crossing_v3 -- --ignored --nocapture` | PASS: 4 |
| `cargo test -p ech_sim --test hierarchy_save_process -- --nocapture` | PASS: V2 exited-writer/two-reader test, worker/V3 cases ignored |
| `cargo test -p ech_sim --test hierarchy_save_process hierarchy_v3_rivers_corps_and_army_exit_load_in_fresh_processes -- --ignored --exact --nocapture` | PASS: 1 |
| `cargo test -p ech_sim --test northern_italy_v3_rivers -- --ignored --nocapture` | PASS: 1 legacy non-interference regression |
| `cargo test -p ech_sim --test v3_playable -- --ignored --nocapture` | PASS: 5 |
| `cargo test -p ech_sim --test v3_playable_process v3_playable_disk_exit_relaunch_same_input_continuation -- --ignored --nocapture` | PASS: all 8 continuation cases |
| `cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3` | PASS: read-only validation, 247 canonical display edges |
| `cargo run -p ech_app -- --scenario=italy-v3-rivers` | PASS: opt-in river controls/captures, exit 0 |
| `target/debug/ech_app.exe --scenario=italy-v3-rivers` | PASS: opt-in final HQ/OOB route, exit 0 |
| `target/debug/ech_app.exe` | PASS: opt-in browser lifecycle/captures, exit 0 |
| `target/debug/ech_app.exe --scenario=italy-v3` and river-on equivalent | PASS: twelve accepted-HUD capture scenes each |
| `cargo run -p ech_sim --example river_crossing_benchmark -- target/river-crossing-v1/river-measurements-debug.json` | PASS: measurements and repeated authority/route work |
| `target/debug/examples/v3_playable_benchmark.exe --ticks=600 --repeats=3 --output=target/river-crossing-v1/baseline-v3` and `.../final-v3` | PASS: exact old baselines retained |
| `git diff --check` | PASS |

Included targets were enumerated from actual `include!("...")` arguments,
relative to each containing Rust file, using `rg -l 'include!' crates -g '*.rs'`
and PowerShell regex `include!\("([^"]+)"\)`. Cargo formatting alone does not
discover these files. The full suite covers HUD/input, hierarchy, objectives,
relocation, saves, V2/V3, engagement indexes, attachments/expiry and retained
planner authority.

Development verification caught a camera-query borrow error, a redundant
benchmark closure, and broad ignored-filter discovery of a subprocess helper
without its inputs; each was corrected and the final commands passed. Initial
PNG capture used a disabled codec and was corrected to the existing PPM path.
One overlapping Windows build encountered the running executable's file lock;
the subsequent serial build passed. A release benchmark attempt separately
failed copying an existing dependency build-script executable with OS error 5;
release performance is therefore unverified. No security settings changed.

The exact failed release invocation was
`cargo run -p ech_sim --example river_crossing_benchmark --release -- target/river-crossing-v1/river-measurements.json`
(exit 1). The historical worker invocation (exit 101 for the diagnostic-schema
reason above) was:

```powershell
$env:ECH_SAVE_PROCESS_PHASE = 'read'
$env:ECH_SAVE_PROCESS_CASE = 'v3-frontline-100'
$env:ECH_SAVE_PROCESS_DIR = 'E:\Project-Echelon\target\river-crossing-v1\legacy-save-audit'
& 'E:\Project-Echelon\target\debug\deps\save_load_process-3a720832c834983f.exe' --exact save_load_process_worker --ignored --nocapture
```

## Changed files

- `README.md`
- `crates/ech_app/src/combat.rs`
- `crates/ech_app/src/combat/inspector.rs`
- `crates/ech_app/src/command_input_probe.rs`
- `crates/ech_app/src/hierarchy_toolbar_tests.rs`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/oob_panel.rs`
- `crates/ech_app/src/oob_panel/tests.rs`
- `crates/ech_app/src/operational_ui/unit_inspector.rs`
- `crates/ech_app/src/river_probe.rs`
- `crates/ech_app/src/rivers.rs`
- `crates/ech_app/src/save_load.rs`
- `crates/ech_app/src/scenario_browser_tests.rs`
- `crates/ech_app/src/scenario_catalogue.rs`
- `crates/ech_app/src/session.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_core/src/imported_map.rs`
- `crates/ech_core/src/imported_rivers.rs`
- `crates/ech_sim/examples/river_crossing_benchmark.rs`
- `crates/ech_sim/src/combat.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/movement.rs`
- `crates/ech_sim/src/orders.rs`
- `crates/ech_sim/src/persistence.rs`
- `crates/ech_sim/src/rivers.rs`
- `crates/ech_sim/src/scenario.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/offensive_planner.rs`
- `crates/ech_sim/src/state/persistence.rs`
- `crates/ech_sim/tests/hierarchy_save_process.rs`
- `crates/ech_sim/tests/river_crossing_v3.rs`
- `docs/hierarchy-river-compatibility-v1.md`
- `docs/player-hud-v1.md`
- `docs/river-crossing-mechanics-v1.md`
- `docs/river-crossing-v1-delivery.md`
- `docs/save-load-v1.md`
- `docs/scenario-browser-v1.md`

## Limits

Proxy tuning is provisional. Width/depth/bridges and 66 unresolved sides remain
unknown; unknowns apply no inferred effects. Existing instantaneous combat
retreat/advance remains unchanged in kind, with river-on retreat using shared
edge cost only after safety/separation. No supply, engineering, AI rewrite,
networking, new hierarchy/editor, graphics redesign or asset generation was
added. Cached missing-asset hints refresh on process restart; Start/Load always
validate actual files. Manual OS input and release performance remain unverified.
