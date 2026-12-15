# Command Interface and Order of Battle V3 verification

[Player guide, images, acceptance results and performance](command-interface-oob-v3.md)

The branch is `Command-Interface-OOB-V3`. The verified base and remote main were `c02f65a1ddff58f6ebbc49a152b9aab7f6e63a65`. The base includes `a006c7da55c6a06fec4a7a930944a9953a38d2b5`. The changes stay in the Bevy client and documentation. Map assets, dependency manifests, lockfile, core, simulation and map generator were unchanged.

## Checkpoints

| Phase | Commit or work | Evidence |
| --- | --- | --- |
| A | `56e35fc` | Shared markers and identity, baseline inspection, 205 focused tests passed |
| B | `f9038c0` | Tiered portraits, navigation and upward rosters, 65 focused tests passed |
| C | `42da975` | Four browser views, retained rows and identity lookup, 294 focused tests passed |
| D | `37f68f7` | Gesture ownership, detachment, keyboard groups and contextual orders, 161 focused tests and the drop benchmark passed |
| E | `0aaebca` and the accompanying guide | Fixed clipped receipts and narrow rosters. Added a selection check for Army and Corps creation, including the chooser. Verified the second Army and blocked handoff in the native window. |

## Final verification commands

These are the PowerShell settings and commands for the final checks. The Cargo target is the existing isolated development cache. The player guide uses a separate fresh directory. The original runs redirected output under `$root`. All test counts below exclude filtered or ignored cases. Focused runs overlap the full suite.

```powershell
Set-Location -LiteralPath 'E:\Project-Echelon'
$env:CARGO_TARGET_DIR='E:/Project-Echelon/target/sustain-v1'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$root='E:/Project-Echelon/target/interface-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
cargo fmt --all
cargo build -p ech_app --offline --locked
cargo test --offline --locked -p ech_app -- organisation hierarchy_input
cargo test --offline --locked -p ech_app -- military combat counter_style
cargo test --offline --locked -p ech_app -- command_cards command_tray hud_tests
cargo test --offline --locked -p ech_app -- oob_panel selection
cargo test --offline --locked -p ech_app -- organisation selection_group command_cards hierarchy_input personnel_ui toolbar gesture dossier command_tray highlight_matches operational_room selection::groups oob_panel oob_menu_overlap depleted_battalion shelf_double_locate
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
$files | Set-Content target/interface-v3/included.txt
Write-Output $files.Count
rustfmt --edition 2024 --check $files
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
cargo test --locked --offline -p ech_app -- --ignored --test-threads=1 --nocapture --skip fresh_process_worker --skip measure_save_load_idle_and_tick_adapter_overhead
cargo test --locked --offline -p ech_sim --lib -- --ignored --test-threads=1 --nocapture --skip process_worker
cargo test --locked --offline -p ech_sim --tests -- --ignored --test-threads=1 free_play_v3_army_edit free_play_v3_reinforcement free_play_v3_handoff sustainability_live_army intelligence_ legacy_v8_handoff hierarchy_v3_rivers battle_groups_v3
cargo test --locked --offline -p ech_sim --tests -- --ignored --test-threads=1 battle_groups_exit_two_fresh_process_loads_continue_through_return_exactly external_v3_disk_process_frontline_continuation logistics_v3_ logistics_mid_recovery v3_playable_ existing_v3_po v3_canonical_crossing v3_native_river v3_po_attack --skip process_worker
cargo test --locked --offline -p ech_app measure_save_load_idle_and_tick_adapter_overhead -- --ignored --test-threads=1 --nocapture
git diff --check
```

| Check | Result |
| --- | --- |
| Debug build, workspace format, direct rustfmt, all targets, Clippy with warnings denied | Passed, including 37 files referenced by `include!` |
| Organisation and hierarchy selection | 25 passed |
| Shared symbols and combat, shelf, catalogue, gestures | 57, 15, 148 and 163 passed respectively |
| Standard workspace | 1,775 passed, 66 ignored by default, zero failures |
| Macro and overview | 32 and 22 passed |
| Map generator | Printed the offline contract commands and exited successfully. No asset generation. |
| Additional opt-in tests | 56 passed. The app ran 21 plus the adapter measurement. The simulation ran five library tests, 14 targeted integration tests and 15 more compatibility and continuity checks. The remaining ten default-ignored entries are subprocess workers controlled by their parent tests. |

## Native checks

Each run used a fresh process with an individual capture directory, save directory and preferences. Input was instrumented. No physical playtest was conducted. The following is the final Battalion run with the environment above.

```powershell
$env:ECH_SAVE_DIRECTORY="$root/qa-identity-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/qa-identity-prefs"
$env:ECH_STRATEGIC_WIDTH="1920"
$env:ECH_REINFORCEMENT_SCALE="1"
$env:ECH_INTERFACE_CAPTURE="$root/qa-identity"
$env:ECH_IDENTITY_ROUTE="1"
& "$env:CARGO_TARGET_DIR/debug/ech_app.exe" --scenario=free-play *> "$root/qa-identity.log"
```

For each other run use the corresponding name in all four output paths. Set just the listed capture variable to `"$root/<name>"` and start with no additional route variables. All flags below take the value `1` unless given a value. Width defaults to 1920 and scale to 1. The debug window chooses the matching height. The phase D build was retained for the layout matrix, and the most constrained case was repeated after layout fixes. Each route below completed successfully.

| Name | Capture variable | Additional flags and coverage |
| --- | --- | --- |
| E{width}s{percent} | `ECH_INTERFACE_CAPTURE` | Cross product of `ECH_STRATEGIC_WIDTH` 1280, 1920, 2560, 3440 and `ECH_REINFORCEMENT_SCALE` 1, 1.25, 1.5, 2. All 16 reached step 15. |
| E3tiny, qa-compact | `ECH_INTERFACE_CAPTURE` | 1280, scale 2. Confirmed creation and reporting roster. |
| Ebrowser, E3tinybrowser | `ECH_INTERFACE_CAPTURE` | `ECH_BROWSER_ROUTE`. Four tabs, search, paging and unique IDs. Second run at 1280, scale 2. |
| Egroups | `ECH_INTERFACE_CAPTURE` | `ECH_GROUP_ROUTE`. Local slots and speed control. |
| Eassignment, E3assign | `ECH_INTERFACE_CAPTURE` | `ECH_ASSIGNMENT_ROUTE`. Pointer and keyboard choices, cancellation, stale selection, transfer and rejoin. |
| qa-armies | `ECH_INTERFACE_CAPTURE` | `ECH_ASSIGNMENT_ROUTE` and `ECH_SECOND_ARMY_ROUTE`. Both Army totals and actual superior checked. |
| Eidentity, E3normal, qa-identity | `ECH_INTERFACE_CAPTURE` | `ECH_IDENTITY_ROUTE`. Battalion 9 returned to its Regiment. |
| Eloan | `ECH_INTERFACE_CAPTURE` | `ECH_LOAN_ROUTE`. Release and dissolution. |
| Eactive | `ECH_REINFORCEMENT_CAPTURE` | Country A live reinforcement and reload. |
| Esideb, qa-sideb | `ECH_REINFORCEMENT_CAPTURE` | `ECH_REINFORCEMENT_COUNTRY=B` and `ECH_REINFORCEMENT_CORPS_FIRST`. |
| Epending, qa2-pending | `ECH_REINFORCEMENT_CAPTURE` | `ECH_HANDOFF_ROUTE` and `ECH_HANDOFF_PENDING`. The repeat also verified the displayed rejection and an unchanged digest and queue. |
| Eproduction | `ECH_REINFORCEMENT_CAPTURE` | `ECH_PRODUCTION_ROUTE`. Resource assertions through step 23. |
| Efrontline | `ECH_REINFORCEMENT_CAPTURE` | `ECH_FRONTLINE_ROUTE`. Frontline assertions through step 49. |
| Ecommand | `ECH_REINFORCEMENT_CAPTURE` | `ECH_INTELLIGENCE_ROUTE` and `ECH_COMMANDER_DEMO`. Approval, delegation and reserve use. |
| Ecountry | `ECH_STRATEGIC_CAPTURE` | Switched country and checked national state, saved and reloaded. |
| frames-before, frames-after, each also suffixed 2 and 3 | `ECH_TIMING_CAPTURE` | `ECH_TIMING_AUTOSTART` and `ECH_ROOM_BENCH`. 240 frames each at 1920 × 1080. |

The first additional pending-request check targeted a shelf button hidden by the manager. It stopped before saving. The corrected probe right-clicked the visible **Independent Commands** heading, verified the exact blocker, then saved, reloaded and cancelled the waiting request. The before/after captures in the guide are lossless PNG encodings of native frames.

## Measurement commands

The offline comparison used a copy of `c02f65a` at `target/interface-v3/pre` with the same benchmark fixtures and test-only build compatibility change. Baseline debug captures used `& "$root/before.exe" --scenario=free-play`. A shared Cargo cache initially returned a baseline test binary for a candidate run. That sample was discarded. The two retained executables were distinguished by test lists (805 versus 835 entries), the new tests and the pool sizes. The paired release runs precede the final narrow-window fixes and creation guard. The final suite also reran the synthetic tests in debug mode.

```powershell
$env:CARGO_PROFILE_RELEASE_DEBUG='0'
$env:CARGO_BUILD_JOBS='5'
cargo test --locked --offline --release --manifest-path target/interface-v3/pre/Cargo.toml -p ech_app -- --ignored --nocapture --test-threads=1 oob_retained_scale_measurement drag_preview_scale_measurement
cargo test --locked --offline --release -p ech_app -- --ignored --nocapture --test-threads=1 oob_retained_scale_measurement drag_preview_scale_measurement
& "$root/scale-a.exe" --list
& "$root/scale-d.exe" --list
foreach ($build in 'a','d','d','a','a','d') {
    & "$root/scale-$build.exe" --ignored --nocapture --test-threads=1 oob_retained_scale_measurement drag_preview_scale_measurement
}
cargo run --locked --offline --release --manifest-path target/interface-v3/pre/Cargo.toml -p ech_sim --example v3_playable_benchmark -- --ticks=600 --repeats=3 --output=target/interface-v3/active-before
cargo run --locked --offline --release -p ech_sim --example v3_playable_benchmark -- --ticks=600 --repeats=3 --output=target/interface-v3/active-after
cargo run --locked --offline --release -p ech_sim --example v3_playable_benchmark -- --ticks=600 --repeats=3 --output=target/interface-v3/active-recheck
Get-FileHash target/interface-v3/baseline-saves/Reinforcement.echsave,target/interface-v3/Eactive-saves/Reinforcement.echsave,target/interface-v3/qa-pending-saves/Reinforcement.echsave
```

The archived executables and comparison workspace are local test artefacts. When repeating the comparison, use distinct build directories or retain each executable immediately after compilation. All three scenario digest pairs matched exactly. The three reinforcement files had the same SHA-256. The pre-existing river overlay diagnostic still reported 66 unresolved candidate sides and complete mandatory Po topology. This work did not change the terrain.

## Changed files

Paths relative to the repository root. Compare with `git diff --name-only c02f65a HEAD` on the delivered branch.

- `README.md`
- `crates/ech_app/src/battle_groups.rs`
- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/combat.rs`
- `crates/ech_app/src/combat/inspector.rs`
- `crates/ech_app/src/command_cards.rs`
- `crates/ech_app/src/command_cards/assignment.rs`
- `crates/ech_app/src/command_cards/model.rs`
- `crates/ech_app/src/command_cards/tests.rs`
- `crates/ech_app/src/command_input_probe.rs`
- `crates/ech_app/src/command_lines.rs`
- `crates/ech_app/src/command_tray.rs`
- `crates/ech_app/src/counter_access.rs`
- `crates/ech_app/src/counter_style.rs`
- `crates/ech_app/src/counter_ui_probe.rs`
- `crates/ech_app/src/defensive.rs`
- `crates/ech_app/src/formation_overview_ui.rs`
- `crates/ech_app/src/hierarchy_input.rs`
- `crates/ech_app/src/hierarchy_input/gesture.rs`
- `crates/ech_app/src/hud.rs`
- `crates/ech_app/src/hud/strategic.rs`
- `crates/ech_app/src/hud/strategic/assignment_probe.rs`
- `crates/ech_app/src/hud/strategic/group_probe.rs`
- `crates/ech_app/src/hud/strategic/identity_probe.rs`
- `crates/ech_app/src/hud/strategic/interface_probe.rs`
- `crates/ech_app/src/hud/strategic/interface_probe/browser.rs`
- `crates/ech_app/src/hud/strategic/loan_probe.rs`
- `crates/ech_app/src/hud/strategic/probe.rs`
- `crates/ech_app/src/hud/strategic/reinforcement_probe.rs`
- `crates/ech_app/src/hud/strategic/reinforcement_probe/handoff.rs`
- `crates/ech_app/src/hud/strategic/room_probe.rs`
- `crates/ech_app/src/hud_tests.rs`
- `crates/ech_app/src/macro_overview_ui.rs`
- `crates/ech_app/src/macro_units.rs`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/military.rs`
- `crates/ech_app/src/oob_panel.rs`
- `crates/ech_app/src/oob_panel/hit.rs`
- `crates/ech_app/src/oob_panel/model.rs`
- `crates/ech_app/src/oob_panel/tests.rs`
- `crates/ech_app/src/operational_ui.rs`
- `crates/ech_app/src/operational_ui/dossier.rs`
- `crates/ech_app/src/operational_ui/dossier/model.rs`
- `crates/ech_app/src/operational_ui/dossier/tests.rs`
- `crates/ech_app/src/personnel_ui.rs`
- `crates/ech_app/src/personnel_ui/assignment.rs`
- `crates/ech_app/src/personnel_ui/handoff.rs`
- `crates/ech_app/src/personnel_ui/handoff/briefing.rs`
- `crates/ech_app/src/personnel_ui/manager.rs`
- `crates/ech_app/src/personnel_ui/reinforcement.rs`
- `crates/ech_app/src/personnel_ui/review.rs`
- `crates/ech_app/src/personnel_ui/scale_measurements.rs`
- `crates/ech_app/src/personnel_ui/tests.rs`
- `crates/ech_app/src/personnel_ui/tests/organisation.rs`
- `crates/ech_app/src/playable_encounter.rs`
- `crates/ech_app/src/selection.rs`
- `crates/ech_app/src/selection/groups.rs`
- `crates/ech_app/src/selection/groups/tests.rs`
- `crates/ech_app/src/session.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_app/src/toolbar/room.rs`
- `crates/ech_app/src/toolbar/room_tests.rs`
- `crates/ech_app/src/units.rs`
- `crates/ech_app/src/units/micro_stacks.rs`
- `docs/architecture.md`
- `docs/command-interface-oob-v3-verification.md`
- `docs/command-interface-oob-v3.md`
- `docs/images/command-interface-oob-v3/army-34.png`
- `docs/images/command-interface-oob-v3/army-transfer.png`
- `docs/images/command-interface-oob-v3/assisted.png`
- `docs/images/command-interface-oob-v3/battalion.png`
- `docs/images/command-interface-oob-v3/before-browser.png`
- `docs/images/command-interface-oob-v3/before-chooser.png`
- `docs/images/command-interface-oob-v3/before-review.png`
- `docs/images/command-interface-oob-v3/before-roster.png`
- `docs/images/command-interface-oob-v3/before-shelf.png`
- `docs/images/command-interface-oob-v3/blocked.png`
- `docs/images/command-interface-oob-v3/chooser.png`
- `docs/images/command-interface-oob-v3/compact-review.png`
- `docs/images/command-interface-oob-v3/compact.png`
- `docs/images/command-interface-oob-v3/detach.png`
- `docs/images/command-interface-oob-v3/formations.png`
- `docs/images/command-interface-oob-v3/hierarchy.png`
- `docs/images/command-interface-oob-v3/independent-battalion.png`
- `docs/images/command-interface-oob-v3/independent.png`
- `docs/images/command-interface-oob-v3/pending.png`
- `docs/images/command-interface-oob-v3/reports.png`
- `docs/images/command-interface-oob-v3/returned.png`
- `docs/images/command-interface-oob-v3/review.png`
- `docs/images/command-interface-oob-v3/roster.png`
- `docs/images/command-interface-oob-v3/shelf.png`
- `docs/images/command-interface-oob-v3/temporary-loan.png`
- `docs/images/command-interface-oob-v3/units.png`
- `docs/northern-italy-free-play.md`
- `docs/oob-command-browser-v1.md`
- `docs/operational-command-room-v2.md`
