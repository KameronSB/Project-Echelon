# Project Echelon Battle Groups and Supply demo

The reported `LNK1106: invalid file or disk full` occurred while MSVC was writing
`E:/Project-Echelon/target/debug/deps/ech_app.exe`. E: had about 177 MiB free and
the executable was about 177 MiB. The linker could not seek to its next output
offset. This was a build-storage failure, before game startup.

## Start the guided scenario

From PowerShell in `E:\Project-Echelon`:

```powershell
.\tools\launch_battle_groups_supply.ps1
```

The launcher builds current source with `--locked` in a workspace-specific
`%TEMP%/Project-Echelon-build/<workspace-key>` directory on this machine's C:
drive, then opens **Battle Groups and Supply - Guided Sandbox** paused. A missing
build is rebuilt automatically. It uses the existing validated Northern Italy
V3 package; it does not regenerate terrain. The temporary build can be discarded
and rebuilt without deleting saved games.

Demo saves are kept in `%LOCALAPPDATA%/Project Echelon/battle-groups-supply-demo/saves`
and its preferences in the adjacent `preferences` directory. The launcher prints
the actual save path. Use `-Menu` to start at the normal menu with these same demo
saves, then **Scenarios -> Sandbox -> Battle Groups and Supply - Guided Sandbox ->
Start selected scenario**, or **Load Game** to continue a saved experiment.

```powershell
.\tools\launch_battle_groups_supply.ps1 -Menu
```

For the ordinary game menu and normal player saves/preferences, use
`tools/launch_echelon.ps1`. The existing temporary-battle-group and logistics
launchers now build through that helper too, retaining their existing separate
save/preference locations.

On first use the helper creates this checkout's ignored `.cargo/config.toml`
with the resolved build path and small development/test artifacts. That makes
plain `cargo run -p ech_app` work in this checkout too. The absolute local path is
not a tracked repository setting. Existing custom Cargo configuration (including
legacy `.cargo/config`) and caller `CARGO_TARGET_DIR` overrides remain in effect
for plain Cargo; the launcher itself passes its explicit build directory.
`-BuildDirectory <path>` explicitly chooses a different build drive. Existing
executables, source, saves and preferences are not cleaned or relocated. If the
build's game is running, the helper asks you to close that specific PID before
rebuilding; it does not terminate the game.

## What the scenario shows

This is a small command sandbox with 18 physical units, Side A player authority,
no scripted opponent and no victory timer. All five Regiments satisfy the normal
OOB rules. Supply, movement, capture, operation snapshots, manual orders, battle
group ownership, save/load and tick expiry use their existing production paths.
The host starts with its HQ and three organic Battalions and has no group yet.

| Role | Identity | Position |
| --- | --- | --- |
| Existing command host | A Battle Group Host Regiment, Formation 112; HQ 1190 | HQ `(-4,0)` |
| North individual loan | A North 1 - Borrow me, Battalion 1020; parent 130 | `(-8,-2)` |
| South individual loan | A South 1 - Borrow me, Battalion 1040; parent 140 | `(-6,3)` |
| Connected low-stock unit | A Host 1 - Connected low stock, Battalion 1010 | `(-5,1)` |
| Isolated low-stock unit | A Pocket 1 - Isolated low stock, Battalion 1060 | `(-8,6)` |

The connected and isolated examples each start with an authored **12/120** stock.
Other units start with the normal scenario endowment. A two-cell hostile ring
cuts the friendly pocket off from source 1 at `(-5,1)`. Sources retain the existing
96 points per cycle, range 16 and Basic Supply v1 rules. This is scenario authoring,
not a stock/refill effect of creating a group. **Objectives / status** contains
the in-game guide; **Supply** toggles the existing supply view.

## Five play checks

1. **See supply change.** Fresh paused: select 1010 and open **Inspect -> Condition**;
   stock is 12/120 and access is initially pending. Compare 1060. Resume at speed 1
   to tick 4 and pause: stationary 1010 is connected with stock 18 and refill 8;
   1060 has no connection, stock 10 and refill 0. With no new orders, tick 24 gives
   1010 stock 48 and 1060 stock 0. Zero stock does not delete the unit. Use
   **Menu -> Restart guided sandbox** for the next check.
2. **Create your own group.** Use **Tactical**, left-select 1020 and Ctrl-left-select
   1040. In **Inspect**, scroll command cards if needed and choose **Create battle
   group**. Choose **A Battle Group Host Regiment**, name **Birch Group**, duration
   **20** ticks, then **Preview / refresh**. Expect five Battalions: three host
   members and one from each donor. Confirm. The physical HQ is separate; no unit
   moves, refills or heals from the membership command.
3. **Command the host.** Close the dialog. With host 112 selected, use
   **Relocate -> Reposition Formation**, choose a legal nearby destination and
   facing, review and confirm. Expect six physical participants, including the
   HQ and both loans. Resume to execute their ordinary routes. Existing host
   frontline Hold/Capture commands are also available; new loans need explicit
   admission to an operation.
4. **Detach and save.** Pause, open the host's **Manage battle group**, remove 1020,
   preview and confirm. Its current valid donor receives it; stock and position
   persist. Close the dialog, select 1040 and issue an ordinary manual move.
   **Menu -> Save Game** saves the group, manual order, stock and absolute expiry.
   Exit, relaunch with `-Menu`, and load the named save: same state, paused.
5. **Expire or dissolve, then recover supply.** Resume beyond the group's deadline:
   its current loans return, the host/HQ/organic members remain, and later manual
   orders survive. An unlimited group can instead use **Preview dissolve -> Confirm
   dissolve**. In a fresh experiment, let 1060 run dry, then order it to `(-5,1)`.
   Its ordinary advance captures a connection through the ring and permits normal
   limited refill after reconnecting. No formation transfer restores its stock.

## Verification

Test output, saves and captures are isolated under `target/startup-supply-demo-v1`
and `%TEMP%/Project-Echelon-startup-supply-demo-v1`. The reported linker failure
was reproduced from the pasted log and verified against current disk space and
the existing executable size. No failed link was rerun against the full drive.
`tools/launch_echelon.ps1 -BuildOnly` successfully linked current source in C:.
`cargo metadata --no-deps --format-version 1` confirms plain Cargo now uses that
same generated local target location. The existing E: executable and both normal
player saves retain their original SHA-256 hashes.

Actual V3 terrain and canonical rivers were tested with the focused scenario.
At tick 4, connected 1010 had stock 18/refill 8 and isolated 1060 had stock 10/refill
0; tick 24 gave 48/0. An ordinary faction-issued advance for 1060 to `(-5,1)`
changed neither position nor stock at admission. Adjacent steps occurred at ticks
39, 54, 69, 85 and 101. Connection returned at 54; arrival at 101 had 52/120 stock,
normal refill 8 and full attack modifier. Strength/Organisation stayed 100.
Conservation across all 18 physical units was
`1544 + 679 delivered = 1442 final + 781 consumed`.
No teleport, stock injection or recovery action was used.

The production launcher/native writer created a named group from both donors,
admitted all six host physical participants to ordinary Reposition, observed route
progress, detached 1020 without a stock change, and issued a later manual order for
1040. It saved at tick 2 with expiry 20 (44,166 bytes). A fresh process using the
exact original `cargo run -p ech_app`, with `CARGO_TARGET_DIR` unset, successfully
booted the menu from the C: build and loaded the exact paused snapshot. Expiry at
tick 20 and continuation through 21 matched uninterrupted authority; explicit
recreate/dissolve retained the host, HQ, organic members, stock and manual orders.

Rendered final screenshots confirm all five guide steps fit the sidebar and the
supply inspectors show connected 1010 at 42/120/refill 8 versus isolated 1060 at
2/120/refill 0 after that walkthrough. Guide/selection/Supply view interactions left
authority, tick and command queue unchanged. The launcher also rejected a build
over its running PID and left that game alive. These checks use framework input
through production controls; they do not establish OS mouse/keyboard gesture
testing. Logs are `native-save2.log` and `native-load3.log` in the local task
evidence; PNG/PPM captures are in the temporary evidence's `native-demo` directory.
The active-PID guard was verified in tool output, without a separate log file.

All final commands passed, using the C: target and isolated test saves/preferences:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check @taskIncludes` | Passed for all 34 `include!` files |
| `cargo build --workspace --all-targets --locked` | Passed |
| `cargo check --workspace --all-targets --locked` | Passed |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | Passed |
| `cargo test --workspace --all-targets --locked` | 1513 passed; 42 opt-ins below |
| `cargo test --workspace --all-targets --locked -- --ignored --nocapture` | 42 passed |
| `cargo test -p ech_app macro --locked -- --nocapture` | 31 passed |
| `cargo test -p ech_app overview --locked -- --nocapture` | 22 passed |
| `cargo run -p ech_mapgen --locked` | Passed; help only, no assets written |
| `cargo run -p ech_app` | Native menu/load/guide/supply flow passed with target env unset |
| `git diff --check` | Passed |

PowerShell parser checks passed for all four launcher scripts. Initial development
runs found the one-Battalion pocket invalid under the existing Regiment minimum;
the final roster has two pocket Battalions. Native review also found the guide
overflowing; its final bounded lines were visually rechecked. Neither fix changed
the accepted OOB/supply rules or weakened a test baseline.

## Changed files

- `tools/launch_echelon.ps1`: build/current-source launch, off-drive cache,
  generated local Cargo configuration, environment restoration and running guard.
- `tools/launch_battle_groups_supply.ps1`: direct guided demo and dedicated saves.
- `tools/launch_temporary_battle_groups.ps1`, `tools/launch_logistics_encounter.ps1`:
  build automatically through the helper and retain their prior player-data paths.
- `.gitignore`: keep generated machine-specific Cargo configuration local.
- `crates/ech_sim/src/battle_group_supply_demo.rs`, `crates/ech_sim/src/lib.rs`:
  pure scenario construction/exports and deterministic behaviour tests.
- `crates/ech_app/src/session.rs`, `crates/ech_app/src/scenario_catalogue.rs`:
  new menu/CLI identity, player scope, camera, guide and paused restart.
- `crates/ech_app/src/scenario_browser_tests.rs`, `crates/ech_app/src/save_load.rs`:
  browser/start/restart regression, distinct save binding, old-save compatibility
  and active-loan deterministic continuation.
- `crates/ech_app/src/battle_groups_probe.rs`: guided-only read-only rendered
  Objectives and supply inspector checks.
- `README.md`, `docs/basic-supply-v1.md`, `docs/logistics-encounter-v1.md`,
  `docs/temporary-battle-groups-v1.md`, `docs/battle-groups-supply-demo.md`:
  working launch paths, this guide and verification.

The generated ignored `.cargo/config.toml` is a local machine setting. No Cargo
dependency/version, save format, terrain asset, supply rule or AI policy changed.
