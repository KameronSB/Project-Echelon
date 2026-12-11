# Playable Encounter UX V1

Choose **Scenarios → Playable → Northern Italy V2 - Objective encounter → Start selected scenario**. The recommended first encounter uses the tracked V2 terrain. To open it directly from the repository root, run:

```powershell
cargo run -p ech_app --locked -- --scenario=italy-encounter
```

## First orders

1. Read the mission while paused. As Side A, defend the gold-ring hex at **(0, −3)**. You win at the default four-day deadline if Side B has not completed four continuous hours of uncontested occupation by an organised combat battalion. Interrupting the qualifying hold resets its progress. The briefing uses the deadline configured for this session.
2. Press **Locate objective**. The map frames the same objective in the space beside the command dock. Pan or rotate afterwards to choose your own view.
3. Open **Inspect**. The opening selection is the 1st Infantry Division. In Tactical view, select a battalion to give it a direct order. A single click on the physical HQ selects that unit. Use the inspector's **Formation** button or double-click the HQ to command the formation. Check the subject and recipient count before submitting.
4. Right-click a destination with a friendly battalion selected. Read the admission result. Group orders can admit a subset. A movement order accepted while paused can start travelling when the clock resumes. **Resume** or **Space** advances simulation time.
5. Use the **Mission** control for the enemy hold, remaining time and deadline. A formation's Hold or Capture and Hold progress belongs to that formation's task. At encounter end the debrief gives the recorded result and the rule that triggered it.
6. Use **Menu → Save Game**, give the save a name, and wait for confirmation. Relaunch and select **Load Game**. The encounter restores at its saved tick, paused. The loaded mission reflects that tick. Transient order notices belong to the previous session.

## Player acceptance

Use a dedicated save and preference directory for a playtest:

```powershell
.\tools\launch_echelon.ps1 -Scenario italy-encounter -SaveDirectory "$env:TEMP\ech-ux-player\saves" -PreferenceDirectory "$env:TEMP\ech-ux-player\prefs"
```

Repeat at 1280×720 and 1920×1080. Check an HQ click and double-click, a physical battalion order, its result while paused and its subsequent progress. Open the mission during a formation-task draft and use Escape to return. Scroll inside the dock and verify the map stays still. After using Locate, pan away and confirm the camera stays where you put it. Save, quit, return to the menu using the same isolated directories and load the save. Use a fresh encounter to observe the terminal debrief.

## What the HUD counts

- A single HQ can receive a move. Choosing **Formation** replaces the physical selection and opens the current effective formation. A later direct map order requires an explicit unit selection.
- A selection of individual battalions addresses those unit IDs. For an attack, hover a target to see how many of the selected units are eligible there. For a formation operation, read the participant count in its preview. The map's macro badge counts physical presence in an area.
- Read the first receipt line for the admission, accepted count and first refusal when relevant. The second line records the issue tick, the clock state then, and whether travel or combat depends on subsequent ticks. A Halt can be accepted for a unit already without a movement plan.
- The inspector leads with the recorded duty, reason and an available action. Expand the sections below it for command relationships and exact condition details. Scenarios that enable personnel or supply also expose their respective reserves, unit stocks and connection details.

## Reproducing automated verification

Run the workspace gates from the repository root. Use the same isolated build, save and preference directories across the save and fresh-process load. The build and tests work with the committed lockfile and an offline dependency cache.

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
cargo test --workspace --all-targets --locked --offline
cargo test --workspace --all-targets --locked --offline -- --ignored
foreach ($filter in 'encounter','mission','order_subject','receipt','personnel','supply','macro','overview') {
    cargo test -p ech_app $filter --locked --offline
}
cargo test -p ech_sim --test personnel_command_demo --locked --offline
cargo test -p ech_app macro --locked --offline -- --nocapture
cargo test -p ech_app overview --locked --offline -- --nocapture
cargo build -p ech_app --locked --offline
cargo run -p ech_mapgen --locked --offline
git diff --check
```

Also run `rustfmt --edition 2024 --check` on the 34 Rust files referenced by literal `include!` paths. For native mission evidence, set `ECH_PLAYABLE_ENCOUNTER_CAPTURE` to a new evidence directory and `ECH_ENCOUNTER_UX_VIEWPORT` to `1280x720` or `1920x1080`. The first order goes through the normal terrain picker to an exposed staging hex west of the objective. Starting at the menu exercises the scenario browser. Setting `ECH_ENCOUNTER_FORTIFY=1` submits an additional eight-battalion player order through the normal queue.

## Verification on Windows

The original workspace suite at `7ec74b6` passed 1,586 tests and marked 43 ignored. The integrated suite passed 1,601 tests. All 43 opt-in tests passed when run separately. The focused app runs passed for encounter (23), mission (12), order subject (1), receipt (5), personnel (12), supply (11), macro (31) and overview (22). The authoritative personnel scenario passed all three tests. Formatting, workspace check, Clippy with warnings denied, native build and the mapgen command also passed.

| Native check | Observed result |
|---|---|
| V2 at 1280×720 | Explicit Locate placed the gold pin in the usable map. The formation, physical HQ and battalion produced distinct command scopes. A terrain right-click for battalion 1002 showed its accepted result at paused tick zero. Side B won at tick 84 after 16 continuous hold intervals. Restart restored the exact initial state. |
| V2 at 1920×1080 | The rendered scenario browser opened the recommended encounter. The same order workflow passed. A further eight-battalion order was admitted through the player queue. Side A won at the deadline, tick 384. |
| Named disk save and new process | The save completed at tick 51. A new process loaded it from the main menu. The restored mission status was visible while paused and the command receipt was clear. The resumed state through tick 54 equalled uninterrupted play. |
| HUD, personnel and supply | All 17 HUD checkpoints passed, including menu focus, Escape, command-dock scrolling and collapse. The personnel sandbox exercised HQ assignment, side switching and save/load. The supply sandbox exercised stock consumption, isolation, refill and save/restart using the locally available V3 assets. |
| V2 counter input | The force-presentation route passed 20 pointer and selection-persistence checks, including HQ promotion, plus the overlap chooser and unchanged paused simulation. |
| V2 relocation | A complete final run passed HQ double-click, target rejection, paused admission, physical arrival, cancellation during movement and manual override. Earlier runs intermittently missed the HQ double-click on both the original and integrated builds. One integrated run also missed the invalid destination click. The last run passed the original fixture without changing its assertions. |

These runs used framework events and production handlers. The initial Windows desktop input check found the game window, but both frame-capture attempts timed out and the accessibility tree exposed only the title bar.

Each native check launched the built `ech_app.exe` from the repository root with its own temporary evidence and preference directories. The save and load processes shared their temporary save directory.

| Process arguments | Environment for this run |
|---|---|
| `--scenario=italy-encounter` | `ECH_PLAYABLE_ENCOUNTER_CAPTURE=<evidence>`, `ECH_ENCOUNTER_UX_VIEWPORT=1280x720` |
| Main menu, then Scenarios | `ECH_PLAYABLE_ENCOUNTER_CAPTURE=<evidence>`, `ECH_ENCOUNTER_UX_VIEWPORT=1920x1080`, `ECH_ENCOUNTER_FORTIFY=1` |
| `--scenario=italy-encounter` for save, main menu for load | `ECH_SAVE_LOAD_PROBE=save` then `load`, `ECH_SAVE_LOAD_PROBE_NAME=UX V2 Mission`, same `ECH_SAVE_LOAD_EVIDENCE_DIRECTORY` |
| `--scenario=italy-encounter` | `ECH_HUD_FLOW_CAPTURE=<evidence>` |
| `--scenario=personnel-command` | `ECH_PERSONNEL_CAPTURE=<evidence>` |
| `--scenario=italy-v3-supply` | `ECH_SUPPLY_CAPTURE=<evidence>` |
| `--scenario=italy` in separate processes | `ECH_FORCE_PRESENTATION_CAPTURE=<evidence>`, then `ECH_RELOCATION_CAPTURE=<evidence>` |

### Desktop playtest on 11 December 2026

Through Windows desktop automation, we clicked **Locate objective**, selected battalion 1001 and right-clicked a destination. The receipt named unit 1001 at paused tick zero. Its counter moved after Space resumed the clock. We saved at tick 7 and saw the defeat debrief in a fresh encounter.

At startup and again after Restart, the objective label covered the red macro badge beside the open dock. The label now slides along the dock edge or uses a diagonal position when nearby counters occupy the preferred spots. The pin stays on the objective hex. Rebuilt renderer captures at 1280×720 and 1920×1080 showed both faction counts clear of the label. A fresh process also loaded the desktop save paused at tick 7 and matched uninterrupted simulation through tick 10.

The [player checklist](#player-acceptance) still covers HQ double-clicks, dock scrolling and Escape during a formation-task draft.

## Changed files

The milestone updates `README.md` and this guide. All Rust files below are in `crates/ech_app/src/`.

| Area | Files |
|---|---|
| Briefing, mission and save restoration | `session.rs`, `scenario_catalogue.rs`, `scenario_browser_tests.rs`, `save_load.rs` |
| Map objective and native encounter route | `playable_encounter.rs`, `playable_encounter_probe.rs` |
| HUD, clock and latest command result | `hud.rs`, `hud_tests.rs`, `hud_probe.rs`, `clock.rs`, `clock/receipts.rs` |
| Physical and formation selection | `selection.rs`, `counter_access.rs`, `units/micro_stacks.rs`, `command_cards.rs`, `hierarchy_input.rs`, `hierarchy_toolbar_tests.rs`, `force_presentation_probe.rs` |
| Inspectors and action previews | `operational_ui.rs`, `operational_ui/unit_inspector.rs`, `toolbar.rs`, `movement.rs`, `frontline.rs`, `frontline_objective.rs`, `defensive.rs`, `relocation.rs`, `personnel_ui.rs`, `personnel_ui/tests.rs` |
