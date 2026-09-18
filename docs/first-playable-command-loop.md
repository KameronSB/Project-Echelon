# First playable battle: command validation and reproducible inspection

The implementation reuses the existing battle and command systems. It introduces
no combat rules, statistical bonuses, command echelons or simulation dependencies.

## Checkout findings

- `Cargo.toml` pins Bevy `=0.19.0`; `crates/ech_app/Cargo.toml` enables the existing
  native `bevy_ui`, text and UI-render features. The player interface is native
  Bevy UI, with retained nodes and several manual hit regions. No egui migration
  or additional UI framework is needed.
- `crates/ech_sim/src/state.rs::issue_attack_order`, `active_combat_at`,
  `resolve_combat_pulse`, `finish_combat` and `validate_combat_indexes` already own
  local combat. One active `CombatId` indexes each target. `ActiveCombat` stores
  stable participant IDs, origins, actual Active/Reserve/Routed/Defeated/Withdrawn
  states, attacking/defending factions, timestamps and completion reason. Ended
  records remain available independently of the active engagement indexes.
- `state.rs::enter_unit_coordinate`, `retreat_defending_stack` and
  `advance_victorious_attackers` already validate movement, friendly retreat, stack capacity
  and occupation. A cancelled attack does not move its participants or capture
  the target. Ordinary combat pulses change Organisation and Strength.
- `state/offensive_execution.rs::set_offensive_execution` and
  `state/offensive_planner.rs` own formation execution, admission and failed
  contact latches. Pause then Resume is the existing **explicit reactivation**
  operation. Changing posture alone does not clear failed contact. A direct
  manual queue retains priority through reactivation.
- `state/defensive.rs`, `state/operational_ownership_tests.rs` and
  `state/command_v13_tests.rs::command_v13_army_defence_and_offence_delegate_without_battalion_ownership`
  cover shared responsibility and the Army-to-Corps execution boundary. The UI
  must not create a separate owner or infer a combat commander from these records.
- `scenario.rs::build_provisional_scenario` currently starts with 78 units:
  68 combat Battalions and ten physical HQs. Each faction has five independent
  root formations. No Force, Army or Corps is precreated. Older descriptions of
  Force-based startup are superseded by `docs/independent-startup.md`.
- Existing application entry points include `combat.rs`, `units.rs`,
  `selection.rs`, `operational_ui.rs`, `oob_panel.rs`, `toolbar.rs`, `offensive.rs`
  and `defensive.rs`. Their selection is client-local and commands enter
  `simulation.rs::CommandQueue` before the next fixed-tick boundary.

## Deterministic command-loop coverage

`crates/ech_sim/src/state/first_playable_battle_tests.rs` extends the existing
`v2_fixture`, without modifying combat statistics or forcing a result. The
four-Battalion attacking formation and two-Battalion defending formation receive
ordinary offensive and defensive commands. The defender uses its real defensive
operation and existing HQ capability. This small test fixture is separate from
the standard playable scenario.

The first test observes real contact at `(1, 0)`, checks deduplicated participant
identity and initial enemy control, then manually sends the uncommitted fourth
Battalion rearward during the live battle and advances ordinary ticks. That
Battalion is accurately separate from the engagement's reserve roster. This run ended
at tick 241 with `DefendersRetreated`. Three attackers remained active; both
defenders routed into legal friendly territory. An advance-eligible attacker
occupied the objective, the active battle/engagement indexes cleared, and the
effective frontline generation changed without rewriting the authored line or
administrative parentage. A subsequent Cancel Execution and direct rearward move
allows actual Organisation recovery; Strength casualties remain.

Every battle tick also runs against an equal unobserved clone. Repeated reads of
the battle, participants, conditions, operational diagnostics, offensive plan
and defensive operation leave state exactly equal before and after subsequent
ticks. This tests the read-only presentation boundary; graphical interactions
require the application-side tests and native checks too.

The second test cancels an actual local engagement. Unit records and territorial
control remain exactly unchanged at cancellation. Posture change retains the
failed-contact latch. Explicit Pause/Resume permits a new engagement while a
two-leg manual destination queue keeps its Direct owner and reaches its final
coordinate. Combat, destination and movement indexes remain valid.

Executed successfully:

```powershell
cargo test -p ech_sim first_playable -- --nocapture
```

Result: two passed, zero failed. No authoritative-mechanic change was necessary.
The initial fixture experiments correctly rejected a commandable formation
without a command node and an objective shorter than two cells; the final tests
use valid commands. An initial assertion treating Resume as a non-reactivating
operation was corrected against the existing explicit lifecycle contract.

## Native battle demo

```powershell
$env:ECH_BATTLE_DEMO = '1'
cargo run -p ech_app
```

The opt-in demo retains the standard map, formations, unit identities and combat
rules. Before rendering, ordinary `IssueAdvanceTo` commands and fixed ticks move
A-01 through A-04 to `(0, 0)` and B-01/B-02 to `(1, 0)`. A normal `IssueAttackOrder`
starts a real engagement and one normal pulse supplies observable losses. It
opens paused; the simulation continues normally when resumed. Normal startup
is unaffected when the environment variable is absent.

1. Inspect the selected A Battalion, its hierarchy and the four-unit stack. Use
   the stack tray to select any occupant, or `O` to browse the existing OOB.
2. Click the local battle marker to reopen the reusable battle inspector. Its
   participant rows refer to the same authoritative UnitIds as the map and OOB.
   A formation header selects that whole formation's current operational
   descendants, including nonparticipants. `Select ATK`/`Select DEF` select only
   this battle's on-map participants. Subsequent toolbar actions use that selection.
3. Press `Space` to resume; use `1` through `5` to choose simulation speed. Press
   `Space` again to inspect a pulse while paused.
4. With the default map tool, use an explicitly selected Battalion's right-click to give a geographic
   destination, Shift-right-click to append, or `H` to halt movement/destination
   orders (not a combat-cancellation shortcut). Formation workflows
   remain `Front Line` -> draw/Confirm -> `Offensive Line` -> draw at least two
   connected objective cells/Confirm -> `Execute`. Their existing `Pause`,
   `Resume` and `Cancel Execution` controls retain authoritative validation.
5. Observe the actual combat outcome, legal retreat/occupation and condition
   changes. Give a surviving unit a legal rearward move and let it remain
   stationary to observe Organisation recovery. The demo does not script a winner.
6. Close the application and remove the opt-in variable before normal startup:
   `Remove-Item Env:ECH_BATTLE_DEMO`.

The native demo is a quick local battle, while the pure-Rust fixture separately
proves formation objectives against automated defensive operations. Neither
claims general strategic enemy AI.

Keyboard shortcuts require clear UI focus. After Tab/Shift+Tab navigation,
Enter/Space activates the focused button; Escape first clears focus before map
and simulation shortcuts resume.

## Repeatable native measurement protocol

`ECH_BATTLE_PROBE=1` enables `crates/ech_app/src/battle_probe.rs` in optimized builds
as well as debug builds. Run the release executable from the repository root.
It uses the exact same demo state throughout six cases: combat overlay hidden,
combat overlay visible, inspector open (all at 1920x1080), then 1366x768,
1366x768 at configured UI scale 1.25, and a wider camera view. Responsive scaling
still applies; the CSV records both configured and actual scale plus requested
and actual viewport dimensions. The first three cases keep
camera, UI scale, selection and simulation identical. Their four-unit stack is
at the current capacity bound.

Each case warms up for 120 frames, records 300 `Time<Real>` frame intervals, then
captures a real native framebuffer and waits 30 frames before the next case.
The probe requests no VSync and continuous focused/unfocused updates. Output is
`target/first-playable-battle/frame-times.csv` plus six PPM screenshots. The CSV
contains mean, p50, p95, p99, actual unit/battle/UI-node/entity counts and tick.
The final full-state equality check proves the frozen battle did not advance or
change under the different UI cases. Runtime logs include simulation work totals;
record CPU/GPU/OS and competing workloads alongside the CSV.

These are total application frame intervals for a paused standard-size battle,
not isolated GPU timings, active planner throughput or a large-world benchmark.
Screenshots and measured results must be inspected and reported after a real
native run; compiling the probe is not visual or performance verification.
